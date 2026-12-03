# App Store listing

Submit the latest build for review (1.0.0 builds 2 and 3 were for 1.0.0; 1.1.0 starts at build 4).
1.0.0 was never released: its review was cancelled and the version became 1.1.0, so 1.1.0 is
the first public version and "What's New" only applies from the next one.

Signing without an Apple account in Xcode: create IOS_APP_STORE profiles (manual, with the
Apple Distribution certificate) for the app, `.watchkitapp` and `.watchkitapp.widgets`
through the App Store Connect API, install them, and export with `signingStyle` manual and
those profiles. Upload with `xcrun altool --upload-app` and the API key. The App Store needs
Apple Watch screenshots (416×496 from the watch Simulator) since the app has a watch app.

Copy these into App Store Connect. Character limits are Apple's.

## Both languages

| Field | Value |
|---|---|
| Bundle ID | `dev.johnnydevelops.stundo` |
| SKU | `stundo` |
| Primary category | Education |
| Secondary category | Productivity |
| Price | Free |
| Privacy Policy URL | https://github.com/johnnydevelops/stundo/blob/main/PRIVACY.md |
| Support URL | https://github.com/johnnydevelops/stundo/issues |
| Marketing URL | https://github.com/johnnydevelops/stundo |
| Copyright | 2026 João Schmitz |
| App Privacy | Data Not Collected |
| Age rating | All answers "None" / "No" → 4+ |

## English (U.S.)

**Name** (30): `Stundo: School Timetable`

**Subtitle** (30): `Fast WebUntis timetable app`

**Promotional text** (170):
Your WebUntis timetable, homework, exams and class register in one fast app. Built in Rust: opens instantly, scrolls at 120 Hz, works offline.

**Keywords** (100, comma-separated, no spaces):
`webuntis,untis,timetable,school,homework,exams,grades,substitution,schedule,student,class,register`

**Description** (4000):
```
Stundo is a fast, beautiful app for your school's WebUntis timetable. It shows everything your school puts into WebUntis, and adds what students have always been missing.

FAST
Stundo is built in Rust and drawn by the GPU. It opens instantly and scrolls at your display's full 120 Hz.

YOUR TIMETABLE
• Week and day view, swipe between weeks and days
• Substitutions, cancellations, room changes and exams at a glance
• Current-time line, past lessons dimmed, holidays and school events
• Timetables of classes, teachers and rooms (if your school allows it)
• Lesson details with lesson topic, homework and notes

SCHOOL LIFE
• Homework with a checklist and reminders
• Exams with a countdown and reminders: two weeks, one week, three days or one day before, as you choose
• Class register entries
• Grades with averages and a grade calculator: "what do I need on the next test?"
• Absences with statistics
• Office hours, messages, school calendar, free rooms

SIGN IN YOUR WAY
• Username and password, the QR code from your WebUntis profile, or Microsoft 365 (if your school uses it)
• Several accounts, and parent accounts with switching between children

PRIVATE
Your login is stored encrypted on your device and is only ever sent to your school's WebUntis server. Stundo has no servers of its own, no ads and no tracking. It's open source (GPL-3.0).

Stundo is an independent app and is not affiliated with Untis GmbH. It can only show what your school makes available to your account in WebUntis.
```

**What's New** (version 1.1.0):

```
• New Apple Watch and Wear OS apps (beta): timetable, homework and exams on your wrist, with complications and a tile
• For teachers (beta): class register with attendance, entries, lesson topic, homework, grades and exams
• Stundo now speaks 24 more languages
• Substitutions without a replacement teacher show the teacher crossed out; layout fixes on tablets and Android
```

## German

**Name** (30): `Stundo: Stundenplan`

**Subtitle** (30): `Schneller WebUntis-Stundenplan`

**Promotional text** (170):
Stundenplan, Hausaufgaben, Prüfungen und Klassenbuch aus WebUntis in einer schnellen App. In Rust gebaut: startet sofort, scrollt mit 120 Hz, funktioniert offline.

**Keywords** (100):
`webuntis,untis,stundenplan,schule,hausaufgaben,prüfungen,noten,vertretung,klassenbuch,schüler`

**Description** (4000):
```
Stundo ist eine schnelle, schöne App für den WebUntis-Stundenplan deiner Schule. Sie zeigt alles, was deine Schule in WebUntis einträgt, und bringt mit, was Schülerinnen und Schülern schon immer gefehlt hat.

SCHNELL
Stundo ist in Rust geschrieben und wird von der Grafikkarte gezeichnet. Die App startet sofort und scrollt mit den vollen 120 Hz deines Displays.

DEIN STUNDENPLAN
• Wochen- und Tagesansicht, Wischen zwischen Wochen und Tagen
• Vertretungen, Entfälle, Raumänderungen und Prüfungen auf einen Blick
• Zeitlinie, vergangene Stunden abgedunkelt, Ferien und Schulveranstaltungen
• Stundenpläne von Klassen, Lehrkräften und Räumen (wenn deine Schule es erlaubt)
• Stundendetails mit Lehrstoff, Hausaufgaben und Notizen

SCHULALLTAG
• Hausaufgaben mit Checkliste und Erinnerungen
• Prüfungen mit Countdown und Erinnerungen: zwei Wochen, eine Woche, drei Tage oder einen Tag vorher, wie du willst
• Klassenbucheinträge
• Noten mit Durchschnitt und Notenrechner: „Welche Note brauche ich in der nächsten Arbeit?“
• Abwesenheiten mit Statistik
• Sprechstunden, Nachrichten, Schuljahreskalender, freie Räume

ANMELDEN, WIE DU WILLST
• Benutzername und Passwort, der QR-Code aus deinem WebUntis-Profil oder Microsoft 365 (wenn deine Schule es nutzt)
• Mehrere Konten, Elternkonten mit Wechsel zwischen Kindern

PRIVAT
Deine Anmeldung wird verschlüsselt auf deinem Gerät gespeichert und nur an den WebUntis-Server deiner Schule geschickt. Stundo hat keine eigenen Server, keine Werbung und kein Tracking. Die App ist Open Source (GPL-3.0).

Stundo ist eine unabhängige App und steht in keiner Verbindung zur Untis GmbH. Sie kann nur anzeigen, was deine Schule deinem Konto in WebUntis freigibt.
```

**Neuerungen** (Version 1.1.0):

```
• Neue Apps für Apple Watch und Wear OS (Beta): Stundenplan, Hausaufgaben und Prüfungen am Handgelenk, mit Komplikationen und Kachel
• Für Lehrkräfte (Beta): Klassenbuch mit Anwesenheit, Einträgen, Lehrstoff, Hausaufgaben, Noten und Prüfungen
• Stundo gibt es jetzt in 24 weiteren Sprachen
• Vertretungen ohne Ersatzlehrkraft zeigen die Lehrkraft durchgestrichen; Layout-Korrekturen auf Tablets und Android
```

## App Review information

**Sign-in required:** yes. Leave username/password empty and put this in **Notes**:

```
Stundo is a client for WebUntis, the timetable system schools use. Using it requires an account at a school, which reviewers don't have, so the app includes a demo school with generated data:

1. On the first screen, type "Stundo Demo" into the school search.
2. Tap "Try demo" (student) or "Parent demo" (parent account with two children).

The demo shows every feature with made-up data and needs no network connection. Stundo has no servers of its own; with a real account it talks only to the school's WebUntis server.
```

Contact: your name, email and phone number (only Apple sees them).

## TestFlight

**Beta App Description** (external testing):
```
Stundo is a fast app for your school's WebUntis timetable: week and day views, substitutions, homework with reminders, exams, class register, grades and more. Sign in with your school account, or search for the school "Stundo Demo" to try it with made-up data.
```

**What to Test** (per build):
```
Everything is new: sign in with your school, check that your timetable, homework, exams, grades and class register match WebUntis, and try reminders and the calendar export. Please report anything that looks wrong via "Send Beta Feedback" (take a screenshot in TestFlight) or at https://github.com/johnnydevelops/stundo/issues.
```

**Feedback email:** your email. **Review notes:** same as App Review above ("Stundo Demo").
