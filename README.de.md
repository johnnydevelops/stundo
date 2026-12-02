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

Benötigt Android SDK + NDK, `cargo install cargo-apk` und
`rustup target add aarch64-linux-android`. Dann:

```
scripts/android.sh          # bauen, auf dem verbundenen Gerät installieren, starten
```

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
