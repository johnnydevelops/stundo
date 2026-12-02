# UntisX

An unofficial, alternative client for [WebUntis](https://www.untis.com/), written in Rust with a
[Slint](https://slint.dev) UI for Android and iOS.

Goal: show everything the WebUntis web client shows (timetable, Klassenbuch entries, homework,
exams, absences, messages, …) in a fast native app.

## Layout

- `untis-core/`: WebUntis API client (JSON-RPC + REST), platform-independent
- `untis-probe/`: developer CLI for exploring endpoints using credentials from `.env`
- `app/`: Slint UI, built as a desktop binary or an Android APK

## Development

Create `.env` (gitignored):

```
UNTIS_SERVER=xyz.webuntis.com
UNTIS_SCHOOL=school-login-name
UNTIS_USER=...
UNTIS_PASS=...
```

```
cargo run -p untis-probe -- login
cargo run -p untis-probe -- bearer /WebUntis/api/rest/view/v1/app/data
```

### Android

Needs the Android SDK + NDK and `cargo install cargo-apk`, plus
`rustup target add aarch64-linux-android`. Then:

```
scripts/android.sh          # build, install on the connected device, launch
```

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).

Not affiliated with Untis GmbH.
