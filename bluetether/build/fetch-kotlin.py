#!/usr/bin/env python3
"""Acquire just the JVM toolchain and dependencies used for this test app."""
from pathlib import Path
import hashlib, os, urllib.request
base = Path(os.environ["KT_LIB"])
base.mkdir(exist_ok=True,parents=True)
deps = {
    "kotlin-compiler.jar": ("org/jetbrains/kotlin/kotlin-compiler/2.2.21/kotlin-compiler-2.2.21.jar", "0885d5546e3a18d8509ae99aaf735decc7b88e0c33fc0287b5f74bc085a7cff5"),
    "kotlin-stdlib.jar": ("org/jetbrains/kotlin/kotlin-stdlib/2.2.21/kotlin-stdlib-2.2.21.jar", "6558a3d233da56a20934b32159f9db5f86ed5816ef098f78a2c223dc6abb79dd"),
    "kotlin-reflect.jar": ("org/jetbrains/kotlin/kotlin-reflect/2.2.21/kotlin-reflect-2.2.21.jar", "44380abf37d245ce5c0f294f43512d1c39a59642bfa463922c74e96877cf49f8"),
    "kotlin-script-runtime.jar": ("org/jetbrains/kotlin/kotlin-script-runtime/2.2.21/kotlin-script-runtime-2.2.21.jar", "2b1519b427b514d1536c1b425674b03fe914af637924028e9959c6625442df51"),
    "coroutines.jar": ("org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm/1.10.2/kotlinx-coroutines-core-jvm-1.10.2.jar", "5ca175b38df331fd64155b35cd8cae1251fa9ee369709b36d42e0a288ccce3fd"),
    "annotations.jar": ("org/jetbrains/annotations/13.0/annotations-13.0.jar", "ace2a10dc8e2d5fd34925ecac03e4988b2c0f851650c94b8cef49ba1bd111478"),
    "junit.jar": ("junit/junit/4.13.2/junit-4.13.2.jar", "8e495b634469d64fb8acfa3495a065cbacc8a0fff55ce1e31007be4c16dc57d3"),
    "hamcrest.jar": ("org/hamcrest/hamcrest-core/1.3/hamcrest-core-1.3.jar", "66fdef91e9739348df7a096aa384a5685f4e875584cce89386a7a47251c4d8e9"),
}
for name,(path,expected) in deps.items():
    f=base/name
    if f.exists():
        data=f.read_bytes()
    else:
        with urllib.request.urlopen("https://repo.maven.apache.org/maven2/"+path,timeout=90) as response:
            data=response.read()
    if hashlib.sha256(data).hexdigest()!=expected:
        raise SystemExit("SHA-256 mismatch: "+name)
    if not f.exists():
        f.write_bytes(data)
    print("SHA-256 OK",name)
