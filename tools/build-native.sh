#!/bin/bash
# Rebuilds the native library and copies the models from a tinyasr checkout.
# Usage: ANDROID_NDK=/path/to/ndk tools/build-native.sh /path/to/tinyasr [--host]
set -euo pipefail
src=$(cd "$1" && pwd); app=$(cd "$(dirname "$0")/../app/src/main" && pwd)
bin=$(echo "$ANDROID_NDK"/toolchains/llvm/prebuilt/*/bin)
for pair in arm64-v8a:aarch64 x86_64:x86_64; do
    abi=${pair%%:*}; arch=${pair##*:}
    (cd "$src" && cargo build --release --features c-api --target "$arch-linux-android")
    mkdir -p "$app/jniLibs/$abi"
    "$bin/clang" --target="$arch-linux-android29" -O2 -Wall -shared -fPIC -I"$src/include" "$app/cpp/jni.c" \
        "$src/target/$arch-linux-android/release/libtinyasr.a" -lm -ldl -llog \
        -Wl,--gc-sections,--exclude-libs,ALL,-z,max-page-size=16384 -s -o "$app/jniLibs/$abi/libgeotranscribe.so"
done
if [ "${2:-}" = --host ]; then   # for the unit test on Linux, needs JAVA_HOME
    (cd "$src" && cargo build --release --features c-api)
    mkdir -p "$app/../../../build/host"
    cc -O2 -shared -fPIC -I"$src/include" -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/linux" "$app/cpp/jni.c" \
        "$src/target/release/libtinyasr.a" -lm -lpthread -ldl -o "$app/../../../build/host/libgeotranscribe.so"
fi
# Renamed because the Android build tools unpack .gz assets.
cp "$src/models/silero_vad.onnx.gz" "$app/assets/silero_vad.bin"
gunzip -c "$src/models/ka-hy.tzf.gz" > "$app/assets/ka-hy.tzf"
