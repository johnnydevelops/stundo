//! Local notifications while the app runs: a scheduler thread keeps the pending
//! reminders and shows each one at its time with the OS's notification system
//! (freedesktop notifications on Linux, Notification Center on macOS, toasts on
//! Windows). Nothing survives quitting the app; reminders are scheduled again on the
//! next start, because the app reschedules them whenever it loads homework/exams.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The Linux desktop entry / Windows AppUserModelID / icon name.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const APP_ID: &str = "dev.johnnydevelops.stundo";

struct Pending {
    at: i64,
    title: String,
    body: String,
}

#[derive(Default)]
struct State {
    pending: HashMap<i64, Pending>,
    /// Our id -> the notification server's id, so a repeated id replaces the old
    /// notification (freedesktop only).
    #[cfg(all(unix, not(target_os = "macos")))]
    shown: HashMap<i64, u32>,
}

#[derive(Clone)]
pub struct Notifier {
    inner: Arc<(Mutex<State>, Condvar)>,
    /// The app icon as a PNG on disk (Linux, Windows). Works whether or not the app is
    /// installed; the themed icon name only resolves after a .deb install.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    icon: Option<String>,
}

impl Notifier {
    /// Starts the scheduler thread. `data_dir` gets a copy of the icon.
    pub fn start(data_dir: &Path) -> Self {
        #[cfg(target_os = "macos")]
        {
            // Without this, notifications are attributed to (and need) another app.
            let id = notify_rust::get_bundle_identifier_or_default("Stundo");
            if let Err(e) = notify_rust::set_application(&id) {
                log::warn!("notifications: set_application({id}): {e}");
            }
        }
        let icon = write_icon(data_dir);
        #[cfg(windows)]
        windows_register(icon.as_deref());
        let n = Notifier {
            inner: Arc::default(),
            icon,
        };
        let worker = n.clone();
        std::thread::Builder::new()
            .name("notifications".into())
            .spawn(move || worker.run())
            .expect("spawn notification thread");
        n
    }

    pub fn schedule(&self, id: i64, at_unix: i64, title: &str, body: &str) {
        let (lock, cvar) = &*self.inner;
        lock.lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending
            .insert(
                id,
                Pending {
                    at: at_unix,
                    title: title.to_string(),
                    body: body.to_string(),
                },
            );
        cvar.notify_all();
    }

    pub fn cancel(&self, id: i64) {
        let (lock, cvar) = &*self.inner;
        if lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending
            .remove(&id)
            .is_some()
        {
            cvar.notify_all();
        }
    }

    fn run(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let now = chrono::Utc::now().timestamp();
            let due: Vec<i64> = state
                .pending
                .iter()
                .filter(|(_, p)| p.at <= now)
                .map(|(id, _)| *id)
                .collect();
            if !due.is_empty() {
                let due: Vec<(i64, Pending)> = due
                    .into_iter()
                    .filter_map(|id| state.pending.remove(&id).map(|p| (id, p)))
                    .collect();
                drop(state);
                for (id, p) in due {
                    self.show(id, &p.title, &p.body);
                }
                state = lock.lock().unwrap_or_else(|e| e.into_inner());
                continue;
            }
            // Wake up at the next reminder, but at least once a minute so suspend/resume
            // and clock changes don't delay a reminder for long.
            let wait = state
                .pending
                .values()
                .map(|p| p.at - now)
                .min()
                .unwrap_or(60)
                .clamp(1, 60);
            state = cvar
                .wait_timeout(state, Duration::from_secs(wait as u64))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Shows a notification right away. A repeated `id` replaces the earlier one where
    /// the OS supports it.
    pub fn show(&self, id: i64, title: &str, body: &str) {
        log::info!("notification {id}: {title}");
        let mut n = notify_rust::Notification::new();
        n.appname("Stundo").summary(title).body(body);

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            n.icon(self.icon.as_deref().unwrap_or(APP_ID))
                .hint(notify_rust::Hint::DesktopEntry(APP_ID.into()));
            let (lock, _) = &*self.inner;
            if let Some(prev) = lock
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .shown
                .get(&id)
            {
                n.id(*prev);
            }
            match n.show() {
                Ok(h) => {
                    lock.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .shown
                        .insert(id, h.id());
                }
                Err(e) => log::warn!("notification failed: {e}"),
            }
        }
        #[cfg(target_os = "macos")]
        if let Err(e) = n.show() {
            log::warn!("notification failed: {e}");
        }
        #[cfg(windows)]
        {
            n.app_id(APP_ID);
            if let Some(icon) = &self.icon {
                n.icon(icon);
            }
            if let Err(e) = n.show() {
                log::warn!("notification failed: {e}");
            }
        }
        let _ = id;
    }
}

/// Writes the icon PNG into the data folder (when missing or outdated) and returns its
/// path. Not needed on macOS, where Notification Center shows the bundle's icon.
fn write_icon(data_dir: &Path) -> Option<String> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let icon = data_dir.join("stundo-icon.png");
    if std::fs::read(&icon).ok().as_deref() != Some(super::ICON_PNG) {
        let _ = std::fs::create_dir_all(data_dir);
        if let Err(e) = std::fs::write(&icon, super::ICON_PNG) {
            log::warn!("notifications: could not write the icon: {e}");
            return None;
        }
    }
    Some(icon.to_string_lossy().into_owned())
}

/// Unpackaged Windows apps need a registered AppUserModelID for their toasts to show
/// with the app's name and icon. Registers it under HKCU (no admin rights needed).
#[cfg(windows)]
fn windows_register(icon: Option<&str>) {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    match hkcu.create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}")) {
        Ok((key, _)) => {
            let _ = key.set_value("DisplayName", &"Stundo");
            if let Some(icon) = icon {
                let _ = key.set_value("IconUri", &icon);
            }
        }
        Err(e) => log::warn!("notifications: could not register the app id: {e}"),
    }
}
