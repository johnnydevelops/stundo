// Stundo is written in Rust (app/src/lib.rs). This file only hands control to it:
// winit then runs UIApplicationMain on this (the main) thread.
extern void stundo_ios_main(void);
// WatchBridge.m: starts the WatchConnectivity session for the Apple Watch app.
extern void stundo_watch_activate(void);

int main(int argc, char *argv[]) {
    (void)argc;
    (void)argv;
    stundo_watch_activate();
    stundo_ios_main();
    return 0;
}
