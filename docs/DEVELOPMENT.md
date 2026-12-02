# Developing Stundo

Stundo is a Cargo workspace with a native UI in [Slint](https://slint.dev) and thin
platform layers for Android (Kotlin) and iOS (Objective-C stub).

| Path | What it is |
|---|---|
| `untis-core/` | WebUntis API client (JSON-RPC + REST) and the offline demo backend |
| `untis-probe/` | Developer CLI for exploring endpoints with credentials from `.env` |
| `app/` | The app (crate `stundo`): Slint UI (`app/ui`), controller, view models, persistence |
| `android/` | Gradle project: packages the Rust library; Kotlin for widget, notifications, background sync, Keystore, QR scanner |
| `ios/` | XcodeGen spec + `main.m` that hands control to Rust; builds the Rust static library in a build phase |
| `assets/` | Icon and banner sources |

The UI talks to the OS through `app/src/platform.rs` (`Platform` trait): Android implements
it over JNI (`app/src/android/`); desktop and iOS currently use the fallback.

## Getting started

```
cargo run -p stundo                        # desktop window (Linux/macOS/Windows)
cargo test                                 # all tests
```

Demo accounts ("Try demo", "Parent demo") exist only in developer builds: debug builds, or any
build with `--features demo` (`cargo run -p stundo --features demo`). Release builds never show
them.

To explore the API against a real account, create `.env` (gitignored):

```
UNTIS_SERVER=xyz.webuntis.com
UNTIS_SCHOOL=school-login-name
UNTIS_USER=...
UNTIS_PASS=...
```

```
cargo run -p untis-probe -- check          # every typed endpoint, live
cargo run -p untis-probe -- check demo     # same against the demo backend
cargo run -p untis-probe -- get /WebUntis/api/... key=value
```

## Android

The Gradle project in `android/` launches Slint through `NativeActivity` and builds the Rust
library with [cargo-ndk](https://github.com/bbqsrc/cargo-ndk) for arm64-v8a and x86_64.
Needs the Android SDK with NDK 30.0.14904198 (`ANDROID_HOME`, default `~/Android/Sdk`), a JDK
for Gradle, `cargo install cargo-ndk` and
`rustup target add aarch64-linux-android x86_64-linux-android`.

```
scripts/android.sh                  # debug APK (debuggable, demo accounts): build, install, launch
scripts/android.sh release          # signed release APK
scripts/android.sh [release] build  # only build; `install` builds and installs
ANDROID_SERIAL=emulator-5554 scripts/android.sh   # pick the device
RUST_ABIS=x86_64 scripts/android.sh               # faster: one ABI only
```

APKs end up in `android/app/build/outputs/apk/<debug|release>/`. Release builds need
`android/release.keystore` and `android/keystore.properties` (both gitignored; never commit
them and keep a backup, since every update must be signed with the same key):

```
storeFile=release.keystore
storePassword=...
keyAlias=stundo
keyPassword=...
```

Debug builds have test hooks (results in `adb logcat -s stundo`):

```
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action check
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action pin-widget
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action notify
```

The launcher icon is generated from `assets/icon/stundo-foreground.svg`:
`python3 android/tools/svg2vd.py assets/icon/stundo-foreground.svg android/app/src/main/res`.

## iOS

Needs a Mac with Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and
`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`. The app renders with Skia on
Metal and adopts the UIScene lifecycle through Slint's `SlintWindowSceneDelegate` (required
since iOS 27).

```
cd ios && xcodegen                         # creates Stundo.xcodeproj (not committed)
xcodebuild -project Stundo.xcodeproj -scheme Stundo -configuration Debug \
  -destination "id=<device-udid>" -derivedDataPath build -allowProvisioningUpdates build
xcrun devicectl device install app --device <device-udid> build/Build/Products/Debug-iphoneos/Stundo.app
xcrun devicectl device process launch --device <device-udid> dev.johnnydevelops.stundo
```

The `Build Rust` phase (`ios/build-rust.sh`) compiles the static library for the device or
the simulator; the Debug configuration adds the `demo` feature. Set your team in
`ios/project.yml` (`DEVELOPMENT_TEAM`). Over SSH, unlock the login keychain in the same
session before building, or `codesign` fails with `errSecInternalComponent`.

## Desktop

The desktop app (Windows, Linux, macOS) is the binary in `app/src/main.rs`. It installs the
desktop `Platform` from `app/src/desktop/`:

- Login: sealed with AES-256-GCM; the 32-byte key is kept in the OS credential store
  (Windows Credential Manager, macOS Keychain, Secret Service on Linux; service
  `dev.johnnydevelops.stundo`, user `account-key`). Without a credential store (e.g. Linux
  without GNOME Keyring/KWallet) the accounts file is kept unencrypted, with a warning in the
  log. `STUNDO_NO_KEYRING=1` forces that fallback.
- Reminders and change notifications: native notifications, scheduled in-process, so only
  while the app runs. Background sync checks for changes every N minutes while it runs.
- Files and links open with the system handler (`xdg-open`, `open`, `explorer.exe`); exports
  go to the Downloads folder.
- Rendering: OpenGL (femtovg); Slint falls back to its software renderer when OpenGL fails
  to initialize, and `STUNDO_RENDERER=software` forces it (VMs, remote desktops, Wine).
- Data folder: `~/.local/share/stundo` (Linux), `~/Library/Application Support/dev.johnnydevelops.Stundo`
  (macOS), `%APPDATA%\johnnydevelops\Stundo\data` (Windows); `UNTISX_DATA_DIR` overrides it.

```
scripts/desktop.sh run          # cargo run --features demo
scripts/desktop.sh linux        # dist/linux: .tar.gz, .deb (cargo-deb), .AppImage
scripts/desktop.sh windows      # dist/windows: portable .zip, cross-built with cargo-xwin
scripts/desktop.sh macos        # dist/macos: .dmg, built on the Mac over SSH
```

- Linux needs `cargo install cargo-deb`; appimagetool is downloaded to
  `~/.cache/stundo-build-tools`. The binary links against the build machine's glibc, so build
  release packages on the oldest distribution you want to support.
- Windows needs `cargo install cargo-xwin`, `rustup target add x86_64-pc-windows-msvc` and
  `llvm-rc` (package `llvm`). The icon and version info come from `packaging/windows/`
  (compiled with llvm-rc and passed to the linker). Release builds have no console window;
  debug builds keep it for logs. The exe is not code-signed, so SmartScreen warns on first
  start.
- macOS: `macos` rsyncs the tree to `MAC_HOST:MAC_DIR` (default `johnny@johnnys-mpb14:dev/stundo-mac`)
  and runs `scripts/desktop.sh macos-local` there: universal binary (arm64 + x86_64),
  `Stundo.app` (bundle id `dev.johnnydevelops.stundo.mac`), codesign, DMG. Set
  `MAC_KEYCHAIN_PASSWORD` to unlock the login keychain in the same SSH session. It signs with
  a "Developer ID Application" identity if one exists (else "Apple Development", which only
  runs on your own Macs); with `NOTARY_PROFILE` (`xcrun notarytool store-credentials`) the
  DMG is notarized and stapled.

Developer builds (`--features demo`) have a test hook: `STUNDO_TEST_NOTIFY=10 scripts/desktop.sh run`
shows a notification through the desktop platform 10 seconds after start. `RUST_LOG=info`
shows what the platform does (key store, notifications, background checks).

## Translations

UI strings use Slint's `@tr()` and gettext catalogs in
`app/translations/<lang>/LC_MESSAGES/stundo.po` (needs `cargo install slint-tr-extractor`):

```
scripts/po.py merge fr      # create/update the French catalog from the sources
scripts/po.py missing fr    # list untranslated strings
```

## Commits

Use your GitHub noreply address. Release builds and signing keys never go into the repository.
