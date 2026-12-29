package co.dmnk.filmic

import android.content.Context
import android.graphics.Rect
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.MeteringRectangle
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.SystemClock
import android.util.Log
import android.util.Size
import android.view.Surface
import androidx.annotation.RequiresApi
import java.util.concurrent.atomic.AtomicBoolean

/**
 * An open Camera2 device with a running preview and full-resolution RAW / JPEG readers attached.
 *
 * [open] blocks while Camera2 calls back on [Handler]; it must therefore be
 * called from a thread other than the handler's looper.
 */
class ActiveCameraSession private constructor(
    val selection: CameraSelection,
    val device: CameraDevice,
    @Volatile var session: CameraCaptureSession,
    private val previewReader: ImageReader,
    private val previewListener: ImageReader.OnImageAvailableListener,
    val previewSurface: Surface?,
    rawReader: ImageReader?,
    val maxRawReader: ImageReader?,
    val jpegReader: ImageReader,
    val previewTarget: Size,
    private val handler: Handler,
    private val deviceClosed: AtomicBoolean,
    private val activeSessionRef: java.util.concurrent.atomic.AtomicReference<ActiveCameraSession?>,
    initialStrippedPhysicalCameraId: Boolean,
    initialRecordingSurface: Surface? = null,
    initialDedicatedRecordingPreviewReader: ImageReader? = null,
    initialJpegAttachedInSession: Boolean = true,
    initialVideoRecordingFps: Int? = null,
    initialVideoStabilizationMode: VideoStabilizationModeWire? = null,
    initialVideoLockedExposureTimeNs: Long? = null,
    initialRecordingIs10BitLog: Boolean = false,
    initialP010PreviewSize: Size? = null,
    private val isThermalThrottledProvider: () -> Boolean = { false },
) : PreviewFrameTelemetrySource {
    private val closed = AtomicBoolean(false)
    private val closeListeners = java.util.concurrent.CopyOnWriteArrayList<() -> Unit>()
    @Volatile var rawReader: ImageReader? = rawReader
        private set
    private val exposureTracker = BoundedAutoExposureTracker()
    private val sensorExposureBounds: SensorExposureBounds? = SensorExposureBounds.fromSelection(selection)
    internal val afCoordinator = CameraAutofocusCoordinator(
        scheduler = HandlerDelayedTaskScheduler(handler),
        initialApertureFNumber = CameraSelector.minPositiveApertureOrNull(
            selection.characteristics.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES),
        ),
        initialActivePhysicalCameraId = selection.physicalCameraId,
    )

    val isClosed: Boolean
        get() = closed.get() || deviceClosed.get()

    internal fun addCloseListener(listener: () -> Unit): AutoCloseable {
        if (isClosed) {
            listener()
            return AutoCloseable { }
        }
        closeListeners.add(listener)
        if (isClosed && closeListeners.remove(listener)) {
            listener()
        }
        return AutoCloseable { closeListeners.remove(listener) }
    }

    @Volatile private var physicalCameraIdStripped: Boolean = initialStrippedPhysicalCameraId
    @Volatile private var exposureCompensationIndex: Int = 0
    internal val recordingControlState = VideoRecordingControlState(
        initialRecordingActive = initialRecordingSurface != null,
        initialFps = initialVideoRecordingFps ?: DEFAULT_VIDEO_RECORDING_FPS,
        initialStabilizationMode = initialVideoStabilizationMode,
        initialLockedExposureTimeNs = initialVideoLockedExposureTimeNs,
    )
    private val videoRecordingActive: Boolean get() = recordingControlState.isRecordingActive
    private val videoRecordingFps: Int get() = recordingControlState.targetFps
    internal val activeVideoStabilizationMode: VideoStabilizationModeWire?
        get() = recordingControlState.stabilizationMode
    internal val activeVideoLockedExposureTimeNs: Long?
        get() = recordingControlState.lockedExposureTimeNs
    @Volatile private var recordingSurface: Surface? = initialRecordingSurface
    @Volatile private var is10BitLogSurfaceRecording: Boolean =
        initialRecordingSurface != null && initialRecordingIs10BitLog
    @Volatile private var dedicatedRecordingPreviewReader: ImageReader? = initialDedicatedRecordingPreviewReader
    @Volatile var activeP010PreviewSize: Size? =
        if (initialDedicatedRecordingPreviewReader != null) initialP010PreviewSize else null
        private set
    @Volatile var isJpegAttachedInSession: Boolean = initialJpegAttachedInSession
        private set
    @Volatile private var videoZoomBaseRatio: Float = selection.ispZoomBaseRatio
    @Volatile private var previewCropFactor: Double = MIN_PREVIEW_CROP_FACTOR
    @Volatile private var activeZoomRatio: Float = ActiveCameraPreviewRequests.clampZoomRatio(
        selection,
        if (initialRecordingSurface != null) {
            selection.ispZoomBaseRatio
        } else {
            CameraSessionConfigurer.resolveBaseControlZoomRatio(
                unzoomedControlZoomRatio = selection.unzoomedControlZoomRatio,
                ispZoomBaseRatio = selection.ispZoomBaseRatio,
                strippedPhysicalCameraId = initialStrippedPhysicalCameraId,
            )
        },
    )
    @Volatile private var flashConfig: FlashConfiguration = FlashConfiguration()
    @Volatile private var afAssistPulseActive: Boolean = false
    @Volatile private var stillFlashAeModeOverride: Int? = null
    private val afAssistTimeoutRunnable = Runnable { disarmAfAssistPulse() }

    /** `true` while the capture session is swapped for / from HLG10 Surface recording. */
    @Volatile private var zoomSessionSwitching: Boolean = false

    /** `elapsedRealtimeNanos` when the last HLG10 Surface attach / detach finished. */
    @Volatile private var zoomSessionSwitchedAtNanos: Long = Long.MIN_VALUE

    internal val isPhysicalCameraIdStripped: Boolean
        get() = physicalCameraIdStripped

    private val effectiveBaseControlZoomRatio: Float
        get() = CameraSessionConfigurer.resolveBaseControlZoomRatio(
            unzoomedControlZoomRatio = selection.unzoomedControlZoomRatio,
            ispZoomBaseRatio = selection.ispZoomBaseRatio,
            strippedPhysicalCameraId = physicalCameraIdStripped,
        )

    val isSurfaceRecordingActive: Boolean
        get() = recordingSurface != null

    /**
     * Authoritative sensor/preview source dimensions used for swapchain and CPU aspect sizing:
     * switches to `P010_HLG10` `p010PreviewSize` while an exclusive 10-bit P010 preview stream is
     * active, otherwise matches `selection.negativeSize`.
     */
    val effectivePreviewAspectSourceSize: Size
        get() = activeP010PreviewSize ?: selection.negativeSize

    /** Software preview crop: `1.0` while Surface recording drives `CONTROL_ZOOM_RATIO` in ISP. */
    val effectiveSoftwarePreviewCropFactor: Double
        get() = if (recordingSurface != null) MIN_PREVIEW_CROP_FACTOR else previewCropFactor

    override val latestPreviewExposureTimeNs: Long? get() = exposureTracker.latestPreviewExposureTimeNs
    override val latestPreviewIso: Int? get() = exposureTracker.latestPreviewIso
    override val latestPreviewPostRawSensitivityBoost: Int get() = exposureTracker.latestPreviewPostRawSensitivityBoost
    override val latestPreviewFocusDistanceDiopters: Float? get() = afCoordinator.latestPreviewFocusDistanceDiopters
    override val latestPreviewAfState: Int? get() = afCoordinator.latestPreviewAfState
    val latestPreviewAeState: Int? get() = afCoordinator.latestPreviewAeState
    val latestLensState: Int? get() = afCoordinator.latestLensState
    override val latestPreviewAperture: Float? get() = afCoordinator.latestPreviewAperture
    override val latestActivePhysicalCameraId: String? get() = afCoordinator.latestActivePhysicalCameraId

    /** Refreshes repeating preview AE FPS ceiling when system thermal pressure toggles. */
    fun refreshPreviewForThermalChange() {
        if (!isClosed && !videoRecordingActive) {
            handler.post {
                if (!isClosed && !videoRecordingActive && !shutterCapturePending) {
                    updateRepeatingPreview(triggerAf = false, cancelAf = false)
                }
            }
        }
    }

    internal val isAfAssistPulseActive: Boolean get() = afAssistPulseActive
    internal val activeAfMeteringRegions: Array<MeteringRectangle>? get() = afCoordinator.afMeteringRegions
    internal val activeMeteringRegions: Array<MeteringRectangle>? get() = afCoordinator.meteringRegions
    internal val activeAfRegionSpecs: List<WeightedMeteringRegion>? get() = afCoordinator.afRegionSpecs
    internal val activeAeRegionSpecs: List<WeightedMeteringRegion>? get() = afCoordinator.aeRegionSpecs
    internal val isAfLockedOrTapPinned: Boolean get() = afCoordinator.isAfLockedOrTapPinned

    internal val repeatingPreviewSync = RepeatingPreviewSyncController()
    private val shutterCapturePending: Boolean get() = repeatingPreviewSync.shutterCapturePending
    override var latestDetectedFaces: List<Map<String, Double>> = emptyList()
        private set

    val isShutterCapturePending: Boolean get() = shutterCapturePending

    override fun consumeAfSceneChanged(): Boolean = afCoordinator.consumeAfSceneChanged()

    internal fun activeDiscreteSpotMeteringRoi(): NormalizedRoi? {
        if (afCoordinator.continuousTrackingRegions) return null
        val spotRect = afCoordinator.aeRegionSpecs?.firstOrNull()?.rect ?: return null
        val baseRatio = if (recordingSurface != null) videoZoomBaseRatio else effectiveBaseControlZoomRatio
        val effectiveZoom = activeZoomRatio / baseRatio.coerceAtLeast(MIN_UNIT_ZOOM_RATIO)
        return CameraSessionConfigurer.computeSpotPreviewRoi(
            spotRect = spotRect,
            activeRect = SensorPixelRect.fromAndroidRect(sensorActiveArrayRect()),
            zoomRatio = effectiveZoom,
        )
    }

    fun notifyShutterCaptureStarting() {
        repeatingPreviewSync.notifyShutterCaptureStarting()
    }

    fun clearShutterCapturePending() {
        repeatingPreviewSync.clearShutterCapturePending(
            isClosed = isClosed,
            releaseHalfPressAfLock = ::releaseHalfPressAfLockIfNeeded,
            flushDeferredRepeatingUpdate = { updateRepeatingPreview(triggerAf = false, cancelAf = false) },
        )
    }

    /** Releases a shutter half-press AF lock and disarms any temporary AF-assist pulse on gesture cancel. */
    fun cancelShutterHalfPress(): Boolean {
        val wasHalfPressLocked = afCoordinator.halfPressAfLocked
        val hadAfAssistPulse = afAssistPulseActive
        if (hadAfAssistPulse) {
            disarmAfAssistPulse()
        }
        if (isClosed || shutterCapturePending) {
            afCoordinator.releaseHalfPressAfLockIfNeeded()
            return false
        }
        val releasedAf = releaseHalfPressAfLockIfNeeded()
        return wasHalfPressLocked || hadAfAssistPulse || releasedAf
    }

    private fun releaseHalfPressAfLockIfNeeded(): Boolean {
        if (!afCoordinator.releaseHalfPressAfLockIfNeeded()) {
            return false
        }
        if (!isClosed) {
            runCatching { updateRepeatingPreview(triggerAf = false, cancelAf = selection.supportsAfLock) }
                .onFailure { err -> Log.d(TAG, "Release half-press AF lock skipped: ${err.message}") }
        }
        return true
    }

    val isManualExposureActive: Boolean get() = exposureTracker.isManualExposureActive
    val activeManualExposureTimeNs: Long? get() = exposureTracker.manualExposureTimeNs
    val activeManualIso: Int? get() = exposureTracker.manualIso
    val hasAutoExposureLimits: Boolean get() = exposureTracker.hasAutoExposureLimits
    val isBoundedAutoExposureActive: Boolean get() = exposureTracker.isBoundedAutoExposureActive
    val activeBoundedAeExposureTimeNs: Long? get() = exposureTracker.boundedAeExposureTimeNs
    val activeBoundedAeIso: Int? get() = exposureTracker.boundedAeIso
    val activeManualFocusDiopters: Float? get() = afCoordinator.manualFocusDiopters
    val activeExposureCompensationIndex: Int get() = exposureCompensationIndex
    val activeAeLocked: Boolean get() = selection.supportsAeLock && afCoordinator.isAeLockedOrTapPinned
    val activeAwbLocked: Boolean get() = afCoordinator.awbLocked
    val activeFlashConfiguration: FlashConfiguration get() = flashConfig
    val currentReferenceLumaY: Double get() = exposureTracker.referenceConvergedLumaY
    val currentZoomRatio: Float get() = activeZoomRatio

    /** `CONTROL_ZOOM_RATIO` for still captures, avoiding double crop during HLG10 Surface recording. */
    val stillCaptureZoomRatio: Float
        get() = StillRequests.stillZoomRatio(
            surfaceRecording = recordingSurface != null,
            activeZoomRatio = activeZoomRatio,
            baseZoomRatio = clampZoomRatio(effectiveBaseControlZoomRatio),
        )

    val currentPreviewCropFactor: Double get() = previewCropFactor

    fun shouldSamplePreviewLuma(nowElapsedMs: Long): Boolean =
        exposureTracker.shouldSamplePreviewLuma(
            nowElapsedMs = nowElapsedMs,
            isClosed = isClosed,
            aeLocked = afCoordinator.isAeLockedOrTapPinned,
            afAssistPulseActive = afAssistPulseActive,
            autoFlashActive = flashConfig.flashMode == FlashModeWire.AUTO,
        )

    fun setZoomFactor(zoomFactor: Double): Boolean {
        val safeCrop = if (zoomFactor.isFinite()) {
            zoomFactor.coerceIn(MIN_PREVIEW_CROP_FACTOR, MAX_PREVIEW_CROP_FACTOR)
        } else {
            MIN_PREVIEW_CROP_FACTOR
        }
        previewCropFactor = safeCrop
        if (recordingSurface != null) {
            activeZoomRatio = clampZoomRatio(safeCrop.toFloat() * videoZoomBaseRatio)
            updateRepeatingPreview(triggerAf = false, cancelAf = false)
        }
        return true
    }

    fun setFlashConfiguration(config: FlashConfiguration): Boolean {
        flashConfig = config
        if (!config.afAssistLight.isEnabled || config.flashMode.isContinuousTorch) {
            handler.removeCallbacks(afAssistTimeoutRunnable)
            afAssistPulseActive = false
        }
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return selection.supportsFlash || selection.supportsTorch
    }

    private fun armAfAssistPulseIfNeeded(continuousTracking: Boolean): Boolean {
        val shouldPulse = FlashControl.shouldPulseAfAssist(
            supportsTorch = selection.supportsTorch,
            config = flashConfig,
            continuousTracking = continuousTracking,
            isManualFocusActive = afCoordinator.manualFocusDiopters != null,
            videoRecordingActive = videoRecordingActive,
        )
        if (!shouldPulse) return false
        afAssistPulseActive = true
        handler.removeCallbacks(afAssistTimeoutRunnable)
        handler.postDelayed(afAssistTimeoutRunnable, AF_ASSIST_SAFETY_TIMEOUT_MS)
        return true
    }

    fun disarmAfAssistPulse() {
        handler.removeCallbacks(afAssistTimeoutRunnable)
        if (afAssistPulseActive) {
            afAssistPulseActive = false
            if (!isClosed) {
                updateRepeatingPreview(triggerAf = false, cancelAf = false, allowDuringStillCapture = true)
            }
        }
    }

    fun beginStillFlashAePrecapture(aeMode: Int, precaptureCallback: CameraCaptureSession.CaptureCallback): Boolean {
        if (isClosed) return false
        stillFlashAeModeOverride = aeMode
        updateRepeatingPreview(triggerAf = false, cancelAf = false, allowDuringStillCapture = true)
        return runCatching {
            val trigger = buildPreviewBuilder().apply {
                set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, CameraMetadata.CONTROL_AE_PRECAPTURE_TRIGGER_START)
            }.build()
            session.capture(trigger, precaptureCallback, handler)
            true
        }.onFailure { err ->
            Log.w(TAG, "AE precapture trigger failed: ${err.message}", err)
        }.getOrDefault(false)
    }

    fun endStillFlashAePrecapture() {
        if (stillFlashAeModeOverride != null) {
            stillFlashAeModeOverride = null
            if (!isClosed) {
                updateRepeatingPreview(triggerAf = false, cancelAf = false, allowDuringStillCapture = true)
            }
        }
    }

    fun selectPhysicalSubCamera(physicalCameraId: String): Boolean {
        if (recordingSurface != null) {
            videoZoomBaseRatio = selection.ispZoomRatioForPhysicalId(physicalCameraId)
            previewCropFactor = MIN_PREVIEW_CROP_FACTOR
            activeZoomRatio = clampZoomRatio(videoZoomBaseRatio)
            updateRepeatingPreview(triggerAf = false, cancelAf = false)
            return true
        }
        activeZoomRatio = if (selection.physicalCameras.any { it.cameraId == physicalCameraId }) {
            clampZoomRatio(effectiveBaseControlZoomRatio)
        } else {
            effectiveBaseControlZoomRatio
        }
        previewCropFactor = MIN_PREVIEW_CROP_FACTOR
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return true
    }

    private fun clampZoomRatio(requested: Float): Float =
        ActiveCameraPreviewRequests.clampZoomRatio(selection, requested)

    private val previewCaptureCallback = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureStarted(
            session: CameraCaptureSession,
            request: CaptureRequest,
            timestamp: Long,
            frameNumber: Long,
        ) {
            val tag = request.tag
            if (tag is AfTriggerRequestTag) {
                afCoordinator.onAfTriggerCaptureStarted(scanEpoch = tag.scanEpoch, frameNumber = frameNumber)
            }
        }

        override fun onCaptureCompleted(
            session: CameraCaptureSession,
            request: CaptureRequest,
            result: TotalCaptureResult,
        ) {
            val tag = request.tag
            if (tag is AfTriggerRequestTag) {
                afCoordinator.onAfTriggerCaptureStarted(scanEpoch = tag.scanEpoch, frameNumber = result.frameNumber)
            }
            val update = ActiveCameraPreviewRequests.processPreviewCaptureResult(
                selection = selection,
                physicalCameraIdStripped = physicalCameraIdStripped,
                activeArrayRect = sensorActiveArrayRect(),
                previewCropFactor = previewCropFactor,
                afAssistPulseActive = afAssistPulseActive,
                exposureTracker = exposureTracker,
                sensorExposureBounds = sensorExposureBounds,
                afCoordinator = afCoordinator,
                result = result,
            )
            latestDetectedFaces = update.detectedFaces
            if (update.shouldDisarmAfAssist) {
                disarmAfAssistPulse()
            }
            if (update.shouldRefreshRepeating) {
                updateRepeatingPreview(triggerAf = false, cancelAf = update.shouldCancelAfRepeating)
            }
        }
    }

    private fun sensorActiveArrayRect(): Rect =
        selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE)
            ?: Rect(0, 0, selection.negativeSize.width, selection.negativeSize.height)

    fun setVideoRecordingActive(
        active: Boolean,
        fps: Int = videoRecordingFps,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
    ): Boolean {
        if (active) {
            recordingControlState.startSdrRecording(
                fps = fps,
                stabilizationMode = stabilizationMode,
                lockedExposureTimeNs = lockedExposureTimeNs,
            )
            handler.removeCallbacks(afAssistTimeoutRunnable)
            afAssistPulseActive = false
        } else {
            recordingControlState.reset()
        }
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return true
    }

    fun currentCapabilitiesMap(supportsCameraFlip: Boolean = true): Map<String, Any?> {
        val effectiveSelection = if (rawReader == null && maxRawReader == null && (selection.raw != null || selection.maxRaw != null)) {
            selection.copy(raw = null, maxRaw = null)
        } else {
            selection
        }
        return effectiveSelection.toCapabilitiesMap(
            supportsCameraFlip = supportsCameraFlip,
            supportsCameraSwitchWhileRecording = recordingSurface == null,
            supportsStillCaptureWhileRecording = isJpegAttachedInSession,
        )
    }

    fun setFocusMeteringPoint(
        normX: Double,
        normY: Double,
        sensorLeft: Int,
        sensorTop: Int,
        sensorRight: Int,
        sensorBottom: Int,
        continuousTracking: Boolean = false,
        onComplete: ((Boolean) -> Unit)? = null,
    ): Boolean {
        if (continuousTracking &&
            CameraSessionConfigurer.isFullFrameSensorRect(
                sensorLeft = sensorLeft,
                sensorTop = sensorTop,
                sensorRight = sensorRight,
                sensorBottom = sensorBottom,
                negativeWidth = selection.negativeSize.width,
                negativeHeight = selection.negativeSize.height,
            )
        ) {
            if (afAssistPulseActive) {
                disarmAfAssistPulse()
            }
            return afCoordinator.resetToFullFrameMetering(
                isSessionClosed = isClosed,
                applyRepeatingUpdate = { action ->
                    updateRepeatingPreview(
                        triggerAf = action.triggerAf,
                        cancelAf = action.cancelAf,
                        triggerScanEpoch = action.triggerScanEpoch,
                    )
                },
                onComplete = onComplete,
            )
        }
        val activePixelRect = SensorPixelRect.fromAndroidRect(sensorActiveArrayRect())
        val aePixelRect = CameraSessionConfigurer.buildMeteringPixelRect(
            activeRect = activePixelRect,
            normX = normX,
            normY = normY,
            sensorLeft = sensorLeft,
            sensorTop = sensorTop,
            sensorRight = sensorRight,
            sensorBottom = sensorBottom,
            negativeWidth = selection.negativeSize.width,
            negativeHeight = selection.negativeSize.height,
        )
        val aeRegions = if (selection.supportsExposureRegions) {
            listOf(WeightedMeteringRegion(aePixelRect, MeteringRectangle.METERING_WEIGHT_MAX))
        } else {
            emptyList()
        }
        val afRegions = if (selection.supportsFocusRegions) {
            CameraSessionConfigurer.buildDualWeightAfRegions(
                activeRect = activePixelRect,
                focusCenterX = aePixelRect.centerX,
                focusCenterY = aePixelRect.centerY,
                maxAfRegions = selection.maxAfRegions,
                cropFactor = previewCropFactor,
            )
        } else {
            emptyList()
        }
        val canFocus = selection.supportsFocusRegions &&
            selection.supportsAfLock &&
            selection.minFocusDistanceDiopters > CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS
        val pulsedAfAssist = if (!continuousTracking && canFocus && !shutterCapturePending && !isClosed) {
            armAfAssistPulseIfNeeded(continuousTracking = false)
        } else {
            if (continuousTracking && afAssistPulseActive) {
                disarmAfAssistPulse()
            }
            false
        }
        return afCoordinator.beginFocusMeteringPoint(
            aeRegions = aeRegions,
            afRegions = afRegions,
            continuousTracking = continuousTracking,
            supportsFocusRegions = selection.supportsFocusRegions,
            minFocusDistanceDiopters = selection.minFocusDistanceDiopters,
            pulsedAfAssist = pulsedAfAssist,
            shutterCapturePending = shutterCapturePending,
            isSessionClosed = isClosed,
            isManualExposureActive = exposureTracker.isManualExposureActive,
            supportsExposureRegions = selection.supportsExposureRegions,
            supportsAfLock = selection.supportsAfLock,
            onDisarmAfAssist = ::disarmAfAssistPulse,
            applyRepeatingUpdate = { action ->
                if (!continuousTracking && !exposureTracker.isManualExposureActive) {
                    exposureTracker.resetBoundedAeIfNeeded()
                }
                updateRepeatingPreview(
                    triggerAf = action.triggerAf,
                    cancelAf = action.cancelAf,
                    triggerScanEpoch = action.triggerScanEpoch,
                )
            },
            onComplete = onComplete,
        )
    }

    fun setExposureBias(evStops: Double): Boolean {
        val range = selection.characteristics.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
            ?: selection.logicalCharacteristics.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
        val resolvedIndex = resolveExposureCompensationIndex(
            evStops = evStops,
            stepEv = selection.stepEv,
            lowerIndex = range?.lower,
            upperIndex = range?.upper,
        )
        if (resolvedIndex != null) {
            exposureCompensationIndex = resolvedIndex
        }
        exposureTracker.resetBoundedAeIfNeeded()
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return true
    }

    fun setAutoExposureLimits(
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
    ): Boolean {
        exposureTracker.setAutoExposureLimits(
            minExposureTimeNs = minExposureTimeNs,
            maxExposureTimeNs = maxExposureTimeNs,
            minIso = minIso,
            maxIso = maxIso,
            sensorBounds = sensorExposureBounds,
            nowElapsedMs = SystemClock.elapsedRealtime(),
        )
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return true
    }

    fun enforceBoundedAutoExposureForVideo(preferredExposureTimeNs: Long?) {
        if (exposureTracker.enforceForVideo(
                preferredExposureTimeNs = preferredExposureTimeNs,
                sensorBounds = sensorExposureBounds,
                nowElapsedMs = SystemClock.elapsedRealtime(),
            )
        ) {
            updateRepeatingPreview(triggerAf = false, cancelAf = false)
        }
    }

    fun onPreviewLumaSampled(meanY: Double, nowElapsedMs: Long) {
        val shouldUpdate = exposureTracker.onPreviewLumaSampled(
            meanY = meanY,
            nowElapsedMs = nowElapsedMs,
            isClosed = isClosed,
            aeLocked = afCoordinator.isAeLockedOrTapPinned,
            afAssistPulseActive = afAssistPulseActive,
            sensorBounds = sensorExposureBounds,
        )
        if (shouldUpdate) {
            handler.post {
                if (!isClosed && !shutterCapturePending) {
                    updateRepeatingPreview(triggerAf = false, cancelAf = false)
                }
            }
        }
    }

    fun setAeAfLock(locked: Boolean): Boolean {
        if (!locked && afAssistPulseActive) {
            disarmAfAssistPulse()
        }
        val action = afCoordinator.setAeAfLock(
            locked = locked,
            exposureTracker = exposureTracker,
            minFocusDistanceDiopters = selection.minFocusDistanceDiopters,
            supportsAfLock = selection.supportsAfLock,
        )
        updateRepeatingPreview(triggerAf = action.triggerAf, cancelAf = action.cancelAf)
        return true
    }

    fun setWhiteBalanceLock(locked: Boolean): Boolean {
        if (isClosed) {
            Log.w(TAG, "Ignoring setWhiteBalanceLock($locked) on closed session")
            return false
        }
        if (locked && !StillRequests.supportsAwbLock(selection.characteristics, selection.logicalCharacteristics)) {
            return false
        }
        afCoordinator.setWhiteBalanceLock(locked)
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return true
    }

    fun setManualFocus(focusDioptersOrNorm: Double): Boolean {
        if (focusDioptersOrNorm >= 0.0 && !selection.supportsManualFocus) {
            return false
        }
        if (focusDioptersOrNorm >= 0.0) {
            handler.removeCallbacks(afAssistTimeoutRunnable)
            afAssistPulseActive = false
        }
        val action = afCoordinator.setManualFocus(
            focusDioptersOrNorm = focusDioptersOrNorm,
            minFocusDistanceDiopters = selection.minFocusDistanceDiopters,
        )
        updateRepeatingPreview(triggerAf = action.triggerAf, cancelAf = action.cancelAf)
        return true
    }

    fun setManualExposure(exposureTimeNs: Long, iso: Int): Boolean {
        val applied = exposureTracker.applyManualSensorExposureLocked(
            exposureTimeNs = exposureTimeNs,
            iso = iso,
            sensorBounds = sensorExposureBounds,
            nowElapsedMs = SystemClock.elapsedRealtime(),
        )
        if (!applied) {
            return false
        }
        afCoordinator.clearTapExposureHoldForManualExposure()
        if (afCoordinator.aeLocked) {
            setAeAfLock(false)
        } else {
            updateRepeatingPreview(triggerAf = false, cancelAf = false)
        }
        return true
    }

    fun prepareShutterHalfPress(): Boolean {
        if (isClosed || shutterCapturePending) return false
        val latestAfState = afCoordinator.latestPreviewAfState
        val fixedOrInactiveAf = !selection.supportsAfLock ||
            selection.minFocusDistanceDiopters <= CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS ||
            latestAfState == CaptureResult.CONTROL_AF_STATE_INACTIVE
        val alreadyFocused = fixedOrInactiveAf ||
            afCoordinator.manualFocusDiopters != null ||
            latestAfState == CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED ||
            latestAfState == CaptureResult.CONTROL_AF_STATE_PASSIVE_FOCUSED
        if (fixedOrInactiveAf) return true
        val pulsedAfAssist = afCoordinator.manualFocusDiopters == null && armAfAssistPulseIfNeeded(continuousTracking = false)
        if (alreadyFocused && !pulsedAfAssist) return true
        afCoordinator.armShutterHalfPressLock()
        updateRepeatingPreview(triggerAf = false, cancelAf = false)
        return try {
            val triggerBuilder = buildPreviewBuilder().apply {
                set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_START)
                if (!afAssistPulseActive) {
                    set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, CameraMetadata.CONTROL_AE_PRECAPTURE_TRIGGER_START)
                }
            }
            session.capture(triggerBuilder.build(), previewCaptureCallback, handler)
            true
        } catch (err: IllegalStateException) {
            Log.w(TAG, "Half-press ignored on closed capture session", err)
            releaseHalfPressAfLockIfNeeded()
            false
        } catch (err: CameraAccessException) {
            Log.w(TAG, "Half-press failed due to CameraAccessException", err)
            releaseHalfPressAfLockIfNeeded()
            false
        }
    }

    internal fun preferredContinuousAfMode(): Int = StillRequests.selectPreferredContinuousAfMode(
        availableModes = selection.characteristics.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES),
        videoRecordingActive = videoRecordingActive,
    )

    private fun buildPreviewBuilder(): CaptureRequest.Builder =
        ActiveCameraPreviewRequests.buildPreviewRequestBuilder(
            device = device,
            selection = selection,
            previewReaderSurface = (dedicatedRecordingPreviewReader ?: previewReader).surface,
            externalPreviewSurface = previewSurface,
            recordingSurface = recordingSurface,
            is10BitLogSurface = is10BitLogSurfaceRecording,
            activeZoomRatio = activeZoomRatio,
            videoRecordingActive = videoRecordingActive,
            videoRecordingFps = videoRecordingFps,
            videoStabilizationMode = activeVideoStabilizationMode,
            videoLockedExposureTimeNs = activeVideoLockedExposureTimeNs,
            afCoordinator = afCoordinator,
            exposureTracker = exposureTracker,
            exposureCompensationIndex = exposureCompensationIndex,
            stillFlashAeModeOverride = stillFlashAeModeOverride,
            flashConfig = flashConfig,
            afAssistPulseActive = afAssistPulseActive,
            hasRawStream = rawReader != null || maxRawReader != null,
            isThermalThrottled = isThermalThrottledProvider(),
        )

    internal fun attachRecordingSurface(
        surface: Surface,
        plan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
    ) {
        if (isClosed || !surface.isValid) {
            throw CameraPluginException.SessionConfigureFailed("Camera session closed or Surface invalid")
        }
        beginZoomSessionSwitch()
        try {
            closeDedicatedRecordingPreviewReader()
            val surfaceSession = ActiveCameraSessionLifecycle.configureSurfaceRecordingSession(
                device = device,
                selection = selection,
                previewReader = previewReader,
                jpegReader = jpegReader,
                recordingSurface = surface,
                plan = plan,
                previewListener = previewListener,
                handler = handler,
            )
            session = surfaceSession.session
            physicalCameraIdStripped = surfaceSession.strippedPhysicalCameraId
            dedicatedRecordingPreviewReader = surfaceSession.dedicatedPreviewReader
            activeP010PreviewSize = if (surfaceSession.dedicatedPreviewReader != null) {
                plan.p010PreviewSize?.let { Size(it.width, it.height) }
            } else {
                null
            }
            recordingSurface = surface
            is10BitLogSurfaceRecording = plan.is10BitLog
            isJpegAttachedInSession = surfaceSession.attachedJpeg
            if (plan.is10BitLog) {
                recordingControlState.attachHlg10Surface(
                    fps = plan.fps,
                    stabilizationMode = stabilizationMode,
                    lockedExposureTimeNs = lockedExposureTimeNs,
                )
            } else {
                recordingControlState.startSdrRecording(
                    fps = plan.fps,
                    stabilizationMode = stabilizationMode,
                    lockedExposureTimeNs = lockedExposureTimeNs,
                )
            }
            handler.removeCallbacks(afAssistTimeoutRunnable)
            afAssistPulseActive = false
            videoZoomBaseRatio = selection.ispZoomBaseRatio
            activeZoomRatio = clampZoomRatio(previewCropFactor.toFloat() * videoZoomBaseRatio)
            startInitialRepeatingPreview()
        } catch (err: Exception) {
            rollBackFailedSurfaceAttach()
            throw err
        } finally {
            endZoomSessionSwitch()
        }
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    internal fun attachHlg10RecordingSurface(
        surface: Surface,
        plan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
    ) = attachRecordingSurface(
        surface = surface,
        plan = plan.copy(is10BitLog = true),
        stabilizationMode = stabilizationMode,
        lockedExposureTimeNs = lockedExposureTimeNs,
    )

    private fun closeDedicatedRecordingPreviewReader() {
        activeP010PreviewSize = null
        val reader = dedicatedRecordingPreviewReader ?: return
        dedicatedRecordingPreviewReader = null
        CameraSessionConfigurer.closeReaders(reader)
    }

    private fun rollBackFailedSurfaceAttach() {
        recordingSurface = null
        is10BitLogSurfaceRecording = false
        recordingControlState.reset()
        videoZoomBaseRatio = selection.ispZoomBaseRatio
        isJpegAttachedInSession = true
        closeDedicatedRecordingPreviewReader()
        restoreStandardPreviewSession("Surface recording attach failure")
    }

    fun detachRecordingSurface() {
        val hadSurface = recordingSurface != null || dedicatedRecordingPreviewReader != null
        videoZoomBaseRatio = selection.ispZoomBaseRatio
        if (!hadSurface || isClosed) {
            recordingSurface = null
            is10BitLogSurfaceRecording = false
            closeDedicatedRecordingPreviewReader()
            recordingControlState.reset()
            return
        }
        beginZoomSessionSwitch()
        try {
            recordingSurface = null
            is10BitLogSurfaceRecording = false
            recordingControlState.reset()
            isJpegAttachedInSession = true
            activeP010PreviewSize = null
            val staleP010 = dedicatedRecordingPreviewReader
            dedicatedRecordingPreviewReader = null
            restoreStandardPreviewSession("Surface recording stop")
            CameraSessionConfigurer.closeReaders(staleP010)
        } finally {
            endZoomSessionSwitch()
        }
    }

    fun isPreviewFrameAtCurrentZoom(captureNanos: Long, sensorTimestamps: Boolean): Boolean =
        Hlg10SurfaceRecording.isPreviewFrameAfterSessionSwitch(
            switching = zoomSessionSwitching,
            captureNanos = captureNanos,
            switchedAtNanos = if (sensorTimestamps) zoomSessionSwitchedAtNanos else Long.MIN_VALUE,
        )

    private fun beginZoomSessionSwitch() {
        zoomSessionSwitching = true
    }

    private fun endZoomSessionSwitch() {
        zoomSessionSwitchedAtNanos = SystemClock.elapsedRealtimeNanos()
        zoomSessionSwitching = false
    }

    private fun restoreStandardPreviewSession(reasonLabel: String) {
        if (isClosed) return
        try {
            val restored = ActiveCameraSessionLifecycle.buildStandardSession(
                device = device,
                selection = selection,
                previewReader = previewReader,
                previewSurface = previewSurface,
                rawReader = rawReader,
                jpegReader = jpegReader,
                handler = handler,
            )
            session = restored.session
            physicalCameraIdStripped = restored.strippedPhysicalCameraId
            if (restored.rawReaderDropped) {
                CameraSessionConfigurer.closeReaders(rawReader)
                rawReader = null
            }
            activeZoomRatio = clampZoomRatio(effectiveBaseControlZoomRatio)
            startInitialRepeatingPreview()
        } catch (err: Exception) {
            Log.w(TAG, "Failed restoring standard preview session after $reasonLabel; closing session for recovery", err)
            close()
        }
    }

    private fun updateRepeatingPreview(
        triggerAf: Boolean,
        cancelAf: Boolean,
        allowDuringStillCapture: Boolean = false,
        triggerScanEpoch: Long? = null,
    ) {
        if (!repeatingPreviewSync.shouldSubmitRepeatingUpdate(isClosed, allowDuringStillCapture)) {
            if (triggerScanEpoch != null) {
                afCoordinator.clearAfTriggerCaptureSubmitting(triggerScanEpoch)
            }
            return
        }
        try {
            if (cancelAf && selection.supportsAfLock) {
                val cancelBuilder = buildPreviewBuilder().apply {
                    set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_CANCEL)
                }
                session.capture(cancelBuilder.build(), previewCaptureCallback, handler)
            }
            session.setRepeatingRequest(buildPreviewBuilder().build(), previewCaptureCallback, handler)
            if (triggerAf && selection.supportsAfLock) {
                if (triggerScanEpoch != null) {
                    afCoordinator.notifyAfTriggerCaptureSubmitting(triggerScanEpoch)
                }
                val triggerBuilder = buildPreviewBuilder().apply {
                    set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_START)
                    if (triggerScanEpoch != null) {
                        setTag(AfTriggerRequestTag(triggerScanEpoch))
                    }
                }
                session.capture(triggerBuilder.build(), previewCaptureCallback, handler)
            } else if (triggerScanEpoch != null) {
                afCoordinator.clearAfTriggerCaptureSubmitting(triggerScanEpoch)
            }
        } catch (err: IllegalStateException) {
            if (triggerScanEpoch != null) {
                afCoordinator.clearAfTriggerCaptureSubmitting(triggerScanEpoch)
            }
            Log.w(TAG, "Ignoring repeating preview update on closed session", err)
        } catch (err: CameraAccessException) {
            if (triggerScanEpoch != null) {
                afCoordinator.clearAfTriggerCaptureSubmitting(triggerScanEpoch)
            }
            Log.w(TAG, "CameraAccessException while updating repeating preview", err)
        } catch (err: IllegalArgumentException) {
            if (triggerScanEpoch != null) {
                afCoordinator.clearAfTriggerCaptureSubmitting(triggerScanEpoch)
            }
            Log.w(TAG, "IllegalArgumentException while updating repeating preview; closing session for recovery", err)
            close()
        } catch (err: SecurityException) {
            if (triggerScanEpoch != null) {
                afCoordinator.clearAfTriggerCaptureSubmitting(triggerScanEpoch)
            }
            Log.w(TAG, "SecurityException while updating repeating preview; closing session for recovery", err)
            close()
        }
    }

    private fun startInitialRepeatingPreview() {
        if (isClosed) {
            repeatingPreviewSync.clearPendingSync()
            return
        }
        repeatingPreviewSync.clearPendingSync()
        session.setRepeatingRequest(buildPreviewBuilder().build(), previewCaptureCallback, handler)
    }

    fun close() {
        if (!closed.compareAndSet(false, true)) {
            return
        }
        closeResources(closeDevice = true)
    }

    private fun detachReadersAfterDeviceHandoff() {
        if (!closed.compareAndSet(false, true)) {
            return
        }
        closeResources(closeDevice = false)
    }

    private fun closeResources(closeDevice: Boolean) {
        repeatingPreviewSync.clearPendingSync()
        handler.removeCallbacks(afAssistTimeoutRunnable)
        afAssistPulseActive = false
        afCoordinator.onSessionClosed()
        val listeners = closeListeners.toList()
        closeListeners.clear()
        listeners.forEach { listener ->
            runCatching(listener)
                .onFailure { err -> Log.d(TAG, "Session close listener ignored: ${err.message}") }
        }
        val dedicatedPreview = dedicatedRecordingPreviewReader
        dedicatedRecordingPreviewReader = null
        if (closeDevice) {
            ActiveCameraSessionLifecycle.closeDeviceAndReaders(
                device = device,
                deviceClosed = deviceClosed,
                previewReader = previewReader,
                dedicatedRecordingPreviewReader = dedicatedPreview,
                rawReader = rawReader,
                maxRawReader = maxRawReader,
                jpegReader = jpegReader,
            )
        } else {
            previewReader.setOnImageAvailableListener(null, null)
            dedicatedPreview?.setOnImageAvailableListener(null, null)
            CameraSessionConfigurer.closeReaders(
                previewReader,
                dedicatedPreview,
                rawReader,
                maxRawReader,
                jpegReader,
            )
        }
    }

    /**
     * Reconfigures this session's open logical [CameraDevice] onto another physical sub-camera
     * [nextSelection] without closing/reopening the device. Closes this superseded session's
     * readers once the replacement capture session is configured and streaming.
     */
    internal fun switchPhysicalLensOnOpenDevice(
        nextSelection: CameraSelection,
        nextPreviewTarget: Size,
        nextPreviewSurface: Surface?,
        initialVideoStabilizationMode: VideoStabilizationModeWire?,
        initialVideoLockedExposureTimeNs: Long?,
        beforeStartReplacement: (() -> Unit)? = null,
        nextPreviewListener: ImageReader.OnImageAvailableListener,
    ): ActiveCameraSession {
        previewReader.setOnImageAvailableListener(null, null)
        val handles = ActiveCameraSessionLifecycle.openHandlesOnExistingDevice(
            device = device,
            deviceClosed = deviceClosed,
            activeSessionRef = activeSessionRef,
            selection = nextSelection,
            previewTarget = nextPreviewTarget,
            handler = handler,
            previewSurface = nextPreviewSurface,
            previewListener = nextPreviewListener,
        )
        val effectiveSelection = if (handles.rawReaderDropped) {
            nextSelection.copy(raw = null, maxRaw = null)
        } else {
            nextSelection
        }
        val replacement = ActiveCameraSession(
            selection = effectiveSelection,
            device = handles.device,
            session = handles.session,
            previewReader = handles.previewReader,
            previewListener = nextPreviewListener,
            previewSurface = nextPreviewSurface,
            rawReader = handles.rawReader,
            maxRawReader = handles.maxRawReader,
            jpegReader = handles.jpegReader,
            previewTarget = nextPreviewTarget,
            handler = handler,
            deviceClosed = handles.deviceClosed,
            activeSessionRef = handles.activeSessionRef,
            initialStrippedPhysicalCameraId = handles.strippedPhysicalCameraId,
            initialRecordingSurface = null,
            initialDedicatedRecordingPreviewReader = null,
            initialJpegAttachedInSession = handles.attachedJpeg,
            initialVideoRecordingFps = null,
            initialVideoStabilizationMode = initialVideoStabilizationMode,
            initialVideoLockedExposureTimeNs = initialVideoLockedExposureTimeNs,
            isThermalThrottledProvider = isThermalThrottledProvider,
        )
        beforeStartReplacement?.invoke()
        handles.activeSessionRef.set(replacement)
        try {
            replacement.startInitialRepeatingPreview()
        } catch (err: Throwable) {
            handles.activeSessionRef.compareAndSet(replacement, this)
            replacement.detachReadersAfterDeviceHandoff()
            throw err
        }
        detachReadersAfterDeviceHandoff()
        return replacement
    }

    fun <T> withTemporaryMaxRawSession(
        spec: StillStreamSpec,
        block: (CameraCaptureSession, ImageReader) -> T,
    ): T = ActiveCameraSessionLifecycle.runWithTemporaryMaxRawSession(
        device = device,
        selection = selection,
        previewReader = previewReader,
        spec = spec,
        handler = handler,
        assignActiveSession = { maxSession ->
            session = maxSession.session
            physicalCameraIdStripped = maxSession.strippedPhysicalCameraId
            activeZoomRatio = clampZoomRatio(effectiveBaseControlZoomRatio)
        },
        restoreStandardSession = { restoreStandardPreviewSession("max-res capture") },
        block = block,
    )

    companion object {
        private const val TAG = "FilmicCameraSession"
        private const val DEFAULT_VIDEO_RECORDING_FPS = 30
        private const val MIN_UNIT_ZOOM_RATIO = 1.0f
        private const val MIN_PREVIEW_CROP_FACTOR = 1.0
        private const val MAX_PREVIEW_CROP_FACTOR = 16.0
        private const val AF_ASSIST_SAFETY_TIMEOUT_MS = 1_500L

        internal fun resolveExposureCompensationIndex(
            evStops: Double,
            stepEv: Double,
            lowerIndex: Int?,
            upperIndex: Int?,
        ): Int? = ActiveCameraPreviewRequests.resolveExposureCompensationIndex(evStops, stepEv, lowerIndex, upperIndex)

        internal fun shouldQueryDetectedFaces(supportsFaceDetection: Boolean, faceDetectMode: Int?): Boolean =
            ActiveCameraPreviewRequests.shouldQueryDetectedFaces(supportsFaceDetection, faceDetectMode)

        internal fun hasPopulatedFaceMetadata(faceScores: ByteArray?, faceRectanglesCount: Int?): Boolean =
            ActiveCameraPreviewRequests.hasPopulatedFaceMetadata(faceScores, faceRectanglesCount)

        /** Opens [selection], starts the preview (or attaches [initialHlg10Target]) and returns the live session. */
        internal fun open(
            context: Context,
            manager: CameraManager,
            selection: CameraSelection,
            previewTarget: Size,
            handler: Handler,
            previewSurface: Surface? = null,
            initialHlg10Target: Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>? = null,
            initialVideoStabilizationMode: VideoStabilizationModeWire? = null,
            initialVideoLockedExposureTimeNs: Long? = null,
            isThermalThrottledProvider: () -> Boolean = { false },
            onFatalDeviceError: ((String) -> Unit)? = null,
            previewListener: ImageReader.OnImageAvailableListener,
        ): ActiveCameraSession {
            val handles = ActiveCameraSessionLifecycle.openHandles(
                context = context,
                manager = manager,
                selection = selection,
                previewTarget = previewTarget,
                handler = handler,
                previewSurface = previewSurface,
                initialHlg10Target = initialHlg10Target,
                onFatalDeviceError = onFatalDeviceError,
                previewListener = previewListener,
            )
            val effectiveSelection = if (handles.rawReaderDropped) {
                selection.copy(raw = null, maxRaw = null)
            } else {
                selection
            }
            return ActiveCameraSession(
                selection = effectiveSelection,
                device = handles.device,
                session = handles.session,
                previewReader = handles.previewReader,
                previewListener = previewListener,
                previewSurface = previewSurface,
                rawReader = handles.rawReader,
                maxRawReader = handles.maxRawReader,
                jpegReader = handles.jpegReader,
                previewTarget = previewTarget,
                handler = handler,
                deviceClosed = handles.deviceClosed,
                activeSessionRef = handles.activeSessionRef,
                initialStrippedPhysicalCameraId = handles.strippedPhysicalCameraId,
                initialRecordingSurface = initialHlg10Target?.first,
                initialDedicatedRecordingPreviewReader = handles.dedicatedRecordingPreviewReader,
                initialJpegAttachedInSession = handles.attachedJpeg,
                initialVideoRecordingFps = initialHlg10Target?.second?.fps,
                initialVideoStabilizationMode = initialVideoStabilizationMode,
                initialVideoLockedExposureTimeNs = initialVideoLockedExposureTimeNs,
                initialRecordingIs10BitLog = initialHlg10Target?.second?.is10BitLog ?: false,
                initialP010PreviewSize = initialHlg10Target?.second?.p010PreviewSize?.let { Size(it.width, it.height) },
                isThermalThrottledProvider = isThermalThrottledProvider,
            ).also { active ->
                handles.activeSessionRef.set(active)
                try {
                    active.startInitialRepeatingPreview()
                } catch (err: Throwable) {
                    handles.activeSessionRef.compareAndSet(active, null)
                    active.close()
                    throw err
                }
            }
        }
    }
}
