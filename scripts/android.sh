#!/usr/bin/env bash
# Build, install and launch Stundo on Android (Gradle project in android/, which builds
# the Rust library with cargo-ndk).
#
# Usage: scripts/android.sh [debug|release] [build|install|run]   (default: debug run)
#   scripts/android.sh                 debug APK (debuggable, `adb shell run-as` works)
#   scripts/android.sh release         signed release APK (not debuggable); needs
#                                      android/keystore.properties + android/release.keystore
#   scripts/android.sh [release] build|install|run
#
# Environment:
#   ANDROID_SERIAL  device to install/launch on (see `adb devices`)
#   ANDROID_HOME    SDK (default ~/Android/Sdk; needs NDK 30.0.14904198)
#   RUST_ABIS       comma-separated ABIs to build (default arm64-v8a,x86_64)
#   JAVA_HOME       JDK for Gradle (default: `java` on PATH)
set -euo pipefail
cd "$(dirname "$0")/.."

variant=debug
action=run
for arg in "$@"; do
    case "$arg" in
        debug | release) variant=$arg ;;
        build | install | run) action=$arg ;;
        *)
            sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'
            exit 2
            ;;
    esac
done

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
PKG=dev.johnnydevelops.stundo
APK="android/app/build/outputs/apk/$variant/app-$variant.apk"

command -v cargo-ndk >/dev/null || {
    echo "cargo-ndk is missing: cargo install cargo-ndk" >&2
    exit 1
}

gradle_args=(--console=plain)
[[ -n "${RUST_ABIS:-}" ]] && gradle_args+=("-PrustAbis=$RUST_ABIS")
task=assembleDebug
[[ "$variant" == release ]] && task=assembleRelease
(cd android && ./gradlew "${gradle_args[@]}" "$task")
echo "Built $APK"
[[ "$action" == build ]] && exit 0

adb=(adb)
[[ -n "${ANDROID_SERIAL:-}" ]] && adb+=(-s "$ANDROID_SERIAL")
if ! out=$("${adb[@]}" install -r "$APK" 2>&1); then
    echo "$out" >&2
    if grep -q INSTALL_FAILED_UPDATE_INCOMPATIBLE <<<"$out"; then
        echo "The installed app is signed with another key (debug vs release)." >&2
        echo "Uninstall it first (this deletes its data): ${adb[*]} uninstall $PKG" >&2
    fi
    exit 1
fi
echo "Installed on ${ANDROID_SERIAL:-the connected device}"
[[ "$action" == install ]] && exit 0
"${adb[@]}" shell am start -n "$PKG/android.app.NativeActivity"
