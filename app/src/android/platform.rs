//! [`Platform`] on Android: each method is one static call on the Kotlin `Bridge`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicI64, Ordering},
    },
};

use jni::objects::{JByteArray, JValue};

use super::with_bridge;
use crate::platform::{Platform, ScanCallback, SsoCallback};

pub struct AndroidPlatform;

/// QR scans in flight, by request id; completed by `Bridge.nativeQrResult`.
static SCANS: Mutex<Option<HashMap<i64, ScanCallback>>> = Mutex::new(None);
static NEXT_SCAN: AtomicI64 = AtomicI64::new(1);

/// Finishes a scan started by [`AndroidPlatform::scan_qr`].
pub(super) fn finish_scan(id: i64, text: Option<String>) {
    let done = SCANS
        .lock()
        .ok()
        .and_then(|mut m| m.as_mut().and_then(|m| m.remove(&id)));
    match done {
        Some(done) => done(text),
        None => log::warn!("QR result for unknown request {id}"),
    }
}

/// Microsoft 365 logins in flight, by request id; completed by `Bridge.nativeSsoResult`.
static SSO: Mutex<Option<HashMap<i64, SsoCallback>>> = Mutex::new(None);

/// Finishes a login started by [`AndroidPlatform::sso_login`]. `result` is what the
/// page posted (`ok:<link>` / `err:<code>`), or `None` when the user closed the page.
pub(super) fn finish_sso(id: i64, result: Option<String>) {
    let done = SSO
        .lock()
        .ok()
        .and_then(|mut m| m.as_mut().and_then(|m| m.remove(&id)));
    let Some(done) = done else {
        log::warn!("SSO result for unknown request {id}");
        return;
    };
    done(match result.as_deref() {
        None => Err("cancelled".into()),
        Some(r) => match r.strip_prefix("ok:") {
            Some(link) => Ok(link.to_string()),
            None => Err(r.strip_prefix("err:").unwrap_or("network").to_string()),
        },
    });
}

fn bytes_call(method: &'static str, data: &[u8]) -> Option<Vec<u8>> {
    with_bridge(method, |env, c| {
        let input = env.byte_array_from_slice(data)?;
        let out = env
            .call_static_method(c, method, "([B)[B", &[(&input).into()])?
            .l()?;
        if out.is_null() {
            return Ok(None);
        }
        let out = JByteArray::from(out);
        Ok(Some(env.convert_byte_array(&out)?))
    })
    .flatten()
}

/// Calls a `static void` Bridge method whose arguments are all strings.
fn void_str_call(method: &'static str, args: &[&str]) {
    with_bridge(method, |env, c| {
        let strings = args
            .iter()
            .map(|a| env.new_string(a))
            .collect::<Result<Vec<_>, _>>()?;
        let values: Vec<JValue> = strings.iter().map(JValue::from).collect();
        let sig = format!("({})V", "Ljava/lang/String;".repeat(args.len()));
        env.call_static_method(c, method, sig, &values)?;
        Ok(())
    });
}

impl Platform for AndroidPlatform {
    fn seal(&self, data: &[u8]) -> Option<Vec<u8>> {
        bytes_call("seal", data)
    }

    fn unseal(&self, data: &[u8]) -> Option<Vec<u8>> {
        bytes_call("unseal", data)
    }

    fn can_scan_qr(&self) -> bool {
        with_bridge("canScanQr", |env, c| {
            env.call_static_method(c, "canScanQr", "()Z", &[])?.z()
        })
        .unwrap_or(false)
    }

    fn scan_qr(&self, done: ScanCallback) {
        let id = NEXT_SCAN.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut m) = SCANS.lock() {
            m.get_or_insert_with(HashMap::new).insert(id, done);
        }
        let started = with_bridge("scanQr", |env, c| {
            env.call_static_method(c, "scanQr", "(J)V", &[JValue::Long(id)])?;
            Ok(())
        });
        if started.is_none() {
            finish_scan(id, None);
        }
    }

    fn sso_login(
        &self,
        start_url: String,
        school_url_prefix: String,
        script: String,
        done: SsoCallback,
    ) -> bool {
        let id = NEXT_SCAN.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut m) = SSO.lock() {
            m.get_or_insert_with(HashMap::new).insert(id, done);
        }
        let started = with_bridge("ssoLogin", |env, c| {
            let a = env.new_string(&start_url)?;
            let b = env.new_string(&school_url_prefix)?;
            let s = env.new_string(&script)?;
            env.call_static_method(
                c,
                "ssoLogin",
                "(JLjava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z",
                &[JValue::Long(id), (&a).into(), (&b).into(), (&s).into()],
            )?
            .z()
        })
        .unwrap_or(false);
        if !started && let Ok(mut m) = SSO.lock() {
            m.as_mut().map(|m| m.remove(&id));
        }
        started
    }

    fn open_file(&self, path: &Path, mime: &str) {
        void_str_call("openFile", &[&path.to_string_lossy(), mime]);
    }

    fn share_file(&self, path: &Path, mime: &str, title: &str) {
        void_str_call("shareFile", &[&path.to_string_lossy(), mime, title]);
    }

    fn open_url(&self, url: &str) {
        void_str_call("openUrl", &[url]);
    }

    fn request_notification_permission(&self) {
        void_str_call("requestNotificationPermission", &[]);
    }

    fn schedule_notification(&self, id: i64, at_unix: i64, title: &str, body: &str) {
        with_bridge("scheduleNotification", |env, c| {
            let title = env.new_string(title)?;
            let body = env.new_string(body)?;
            env.call_static_method(
                c,
                "scheduleNotification",
                "(JJLjava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Long(id),
                    JValue::Long(at_unix),
                    (&title).into(),
                    (&body).into(),
                ],
            )?;
            Ok(())
        });
    }

    fn cancel_notification(&self, id: i64) {
        with_bridge("cancelNotification", |env, c| {
            env.call_static_method(c, "cancelNotification", "(J)V", &[JValue::Long(id)])?;
            Ok(())
        });
    }

    fn set_background_sync(&self, enabled: bool, interval_minutes: u32) {
        with_bridge("setBackgroundSync", |env, c| {
            env.call_static_method(
                c,
                "setBackgroundSync",
                "(ZI)V",
                &[
                    JValue::Bool(enabled.into()),
                    JValue::Int(interval_minutes.min(i32::MAX as u32) as i32),
                ],
            )?;
            Ok(())
        });
    }

    fn refresh_widget(&self) {
        void_str_call("refreshWidget", &[]);
    }

    fn export_dir(&self) -> PathBuf {
        let dir = with_bridge("exportDir", |env, c| {
            let s = env
                .call_static_method(c, "exportDir", "()Ljava/lang/String;", &[])?
                .l()?;
            Ok(String::from(env.get_string((&s).into())?))
        });
        let dir = dir
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("exports"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }
}
