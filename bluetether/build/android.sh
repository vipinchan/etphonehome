#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${KT_LIB:?Kotlin library path missing}" "${ANDROID_HOME:?Android SDK missing}" "${BT_KEYSTORE:?Use a private test key outside the repo}" "${BT_STOREPASS:?Test signing password missing}"
bt="${BT_BUILD_TOOLS:-$ANDROID_HOME/build-tools/36.0.0}"
aj="$ANDROID_HOME/platforms/android-36/android.jar"
out="${BT_OUT:-$PWD/bluetether/out}"
mkdir -p "$out/dex" "$out/assets"
bash bluetether/build/kotlin.sh
cp="$out/core.jar:$KT_LIB/kotlin-stdlib.jar:$KT_LIB/coroutines.jar:$KT_LIB/annotations.jar"
java -Xmx1300m -cp "$KT_LIB/*" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -jvm-target 17 -no-stdlib -no-reflect -cp "$aj:$cp" -d "$out/app.jar" bluetether/android/*.kt
cp bluetether/LICENSES.txt "$out/assets/LICENSES.txt"
"$bt/aapt2" link --manifest bluetether/android/AndroidManifest.xml -I "$aj" -A "$out/assets" -o "$out/base.apk"
"$bt/d8" --release --min-api 31 --lib "$aj" --output "$out/dex" "$out/core.jar" "$out/app.jar" "$KT_LIB/kotlin-stdlib.jar" "$KT_LIB/coroutines.jar" "$KT_LIB/annotations.jar"
(cd "$out/dex" && zip -q -j "$out/base.apk" classes*.dex)
"$bt/zipalign" -f -p 4 "$out/base.apk" "$out/aligned.apk"
"$bt/apksigner" sign --ks "$BT_KEYSTORE" --ks-key-alias bluetether --ks-pass env:BT_STOREPASS --out "$out/BlueTether-Android-0.1.apk" "$out/aligned.apk"
"$bt/apksigner" verify --verbose --print-certs "$out/BlueTether-Android-0.1.apk"
"$bt/aapt2" dump badging "$out/BlueTether-Android-0.1.apk" | head -15
