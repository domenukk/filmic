package co.dmnk.filmic

import android.graphics.ImageFormat
import android.hardware.HardwareBuffer
import android.media.Image
import android.media.ImageReader
import android.os.SystemClock
import android.util.Log
import java.nio.ByteBuffer
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/** Telemetry read from the live camera session only when a populated preview snapshot is polled. */
internal interface PreviewFrameTelemetrySource {
    val latestPreviewExposureTimeNs: Long?
    val latestPreviewIso: Int?
    val latestPreviewPostRawSensitivityBoost: Int
    val latestPreviewFocusDistanceDiopters: Float?
    val latestPreviewAperture: Float?
    val latestActivePhysicalCameraId: String?
    val latestDetectedFaces: List<Map<String, Double>>
    val latestPreviewAfState: Int?
    fun consumeAfSceneChanged(): Boolean
}

/**
 * Throttles, publishes, and polls Camera2 `YUV_420_888` preview frames into
 * [FilmicNativePreviewBridge] and stages video frames for [VideoRecordingSession].
 */
internal class FilmicPreviewFramePump(
    private val isDebuggable: Boolean,
    private val videoRecordingSession: VideoRecordingSession?,
    private val vulkanPreviewSink: FilmicVulkanPreviewSink? = null,
    private val nowElapsedMs: () -> Long = SystemClock::elapsedRealtime,
) {
    private class PreviewRgbSnapshot(
        val width: Int,
        val height: Int,
        val rgbBytes: ByteArray,
        val cropFactor: Double,
        val cameraId: String?,
    )

    private val latestPreviewRgb = AtomicReference<PreviewRgbSnapshot?>(null)
    private val unreadPreviewRgb = AtomicReference<PreviewRgbSnapshot?>(null)
    private val latestQrDetectionJson = AtomicReference<String?>(null)
    private val qrScanInFlight = AtomicBoolean(false)
    private val qrScanExecutor: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "FilmicQrScan").apply {
            isDaemon = true
            priority = Thread.MIN_PRIORITY + 1
        }
    }
    private var qrYPlaneScratch: ByteBuffer? = null
    @Volatile
    private var qrScannerEnabled: Boolean = true
    @Volatile
    private var lastQrScanElapsedMs: Long = 0L
    @Volatile
    private var lastPreviewConvertElapsedMs: Long = 0L
    @Volatile
    private var lastPreviewPollElapsedMs: Long = 0L
    @Volatile
    private var observedPollCadenceMs: Long = MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS
    @Volatile
    private var preferFullRateReadback: Boolean = false
    private var convertNsSum = 0L
    private var convertCount = 0

    internal val isPreferFullRateActive: Boolean
        get() = preferFullRateReadback

    fun setQrScannerEnabled(enabled: Boolean) {
        qrScannerEnabled = enabled
        if (!enabled) {
            latestQrDetectionJson.set(null)
        }
    }

    fun shutdown() {
        qrScannerEnabled = false
        latestQrDetectionJson.set(null)
        qrScanExecutor.shutdownNow()
        qrYPlaneScratch = null
    }

    fun markSessionOpening() {
        lastPreviewConvertElapsedMs = 0L
        lastQrScanElapsedMs = 0L
        lastPreviewPollElapsedMs = nowElapsedMs()
        preferFullRateReadback = false
    }

    fun clearSnapshots() {
        latestPreviewRgb.set(null)
        unreadPreviewRgb.set(null)
        latestQrDetectionJson.set(null)
    }

    fun reset() {
        clearSnapshots()
        lastPreviewConvertElapsedMs = 0L
        lastQrScanElapsedMs = 0L
        preferFullRateReadback = false
    }

    internal fun stagePreviewSnapshotForTest(
        width: Int,
        height: Int,
        cropFactor: Double,
        cameraId: String?,
    ) {
        val snapshot = PreviewRgbSnapshot(
            width = width,
            height = height,
            rgbBytes = EMPTY_RGB_BYTES,
            cropFactor = cropFactor,
            cameraId = cameraId,
        )
        latestPreviewRgb.set(snapshot)
        unreadPreviewRgb.set(snapshot)
    }

    fun pollFrameMap(
        active: PreviewFrameTelemetrySource?,
        previewRenderMode: PreviewRenderModeWire? = null,
        previewTextureId: Long? = null,
        previewTextureWidth: Int? = null,
        previewTextureHeight: Int? = null,
        preferFullRate: Boolean = false,
    ): Map<String, Any?>? {
        val pollNowMs = nowElapsedMs()
        val prevPollMs = lastPreviewPollElapsedMs
        if (prevPollMs > 0L && pollNowMs > prevPollMs) {
            observedPollCadenceMs = (pollNowMs - prevPollMs)
                .coerceIn(MIN_PREVIEW_CONVERT_INTERVAL_MS, MIN_TEXTURE_IDLE_READBACK_INTERVAL_MS)
        }
        lastPreviewPollElapsedMs = pollNowMs
        preferFullRateReadback = preferFullRate
        return unreadPreviewRgb.getAndSet(null)?.let { snapshot ->
            val effectiveExpNs = active?.latestPreviewExposureTimeNs
            val effectiveIso = HardwareCameraPluginRules.computeEffectivePreviewIso(
                active?.latestPreviewIso,
                active?.latestPreviewPostRawSensitivityBoost ?: 0,
            )
            val effectiveDiopters = active?.latestPreviewFocusDistanceDiopters?.toDouble()
            val effectiveAperture = active?.latestPreviewAperture?.toDouble()
            val activePhysicalCameraId = active?.latestActivePhysicalCameraId
            val afSceneChanged = active?.consumeAfSceneChanged() ?: false
            val isRecordingAudio = videoRecordingSession?.isRecording == true
            val audioLevels = if (isRecordingAudio) VideoRecordingAudio.latestLiveAmplitude() else null
            buildMap<String, Any?> {
                put(CameraKey.WIDTH, snapshot.width)
                put(CameraKey.HEIGHT, snapshot.height)
                put(CameraKey.RGB_BYTES, snapshot.rgbBytes)
                put(CameraKey.CROP_FACTOR, snapshot.cropFactor)
                put(CameraKey.CAMERA_ID, snapshot.cameraId)
                put(CameraKey.DETECTED_FACES, active?.latestDetectedFaces ?: emptyList<Map<String, Double>>())
                put(CameraArg.EXPOSURE_TIME_NS, effectiveExpNs)
                put(CameraArg.ISO, effectiveIso)
                put(CameraArg.FOCUS_DIOPTERS_OR_NORM, effectiveDiopters)
                put(CameraKey.AF_STATE, AfStateWire.fromCamera2(active?.latestPreviewAfState).wire)
                put(CameraKey.AF_SCENE_CHANGED, afSceneChanged)
                put(CameraKey.APERTURE_F_NUMBER, effectiveAperture)
                put(CameraKey.ACTIVE_PHYSICAL_CAMERA_ID, activePhysicalCameraId)
                put(CameraKey.AUDIO_RMS_LINEAR, audioLevels?.first)
                put(CameraKey.AUDIO_PEAK_LINEAR, audioLevels?.second)
                latestQrDetectionJson.getAndSet(null)?.let { qrJson ->
                    put(CameraKey.QR_DETECTION_JSON, qrJson)
                }
                if (previewRenderMode != null) {
                    put(CameraKey.PREVIEW_RENDER_MODE, previewRenderMode.wire)
                    put(CameraKey.PREVIEW_TEXTURE_ID, previewTextureId)
                    put(CameraKey.PREVIEW_TEXTURE_WIDTH, previewTextureWidth)
                    put(CameraKey.PREVIEW_TEXTURE_HEIGHT, previewTextureHeight)
                }
            }
        }
    }

    fun processReaderFrame(
        reader: ImageReader,
        selection: CameraSelection,
        cpuWidth: Int,
        cpuHeight: Int,
        mirrorHorizontal: Boolean,
        activeSessionProvider: () -> ActiveCameraSession?,
        pendingZoomFactor: Double,
        previewRotationDegreesProvider: () -> Int = { selection.sensorOrientationDegrees },
        cpuDimensionsProvider: (() -> Pair<Int, Int>)? = null,
    ) {
        var stagedVideoNanos: Long? = null
        // Shared read lock allows `cameraThread` and `FilmicVulkanPreview` async `Image.close()`
        // to proceed concurrently with zero contention while still preventing
        // `CameraSessionConfigurer.closeReaders` (write lock) from unmapping planes mid-read.
        CameraSessionConfigurer.withReaderReadLock(reader) {
            if (activeSessionProvider()?.isClosed == true) {
                return
            }
            val image = try {
                reader.acquireLatestImage()
            } catch (err: IllegalStateException) {
                Log.w(TAG, "Preview reader closed during acquireLatestImage", err)
                null
            } ?: return
            StartupTrace.markFirstPreviewFrame()
            val arrivalNanos = SystemClock.elapsedRealtimeNanos()
            // Sensor start-of-exposure time (same `elapsedRealtimeNanos` base, so continuous across a
            // camera switch) gives evenly spaced PTS; arrival time jitters with thread scheduling.
            val captureNanos =
                if (selection.hasRealtimeSensorTimestamps) image.timestamp else arrivalNanos
            val imageRefs = java.util.concurrent.atomic.AtomicInteger(1)
            fun releaseImageRef() {
                if (imageRefs.decrementAndGet() == 0) {
                    CameraSessionConfigurer.withReaderReadLock(reader) {
                        runCatching { image.close() }
                            .onFailure { err ->
                                Log.d(TAG, "Preview Image.close ignored: ${err.message}")
                            }
                    }
                }
            }
            var vulkanLease: AutoCloseable? = null
            var imageTransferredToVulkan = false
            try {
                val nowMs = nowElapsedMs()
                val active = activeSessionProvider()
                val appliedCrop = active?.currentPreviewCropFactor ?: pendingZoomFactor
                val previewSoftwareCrop = active?.effectiveSoftwarePreviewCropFactor ?: appliedCrop
                val effectiveRotationDegrees = previewRotationDegreesProvider()
                val zoomValid = active == null ||
                    active.isPreviewFrameAtCurrentZoom(
                        captureNanos,
                        selection.hasRealtimeSensorTimestamps,
                    )
                val isOffscreenPaused =
                    nowMs - lastPreviewPollElapsedMs > OFFSCREEN_VULKAN_PAUSE_WINDOW_MS
                if (zoomValid && !isOffscreenPaused) {
                    val leaseClosed = java.util.concurrent.atomic.AtomicBoolean(false)
                    imageRefs.incrementAndGet()
                    val lease = AutoCloseable {
                        if (leaseClosed.compareAndSet(false, true)) {
                            releaseImageRef()
                        }
                    }
                    vulkanLease = lease
                    imageTransferredToVulkan = dispatchVulkanPreviewFrame(
                        sensorOrientationDegrees = effectiveRotationDegrees,
                        mirrorHorizontal = mirrorHorizontal,
                        cropFactor = previewSoftwareCrop,
                        frameLease = lease,
                    ) {
                        FilmicVulkanPreviewSink.extractImageHardwareBuffer(image)
                    }
                }
                if (active != null && active.shouldSamplePreviewLuma(nowMs)) {
                    CameraSessionConfigurer.samplePreviewLumaY(
                        image = image,
                        spotNormRect = active.activeDiscreteSpotMeteringRoi(),
                    )?.let { meanY ->
                        active.onPreviewLumaSampled(meanY, nowMs)
                    }
                }
                val stageTarget = videoRecordingSession?.activeStageTarget(selection)
                if (stageTarget != null) {
                    val stagedVideo = FilmicNativePreviewBridge.stageYuvFrameForVideo(
                        image = image,
                        targetWidth = stageTarget.width,
                        targetHeight = stageTarget.height,
                        sensorOrientationDegrees = stageTarget.transform.rotationDegrees,
                        mirrorHorizontal = stageTarget.transform.mirrorHorizontal,
                        cropFactor = appliedCrop,
                        captureNanos = captureNanos,
                    )
                    if (stagedVideo) {
                        stagedVideoNanos = captureNanos
                    }
                }
                if (zoomValid && !isOffscreenPaused && stageTarget == null) {
                    maybeScheduleYPlaneQrScan(
                        image = image,
                        rotationDegrees = effectiveRotationDegrees,
                        cropFactor = previewSoftwareCrop,
                        nowMs = nowMs,
                    )
                }
                if (zoomValid && (!isOffscreenPaused || stageTarget != null)) {
                    val (baseCpuWidth, baseCpuHeight) = cpuDimensionsProvider?.invoke()
                        ?: (cpuWidth to cpuHeight)
                    val swapCpuAxes = HardwareCameraPluginRules.isQuarterTurnRotated(effectiveRotationDegrees) !=
                        HardwareCameraPluginRules.isQuarterTurnRotated(selection.sensorOrientationDegrees)
                    val effectiveCpuWidth = if (swapCpuAxes) baseCpuHeight else baseCpuWidth
                    val effectiveCpuHeight = if (swapCpuAxes) baseCpuWidth else baseCpuHeight
                    val isVulkanTextureActive = vulkanPreviewSink?.isVulkanGradedActive == true
                    val canPollCpu = unreadPreviewRgb.get() == null ||
                        nowMs - lastPreviewPollElapsedMs <= PREVIEW_POLL_ACTIVE_WINDOW_MS
                    if (canPollCpu) {
                        val (targetCpuWidth, targetCpuHeight) = if (isVulkanTextureActive && !preferFullRateReadback) {
                            scaleDownScopeThumbEven(effectiveCpuWidth, effectiveCpuHeight)
                        } else {
                            effectiveCpuWidth to effectiveCpuHeight
                        }
                        val minIntervalMs = resolvePreviewConvertIntervalMs(
                            isRecordingStaged = stageTarget != null,
                            isVulkanTextureActive = isVulkanTextureActive,
                            preferFullRate = preferFullRateReadback,
                            observedPollCadenceMs = observedPollCadenceMs,
                        )
                        val previousSnapshot = latestPreviewRgb.get()
                        val cropChanged = (!isVulkanTextureActive || preferFullRateReadback) &&
                            previousSnapshot != null &&
                            kotlin.math.abs(previousSnapshot.cropFactor - appliedCrop) > CROP_CHANGE_BYPASS_EPSILON
                        val dimsChanged = previousSnapshot != null &&
                            (previousSnapshot.width != targetCpuWidth ||
                                previousSnapshot.height != targetCpuHeight)
                        if (previousSnapshot == null ||
                            cropChanged ||
                            dimsChanged ||
                            nowMs - lastPreviewConvertElapsedMs >= minIntervalMs
                        ) {
                            lastPreviewConvertElapsedMs = nowMs
                            val convertStartNs = System.nanoTime()
                            val publishedDirect = FilmicNativePreviewBridge.publishYuvFrame(
                                image = image,
                                targetWidth = targetCpuWidth,
                                targetHeight = targetCpuHeight,
                                sensorOrientationDegrees = effectiveRotationDegrees,
                                mirrorHorizontal = mirrorHorizontal,
                                cropFactor = previewSoftwareCrop,
                            )
                            recordConvertTiming(
                                System.nanoTime() - convertStartNs,
                                image.width,
                                image.height,
                            )
                            if (publishedDirect) {
                                val snapshot = PreviewRgbSnapshot(
                                    width = targetCpuWidth,
                                    height = targetCpuHeight,
                                    rgbBytes = EMPTY_RGB_BYTES,
                                    cropFactor = appliedCrop,
                                    cameraId = selection.cameraId,
                                )
                                latestPreviewRgb.set(snapshot)
                                unreadPreviewRgb.set(snapshot)
                            } else {
                                Log.w(TAG, "Native YUV conversion unavailable; dropping preview frame")
                            }
                        }
                    }
                }
            } finally {
                if (!imageTransferredToVulkan) {
                    vulkanLease?.close()
                }
                releaseImageRef()
            }
        }
        stagedVideoNanos?.let { nanos ->
            videoRecordingSession?.onVideoFrameStagedAsync(nanos)
        }
    }

    internal fun dispatchVulkanPreviewFrame(
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        frameLease: AutoCloseable? = null,
        acquireHardwareBuffer: () -> HardwareBuffer?,
    ): Boolean {
        val vulkanSink = vulkanPreviewSink ?: return false
        if (!vulkanSink.isVulkanGradedActive) {
            return false
        }
        return vulkanSink.presentHardwareBufferSource(
            sensorOrientationDegrees = sensorOrientationDegrees,
            mirrorHorizontal = mirrorHorizontal,
            cropFactor = cropFactor,
            frameLease = frameLease,
            acquireHardwareBuffer = acquireHardwareBuffer,
        )
    }

    /**
     * Copies the full-resolution Camera2 `Y`-plane (luminance only, zero YUV→RGB work) into a
     * single reusable scratch array at `~2 Hz` and scans it off-thread in Rust (`rqrr`) so dense
     * Filmic Recipe QR codes decode cleanly even while zero-copy Vulkan preview downscales CPU
     * scope readback to `160px`. The Camera2 [Image] is never retained across the scan.
     */
    private fun maybeScheduleYPlaneQrScan(
        image: Image,
        rotationDegrees: Int,
        cropFactor: Double,
        nowMs: Long,
    ) {
        if (image.format == ImageFormat.YCBCR_P010 ||
            !qrScannerEnabled ||
            qrScanExecutor.isShutdown ||
            nowMs - lastQrScanElapsedMs < MIN_QR_SCAN_INTERVAL_MS ||
            !qrScanInFlight.compareAndSet(false, true)
        ) {
            return
        }
        var submitted = false
        try {
            val yPlane = image.planes.firstOrNull() ?: return
            val srcW = image.width
            val srcH = image.height
            val rowStride = yPlane.rowStride
            val pixelStride = yPlane.pixelStride
            if (srcW < MIN_QR_SCAN_DIM_PX || srcH < MIN_QR_SCAN_DIM_PX || rowStride <= 0 || pixelStride <= 0) {
                return
            }
            val minRowBytes = (srcW - 1).toLong() * pixelStride + 1L
            val requiredLong = (srcH - 1).toLong() * rowStride + minRowBytes
            if (requiredLong <= 0L || requiredLong > MAX_QR_Y_PLANE_BYTES) {
                return
            }
            val requiredBytes = requiredLong.toInt()
            val duplicate = yPlane.buffer.duplicate()
            duplicate.position(0)
            if (duplicate.remaining() < requiredBytes) {
                return
            }
            val existing = qrYPlaneScratch
            val scratch = if (existing != null && existing.capacity() >= requiredBytes) {
                existing
            } else {
                ByteBuffer.allocateDirect(requiredBytes).also { qrYPlaneScratch = it }
            }
            duplicate.limit(requiredBytes)
            scratch.clear()
            scratch.put(duplicate)
            scratch.flip()
            lastQrScanElapsedMs = nowMs
            qrScanExecutor.execute {
                try {
                    if (!qrScannerEnabled) {
                        return@execute
                    }
                    val json = FilmicNativePreviewBridge.scanQrFromYPlaneDirect(
                        yBuffer = scratch,
                        byteLimit = requiredBytes,
                        width = srcW,
                        height = srcH,
                        rowStride = rowStride,
                        pixelStride = pixelStride,
                        rotationDegrees = rotationDegrees,
                        cropFactor = cropFactor,
                    )
                    if (json != null && qrScannerEnabled) {
                        latestQrDetectionJson.set(json)
                    }
                } finally {
                    qrScanInFlight.set(false)
                }
            }
            submitted = true
        } catch (err: RejectedExecutionException) {
            Log.d(TAG, "QR scan task skipped (executor shutting down): ${err.message}")
        } catch (err: RuntimeException) {
            Log.d(TAG, "QR Y-plane copy skipped: ${err.message}")
        } finally {
            if (!submitted) {
                qrScanInFlight.set(false)
            }
        }
    }

    /** Throttled logcat timing of YUV→RGB conversion + native publish (debug builds only). */
    private fun recordConvertTiming(elapsedNs: Long, srcWidth: Int, srcHeight: Int) {
        if (!isDebuggable) {
            return
        }
        convertNsSum += elapsedNs
        convertCount += 1
        if (convertCount >= CONVERT_TIMING_LOG_EVERY) {
            Log.d(
                TAG,
                "FilmicPerfKotlin: convert+publish avg ${convertNsSum / convertCount / NANOS_PER_MILLI_DOUBLE} ms " +
                    "(src ${srcWidth}x$srcHeight)",
            )
            convertNsSum = 0L
            convertCount = 0
        }
    }

    companion object {
        private const val TAG = "FilmicPreviewPump"
        internal const val MIN_PREVIEW_CONVERT_INTERVAL_MS = 8L
        internal const val MIN_RECORDING_PREVIEW_CONVERT_INTERVAL_MS = 33L
        internal const val MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS = 90L
        internal const val IDLE_POLL_CADENCE_THRESHOLD_MS = 450L
        internal const val MIN_TEXTURE_IDLE_READBACK_INTERVAL_MS = 900L
        private const val CROP_CHANGE_BYPASS_EPSILON = 0.01
        private const val PREVIEW_POLL_ACTIVE_WINDOW_MS = 250L
        internal const val OFFSCREEN_VULKAN_PAUSE_WINDOW_MS = 2_500L
        private const val TEXTURE_SCOPE_THUMB_MAX_EDGE = 160
        private const val MIN_QR_SCAN_INTERVAL_MS = 450L
        private const val MIN_QR_SCAN_DIM_PX = 16
        private const val MAX_QR_Y_PLANE_BYTES = 16 * 1024 * 1024L
        private const val MIN_EVEN_THUMB_DIM = 2
        private const val CONVERT_TIMING_LOG_EVERY = 30
        private const val NANOS_PER_MILLI_DOUBLE = 1_000_000.0
        private val EMPTY_RGB_BYTES = ByteArray(0)

        /**
         * Proportionally scales `(width, height)` down so the longer edge is at most
         * [TEXTURE_SCOPE_THUMB_MAX_EDGE] (`160px`, rounded to even dimensions >= 2), avoiding
         * `9×` wasted DMA-BUF YUV→RGB gathers when zero-copy Vulkan `FlutterTexture` owns the
         * viewfinder and CPU frames are only used for scopes, sharpness, and shutter-card thumbs.
         */
        internal fun scaleDownScopeThumbEven(width: Int, height: Int): Pair<Int, Int> {
            val safeW = width.coerceAtLeast(MIN_EVEN_THUMB_DIM)
            val safeH = height.coerceAtLeast(MIN_EVEN_THUMB_DIM)
            val longEdge = maxOf(safeW, safeH)
            if (longEdge <= TEXTURE_SCOPE_THUMB_MAX_EDGE) {
                return safeW to safeH
            }
            val scaledW = ((safeW.toLong() * TEXTURE_SCOPE_THUMB_MAX_EDGE + longEdge / 2) / longEdge)
                .toInt()
                .and( MIN_EVEN_THUMB_DIM.inv() + 1 )
                .coerceAtLeast(MIN_EVEN_THUMB_DIM)
            val scaledH = ((safeH.toLong() * TEXTURE_SCOPE_THUMB_MAX_EDGE + longEdge / 2) / longEdge)
                .toInt()
                .and( MIN_EVEN_THUMB_DIM.inv() + 1 )
                .coerceAtLeast(MIN_EVEN_THUMB_DIM)
            return scaledW to scaledH
        }

        /**
         * Returns the CPU YUV→RGB readback throttle interval: full-rate ([MIN_PREVIEW_CONVERT_INTERVAL_MS])
         * when Dart requests bitmap overlays ([preferFullRate]); `~1 Hz`
         * ([MIN_TEXTURE_IDLE_READBACK_INTERVAL_MS]) when Vulkan `FlutterTexture` is active and Dart
         * is idling at `1000 ms` (`observedPollCadenceMs >= 450 ms`); `~11 Hz`
         * ([MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS]) when scopes/AF-reticle are polling actively;
         * or normal recording/preview cadence.
         */
        internal fun resolvePreviewConvertIntervalMs(
            isRecordingStaged: Boolean,
            isVulkanTextureActive: Boolean,
            preferFullRate: Boolean = false,
            observedPollCadenceMs: Long = MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS,
        ): Long = when {
            preferFullRate -> MIN_PREVIEW_CONVERT_INTERVAL_MS
            isVulkanTextureActive && observedPollCadenceMs >= IDLE_POLL_CADENCE_THRESHOLD_MS ->
                MIN_TEXTURE_IDLE_READBACK_INTERVAL_MS
            isVulkanTextureActive -> MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS
            isRecordingStaged -> MIN_RECORDING_PREVIEW_CONVERT_INTERVAL_MS
            else -> MIN_PREVIEW_CONVERT_INTERVAL_MS
        }
    }
}
