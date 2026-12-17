// All IOBluetooth operations, delegates and RunLoop work live on the foreground Mac thread.
// Token and network configuration are deliberately absent from the Bluetooth APIs.
#ifdef BT_CROSS
#import "PublicABI.h"
#else
#import <AppKit/AppKit.h>
#import <IOBluetooth/IOBluetooth.h>
#endif
#include <sys/types.h>
#include <sys/socket.h>
#include <sys/poll.h>
#include <fcntl.h>
#include <unistd.h>
#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <errno.h>
#ifdef BT_CROSS
extern char *readpassphrase(const char*, char *, size_t, int);
#define RPP_REQUIRE_TTY 0x02
#else
#include <readpassphrase.h>
#endif

static const uint8_t service[16]={0x6b,0x1c,0x0f,0x53,0x4e,0x3a,0x4d,0x7e,0x9c,0x5b,0x45,0x54,0x50,0x48,0x4f,0x4e};
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec*1e-9;}
static const char *utf(NSString *s){return s?[s UTF8String]:"";}
static int sameAddress(const char *a,const char *b){
    if(strlen(a)!=17 || strlen(b)!=17)return 0;
    for(int i=0;i<17;i++){
        if(i%3==2){if((a[i]!='-'&&a[i]!=':')||(b[i]!='-'&&b[i]!=':'))return 0;}
        else if(strncasecmp(a+i,b+i,1))return 0;
    }
    return 1;
}
static IOBluetoothDevice *paired(const char *target){
    NSArray *items=[IOBluetoothDevice pairedDevices];
    IOBluetoothDevice *found=nil; int count=0;
    for(NSUInteger i=0;i<[items count];i++){
        IOBluetoothDevice *d=[items objectAtIndex:i]; if(![d isPaired])continue;
        if(sameAddress(target,utf([d getAddressString]))||!strcmp(target,utf([d getName]))){found=d;count++;}
    }
    return count==1?found:nil;
}
void bt_alert(const char*status){
    @autoreleasepool {
        NSAlert *a=[NSAlert new]; [a setMessageText:@"BlueTether · 蓝牙检测"];
        [a setInformativeText:[NSString stringWithUTF8String:status]];
        [a addButtonWithTitle:@"关闭"]; [a runModal]; [a release];
    }
}
int bt_choose(char *address,size_t n,char *token,size_t m){
    @autoreleasepool {
        NSApplication *app=[NSApplication sharedApplication];
        [app setActivationPolicy:0]; [app finishLaunching]; [app activateIgnoringOtherApps:YES];
        NSArray *items=[IOBluetoothDevice pairedDevices];
        if(![items count]){bt_alert("请先在系统设置中配对手机，并允许 BlueTether 使用蓝牙。");return 0;}
        NSAlert *a=[NSAlert new]; [a setMessageText:@"BlueTether · 检测手机"];
        [a setInformativeText:@"选择已配对的手机，输入手机端显示的临时口令。仅测试蓝牙与 IP 应答，不创建网卡，不修改 Wi-Fi 或 DNS。"];
        NSView *v=[[NSView alloc] initWithFrame:NSMakeRect(0,0,342,74)];
        NSPopUpButton *popup=[[NSPopUpButton alloc] initWithFrame:NSMakeRect(0,42,342,26) pullsDown:NO];
        for(NSUInteger i=0;i<[items count];i++){
            IOBluetoothDevice *d=[items objectAtIndex:i];
            const char *addr=utf([d getAddressString]);
            [popup addItemWithTitle:[NSString stringWithFormat:@"%lu  ·  %@   …%s",(unsigned long)i+1,[d getNameOrAddress],strlen(addr)>5?addr+strlen(addr)-5:addr]];
        }
        NSSecureTextField *secret=[[NSSecureTextField alloc]initWithFrame:NSMakeRect(0,4,342,26)];
        [secret setPlaceholderString:@"临时口令 · 20 位，可含分组空格"];
        [v addSubview:popup];[v addSubview:secret];[a setAccessoryView:v];
        [a addButtonWithTitle:@"开始检测"];[a addButtonWithTitle:@"取消"];
        int ok=0;
        if([a runModal]==1000 && [popup indexOfSelectedItem]>=0){
            IOBluetoothDevice *d=[items objectAtIndex:(NSUInteger)[popup indexOfSelectedItem]];
            const char *p=utf([d getAddressString]), *t=utf([secret stringValue]);
            if(strlen(p)>0&&strlen(p)<n&&strlen(t)<m){strlcpy(address,p,n);strlcpy(token,t,m);ok=1;}
            [secret setStringValue:@""];
        }
        [secret release];[popup release];[v release];[a release];return ok;
    }
}
int bt_password(char *out,size_t n){
    return readpassphrase("BlueTether 配对口令: ",out,n,RPP_REQUIRE_TTY)!=NULL;
}
@interface BTBridge : NSObject <IOBluetoothRFCOMMChannelDelegate> {
@public
    int fd, error;
    BOOL opened, busy, done;
    IOBluetoothDevice *phone;
    IOBluetoothRFCOMMChannel *channel;
    unsigned char incoming[131072],outgoing[65535];
    size_t pending;
    double sent;
}
- (void)tick;
- (void)fail:(int)stage;
@end
@implementation BTBridge
- (void)fail:(int)stage{if(!done){error=stage;done=YES;}}
- (void)sdpQueryComplete:(IOBluetoothDevice*)d status:(IOReturn)status {
    if(done||d!=phone)return;
    if(status!=0){[self fail:2];return;}
    IOBluetoothSDPUUID *uuid=[IOBluetoothSDPUUID uuidWithBytes:service length:16];
    IOBluetoothSDPServiceRecord *record=[d getServiceRecordForUUID:uuid];
    BluetoothRFCOMMChannelID cid=0;
    if(!record||[record getRFCOMMChannelID:&cid]!=0||cid==0||cid>30){[self fail:2];return;}
    fprintf(stderr,"[SDP] 服务已找到，动态信道 %u\n",(unsigned)cid);
    IOReturn r=[phone openRFCOMMChannelAsync:&channel withChannelID:cid delegate:self];
    if(r!=0)[self fail:3];
}
- (void)rfcommChannelOpenComplete:(IOBluetoothRFCOMMChannel*)ch status:(IOReturn)status {
    if(done||ch!=channel)return;
    if(status!=0||![ch getMTU]){[self fail:3];return;}
    // This one local byte is consumed by Rust BEFORE the peer protocol starts.
    uint8_t mark=0x42;
    if(send(fd,&mark,1,0)!=1){[self fail:4];return;}
    opened=YES;
    fprintf(stderr,"[RFCOMM] 已连接，MTU %u\n",(unsigned)[ch getMTU]);
}
- (void)rfcommChannelData:(IOBluetoothRFCOMMChannel*)ch data:(void*)data length:(size_t)n {
    if(done||ch!=channel||!n)return;
    if(!data||n>sizeof(incoming)-pending){[self fail:4];return;}
    memcpy(incoming+pending,data,n);pending+=n;
}
- (void)rfcommChannelWriteComplete:(IOBluetoothRFCOMMChannel*)ch refcon:(void*)ref status:(IOReturn)status {
    if(done||ch!=channel||ref!=outgoing)return;
    busy=NO; if(status!=0)[self fail:4];
}
- (void)rfcommChannelClosed:(IOBluetoothRFCOMMChannel*)ch {
    if(ch==channel)[self fail:5];
}
- (void)tick {
    if(done)return;
    if(!opened){
        struct pollfd p={fd,POLLIN,0};
        if(poll(&p,1,0)>0 && (p.revents&(POLLHUP|POLLERR|POLLNVAL)))[self fail:5];
        return;
    }
    if(pending){
        ssize_t k=send(fd,incoming,pending,0);
        if(k>0){pending-=(size_t)k;memmove(incoming,incoming+k,pending);}
        else if(k==0||(errno!=EAGAIN&&errno!=EWOULDBLOCK&&errno!=EINTR)){[self fail:4];return;}
    }
    if(busy){if(now()-sent>10)[self fail:4];return;}
    uint16_t mtu=[channel getMTU]; if(!mtu){[self fail:4];return;}
    ssize_t n=recv(fd,outgoing,mtu,0);
    if(n<0){if(errno!=EAGAIN&&errno!=EWOULDBLOCK&&errno!=EINTR)[self fail:4];return;}
    if(!n){[self fail:0];return;}
    busy=YES;sent=now();
    if([channel writeAsync:outgoing length:(uint16_t)n refcon:outgoing]!=0)[self fail:4];
}
@end

int bt_run(int fd,const char *target){
    @autoreleasepool {
        IOBluetoothDevice *phone=paired(target);
        if(!phone)return 1;
        if(fcntl(fd,F_SETFL,fcntl(fd,F_GETFL,0)|O_NONBLOCK)<0)return 4;
        int one=1; setsockopt(fd,SOL_SOCKET,SO_NOSIGPIPE,&one,sizeof(one));
        BTBridge *b=[BTBridge new];
        b->fd=fd; b->phone=phone;
        double deadline=now()+30;
        if([phone performSDPQuery:b]!=0)[b fail:2];
        while(!b->done){
            @autoreleasepool {
                if(!b->opened && now()>deadline){[b fail:6];break;}
                [b tick];
                [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.003]];
            }
        }
        b->fd=-1;
        if(b->channel){[b->channel setDelegate:nil];[b->channel closeChannel];[b->channel release];b->channel=nil;}
        // An outstanding SDP or write completion can be delivered after cancellation. Keep
        // the closed delegate and asynchronous write storage alive to process exit (<=4 tries).
        shutdown(fd,SHUT_RDWR);
        return b->error;
    }
}
