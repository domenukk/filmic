package co.dmnk.filmic

import android.graphics.Rect
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.Face
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import kotlin.math.roundToInt

/** Coordinates repeating-preview deferral while `shutterCapturePending` is active (`Bug 2.1`). */
internal class RepeatingPreviewSyncController {
    @Volatile var shutterCapturePending: Boolean = false
        private set
    @Volatile var pendingRepeatingPreviewSync: Boolean = false
        private set

    fun notifyShutterCaptureStarting() {
        shutterCapturePending = true
    }

    fun shouldSubmitRepeatingUpdate(isClosed: Boolean, allowDuringStillCapture: Boolean): Boolean {
        if (isClosed) {
            pendingRepeatingPreviewSync = false
            return false
        }
        if (!allowDuringStillCapture && shutterCapturePending) {
            pendingRepeatingPreviewSync = true
            return false
        }
        pendingRepeatingPreviewSync = false
        return true
    }

    fun clearPendingSync() {
        pendingRepeatingPreviewSync = false
    }

    fun clearShutterCapturePending(
        isClosed: Boolean,
        releaseHalfPressAfLock: () -> Boolean,
        flushDeferredRepeatingUpdate: () -> Unit,
    ) {
        shutterCapturePending = false
        releaseHalfPressAfLock()
        if (pendingRepeatingPreviewSync && !isClosed) {
            pendingRepeatingPreviewSync = false
            flushDeferredRepeatingUpdate()
        }
    }
}

/** Resolved 3A control modes written into a repeating preview [CaptureRequest] (pure & unit-testable). */
internal data class Preview3AControlDecision(
    val afMode: Int,
    val manualFocusDistanceDiopters: Float?,
    val applyAfRegions: Boolean,
    val applyAeRegions: Boolean,
    val aeLocked: Boolean,
    val awbLocked: Boolean,
)

/**
 * Cohesive repeating-preview [CaptureRequest] builder, fixed-focus/PDAF 3A decision resolver,
 * physical `CaptureResult` metadata processor, and face-detection filter for [ActiveCameraSession].
 */
internal object ActiveCameraPreviewRequests {
    private const val TAG = "FilmicPreviewReq"
    private const val MIN_FALLBACK_ZOOM_RATIO = 0.5f
    private const val FACE_SCORES_METADATA_TAG = "android.statistics.faceScores"
    private const val FACE_RECTANGLES_METADATA_TAG = "android.statistics.faceRectangles"
    internal const val MANUAL_PREVIEW_MIN_FRAME_DURATION_NS = 33_333_333L

    internal fun resolveManualPreviewFrameDurationNs(exposureTimeNs: Long): Long =
        maxOf(exposureTimeNs, MANUAL_PREVIEW_MIN_FRAME_DURATION_NS)

    private val faceScoresResultKey: CaptureResult.Key<ByteArray>? by lazy(LazyThreadSafetyMode.PUBLICATION) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            runCatching { CaptureResult.Key(FACE_SCORES_METADATA_TAG, ByteArray::class.java) }
                .onFailure { Log.d(TAG, "Face scores CaptureResult.Key unavailable: ${it.message}") }
                .getOrNull()
        } else {
            null
        }
    }

    private val faceRectanglesResultKey: CaptureResult.Key<Array<Rect>>? by lazy(LazyThreadSafetyMode.PUBLICATION) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            runCatching { CaptureResult.Key(FACE_RECTANGLES_METADATA_TAG, Array<Rect>::class.java) }
                .onFailure { Log.d(TAG, "Face rectangles CaptureResult.Key unavailable: ${it.message}") }
                .getOrNull()
        } else {
            null
        }
    }

    /**
     * Resolves 3A preview controls across both VCM autofocus sensors and fixed-focus ultrawides:
     * fixed-focus cameras keep `CONTROL_AF_MODE_OFF` (or supported mode), omit `CONTROL_AF_REGIONS`,
     * apply tapped `CONTROL_AE_REGIONS`, and latch `CONTROL_AE_LOCK = true` with `CONTROL_AWB_LOCK = false`.
     */
    fun resolvePreview3AControls(
        availableAfModes: IntArray?,
        supportsFocusRegions: Boolean,
        supportsExposureRegions: Boolean,
        supportsAeLock: Boolean,
        supportsAfLock: Boolean,
        supportsManualFocus: Boolean,
        hasAfRegions: Boolean,
        hasAeRegions: Boolean,
        manualFocusDiopters: Float?,
        isAfLockedOrTapPinned: Boolean,
        isAeLockedOrTapPinned: Boolean,
        awbLocked: Boolean,
        videoRecordingActive: Boolean,
        isManualOrBoundedAeOverride: Boolean,
        supportsAwbLock: Boolean = true,
    ): Preview3AControlDecision {
        val effectiveManualDiopters = manualFocusDiopters?.takeIf { supportsManualFocus }
        val supportsAutoAfMode = availableAfModes == null ||
            availableAfModes.isEmpty() ||
            availableAfModes.contains(CameraMetadata.CONTROL_AF_MODE_AUTO)
        val afMode = when {
            effectiveManualDiopters != null -> CameraMetadata.CONTROL_AF_MODE_OFF
            isAfLockedOrTapPinned && supportsAfLock && supportsAutoAfMode -> CameraMetadata.CONTROL_AF_MODE_AUTO
            else -> StillRequests.selectPreferredContinuousAfMode(availableAfModes, videoRecordingActive)
        }
        return Preview3AControlDecision(
            afMode = afMode,
            manualFocusDistanceDiopters = effectiveManualDiopters,
            applyAfRegions = supportsFocusRegions && hasAfRegions,
            applyAeRegions = supportsExposureRegions && hasAeRegions,
            aeLocked = !isManualOrBoundedAeOverride && supportsAeLock && isAeLockedOrTapPinned,
            awbLocked = supportsAwbLock && awbLocked,
        )
    }

    fun clampZoomRatio(selection: CameraSelection, requested: Float): Float {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val range = selection.logicalCharacteristics.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)
                ?: selection.characteristics.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)
            if (range != null) {
                return requested.coerceIn(range.lower, range.upper)
            }
        }
        return requested.coerceAtLeast(MIN_FALLBACK_ZOOM_RATIO)
    }

    fun resolveExposureCompensationIndex(
        evStops: Double,
        stepEv: Double,
        lowerIndex: Int?,
        upperIndex: Int?,
    ): Int? {
        if (!evStops.isFinite() || !stepEv.isFinite() || stepEv <= 0.0) {
            return null
        }
        if (lowerIndex == null || upperIndex == null || upperIndex < lowerIndex) {
            return null
        }
        return (evStops / stepEv).roundToInt().coerceIn(lowerIndex, upperIndex)
    }

    fun shouldQueryDetectedFaces(supportsFaceDetection: Boolean, faceDetectMode: Int?): Boolean =
        supportsFaceDetection &&
            faceDetectMode != null &&
            faceDetectMode != CaptureResult.STATISTICS_FACE_DETECT_MODE_OFF

    fun hasPopulatedFaceMetadata(faceScores: ByteArray?, faceRectanglesCount: Int?): Boolean =
        faceScores != null &&
            faceScores.isNotEmpty() &&
            faceRectanglesCount != null &&
            faceRectanglesCount > 0

    private fun readPopulatedFaces(candidate: CaptureResult): Array<Face>? {
        val scoresKey = faceScoresResultKey
        val rectsKey = faceRectanglesResultKey
        if (scoresKey != null && rectsKey != null) {
            val scores = runCatching { candidate.get(scoresKey) }
                .onFailure { Log.d(TAG, "Face scores metadata read failed: ${it.message}") }
                .getOrNull()
            val rects = runCatching { candidate.get(rectsKey) }
                .onFailure { Log.d(TAG, "Face rectangles metadata read failed: ${it.message}") }
                .getOrNull()
            if (!hasPopulatedFaceMetadata(scores, rects?.size)) {
                return null
            }
        }
        return candidate.get(CaptureResult.STATISTICS_FACES)
    }

    fun resolvePreviewPhysicalResult(
        selection: CameraSelection,
        physicalCameraIdStripped: Boolean,
        result: TotalCaptureResult,
    ): Pair<String?, CaptureResult> {
        val reportedActivePhysId = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            result.get(CaptureResult.LOGICAL_MULTI_CAMERA_ACTIVE_PHYSICAL_ID)?.takeIf { it.isNotEmpty() }
        } else {
            null
        }
        val pinnedPhysId = selection.physicalCameraId?.takeIf { physId ->
            !physicalCameraIdStripped &&
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
                result.physicalCameraTotalResults.containsKey(physId)
        }
        val activePhysId = pinnedPhysId ?: reportedActivePhysId ?: selection.physicalCameraId
        val effectiveResult = RawDngWriter.unwrapPhysicalCaptureResult(result, activePhysId)
        return activePhysId to effectiveResult
    }

    /**
     * Resolves the Camera2 [VideoRecordingNoiseProfile] for a repeating recording request:
     * a valid hardware recording surface indicates zero-copy 10-bit HLG10 Log capture (`OFF -> MINIMAL`),
     * whereas CPU-staged SDR recording uses `SDR` (`MINIMAL -> OFF -> FAST`).
     */
    internal fun resolveRecordingNoiseProfile(
        hasHardwareLogRecordingSurface: Boolean,
    ): VideoRecordingNoiseProfile =
        if (hasHardwareLogRecordingSurface) {
            VideoRecordingNoiseProfile.LOG_10BIT
        } else {
            VideoRecordingNoiseProfile.SDR
        }

    fun buildPreviewRequestBuilder(
        device: CameraDevice,
        selection: CameraSelection,
        previewReaderSurface: Surface,
        externalPreviewSurface: Surface?,
        recordingSurface: Surface?,
        is10BitLogSurface: Boolean = recordingSurface != null,
        activeZoomRatio: Float,
        videoRecordingActive: Boolean,
        videoRecordingFps: Int,
        videoStabilizationMode: VideoStabilizationModeWire? = null,
        videoLockedExposureTimeNs: Long? = null,
        afCoordinator: CameraAutofocusCoordinator,
        exposureTracker: BoundedAutoExposureTracker,
        exposureCompensationIndex: Int,
        stillFlashAeModeOverride: Int?,
        flashConfig: FlashConfiguration,
        afAssistPulseActive: Boolean,
        hasRawStream: Boolean = false,
        isThermalThrottled: Boolean = false,
    ): CaptureRequest.Builder {
        val activeRecSurface = recordingSurface?.takeIf { it.isValid }
        val baseBuilder = if (activeRecSurface != null) {
            runCatching { device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD) }
                .onFailure { err ->
                    Log.w(
                        TAG,
                        "TEMPLATE_RECORD capture request failed; falling back to TEMPLATE_PREVIEW: ${err.message}",
                        err,
                    )
                }
                .getOrElse { device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW) }
        } else {
            device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
        }
        val afRegions = afCoordinator.afMeteringRegions
        val aeRegions = afCoordinator.meteringRegions
        val canUseManualSensor = StillRequests.supportsManualSensor(
            selection.characteristics,
            selection.logicalCharacteristics,
        )
        val canUseAwbLock = StillRequests.supportsAwbLock(
            selection.characteristics,
            selection.logicalCharacteristics,
        )
        val sensorOverride = exposureTracker.effectiveSensorOverride?.takeIf { canUseManualSensor }
        val hasVideoShutterLock = videoRecordingActive &&
            !exposureTracker.isManualExposureActive &&
            videoLockedExposureTimeNs != null &&
            videoLockedExposureTimeNs > 0L &&
            canUseManualSensor
        val useLogicalMultiLens3A = activeRecSurface != null && selection.physicalCameras.size > 1
        val controlChars = if (useLogicalMultiLens3A) selection.logicalCharacteristics else selection.characteristics
        val availableAfModes = controlChars.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES)
        val logicalSupportsAf = useLogicalMultiLens3A &&
            availableAfModes?.any { it != CameraMetadata.CONTROL_AF_MODE_OFF } == true
        val effectiveFocusRegions = if (useLogicalMultiLens3A) {
            selection.supportsFocusRegions || (controlChars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF) ?: 0) > 0
        } else {
            selection.supportsFocusRegions
        }
        val effectiveExposureRegions = if (useLogicalMultiLens3A) {
            selection.supportsExposureRegions || (controlChars.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AE) ?: 0) > 0
        } else {
            selection.supportsExposureRegions
        }
        val decision = resolvePreview3AControls(
            availableAfModes = availableAfModes,
            supportsFocusRegions = effectiveFocusRegions,
            supportsExposureRegions = effectiveExposureRegions,
            supportsAeLock = selection.supportsAeLock,
            supportsAfLock = selection.supportsAfLock || logicalSupportsAf,
            supportsManualFocus = selection.supportsManualFocus,
            hasAfRegions = !afRegions.isNullOrEmpty(),
            hasAeRegions = !aeRegions.isNullOrEmpty(),
            manualFocusDiopters = afCoordinator.manualFocusDiopters,
            isAfLockedOrTapPinned = afCoordinator.isAfLockedOrTapPinned,
            isAeLockedOrTapPinned = afCoordinator.isAeLockedOrTapPinned,
            awbLocked = afCoordinator.awbLocked,
            videoRecordingActive = videoRecordingActive,
            isManualOrBoundedAeOverride = sensorOverride != null || hasVideoShutterLock,
            supportsAwbLock = canUseAwbLock,
        )
        return baseBuilder.apply {
            addTarget(previewReaderSurface)
            if (activeRecSurface == null) {
                externalPreviewSurface?.takeIf { it.isValid }?.let { surface -> addTarget(surface) }
            } else {
                addTarget(activeRecSurface)
            }
            StillRequests.applyPreviewQuality(
                this,
                selection.characteristics,
                preserveHdrTonemap = activeRecSurface != null && is10BitLogSurface,
            )
            StillRequests.applyZoom(this, selection.logicalCharacteristics, activeZoomRatio)
            VideoRecordingRequests.applyOpticalStabilization(this, selection.characteristics)
            if (selection.supportsFaceDetection) {
                set(CaptureRequest.STATISTICS_FACE_DETECT_MODE, selection.maxFaceDetectMode)
            }
            if (decision.applyAfRegions && afRegions != null) {
                set(CaptureRequest.CONTROL_AF_REGIONS, afRegions)
            }
            if (decision.applyAeRegions && aeRegions != null) {
                set(CaptureRequest.CONTROL_AE_REGIONS, aeRegions)
            }
            set(CaptureRequest.CONTROL_AF_MODE, decision.afMode)
            decision.manualFocusDistanceDiopters?.let { diopters ->
                set(CaptureRequest.LENS_FOCUS_DISTANCE, diopters)
            }
            if (sensorOverride != null) {
                set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_OFF)
                set(CaptureRequest.SENSOR_EXPOSURE_TIME, sensorOverride.first)
                set(
                    CaptureRequest.SENSOR_FRAME_DURATION,
                    resolveManualPreviewFrameDurationNs(sensorOverride.first),
                )
                set(CaptureRequest.SENSOR_SENSITIVITY, sensorOverride.second)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    set(
                        CaptureRequest.CONTROL_POST_RAW_SENSITIVITY_BOOST,
                        BoundedAutoExposureTracker.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
                    )
                }
            } else {
                set(CaptureRequest.CONTROL_AE_MODE, stillFlashAeModeOverride ?: CameraMetadata.CONTROL_AE_MODE_ON)
                set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, exposureCompensationIndex)
                if (selection.supportsAeLock) {
                    set(
                        CaptureRequest.CONTROL_AE_LOCK,
                        decision.aeLocked && stillFlashAeModeOverride == null,
                    )
                }
            }
            if (videoRecordingActive) {
                VideoRecordingRequests.applyRecordingControls(
                    builder = this,
                    chars = selection.characteristics,
                    fps = videoRecordingFps,
                    stabilizationMode = videoStabilizationMode,
                    lockedExposureTimeNs = if (stillFlashAeModeOverride == null) videoLockedExposureTimeNs else null,
                    isManualExposureActive = exposureTracker.isManualExposureActive,
                    latestMeteredIso = exposureTracker.latestPreviewIso,
                    noiseProfile = resolveRecordingNoiseProfile(activeRecSurface != null && is10BitLogSurface),
                )
            } else {
                val activeRawSpec = selection.raw ?: selection.maxRaw
                StillRequests.applyPreviewTargetFpsRange(
                    builder = this,
                    chars = selection.characteristics,
                    hasRawStream = hasRawStream,
                    rawFormat = activeRawSpec?.format,
                    rawSize = activeRawSpec?.size,
                    isThermalThrottled = isThermalThrottled,
                )
                VideoRecordingRequests.disableElectronicStabilization(this)
            }
            set(CaptureRequest.CONTROL_AWB_MODE, CameraMetadata.CONTROL_AWB_MODE_AUTO)
            if (canUseAwbLock) {
                set(CaptureRequest.CONTROL_AWB_LOCK, decision.awbLocked)
            }
            if (stillFlashAeModeOverride != null) {
                set(CaptureRequest.FLASH_MODE, CameraMetadata.FLASH_MODE_OFF)
            } else {
                FlashControl.applyRepeatingFlash(this, selection, flashConfig, afAssistPulseActive)
            }
        }
    }

    internal data class PreviewFrameResultUpdate(
        val shouldDisarmAfAssist: Boolean,
        val shouldCancelAfRepeating: Boolean,
        val shouldRefreshRepeating: Boolean,
        val detectedFaces: List<Map<String, Double>>,
    )

    fun processPreviewCaptureResult(
        selection: CameraSelection,
        physicalCameraIdStripped: Boolean,
        activeArrayRect: Rect,
        previewCropFactor: Double,
        afAssistPulseActive: Boolean,
        exposureTracker: BoundedAutoExposureTracker,
        sensorExposureBounds: SensorExposureBounds?,
        afCoordinator: CameraAutofocusCoordinator,
        result: TotalCaptureResult,
    ): PreviewFrameResultUpdate {
        val (activePhysId, effectiveResult) = resolvePreviewPhysicalResult(
            selection = selection,
            physicalCameraIdStripped = physicalCameraIdStripped,
            result = result,
        )
        val boost = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            effectiveResult.get(CaptureResult.CONTROL_POST_RAW_SENSITIVITY_BOOST)
        } else {
            null
        }
        exposureTracker.recordCaptureResultExposure(
            sensorExposureTimeNs = effectiveResult.get(CaptureResult.SENSOR_EXPOSURE_TIME),
            sensorSensitivityIso = effectiveResult.get(CaptureResult.SENSOR_SENSITIVITY),
            postRawSensitivityBoost = boost,
            controlAeMode = effectiveResult.get(CaptureResult.CONTROL_AE_MODE),
            afAssistPulseActive = afAssistPulseActive,
        )
        val activePhysChars = selection.characteristicsForPhysicalId(activePhysId)
        val resolvedAperture = RawDngWriter.extractApertureFNumber(
            characteristics = activePhysChars,
            result = effectiveResult,
            fallbackCharacteristics = selection.characteristics,
            fallbackResult = result,
        ).takeIf { it > 0.0f }
        val lensState = effectiveResult.get(CaptureResult.LENS_STATE)
            ?: if (effectiveResult !== result) result.get(CaptureResult.LENS_STATE) else null
        val sceneChanged = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val sceneVal = effectiveResult.get(CaptureResult.CONTROL_AF_SCENE_CHANGE)
                ?: if (effectiveResult !== result) result.get(CaptureResult.CONTROL_AF_SCENE_CHANGE) else null
            sceneVal == CameraMetadata.CONTROL_AF_SCENE_CHANGE_DETECTED
        } else {
            false
        }
        val aeState = effectiveResult.get(CaptureResult.CONTROL_AE_STATE)
            ?: if (effectiveResult !== result) result.get(CaptureResult.CONTROL_AE_STATE) else null
        val afOutcome = afCoordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = effectiveResult.get(CaptureResult.LENS_FOCUS_DISTANCE),
            afState = effectiveResult.get(CaptureResult.CONTROL_AF_STATE),
            lensState = lensState,
            afSceneChanged = sceneChanged,
            apertureFNumber = resolvedAperture,
            activePhysicalCameraId = activePhysId,
            afAssistPulseActive = afAssistPulseActive,
            aeState = aeState,
            frameNumber = result.frameNumber,
        )
        val faceDetectMode = effectiveResult.get(CaptureResult.STATISTICS_FACE_DETECT_MODE)
            ?: if (effectiveResult !== result) result.get(CaptureResult.STATISTICS_FACE_DETECT_MODE) else null
        val faces = if (shouldQueryDetectedFaces(selection.supportsFaceDetection, faceDetectMode)) {
            readPopulatedFaces(effectiveResult)
                ?: if (effectiveResult !== result) readPopulatedFaces(result) else null
        } else {
            null
        }
        val mappedFaces = if (!faces.isNullOrEmpty()) {
            CameraSessionConfigurer.mapDetectedFaces(
                faces = faces,
                activeRect = activeArrayRect,
                sensorOrientation = selection.sensorOrientationDegrees,
                lensFacing = selection.lensFacing,
                previewCropFactor = previewCropFactor,
            )
        } else {
            emptyList()
        }
        val boundedAeChanged = if (
            !exposureTracker.isManualExposureActive &&
            exposureTracker.hasAutoExposureLimits &&
            exposureTracker.boundedAeExposureTimeNs == null &&
            !afCoordinator.hasPendingTapAeHold &&
            !afCoordinator.isAeLockedOrTapPinned
        ) {
            exposureTracker.evaluateBoundedExposure(
                sensorBounds = sensorExposureBounds,
                forceResolve = false,
                nowElapsedMs = SystemClock.elapsedRealtime(),
            )
        } else {
            false
        }
        val shouldCancelAf = afOutcome.autoReleasedSceneChange && selection.supportsAfLock
        val shouldRefresh = afOutcome.autoReleasedSceneChange || afOutcome.latchedTapAeHold || boundedAeChanged
        return PreviewFrameResultUpdate(
            shouldDisarmAfAssist = afOutcome.shouldDisarmAfAssist,
            shouldCancelAfRepeating = shouldCancelAf,
            shouldRefreshRepeating = shouldRefresh,
            detectedFaces = mappedFaces,
        )
    }
}
