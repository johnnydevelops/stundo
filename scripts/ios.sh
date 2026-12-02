#!/usr/bin/env bash
# Build Stundo for iOS (XcodeGen spec in ios/project.yml; the Rust library is built by
# the project's `Build Rust` phase, ios/build-rust.sh). Runs on a Mac with Xcode.
#
# Usage:
#   scripts/ios.sh debug-device <udid>   Debug build (with demo accounts), install and
#                                        launch on a connected device
#   scripts/ios.sh debug-sim [<udid>]    Debug build for the Simulator (default: booted),
#                                        install and launch
#   scripts/ios.sh archive               Release archive -> ios/build/Stundo.xcarchive
#   scripts/ios.sh export                App Store .ipa from the archive -> ios/build/export
#                                        (writes the file only, uploads nothing)
#
# Over SSH, unlock the login keychain in the same session first, or codesign fails with
# errSecInternalComponent: security unlock-keychain ~/Library/Keychains/login.keychain-db
set -euo pipefail
cd "$(dirname "$0")/../ios"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

BUNDLE=dev.johnnydevelops.stundo
BUILD=build
ARCHIVE="$BUILD/Stundo.xcarchive"

usage() {
    sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
}

project() {
    xcodegen --quiet
}

case "${1:-}" in
    debug-device)
        udid="${2:-}"
        [ -n "$udid" ] || usage
        project
        xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Debug \
            -destination "id=$udid" -derivedDataPath "$BUILD" -allowProvisioningUpdates \
            -quiet build
        xcrun devicectl device install app --device "$udid" "$BUILD/Build/Products/Debug-iphoneos/Stundo.app"
        xcrun devicectl device process launch --terminate-existing --device "$udid" "$BUNDLE"
        ;;
    debug-sim)
        udid="${2:-booted}"
        project
        xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Debug \
            -sdk iphonesimulator -destination "generic/platform=iOS Simulator" \
            -derivedDataPath "$BUILD" -quiet build
        xcrun simctl install "$udid" "$BUILD/Build/Products/Debug-iphonesimulator/Stundo.app"
        xcrun simctl launch --terminate-running-process "$udid" "$BUNDLE"
        ;;
    archive)
        project
        rm -rf "$ARCHIVE"
        xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Release \
            -destination "generic/platform=iOS" -derivedDataPath "$BUILD" \
            -archivePath "$ARCHIVE" -allowProvisioningUpdates -quiet archive
        echo "archive: ios/$ARCHIVE"
        ;;
    export)
        [ -d "$ARCHIVE" ] || {
            echo "no archive at ios/$ARCHIVE: run scripts/ios.sh archive first" >&2
            exit 1
        }
        rm -rf "$BUILD/export"
        xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportPath "$BUILD/export" \
            -exportOptionsPlist ExportOptions.plist -allowProvisioningUpdates
        echo "ipa: ios/$BUILD/export/Stundo.ipa"
        ;;
    *) usage ;;
esac
