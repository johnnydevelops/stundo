//! Android integration: a JNI bridge to the Kotlin side (`android/` Gradle project).
//!
//! Every OS service is a static method on `dev.johnnydevelops.stundo.Bridge`; callbacks
//! into Rust are `external fun`s on the same class (see `natives.rs`).
//!
//! Start-up: `StundoApp.onCreate` (the Application, which runs in every process start:
//! activity, WorkManager worker, broadcast receivers, widget) calls
//! `Bridge.init(context)`, which loads `libstundo.so` into the JVM and calls
//! `Bridge.nativeInit()`. That native runs on the Java main thread, so the `jclass` it
//! receives comes from the app's class loader; it is cached as a global ref because
//! `FindClass` on native threads only sees the system class loader. [`install`] (called
//! from `android_main`) has a fallback in case the Application did not run the init.

mod natives;
mod platform;

use std::sync::OnceLock;

use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JObject},
};

pub use platform::AndroidPlatform;

static VM: OnceLock<JavaVM> = OnceLock::new();
/// Global ref to the `Bridge` class.
static BRIDGE: OnceLock<GlobalRef> = OnceLock::new();

const BRIDGE_CLASS: &str = "dev.johnnydevelops.stundo.Bridge";

/// Called from `android_main` before the UI starts.
pub fn install(_app: &slint::android::AndroidApp) {
    if BRIDGE.get().is_none() {
        log::warn!("Bridge not initialised by the Application, loading it via the activity");
        if let Err(e) = init_from_activity() {
            log::error!("could not initialise the Android bridge: {e}");
        }
    }
    install_platform();
}

fn install_platform() {
    crate::platform::set(Box::new(AndroidPlatform));
}

fn init_logger() {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("stundo"),
    );
}

/// Records the VM and the Bridge class. Must run on a Java thread (inside a native call).
fn init_from_java(env: &mut JNIEnv, class: &JClass) {
    init_logger();
    if VM.get().is_none() {
        match env.get_java_vm() {
            Ok(vm) => {
                let _ = VM.set(vm);
            }
            Err(e) => log::error!("GetJavaVM failed: {e}"),
        }
    }
    if BRIDGE.get().is_none() {
        match env.new_global_ref(class) {
            Ok(g) => {
                let _ = BRIDGE.set(g);
            }
            Err(e) => log::error!("NewGlobalRef(Bridge) failed: {e}"),
        }
    }
    install_platform();
}

/// Fallback: load `Bridge` through the activity's class loader and call `Bridge.init`,
/// which comes back through `nativeInit`.
fn init_from_activity() -> jni::errors::Result<()> {
    let ctx = ndk_context::android_context();
    // SAFETY: android-activity initialises ndk-context with valid VM/activity pointers
    // that stay alive for the life of the process.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread_permanently()?;
    // SAFETY: a global ref owned by android-activity; JObject never deletes it.
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
    let r = (|| {
        let loader = env
            .call_method(
                &activity,
                "getClassLoader",
                "()Ljava/lang/ClassLoader;",
                &[],
            )?
            .l()?;
        let name = env.new_string(BRIDGE_CLASS)?;
        let class = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[(&name).into()],
            )?
            .l()?;
        let class: &JClass = (&class).into();
        env.call_static_method(
            class,
            "init",
            "(Landroid/content/Context;)V",
            &[(&activity).into()],
        )?;
        Ok(())
    })();
    clear_exception(&mut env);
    r
}

fn clear_exception(env: &mut JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
}

/// Runs `f` with a JNIEnv for the current thread (attaching it if needed) and the
/// Bridge class, inside a local reference frame. Java exceptions are logged and cleared.
pub(crate) fn with_bridge<R>(
    what: &str,
    f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<R>,
) -> Option<R> {
    let (Some(vm), Some(class)) = (VM.get(), BRIDGE.get()) else {
        log::warn!("Bridge.{what}: bridge not initialised");
        return None;
    };
    let mut env = match vm.attach_current_thread_permanently() {
        Ok(env) => env,
        Err(e) => {
            log::warn!("Bridge.{what}: attach failed: {e}");
            return None;
        }
    };
    let class: &JClass = class.as_obj().into();
    let r = env.with_local_frame(16, |env| {
        let r = f(env, class);
        clear_exception(env);
        r
    });
    match r {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("Bridge.{what} failed: {e}");
            None
        }
    }
}

/// The device language as a BCP 47 tag, e.g. "de-DE".
pub fn language() -> Option<String> {
    with_bridge("language", |env, c| {
        let s = env
            .call_static_method(c, "language", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(env.get_string((&s).into())?.into())
    })
}
