//! Lightweight, zero-dependency Android NDK `logcat` logger (`__android_log_write`, `S45.3`).
//!
//! Forwards `filmic_engine` [`log::Record`] events to Android `logcat` under tag `"filmic_engine"`,
//! gated by a lock-free [`AtomicBool`] runtime filter:
//! - Automatically enabled at [`log::LevelFilter::Debug`] in debug builds (`cfg!(debug_assertions)`).
//! - Controllable at runtime even in **Release builds** via
//!   `FilmicNativePreviewBridge.setNativeStageLoggingEnabled` (wired on Android when
//!   `Log.isLoggable("filmic_engine", Log.DEBUG)` is `true`, i.e.
//!   `adb shell setprop log.tag.filmic_engine DEBUG`), with zero formatting overhead when off.

#[cfg(any(target_os = "android", test))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "android")]
use std::{ffi::CStr, sync::OnceLock};

/// Android `logcat` tag (`"filmic_engine"`) queried by `Log.isLoggable("filmic_engine", Log.DEBUG)`.
#[cfg(target_os = "android")]
pub const FILMIC_ENGINE_LOGCAT_TAG: &CStr = c"filmic_engine";

#[cfg(any(target_os = "android", test))]
const CRATE_TARGET_ROOT: &str = "filmic_engine";
#[cfg(any(target_os = "android", test))]
const CRATE_TARGET_PREFIX: &str = "filmic_engine::";

/// Runtime switch controlling whether `Debug` stage-profiling records (`capture stage ...`) are
/// emitted. Defaults to `true` in debug builds and `false` in release builds.
#[cfg(any(target_os = "android", test))]
static STAGE_LOGGING_ENABLED: AtomicBool = AtomicBool::new(cfg!(debug_assertions));

#[cfg(any(target_os = "android", test))]
#[inline]
#[must_use]
pub(crate) fn is_filmic_log_target(target: &str) -> bool {
    target == CRATE_TARGET_ROOT || target.starts_with(CRATE_TARGET_PREFIX)
}

#[cfg(any(target_os = "android", test))]
#[inline]
#[must_use]
pub(crate) const fn effective_max_level(stage_debug_enabled: bool) -> log::LevelFilter {
    if stage_debug_enabled {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    }
}

#[cfg(any(target_os = "android", test))]
#[inline]
#[must_use]
pub(crate) fn should_emit_record(
    level: log::Level,
    target: &str,
    stage_debug_enabled: bool,
) -> bool {
    if !is_filmic_log_target(target) {
        return false;
    }
    match level {
        log::Level::Error | log::Level::Warn | log::Level::Info => true,
        log::Level::Debug | log::Level::Trace => stage_debug_enabled,
    }
}

/// Returns whether runtime `Debug` stage logging to Android `logcat` is currently enabled.
#[cfg(any(target_os = "android", test))]
#[inline]
#[must_use]
pub fn is_native_stage_logging_enabled() -> bool {
    STAGE_LOGGING_ENABLED.load(Ordering::Relaxed)
}

/// Enables or disables runtime `Debug` stage logging (`capture stage ...`) and updates the global
/// [`log::max_level`] filter so disabled `log::debug!` calls incur zero formatting overhead.
#[cfg(any(target_os = "android", test))]
pub fn set_native_stage_logging_enabled(enabled: bool) {
    #[cfg(target_os = "android")]
    ensure_android_logger_initialized();
    STAGE_LOGGING_ENABLED.store(enabled, Ordering::Relaxed);
    log::set_max_level(effective_max_level(enabled));
}

#[cfg(target_os = "android")]
#[inline]
#[must_use]
pub(crate) const fn level_to_android_priority(level: log::Level) -> ndk_sys::android_LogPriority {
    match level {
        log::Level::Error => ndk_sys::android_LogPriority::ANDROID_LOG_ERROR,
        log::Level::Warn => ndk_sys::android_LogPriority::ANDROID_LOG_WARN,
        log::Level::Info => ndk_sys::android_LogPriority::ANDROID_LOG_INFO,
        log::Level::Debug => ndk_sys::android_LogPriority::ANDROID_LOG_DEBUG,
        log::Level::Trace => ndk_sys::android_LogPriority::ANDROID_LOG_VERBOSE,
    }
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn format_record_message(record: &log::Record<'_>) -> String {
    let target = record.target();
    if let Some(subpath) = target.strip_prefix(CRATE_TARGET_PREFIX) {
        format!("[{subpath}] {}", record.args())
    } else {
        record.args().to_string()
    }
}

/// Zero-dependency [`log::Log`] forwarder backed by `ndk_sys::__android_log_write`.
#[cfg(target_os = "android")]
#[derive(Debug, Clone, Copy, Default)]
pub struct AndroidLogcatLogger;

#[cfg(target_os = "android")]
static ANDROID_LOGGER: AndroidLogcatLogger = AndroidLogcatLogger;
#[cfg(target_os = "android")]
static ANDROID_LOGGER_INIT: OnceLock<()> = OnceLock::new();

#[cfg(target_os = "android")]
impl log::Log for AndroidLogcatLogger {
    #[inline]
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        should_emit_record(
            metadata.level(),
            metadata.target(),
            is_native_stage_logging_enabled(),
        )
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = format_record_message(record);
        crate::vulkan::android_log::write_android_log_tagged(
            level_to_android_priority(record.level()),
            FILMIC_ENGINE_LOGCAT_TAG,
            &message,
        );
    }

    fn flush(&self) {}
}

/// Installs [`AndroidLogcatLogger`] once per process and configures [`log::max_level`].
#[cfg(target_os = "android")]
pub fn ensure_android_logger_initialized() {
    ANDROID_LOGGER_INIT.get_or_init(|| {
        let initial_enabled = is_native_stage_logging_enabled();
        match log::set_logger(&ANDROID_LOGGER) {
            Ok(()) => {
                log::set_max_level(effective_max_level(initial_enabled));
            }
            Err(_already_installed) => {
                // Another logger was already installed in this process; still raise max_level if
                // debug stage logging was requested.
                if initial_enabled && log::max_level() < log::LevelFilter::Debug {
                    log::set_max_level(log::LevelFilter::Debug);
                }
            }
        }
    });
}

/// Automatic JVM library-load hook installing the Android `logcat` logger immediately when
/// `System.loadLibrary("filmic_engine")` runs. Wrapped in `catch_unwind` so a panic can never
/// unwind across the `extern "system"` JNI boundary.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(
    _vm: *mut jni::sys::JavaVM,
    _reserved: *mut std::ffi::c_void,
) -> jni::sys::jint {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ensure_android_logger_initialized();
        jni::sys::JNI_VERSION_1_6
    })) {
        Ok(version) => version,
        Err(payload) => {
            let detail = crate::native_video_bridge::c_abi::panic_payload_message(payload.as_ref());
            log::error!("Caught panic inside JNI_OnLoad: {detail}");
            crate::vulkan::android_log::write_android_log_tagged(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR,
                FILMIC_ENGINE_LOGCAT_TAG,
                "JNI_OnLoad caught panic inside native boundary",
            );
            jni::sys::JNI_ERR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_filter_accepts_filmic_engine_and_rejects_third_party_crates() {
        assert!(is_filmic_log_target("filmic_engine"));
        assert!(is_filmic_log_target(
            "filmic_engine::api::capture::pipeline"
        ));
        assert!(!is_filmic_log_target("naga::front::wgsl"));
        assert!(!is_filmic_log_target("filmic_engine_other"));
    }

    #[test]
    fn runtime_atomic_filter_controls_debug_stage_records_and_max_level() {
        let original = is_native_stage_logging_enabled();

        set_native_stage_logging_enabled(false);
        assert!(!is_native_stage_logging_enabled());
        assert_eq!(effective_max_level(false), log::LevelFilter::Info);
        assert_eq!(log::max_level(), log::LevelFilter::Info);
        assert!(should_emit_record(
            log::Level::Error,
            "filmic_engine::jni",
            false
        ));
        assert!(should_emit_record(
            log::Level::Warn,
            "filmic_engine::jni",
            false
        ));
        assert!(should_emit_record(
            log::Level::Info,
            "filmic_engine::jni",
            false
        ));
        assert!(!should_emit_record(
            log::Level::Debug,
            "filmic_engine::api::capture::pipeline",
            false
        ));
        assert!(!should_emit_record(
            log::Level::Trace,
            "filmic_engine::api::capture::pipeline",
            false
        ));

        set_native_stage_logging_enabled(true);
        assert!(is_native_stage_logging_enabled());
        assert_eq!(effective_max_level(true), log::LevelFilter::Debug);
        assert_eq!(log::max_level(), log::LevelFilter::Debug);
        assert!(should_emit_record(
            log::Level::Debug,
            "filmic_engine::api::capture::pipeline",
            true
        ));
        assert!(should_emit_record(
            log::Level::Trace,
            "filmic_engine::api::capture::pipeline",
            true
        ));
        assert!(!should_emit_record(
            log::Level::Debug,
            "wgpu_hal::vulkan",
            true
        ));

        set_native_stage_logging_enabled(original);
    }

    #[test]
    fn record_formatter_prefixes_submodule_and_sanitizes_for_ndk_logcat() {
        let stage_msg = "capture stage develop-mosaic: 14.2 ms (100% GPU %s)";
        let formatted = format_record_message(
            &log::Record::builder()
                .args(format_args!("{stage_msg}"))
                .level(log::Level::Debug)
                .target("filmic_engine::api::capture::pipeline")
                .build(),
        );
        assert_eq!(
            formatted,
            "[api::capture::pipeline] capture stage develop-mosaic: 14.2 ms (100% GPU %s)"
        );
        let sanitized = crate::vulkan::android_log::sanitize_android_log_cstring(&formatted);
        assert_eq!(sanitized.to_str().unwrap(), formatted);
    }
}
