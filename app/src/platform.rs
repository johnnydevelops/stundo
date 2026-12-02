//! OS integration the UI needs but Rust/Slint can't do alone: secure storage, the
//! QR scanner, opening/sharing files, notifications, the home-screen widget and
//! background sync. Android implements it in `android/` (JNI to Kotlin); other
//! platforms use [`Desktop`], which works without any OS services.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Called with the scanned text, or `None` if scanning was cancelled/unavailable.
pub type ScanCallback = Box<dyn FnOnce(Option<String>) + Send + 'static>;

pub trait Platform: Send + Sync {
    /// Encrypts `data` with a key the OS keeps (Android Keystore, iOS Keychain).
    /// Returns `None` if no secure storage is available; the caller then stores
    /// the plain data in the app's private directory.
    fn seal(&self, data: &[u8]) -> Option<Vec<u8>>;
    /// Reverses [`Platform::seal`].
    fn unseal(&self, data: &[u8]) -> Option<Vec<u8>>;

    /// Whether [`Platform::scan_qr`] can work on this device.
    fn can_scan_qr(&self) -> bool;
    /// Opens a QR scanner; `done` runs on an arbitrary thread.
    fn scan_qr(&self, done: ScanCallback);

    /// Opens a file with the system's default app (PDF viewer, image viewer, …).
    fn open_file(&self, path: &Path, mime: &str);
    /// Offers a file to other apps (calendar import, messengers, …).
    fn share_file(&self, path: &Path, mime: &str, title: &str);
    /// Opens a URL in the browser.
    fn open_url(&self, url: &str);

    /// Asks for permission to post notifications (Android 13+). No-op elsewhere.
    fn request_notification_permission(&self);
    /// Schedules a local notification at a unix time (seconds). Replaces an earlier
    /// one with the same id.
    fn schedule_notification(&self, id: i64, at_unix: i64, title: &str, body: &str);
    fn cancel_notification(&self, id: i64);

    /// Enables/disables the periodic background check for timetable changes.
    fn set_background_sync(&self, enabled: bool, interval_minutes: u32);
    /// Whether background change checks can notify (hides "Notify about changes").
    fn supports_change_notifications(&self) -> bool {
        true
    }
    /// Tells the home-screen widget to redraw from the latest cached data.
    fn refresh_widget(&self);

    /// Where exported/downloaded files go (must be shareable via `share_file`).
    fn export_dir(&self) -> PathBuf;
}

static PLATFORM: OnceLock<Box<dyn Platform>> = OnceLock::new();

pub fn set(p: Box<dyn Platform>) {
    let _ = PLATFORM.set(p);
}

pub fn get() -> &'static dyn Platform {
    PLATFORM
        .get_or_init(|| Box::new(Desktop::default()))
        .as_ref()
}

/// Fallback for desktop development: files open with `xdg-open`/`open`, everything
/// else is a no-op.
#[derive(Default)]
pub struct Desktop;

impl Desktop {
    fn launch(target: &str) {
        #[cfg(target_os = "macos")]
        let cmd = "open";
        #[cfg(not(target_os = "macos"))]
        let cmd = "xdg-open";
        let _ = std::process::Command::new(cmd).arg(target).spawn();
    }
}

impl Platform for Desktop {
    fn seal(&self, _data: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn unseal(&self, _data: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn can_scan_qr(&self) -> bool {
        false
    }
    fn scan_qr(&self, done: ScanCallback) {
        done(None)
    }
    fn open_file(&self, path: &Path, _mime: &str) {
        Self::launch(&path.to_string_lossy());
    }
    fn share_file(&self, path: &Path, mime: &str, _title: &str) {
        self.open_file(path, mime);
    }
    fn open_url(&self, url: &str) {
        Self::launch(url);
    }
    fn request_notification_permission(&self) {}
    fn schedule_notification(&self, id: i64, at_unix: i64, title: &str, body: &str) {
        log::info!("notification {id} at {at_unix}: {title} — {body}");
    }
    fn cancel_notification(&self, _id: i64) {}
    fn set_background_sync(&self, _enabled: bool, _interval_minutes: u32) {}
    fn refresh_widget(&self) {}
    fn export_dir(&self) -> PathBuf {
        std::env::temp_dir()
    }
}
