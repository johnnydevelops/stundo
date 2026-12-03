//! OS integration the UI needs but Rust/Slint can't do alone: secure storage, the
//! QR scanner, opening/sharing files, notifications, the home-screen widget and
//! background sync. Android implements it in `android/` (JNI to Kotlin); other
//! platforms use [`Desktop`], which works without any OS services.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Called with the scanned text, or `None` if scanning was cancelled/unavailable.
pub type ScanCallback = Box<dyn FnOnce(Option<String>) + Send + 'static>;

/// Result of [`Platform::sso_login`]: the `untis://setschool?…` link, or an error code
/// (`cancelled`, `access-disabled`, `network`).
pub type SsoCallback = Box<dyn FnOnce(Result<String, String>) + Send + 'static>;

/// Runs inside the web view on every page of the school's server under `/WebUntis/`
/// (except `/oauth2/`). Without a session it starts the Microsoft login (once); with one
/// it reads, or creates, the Untis Mobile app credentials and posts `ok:<qrText>` or
/// `err:<code>` to the native bridge (Android `StundoSso.result`, iOS
/// `webkit.messageHandlers.stundo`). Existing credentials are never deactivated.
/// Idempotent per page and per web-view session. `__LOGIN__` is replaced with the
/// JSON-quoted login URL.
pub const SSO_SCRIPT: &str = r#"(function(){
if (window.__stundoSso) return; window.__stundoSso = true;
var ss = window.sessionStorage;
function send(s){
  if (window.StundoSso) window.StundoSso.result(s);
  else if (window.webkit && webkit.messageHandlers && webkit.messageHandlers.stundo) webkit.messageHandlers.stundo.postMessage(s);
}
if (ss.getItem('stundoSsoDone')) return;
function json(r){ return r.text().then(function(t){ try { return JSON.parse(t); } catch(e) { return null; } }); }
function finish(c){
  if (c && c.key && c.qrText) { ss.setItem('stundoSsoDone','1'); send('ok:' + c.qrText); return true; }
  return false;
}
/*FAKE*/
fetch('/WebUntis/api/profile/access', {credentials:'include', headers:{'Accept':'application/json'}})
.then(json).then(function(j){
  var d = j && j.data;
  if (!d) {
    // No session yet: start the Microsoft login once; afterwards let the user finish.
    if (!ss.getItem('stundoSsoStarted')) { ss.setItem('stundoSsoStarted','1'); location.href = __LOGIN__; }
    return;
  }
  if (finish(d.appCredentials)) return;
  if (!d.canEditAppCredentials) { ss.setItem('stundoSsoDone','1'); send('err:access-disabled'); return; }
  return fetch('/WebUntis/api/profile/access/app', {method:'POST', credentials:'include',
      headers:{'Content-Type':'application/json','Accept':'application/json'},
      body: JSON.stringify({activate:true})})
    .then(json).then(function(j){
      if (!finish(j && j.data && j.data.appCredentials)) { ss.setItem('stundoSsoDone','1'); send('err:access-disabled'); }
    });
}).catch(function(){ send('err:network'); });
})();"#;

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

    /// Signs in with Microsoft 365 in an embedded web view: opens `start_url` (the
    /// school's WebUntis page), runs `script` after every page load whose URL starts
    /// with `school_url_prefix` (but is not under `/oauth2/`) and hands what the script
    /// posts to `done` (on any thread), stripped of the `ok:`/`err:` prefix. Closing the
    /// web view reports `Err("cancelled")`. Returns false if there is no web view here;
    /// `done` is then never called.
    fn sso_login(
        &self,
        start_url: String,
        school_url_prefix: String,
        script: String,
        done: SsoCallback,
    ) -> bool {
        let _ = (start_url, school_url_prefix, script, done);
        false
    }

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
    /// Tells the home-screen widget to redraw from the latest cached data, and hands
    /// the latest `watch.json` ([`crate::watch`]) to a paired watch.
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
