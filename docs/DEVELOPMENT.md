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
it over JNI (`app/src/android/`), iOS in `app/src/ios/` and the desktop in `app/src/desktop/`.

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
since iOS 27). `scripts/ios.sh` wraps XcodeGen, `xcodebuild` and `devicectl`:

```
scripts/ios.sh debug-device <udid>   # Debug build (demo accounts), install, launch
scripts/ios.sh debug-sim [<udid>]    # the same for the Simulator (default: booted)
scripts/ios.sh archive               # Release archive: ios/build/Stundo.xcarchive
scripts/ios.sh export                # App Store .ipa: ios/build/export/Stundo.ipa
```

`export` only writes the `.ipa` (`ios/ExportOptions.plist`: method `app-store-connect`,
destination `export`); upload it with Xcode's Organizer or Transporter. Both `archive` and
`export` use automatic signing with `-allowProvisioningUpdates`, so the Mac needs an Apple
Distribution certificate for the team (or an Xcode account allowed to use cloud-managed
ones). Versions are `MARKETING_VERSION` and `CURRENT_PROJECT_VERSION` in `ios/project.yml`;
raise the build number for every upload.

Upload from Xcode's Organizer (Window → Organizer → Distribute App → App Store Connect)
when the team only has a cloud-managed distribution certificate and the certificate name
contains non-ASCII characters: over SSH, `xcodebuild -exportArchive` then writes the
name into the designated requirement in decomposed Unicode, and App Store Connect rejects
the upload with "Invalid Signature … does not satisfy its designated Requirement".
`scripts/ios.sh archive` puts nothing into Organizer by itself; copy the archive to
`~/Library/Developer/Xcode/Archives/<date>/`.

The `Build Rust` phase (`ios/build-rust.sh`) compiles the static library for the device or
the simulator; the Debug configuration adds the `demo` feature. The project signs with the
team of the official builds; to build on your own device, sign with your team and a bundle
id you own, without editing tracked files:
`STUNDO_TEAM=<team id> STUNDO_BUNDLE=com.example.stundo scripts/ios.sh debug-device <udid>`.
When building over SSH, unlock the login keychain in the same session first, or `codesign`
fails with `errSecInternalComponent`.

The platform layer is `app/src/ios/`: the saved logins are sealed with AES-256-GCM under a
random key kept in the Keychain (service `dev.johnnydevelops.stundo`, account `account-key`,
after first unlock, this device only); reminders are local notifications
(`UNUserNotificationCenter`, shown as banners in the foreground too); files open in the
share sheet. Background change checks, the widget and the QR scanner are not on iOS yet.
`ios/Stundo/PrivacyInfo.xcprivacy` declares no tracking, no collected data, and the
required-reason APIs the Rust code uses (file timestamps C617.1, boot time 35F9.1).

Debug builds read these environment variables (Simulator: `SIMCTL_CHILD_<name>`):
`STUNDO_SCREEN=<screen>` opens the demo account on a screen (this replaces the active
account, so only use it in the Simulator), `STUNDO_TEST_NOTIFY=<seconds>` schedules a test
notification, and `STUNDO_TEST_EXPORT=1` runs the calendar export (with
`STUNDO_SCREEN=settings`).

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

## Microsoft 365 sign-in

Schools that use Microsoft 365 show a "Sign in with Microsoft 365" button
(`untis-core/src/sso.rs` reads `ssoOffice365` from the school's WebUntis start page). Android
and iOS open WebUntis's own Microsoft login in a web view; a script on the school's
WebUntis pages then reads, or creates, the Untis Mobile app credentials
(`/WebUntis/api/profile/access`, `/WebUntis/api/profile/access/app`) and hands the
`untis://setschool` link to the normal QR-code login, so Microsoft is never needed again.
The desktop shows how to copy that link from the WebUntis profile by hand.

Untested end to end: the school used for testing had a misconfigured Microsoft 365 login.

## Translations

UI strings use Slint's `@tr()` and gettext catalogs in
`app/translations/<lang>/LC_MESSAGES/stundo.po` (needs `cargo install slint-tr-extractor`):

```
scripts/po.py merge fr      # create/update the French catalog from the sources
scripts/po.py missing fr    # list untranslated strings
```

## Contributing

Issues and pull requests are welcome. Before opening a pull request, run `cargo fmt` and
`cargo test`, and check that the app still builds for the platforms your change touches.
New user-facing strings go through `@tr()`; add the German translation if you can (see
above), otherwise leave it for a maintainer.

Never commit credentials: `.env`, `android/release.keystore` and
`android/keystore.properties` are gitignored, and debug logs must not print passwords or
session tokens. Screenshots for issues, docs and store listings should use the demo
account, not a real school.
