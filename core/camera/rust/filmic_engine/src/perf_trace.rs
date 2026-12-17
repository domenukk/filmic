//! Lightweight stage timing for the live preview path, written straight to
//! Android logcat (tag `FilmicPerfRust`) via the NDK, throttled to one line
//! per `LOG_EVERY_N_FRAMES` frames. No-op on other platforms.

use std::{
    any::Any,
    sync::{
        Mutex, Once,
        atomic::{AtomicU32, Ordering},
    },
};

const LOG_EVERY_N_FRAMES: u32 = 30;

static FRAME_COUNTER: AtomicU32 = AtomicU32::new(0);
static ACCUMULATED: Mutex<Vec<(&'static str, f64)>> = Mutex::new(Vec::new());

/// Adds `ms` to the running total for `stage` in the current reporting window.
pub fn record(stage: &'static str, ms: f64) {
    match ACCUMULATED.lock() {
        Ok(mut acc) => {
            if let Some(entry) = acc.iter_mut().find(|(name, _)| *name == stage) {
                entry.1 += ms;
            } else {
                acc.push((stage, ms));
            }
        }
        Err(err) => log::debug!("perf_trace: ACCUMULATED mutex poisoned in record: {err}"),
    }
}

/// Marks the end of one frame; every `LOG_EVERY_N_FRAMES` frames logs the
/// average per-stage time and resets the window.
pub fn end_frame() {
    let n = FRAME_COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    if n < LOG_EVERY_N_FRAMES {
        return;
    }
    FRAME_COUNTER.store(0, Ordering::Relaxed);
    let line = match ACCUMULATED.lock() {
        Ok(mut acc) => {
            let parts: Vec<String> = acc
                .iter()
                .map(|(name, total)| format!("{name}={:.1}ms", total / f64::from(n)))
                .collect();
            acc.clear();
            parts.join(" ")
        }
        Err(err) => {
            log::warn!("perf_trace: ACCUMULATED mutex poisoned in end_frame: {err}");
            return;
        }
    };
    write_log(&line);
}

#[cfg(target_os = "android")]
pub(crate) fn write_log(line: &str) {
    crate::vulkan::android_log::write_android_log_tagged(
        ndk_sys::android_LogPriority::ANDROID_LOG_INFO,
        c"FilmicPerfRust",
        line,
    );
}

#[cfg(not(target_os = "android"))]
pub(crate) fn write_log(_line: &str) {}

const NON_STRING_PANIC_PAYLOAD: &str = "non-string panic payload";
const UNKNOWN_PANIC_LOCATION: &str = "unknown location";

fn panic_payload_text(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or(NON_STRING_PANIC_PAYLOAD)
}

/// Installs, once per process, a panic hook that writes the panic location and message to the
/// platform log before running the previous hook. A panic surfaced through FFI only carries its
/// message, so this is what makes a release-build failure traceable to a source line.
pub(crate) fn install_panic_location_logger() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let location = info
                .location()
                .map_or_else(|| UNKNOWN_PANIC_LOCATION.to_owned(), ToString::to_string);
            write_log(&format!(
                "panic at {location}: {}",
                panic_payload_text(info.payload())
            ));
            previous_hook(info);
        }));
    });
}
