#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${KT_LIB:?Set KT_LIB to the compiler JAR directory}"
out="${BT_OUT:-$PWD/bluetether/out}"
mkdir -p "$out"
cp="$KT_LIB/kotlin-stdlib.jar:$KT_LIB/coroutines.jar:$KT_LIB/annotations.jar"
core=android/core/src/main/kotlin/com/etphonehome
sources=("$core"/{filter,log,protocol,relay}/*.kt "$core"/session/{SessionLoop,TetherSession}.kt)
kotlin(){ java -Xmx1600m -cp "$KT_LIB/*" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -jvm-target 17 -no-stdlib -no-reflect "$@"; }
kotlin -cp "$cp" -d "$out/core.jar" "${sources[@]}"
cp="$out/core.jar:$cp"
kotlin -cp "$cp" -d "$out/check.jar" bluetether/android/ServerPolicy.kt bluetether/tests/*.kt
java -cp "$out/check.jar:$cp" dev.bluetether.poc.CheckKt protocol/test-vectors.txt
