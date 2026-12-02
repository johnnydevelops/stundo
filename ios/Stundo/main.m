// Stundo is written in Rust (app/src/lib.rs). This file only hands control to it:
// winit then runs UIApplicationMain on this (the main) thread.
extern void stundo_ios_main(void);

int main(int argc, char *argv[]) {
    (void)argc;
    (void)argv;
    stundo_ios_main();
    return 0;
}
