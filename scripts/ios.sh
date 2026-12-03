#!/usr/bin/env bash
# Build Stundo for iOS (XcodeGen spec in ios/project.yml; the Rust library is built by
# the project's `Build Rust` phase, ios/build-rust.sh). Runs on a Mac with Xcode.
#
# Usage:
#   scripts/ios.sh debug-device <udid>   Debug build (with demo accounts), install and
#                                        launch on a connected device
#   scripts/ios.sh debug-sim [<udid>]    Debug build for the Simulator (default: booted),
#                                        install and launch
#   scripts/ios.sh watch-sim [<udid>]    Debug build of the Apple Watch app for the watchOS
#                                        Simulator (default: a booted watch, else the
#                                        first available one), install and launch
#   scripts/ios.sh archive               Release archive -> ios/build/Stundo.xcarchive
#   scripts/ios.sh export                App Store .ipa from the archive -> ios/build/export
#                                        (writes the file only, uploads nothing)
#
# Signing uses the team in ios/project.yml (the official builds). To build your own,
# set STUNDO_TEAM=<your Apple team ID> and STUNDO_BUNDLE=<a bundle id you own>.
#
# Over SSH, unlock the login keychain in the same session first, or codesign fails with
# errSecInternalComponent: security unlock-keychain ~/Library/Keychains/login.keychain-db
set -euo pipefail
cd "$(dirname "$0")/../ios"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

BUNDLE="${STUNDO_BUNDLE:-dev.johnnydevelops.stundo}"
BUILD=build
# Build settings overriding the project's team / bundle id, if set.
OVERRIDES=()
[ -n "${STUNDO_TEAM:-}" ] && OVERRIDES+=("DEVELOPMENT_TEAM=$STUNDO_TEAM")
# The watch app and its complications derive their bundle ids from STUNDO_BUNDLE_ID.
[ -n "${STUNDO_BUNDLE:-}" ] && OVERRIDES+=("STUNDO_BUNDLE_ID=$STUNDO_BUNDLE")
ARCHIVE="$BUILD/Stundo.xcarchive"

usage() {
    sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
}

project() {
    xcodegen --quiet
}

# UDID of the first watchOS Simulator device in `xcrun simctl list devices <filter>`.
watch_udid() {
    xcrun simctl list devices "$1" |
        sed -n '/^-- watchOS/,/^-- /p' |
        sed -n 's/.*(\([0-9A-F-]\{36\}\)).*/\1/p' | head -n 1
}

case "${1:-}" in
    debug-device)
        udid="${2:-}"
        [ -n "$udid" ] || usage
        project
        xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Debug \
            -destination "id=$udid" -derivedDataPath "$BUILD" -allowProvisioningUpdates \
            ${OVERRIDES[@]+"${OVERRIDES[@]}"} -quiet build
        xcrun devicectl device install app --device "$udid" "$BUILD/Build/Products/Debug-iphoneos/Stundo.app"
        xcrun devicectl device process launch --terminate-existing --device "$udid" "$BUNDLE"
        ;;
    debug-sim)
        udid="${2:-booted}"
        project
        # No -sdk: it would also apply to the embedded watch app.
        xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Debug \
            -destination "generic/platform=iOS Simulator" \
            -derivedDataPath "$BUILD" ${OVERRIDES[@]+"${OVERRIDES[@]}"} -quiet build
        xcrun simctl install "$udid" "$BUILD/Build/Products/Debug-iphonesimulator/Stundo.app"
        xcrun simctl launch --terminate-running-process "$udid" "$BUNDLE"
        ;;
    watch-sim)
        udid="${2:-}"
        [ -n "$udid" ] || udid="$(watch_udid booted)"
        [ -n "$udid" ] || udid="$(watch_udid available)"
        [ -n "$udid" ] || {
            echo "no watchOS Simulator device: create one in Xcode or with simctl" >&2
            exit 1
        }
        project
        # No -sdk here either: the scheme also builds the companion iPhone app.
        xcodebuild -project Stundo.xcodeproj -scheme StundoWatch -configuration Debug \
            -destination "generic/platform=watchOS Simulator" \
            -derivedDataPath "$BUILD" ${OVERRIDES[@]+"${OVERRIDES[@]}"} -quiet build
        xcrun simctl bootstatus "$udid" -b >/dev/null
        xcrun simctl install "$udid" "$BUILD/Build/Products/Debug-watchsimulator/StundoWatch.app"
        xcrun simctl launch --terminate-running-process "$udid" "$BUNDLE.watchkitapp"
        ;;
    archive)
        project
        rm -rf "$ARCHIVE"
        xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Release \
            -destination "generic/platform=iOS" -derivedDataPath "$BUILD" \
            -archivePath "$ARCHIVE" -allowProvisioningUpdates ${OVERRIDES[@]+"${OVERRIDES[@]}"} -quiet archive
        echo "archive: ios/$ARCHIVE"
        ;;
    export)
        [ -d "$ARCHIVE" ] || {
            echo "no archive at ios/$ARCHIVE: run scripts/ios.sh archive first" >&2
            exit 1
        }
        rm -rf "$BUILD/export"
        OPTIONS=ExportOptions.plist
        if [ -n "${STUNDO_TEAM:-}" ]; then
            OPTIONS="$BUILD/ExportOptions.plist"
            cp ExportOptions.plist "$OPTIONS"
            plutil -replace teamID -string "$STUNDO_TEAM" "$OPTIONS"
        fi
        # Without an Apple account in Xcode, sign in with an App Store Connect API key:
        # ASC_KEY_PATH (.p8), ASC_KEY_ID and ASC_ISSUER_ID.
        AUTH=()
        if [ -n "${ASC_KEY_PATH:-}" ]; then
            AUTH=(-authenticationKeyPath "$ASC_KEY_PATH" -authenticationKeyID "$ASC_KEY_ID"
                -authenticationKeyIssuerID "$ASC_ISSUER_ID")
        fi
        xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportPath "$BUILD/export" \
            -exportOptionsPlist "$OPTIONS" -allowProvisioningUpdates ${AUTH[@]+"${AUTH[@]}"}
        echo "ipa: ios/$BUILD/export/Stundo.ipa"
        ;;
    *) usage ;;
esac
