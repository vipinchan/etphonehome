#!/usr/bin/env python3
"""Conservative notices: include transitive and build dependencies, not just linked code."""
import json, pathlib, subprocess, sys
root = pathlib.Path(__file__).resolve().parents[2]
mac = root / "bluetether" / "mac"
data = json.loads(subprocess.check_output(
    ["cargo","metadata","--locked","--offline","--format-version=1","--filter-platform=aarch64-apple-darwin"],cwd=mac))
by_text={}
lines=[(root/"bluetether/LICENSES.txt").read_text(), "\nBlueTether Apple Silicon dependency notices",
    "Unmodified Rust crate sources are available from https://crates.io/crates/<crate>/<version>.",
    "The source of option-ext under MPL 2.0 is also available at https://crates.io/crates/option-ext/0.2.0.",
    "The Rust toolchain and standard library: https://github.com/rust-lang/rust (MIT or Apache 2.0)."]
for p in data["packages"]:
    home = pathlib.Path(p["manifest_path"]).parent
    ident=p["name"]+" "+p["version"]
    lines.append(ident+"  |  "+str(p["license"]))
    for f in sorted(home.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE","LICENCE","COPYING","NOTICE")):
            by_text.setdefault(f.read_text(errors='replace'),[]).append(ident+" / "+f.name)
for txt,which in by_text.items(): lines.extend(["","; ".join(which),txt])
pathlib.Path(sys.argv[1]).write_text("\n".join(lines))
