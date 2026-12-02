# Stundo

*[English version](README.md)*

Ein inoffizieller, alternativer Client für [WebUntis](https://www.untis.com/), **in Rust gebaut,
für maximale Geschwindigkeit**: nativ kompiliert, mit einer GPU-gerenderten
[Slint](https://slint.dev)-Oberfläche, ohne WebView und ohne JavaScript. Die App startet sofort und
scrollt mit der vollen Bildwiederholrate des Displays (120 Hz). Läuft auf Android, iOS ist geplant.

Ziel: alles, was der WebUntis-Webclient anzeigt, und mehr, in einer schnellen nativen App.

## Funktionen

- Schulsuche, Anmeldung mit Passwort oder WebUntis-QR-Link, automatische Sitzungserneuerung
- Wochenstundenplan: Vertretungen, Entfälle, Raumänderungen, Prüfungen, Hinweise auf
  Hausaufgaben und Infos, Ferien, Zeitlinie, vergangene Stunden abgedunkelt, Wischen zwischen Wochen
- Stundendetails mit Lehrstoff, Hausaufgaben, Notizen und Stundeninformation
- Start: Mitteilungen, restliche Stunden heute und morgen
- **Klassenbucheinträge**, Hausaufgaben, Prüfungen, Noten mit Durchschnitt, Abwesenheiten,
  Klassendienste, Nachrichten
- Offline: die zuletzt geladenen Daten jeder Ansicht werden auf dem Gerät gespeichert
- Demo-Modus mit erfundenen Daten (kein Konto nötig)
- Deutsch und Englisch, je nach Systemsprache

## Aufbau

- `untis-core/`: WebUntis-API-Client (JSON-RPC + REST) und Offline-Demo-Backend
- `untis-probe/`: Entwickler-CLI zum Testen der Endpunkte mit Zugangsdaten aus `.env`
- `app/`: Slint-Oberfläche, als Desktop-Programm oder Android-APK

## Entwicklung

Für die Probe-CLI mit einem echten Konto eine `.env` anlegen (wird nicht eingecheckt):

```
UNTIS_SERVER=xyz.webuntis.com
UNTIS_SCHOOL=schul-loginname
UNTIS_USER=...
UNTIS_PASS=...
```

```
cargo run -p untis-probe -- check          # alle Endpunkte, live
cargo run -p untis-probe -- check demo     # dasselbe mit dem Demo-Backend
cargo run -p stundo                        # Desktop-Fenster
```

### Android

Das Gradle-Projekt in `android/` (Kotlin, startet Slint über `NativeActivity`) baut die
Rust-Bibliothek mit [cargo-ndk](https://github.com/bbqsrc/cargo-ndk) für arm64-v8a und x86_64.
Benötigt das Android SDK mit NDK 30.0.14904198 (`ANDROID_HOME`, Standard `~/Android/Sdk`), ein JDK
für Gradle, `cargo install cargo-ndk` und
`rustup target add aarch64-linux-android x86_64-linux-android`.

```
scripts/android.sh                  # Debug-APK (debuggable, `adb shell run-as` geht): bauen, installieren, starten
scripts/android.sh release          # signiertes Release-APK, nicht debuggable
scripts/android.sh [release] build  # nur bauen; `install` baut und installiert
ANDROID_SERIAL=emulator-5556 scripts/android.sh   # Gerät wählen
RUST_ABIS=x86_64 scripts/android.sh               # schneller: nur eine ABI
```

Die APKs liegen in `android/app/build/outputs/apk/<debug|release>/`. Release-Builds brauchen
`android/release.keystore` und `android/keystore.properties` (beide in `.gitignore`, nie
einchecken; Sicherung aufbewahren, App-Updates müssen mit demselben Schlüssel signiert sein):

```
storeFile=release.keystore
storePassword=...
keyAlias=stundo
keyPassword=...
```

Debug-Builds haben Test-Hooks, z. B. die Hintergrundprüfung sofort ausführen, das Widget
hinzufügen oder eine Test-Benachrichtigung planen (Ausgabe in `adb logcat -s stundo`):

```
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action check
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action pin-widget
adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action notify
```

Das App-Icon wird aus `assets/icon/stundo-foreground.svg` erzeugt:
`python3 android/tools/svg2vd.py assets/icon/stundo-foreground.svg android/app/src/main/res`.

### Übersetzungen

Texte nutzen Slints `@tr()` und gettext-Kataloge unter
`app/translations/<sprache>/LC_MESSAGES/stundo.po` (benötigt `cargo install slint-tr-extractor`):

```
scripts/po.py merge fr      # französischen Katalog anlegen/aktualisieren
scripts/po.py missing fr    # fehlende Übersetzungen anzeigen
```

## Lizenz

GPL-3.0-or-later, siehe [LICENSE](LICENSE).

Stundo steht in keiner Verbindung zur Untis GmbH.
