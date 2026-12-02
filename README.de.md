<p align="center">
  <img src="assets/banner/banner.png" alt="Stundo: dein Stundenplan. Schnell, nativ, offline." width="100%">
</p>

<p align="center">
  <b>Eine schnelle, schöne App für deinen WebUntis-Stundenplan.</b><br>
  In Rust gebaut. Ohne WebView, ohne Tracking, ohne Werbung.
</p>

<p align="center">
  <a href="LICENSE"><img alt="Lizenz: GPL-3.0" src="https://img.shields.io/badge/Lizenz-GPL--3.0-blue"></a>
  <img alt="Android" src="https://img.shields.io/badge/Android-8.0%2B-3ddc84">
  <img alt="iOS" src="https://img.shields.io/badge/iOS-16%2B-lightgrey">
  <img alt="In Rust gebaut" src="https://img.shields.io/badge/gebaut%20in-Rust-orange">
  <a href="README.md"><img alt="English" src="https://img.shields.io/badge/read%20me-English-black"></a>
</p>

<p align="center">
  <!-- Point this at https://apps.apple.com/app/id<app id> once the app is live. -->
  <a href="#download"><img src="assets/badges/app-store.svg" alt="Im App Store laden" height="48"></a>
</p>

---

Stundo zeigt alles, was deine Schule in WebUntis einträgt (Stundenplan, Vertretungen,
Hausaufgaben, Prüfungen, Klassenbuch, Noten, Abwesenheiten), in einer schnellen, nativen App.
Wer die offizielle App kennt, findet sich sofort zurecht, und bekommt dazu, was Schülerinnen und
Schülern schon immer gefehlt hat: Benachrichtigungen bei Änderungen, Erinnerungen vor Prüfungen,
ein Homescreen-Widget und vieles mehr.

<p align="center">
  <img src="assets/screenshots/home.png" width="24%" alt="Start">
  <img src="assets/screenshots/week.png" width="24%" alt="Woche">
  <img src="assets/screenshots/day.png" width="24%" alt="Tag">
  <img src="assets/screenshots/lesson.png" width="24%" alt="Stunde">
</p>

## Warum Stundo?

- **Schnell.** In Rust geschrieben und von der Grafikkarte gezeichnet: Stundo startet sofort und
  scrollt mit den vollen 120 Hz deines Displays.
- **Alles an einem Ort.** Klassenbucheinträge, Lehrstoff, Sprechstunden und mehr, ohne Umweg
  über die Website.
- **Sagt dir, was sich ändert.** Eine Benachrichtigung, wenn eine Stunde entfällt, vertreten wird
  oder der Raum wechselt.
- **Keine Prüfung mehr vergessen.** Erinnerungen zwei Wochen, eine Woche, drei Tage oder einen Tag
  vorher, ganz wie du willst.
- **Funktioniert offline.** Alles, was du schon gesehen hast, bleibt ohne Verbindung verfügbar.
- **Privat.** Deine Zugangsdaten bleiben verschlüsselt auf deinem Gerät und gehen nur an den
  WebUntis-Server deiner Schule.

## Funktionen

**Stundenplan**
- Wochen- und Tagesansicht, Wischen zwischen Wochen und Tagen
- Vertretungen, Entfälle, Raumänderungen und Prüfungen auf einen Blick
- Zeitlinie, vergangene Stunden abgedunkelt, Ferien und Schulveranstaltungen
- Stundenpläne von Klassen, Lehrkräften und Räumen (wenn deine Schule es erlaubt)
- Stundendetails mit Lehrstoff, Hausaufgaben und Notizen

**Schulalltag**
- Hausaufgaben mit Checkliste und Erinnerungen
- Prüfungen mit Countdown und Erinnerungen
- Klassenbucheinträge
- Noten mit Durchschnitt und Notenrechner („Welche Note brauche ich in der nächsten Arbeit?“)
- Abwesenheiten mit Statistik
- Lehrstoff-Verlauf pro Fach
- Sprechstunden, Nachrichten, Mitteilungen, Schuljahreskalender
- Suche nach freien Räumen

**Komfort**
- Homescreen-Widget mit aktueller und nächster Stunde (Android)
- Stundenplan und Prüfungen in jede Kalender-App exportieren
- Mehrere Konten, Elternkonten mit Wechsel zwischen Kindern
- Heller und dunkler Modus, Deutsch und Englisch

## Download

Version 1.0 ist da. Lade sie im [neuesten Release](https://github.com/johnnydevelops/stundo/releases/latest) herunter.

| Plattform | Stand |
|---|---|
| iOS / iPadOS | App Store (in Prüfung, Link folgt) |
| Android | [APK](https://github.com/johnnydevelops/stundo/releases/latest) (Google Play später) |
| Windows, macOS, Linux | [Zip, DMG, AppImage, deb](https://github.com/johnnydevelops/stundo/releases/latest). Hinweise zum ersten Start im Release |

## Anmelden

Suche deine Schule und melde dich mit deinem normalen WebUntis-Benutzernamen und Passwort an.
Alternativ geht es mit dem **QR-Code** aus deinem WebUntis-Profil (Profil → Freigaben → Untis
Mobile). Stundo kann nichts, was die Website deinem Konto nicht erlaubt: Funktionen, die deine
Schule abgeschaltet hat, bleiben aus.

## FAQ

**Ist das die offizielle Untis-App?**
Nein. Stundo ist ein unabhängiges Open-Source-Projekt und steht in keiner Verbindung zur Untis
GmbH. Es nutzt dieselben Schnittstellen wie die WebUntis-Website in deinem Browser.

**Ist mein Passwort sicher?**
Es wird mit dem Schlüsselspeicher deines Geräts (Android Keystore, iOS-Schlüsselbund oder die
Anmeldeinformationsverwaltung deines Computers) verschlüsselt gespeichert und nur per HTTPS an
den WebUntis-Server deiner Schule geschickt. Stundo hat keine eigenen Server und
sammelt keine Daten.

**Warum sind manche Bereiche leer?**
Jede Schule entscheidet, was Schüler sehen dürfen. Veröffentlicht deine Schule keine
Sprechstunden oder sperrt Nachrichten für Schüler, zeigt Stundo „Für dein Konto nicht verfügbar“.

**Kann ich beim Übersetzen helfen?**
Sehr gern! Übersetzungen sind einfache Textdateien, siehe
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#translations).

## Für Entwickler

Stundo ist mit Rust und [Slint](https://slint.dev) gebaut, mit einer kleinen Kotlin-Schicht
für Android und ein paar Zeilen Objective-C für iOS. Bauen, Architektur und API-Notizen stehen in
**[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)** (Englisch). Issues und Pull Requests sind
willkommen.

## Lizenz

Stundo ist freie Software unter der [GNU GPL v3.0 oder später](LICENSE).

*Stundo steht in keiner Verbindung zur Untis GmbH und wird von ihr weder unterstützt noch
empfohlen. „Untis“ und „WebUntis“ sind Marken ihrer jeweiligen Inhaber.*
