from pathlib import Path
root=Path(__file__).resolve().parent / "sysroot"
lib = root/"lib"
frames=root/"Frameworks"
def stub(file,install,syms):
    file.parent.mkdir(exist_ok=True,parents=True)
    file.write_text("""--- !tapi-tbd
tbd-version: 4
targets: [ arm64-macos ]
install-name: '%s'
exports:
  - targets: [ arm64-macos ]
    symbols: [ %s ]
...
"""%(install,', '.join("'"+sym+"'" for sym in syms)))
stub(lib/'libobjc.tbd','/usr/lib/libobjc.A.dylib',['_OBJC_CLASS_$_NSObject','_OBJC_METACLASS_$_NSObject','__objc_empty_cache','_objc_alloc','_objc_autoreleasePoolPop','_objc_autoreleasePoolPush','_objc_msgSend','_objc_release'])
stub(lib/'libiconv.tbd','/usr/lib/libiconv.2.dylib',['_iconv','_iconv_open','_iconv_close'])
for f,vs,syms in [
 ('IOBluetooth','A',['IOBluetoothDevice','IOBluetoothSDPUUID']),
 ('Foundation','C',['NSDate','NSRunLoop','NSString']),
 ('AppKit','C',['NSAlert','NSApplication','NSPopUpButton','NSSecureTextField','NSView']),
 ('CoreFoundation','A',[])]:
    exps=['_OBJC_CLASS_$_'+s for s in syms] if syms else ['___CFConstantStringClassReference']
    stub(frames/(f+'.framework')/(f+'.tbd'),f'/System/Library/Frameworks/{f}.framework/Versions/{vs}/{f}',exps)
