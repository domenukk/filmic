package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.os.Build
import android.util.Range

/**
 * Capture-request controls for live video recording (`S7`).
 *
 * The repeating request is built from `TEMPLATE_PREVIEW`, whose defaults are tuned for a
 * viewfinder rather than a recording:
 *
 * * **Variable frame rate.** Preview AE may drop to 15 fps in dim light and stretch exposure
 *   times, so clips stutter and smear. Recording pins `CONTROL_AE_TARGET_FPS_RANGE` to a fixed
 *   `[fps, fps]` range (or the steadiest range topping out at `fps`).
 * * **No stabilization.** Neither electronic nor optical stabilization is requested by default.
 *   Recording enables `PREVIEW_STABILIZATION` (API 33+, stabilizes every non-RAW stream including
 *   the YUV reader that feeds the encoder) or classic `ON`, plus OIS when the lens has it.
 * * **Preview AE/AWB tuning.** `CONTROL_CAPTURE_INTENT_VIDEO_RECORD` asks the HAL for smooth,
 *   video-style AE/AWB convergence instead of snappy preview steps (visible colour pumping).
 *
 * Pure selection helpers operate on plain ints so they are JVM-unit-testable.
 */
/** Strongly-typed wire values for [CameraArg.VIDEO_STABILIZATION_MODE]. */
enum class VideoStabilizationModeWire(val wire: String) {
    OFF("off"),
    OPTICAL("optical"),
    ELECTRONIC("electronic");

    companion object {
        fun fromWireOrNull(raw: String?): VideoStabilizationModeWire? =
            entries.firstOrNull { it.wire == raw }
    }
}

/** Strongly-typed video capture pipeline selecting Camera2 ISP noise-reduction behavior. */
internal enum class VideoRecordingNoiseProfile {
    /** 10-bit HLG10 / Log surface recording: prefer `OFF`, falling back to `MINIMAL`. */
    LOG_10BIT,

    /** 8-bit SDR video recording: prefer `MINIMAL`, falling back to `OFF`, then `FAST`. */
    SDR,
}

/** Pure resolved Camera2 stabilization modes for unit testing and capture-request application. */
internal data class VideoStabilizationDecision(
    val electronicMode: Int,
    val opticalMode: Int?,
)

/** Pure resolved shutter-lock exposure override (`CONTROL_AE_MODE_OFF`) for video recording. */
internal data class VideoShutterLockOverride(
    val exposureTimeNs: Long,
    val iso: Int,
)

/**
 * Thread-safe recording control state owned by [ActiveCameraSession] across both CPU-staged SDR
 * and zero-copy 10-bit HLG10 `Surface` recordings so stabilization and locked shutter duration
 * are always propagated on attach/start and cleared atomically on detach/stop/rollback.
 */
internal class VideoRecordingControlState(
    initialRecordingActive: Boolean = false,
    initialFps: Int = DEFAULT_FPS,
    initialStabilizationMode: VideoStabilizationModeWire? = null,
    initialLockedExposureTimeNs: Long? = null,
) {
    @Volatile var isRecordingActive: Boolean = initialRecordingActive
        private set

    @Volatile var targetFps: Int = initialFps.coerceAtLeast(1)
        private set

    @Volatile var stabilizationMode: VideoStabilizationModeWire? =
        if (initialRecordingActive) initialStabilizationMode else null
        private set

    @Volatile var lockedExposureTimeNs: Long? =
        if (initialRecordingActive) initialLockedExposureTimeNs?.takeIf { it > 0L } else null
        private set

    fun startSdrRecording(
        fps: Int,
        stabilizationMode: VideoStabilizationModeWire?,
        lockedExposureTimeNs: Long?,
    ) {
        isRecordingActive = true
        targetFps = fps.coerceAtLeast(1)
        this.stabilizationMode = stabilizationMode
        this.lockedExposureTimeNs = lockedExposureTimeNs?.takeIf { it > 0L }
    }

    fun attachHlg10Surface(
        fps: Int,
        stabilizationMode: VideoStabilizationModeWire?,
        lockedExposureTimeNs: Long?,
    ) {
        isRecordingActive = true
        targetFps = fps.coerceAtLeast(1)
        this.stabilizationMode = stabilizationMode
        this.lockedExposureTimeNs = lockedExposureTimeNs?.takeIf { it > 0L }
    }

    fun reset() {
        isRecordingActive = false
        stabilizationMode = null
        lockedExposureTimeNs = null
    }

    companion object {
        const val DEFAULT_FPS = 30
    }
}

internal object VideoRecordingRequests {
    /** `CONTROL_VIDEO_STABILIZATION_MODE_PREVIEW_STABILIZATION` (API 33). */
    private const val PREVIEW_STABILIZATION_MODE = 2
    private const val PREVIEW_STABILIZATION_MIN_SDK = 33
    private const val NANOS_PER_SECOND = 1_000_000_000L
    private const val SHUTTER_180_DIVISOR = 2L
    const val DEFAULT_VIDEO_SHUTTER_LOCK_ISO = 400

    private val LOG_10BIT_NOISE_REDUCTION_MODE_ORDER = intArrayOf(
        CameraMetadata.NOISE_REDUCTION_MODE_OFF,
        CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
    )
    private val SDR_VIDEO_NOISE_REDUCTION_MODE_ORDER = intArrayOf(
        CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
        CameraMetadata.NOISE_REDUCTION_MODE_OFF,
        CameraMetadata.NOISE_REDUCTION_MODE_FAST,
    )

    /**
     * Selects the Camera2 `NOISE_REDUCTION_MODE` for live video recording so the HAL's temporal
     * MCTF does not smear organic micro-texture prior to Rust film grain synthesis:
     * - [VideoRecordingNoiseProfile.LOG_10BIT]: prefers `OFF`, falling back to `MINIMAL`.
     * - [VideoRecordingNoiseProfile.SDR]: prefers `MINIMAL`, falling back to `OFF`, then `FAST`.
     */
    fun selectVideoNoiseReductionMode(
        availableModes: IntArray?,
        profile: VideoRecordingNoiseProfile,
    ): Int? {
        if (availableModes == null || availableModes.isEmpty()) {
            return null
        }
        val preferredOrder = when (profile) {
            VideoRecordingNoiseProfile.LOG_10BIT -> LOG_10BIT_NOISE_REDUCTION_MODE_ORDER
            VideoRecordingNoiseProfile.SDR -> SDR_VIDEO_NOISE_REDUCTION_MODE_ORDER
        }
        return preferredOrder.firstOrNull { mode -> availableModes.contains(mode) }
    }

    /**
     * Resolves an explicit video shutter lock in nanoseconds (`exposureTimeNs > 0` or
     * `lock180ShutterAngle == true`), returning `null` when shutter angle is Auto (`off`).
     */
    fun resolveLockedExposureTimeNs(
        requestedExposureTimeNs: Long?,
        lock180ShutterAngle: Boolean,
        fps: Int,
    ): Long? {
        if (requestedExposureTimeNs != null && requestedExposureTimeNs > 0L) {
            return requestedExposureTimeNs
        }
        if (lock180ShutterAngle && fps > 0) {
            return NANOS_PER_SECOND / (fps.toLong() * SHUTTER_180_DIVISOR)
        }
        return null
    }

    /**
     * Resolves the Camera2 EIS + OIS mode pair for [stabilizationMode].
     */
    fun resolveStabilizationDecision(
        stabilizationMode: VideoStabilizationModeWire?,
        availableEisModes: List<Int>,
        availableOisModes: IntArray?,
        sdkInt: Int,
    ): VideoStabilizationDecision {
        val hasOis = supportsOpticalStabilization(availableOisModes)
        return when (stabilizationMode) {
            VideoStabilizationModeWire.OFF -> VideoStabilizationDecision(
                electronicMode = CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_OFF,
                opticalMode = if (hasOis) CameraMetadata.LENS_OPTICAL_STABILIZATION_MODE_OFF else null,
            )
            VideoStabilizationModeWire.OPTICAL -> VideoStabilizationDecision(
                electronicMode = CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_OFF,
                opticalMode = if (hasOis) CameraMetadata.LENS_OPTICAL_STABILIZATION_MODE_ON else null,
            )
            VideoStabilizationModeWire.ELECTRONIC, null -> VideoStabilizationDecision(
                electronicMode = selectVideoStabilizationMode(availableEisModes, sdkInt)
                    ?: CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_OFF,
                opticalMode = if (hasOis) CameraMetadata.LENS_OPTICAL_STABILIZATION_MODE_ON else null,
            )
        }
    }

    /**
     * Resolves an explicit shutter-angle lock override for Camera2 video requests.
     *
     * Returns `null` whenever [isManualExposureActive] is true (never clobber user manual exposure)
     * or [lockedExposureTimeNs] is `null` / `<= 0` (Auto shutter lets AE run uninterrupted).
     */
    fun resolveRecordingShutterOverride(
        lockedExposureTimeNs: Long?,
        isManualExposureActive: Boolean,
        latestMeteredIso: Int?,
        defaultIso: Int = DEFAULT_VIDEO_SHUTTER_LOCK_ISO,
        sensorExposureMinNs: Long? = null,
        sensorExposureMaxNs: Long? = null,
        sensorIsoMin: Int? = null,
        sensorIsoMax: Int? = null,
    ): VideoShutterLockOverride? {
        if (isManualExposureActive || lockedExposureTimeNs == null || lockedExposureTimeNs <= 0L) {
            return null
        }
        val minExp = sensorExposureMinNs ?: lockedExposureTimeNs
        val maxExp = sensorExposureMaxNs ?: lockedExposureTimeNs
        val clampedExp = lockedExposureTimeNs.coerceIn(minExp, maxOf(minExp, maxExp))
        val rawIso = latestMeteredIso?.takeIf { it > 0 } ?: defaultIso
        val minIso = sensorIsoMin ?: rawIso
        val maxIso = sensorIsoMax ?: rawIso
        val clampedIso = rawIso.coerceIn(minIso, maxOf(minIso, maxIso))
        return VideoShutterLockOverride(exposureTimeNs = clampedExp, iso = clampedIso)
    }

    /** Applies the recording controls supported by [chars] for a clip recorded at [fps]. */
    fun applyRecordingControls(
        builder: CaptureRequest.Builder,
        chars: CameraCharacteristics,
        fps: Int,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
        isManualExposureActive: Boolean = false,
        latestMeteredIso: Int? = null,
        defaultIso: Int = DEFAULT_VIDEO_SHUTTER_LOCK_ISO,
        noiseProfile: VideoRecordingNoiseProfile = VideoRecordingNoiseProfile.SDR,
    ) {
        builder.set(CaptureRequest.CONTROL_CAPTURE_INTENT, CameraMetadata.CONTROL_CAPTURE_INTENT_VIDEO_RECORD)
        selectVideoNoiseReductionMode(
            chars.get(CameraCharacteristics.NOISE_REDUCTION_AVAILABLE_NOISE_REDUCTION_MODES),
            noiseProfile,
        )?.let { nrMode ->
            builder.set(CaptureRequest.NOISE_REDUCTION_MODE, nrMode)
        }
        val ranges = chars.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)
        if (ranges != null) {
            val index = selectFpsRangeIndex(ranges.map { it.lower to it.upper }, fps)
            if (index != null) {
                builder.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, Range(ranges[index].lower, ranges[index].upper))
            }
        }
        val eisModes = chars.get(CameraCharacteristics.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES)
        val oisModes = chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION)
        val stabDecision = resolveStabilizationDecision(
            stabilizationMode = stabilizationMode,
            availableEisModes = eisModes?.toList().orEmpty(),
            availableOisModes = oisModes,
            sdkInt = Build.VERSION.SDK_INT,
        )
        builder.set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, stabDecision.electronicMode)
        stabDecision.opticalMode?.let { oisMode ->
            builder.set(CaptureRequest.LENS_OPTICAL_STABILIZATION_MODE, oisMode)
        }
        val expRange = chars.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
        val isoRange = chars.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
        val shutterOverride = resolveRecordingShutterOverride(
            lockedExposureTimeNs = lockedExposureTimeNs,
            isManualExposureActive = isManualExposureActive,
            latestMeteredIso = latestMeteredIso,
            defaultIso = defaultIso,
            sensorExposureMinNs = expRange?.lower,
            sensorExposureMaxNs = expRange?.upper,
            sensorIsoMin = isoRange?.lower,
            sensorIsoMax = isoRange?.upper,
        )
        if (shutterOverride != null && StillRequests.supportsManualSensor(chars)) {
            builder.set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_OFF)
            builder.set(CaptureRequest.SENSOR_EXPOSURE_TIME, shutterOverride.exposureTimeNs)
            builder.set(CaptureRequest.SENSOR_SENSITIVITY, shutterOverride.iso)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                builder.set(
                    CaptureRequest.CONTROL_POST_RAW_SENSITIVITY_BOOST,
                    BoundedAutoExposureTracker.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
                )
            }
        }
    }

    /**
     * Turns electronic stabilization off for the photo viewfinder. Some HALs (Pixel) default
     * `TEMPLATE_PREVIEW` to EIS `ON`, which crops and shifts the preview frame by hand shake while
     * AF/AE regions stay in active-array coordinates: taps then focus and meter next to the spot
     * the user touched, and the viewfinder no longer frames what the (unstabilized) still records.
     */
    fun disableElectronicStabilization(builder: CaptureRequest.Builder) {
        builder.set(
            CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE,
            CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_OFF,
        )
    }

    /** `true` when [availableModes] advertises optical lens stabilization (`OIS`). */
    fun supportsOpticalStabilization(availableModes: IntArray?): Boolean =
        availableModes?.contains(CameraMetadata.LENS_OPTICAL_STABILIZATION_MODE_ON) == true

    /** Enables OIS when the lens supports it (no crop, so safe for preview and stills too). */
    fun applyOpticalStabilization(builder: CaptureRequest.Builder, chars: CameraCharacteristics) {
        val oisModes = chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION)
        if (supportsOpticalStabilization(oisModes)) {
            builder.set(
                CaptureRequest.LENS_OPTICAL_STABILIZATION_MODE,
                CameraMetadata.LENS_OPTICAL_STABILIZATION_MODE_ON,
            )
        }
    }

    /**
     * Index of the AE target range to record [fps] with: an exact `[fps, fps]` range, otherwise
     * the range whose upper bound is [fps] with the highest lower bound (least frame-rate sag).
     * Returns `null` when no range reaches [fps] (keep the HAL default).
     */
    fun selectFpsRangeIndex(ranges: List<Pair<Int, Int>>, fps: Int): Int? {
        val exact = ranges.indexOfFirst { (lower, upper) -> lower == fps && upper == fps }
        if (exact >= 0) {
            return exact
        }
        return ranges.withIndex()
            .filter { (_, range) -> range.second == fps }
            .maxByOrNull { (_, range) -> range.first }
            ?.index
    }

    /**
     * Electronic stabilization mode for recording: `PREVIEW_STABILIZATION` on API 33+ when offered
     * (applies to the YUV reader that feeds the encoder), else `ON`, else `null` (unsupported).
     */
    fun selectVideoStabilizationMode(availableModes: List<Int>, sdkInt: Int): Int? = when {
        sdkInt >= PREVIEW_STABILIZATION_MIN_SDK && PREVIEW_STABILIZATION_MODE in availableModes ->
            PREVIEW_STABILIZATION_MODE
        CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_ON in availableModes ->
            CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_ON
        else -> null
    }

    /**
     * `true` when [chars] stamps frames in the `elapsedRealtimeNanos` time base
     * (`SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME`), so `Image.timestamp` can drive presentation
     * timestamps directly and stays continuous across a front/back camera switch.
     */
    fun hasRealtimeSensorTimestamps(chars: CameraCharacteristics): Boolean =
        chars.get(CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE) ==
            CameraMetadata.SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME
}
