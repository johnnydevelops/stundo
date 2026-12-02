# Stundo

*[Deutsche Version](README.de.md)*

An unofficial, alternative client for [WebUntis](https://www.untis.com/), **built in Rust for
speed**: natively compiled with a GPU-rendered [Slint](https://slint.dev) UI, no web view and no
JavaScript runtime. It starts instantly and scrolls at the display's full refresh rate (120 Hz).
Runs on Android, with iOS planned.

Goal: everything the WebUntis web client shows, and more, in one fast native app.

## Features

- School search, sign-in with password or WebUntis QR link, session renewal
- Week timetable: substitutions, cancellations, room changes, exams, homework and info
  markers, holidays, current-time line, past lessons dimmed, swipe between weeks
- Lesson details with lesson topic (Lehrstoff), homework, notes and lesson information
- Home: messages of the day, remaining lessons today and tomorrow
- **Class register entries (Klassenbucheinträge)**, homework, exams, grades with averages,
  absences, class services, messages
- Offline: the last data of every view is cached on the device
- Demo mode with fictional data (no account needed)
- English and German, following the system language

## Layout

- `untis-core/`: WebUntis API client (JSON-RPC + REST) and the offline demo backend
- `untis-probe/`: developer CLI for exploring endpoints using credentials from `.env`
- `app/`: Slint UI, built as a desktop binary or an Android APK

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

Needs the Android SDK + NDK and `cargo install cargo-apk`, plus
`rustup target add aarch64-linux-android`. Then:

```
scripts/android.sh          # build, install on the connected device, launch
```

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
