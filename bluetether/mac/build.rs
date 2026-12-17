use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=native/Bridge.m");
    println!("cargo:rerun-if-changed=native/PublicABI.h");
    println!("cargo:rerun-if-env-changed=BT_CROSS");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("Bridge.o");
    let cross = env::var_os("BT_CROSS").is_some();
    let mut cc = if cross {
        Command::new(env::var_os("CC_aarch64_apple_darwin").unwrap())
    } else {
        Command::new("clang")
    };
    if cross {
        cc.arg("-DBT_CROSS=1");
    } else {
        cc.args(["-arch", "arm64", "-mmacosx-version-min=15.0"]);
    }
    let status = cc
        .args([
            "-O2",
            "-Wall",
            "-Wextra",
            "-fno-objc-arc",
            "-fno-objc-exceptions",
            "-Wno-deprecated-declarations",
            "-c",
            "native/Bridge.m",
            "-o",
        ])
        .arg(&out)
        .status()
        .expect("compile IOBluetooth bridge");
    assert!(status.success(), "Objective-C bridge compile failed");
    println!("cargo:rustc-link-arg-bin=bluetether={}", out.display());
    for f in ["IOBluetooth", "Foundation", "AppKit", "CoreFoundation"] {
        println!("cargo:rustc-link-arg-bin=bluetether=-Wl,-framework,{f}");
    }
    println!("cargo:rustc-link-arg-bin=bluetether=-lobjc");
}
