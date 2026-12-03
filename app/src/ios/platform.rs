//! [`Platform`] on iOS.

use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSDictionary, NSString, NSTemporaryDirectory, NSURL};
use objc2_ui_kit::{
    UIActivityViewController, UIApplication, UIPopoverArrowDirection, UIViewController, UIWindow,
    UIWindowScene,
};

use super::{keychain, notify};
use crate::platform::{Platform, ScanCallback, SsoCallback};

pub struct IosPlatform;

unsafe extern "C" {
    /// `ios/Stundo/WatchBridge.m`: sends the snapshot file at `path` to the paired
    /// Apple Watch (WatchConnectivity application context). Any thread.
    fn stundo_watch_sync(path: *const std::ffi::c_char);
}

/// Runs `f` on the main thread (UIKit only works there): right away if we are on it,
/// otherwise through the Slint event loop, which runs on the main thread on iOS.
fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if let Some(mtm) = MainThreadMarker::new() {
        f(mtm);
    } else if let Err(e) = slint::invoke_from_event_loop(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            f(mtm);
        }
    }) {
        log::warn!("could not reach the main thread: {e}");
    }
}

/// The key window of the foreground scene (or any window of a connected scene).
fn key_window(mtm: MainThreadMarker) -> Option<Retained<UIWindow>> {
    let app = UIApplication::sharedApplication(mtm);
    let mut fallback = None;
    for scene in app.connectedScenes().iter() {
        let Ok(scene) = scene.downcast::<UIWindowScene>() else {
            continue;
        };
        if let Some(w) = scene.keyWindow() {
            return Some(w);
        }
        if fallback.is_none() {
            fallback = scene.windows().firstObject();
        }
    }
    fallback
}

/// The controller to present from: the root controller, or whatever it presents.
fn top_controller(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
    let mut vc = key_window(mtm)?.rootViewController()?;
    while let Some(next) = vc.presentedViewController() {
        if next.isBeingDismissed() {
            break;
        }
        vc = next;
    }
    Some(vc)
}

/// Shows the share sheet for a file: AirDrop, Save to Files, Calendar import (.ics),
/// Quick Look preview, other apps.
fn present_share_sheet(path: PathBuf) {
    on_main(move |mtm| {
        let Some(vc) = top_controller(mtm) else {
            log::warn!("no view controller to present the share sheet from");
            return;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        let item: &AnyObject = &url;
        let items = NSArray::from_slice(&[item]);
        // SAFETY: the items are NSURLs, which the activity controller accepts.
        let sheet = unsafe {
            UIActivityViewController::initWithActivityItems_applicationActivities(
                UIActivityViewController::alloc(mtm),
                &items,
                None,
            )
        };
        // On iPad the sheet is a popover and must be anchored, or UIKit throws.
        if let (Some(popover), Some(view)) = (sheet.popoverPresentationController(), vc.view()) {
            let b = view.bounds();
            popover.setSourceView(Some(&view));
            popover.setSourceRect(CGRect::new(
                CGPoint::new(
                    b.origin.x + b.size.width / 2.0,
                    b.origin.y + b.size.height / 2.0,
                ),
                CGSize::new(0.0, 0.0),
            ));
            popover.setPermittedArrowDirections(UIPopoverArrowDirection(0));
        }
        vc.presentViewController_animated_completion(&sheet, true, None);
    });
}

impl Platform for IosPlatform {
    fn supports_change_notifications(&self) -> bool {
        false
    }
    fn seal(&self, data: &[u8]) -> Option<Vec<u8>> {
        keychain::seal(data)
    }

    fn unseal(&self, data: &[u8]) -> Option<Vec<u8>> {
        keychain::unseal(data)
    }

    fn can_scan_qr(&self) -> bool {
        false
    }

    fn scan_qr(&self, done: ScanCallback) {
        done(None)
    }

    fn sso_login(
        &self,
        start_url: String,
        school_url_prefix: String,
        script: String,
        done: SsoCallback,
    ) -> bool {
        // Called from the UI, which runs on the main thread on iOS.
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        let Some(vc) = top_controller(mtm) else {
            log::warn!("no view controller to present the sign-in from");
            return false;
        };
        super::sso::present(mtm, vc, start_url, school_url_prefix, script, done)
    }

    fn open_file(&self, path: &Path, _mime: &str) {
        present_share_sheet(path.to_path_buf());
    }

    fn share_file(&self, path: &Path, _mime: &str, _title: &str) {
        present_share_sheet(path.to_path_buf());
    }

    fn open_url(&self, url: &str) {
        let url = url.to_string();
        on_main(move |mtm| {
            let Some(nsurl) = NSURL::URLWithString(&NSString::from_str(&url)) else {
                log::warn!("not a URL: {url}");
                return;
            };
            let options = NSDictionary::new();
            // SAFETY: an empty options dictionary is valid.
            unsafe {
                UIApplication::sharedApplication(mtm)
                    .openURL_options_completionHandler(&nsurl, &options, None);
            }
        });
    }

    fn request_notification_permission(&self) {
        notify::request_permission();
    }

    fn schedule_notification(&self, id: i64, at_unix: i64, title: &str, body: &str) {
        notify::schedule(id, at_unix, title, body);
    }

    fn cancel_notification(&self, id: i64) {
        notify::cancel(id);
    }

    // Background change checks are not part of the iOS app (yet).
    fn set_background_sync(&self, _enabled: bool, _interval_minutes: u32) {}

    // No home-screen widget on iOS (yet); hands `watch.json` to the Apple Watch app.
    fn refresh_widget(&self) {
        let path = crate::store().dir().join(crate::watch::WATCH_FILE);
        if let Ok(c) = std::ffi::CString::new(path.to_string_lossy().as_bytes()) {
            // SAFETY: a valid NUL-terminated path; the callee copies what it needs.
            unsafe { stundo_watch_sync(c.as_ptr()) };
        }
    }

    fn export_dir(&self) -> PathBuf {
        PathBuf::from(NSTemporaryDirectory().to_string()).join("exports")
    }
}
