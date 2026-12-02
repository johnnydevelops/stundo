//! The [`Platform`] for Windows, Linux and macOS.
//!
//! - Accounts are sealed with AES-256-GCM under a key kept in the OS credential store
//!   ([`keystore`]); without one, the store falls back to plain storage.
//! - Reminders and change notifications are native desktop notifications, shown by an
//!   in-process scheduler while the app runs ([`notify`]).
//! - Background sync runs the shared change check on a thread while the app runs
//!   ([`sync`]).
//! - Files and URLs open with the system's default handler.

mod keystore;
mod notify;
mod sync;

use std::path::{Path, PathBuf};
use std::process::Command;

use stundo::platform::{self, Platform, ScanCallback};

use keystore::KeyStore;
use notify::Notifier;
use sync::BackgroundSync;

/// The app icon (rounded, 256 px): window icon and Windows toast image.
pub const ICON_PNG: &[u8] = include_bytes!(
    "../../../packaging/linux/icons/hicolor/256x256/apps/dev.johnnydevelops.stundo.png"
);

pub struct Desktop {
    keys: KeyStore,
    notifier: Notifier,
    sync: BackgroundSync,
}

/// Selects the winit backend (with the window icon and app id) and installs the
/// desktop platform. Call before `stundo::run`.
pub fn install(data_dir: &Path) {
    select_backend();
    let notifier = Notifier::start(data_dir);
    let desktop = Desktop {
        keys: KeyStore::default(),
        sync: BackgroundSync::new(data_dir.to_path_buf(), notifier.clone()),
        notifier,
    };
    platform::set(Box::new(desktop));
    #[cfg(feature = "demo")]
    test_hooks();
}

fn select_backend() {
    let icon = window_icon();
    let mut selector = slint::BackendSelector::new().backend_name("winit".into());
    // OpenGL (femtovg) by default; Slint falls back to the software renderer when OpenGL
    // fails to initialize. `STUNDO_RENDERER=software` forces it (VMs, remote desktops,
    // broken GL drivers, Wine).
    if let Ok(renderer) = std::env::var("STUNDO_RENDERER")
        && !renderer.is_empty()
    {
        selector = selector.renderer_name(renderer);
    }
    let selected = selector
        // macOS ignores window icons (the Dock shows the bundle's icon).
        .with_winit_window_attributes_hook(move |attrs| attrs.with_window_icon(icon.clone()))
        .select();
    if let Err(e) = selected {
        log::warn!("could not select the winit backend: {e}");
        return;
    }
    // Wayland app id / X11 WM_CLASS: matches the installed .desktop file, so the
    // desktop shows the right icon and name for the window.
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Err(e) = slint::set_xdg_app_id(notify::APP_ID) {
        log::warn!("could not set the app id: {e}");
    }
}

fn window_icon() -> Option<slint::winit_030::winit::window::Icon> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        log::warn!("window icon: expected an RGBA PNG");
        return None;
    }
    buf.truncate(info.buffer_size());
    slint::winit_030::winit::window::Icon::from_rgba(buf, info.width, info.height)
        .map_err(|e| log::warn!("window icon: {e}"))
        .ok()
}

/// Opens a file or URL with the system's default handler.
fn launch(target: &str) {
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(target).spawn();
    #[cfg(windows)]
    // explorer.exe opens files with their default app and URLs (http, mailto) with the
    // default handler, and takes the target as one properly quoted argument (unlike
    // `cmd /C start`, which re-parses it).
    let result = Command::new("explorer.exe").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open").arg(target).spawn();
    if let Err(e) = result {
        log::warn!("could not open {target}: {e}");
    }
}

impl Platform for Desktop {
    fn seal(&self, data: &[u8]) -> Option<Vec<u8>> {
        self.keys.seal(data)
    }
    fn unseal(&self, data: &[u8]) -> Option<Vec<u8>> {
        self.keys.unseal(data)
    }
    fn can_scan_qr(&self) -> bool {
        false
    }
    fn scan_qr(&self, done: ScanCallback) {
        done(None)
    }
    fn open_file(&self, path: &Path, _mime: &str) {
        launch(&path.to_string_lossy());
    }
    /// Desktop "share" = open with the default app (for the calendar export that is
    /// the import into the user's calendar app).
    fn share_file(&self, path: &Path, _mime: &str, _title: &str) {
        launch(&path.to_string_lossy());
    }
    fn open_url(&self, url: &str) {
        launch(url);
    }
    fn request_notification_permission(&self) {}
    fn schedule_notification(&self, id: i64, at_unix: i64, title: &str, body: &str) {
        self.notifier.schedule(id, at_unix, title, body);
    }
    fn cancel_notification(&self, id: i64) {
        self.notifier.cancel(id);
    }
    fn set_background_sync(&self, enabled: bool, interval_minutes: u32) {
        self.sync.set(enabled, interval_minutes);
    }
    fn refresh_widget(&self) {}
    fn export_dir(&self) -> PathBuf {
        directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(Path::to_path_buf))
            .filter(|d| d.is_dir())
            .unwrap_or_else(std::env::temp_dir)
    }
}

/// Developer builds: `STUNDO_TEST_NOTIFY=<seconds>` schedules a test notification
/// through the platform (scheduler + native notification) that many seconds after
/// start.
#[cfg(feature = "demo")]
fn test_hooks() {
    if let Some(secs) = std::env::var("STUNDO_TEST_NOTIFY")
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
    {
        let at = chrono::Utc::now().timestamp() + secs;
        log::info!("test notification scheduled in {secs} s");
        platform::get().schedule_notification(
            999_999_999,
            at,
            "Stundo test notification",
            "Scheduled through the desktop platform.",
        );
    }
}
