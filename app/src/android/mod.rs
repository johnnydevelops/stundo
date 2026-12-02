//! Android integration: JNI bridge to the Kotlin side (see `android/` Gradle project).
//!
//! STUB: replaced by the Android platform implementation. Until then the desktop
//! fallback is used.

pub fn install(_app: &slint::android::AndroidApp) {
    crate::platform::set(Box::new(crate::platform::Desktop));
}
