# Developing Stundo

Stundo is a Cargo workspace with a native UI in [Slint](https://slint.dev) and thin
platform layers for Android (Kotlin) and iOS (Objective-C stub).

| Path | What it is |
|---|---|
| `untis-core/` | WebUntis API client (JSON-RPC + REST) and the offline demo backend |
| `untis-probe/` | Developer CLI for exploring endpoints with credentials from `.env` |
| `app/` | The app (crate `stundo`): Slint UI (`app/ui`), controller, view models, persistence |
| `android/` | Gradle project: packages the Rust library; Kotlin for widget, notifications, background sync, Keystore, QR scanner |
| `android/wear/` | Wear OS companion app (Kotlin, Compose): lessons, homework, exams, tile, complication; gets `watch.json` from the phone |
| `ios/` | XcodeGen spec + `main.m` that hands control to Rust; builds the Rust static library in a build phase |
| `ios/StundoWatch*/` | Apple Watch companion app (SwiftUI) and its WidgetKit complications; gets `watch.json` from the iPhone |
| `assets/` | Icon and banner sources |

The phone app hands a snapshot for the watch apps (`watch.json`, see `app/src/watch.rs`) to the
watch whenever today's data changes; the watches never log in themselves.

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

## Wear OS

`android/wear` is a companion app for Wear OS 3+ (minSdk 30): plain Kotlin with Jetpack
Compose for Wear OS (Material 3), a tile and a complication data source. It has no Rust and
never talks to WebUntis; it shows the latest snapshot the phone sent.

| File (`android/wear/src/main/kotlin/dev/johnnydevelops/stundo/`) | What it does |
|---|---|
| `Snapshot.kt` | Parses `watch.json` leniently; works out "now/next" (`agendaAt`) and the lesson boundaries from the watch's clock |
| `Store.kt` | Keeps the snapshot in the watch's `filesDir/watch.json` (atomic replace), refreshes tile and complications |
| `DataLayerService.kt` | `WearableListenerService` for the Data Layer item `/stundo/watch`; `fetch()` pulls the current item on app start |
| `MainActivity.kt` | Three pages: lessons (today, or the next school day once today is over), homework by due date, exams with a countdown |
| `LessonTileService.kt` | Tile: current/next lesson large, the next three below |
| `LessonComplicationService.kt` | Complication: `SHORT_TEXT`, `LONG_TEXT`, `RANGED_VALUE` (progress through the lesson) |

### How the watch gets its data

1. Rust writes `<filesDir>/watch.json` on the phone (`app/src/watch.rs`) and calls
   `Bridge.refreshWidget()`; the background check (`SyncWorker`) rewrites it too.
2. Both call `WatchSync.push()` (phone, `android/app`), which puts the file's bytes as the
   Data Layer item `/stundo/watch` (urgent), unless they equal the last bytes it sent.
   Without Play Services or the Wear OS app the put fails and is only logged.
3. Play Services delivers the item to `DataLayerService` on the watch, which saves it and
   asks for a tile and complication update. The app also reads the current item when it
   starts, in case the listener missed one.

The Data Layer only connects apps with the same application id and signing key, so the
watch app is `dev.johnnydevelops.stundo` too and both modules share version and release key
(root `android/build.gradle.kts`). Play needs a distinct version code for every upload of
the same app, so give one of them a different `versionCode` before uploading both for the
same release.

The tile and the complication answer with a timeline: one entry per stretch between lesson
starts, lesson ends and midnights, each laid out for its own start time. They switch lessons
on time even when neither the watch app nor the phone runs. The tile also asks to be rebuilt
every two hours, complications every hour (`UPDATE_PERIOD_SECONDS`), as a safety net. The
app recomputes "now" every minute. A snapshot older than 24 hours shows "Updated … ago" in
the app.

### Build and run

Needs the Android SDK with platform 36 (no NDK, no Rust); same `ANDROID_HOME` and
`JAVA_HOME` as the phone app. Wear Compose stays on 1.6.x: 1.7 needs compileSdk 37.

```
scripts/wear.sh                    # debug APK: build, install, launch
scripts/wear.sh release            # signed release APK (keystore.properties, as for the phone)
scripts/wear.sh [release] build    # only build; `install` builds and installs
ANDROID_SERIAL=emulator-5556 scripts/wear.sh   # pick the watch
```

The APK ends up in `android/wear/build/outputs/apk/<debug|release>/wear-<variant>.apk`. Both
modules build with `cd android && ./gradlew :wear:assembleDebug :app:assembleDebug`.

To test the real sync, install the phone app on a phone (or a phone emulator with Play
Store) paired to the watch through the Wear OS app, signed with the same key (both debug,
or both release). `adb logcat -s stundo` on either side shows the snapshot going out
(`watch: snapshot put`) and coming in (`snapshot saved`).

### Debug hooks

Debug builds of the watch app have their own `DebugReceiver` (a separate APK from the
phone's, same component name):

```
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action sample
```

| Action | Effect |
|---|---|
| `sample` | Saves the bundled snapshot (`android/wear/src/debug/assets/sample-watch.json`) with its first day moved to today |
| `live` | Like `sample`, and moves the times so that today's second lesson started 10 minutes ago (`--ei ago <minutes>` for another offset, e.g. `--ei ago 44` to watch the tile flip a minute later) |
| `stale` | Like `sample`, but taken two days ago ("Updated 2 days ago") |
| `clear` | Deletes the snapshot (empty state) |
| `fetch` | Reads the current Data Layer item |
| `refresh` | Requests a tile and complication update |

### Emulator

Create a round Wear OS AVD once (Wear OS 6.1 image) and boot it:

```
sdkmanager "system-images;android-36.1;android-wear-signed;arm64-v8a" "emulator" "platform-tools"
avdmanager create avd -n wear_round -d wearos_large_round \
    -k "system-images;android-36.1;android-wear-signed;arm64-v8a"
emulator -avd wear_round            # add -no-window -no-audio to run it headless
scripts/wear.sh
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action live
```

Show the tile without swiping (index 0 is the first tile in the carousel):

```
adb shell am broadcast -a com.google.android.wearable.app.DEBUG_SURFACE \
    --es operation add-tile --ecn component dev.johnnydevelops.stundo/.LessonTileService
adb shell am broadcast -a com.google.android.wearable.app.DEBUG_SYSUI \
    --es operation show-tile --ei index 0
```

`adb logcat -s stundo` logs every tile request (`tile requested: N timeline entries`); a
flip at a lesson boundary happens without one.

For a complication, long-press the watch face → edit (pencil) → complications page → tap
a slot → "Next lesson, Stundo". The emulator's default face (Offhand, a Watch Face Format
face) prefers `RANGED_VALUE` in both slots, so it shows the room with a progress ring;
`DEBUG_SURFACE set-complication` does not work with that face ("Watch face package is not
installed").

Per-app language for testing the German strings:
`adb shell cmd locale set-app-locales dev.johnnydevelops.stundo --locales de-DE`, then
`adb shell am force-stop dev.johnnydevelops.stundo` (reset with `--locales ""`).

To pair the emulator with a phone emulator (Play Store image) for the Data Layer, use
Android Studio's Device Manager → "Pair Wearable", or forward the port by hand
(`adb -s <phone> forward tcp:5601 tcp:5601`) and pair in the Wear OS app on the phone.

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

## watchOS

The Apple Watch app shows today's lessons (or the next school day's once today is over),
open homework and upcoming exams, plus complications with the current or next lesson. It
never logs in itself: it renders the latest snapshot from the iPhone and works out "now"
and "next" from the watch's own clock, so it stays right between syncs.

**Data path.** The phone app writes `<data dir>/watch.json` (`app/src/watch.rs`, format
version `v` 1) and then calls `stundo_watch_sync(path)` from `refresh_widget`
(`app/src/ios/platform.rs`). `ios/Stundo/WatchBridge.m` implements it: `main.m` calls
`stundo_watch_activate()` before `stundo_ios_main()`, which activates `WCSession` (if
supported) with a delegate that lives for the whole process. `stundo_watch_sync` can be
called on any thread; it remembers the path and, once the session is activated, a watch is
paired and the watch app is installed, sends the file's bytes with
`updateApplicationContext:@{@"watch": data}`. Unchanged snapshots are skipped; the
remembered path is sent again when activation completes or the watch state changes (watch
app installed, other watch paired). The application context only keeps the latest
snapshot, and the watch gets it whenever it next connects.

On the watch, `WatchStore` (`ios/StundoWatch/WatchStore.swift`) receives the context
(and reads `receivedApplicationContext` at launch), decodes it leniently (unknown fields
ignored, missing ones defaulted), saves it as `watch.json` in the App Group
`group.<iPhone bundle id>` (`group.dev.johnnydevelops.stundo`) and calls
`WidgetCenter.shared.reloadAllTimelines()`.

**Targets** (all in `ios/project.yml`):

- `Stundo` (iOS) links `WatchConnectivity.framework` and embeds the watch app in
  `Stundo.app/Watch`.
- `StundoWatch`: single-target SwiftUI watch app, watchOS 10.0+, bundle id
  `<iPhone bundle id>.watchkitapp` (`WKApplication`, `WKCompanionAppBundleIdentifier`
  in `ios/StundoWatch/Info.plist`, merged with Xcode's generated keys). Pages: Today,
  Homework (grouped by due date), Exams (with a countdown in days).
- `StundoWatchWidgets`: WidgetKit extension embedded in the watch app, bundle id
  `<iPhone bundle id>.watchkitapp.widgets`. Families `accessoryRectangular` (current or
  next lesson with room and time, then the following one), `accessoryCircular` (progress
  ring of the running lesson, else the next start time), `accessoryInline`
  ("Physik · PH1 · 10:45") and `accessoryCorner`. The timeline has an entry at every
  lesson start and end (and every midnight) in the snapshot, so complications flip
  without the phone.
- `ios/StundoWatchShared/` is compiled into both watch targets: the Codable model, the
  day selection and now/next logic (`Schedule.swift`), the App Group store, the
  complication views and `Localizable.xcstrings` (English and German).

The bundle ids and the App Group derive from the `STUNDO_BUNDLE_ID` build setting, which
`scripts/ios.sh` sets from `STUNDO_BUNDLE`, so builds with your own team and bundle id
keep working (your team must be able to register `group.<your bundle id>`). Both watch
targets carry the App Group entitlement; without it (unsigned builds) the app falls back
to its own Application Support directory and the complications see no data.

**Build and run.** `scripts/ios.sh debug-sim` and `debug-device` build the watch app along
with the iPhone app. For the watch alone:

```
scripts/ios.sh watch-sim [<udid>]   # Debug build for the watchOS Simulator, install, launch
                                    # (default: a booted watch, else the first available)
```

or `xcodebuild -project ios/Stundo.xcodeproj -scheme StundoWatch -destination
'generic/platform=watchOS Simulator' build` (the scheme builds the companion iOS app too,
including Rust). Pick the platform with `-destination` only: `-sdk iphonesimulator` (or
`watchsimulator`) applies to every target in the build, so the embedded watch app (or the
iPhone app's Rust phase) is built for the wrong platform and fails. To test WatchConnectivity end to end, create a paired iPhone and Apple
Watch Simulator (`xcrun simctl pair <watch udid> <phone udid>`), install both apps and open
the demo account on the phone (`SIMCTL_CHILD_STUNDO_SCREEN=today`).

**Debug hooks** (Debug builds only; Simulator: `SIMCTL_CHILD_<name>` with
`xcrun simctl launch`):

- `STUNDO_WATCH_SAMPLE=1` ignores the phone and loads the bundled sample snapshot
  (`ios/StundoWatch/Debug/sample-watch.json`, left out of Release builds) with its dates
  moved so the first day is today; it is saved to the App Group, so the complications show
  it too. `STUNDO_WATCH_SAMPLE=stale` makes it three days old (shows "Updated … ago").
- `STUNDO_WATCH_NOW=HH:MM` moves the app's clock to today at that time (it keeps ticking),
  e.g. to show a running lesson.
- `STUNDO_WATCH_SCREEN=today|homework|exams|complications` opens that page;
  `complications` is a Debug-only page that renders the complication views in the app.

Example: `SIMCTL_CHILD_STUNDO_WATCH_SAMPLE=1 SIMCTL_CHILD_STUNDO_WATCH_NOW=10:50 xcrun
simctl launch --terminate-running-process <udid> dev.johnnydevelops.stundo.watchkitapp`.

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
scripts/desktop.sh macos        # dist/macos: .dmg, built on a Mac (also works over SSH)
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
