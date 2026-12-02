Stundo @VERSION@
=============

A fast, native app for your WebUntis timetable, built in Rust.
Unofficial client, not affiliated with Untis GmbH. License: GPL-3.0-or-later (LICENSE).

Start
-----
Windows:  run stundo.exe (no installation needed). Windows SmartScreen may warn about an
          unknown publisher the first time: "More info" > "Run anyway".
Linux:    run ./stundo. To add it to your app menu, copy the files from share/ to
          ~/.local/share/ (applications/ and icons/).

Your data
---------
Your login is encrypted with a key kept in the system's credential store (Windows
Credential Manager, macOS Keychain, or the Secret Service on Linux, e.g. GNOME Keyring or
KWallet). Without a credential store it is kept unencrypted in your private data folder:

  Windows:  %APPDATA%\johnnydevelops\Stundo\data
  Linux:    ~/.local/share/stundo
  macOS:    ~/Library/Application Support/dev.johnnydevelops.Stundo

Reminders and change notifications are shown while Stundo is running.

If the window stays empty or Stundo closes right away (old graphics drivers, virtual
machines, remote desktop), start it with the environment variable STUNDO_RENDERER=software.
