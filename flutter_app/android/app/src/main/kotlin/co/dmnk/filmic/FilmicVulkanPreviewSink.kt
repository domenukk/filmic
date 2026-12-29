package co.dmnk.filmic

import android.hardware.HardwareBuffer
import android.media.Image
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import androidx.annotation.RequiresApi
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/**
 * Injectable native Vulkan preview bridge operations so [FilmicVulkanPreviewSink] lifecycle,
 * teardown ordering, and failure fallbacks can be unit-tested on the JVM without loading
 * `libfilmic_engine.so`.
 */
internal interface VulkanPreviewNativeOps {
    fun initVulkanPreviewSurface(surface: Surface): Long

    @RequiresApi(Build.VERSION_CODES.Q)
    fun renderVulkanPreviewHardwareBuffer(
        handle: Long,
        buffer: HardwareBuffer,
        sensorOrientationDegrees: Int = 0,
        mirrorHorizontal: Boolean = false,
        cropFactor: Double = 1.0,
    ): Boolean = false

    @RequiresApi(Build.VERSION_CODES.Q)
    fun renderVulkanPreviewHardwareBufferSlot(
        handle: Long,
        buffer: HardwareBuffer,
        nextFallbackSlot: Int,
        sensorOrientationDegrees: Int = 0,
        mirrorHorizontal: Boolean = false,
        cropFactor: Double = 1.0,
        thermalThrottled: Boolean = false,
    ): Int = if (
        renderVulkanPreviewHardwareBuffer(
            handle = handle,
            buffer = buffer,
            sensorOrientationDegrees = sensorOrientationDegrees,
            mirrorHorizontal = mirrorHorizontal,
            cropFactor = cropFactor,
        )
    ) {
        FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_SLOT_BASE + nextFallbackSlot
    } else {
        FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_FAILED
    }

    fun flushVulkanPreviewInputs(handle: Long) = Unit

    fun suspendVulkanPreviewSurface(handle: Long): Boolean = true

    fun rebindVulkanPreviewSurface(handle: Long, surface: Surface): Boolean = false

    fun destroyVulkanPreviewSurface(handle: Long)
}

internal object NativeBridgeVulkanPreviewOps : VulkanPreviewNativeOps {
    override fun initVulkanPreviewSurface(surface: Surface): Long =
        FilmicNativePreviewBridge.initVulkanPreviewSurface(surface)

    @RequiresApi(Build.VERSION_CODES.Q)
    override fun renderVulkanPreviewHardwareBufferSlot(
        handle: Long,
        buffer: HardwareBuffer,
        nextFallbackSlot: Int,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        thermalThrottled: Boolean,
    ): Int = FilmicNativePreviewBridge.renderVulkanPreviewHardwareBufferSlot(
        handle = handle,
        buffer = buffer,
        sensorOrientationDegrees = sensorOrientationDegrees,
        mirrorHorizontal = mirrorHorizontal,
        cropFactor = cropFactor,
        thermalThrottled = thermalThrottled,
    )

    override fun flushVulkanPreviewInputs(handle: Long) {
        FilmicNativePreviewBridge.flushVulkanPreviewInputs(handle)
    }

    override fun suspendVulkanPreviewSurface(handle: Long): Boolean =
        FilmicNativePreviewBridge.suspendVulkanPreviewSurface(handle)

    override fun rebindVulkanPreviewSurface(handle: Long, surface: Surface): Boolean =
        FilmicNativePreviewBridge.rebindVulkanPreviewSurface(handle, surface)

    override fun destroyVulkanPreviewSurface(handle: Long) {
        FilmicNativePreviewBridge.destroyVulkanPreviewSurface(handle)
    }
}

/**
 * Result of negotiating a preview texture binding between [FilmicAndroidPreviewTexture] and
 * [FilmicVulkanPreviewSink].
 *
 * Invariant: [camera2PreviewSurface] is always `null` when [registeredTexture] is active so
 * `SurfaceProducer.surface` is never simultaneously owned by Camera2 and a Vulkan swapchain
 * (`VK_ERROR_NATIVE_WINDOW_IN_USE_KHR`).
 */
internal data class PreviewTextureBindingResult(
    val registeredTexture: RegisteredPreviewTexture?,
    val camera2PreviewSurface: Surface?,
)

/**
 * Thread-safe owner of the native Vulkan swapchain preview context (`VulkanContext`) bound to
 * Flutter's `SurfaceProducer.surface`.
 *
 * Serializes bind, zero-copy `AHardwareBuffer` frame presentation, and teardown under a leaf lock
 * so `renderVulkanPreviewHardwareBuffer` and `destroyVulkanPreviewSurface` never race and the
 * Vulkan handle is always destroyed before `SurfaceProducer.release()` runs.
 */
internal class FilmicVulkanPreviewSink(
    private val nativeOps: VulkanPreviewNativeOps = NativeBridgeVulkanPreviewOps,
    private val apiLevel: Int = Build.VERSION.SDK_INT,
    maxConsecutiveRenderFailures: Int = DEFAULT_MAX_CONSECUTIVE_RENDER_FAILURES,
    private val asyncPresent: Boolean = false,
    internal val isThermalThrottled: AtomicBoolean = AtomicBoolean(false),
    private val nowElapsedNanos: () -> Long = SystemClock::elapsedRealtimeNanos,
    private val onFallbackToEngineStream: (() -> Unit)? = null,
) {
    private class RetainedHardwareFrame(
        val buffer: HardwareBuffer,
        private val frameLease: AutoCloseable?,
        private val apiLevel: Int,
    ) : AutoCloseable {
        private val closed = AtomicBoolean(false)

        override fun close() {
            if (!closed.compareAndSet(false, true)) {
                return
            }
            if (apiLevel >= Build.VERSION_CODES.O) {
                runCatching { buffer.close() }
                    .onFailure { err -> Log.d(TAG, "HardwareBuffer.close ignored: ${err.message}") }
            }
            frameLease?.let { lease ->
                runCatching { lease.close() }
                    .onFailure { err -> Log.d(TAG, "Preview Image lease close ignored: ${err.message}") }
            }
        }
    }

    private class QueuedHardwareBufferFrame(
        val retained: RetainedHardwareFrame,
        val sensorOrientationDegrees: Int,
        val mirrorHorizontal: Boolean,
        val cropFactor: Double,
    )

    private val lock = Any()
    private val failureThreshold: Int = maxConsecutiveRenderFailures.coerceAtLeast(MIN_FAILURE_THRESHOLD)
    private var nativeHandle: Long = NO_NATIVE_HANDLE
    @Volatile
    private var activeHandleSnapshot: Long = NO_NATIVE_HANDLE
    private var boundSurface: Surface? = null
    private var boundWidth: Int = 0
    private var boundHeight: Int = 0
    private var consecutiveRenderFailures: Int = 0
    private val inFlightFrames = arrayOfNulls<RetainedHardwareFrame>(MAX_FRAMES_IN_FLIGHT)
    private var nextFallbackSlot: Int = 0
    private val pendingAsyncFrame = AtomicReference<QueuedHardwareBufferFrame?>(null)
    private val asyncDrainRunning = AtomicBoolean(false)
    private val lastAcceptedThermalFrameNanos = AtomicLong(NO_TIMESTAMP_NANOS)
    @Volatile
    private var asyncClosed = false
    @Volatile
    private var presentationPaused = false
    private val asyncExecutor: ExecutorService? = if (asyncPresent) {
        Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, RENDER_THREAD_NAME).apply {
                isDaemon = true
                priority = Thread.MAX_PRIORITY
            }
        }
    } else {
        null
    }

    val isSupportedApiLevel: Boolean
        get() = apiLevel >= MIN_VULKAN_AHB_PREVIEW_API_LEVEL

    val isVulkanGradedActive: Boolean
        get() = activeHandleSnapshot != NO_NATIVE_HANDLE

    val isPresentationPaused: Boolean
        get() = presentationPaused

    internal val activeNativeHandle: Long
        get() = activeHandleSnapshot

    /**
     * Immediately pauses live Vulkan preview frame submissions and drops any queued async frame
     * (for example on `Activity.onPause()` / `KEYCODE_HOME`) while keeping the swapchain and
     * compiled pipelines warm for zero-jank resume.
     */
    fun pausePresentation() {
        presentationPaused = true
        dropPendingAsyncFrame()
    }

    /** Resumes live Vulkan preview frame submissions after [pausePresentation]. */
    fun resumePresentation() {
        presentationPaused = false
    }

    /**
     * Negotiates [requestedRenderMode] against [previewTexture] and binds Vulkan when
     * [PreviewRenderModeWire.FLUTTER_TEXTURE] is requested on Android API 29+.
     *
     * When Vulkan initialization fails or the API level is below 29, unregisters [previewTexture]
     * and returns `registeredTexture = null` so callers fall back honestly to `engineFrameStream`
     * without bypassing live film-stock grading or leaving a blank texture registered.
     */
    fun preparePreviewTexture(
        requestedRenderMode: PreviewRenderModeWire,
        width: Int,
        height: Int,
        previewTexture: FilmicAndroidPreviewTexture,
    ): PreviewTextureBindingResult {
        if (requestedRenderMode != PreviewRenderModeWire.FLUTTER_TEXTURE) {
            detach()
            previewTexture.unregister()
            return PreviewTextureBindingResult(registeredTexture = null, camera2PreviewSurface = null)
        }
        if (!isSupportedApiLevel) {
            Log.w(
                TAG,
                "Vulkan AHB preview requires Android API $MIN_VULKAN_AHB_PREVIEW_API_LEVEL+ " +
                    "(device API $apiLevel); falling back to engineFrameStream",
            )
            detach()
            previewTexture.unregister()
            return PreviewTextureBindingResult(registeredTexture = null, camera2PreviewSurface = null)
        }
        val registered = previewTexture.registerOrResize(width, height)
        if (registered == null) {
            Log.w(TAG, "FlutterTexture unavailable on Android; falling back to engineFrameStream")
            detach()
            return PreviewTextureBindingResult(registeredTexture = null, camera2PreviewSurface = null)
        }
        if (!bind(registered)) {
            Log.w(
                TAG,
                "Vulkan AHB preview surface init failed; unregistering FlutterTexture and " +
                    "falling back to engineFrameStream",
            )
            detach()
            previewTexture.unregister()
            return PreviewTextureBindingResult(registeredTexture = null, camera2PreviewSurface = null)
        }
        // Camera2 writes into the GPU-sampled ImageReader rather than SurfaceProducer.surface,
        // because Vulkan owns the swapchain producer queue on `registered.surface`.
        return PreviewTextureBindingResult(registeredTexture = registered, camera2PreviewSurface = null)
    }

    /**
     * Detaches only the swapchain/`VkSurfaceKHR` before `SurfaceProducer.setSize(width, height)`
     * so `VkInstance`, `VkDevice`, specialized Mali pipelines, and the 3D LUT cache stay warm.
     */
    fun suspendForResize() {
        dropPendingAsyncFrame()
        var evicted: List<RetainedHardwareFrame> = emptyList()
        synchronized(lock) {
            if (nativeHandle == NO_NATIVE_HANDLE) {
                return
            }
            activeHandleSnapshot = NO_NATIVE_HANDLE
            boundSurface = null
            boundWidth = 0
            boundHeight = 0
            val suspended = runCatching { nativeOps.suspendVulkanPreviewSurface(nativeHandle) }
                .onFailure { err ->
                    Log.w(TAG, "suspendVulkanPreviewSurface threw: ${err.message}")
                }
                .getOrDefault(false)
            if (!suspended) {
                Log.w(TAG, "suspendVulkanPreviewSurface failed for handle=$nativeHandle; destroying Vulkan context")
                destroyHandleLocked()
            }
            evicted = drainInFlightLocked()
        }
        evicted.forEach { it.close() }
    }

    /**
     * Binds (or reuses/rebinds an existing) native Vulkan preview swapchain for [registered].
     * Returns `true` iff a live Vulkan preview handle is active after the call.
     */
    fun bind(registered: RegisteredPreviewTexture): Boolean {
        if (!isSupportedApiLevel) {
            detach()
            return false
        }
        dropPendingAsyncFrame()
        var evicted: List<RetainedHardwareFrame> = emptyList()
        val ok = synchronized(lock) {
            if (asyncClosed) {
                return@synchronized false
            }
            if (nativeHandle != NO_NATIVE_HANDLE &&
                activeHandleSnapshot == nativeHandle &&
                boundSurface === registered.surface &&
                boundWidth == registered.width &&
                boundHeight == registered.height
            ) {
                return@synchronized true
            }
            if (nativeHandle != NO_NATIVE_HANDLE) {
                val rebound = runCatching {
                    nativeOps.rebindVulkanPreviewSurface(nativeHandle, registered.surface)
                }.onFailure { err ->
                    Log.w(TAG, "rebindVulkanPreviewSurface threw: ${err.message}")
                }.getOrDefault(false)
                evicted = drainInFlightLocked()
                if (rebound) {
                    activeHandleSnapshot = nativeHandle
                    boundSurface = registered.surface
                    boundWidth = registered.width
                    boundHeight = registered.height
                    consecutiveRenderFailures = 0
                    return@synchronized true
                }
                destroyHandleLocked()
            } else {
                evicted = drainInFlightLocked()
            }
            val created = runCatching { nativeOps.initVulkanPreviewSurface(registered.surface) }
                .onFailure { err ->
                    Log.w(TAG, "initVulkanPreviewSurface threw: ${err.message}")
                }
                .getOrDefault(NO_NATIVE_HANDLE)
            if (created == NO_NATIVE_HANDLE) {
                return@synchronized false
            }
            nativeHandle = created
            activeHandleSnapshot = created
            boundSurface = registered.surface
            boundWidth = registered.width
            boundHeight = registered.height
            consecutiveRenderFailures = 0
            true
        }
        evicted.forEach { it.close() }
        return ok
    }

    internal fun presentHardwareBufferSource(
        sensorOrientationDegrees: Int = DEFAULT_SENSOR_ORIENTATION_DEGREES,
        mirrorHorizontal: Boolean = false,
        cropFactor: Double = DEFAULT_CROP_FACTOR,
        frameLease: AutoCloseable? = null,
        acquireHardwareBuffer: () -> HardwareBuffer?,
    ): Boolean {
        if (!isSupportedApiLevel || !isVulkanGradedActive) {
            return false
        }
        if (presentationPaused || shouldDropFrameForThermalThrottle()) {
            frameLease?.let { lease ->
                runCatching { lease.close() }
                    .onFailure { err -> Log.d(TAG, "Skipped preview frame lease close ignored: ${err.message}") }
            }
            return true
        }
        return presentHardwareBufferApi29(
            sensorOrientationDegrees = sensorOrientationDegrees,
            mirrorHorizontal = mirrorHorizontal,
            cropFactor = cropFactor,
            frameLease = frameLease,
            acquireHardwareBuffer = acquireHardwareBuffer,
        )
    }

    private fun shouldDropFrameForThermalThrottle(): Boolean {
        if (!isThermalThrottled.get()) {
            lastAcceptedThermalFrameNanos.set(NO_TIMESTAMP_NANOS)
            return false
        }
        val nowNs = nowElapsedNanos()
        val prevNs = lastAcceptedThermalFrameNanos.get()
        if (prevNs != NO_TIMESTAMP_NANOS &&
            nowNs >= prevNs &&
            (nowNs - prevNs) < THERMAL_THROTTLE_MIN_FRAME_INTERVAL_NS
        ) {
            return true
        }
        lastAcceptedThermalFrameNanos.set(nowNs)
        return false
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun presentHardwareBufferApi29(
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        frameLease: AutoCloseable?,
        acquireHardwareBuffer: () -> HardwareBuffer?,
    ): Boolean {
        val hardwareBuffer = runCatching(acquireHardwareBuffer)
            .onFailure { err ->
                Log.w(TAG, "Failed to obtain Image.hardwareBuffer for Vulkan preview: ${err.message}")
            }
            .getOrNull()
        if (hardwareBuffer == null) {
            recordUnavailableHardwareBuffer()
            return false
        }
        val executor = asyncExecutor
        if (executor != null) {
            if (asyncClosed || !isVulkanGradedActive) {
                closeBufferQuietly(hardwareBuffer)
                return false
            }
            if (presentationPaused) {
                closeBufferQuietly(hardwareBuffer)
                frameLease?.let { lease ->
                    runCatching { lease.close() }
                        .onFailure { err -> Log.d(TAG, "Paused preview frame lease close ignored: ${err.message}") }
                }
                return true
            }
            val retained = RetainedHardwareFrame(hardwareBuffer, frameLease, apiLevel)
            val queued = QueuedHardwareBufferFrame(
                retained = retained,
                sensorOrientationDegrees = sensorOrientationDegrees,
                mirrorHorizontal = mirrorHorizontal,
                cropFactor = cropFactor,
            )
            pendingAsyncFrame.getAndSet(queued)?.retained?.close()
            if (!isVulkanGradedActive || asyncClosed || presentationPaused) {
                dropPendingAsyncFrame()
                return true
            }
            scheduleAsyncDrain(executor)
            return true
        }
        val ok = renderRetainedFrame(
            retained = RetainedHardwareFrame(hardwareBuffer, null, apiLevel),
            sensorOrientationDegrees = sensorOrientationDegrees,
            mirrorHorizontal = mirrorHorizontal,
            cropFactor = cropFactor,
            retainInFlightLease = frameLease,
        )
        return ok
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun scheduleAsyncDrain(executor: ExecutorService) {
        if (!asyncDrainRunning.compareAndSet(false, true)) {
            return
        }
        try {
            executor.execute {
                drainAsyncFrames()
            }
        } catch (_: RejectedExecutionException) {
            asyncDrainRunning.set(false)
            dropPendingAsyncFrame()
        }
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun drainAsyncFrames() {
        while (true) {
            val next = pendingAsyncFrame.getAndSet(null)
            if (next == null) {
                asyncDrainRunning.set(false)
                if (pendingAsyncFrame.get() == null || !asyncDrainRunning.compareAndSet(false, true)) {
                    return
                }
                continue
            }
            if (!isVulkanGradedActive || asyncClosed || presentationPaused) {
                next.retained.close()
                continue
            }
            renderRetainedFrame(
                retained = next.retained,
                sensorOrientationDegrees = next.sensorOrientationDegrees,
                mirrorHorizontal = next.mirrorHorizontal,
                cropFactor = next.cropFactor,
                retainInFlightLease = null,
            )
        }
    }

    private fun dropPendingAsyncFrame() {
        pendingAsyncFrame.getAndSet(null)?.retained?.close()
    }

    private fun closeBufferQuietly(buffer: HardwareBuffer) {
        if (apiLevel >= Build.VERSION_CODES.O) {
            runCatching { buffer.close() }
                .onFailure { err -> Log.d(TAG, "HardwareBuffer.close ignored: ${err.message}") }
        }
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun renderRetainedFrame(
        retained: RetainedHardwareFrame,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        retainInFlightLease: AutoCloseable?,
    ): Boolean {
        var fellBack = false
        var frameToCloseNow: AutoCloseable? = null
        var evictedToCloseNow: List<RetainedHardwareFrame> = emptyList()
        val rendered = synchronized(lock) {
            val handle = nativeHandle
            if (handle == NO_NATIVE_HANDLE || activeHandleSnapshot == NO_NATIVE_HANDLE) {
                frameToCloseNow = retained
                return@synchronized false
            }
            val candidateSlot = nextFallbackSlot
            val throttled = isThermalThrottled.get()
            val outcome = runCatching {
                nativeOps.renderVulkanPreviewHardwareBufferSlot(
                    handle = handle,
                    buffer = retained.buffer,
                    nextFallbackSlot = candidateSlot,
                    sensorOrientationDegrees = sensorOrientationDegrees,
                    mirrorHorizontal = mirrorHorizontal,
                    cropFactor = cropFactor,
                    thermalThrottled = throttled,
                )
            }
                .onFailure { err ->
                    Log.w(TAG, "renderVulkanPreviewHardwareBufferSlot threw: ${err.message}")
                }
                .getOrDefault(FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_FAILED)
            when {
                outcome >= FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_SLOT_BASE -> {
                    consecutiveRenderFailures = 0
                    val slot = (outcome - FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_SLOT_BASE)
                        .mod(MAX_FRAMES_IN_FLIGHT)
                    nextFallbackSlot = (slot + 1) % MAX_FRAMES_IN_FLIGHT
                    val completed = inFlightFrames[slot]
                    inFlightFrames[slot] = if (retainInFlightLease != null) {
                        RetainedHardwareFrame(retained.buffer, retainInFlightLease, apiLevel)
                    } else {
                        retained
                    }
                    frameToCloseNow = completed
                    true
                }
                outcome == FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_SKIPPED -> {
                    consecutiveRenderFailures = 0
                    frameToCloseNow = if (retainInFlightLease != null) {
                        RetainedHardwareFrame(retained.buffer, retainInFlightLease, apiLevel)
                    } else {
                        retained
                    }
                    true
                }
                outcome == FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_NEEDS_REBIND -> {
                    frameToCloseNow = retained
                    boundWidth = 0
                    boundHeight = 0
                    fellBack = handleRenderFailureLocked("Vulkan preview swapchain requires rebind")
                    if (fellBack) {
                        evictedToCloseNow = drainInFlightLocked()
                    }
                    false
                }
                else -> {
                    frameToCloseNow = retained
                    fellBack = handleRenderFailureLocked("Vulkan AHB frame render failed")
                    if (fellBack) {
                        evictedToCloseNow = drainInFlightLocked()
                    }
                    false
                }
            }
        }
        frameToCloseNow?.close()
        evictedToCloseNow.forEach { it.close() }
        if (fellBack) {
            onFallbackToEngineStream?.invoke()
        }
        return rendered
    }

    /**
     * Records a missing `Image.hardwareBuffer` while Vulkan presentation is active so devices whose
     * HAL cannot supply GPU-sampled hardware buffers cleanly fall back to `engineFrameStream`.
     */
    internal fun recordUnavailableHardwareBuffer() {
        var evicted: List<RetainedHardwareFrame> = emptyList()
        val fellBack = synchronized(lock) {
            if (nativeHandle == NO_NATIVE_HANDLE || activeHandleSnapshot == NO_NATIVE_HANDLE) {
                false
            } else {
                handleRenderFailureLocked("Camera2 preview Image.hardwareBuffer unavailable").also {
                    if (it) {
                        evicted = drainInFlightLocked()
                    }
                }
            }
        }
        evicted.forEach { it.close() }
        if (fellBack) {
            onFallbackToEngineStream?.invoke()
        }
    }

    /**
     * Waits for all in-flight Vulkan preview submissions to finish, flushes cached AHB imports on
     * the native context, and closes all retained `ImageReader` / `HardwareBuffer` frame leases so
     * a retiring Camera2 `ImageReader` can close cleanly while keeping the Vulkan swapchain alive.
     */
    fun flushRetainedFrames() {
        dropPendingAsyncFrame()
        val toClose = synchronized(lock) {
            val handle = nativeHandle
            if (handle != NO_NATIVE_HANDLE) {
                runCatching { nativeOps.flushVulkanPreviewInputs(handle) }
                    .onFailure { err ->
                        Log.w(TAG, "flushVulkanPreviewInputs failed: ${err.message}")
                    }
            }
            drainInFlightLocked()
        }
        toClose.forEach { it.close() }
        dropPendingAsyncFrame()
    }

    /**
     * Synchronously destroys the active Vulkan preview handle (if any). Safe to call repeatedly
     * from any thread; must run before `SurfaceProducer.release()` / `onSurfaceCleanup`.
     */
    fun detach() {
        dropPendingAsyncFrame()
        val toClose = synchronized(lock) {
            destroyHandleLocked()
            drainInFlightLocked()
        }
        toClose.forEach { it.close() }
        dropPendingAsyncFrame()
    }

    fun close() {
        asyncClosed = true
        detach()
        asyncExecutor?.shutdown()
    }

    private fun drainInFlightLocked(): List<RetainedHardwareFrame> {
        val drained = ArrayList<RetainedHardwareFrame>(MAX_FRAMES_IN_FLIGHT)
        for (i in inFlightFrames.indices) {
            inFlightFrames[i]?.let { drained.add(it) }
            inFlightFrames[i] = null
        }
        nextFallbackSlot = 0
        return drained
    }

    private fun handleRenderFailureLocked(reason: String): Boolean {
        consecutiveRenderFailures += 1
        if (consecutiveRenderFailures < failureThreshold) {
            Log.w(
                TAG,
                "$reason ($consecutiveRenderFailures/$failureThreshold consecutive failures)",
            )
            return false
        }
        Log.w(
            TAG,
            "$reason ($consecutiveRenderFailures consecutive failures); tearing down Vulkan " +
                "preview handle and falling back to engineFrameStream",
        )
        destroyHandleLocked()
        return true
    }

    private fun destroyHandleLocked() {
        val handle = nativeHandle
        nativeHandle = NO_NATIVE_HANDLE
        activeHandleSnapshot = NO_NATIVE_HANDLE
        boundSurface = null
        boundWidth = 0
        boundHeight = 0
        consecutiveRenderFailures = 0
        if (handle != NO_NATIVE_HANDLE) {
            runCatching { nativeOps.destroyVulkanPreviewSurface(handle) }
                .onFailure { err ->
                    Log.w(TAG, "destroyVulkanPreviewSurface failed: ${err.message}")
                }
        }
    }

    companion object {
        private const val TAG = "FilmicVulkanSink"
        private const val RENDER_THREAD_NAME = "FilmicVulkanPreview"
        internal const val MAX_FRAMES_IN_FLIGHT = 2
        internal const val NO_NATIVE_HANDLE = FilmicNativePreviewBridge.NO_VULKAN_SURFACE_HANDLE
        internal const val MIN_VULKAN_AHB_PREVIEW_API_LEVEL = Build.VERSION_CODES.Q
        internal const val DEFAULT_MAX_CONSECUTIVE_RENDER_FAILURES = 3
        private const val MIN_FAILURE_THRESHOLD = 1
        private const val DEFAULT_SENSOR_ORIENTATION_DEGREES = 0
        private const val DEFAULT_CROP_FACTOR = 1.0
        private const val NO_TIMESTAMP_NANOS = Long.MIN_VALUE
        /**
         * Thermal pacing ceiling (~35.7 fps) under `SEVERE+` pressure: passes 100% of 30 fps
         * (`33.33 ms`) Camera2 frames with ±5 ms jitter margin (eliminating the Nyquist
         * cadence-aliasing collapse to 8–15 fps), while cleanly halving 60 fps (`16.67 ms`)
         * streams to a steady 30 fps.
         */
        internal const val THERMAL_THROTTLE_MIN_FRAME_INTERVAL_NS = 28_000_000L

        internal fun extractImageHardwareBuffer(image: Image): HardwareBuffer? =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                image.hardwareBuffer
            } else {
                null
            }
    }
}
