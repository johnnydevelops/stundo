#!/bin/bash
# Desktop builds and packages (Windows, Linux, macOS). Artifacts go to dist/<os>/.
#
#   scripts/desktop.sh run            # cargo run with the demo accounts
#   scripts/desktop.sh linux          # dist/linux: .tar.gz, .deb, .AppImage
#   scripts/desktop.sh windows        # dist/windows: portable .zip (cross-built with cargo-xwin)
#   scripts/desktop.sh macos          # dist/macos: .dmg, built on a Mac over SSH
#   scripts/desktop.sh macos-local    # the same, on the Mac itself (dist/macos/ there)
#
# macOS over SSH: MAC_HOST (default johnny@johnnys-mpb14), MAC_DIR (default dev/stundo-mac,
# relative to the remote home). If MAC_KEYCHAIN_PASSWORD is set, the login keychain is
# unlocked in the same SSH session (needed for codesign over SSH); it is passed on stdin,
# never on a command line or to disk.
# Signing on the Mac: MAC_SIGN_IDENTITY (default: a "Developer ID Application" identity if
# there is one, else "Apple Development", else ad-hoc). NOTARY_PROFILE: a notarytool
# keychain profile (`xcrun notarytool store-credentials`); with Developer ID signing the
# DMG is then notarized and stapled.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

APP_ID=dev.johnnydevelops.stundo
VERSION="$(cargo metadata --no-deps --format-version 1 |
    python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="stundo"))')"
# Downloaded build tools (appimagetool) live outside the repository.
TOOLS="${STUNDO_TOOLS_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/stundo-build-tools}"

say() { printf '\n== %s\n' "$*"; }

# Scratch space for staging, removed on exit.
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

# --- Linux -----------------------------------------------------------------------------

linux() {
    local arch out stage tarname appdir
    arch="$(uname -m)"
    out="$ROOT/dist/linux"
    mkdir -p "$out"
    # Link against an old glibc so the packages also run on older distributions (a plain
    # build requires the build machine's glibc). Needs cargo-zigbuild and zig.
    local triple="$arch-unknown-linux-gnu" glibc="${GLIBC_VERSION:-2.31}"
    if command -v cargo-zigbuild >/dev/null && command -v zig >/dev/null; then
        say "building release binary ($triple, glibc $glibc)"
        cargo zigbuild --release -p stundo --bin stundo --target "$triple.$glibc"
    else
        echo "cargo-zigbuild/zig missing: building against this machine's glibc" >&2
        say "building release binary ($triple)"
        cargo build --release -p stundo --bin stundo --target "$triple"
    fi
    local bin="$ROOT/target/$triple/release/stundo"

    say "tar.gz"
    stage="$STAGE"
    tarname="Stundo-$VERSION-linux-$arch"
    mkdir -p "$stage/$tarname/share/applications" "$stage/$tarname/share/metainfo"
    install -m755 "$bin" "$stage/$tarname/stundo"
    sed "s/@VERSION@/$VERSION/" packaging/README.txt > "$stage/$tarname/README.txt"
    cp LICENSE "$stage/$tarname/LICENSE"
    cp packaging/linux/$APP_ID.desktop "$stage/$tarname/share/applications/"
    cp packaging/linux/$APP_ID.metainfo.xml "$stage/$tarname/share/metainfo/"
    cp -r packaging/linux/icons "$stage/$tarname/share/"
    tar -C "$stage" -czf "$out/$tarname.tar.gz" "$tarname"

    say "deb"
    command -v cargo-deb >/dev/null || { echo "cargo-deb is missing: cargo install cargo-deb" >&2; exit 1; }
    cargo deb -p stundo --no-build --target "$triple" --output "$out/"

    say "AppImage"
    appdir="$stage/Stundo.AppDir"
    mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/metainfo"
    install -m755 "$bin" "$appdir/usr/bin/stundo"
    cp -r packaging/linux/icons "$appdir/usr/share/"
    cp packaging/linux/$APP_ID.desktop "$appdir/usr/share/applications/"
    cp packaging/linux/$APP_ID.desktop "$appdir/"
    cp packaging/linux/$APP_ID.metainfo.xml "$appdir/usr/share/metainfo/$APP_ID.appdata.xml"
    cp packaging/linux/icons/hicolor/256x256/apps/$APP_ID.png "$appdir/$APP_ID.png"
    ln -s usr/bin/stundo "$appdir/AppRun"
    local tool
    tool="$(appimagetool_path "$arch")"
    # Extract-and-run: works without FUSE (containers, CI).
    ARCH="$arch" APPIMAGETOOL_APP_NAME=Stundo "$tool" --appimage-extract-and-run --no-appstream \
        "$appdir" "$out/Stundo-$VERSION-$arch.AppImage"

    say "done"
    ls -lh "$out"
}

appimagetool_path() {
    local arch="$1" tool="$TOOLS/appimagetool-$1.AppImage"
    if [ ! -x "$tool" ]; then
        mkdir -p "$TOOLS"
        echo "downloading appimagetool to $TOOLS" >&2
        curl -fL --retry 3 -o "$tool.part" \
            "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage" >&2
        chmod +x "$tool.part"
        mv "$tool.part" "$tool"
    fi
    echo "$tool"
}

# --- Windows -----------------------------------------------------------------------------

windows() {
    local target=x86_64-pc-windows-msvc out="$ROOT/dist/windows" stage rc res rcbin
    command -v cargo-xwin >/dev/null || { echo "cargo-xwin is missing: cargo install cargo-xwin" >&2; exit 1; }
    rustup target list --installed | grep -qx "$target" || rustup target add "$target"
    rcbin="$(command -v llvm-rc || ls /usr/bin/llvm-rc-* 2>/dev/null | sort -V | tail -1 || true)"
    [ -n "$rcbin" ] || { echo "llvm-rc is missing (apt install llvm)" >&2; exit 1; }
    mkdir -p "$out"
    stage="$STAGE"

    say "resources (icon, version info)"
    # Windows wants four numbers: 1.0.0 -> 1,0,0,0 (pre-release suffixes dropped).
    local nums
    nums="$(echo "${VERSION%%-*}" | tr . ,),0"
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@VERSION_COMMAS@/$nums/g" packaging/windows/stundo.rc.in > "$stage/stundo.rc"
    cp packaging/windows/stundo.ico "$stage/"
    rc="$stage/stundo.rc"
    res="$stage/stundo.res"
    "$rcbin" /nologo /fo "$res" "$rc"

    say "building $target"
    # The .res goes straight to the linker (lld-link), for the exe only.
    cargo xwin rustc --release --target "$target" -p stundo --bin stundo -- -C "link-arg=$res"
    local exe="$ROOT/target/$target/release/stundo.exe"

    say "zip"
    local name="Stundo-$VERSION-windows-x64"
    mkdir -p "$stage/$name"
    cp "$exe" "$stage/$name/stundo.exe"
    sed "s/@VERSION@/$VERSION/" packaging/README.txt | sed 's/$/\r/' > "$stage/$name/README.txt"
    sed 's/$/\r/' LICENSE > "$stage/$name/LICENSE.txt"
    rm -f "$out/$name.zip"
    (cd "$stage" && zip -qr9 "$out/$name.zip" "$name")
    file "$exe"
    ls -lh "$out"
}

# --- macOS -------------------------------------------------------------------------------

# Over SSH from another machine: sync the sources, build there, copy the DMG back.
macos() {
    local host="${MAC_HOST:-johnny@johnnys-mpb14}" dir="${MAC_DIR:-dev/stundo-mac}"
    say "syncing to $host:$dir"
    ssh "$host" "mkdir -p '$dir'"
    rsync -az --delete \
        --exclude /target --exclude /dist --exclude .claude --exclude .env --exclude .git \
        --exclude android/.gradle --exclude android/.kotlin --exclude android/build \
        --exclude android/app/build --exclude android/local.properties \
        --exclude '*.keystore' --exclude '*.jks' --exclude keystore.properties \
        --exclude ios/build --exclude ios/Stundo.xcodeproj \
        ./ "$host:$dir/"
    say "building on $host"
    local remote="cd '$dir' && scripts/desktop.sh macos-local"
    if [ -n "${MAC_KEYCHAIN_PASSWORD:-}" ]; then
        printf '%s' "$MAC_KEYCHAIN_PASSWORD" | ssh "$host" \
            "security unlock-keychain -p \"\$(cat)\" ~/Library/Keychains/login.keychain-db && $remote"
    else
        ssh "$host" "$remote" </dev/null
    fi
    mkdir -p "$ROOT/dist/macos"
    rsync -a "$host:$dir/dist/macos/Stundo-$VERSION-macos.dmg" "$ROOT/dist/macos/"
    ls -lh "$ROOT/dist/macos"
}

# On the Mac: universal binary, Stundo.app, codesign, DMG (+ notarization if configured).
macos_local() {
    [ "$(uname -s)" = Darwin ] || { echo "macos-local runs on macOS" >&2; exit 1; }
    local out="$ROOT/dist/macos" stage app
    mkdir -p "$out"
    stage="$STAGE"
    export MACOSX_DEPLOYMENT_TARGET=11.0
    local t
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
        rustup target list --installed | grep -qx "$t" || rustup target add "$t"
        say "building $t"
        cargo build --release -p stundo --bin stundo --target "$t"
    done

    say "Stundo.app"
    app="$out/Stundo.app"
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    lipo -create -output "$app/Contents/MacOS/stundo" \
        target/aarch64-apple-darwin/release/stundo target/x86_64-apple-darwin/release/stundo
    lipo -info "$app/Contents/MacOS/stundo"
    local build
    build="$(date -u +%Y%m%d%H%M)"
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUILD@/$build/g" packaging/macos/Info.plist.in > "$app/Contents/Info.plist"
    plutil -lint "$app/Contents/Info.plist"
    printf 'APPL????' > "$app/Contents/PkgInfo"

    local iconset="$stage/Stundo.iconset" src=packaging/macos/stundo-macos-1024.png s
    mkdir -p "$iconset"
    for s in 16 32 128 256 512; do
        sips -z $s $s "$src" --out "$iconset/icon_${s}x${s}.png" >/dev/null
        sips -z $((s * 2)) $((s * 2)) "$src" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o "$app/Contents/Resources/Stundo.icns"

    say "codesign"
    # `identity` is the certificate name (for messages), `key` what codesign gets: the
    # SHA-1 hash, because names with non-ASCII characters don't survive SSH locales.
    local identity="${MAC_SIGN_IDENTITY:-}" key="${MAC_SIGN_IDENTITY:-}" ids kind line
    ids="$(security find-identity -v -p codesigning || true)"
    for kind in "Developer ID Application" "Apple Development"; do
        [ -n "$key" ] && break
        line="$(echo "$ids" | grep "\"$kind: " | head -1 || true)"
        if [ -n "$line" ]; then
            key="$(echo "$line" | awk '{print $2}')"
            identity="$(echo "$line" | sed 's/.*"\(.*\)".*/\1/')"
        fi
    done
    if [ -z "$key" ]; then
        echo "no signing identity: signing ad-hoc (runs only on this Mac)" >&2
        key=-
        identity=ad-hoc
    fi
    echo "identity: $identity ($key)"
    local sign=(codesign --force --options runtime --sign "$key")
    if [ "$key" != - ]; then sign+=(--timestamp); fi
    "${sign[@]}" "$app"
    codesign --verify --strict --verbose=2 "$app"
    codesign -dv "$app" 2>&1 | grep -E "Identifier|Authority|TeamIdentifier|Runtime" || true

    say "DMG"
    local dmg="$out/Stundo-$VERSION-macos.dmg" vol="$stage/dmg"
    mkdir -p "$vol"
    cp -R "$app" "$vol/"
    ln -s /Applications "$vol/Applications"
    rm -f "$dmg"
    hdiutil create -quiet -volname "Stundo $VERSION" -srcfolder "$vol" -fs HFS+ -format UDZO "$dmg"
    if [ "$key" != - ]; then codesign --force --sign "$key" --timestamp "$dmg"; fi

    if [[ "$identity" == "Developer ID Application:"* && -n "${NOTARY_PROFILE:-}" ]]; then
        say "notarizing"
        xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
        xcrun stapler staple "$dmg"
        spctl --assess --type open --context context:primary-signature -v "$dmg" || true
    else
        echo "not notarized (needs a Developer ID Application identity and NOTARY_PROFILE)"
    fi
    ls -lh "$out"
}

case "${1:-}" in
    run) shift; exec cargo run -p stundo --features demo -- "$@" ;;
    linux) linux ;;
    windows) windows ;;
    macos) macos ;;
    macos-local) macos_local ;;
    *)
        sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
        exit 1
        ;;
esac
