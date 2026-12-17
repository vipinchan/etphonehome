#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${KT_LIB:?set KT_LIB}"
out="${BT_OUT:-$PWD/bluetether/out}"
test -s "$out/core.jar" || bash bluetether/build/kotlin.sh
cp="$out/core.jar:$KT_LIB/kotlin-stdlib.jar:$KT_LIB/coroutines.jar:$KT_LIB/annotations.jar:$KT_LIB/junit.jar:$KT_LIB/hamcrest.jar"
base=android/core/src/test/kotlin/com/etphonehome
java -Xmx1200m -cp "$KT_LIB/*" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -jvm-target 17 -cp "$cp" -Xfriend-paths="$out/core.jar" -d "$out/relay-tests.jar" "$base/relay/UserspaceRelayTest.kt" "$base/session/SessionLoopTest.kt" "$base/protocol/ServerHandshakeTest.kt"
java -Djava.net.preferIPv4Stack=true -cp "$out/relay-tests.jar:$cp" org.junit.runner.JUnitCore com.etphonehome.relay.UserspaceRelayTest com.etphonehome.session.SessionLoopTest com.etphonehome.protocol.ServerHandshakeTest
