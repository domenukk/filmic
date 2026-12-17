//! Cross-platform workload priority and background processing pause/yield coordinator.
//!
//! Centralizes foreground capture state across Android (JNI), iOS/macOS (C-ABI), Desktop, and
//! Web (`wasm32`) so that real-time camera operations always receive 100% of CPU, GPU, and
//! hardware codec resources:
//!
//! 1. **Tier 0 — Real-time Foreground Capture (`video_recording_active` / `still_capture_active`):**
//!    Highest priority. Immediately pauses all background photo developments (RAW/DNG/Burst/JPEG)
//!    and background video clip developments (offline grading/transcoding).
//! 2. **Tier 1 — Queued Photo Development (`photo_development_count > 0`):**
//!    Runs as soon as Tier 0 is idle. While any photo is queued or developing in Rust, background
//!    video clip development remains paused so newly captured photos finish first.
//! 3. **Tier 2 — Background Video Clip Development:**
//!    Runs only when both Tier 0 and Tier 1 are completely idle, yielding between frames via
//!    [`Condvar`] with zero CPU polling overhead.
//!
//! The live viewfinder is real-time work as well: while camera preview frames are being graded
//! ([`note_live_preview_frame`] within [`LIVE_VIEWFINDER_ACTIVE_WINDOW_MS`]), background video
//! clip development also waits, so a multi-second offline grade of a 1080p clip never competes
//! with the viewfinder for the GPU queue. It resumes as soon as the viewfinder goes idle (the
//! Darkroom is open, the app is backgrounded, or the screen is off).

use std::sync::{
    Condvar, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

const MASK_VIDEO_RECORDING: u32 = 1 << 0;
const MASK_STILL_CAPTURE: u32 = 1 << 1;
const MASK_PHOTO_DEVELOPMENT: u32 = 1 << 2;
const MASK_VK_PREVIEW_COMPILING: u32 = 1 << 3;

const MASK_PAUSE_PHOTO_DEVELOPMENT: u32 = MASK_VIDEO_RECORDING | MASK_STILL_CAPTURE;
const MASK_PAUSE_GPU_WARMUP: u32 = MASK_PAUSE_PHOTO_DEVELOPMENT | MASK_VK_PREVIEW_COMPILING;
const MASK_PAUSE_VIDEO_DEVELOPMENT: u32 =
    MASK_VIDEO_RECORDING | MASK_STILL_CAPTURE | MASK_PHOTO_DEVELOPMENT;

/// Maximum cold-start headstart wait (`1,200 ms`) before background GPU capture-pipeline warm-up
/// initializes its `VkDevice` when no native Vulkan preview surface is currently registered
/// (so Darkroom-only or headless app launches never stall).
pub const VK_PREVIEW_IDLE_HEADSTART_TIMEOUT_MS: u32 = 1_200;

/// Maximum cold-start wait (`12,000 ms`) before background GPU capture-pipeline warm-up proceeds
/// while a native Vulkan preview surface is active and compiling/presenting Frame 0.
pub const VK_PREVIEW_ACTIVE_FRAME0_TIMEOUT_MS: u32 = 12_000;

/// Default maximum wait for a photo development stage when a foreground recording or still
/// capture is active (`15 s`).
pub const DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS: u32 = 15_000;

/// Default maximum wait per video frame during offline clip development (`60 s`).
pub const DEFAULT_VIDEO_DEVELOP_WAIT_TIMEOUT_MS: u32 = 60_000;

/// Minimum worker thread count for the bounded background photo Rayon pool.
pub const BG_PHOTO_POOL_MIN_THREADS: usize = 1;

/// Maximum worker thread count for the bounded background photo Rayon pool.
pub const BG_PHOTO_POOL_MAX_THREADS: usize = 4;

/// Host hardware-parallelism divisor for sizing the background photo Rayon pool.
pub const BG_PHOTO_POOL_DIVISOR: usize = 2;

/// Worker thread name prefix for the bounded background photo Rayon pool.
pub const BG_PHOTO_THREAD_PREFIX: &str = "filmic-bg-photo";

/// Fallback host parallelism when `std::thread::available_parallelism()` is unavailable.
#[cfg(not(target_arch = "wasm32"))]
const BG_PHOTO_FALLBACK_PARALLELISM: usize = 2;

/// Safety lease timeout (`10 s`) for an explicit `still_capture_active` flag so an aborted
/// platform camera callback can never stall background queues indefinitely.
const STILL_CAPTURE_LEASE_TIMEOUT_MS: f64 = 10_000.0;

/// Maximum single `Condvar::wait_timeout` slice (`250 ms`) so lease expiration and thread
/// interruption are re-evaluated periodically while sleeping.
#[cfg(not(target_arch = "wasm32"))]
const CONDVAR_WAIT_SLICE: Duration = Duration::from_millis(250);

/// Fast-path bitmask mirrored from [`WorkloadState`] so uncontended checks on every video frame
/// and photo stage require only a single `Acquire` atomic load (`< 1 ns`, zero mutex lock).
static FAST_ACTIVITY_MASK: AtomicU32 = AtomicU32::new(0);

/// How long after the most recent graded live viewfinder frame the viewfinder still counts as
/// live (`500 ms` ≈ 15 missed frames at 30 fps, so ordinary frame jitter never flips it).
pub const LIVE_VIEWFINDER_ACTIVE_WINDOW_MS: u64 = 500;

/// Re-check interval (`100 ms`) while background video development waits for the live
/// viewfinder to go idle (it stops without any explicit notification).
#[cfg(not(target_arch = "wasm32"))]
const LIVE_VIEWFINDER_IDLE_POLL: Duration = Duration::from_millis(100);

/// Milliseconds since [`process_epoch`] (offset by one, so `0` means "never") at which the most
/// recent live viewfinder frame started grading.
static LAST_LIVE_PREVIEW_FRAME_MS: AtomicU64 = AtomicU64::new(0);

/// Unit tests grade live preview frames from many modules in parallel; live viewfinder tracking
/// stays off there unless a test opts in, so unrelated tests never pause video development.
#[cfg(test)]
static LIVE_VIEWFINDER_TRACKING_FOR_TEST: AtomicBool = AtomicBool::new(false);

#[cfg(not(target_arch = "wasm32"))]
fn process_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

#[cfg(not(target_arch = "wasm32"))]
fn monotonic_ms_since_epoch() -> u64 {
    u64::try_from(process_epoch().elapsed().as_millis())
        .unwrap_or(u64::MAX - 1)
        .saturating_add(1)
}

/// Records that a live camera viewfinder frame is being graded right now.
///
/// Called once per live preview frame (all platforms share the Rust live preview grade), it
/// keeps background video clip development paused while the viewfinder is on screen.
#[inline]
pub fn note_live_preview_frame() {
    #[cfg(test)]
    if !LIVE_VIEWFINDER_TRACKING_FOR_TEST.load(Ordering::Acquire) {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    LAST_LIVE_PREVIEW_FRAME_MS.store(monotonic_ms_since_epoch(), Ordering::Release);
}

/// Returns `true` while live viewfinder frames are being graded (the most recent one started
/// within [`LIVE_VIEWFINDER_ACTIVE_WINDOW_MS`]).
#[inline]
#[must_use]
pub fn is_live_viewfinder_active() -> bool {
    let last = LAST_LIVE_PREVIEW_FRAME_MS.load(Ordering::Acquire);
    if last == 0 {
        return false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        monotonic_ms_since_epoch().saturating_sub(last) <= LIVE_VIEWFINDER_ACTIVE_WINDOW_MS
    }
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
}

/// Count of currently live native Vulkan preview swapchain surfaces ([`VulkanPreviewSurfaceGuard`]).
static ACTIVE_VK_PREVIEW_SURFACES: AtomicU32 = AtomicU32::new(0);

/// `true` once the active native Vulkan preview surface generation has submitted Frame 0; reset to
/// `false` when entering a new surface generation from `0 -> 1` or when the last surface drops.
static VK_PREVIEW_FIRST_FRAME_PRESENTED: AtomicBool = AtomicBool::new(false);

/// `true` when host thermal / camera system pressure telemetry is elevated (`fair` / `moderate`
/// or higher), instructing real-time live viewfinder grading (`engineFrameStream`) to skip modest
/// secondary blur/pyramid passes while keeping captured stills & recorded video at full fidelity.
static LIVE_PREVIEW_THERMAL_THROTTLED: AtomicBool = AtomicBool::new(false);

/// Updates whether real-time live viewfinder grading should drop modest secondary blur passes
/// under elevated device thermal pressure (`< 1 ns` atomic store).
#[inline]
pub fn set_live_preview_thermal_throttled(throttled: bool) {
    LIVE_PREVIEW_THERMAL_THROTTLED.store(throttled, Ordering::Release);
}

/// Returns `true` when host thermal / camera system pressure telemetry requests lighter real-time
/// live viewfinder grading passes (`< 1 ns` atomic load).
#[inline]
#[must_use]
pub fn is_live_preview_thermal_throttled() -> bool {
    LIVE_PREVIEW_THERMAL_THROTTLED.load(Ordering::Acquire)
}

/// Discrete resolution-scale ladder applied by the closed-loop live viewfinder frame-time
/// controller so warm devices stay near 30 fps without altering captured stills or recorded video.
pub const LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER: [f32; 4] = [1.0, 0.8, 2.0 / 3.0, 0.5];

/// Exponential smoothing factor (`alpha`) for measured live-preview frame time in milliseconds.
pub const LIVE_PREVIEW_ADAPTIVE_EWMA_ALPHA: f64 = 0.25;

/// Neutral initial EWMA frame time (`20 ms`, well inside a `33.3 ms` 30 fps frame budget).
pub const LIVE_PREVIEW_ADAPTIVE_INITIAL_EWMA_MS: f64 = 20.0;

/// Sustained EWMA threshold (`27 ms`) above which the controller steps live preview scale down.
pub const LIVE_PREVIEW_ADAPTIVE_STEP_DOWN_THRESHOLD_MS: f64 = 27.0;

/// Post-step-down EWMA seed (`22 ms`) so the smaller resolution has a clean settle window before
/// deciding whether a second step down is needed.
pub const LIVE_PREVIEW_ADAPTIVE_STEP_DOWN_RESET_EWMA_MS: f64 = 22.0;

/// Consecutive slow live-preview frames (`15`, ~0.5 s at 30 fps) required before stepping down.
pub const LIVE_PREVIEW_ADAPTIVE_STEP_DOWN_FRAMES: u32 = 15;

/// Sustained EWMA threshold (`16 ms`) below which the controller steps live preview scale back up.
pub const LIVE_PREVIEW_ADAPTIVE_STEP_UP_THRESHOLD_MS: f64 = 16.0;

/// Consecutive fast live-preview frames (`90`, ~3.0 s at 30 fps) required before stepping back up
/// to prevent visible resolution oscillation.
pub const LIVE_PREVIEW_ADAPTIVE_STEP_UP_FRAMES: u32 = 90;

const LIVE_PREVIEW_ADAPTIVE_FULL_SCALE_BITS: u32 = 1.0_f32.to_bits();

/// Lock-free mirror of [`LivePreviewAdaptiveState`]'s active resolution scale (`f32::to_bits`).
static LIVE_PREVIEW_ADAPTIVE_SCALE_BITS: AtomicU32 =
    AtomicU32::new(LIVE_PREVIEW_ADAPTIVE_FULL_SCALE_BITS);

#[derive(Debug)]
struct LivePreviewAdaptiveState {
    ladder_index: usize,
    ewma_ms: f64,
    slow_streak: u32,
    fast_streak: u32,
}

impl Default for LivePreviewAdaptiveState {
    fn default() -> Self {
        Self {
            ladder_index: 0,
            ewma_ms: LIVE_PREVIEW_ADAPTIVE_INITIAL_EWMA_MS,
            slow_streak: 0,
            fast_streak: 0,
        }
    }
}

static LIVE_PREVIEW_ADAPTIVE_STATE: OnceLock<Mutex<LivePreviewAdaptiveState>> = OnceLock::new();

fn adaptive_preview_state() -> &'static Mutex<LivePreviewAdaptiveState> {
    LIVE_PREVIEW_ADAPTIVE_STATE.get_or_init(|| Mutex::new(LivePreviewAdaptiveState::default()))
}

/// Records one measured live viewfinder grade+encode duration (in milliseconds) for closed-loop
/// resolution scaling. Samples arriving while a still capture or background photo development is
/// active are ignored so transient shutter load never downgrades the viewfinder scale.
pub fn record_live_preview_frame_ms(elapsed_ms: f64) {
    if !elapsed_ms.is_finite() || elapsed_ms <= 0.0 {
        return;
    }
    if FAST_ACTIVITY_MASK.load(Ordering::Acquire) & (MASK_STILL_CAPTURE | MASK_PHOTO_DEVELOPMENT)
        != 0
    {
        return;
    }
    let mut state = adaptive_preview_state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.ewma_ms = LIVE_PREVIEW_ADAPTIVE_EWMA_ALPHA * elapsed_ms
        + (1.0 - LIVE_PREVIEW_ADAPTIVE_EWMA_ALPHA) * state.ewma_ms;
    if state.ewma_ms > LIVE_PREVIEW_ADAPTIVE_STEP_DOWN_THRESHOLD_MS {
        state.slow_streak = state.slow_streak.saturating_add(1);
        state.fast_streak = 0;
        let max_index = LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER.len().saturating_sub(1);
        if state.slow_streak >= LIVE_PREVIEW_ADAPTIVE_STEP_DOWN_FRAMES
            && state.ladder_index < max_index
        {
            state.ladder_index += 1;
            state.slow_streak = 0;
            state.ewma_ms = LIVE_PREVIEW_ADAPTIVE_STEP_DOWN_RESET_EWMA_MS;
            LIVE_PREVIEW_ADAPTIVE_SCALE_BITS.store(
                LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER[state.ladder_index].to_bits(),
                Ordering::Release,
            );
        }
    } else if state.ewma_ms < LIVE_PREVIEW_ADAPTIVE_STEP_UP_THRESHOLD_MS {
        state.fast_streak = state.fast_streak.saturating_add(1);
        state.slow_streak = 0;
        if state.fast_streak >= LIVE_PREVIEW_ADAPTIVE_STEP_UP_FRAMES && state.ladder_index > 0 {
            state.ladder_index -= 1;
            state.fast_streak = 0;
            state.ewma_ms = LIVE_PREVIEW_ADAPTIVE_INITIAL_EWMA_MS;
            LIVE_PREVIEW_ADAPTIVE_SCALE_BITS.store(
                LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER[state.ladder_index].to_bits(),
                Ordering::Release,
            );
        }
    } else {
        state.slow_streak = 0;
        state.fast_streak = 0;
    }
}

/// Returns the active closed-loop adaptive live viewfinder resolution scale in `[0.5, 1.0]`
/// (`< 1 ns` lock-free atomic load safe to call on real-time camera preview callbacks).
#[inline]
#[must_use]
pub fn live_preview_adaptive_resolution_scale() -> f32 {
    f32::from_bits(LIVE_PREVIEW_ADAPTIVE_SCALE_BITS.load(Ordering::Acquire))
}

/// Resets the closed-loop adaptive live-preview resolution controller back to full (`1.0`) scale.
pub fn reset_live_preview_adaptive_scale() {
    let mut state = adaptive_preview_state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *state = LivePreviewAdaptiveState::default();
    LIVE_PREVIEW_ADAPTIVE_SCALE_BITS
        .store(LIVE_PREVIEW_ADAPTIVE_FULL_SCALE_BITS, Ordering::Release);
}

#[derive(Debug, Default)]
struct WorkloadState {
    video_recording_active: bool,
    still_capture_active: bool,
    still_capture_started_at: Option<crate::constants::Stopwatch>,
    photo_development_count: u32,
    vk_preview_compile_count: u32,
}

impl WorkloadState {
    #[inline]
    fn refresh_expired_leases(&mut self) -> bool {
        if self.still_capture_active
            && let Some(started_at) = self.still_capture_started_at
            && started_at.elapsed_ms_f64() >= STILL_CAPTURE_LEASE_TIMEOUT_MS
        {
            log::warn!(
                "workload_priority: still_capture_active lease exceeded {STILL_CAPTURE_LEASE_TIMEOUT_MS:.0}ms; auto-releasing"
            );
            self.still_capture_active = false;
            self.still_capture_started_at = None;
            self.sync_fast_mask();
            return true;
        }
        false
    }

    #[inline]
    const fn compute_mask(&self) -> u32 {
        let mut mask = 0_u32;
        if self.video_recording_active {
            mask |= MASK_VIDEO_RECORDING;
        }
        if self.still_capture_active {
            mask |= MASK_STILL_CAPTURE;
        }
        if self.photo_development_count > 0 {
            mask |= MASK_PHOTO_DEVELOPMENT;
        }
        if self.vk_preview_compile_count > 0 {
            mask |= MASK_VK_PREVIEW_COMPILING;
        }
        mask
    }

    #[inline]
    fn sync_fast_mask(&self) -> u32 {
        let mask = self.compute_mask();
        FAST_ACTIVITY_MASK.store(mask, Ordering::Release);
        mask
    }
}

struct WorkloadCoordinator {
    state: Mutex<WorkloadState>,
    condvar: Condvar,
}

static COORDINATOR: OnceLock<WorkloadCoordinator> = OnceLock::new();

#[inline]
fn coordinator() -> &'static WorkloadCoordinator {
    COORDINATOR.get_or_init(|| WorkloadCoordinator {
        state: Mutex::new(WorkloadState::default()),
        condvar: Condvar::new(),
    })
}

#[inline]
fn lock_state(
    coord: &'static WorkloadCoordinator,
) -> std::sync::MutexGuard<'static, WorkloadState> {
    coord
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Marks foreground video recording as active (`true`) or inactive (`false`).
///
/// When `active` transitions to `true`, in-flight photo and video developments pause at their
/// next stage/frame boundary. When `active` transitions to `false`, waiting background threads
/// are woken immediately via [`Condvar::notify_all`].
pub fn set_video_recording_active(active: bool) {
    let coord = coordinator();
    let mut state = lock_state(coord);
    let was_active = state.video_recording_active;
    state.video_recording_active = active;
    state.refresh_expired_leases();
    state.sync_fast_mask();
    drop(state);
    if was_active && !active {
        coord.condvar.notify_all();
    }
}

/// Returns `true` when a foreground video recording is currently active.
#[inline]
#[must_use]
pub fn is_video_recording_active() -> bool {
    (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & MASK_VIDEO_RECORDING) != 0
}

/// Marks a foreground still photo capture (shutter acquisition / burst readout) as active
/// (`true`) or inactive (`false`).
pub fn set_still_capture_active(active: bool) {
    let coord = coordinator();
    let mut state = lock_state(coord);
    let was_active = state.still_capture_active;
    state.still_capture_active = active;
    state.still_capture_started_at = if active {
        Some(crate::constants::Stopwatch::start())
    } else {
        None
    };
    state.sync_fast_mask();
    drop(state);
    if was_active && !active {
        coord.condvar.notify_all();
    }
}

/// Returns `true` when a foreground still photo capture is currently active.
#[inline]
#[must_use]
pub fn is_still_capture_active() -> bool {
    if (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & MASK_STILL_CAPTURE) == 0 {
        return false;
    }
    let coord = coordinator();
    let mut state = lock_state(coord);
    if state.refresh_expired_leases() {
        coord.condvar.notify_all();
    }
    state.still_capture_active
}

/// Returns the number of currently active or queued-in-engine photo developments.
#[must_use]
pub fn active_photo_development_count() -> u32 {
    if (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & MASK_PHOTO_DEVELOPMENT) == 0 {
        return 0;
    }
    let coord = coordinator();
    lock_state(coord).photo_development_count
}

/// Returns `true` when either foreground video recording or foreground still capture is active.
#[inline]
#[must_use]
pub fn is_foreground_capture_active() -> bool {
    should_pause_photo_development()
}

/// Returns `true` when background photo development (`develop_capture_file`, burst merge, DNG
/// demosaic/grade) should pause to yield resources to an active video recording or still capture.
#[inline]
#[must_use]
pub fn should_pause_photo_development() -> bool {
    let fast = FAST_ACTIVITY_MASK.load(Ordering::Acquire);
    if (fast & MASK_PAUSE_PHOTO_DEVELOPMENT) == 0 {
        return false;
    }
    if (fast & MASK_VIDEO_RECORDING) != 0 {
        return true;
    }
    is_still_capture_active()
}

/// Returns `true` when background video clip development should pause to yield resources to an
/// active video recording, an active still capture, an active/pending photo development, or the
/// live viewfinder.
#[inline]
#[must_use]
pub fn should_pause_video_development() -> bool {
    let fast = FAST_ACTIVITY_MASK.load(Ordering::Acquire);
    if (fast & MASK_PAUSE_VIDEO_DEVELOPMENT) == 0 {
        return is_live_viewfinder_active();
    }
    if (fast & (MASK_VIDEO_RECORDING | MASK_PHOTO_DEVELOPMENT)) != 0 {
        return true;
    }
    is_still_capture_active() || is_live_viewfinder_active()
}

#[cfg(not(target_arch = "wasm32"))]
fn wait_for_mask_clear(blocking_mask: u32, timeout_ms: u32) -> bool {
    if (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & blocking_mask) == 0 {
        return true;
    }
    let coord = coordinator();
    let mut state = lock_state(coord);
    if state.refresh_expired_leases() {
        coord.condvar.notify_all();
    }
    if (state.compute_mask() & blocking_mask) == 0 {
        return true;
    }
    if timeout_ms == 0 {
        return false;
    }
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    loop {
        let now = Instant::now();
        if now >= deadline {
            return (state.compute_mask() & blocking_mask) == 0;
        }
        let remaining = (deadline - now).min(CONDVAR_WAIT_SLICE);
        let (next_state, _) = coord
            .condvar
            .wait_timeout(state, remaining)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state = next_state;
        if state.refresh_expired_leases() {
            coord.condvar.notify_all();
        }
        if (state.compute_mask() & blocking_mask) == 0 {
            return true;
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn wait_for_mask_clear(blocking_mask: u32, _timeout_ms: u32) -> bool {
    (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & blocking_mask) == 0
}

/// Waits up to `timeout_ms` for any active foreground video recording or still capture to finish.
///
/// Returns `true` as soon as photo development is allowed, or `false` if the timeout elapsed
/// while foreground capture was still active.
#[inline]
#[must_use]
pub fn wait_until_photo_development_allowed(timeout_ms: u32) -> bool {
    wait_for_mask_clear(MASK_PAUSE_PHOTO_DEVELOPMENT, timeout_ms)
}

/// Waits up to `timeout_ms` for any active foreground video recording, still capture, photo
/// development, or live viewfinder to finish.
///
/// Returns `true` as soon as video clip development is allowed, or `false` if the timeout elapsed
/// while higher-priority work was still active.
#[must_use]
pub fn wait_until_video_development_allowed(timeout_ms: u32) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let remaining_ms = u32::try_from(remaining.as_millis()).unwrap_or(u32::MAX);
            if !wait_for_mask_clear(MASK_PAUSE_VIDEO_DEVELOPMENT, remaining_ms) {
                return false;
            }
            if !is_live_viewfinder_active() {
                return true;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            std::thread::sleep(remaining.min(LIVE_VIEWFINDER_IDLE_POLL));
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        wait_for_mask_clear(MASK_PAUSE_VIDEO_DEVELOPMENT, timeout_ms)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn configured_background_photo_pool_threads() -> usize {
    (std::thread::available_parallelism()
        .map_or(BG_PHOTO_FALLBACK_PARALLELISM, std::num::NonZeroUsize::get)
        / BG_PHOTO_POOL_DIVISOR)
        .clamp(BG_PHOTO_POOL_MIN_THREADS, BG_PHOTO_POOL_MAX_THREADS)
}

#[cfg(not(target_arch = "wasm32"))]
fn background_photo_pool() -> Option<&'static rayon::ThreadPool> {
    static BG_PHOTO_POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    BG_PHOTO_POOL
        .get_or_init(|| {
            let threads = configured_background_photo_pool_threads();
            match rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .thread_name(|idx| format!("{BG_PHOTO_THREAD_PREFIX}-{idx}"))
                .build()
            {
                Ok(pool) => Some(pool),
                Err(err) => {
                    log::warn!(
                        "workload_priority: failed to build {BG_PHOTO_THREAD_PREFIX} Rayon pool ({threads} threads): {err}; falling back to caller thread"
                    );
                    None
                }
            }
        })
        .as_ref()
}

/// Returns the configured worker thread count of the bounded `"filmic-bg-photo"` Rayon pool.
#[must_use]
pub fn background_photo_pool_thread_count() -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        background_photo_pool().map_or_else(
            configured_background_photo_pool_threads,
            rayon::ThreadPool::current_num_threads,
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        BG_PHOTO_POOL_MIN_THREADS
    }
}

/// Executes `op` on the bounded `"filmic-bg-photo"` Rayon pool so full-resolution background
/// photo demosaicing, spatial filters, grading, and Lanczos3 downscaling never saturate the
/// global Rayon pool used by real-time 30–60 fps live viewfinder frames.
pub fn run_in_background_photo_pool<OP, R>(op: OP) -> R
where
    OP: FnOnce() -> R + Send,
    R: Send,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(pool) = background_photo_pool() {
            #[cfg(test)]
            let inherited_sink = current_test_bg_photo_sink();
            pool.install(move || {
                #[cfg(test)]
                let _sink_guard = ScopedTestSinkGuard::install(inherited_sink);
                #[cfg(test)]
                record_test_bg_worker_thread_name();
                op()
            })
        } else {
            log::warn!(
                "workload_priority: {BG_PHOTO_THREAD_PREFIX} Rayon pool unavailable; running background photo operation directly"
            );
            op()
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        #[cfg(test)]
        record_test_bg_worker_thread_name();
        op()
    }
}

/// Waits at an inter-stage photo development checkpoint if a foreground video recording or still
/// photo capture is active, returning the elapsed wait duration in milliseconds (`0` via a single
/// `Ordering::Acquire` load on the uncontended fast path).
#[inline]
#[must_use]
pub fn wait_for_photo_development_slot() -> u64 {
    #[cfg(test)]
    record_test_yield_checkpoint();
    if (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & MASK_PAUSE_PHOTO_DEVELOPMENT) == 0 {
        return 0;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let wait_started = Instant::now();
        if !wait_until_photo_development_allowed(DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS) {
            log::debug!(
                "workload_priority: photo development resumes after {DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS} ms with foreground capture still active"
            );
        }
        u64::try_from(wait_started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _allowed = wait_until_photo_development_allowed(DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS);
        0
    }
}

/// Yields the current photo development thread if a foreground video recording or still photo
/// capture is active, resuming immediately when foreground capture completes.
#[inline]
pub fn yield_photo_development_if_foreground_active() {
    let _waited_ms = wait_for_photo_development_slot();
}

/// Briefly yields between multi-tile GPU capture submissions when the live viewfinder is actively
/// rendering so 30 fps Vulkan preview frames interleave without hitting `500 ms` fence timeouts.
#[inline]
pub fn yield_to_live_preview_if_active() {
    #[cfg(not(target_arch = "wasm32"))]
    if is_live_viewfinder_active() {
        std::thread::sleep(Duration::from_millis(
            crate::constants::LIVE_PREVIEW_GPU_INTERLEAVE_YIELD_MS,
        ));
    }
}

/// Yields the current video clip development thread if a foreground video recording, still photo
/// capture, or photo development is active, resuming immediately when higher-priority work
/// completes.
#[inline]
pub fn yield_video_development_if_needed() {
    if !wait_until_video_development_allowed(DEFAULT_VIDEO_DEVELOP_WAIT_TIMEOUT_MS) {
        log::debug!(
            "workload_priority: video development resumes after {DEFAULT_VIDEO_DEVELOP_WAIT_TIMEOUT_MS} ms with higher-priority work still active"
        );
    }
}

/// RAII scope guard held during Rust photo development (`develop_capture_file`, burst merge,
/// multi-exposure composite, darkroom RAW/RGB develop).
///
/// Entering this guard:
/// 1. Increments `photo_development_count` so background video clip development immediately pauses
///    and yields to this photo development.
/// 2. Waits for any active foreground video recording or still shutter capture to finish before
///    allowing heavy CPU/GPU photo development to proceed.
///
/// Dropping this guard decrements `photo_development_count` and wakes any paused video clip
/// development threads when the count reaches zero.
#[derive(Debug)]
pub struct PhotoDevelopmentGuard {
    _private: (),
}

impl PhotoDevelopmentGuard {
    /// Registers an active photo development and yields if a foreground video recording or still
    /// capture is currently running.
    #[must_use]
    pub fn enter() -> Self {
        let coord = coordinator();
        {
            let mut state = lock_state(coord);
            state.photo_development_count = state.photo_development_count.saturating_add(1);
            state.sync_fast_mask();
        }
        yield_photo_development_if_foreground_active();
        Self { _private: () }
    }
}

impl Drop for PhotoDevelopmentGuard {
    fn drop(&mut self) {
        let coord = coordinator();
        let mut state = lock_state(coord);
        state.photo_development_count = state.photo_development_count.saturating_sub(1);
        let now_zero = state.photo_development_count == 0;
        state.sync_fast_mask();
        drop(state);
        if now_zero {
            coord.condvar.notify_all();
        }
    }
}

/// Returns the number of currently registered native Vulkan preview surfaces.
#[inline]
#[must_use]
pub fn active_vulkan_preview_surface_count() -> u32 {
    ACTIVE_VK_PREVIEW_SURFACES.load(Ordering::Acquire)
}

/// Returns `true` once the active native Vulkan preview surface generation has submitted Frame 0.
#[inline]
#[must_use]
pub fn is_vulkan_preview_first_frame_presented() -> bool {
    VK_PREVIEW_FIRST_FRAME_PRESENTED.load(Ordering::Acquire)
}

/// Records that the native Vulkan preview swapchain submitted a live frame (`Frame 0` gate).
///
/// Subsequent frames after Frame 0 execute a single uncontended `Acquire` load and return with
/// zero mutex traffic; the first frame wakes any background GPU warm-up thread immediately.
#[inline]
pub fn note_vulkan_preview_frame_presented() {
    if VK_PREVIEW_FIRST_FRAME_PRESENTED.load(Ordering::Acquire) {
        return;
    }
    let coord = coordinator();
    let state = lock_state(coord);
    let was_presented = VK_PREVIEW_FIRST_FRAME_PRESENTED.swap(true, Ordering::AcqRel);
    drop(state);
    if !was_presented {
        coord.condvar.notify_all();
    }
}

/// Waits on the coordinator [`Condvar`] until [`is_vulkan_preview_first_frame_presented`] becomes
/// `true`, bounding the wait by `idle_timeout_ms` when no native Vulkan preview surface is open
/// (`ACTIVE_VK_PREVIEW_SURFACES == 0`) or by `active_timeout_ms` while a surface is active and
/// compiling/presenting Frame 0.
#[must_use]
pub fn wait_for_vulkan_preview_first_frame_or_timeout(
    idle_timeout_ms: u32,
    active_timeout_ms: u32,
) -> bool {
    if VK_PREVIEW_FIRST_FRAME_PRESENTED.load(Ordering::Acquire) {
        return true;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let coord = coordinator();
        let mut state = lock_state(coord);
        let started = Instant::now();
        loop {
            if VK_PREVIEW_FIRST_FRAME_PRESENTED.load(Ordering::Acquire) {
                return true;
            }
            let budget_ms = if ACTIVE_VK_PREVIEW_SURFACES.load(Ordering::Acquire) > 0 {
                active_timeout_ms
            } else {
                idle_timeout_ms
            };
            let budget = Duration::from_millis(u64::from(budget_ms));
            let elapsed = started.elapsed();
            if elapsed >= budget {
                return VK_PREVIEW_FIRST_FRAME_PRESENTED.load(Ordering::Acquire);
            }
            let remaining = budget.saturating_sub(elapsed).min(CONDVAR_WAIT_SLICE);
            let (next_state, _) = coord
                .condvar
                .wait_timeout(state, remaining)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state = next_state;
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        log::trace!(
            "wasm32 frame0 wait skipped (idle={idle_timeout_ms}, active={active_timeout_ms})"
        );
        false
    }
}

/// RAII scope guard held by each live native Vulkan preview surface (`PreviewPipeline`).
///
/// Tracks `ACTIVE_VK_PREVIEW_SURFACES` and resets the Frame-0 gate on both `0 -> 1` entry and
/// `1 -> 0` teardown so each surface generation gets contention-free Frame-0 compilation while
/// Darkroom-only or closed-surface sessions immediately revert to [`VK_PREVIEW_IDLE_HEADSTART_TIMEOUT_MS`].
#[derive(Debug)]
pub struct VulkanPreviewSurfaceGuard {
    _private: (),
}

impl VulkanPreviewSurfaceGuard {
    /// Registers a live native Vulkan preview surface.
    #[must_use]
    pub fn enter() -> Self {
        let coord = coordinator();
        let state = lock_state(coord);
        let prev = ACTIVE_VK_PREVIEW_SURFACES.fetch_add(1, Ordering::AcqRel);
        if prev == 0 {
            VK_PREVIEW_FIRST_FRAME_PRESENTED.store(false, Ordering::Release);
        }
        drop(state);
        if prev == 0 {
            coord.condvar.notify_all();
        }
        Self { _private: () }
    }
}

impl Drop for VulkanPreviewSurfaceGuard {
    fn drop(&mut self) {
        let coord = coordinator();
        let state = lock_state(coord);
        let mut cur = ACTIVE_VK_PREVIEW_SURFACES.load(Ordering::Acquire);
        let prev = loop {
            match ACTIVE_VK_PREVIEW_SURFACES.compare_exchange_weak(
                cur,
                cur.saturating_sub(1),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(prev) => break prev,
                Err(actual) => cur = actual,
            }
        };
        let now_zero = prev <= 1;
        if now_zero {
            VK_PREVIEW_FIRST_FRAME_PRESENTED.store(false, Ordering::Release);
        }
        drop(state);
        if now_zero {
            coord.condvar.notify_all();
        }
    }
}

/// Returns `true` while a native Vulkan preview pipeline compile (`ycbcr`, specialized
/// `film_grade`, or preview blur) is in flight.
#[inline]
#[must_use]
pub fn is_vulkan_preview_compiling() -> bool {
    (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & MASK_VK_PREVIEW_COMPILING) != 0
}

/// Waits up to `timeout_ms` until foreground capture AND native Vulkan preview pipeline
/// compilation are both idle.
#[inline]
#[must_use]
pub fn wait_until_gpu_warmup_allowed(timeout_ms: u32) -> bool {
    wait_for_mask_clear(MASK_PAUSE_GPU_WARMUP, timeout_ms)
}

/// Pauses background GPU capture-pipeline warm-up while `MASK_PAUSE_PHOTO_DEVELOPMENT |
/// MASK_VK_PREVIEW_COMPILING` is set, returning the elapsed wait in milliseconds (`0` on the
/// uncontended fast path).
#[inline]
#[must_use]
pub fn wait_for_gpu_warmup_slot() -> u64 {
    #[cfg(test)]
    record_test_yield_checkpoint();
    if (FAST_ACTIVITY_MASK.load(Ordering::Acquire) & MASK_PAUSE_GPU_WARMUP) == 0 {
        return 0;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let wait_started = Instant::now();
        if !wait_until_gpu_warmup_allowed(DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS) {
            log::debug!(
                "workload_priority: GPU warmup resumes after {DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS} ms with preview compile or foreground capture still active"
            );
        }
        u64::try_from(wait_started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _allowed = wait_until_gpu_warmup_allowed(DEFAULT_PHOTO_DEVELOP_WAIT_TIMEOUT_MS);
        0
    }
}

/// RAII scope guard held around native Vulkan preview shader/pipeline compilation
/// (`recreate_ycbcr_compute_pipeline`, `compile_and_cache_specialized_pipeline`, and
/// `PreviewBlurResources::create`) so background capture-pipeline warm-up yields the driver
/// compiler and wakes immediately on completion.
#[derive(Debug)]
pub struct VulkanPreviewCompileGuard {
    _private: (),
}

impl VulkanPreviewCompileGuard {
    /// Marks a native Vulkan preview pipeline compilation as in flight.
    #[must_use]
    pub fn enter() -> Self {
        let coord = coordinator();
        let mut state = lock_state(coord);
        state.vk_preview_compile_count = state.vk_preview_compile_count.saturating_add(1);
        state.sync_fast_mask();
        drop(state);
        Self { _private: () }
    }
}

impl Drop for VulkanPreviewCompileGuard {
    fn drop(&mut self) {
        let coord = coordinator();
        let mut state = lock_state(coord);
        state.vk_preview_compile_count = state.vk_preview_compile_count.saturating_sub(1);
        let now_zero = state.vk_preview_compile_count == 0;
        state.sync_fast_mask();
        drop(state);
        if now_zero {
            coord.condvar.notify_all();
        }
    }
}

/// Per-call test telemetry recording `"filmic-bg-photo"` worker dispatches and yield checkpoints
/// without cross-test interference under multi-threaded test execution.
#[cfg(test)]
#[derive(Debug, Default, Clone)]
pub(crate) struct BgPhotoTestTelemetry {
    /// Names of worker threads entered via [`run_in_background_photo_pool`].
    pub worker_thread_names: Vec<String>,
    /// Number of [`wait_for_photo_development_slot`] checkpoints traversed.
    pub yield_checkpoint_hits: usize,
}

#[cfg(test)]
type SharedBgPhotoTestSink = std::sync::Arc<Mutex<BgPhotoTestTelemetry>>;

#[cfg(test)]
std::thread_local! {
    static TEST_BG_PHOTO_SINK: std::cell::RefCell<Option<SharedBgPhotoTestSink>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
struct ScopedTestSinkGuard {
    previous: Option<SharedBgPhotoTestSink>,
}

#[cfg(test)]
impl ScopedTestSinkGuard {
    fn install(next: Option<SharedBgPhotoTestSink>) -> Self {
        let previous = TEST_BG_PHOTO_SINK.with(|cell| cell.replace(next));
        Self { previous }
    }
}

#[cfg(test)]
impl Drop for ScopedTestSinkGuard {
    fn drop(&mut self) {
        let prev = self.previous.take();
        TEST_BG_PHOTO_SINK.with(|cell| {
            let _replaced = cell.replace(prev);
        });
    }
}

#[cfg(test)]
fn current_test_bg_photo_sink() -> Option<SharedBgPhotoTestSink> {
    TEST_BG_PHOTO_SINK.with(|cell| cell.borrow().clone())
}

#[cfg(test)]
fn record_test_bg_worker_thread_name() {
    if let Some(sink) = current_test_bg_photo_sink() {
        let name = std::thread::current()
            .name()
            .unwrap_or("<unnamed>")
            .to_owned();
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .worker_thread_names
            .push(name);
    }
}

#[cfg(test)]
fn record_test_yield_checkpoint() {
    if let Some(sink) = current_test_bg_photo_sink() {
        let mut guard = sink
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.yield_checkpoint_hits = guard.yield_checkpoint_hits.saturating_add(1);
    }
}

/// Runs `op` while capturing per-thread [`BgPhotoTestTelemetry`] across both the calling thread
/// and any `"filmic-bg-photo"` worker threads entered via [`run_in_background_photo_pool`].
#[cfg(test)]
pub(crate) fn capture_background_photo_telemetry<F, R>(op: F) -> (R, BgPhotoTestTelemetry)
where
    F: FnOnce() -> R,
{
    let sink = std::sync::Arc::new(Mutex::new(BgPhotoTestTelemetry::default()));
    let _guard = ScopedTestSinkGuard::install(Some(std::sync::Arc::clone(&sink)));
    let output = op();
    let telemetry = sink
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    (output, telemetry)
}

/// Resets all workload priority flags to idle (used by unit tests).
#[cfg(test)]
pub(crate) fn reset_workload_priority_for_test() {
    let coord = coordinator();
    let mut state = lock_state(coord);
    state.video_recording_active = false;
    state.still_capture_active = false;
    state.still_capture_started_at = None;
    state.photo_development_count = 0;
    state.vk_preview_compile_count = 0;
    ACTIVE_VK_PREVIEW_SURFACES.store(0, Ordering::Release);
    VK_PREVIEW_FIRST_FRAME_PRESENTED.store(false, Ordering::Release);
    LIVE_PREVIEW_THERMAL_THROTTLED.store(false, Ordering::Release);
    reset_live_preview_adaptive_scale();
    state.sync_fast_mask();
    drop(state);
    LAST_LIVE_PREVIEW_FRAME_MS.store(0, Ordering::Release);
    LIVE_VIEWFINDER_TRACKING_FOR_TEST.store(false, Ordering::Release);
    coord.condvar.notify_all();
}

#[cfg(test)]
mod tests;
