//! Dynamic `libandroid.so` loader (`dlopen`/`dlsym` + `OnceLock`) for Android API 26+
//! `AHardwareBuffer_*` NDK symbols (`fromHardwareBuffer`, `describe`, `acquire`, `release`).
//!
//! Resolving these entrypoints at runtime keeps `libfilmic_engine.so` free of undefined API 26+
//! `AHardwareBuffer_*` symbols so `minSdk = 24` builds remain 100% loadable on API 24–25 devices.

use std::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::MaybeUninit,
    sync::OnceLock,
};

use jni::sys::{JNIEnv as SysJniEnv, jobject};

/// Android Bionic `RTLD_NOW` flag (`<dlfcn.h>` differs between LP64 and LP32).
#[cfg(target_pointer_width = "64")]
const ANDROID_RTLD_NOW: c_int = 0x0002;
#[cfg(not(target_pointer_width = "64"))]
const ANDROID_RTLD_NOW: c_int = 0x0000;

type AhbFromHardwareBufferFn =
    unsafe extern "C" fn(*mut SysJniEnv, jobject) -> *mut ndk_sys::AHardwareBuffer;
type AhbDescribeFn =
    unsafe extern "C" fn(*const ndk_sys::AHardwareBuffer, *mut ndk_sys::AHardwareBuffer_Desc);
type AhbAcquireFn = unsafe extern "C" fn(*mut ndk_sys::AHardwareBuffer);
type AhbReleaseFn = unsafe extern "C" fn(*mut ndk_sys::AHardwareBuffer);

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[derive(Clone, Copy)]
struct AhbApi {
    from_hardware_buffer: AhbFromHardwareBufferFn,
    describe: AhbDescribeFn,
    acquire: AhbAcquireFn,
    release: AhbReleaseFn,
}

unsafe fn lookup_symbol(handle: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    // SAFETY: `handle` is a valid non-null `dlopen` handle and `name` is a NUL-terminated C string.
    let sym = unsafe { dlsym(handle, name.as_ptr()) };
    if sym.is_null() {
        log::warn!(
            "FilmicVulkanPreview: {} unavailable in libandroid.so",
            name.to_string_lossy()
        );
        None
    } else {
        Some(sym)
    }
}

fn load_ahb_api() -> Option<AhbApi> {
    static API_CACHE: OnceLock<Option<AhbApi>> = OnceLock::new();
    *API_CACHE.get_or_init(|| {
        // SAFETY: `libandroid.so` is a static NUL-terminated C string and `dlopen` is a standard
        // Android Bionic `libdl` entrypoint. The handle is intentionally retained for process
        // lifetime because the cached function pointers reference `libandroid.so`.
        let handle = unsafe { dlopen(c"libandroid.so".as_ptr(), ANDROID_RTLD_NOW) };
        if handle.is_null() {
            log::warn!("FilmicVulkanPreview: dlopen(libandroid.so) returned null");
            return None;
        }
        // SAFETY: `handle` is non-null; each looked-up Android API 26+ `AHardwareBuffer_*` symbol
        // matches the exact C ABI signature declared in `<android/hardware_buffer{,_jni}.h>`.
        unsafe {
            let from_hb_sym = lookup_symbol(handle, c"AHardwareBuffer_fromHardwareBuffer")?;
            let describe_sym = lookup_symbol(handle, c"AHardwareBuffer_describe")?;
            let acquire_sym = lookup_symbol(handle, c"AHardwareBuffer_acquire")?;
            let release_sym = lookup_symbol(handle, c"AHardwareBuffer_release")?;
            Some(AhbApi {
                from_hardware_buffer: std::mem::transmute::<*mut c_void, AhbFromHardwareBufferFn>(
                    from_hb_sym,
                ),
                describe: std::mem::transmute::<*mut c_void, AhbDescribeFn>(describe_sym),
                acquire: std::mem::transmute::<*mut c_void, AhbAcquireFn>(acquire_sym),
                release: std::mem::transmute::<*mut c_void, AhbReleaseFn>(release_sym),
            })
        }
    })
}

/// Returns `true` when all four Android API 26+ `AHardwareBuffer_*` symbols resolved cleanly.
#[must_use]
pub(crate) fn is_available() -> bool {
    load_ahb_api().is_some()
}

/// Resolves the borrowed native `AHardwareBuffer*` backing a Java `android.hardware.HardwareBuffer`.
///
/// # Safety
/// `env` must be a valid JNI interface pointer and `hardware_buffer` must be a non-null Java
/// `HardwareBuffer` kept alive for the lifetime of the returned borrowed pointer.
pub(crate) unsafe fn from_hardware_buffer(
    env: *mut SysJniEnv,
    hardware_buffer: jobject,
) -> Option<*mut ndk_sys::AHardwareBuffer> {
    let api = load_ahb_api()?;
    // SAFETY: Caller guarantees valid `env` and live `hardware_buffer`; `api.from_hardware_buffer`
    // is the dynamically resolved Android NDK `AHardwareBuffer_fromHardwareBuffer` symbol.
    let ptr = unsafe { (api.from_hardware_buffer)(env, hardware_buffer) };
    if ptr.is_null() { None } else { Some(ptr) }
}

/// Queries the [`ndk_sys::AHardwareBuffer_Desc`] of `ahb_ptr` via `AHardwareBuffer_describe`.
///
/// # Safety
/// `ahb_ptr` must be a valid non-null `AHardwareBuffer` pointer.
///
/// # Errors
/// Returns an error if `ahb_ptr` is null or Android API 26+ `AHardwareBuffer` symbols are absent.
pub(crate) unsafe fn describe(
    ahb_ptr: *const ndk_sys::AHardwareBuffer,
) -> Result<ndk_sys::AHardwareBuffer_Desc, String> {
    if ahb_ptr.is_null() {
        return Err("Vulkan: preview AHardwareBuffer pointer is null".to_string());
    }
    let Some(api) = load_ahb_api() else {
        return Err(
            "Vulkan: AHardwareBuffer_describe unavailable (requires Android API 26+)".to_string(),
        );
    };
    let mut desc = MaybeUninit::<ndk_sys::AHardwareBuffer_Desc>::uninit();
    // SAFETY: `ahb_ptr` is non-null and valid per caller contract; `AHardwareBuffer_describe`
    // initializes all fields of `desc`.
    unsafe {
        (api.describe)(ahb_ptr, desc.as_mut_ptr());
        Ok(desc.assume_init())
    }
}

/// Acquires an NDK reference count on `ahb_ptr`. Returns `false` if unavailable or `ahb_ptr` is
/// null (leaving reference counts untouched).
///
/// # Safety
/// `ahb_ptr` must be a valid non-null `AHardwareBuffer` pointer.
pub(crate) unsafe fn acquire(ahb_ptr: *mut ndk_sys::AHardwareBuffer) -> bool {
    if ahb_ptr.is_null() {
        return false;
    }
    let Some(api) = load_ahb_api() else {
        log::warn!("FilmicVulkanPreview: AHardwareBuffer_acquire unavailable");
        return false;
    };
    // SAFETY: `ahb_ptr` is non-null and valid per caller contract.
    unsafe { (api.acquire)(ahb_ptr) };
    true
}

/// Releases a previously acquired NDK reference count on `ahb_ptr` (safe no-op if unavailable or
/// `ahb_ptr` is null).
///
/// # Safety
/// `ahb_ptr` must be a valid pointer previously passed to [`acquire`].
pub(crate) unsafe fn release(ahb_ptr: *mut ndk_sys::AHardwareBuffer) {
    if ahb_ptr.is_null() {
        return;
    }
    let Some(api) = load_ahb_api() else {
        return;
    };
    // SAFETY: `ahb_ptr` is non-null and valid per caller contract.
    unsafe { (api.release)(ahb_ptr) };
}
