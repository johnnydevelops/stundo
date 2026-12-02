#!/usr/bin/env bash
# Build, install and launch the release APK on the connected Android device.
# Usage: scripts/android.sh [build|install|run]   (default: run)
set -euo pipefail
cd "$(dirname "$0")/.."

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
if [[ -z "${ANDROID_NDK_ROOT:-}" ]]; then
    ANDROID_NDK_ROOT="$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)"
    export ANDROID_NDK_ROOT
fi
# Release builds are signed with the local debug keystore unless overridden.
export CARGO_APK_RELEASE_KEYSTORE="${CARGO_APK_RELEASE_KEYSTORE:-$HOME/.android/debug.keystore}"
export CARGO_APK_RELEASE_KEYSTORE_PASSWORD="${CARGO_APK_RELEASE_KEYSTORE_PASSWORD:-android}"

APK=target/release/apk/UntisX.apk
PKG=dev.johnnydevelops.untisx

cargo apk build -p untisx --release --lib
[[ "${1:-run}" == build ]] && exit 0
adb install -r "$APK"
[[ "${1:-run}" == install ]] && exit 0
adb shell am start -n "$PKG/android.app.NativeActivity"
