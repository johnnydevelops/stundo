# Stundo 1.1.0 plan

Kept in the repository so the plan travels with the code (any machine, any session).
Tick items off as they land.

## 1. Watch apps (in progress)

- [x] Snapshot `watch.json` written by the phone (`app/src/watch.rs`): today + next school
      day, open homework, upcoming exams; refreshed by the Android background check and
      when homework is ticked off.
- [x] iOS: `refresh_widget` hands the snapshot to `stundo_watch_sync` (`ios/Stundo/WatchBridge.m`).
- [x] Wear OS app (`android/wear`): lessons, homework, exams, Tile, complication; phone side
      sends the snapshot over the Wear Data Layer.
- [x] watchOS app (`ios/StundoWatch`, `ios/StundoWatchWidgets`): same screens, WidgetKit
      complications; WatchConnectivity application context.
- [x] Docs: Wear OS and watchOS sections in docs/DEVELOPMENT.md.
- [ ] Test on real hardware (paired watch) before release. Not yet run end to end: the
      Wear Data Layer path (phone → watch) and complications on a real watch face (both
      platforms). The watchOS WatchConnectivity path works on paired simulators.
- [ ] Device/archive builds of the watchOS targets: automatic signing must provision the
      App Group `group.dev.johnnydevelops.stundo` for the two new bundle ids.
- [x] Play Store: phone and Wear APKs need distinct version codes for the same release
      (Wear OS: phone code + 1,000,000).

## 2. Safe areas and layout fixes

- [x] Wide layout: the side panel slides as a whole (be088b5).
- [x] Bottom safe area: content extends behind the home indicator / gesture bar; bottom
      bar and scroll ends make room (all platforms). Checked on iPad Simulator and an
      Android emulator; still to check on a real iPhone/Android phone.
- [x] Exams list clipped at the bottom (iPad): pushed pages were sized to the whole page.
- [x] Android: pushed pages' header too close to the status bar (same cause, plus Slint
      under-reporting the status bar on cutout devices).

## 2b. Languages and grades

- [x] 24 more languages (app, Android, Wear OS, Apple Watch, notifications, Linux, store
      listings in docs/store/listings.json). Machine translations: invite native review.
- [ ] Upload the store listings via the App Store Connect API with the 1.1.0 submission
      (see Release; Slovenian has no App Store locale, Google Play only).
- [ ] Store screenshots for the new languages (scripts/store_assets.py; CJK captions need
      a CJK font via STUNDO_FONT). Raw captures live in assets/store/raw (not in git).
- [ ] Plural forms for the few app strings with counts ("in %x days") via Slint's @tr
      plurals; today some languages work around them.
- [x] Grade calculator: grading scales (1–6, 1–5, 5–1, 6–1, 10–1, 12–1, 15–0, 20–0, 100–0).

## 3. Teacher view + "Teacher demo"

API references: [TEACHER-API.md](TEACHER-API.md) (sections 15–17 are the build plan),
[TEACHER-API-GAPS.md](TEACHER-API-GAPS.md) (exact write requests) and
[WEBUNTIS-WEB-API.md](WEBUNTIS-WEB-API.md) (web REST: grades, exams, lesson topics).

- [x] untis-core: mobile JSON-RPC (`jsonrpc_intern.do`) with the OTP auth object;
      `getAppSharedSecret` for password logins.
- [x] Role detection (`getUserData2017` / `app_data` roles) → teacher mode.
- [x] Backend trait: `period_data` (students, absences, topic, homework, events, rights),
      attendance writes (immediate absence / lateness / delete / edit, "checked"),
      `submit_lesson_topic`, `submit_homework`, `submit_classreg_event`, open periods.
- [x] Demo: `Demo::teacher` as "Schneider" (id 101, class teacher of 10b), writes kept in
      memory per session; "Teacher demo" button next to "Parent demo" (developer builds).
- [x] UI: teacher home (today's lessons, open attendance checks), lesson screen with
      student list and attendance, Lehrstoff editor, homework and Klassenbuch entry forms.
- [x] `untis-probe intern <method> <json>` for testing against a real teacher account
      (read methods only unless `--write`).
- [x] Later: grade entry and exam create/edit/delete (web REST with cookie + CSRF, see
      WEBUNTIS-WEB-API.md). Seating plans and class-service assignment have no write API.
      Done: grade entry, exams (plan/delete) and excuses for class teachers.
- [ ] Try the teacher writes against a real teacher account (only the Teacher demo and
      the request formats of the official clients so far).

## 3b. Beyond Untis Mobile (teacher view, beta)

- [x] Absence details: minutes late, until end of lesson/day, reason, note (editAbsence2017).
- [x] Entries for several students or the whole class; editing entries.
- [x] "My class" for class teachers: absences (excuse status) and entries over 1 week to
      3 months.
- [x] Lesson info: exemptions, students away at activities/exams, class services,
      earlier topics to reuse.
- [x] Lesson notes for students and teachers, video call link, room change (REST
      calendar-entry PATCH, rooms/form).
- [x] Exams: plan, change (GET + PUT /exams), delete. Grades per lesson.
- [x] Parents' day appointments (getPDayAppointments; nesting inferred).
- [x] Messages: write and reply for every role the school allows.
- [x] Offline mode: register changes queued on the device and sent later; registers
      cached, today's fetched ahead.
- [x] Tested with the Teacher demo on an Android emulator (taps through every feature).
- [ ] Try all of it against a real teacher account.

## 4. Release

- [x] CI green on every platform (.github/workflows/ci.yml): Linux, Windows (cross + native),
      macOS, Android, iOS.
- [x] Confirm Windows and Linux desktop builds explicitly before tagging.
- [x] Version 1.1.0 in Cargo.toml and ios/project.yml (iOS build 4; Android 10100, Wear OS
      1010100).
- [x] Teacher view and watch apps labelled beta (untested with a real teacher account and
      on a real watch).
- [x] Tag `v1.1.0` → GitHub release with desktop packages.
- [x] App Store (2026-12-03): 1.0.0's review cancelled; that version became 1.1.0 (now
      build 5, with the features above), listings in 23 more languages (no Slovenian on the App Store), Apple Watch
      screenshots (en-US), review notes mention the Teacher demo; submitted for review.
      1.1.0 is the app's first public version, so What's New starts with the next one.
- Google Play: Stundo is not on Google Play yet; publishing there is a separate step.
