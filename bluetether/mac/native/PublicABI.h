// Only used for the SDK-free Linux cross-compile of the ARM64 spike.
// Declarations of public Objective-C methods; no Apple SDK files are bundled.
// The native Mac build always includes Apple's actual headers instead.
#import <objc/NSObject.h>
#include <stdint.h>
typedef int32_t IOReturn;
typedef uint8_t BluetoothRFCOMMChannelID;
typedef uint16_t BluetoothRFCOMMMTU;
typedef struct { double x,y; } BTPoint;
typedef struct { double width,height; } BTSize;
typedef struct { BTPoint origin; BTSize size; } NSRect;
#define NSMakeRect(x,y,w,h) ((NSRect){{x,y},{w,h}})
@class NSArray, NSView, NSDate, IOBluetoothSDPUUID, IOBluetoothSDPServiceRecord, IOBluetoothRFCOMMChannel;
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char*)s;
+ (instancetype)stringWithFormat:(NSString *)fmt,...;
- (const char*)UTF8String;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)i;
@end
@interface NSDate : NSObject
+ (instancetype)dateWithTimeIntervalSinceNow:(double)seconds;
@end
@interface NSRunLoop : NSObject
+ (instancetype)currentRunLoop;
- (void)runUntilDate:(NSDate*)d;
@end
@interface NSApplication : NSObject
+ (instancetype)sharedApplication;
- (BOOL)setActivationPolicy:(NSInteger)policy;
- (void)activateIgnoringOtherApps:(BOOL)flag;
- (void)finishLaunching;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView*)view;
@end
@interface NSPopUpButton : NSView
- (instancetype)initWithFrame:(NSRect)frame pullsDown:(BOOL)p;
- (void)addItemWithTitle:(NSString*)title;
- (NSInteger)indexOfSelectedItem;
@end
@interface NSSecureTextField : NSView
- (void)setPlaceholderString:(NSString*)s;
- (NSString*)stringValue;
- (void)setStringValue:(NSString*)s;
@end
@interface NSAlert : NSObject
- (void)setMessageText:(NSString*)s;
- (void)setInformativeText:(NSString*)s;
- (id)addButtonWithTitle:(NSString*)s;
- (void)setAccessoryView:(NSView*)view;
- (NSInteger)runModal;
@end
@interface IOBluetoothDevice : NSObject
+ (NSArray*)pairedDevices;
- (BOOL)isPaired;
- (NSString*)getName;
- (NSString*)getAddressString;
- (NSString*)getNameOrAddress;
- (IOReturn)performSDPQuery:(id)target;
- (IOBluetoothSDPServiceRecord*)getServiceRecordForUUID:(IOBluetoothSDPUUID*)uuid;
- (IOReturn)openRFCOMMChannelAsync:(IOBluetoothRFCOMMChannel**)ch withChannelID:(BluetoothRFCOMMChannelID)cid delegate:(id)delegate;
@end
@interface IOBluetoothSDPUUID : NSObject
+ (instancetype)uuidWithBytes:(const void *)bytes length:(unsigned int)length;
@end
@interface IOBluetoothSDPServiceRecord : NSObject
- (IOReturn)getRFCOMMChannelID:(BluetoothRFCOMMChannelID*)cid;
@end
@protocol IOBluetoothRFCOMMChannelDelegate @end
@interface IOBluetoothRFCOMMChannel : NSObject
- (BluetoothRFCOMMMTU)getMTU;
- (IOReturn)writeAsync:(void*)p length:(uint16_t)n refcon:(void*)ref;
- (IOReturn)setDelegate:(id)x;
- (IOReturn)closeChannel;
@end
