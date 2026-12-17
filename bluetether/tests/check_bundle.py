#!/usr/bin/env python3
"""Offline consistency of ad-hoc CodeDirectory pages and resource slots. Not Gatekeeper."""
from pathlib import Path
from hashlib import sha256
from struct import unpack_from
from plistlib import loads
import sys
c=Path(sys.argv[1])/"Contents"
info=(c/"Info.plist").read_bytes()
resources=(c/"_CodeSignature/CodeResources").read_bytes()
i=loads(info)
assert i["NSBluetoothAlwaysUsageDescription"] and i["CFBundleExecutable"]=="BlueTether"
def digest(b):return sha256(b).digest()
def check(path,main=False):
    data=path.read_bytes()
    magic,cpu,_,kind,n=unpack_from("<5I",data)
    assert magic==0xfeedfacf and cpu==0x0100000C and kind==2
    offset=32
    code=None
    for _ in range(n):
        command,size=unpack_from("<II",data,offset)
        if command==0x1d:code,size2=unpack_from("<II",data,offset+8)
        offset+=size
    assert code and code+size2<=len(data)
    magic,length,k=unpack_from(">III",data,code)
    assert magic==0xfade0cc0 and length<=size2
    slots={}
    for ix in range(k):
        which,start=unpack_from(">II",data,code+12+8*ix)
        sz=unpack_from(">I",data,code+start+4)[0]
        slots[which]=data[code+start:code+start+sz]
    cd=slots[0]
    magic,sz,ver,flags,hashoff,nameoff,special,count,limit,hlen,typ,_,power=unpack_from(">9I4B",cd)
    assert magic==0xfade0c02 and sz==len(cd) and flags&2 and hlen==32 and typ==2
    page=1<<power
    assert limit==code and count==(limit+page-1)//page
    for ix in range(count):
        start=hashoff+ix*hlen
        assert digest(data[ix*page:min((ix+1)*page,limit)])==cd[start:start+hlen],("page",ix)
    expected={2:slots[2]}
    if main:expected.update({1:info,3:resources})
    for ix,p in expected.items():
        start=hashoff-ix*hlen
        assert special>=ix and digest(p)==cd[start:start+hlen],("special",ix)
    print(path.name,"arm64, ad-hoc,",count,"code pages checked; SHA256",sha256(data).hexdigest())
    return digest(cd)[:20]
check(c/"MacOS/BlueTether",True)
helper=check(c/"Helpers/BlueTetherLink")
f=loads(resources)["files2"]
assert f["Helpers/BlueTetherLink"]["cdhash"]==helper
assert f["Resources/LICENSES.txt"]["hash2"]==digest((c/"Resources/LICENSES.txt").read_bytes())
print("PASS offline CodeDirectory and resource integrity only. No Apple trust, launch or notarization test.")
