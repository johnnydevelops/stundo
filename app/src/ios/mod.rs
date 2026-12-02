//! iOS platform layer: the [`crate::platform::Platform`] implementation (Keychain-backed
//! sealing, local notifications, share sheet, URLs), written against UIKit through the
//! `objc2` crates.

mod keychain;
mod notify;
mod platform;
mod sso;

pub use platform::IosPlatform;

/// Installs the iOS platform. Call before [`crate::run`], so the store already seals
/// with the Keychain key and the notification delegate is set before launch finishes.
pub fn install() {
    crate::platform::set(Box::new(IosPlatform));
    notify::install_delegate();
    #[cfg(feature = "demo")]
    debug_hooks();
}

/// Developer builds only, driven by environment variables (Simulator:
/// `SIMCTL_CHILD_…`; device: `devicectl … --environment-variables`):
///
/// - `STUNDO_TEST_NOTIFY=<seconds>`: asks for notification permission and schedules a
///   test notification that many seconds ahead.
/// - `STUNDO_TEST_EXPORT=1`: after start-up, runs Settings → Export to calendar (use it
///   together with `STUNDO_SCREEN=settings`, which opens the demo account).
#[cfg(feature = "demo")]
fn debug_hooks() {
    use crate::platform::Platform as _;
    use std::time::Duration;

    if let Some(secs) = std::env::var("STUNDO_TEST_NOTIFY")
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
    {
        IosPlatform.request_notification_permission();
        let at = chrono::Local::now().timestamp() + secs;
        IosPlatform.schedule_notification(
            999_999_999,
            at,
            "Stundo test",
            &format!("Scheduled {secs} s ahead"),
        );
        log::info!("test notification scheduled for {at}");
    }
    // `STUNDO_SSO_TEST_CLOSE=cancel|swipe`: closes the Microsoft sign-in sheet 12 s
    // after start-up (use with `STUNDO_SSO_TEST` and `STUNDO_SSO_TEST_OPEN=1`).
    if let Ok(how) = std::env::var("STUNDO_SSO_TEST_CLOSE") {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(12));
            let _ = slint::invoke_from_event_loop(move || sso::test_close(how == "swipe"));
        });
    }
    if std::env::var("STUNDO_TEST_EXPORT").is_ok_and(|v| v == "1") {
        std::thread::spawn(|| {
            // After the screenshot mode navigated to Settings (1.2 s).
            std::thread::sleep(Duration::from_secs(4));
            let _ = slint::invoke_from_event_loop(|| {
                crate::with_ui_now(|ui| {
                    use slint::ComponentHandle as _;
                    ui.global::<crate::App>().invoke_export_calendar();
                });
            });
        });
    }
}
