<p align="center">
  <img src="assets/banner/banner.png" alt="Stundo: your school timetable. Fast, native, offline." width="100%">
</p>

<p align="center">
  <b>A fast, beautiful app for your WebUntis timetable.</b><br>
  Built in Rust. No web view, no tracking, no ads.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
  <img alt="Android" src="https://img.shields.io/badge/Android-8.0%2B-3ddc84">
  <img alt="iOS" src="https://img.shields.io/badge/iOS-16%2B-lightgrey">
  <img alt="Built in Rust" src="https://img.shields.io/badge/built%20in-Rust-orange">
  <a href="README.de.md"><img alt="Deutsch" src="https://img.shields.io/badge/lies%20mich-Deutsch-black"></a>
</p>

<p align="center">
  <a href="https://apps.apple.com/app/stundo-school-timetable/id6842179634"><img src="assets/badges/app-store.svg" alt="Download on the App Store" height="48"></a>
</p>

---

Stundo shows everything your school puts into WebUntis (timetable, substitutions, homework,
exams, class register, grades, absences) in one quick, native app. It feels familiar if you
know the official app, and adds what students have always been missing: notifications when
lessons change, reminders before exams, a home-screen widget and much more.

<p align="center">
  <img src="assets/screenshots/home.png" width="24%" alt="Home">
  <img src="assets/screenshots/week.png" width="24%" alt="Week">
  <img src="assets/screenshots/day.png" width="24%" alt="Day">
  <img src="assets/screenshots/lesson.png" width="24%" alt="Lesson">
</p>

## Why Stundo?

- **Fast.** Written in Rust and drawn by the GPU, Stundo opens instantly and scrolls at your
  display's full 120 Hz.
- **Everything in one place.** Class register entries, lesson topics, office hours and more:
  no more jumping to the website.
- **Tells you what changed.** Get a notification when a lesson is cancelled, a teacher is
  substituted or a room changes.
- **Never forget an exam.** Reminders two weeks, one week, three days or one day before,
  whichever you choose.
- **Works offline.** Everything you've seen stays available without a connection.
- **Private.** Your login stays encrypted on your device and is only ever sent to your
  school's own WebUntis server.

## Features

**Timetable**
- Week and day view, swipe between weeks and days
- Substitutions, cancellations, room changes and exams at a glance
- Current-time line, past lessons dimmed, holidays and school events
- Timetables of classes, teachers and rooms (if your school allows it)
- Lesson details with lesson topic (Lehrstoff), homework and notes

**School life**
- Homework with a checklist and reminders
- Exams with a countdown and reminders
- Class register entries (Klassenbucheinträge)
- Grades with averages and a grade calculator ("what do I need on the next test?")
- Absences with statistics
- Lesson topic history per subject
- Office hours, messages, messages of the day, school calendar
- Free-room finder

**Comfort**
- Home-screen widget with your current and next lesson (Android)
- Export your timetable and exams to any calendar app
- Several accounts, and parent accounts with switching between children
- Light and dark mode, English and German

## Download

Version 1.0 is out. Get it from the [latest release](https://github.com/johnnydevelops/stundo/releases/latest).

| Platform | Status |
|---|---|
| iOS / iPadOS (with Apple Watch app) | [App Store](https://apps.apple.com/app/stundo-school-timetable/id6842179634) |
| Android | [APK](https://github.com/johnnydevelops/stundo/releases/latest) (Google Play later) |
| Windows, macOS, Linux | [Zip, DMG, AppImage, deb](https://github.com/johnnydevelops/stundo/releases/latest). See the release notes for the first start |

## Signing in

Search for your school, then sign in with your normal WebUntis username and password. You
can also sign in with the **QR code** from your WebUntis profile (Profile → Sharing → Untis
Mobile). Stundo can't do anything the website doesn't allow your account to do: features your
school has switched off stay off.

## FAQ

**Is this the official Untis app?**
No. Stundo is an independent open-source project and is not affiliated with Untis GmbH. It
uses the same interfaces as the WebUntis website in your browser.

**Is my password safe?**
It's stored encrypted with your device's key store (Android Keystore, the iOS Keychain or
your computer's credential manager) and sent only to your school's WebUntis server over
HTTPS. Stundo has no servers of its own and collects no data.

**Why are some sections empty?**
Every school decides what students can see. If your school doesn't publish office hours or
disables messages for students, Stundo shows "Not available for your account".

**Can I help translate Stundo?**
Yes, please! Translations are simple text files; see [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#translations).

## For developers

Stundo is built with Rust and [Slint](https://slint.dev), with a small Kotlin layer on
Android and a few lines of Objective-C on iOS. Building, architecture and API notes are in
**[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)**. Issues and pull requests are welcome.

## License

Stundo is free software under the [GNU GPL v3.0 or later](LICENSE).

*Stundo is not affiliated with, endorsed by or connected to Untis GmbH. "Untis" and
"WebUntis" are trademarks of their respective owners.*
