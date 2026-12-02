#!/bin/bash
# Xcode pre-build phase: compiles the Rust app (crate `stundo`) as a static library for
# the platform being built and puts it where the linker looks ($BUILT_PRODUCTS_DIR/rust).
set -euo pipefail

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

case "${PLATFORM_NAME:-iphoneos}" in
    iphoneos) TARGET=aarch64-apple-ios ;;
    iphonesimulator) TARGET=aarch64-apple-ios-sim ;;
    *) echo "unsupported platform $PLATFORM_NAME" >&2; exit 1 ;;
esac

# Xcode's environment points at the iOS SDK, which breaks Rust build scripts and
# proc-macros that are compiled for the Mac itself. The cc crate finds the iOS SDK on
# its own via xcrun.
unset SDKROOT LIBRARY_PATH CPATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH OBJROOT SYMROOT \
    MACOSX_DEPLOYMENT_TARGET TVOS_DEPLOYMENT_TARGET WATCHOS_DEPLOYMENT_TARGET || true
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-16.0}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
# Always optimized: debug Rust would make the UI noticeably slower.
FEATURES=()
# Demo accounts only in Debug (developer) builds.
[ "${CONFIGURATION:-Debug}" = "Debug" ] && FEATURES=(--features demo)
cargo rustc -p stundo --lib --crate-type staticlib --target "$TARGET" --release ${FEATURES[@]+"${FEATURES[@]}"}

OUT="${BUILT_PRODUCTS_DIR:-$ROOT/target/ios}/rust"
mkdir -p "$OUT"
cp "$ROOT/target/$TARGET/release/libstundo.a" "$OUT/libstundo.a"
