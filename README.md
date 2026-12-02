# Stundo

*[Deutsche Version](README.de.md)*

An unofficial, alternative client for [WebUntis](https://www.untis.com/), **built in Rust for
speed**: natively compiled with a GPU-rendered [Slint](https://slint.dev) UI, no web view and no
JavaScript runtime. It starts instantly and scrolls at the display's full refresh rate (120 Hz).
Runs on Android, with iOS planned.

Goal: everything the WebUntis web client shows, and more, in one fast native app.

## Features

**Timetable**
- Week and day view (tap a weekday), live swipe between weeks/days, 120 Hz
- Substitutions styled like the official app (teal outline + chip, original teacher crossed
  out), cancellations, room changes, exams, homework/info markers, holidays, school events
- Current-time line, past lessons dimmed, overlapping lessons side by side
- Timetables of classes, teachers and rooms (as far as the school allows)
- Lesson details: Lehrstoff, homework given and due, notes, lesson information

**Everything else WebUntis has, natively**
- Class register entries (Klassenbucheinträge), homework, exams, grades, absences,
  class services, office hours, messages with attachments, messages of the day,
  school calendar

**Beyond the official app**
- Notifications for substitutions, cancellations, room changes and new exams
- Home-screen widget with the current/next lesson
- Homework checklist and homework reminders
- Exam reminders with configurable lead times (2 weeks … 1 day) and an exam countdown
- Lehrstoff history per subject
- Grade calculator: averages, "what mark do I need", what-if marks
- Absence statistics, free-room finder, calendar export (.ics)
- Several accounts, parent accounts with child switching
- Offline cache, login encrypted with the Android Keystore
- Demo mode with fictional data (no account needed), English and German

## Layout

- `untis-core/`: WebUntis API client (JSON-RPC + REST) and the offline demo backend
- `untis-probe/`: developer CLI for exploring endpoints using credentials from `.env`
- `app/`: Slint UI, built as a desktop binary or an Android APK
- `android/`: Gradle project (Kotlin: widget, notifications, background sync, Keystore, QR scanner) that packages the Rust library

## Development

Create `.env` (gitignored) to use the probe CLI against a real account:

```
UNTIS_SERVER=xyz.webuntis.com
UNTIS_SCHOOL=school-login-name
UNTIS_USER=...
UNTIS_PASS=...
```

```
cargo run -p untis-probe -- check          # every typed endpoint, live
cargo run -p untis-probe -- check demo     # same against the demo backend
cargo run -p stundo                        # desktop window
```

### Android

The Gradle project in `android/` (Kotlin, launches Slint through `NativeActivity`) builds the
Rust library with [cargo-ndk](https://github.com/bbqsrc/cargo-ndk) for arm64-v8a and x86_64.
Needs the Android SDK with NDK 30.0.14904198 (`ANDROID_HOME`, default `~/Android/Sdk`), a JDK
for Gradle, `cargo install cargo-ndk` and
`rustup target add aarch64-linux-android x86_64-linux-android`.

```
scripts/android.sh                  # debug APK (debuggable, `adb shell run-as` works): build, install, launch
scripts/android.sh release          # signed release APK, not debuggable
scripts/android.sh [release] build  # only build; `install` builds and installs
ANDROID_SERIAL=emulator-5556 scripts/android.sh   # pick the device
RUST_ABIS=x86_64 scripts/android.sh               # faster: one ABI only
```

APKs end up in `android/app/build/outputs/apk/<debug|release>/`. Release builds need
`android/release.keystore` and `android/keystore.properties` (both gitignored, never commit
them; keep a backup, an app update must be signed with the same key):

```
storeFile=release.keystore
storePassword=...
keyAlias=stundo
keyPassword=...
```

Debug builds have test hooks, e.g. run the background check once now, add the widget or
schedule a test notification (results in `adb logcat -s stundo`):

```
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action check
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action pin-widget
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action notify
```

The launcher icon is generated from `assets/icon/stundo-foreground.svg`:
`python3 android/tools/svg2vd.py assets/icon/stundo-foreground.svg android/app/src/main/res`.

### Translations

UI strings use Slint's `@tr()` and gettext catalogs in
`app/translations/<lang>/LC_MESSAGES/stundo.po` (needs `cargo install slint-tr-extractor`):

```
scripts/po.py merge fr      # create/update the French catalog from the sources
scripts/po.py missing fr    # list untranslated strings
```

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).

Stundo is not affiliated with Untis GmbH.
