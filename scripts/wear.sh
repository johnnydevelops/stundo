#!/usr/bin/env bash
# Build, install and launch the Stundo Wear OS app (Gradle module android/wear; no Rust).
#
# Usage: scripts/wear.sh [debug|release] [build|install|run]   (default: debug run)
#   scripts/wear.sh                    debug APK (debuggable, has the DebugReceiver hooks)
#   scripts/wear.sh release            signed release APK; needs android/keystore.properties
#                                      + android/release.keystore (same key as the phone app)
#   scripts/wear.sh [release] build|install|run
#
# Environment:
#   ANDROID_SERIAL  watch or Wear OS emulator to install/launch on (see `adb devices`)
#   ANDROID_HOME    SDK (default ~/Android/Sdk)
#   JAVA_HOME       JDK for Gradle (default: `java` on PATH)
#
# Debug builds without a phone: load the bundled sample snapshot with
#   adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action sample
set -euo pipefail
cd "$(dirname "$0")/.."

variant=debug
action=run
for arg in "$@"; do
    case "$arg" in
        debug | release) variant=$arg ;;
        build | install | run) action=$arg ;;
        *)
            sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
            exit 2
            ;;
    esac
done

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
PKG=dev.johnnydevelops.stundo
APK="android/wear/build/outputs/apk/$variant/wear-$variant.apk"

# bash 3.2 (macOS) has no ${variant^}.
case "$variant" in
    debug) task=assembleDebug ;;
    release) task=assembleRelease ;;
esac
(cd android && ./gradlew --console=plain ":wear:$task")
echo "Built $APK"
[ "$action" = build ] && exit 0

adb="adb"
[ -n "${ANDROID_SERIAL:-}" ] && adb="adb -s $ANDROID_SERIAL"
if ! out=$($adb install -r "$APK" 2>&1); then
    echo "$out" >&2
    if echo "$out" | grep -q INSTALL_FAILED_UPDATE_INCOMPATIBLE; then
        echo "The installed app is signed with another key (debug vs release)." >&2
        echo "Uninstall it first (this deletes its data): $adb uninstall $PKG" >&2
    fi
    exit 1
fi
echo "Installed on ${ANDROID_SERIAL:-the connected device}"
[ "$action" = install ] && exit 0
$adb shell am start -n "$PKG/.MainActivity"
