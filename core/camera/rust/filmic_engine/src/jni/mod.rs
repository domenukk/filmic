//! Unwind-safe Android & host-JVM JNI bridge entrypoints (`FilmicNativePreviewBridge`, `JNI_OnLoad`).

#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(any(target_os = "android", test))]
pub mod android_logger;
#[cfg(any(target_os = "android", feature = "host-jni"))]
mod capture;
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub mod preview_bridge;
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub mod qr_bridge;
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub mod ssot_bridge;
#[cfg(target_os = "android")]
pub mod video_scratch_bridge;

#[cfg(target_os = "android")]
pub use android_logger::{
    JNI_OnLoad, ensure_android_logger_initialized, is_native_stage_logging_enabled,
    set_native_stage_logging_enabled,
};
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub use android_runtime::{ILLEGAL_ARGUMENT_EXCEPTION, RUNTIME_EXCEPTION, report_jni_panic};
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub use capture::java_write_sensor_raw_dng_v3_native;
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub use preview_bridge::*;
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub use qr_bridge::*;
#[cfg(any(target_os = "android", feature = "host-jni"))]
pub use ssot_bridge::*;
#[cfg(target_os = "android")]
pub use video_scratch_bridge::*;

#[cfg(any(target_os = "android", feature = "host-jni"))]
pub(crate) use crate::{jni_boundary, throw_jni_exception};

#[cfg(any(target_os = "android", feature = "host-jni"))]
mod android_runtime {
    use std::any::Any;

    use jni::{
        Env, EnvUnowned,
        errors::LogErrorAndDefault,
        jni_str,
        strings::{JNIStr, JNIString},
    };

    pub const ILLEGAL_ARGUMENT_EXCEPTION: &JNIStr = jni_str!("java/lang/IllegalArgumentException");
    pub const RUNTIME_EXCEPTION: &JNIStr = jni_str!("java/lang/RuntimeException");
    const FATAL_JNI_PANIC_MESSAGE: &str = "Fatal panic inside Filmic Engine native boundary";
    const THROW_EXCEPTION_FAILURE_MSG: &str = "Failed to throw JNI Exception";

    pub(crate) fn log_jni_error_fallback(msg: &str) {
        #[cfg(target_os = "android")]
        crate::vulkan::android_log::write_android_log(
            ndk_sys::android_LogPriority::ANDROID_LOG_ERROR,
            msg,
        );
        #[cfg(not(target_os = "android"))]
        log::error!("{msg}");
    }

    pub(crate) fn ensure_jni_logger_initialized() {
        #[cfg(target_os = "android")]
        crate::jni::android_logger::ensure_android_logger_initialized();
    }

    pub(crate) fn throw_exception(env: &mut Env<'_>, class: &JNIStr, msg: impl AsRef<str>) {
        if env.exception_check() {
            return;
        }
        let jni_msg = JNIString::from(msg.as_ref());
        if let Err(_err) = env.throw_new(class, &jni_msg) {
            log_jni_error_fallback(THROW_EXCEPTION_FAILURE_MSG);
        }
    }

    #[inline]
    pub(crate) fn mark_env_bound(_env: &Env<'_>) {}

    /// Runs a JNI entrypoint body with an active [`Env`] guard inside a `catch_unwind` boundary.
    pub(crate) fn run_jni_boundary<'local, T, F>(
        unowned: &mut EnvUnowned<'local>,
        default: T,
        f: F,
    ) -> T
    where
        F: FnOnce(&mut Env<'local>) -> T,
    {
        let mut result: Option<T> = None;
        unowned
            .with_env_no_catch(|env| -> jni::errors::Result<()> {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ensure_jni_logger_initialized();
                    f(env)
                })) {
                    Ok(val) => result = Some(val),
                    Err(payload) => report_jni_panic(env, payload.as_ref()),
                }
                Ok(())
            })
            .resolve::<LogErrorAndDefault>();
        result.unwrap_or(default)
    }

    #[macro_export]
    macro_rules! throw_jni_exception {
        ($env:expr, $class:expr, $msg:expr) => {
            $crate::jni::android_runtime::throw_exception($env, $class, $msg)
        };
    }

    /// Logs a caught JNI panic and raises a Java `RuntimeException` inside a secondary
    /// `catch_unwind` guard so failure formatting can never unwind across `extern "system"`.
    pub fn report_jni_panic(env: &mut Env<'_>, payload: &(dyn Any + Send)) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let detail = crate::native_video_bridge::c_abi::panic_payload_message(payload);
            log::error!("Caught panic inside JNI boundary: {detail}");
            if env.exception_check() {
                return;
            }
            let msg = JNIString::from(FATAL_JNI_PANIC_MESSAGE);
            if let Err(_err) = env.throw_new(RUNTIME_EXCEPTION, &msg) {
                log_jni_error_fallback(THROW_EXCEPTION_FAILURE_MSG);
            }
        }))
        .is_err()
        {
            log_jni_error_fallback(FATAL_JNI_PANIC_MESSAGE);
        }
    }

    #[macro_export]
    macro_rules! jni_boundary {
        ($env:ident, $default:expr, $block:block) => {
            $crate::jni::android_runtime::run_jni_boundary(&mut $env, $default, |$env| {
                $crate::jni::android_runtime::mark_env_bound($env);
                $block
            })
        };
    }
}
