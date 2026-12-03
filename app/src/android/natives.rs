//! `external fun`s of `dev.johnnydevelops.stundo.Bridge`, implemented in Rust.
//!
//! All of them catch panics: unwinding into the JVM would abort the process.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use jni::{
    JNIEnv,
    objects::{JClass, JString},
    sys::{jint, jlong, jstring},
};

use super::platform::{finish_scan, finish_sso};

fn guarded<R>(what: &str, fallback: R, f: impl FnOnce() -> R) -> R {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(e) => {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            log::error!("panic in {what}: {msg}");
            fallback
        }
    }
}

fn to_rust(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(Into::into)
}

fn to_java(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// `Bridge.nativeInit()`: caches the VM and the Bridge class, installs the platform.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_johnnydevelops_stundo_Bridge_nativeInit(
    mut env: JNIEnv,
    class: JClass,
) {
    guarded("nativeInit", (), || {
        super::init_from_java(&mut env, &class);
        log::info!("Android bridge initialised");
    })
}

/// `Bridge.nativeInsets(top, bottom, left, right)`: the system bars and display cutout
/// in physical pixels, as the views see them. Slint's own safe area can be smaller (see
/// `StundoApp.reportInsets`); the UI uses the larger of both.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_johnnydevelops_stundo_Bridge_nativeInsets(
    _env: JNIEnv,
    _class: JClass,
    top: jint,
    bottom: jint,
    left: jint,
    right: jint,
) {
    guarded("nativeInsets", (), || {
        super::set_system_insets([top, bottom, left, right]);
    })
}

/// `Bridge.nativeCheckChanges(filesDir: String): String` → JSON array of
/// `{"id": i64, "title": str, "body": str}` (see `background::ChangeNotice`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_johnnydevelops_stundo_Bridge_nativeCheckChanges(
    mut env: JNIEnv,
    _class: JClass,
    files_dir: JString,
) -> jstring {
    let dir = to_rust(&mut env, &files_dir);
    let json = guarded("nativeCheckChanges", "[]".to_string(), || {
        let Some(dir) = dir else {
            return "[]".to_string();
        };
        let notices = crate::background::check_changes(&PathBuf::from(dir));
        log::info!("background check: {} new change(s)", notices.len());
        serde_json::to_string(&notices).unwrap_or_else(|_| "[]".into())
    });
    to_java(&mut env, &json)
}

/// `Bridge.nativeQrResult(request: Long, text: String?)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_johnnydevelops_stundo_Bridge_nativeQrResult(
    mut env: JNIEnv,
    _class: JClass,
    request: jlong,
    text: JString,
) {
    let text = to_rust(&mut env, &text);
    guarded("nativeQrResult", (), || {
        log::info!(
            "QR scan {request}: {}",
            if text.is_some() {
                "result"
            } else {
                "cancelled"
            }
        );
        finish_scan(request, text);
    })
}

/// `Bridge.nativeSsoResult(request: Long, result: String?)`: `ok:<link>`, `err:<code>`,
/// or null when the user closed the sign-in page. Never logs the link.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_johnnydevelops_stundo_Bridge_nativeSsoResult(
    mut env: JNIEnv,
    _class: JClass,
    request: jlong,
    result: JString,
) {
    let result = to_rust(&mut env, &result);
    guarded("nativeSsoResult", (), || finish_sso(request, result))
}

/// `Bridge.nativeSelfTest(action: String): String`, used by the debug-only
/// `DebugReceiver` to exercise the Rust → Kotlin direction of the bridge.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_johnnydevelops_stundo_Bridge_nativeSelfTest(
    mut env: JNIEnv,
    _class: JClass,
    action: JString,
) -> jstring {
    let action = to_rust(&mut env, &action).unwrap_or_default();
    let report = guarded("nativeSelfTest", "panic".to_string(), || self_test(&action));
    to_java(&mut env, &report)
}

fn self_test(action: &str) -> String {
    let p = crate::platform::get();
    match action {
        "seal" => {
            let plain = b"stundo seal/unseal self-test \xF0\x9F\x94\x91".to_vec();
            let Some(sealed) = p.seal(&plain) else {
                return "seal: FAILED (None)".into();
            };
            let opened = p.unseal(&sealed);
            let tampered = {
                let mut t = sealed.clone();
                if let Some(b) = t.last_mut() {
                    *b ^= 1;
                }
                p.unseal(&t)
            };
            format!(
                "seal: {} plain bytes -> {} sealed bytes (iv 12 + ct + tag 16), differs={}; \
                 unseal roundtrip={}; tampered rejected={}",
                plain.len(),
                sealed.len(),
                sealed[12..] != plain[..],
                opened.as_deref() == Some(&plain[..]),
                tampered.is_none()
            )
        }
        "seal-thread" => {
            // A fresh native thread, like tokio workers: must find Bridge via the cached
            // global ref (FindClass there would only see the system class loader).
            std::thread::spawn(|| self_test("seal"))
                .join()
                .map(|r| format!("from native thread: {r}"))
                .unwrap_or_else(|_| "seal-thread: panicked".into())
        }
        "permission" => {
            p.request_notification_permission();
            "permission: requested".into()
        }
        "notify" => {
            let at = chrono::Utc::now().timestamp() + 10;
            p.schedule_notification(4242, at, "Stundo test", "Scheduled from Rust 10 s ago");
            format!("notify: scheduled id 4242 at {at}")
        }
        "info" => format!(
            "info: can_scan_qr={} export_dir={} lang={:?}",
            p.can_scan_qr(),
            p.export_dir().display(),
            super::language()
        ),
        "scan" => {
            p.scan_qr(Box::new(|r| log::info!("self-test QR result: {r:?}")));
            "scan: started".into()
        }
        "share" | "open" => {
            let path = p.export_dir().join("stundo-test.txt");
            if let Err(e) = std::fs::write(&path, "Stundo share/open test\n") {
                return format!("{action}: write failed: {e}");
            }
            if action == "share" {
                p.share_file(&path, "text/plain", "Stundo test");
            } else {
                p.open_file(&path, "text/plain");
            }
            format!("{action}: {}", path.display())
        }
        "url" => {
            p.open_url("https://github.com");
            "url: opened".into()
        }
        "sync" => {
            p.set_background_sync(true, 15);
            "sync: enabled every 15 min".into()
        }
        "widget" => {
            p.refresh_widget();
            "widget: refresh requested".into()
        }
        other => format!("unknown action {other:?}"),
    }
}
