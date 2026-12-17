package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.BlackLevelPattern
import android.hardware.camera2.params.ColorSpaceTransform
import android.media.Image
import android.os.Build
import android.util.Rational
import java.io.File
import java.nio.ByteBuffer
import java.util.TimeZone
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToLong

/** Compression mode passed to Rust `pipeline::dng::sensor_dng::DngCompressionMode`. */
enum class NativeDngCompressionMode(val wireCode: Int) {
    /** Zero-stall uncompressed strip staging during live Camera2 shutter release. */
    FAST_CAPTURE_STAGING(0),
    /** Even-row horizontal-predictor + Deflate lossless archival DNG 1.4 output. */
    ARCHIVAL_LOSSLESS(1),
}

/**
 * Thin Camera2 metadata extractor delegating 100% of `RAW10`/`RAW12`/`RAW16` unpacking,
 * CFA-phase black-level remapping, `OpcodeList2` `GainMap` assembly, and DNG 1.4/1.7 container
 * serialization to Rust (`FilmicNativePreviewBridge.writeSensorRawDngV3`).
 */
object RawDngWriter {
    internal const val TAG_COMPRESSION = 0x0103
    internal const val TAG_STRIP_OFFSETS = 0x0111
    internal const val TAG_STRIP_BYTE_COUNTS = 0x0117
    internal const val TAG_DNG_BACKWARD_VERSION = 0xC613
    internal const val COMPRESSION_DEFLATE = 8
    private const val MILLIS_PER_MINUTE = 60_000
    private const val MINUTES_PER_HOUR = 60
    private const val MIN_UTC_OFFSET_HOURS = -12
    private const val MAX_UTC_OFFSET_HOURS = 14
    private const val MIN_UTC_OFFSET_MINUTES = MIN_UTC_OFFSET_HOURS * MINUTES_PER_HOUR
    private const val MAX_UTC_OFFSET_MINUTES = MAX_UTC_OFFSET_HOURS * MINUTES_PER_HOUR
    private const val CALIB_ILLUMINANT_BYTE_MASK = 0xFF
    private const val NEUTRAL_CHANNEL_COUNT = 3
    private const val ANALOG_BALANCE_CHANNEL_COUNT = 3
    private const val ANALOG_BALANCE_RATIONAL_INT_COUNT = ANALOG_BALANCE_CHANNEL_COUNT * 2
    private const val ANALOG_BALANCE_RATIONAL_DENOM = RawDngCalibration.SRATIONAL_SCALE.toInt()
    private const val MIN_CALIBRATION_MATRIX_DETERMINANT = 1e-6
    private const val UNSPECIFIED_ILLUMINANT_CODE = -1
    private const val FALLBACK_MAKE = "Android"
    private const val FALLBACK_MODEL = "Camera2"
    private const val FALLBACK_UNIQUE_MODEL = "Android Camera2"
    private const val ERROR_NO_RAW_PLANES = "Sensor RAW image has no planes"
    private const val ERROR_DIRECT_BUFFER_REQUIRED = "Sensor RAW plane ByteBuffer must be direct"
    private val shutterTimestampOverrideMs = ThreadLocal<Long?>()

    internal inline fun <T> withShutterTimestamp(epochMs: Long, block: () -> T): T {
        val prev = shutterTimestampOverrideMs.get()
        shutterTimestampOverrideMs.set(epochMs)
        return try {
            block()
        } finally {
            if (prev != null) {
                shutterTimestampOverrideMs.set(prev)
            } else {
                shutterTimestampOverrideMs.remove()
            }
        }
    }

    internal data class ResolvedDngSensitivity(
        val rawSensorIso: Int,
        val postRawSensitivityBoost: Int,
        val effectiveIso: Int,
    )

    internal fun resolveDngSensitivity(
        rawSensorIso: Int?,
        postRawSensitivityBoost: Int?,
    ): ResolvedDngSensitivity {
        val cleanRawIso = (rawSensorIso ?: 0).coerceAtLeast(0)
        val cleanBoost = (postRawSensitivityBoost ?: HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST)
            .coerceAtLeast(HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST)
        return ResolvedDngSensitivity(
            rawSensorIso = cleanRawIso,
            postRawSensitivityBoost = cleanBoost,
            effectiveIso = HardwareCameraPluginRules.effectivePreviewIso(cleanRawIso, cleanBoost),
        )
    }

    internal fun resolveActivePhysicalId(
        explicitPhysicalCameraId: String?,
        resultActivePhysicalId: String?,
    ): String? = explicitPhysicalCameraId?.takeIf { it.isNotEmpty() }
        ?: resultActivePhysicalId?.takeIf { it.isNotEmpty() }

    internal fun resolveActivePhysicalCameraId(
        physicalCameraId: String?,
        result: TotalCaptureResult,
    ): String? {
        val reportedPhysicalId = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            result.get(CaptureResult.LOGICAL_MULTI_CAMERA_ACTIVE_PHYSICAL_ID)
        } else {
            null
        }
        return resolveActivePhysicalId(physicalCameraId, reportedPhysicalId)
    }

    internal fun unwrapPhysicalCaptureResult(
        result: TotalCaptureResult,
        activePhysicalCameraId: String?,
    ): CaptureResult {
        if (activePhysicalCameraId.isNullOrEmpty()) {
            return result
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            result.physicalCameraTotalResults[activePhysicalCameraId]?.let { return it }
        }
        return result
    }

    internal fun resolveApertureFNumber(
        reportedAperture: Float?,
        availableApertures: FloatArray?,
    ): Float {
        if (reportedAperture != null && reportedAperture.isFinite() && reportedAperture > 0f) {
            return reportedAperture
        }
        return CameraSelector.minPositiveApertureOrNull(availableApertures) ?: 0f
    }

    /** Resolves DNG 1.4/1.7 lens intrinsics, distortion, and active-array `DefaultCrop` for one frame. */
    internal fun resolveLensAndCropGeometry(
        rawWidth: Int,
        rawHeight: Int,
        isMaxResolution: Boolean,
        primary: SensorLensCalibrationSource,
        logicalFallback: SensorLensCalibrationSource? = null,
    ): ResolvedDngLensGeometry = RawDngCalibration.resolveLensGeometry(
        rawWidth = rawWidth,
        rawHeight = rawHeight,
        isMaxResolution = isMaxResolution,
        primary = primary,
        logicalFallback = logicalFallback,
    )

    /** Resolved V3 DNG 1.4/1.7 color matrices, per-unit calibration transforms, and `AnalogBalance`. */
    internal class ResolvedDngV3ColorCalibration(
        val colorMatrix1Srational: IntArray?,
        val colorMatrix2Srational: IntArray?,
        val cameraCalibration1Srational: IntArray?,
        val cameraCalibration2Srational: IntArray?,
        val analogBalanceRational: IntArray?,
    )

    /** Complete 41-field V3 sensor RAW DNG payload forwarded 1:1 to `FilmicNativePreviewBridge.writeSensorRawDngV3`. */
    internal class SensorRawDngV3Payload(
        val rawPlaneBuffer: ByteBuffer,
        val width: Int, val height: Int, val rowStride: Int, val imageFormat: Int,
        val outputPath: String, val make: String, val model: String, val uniqueCameraModel: String,
        val capturedAtEpochMs: Long, val orientationExif: Int, val cfaArrangement: Int,
        val blackLevels: FloatArray, val blackLevelsAreRggb: Boolean, val cameraWhiteLevel: Int,
        val cm1Srational: IntArray?, val cm2Srational: IntArray?,
        val calibMat1Srational: IntArray?, val calibMat2Srational: IntArray?,
        val analogBalanceRational: IntArray?, val defaultCropXywh: IntArray?,
        val fm1Srational: IntArray?, val fm2Srational: IntArray?, val asShotNeutralRational: IntArray?,
        val calibIllum1: Int, val calibIllum2: Int,
        val lsmCols: Int, val lsmRows: Int, val lsmRggbGains: FloatArray?,
        val compressionMode: Int, val utcOffsetMinutes: Int,
        val exposureTimeNs: Long, val sensitivityIso: Int, val postRawSensitivityBoost: Int,
        val fNumber: Float, val focalLengthMm: Float, val sensorDiagonalMm: Float,
        val noiseProfilePairs: DoubleArray?, val lensDistortion: FloatArray?,
        val lensIntrinsics: FloatArray?, val hotPixelXyPairs: IntArray?,
    )

    /** Resolves civil UTC offset in minutes at [capturedAtEpochMs], clamped to valid ISO-8601 bounds (`-720..840`). */
    internal fun resolveUtcOffsetMinutes(
        capturedAtEpochMs: Long,
        timeZone: TimeZone = TimeZone.getDefault(),
    ): Int = (timeZone.getOffset(capturedAtEpochMs) / MILLIS_PER_MINUTE)
        .coerceIn(MIN_UTC_OFFSET_MINUTES, MAX_UTC_OFFSET_MINUTES)

    /** Packs a validated in-bounds [DngDefaultCrop] into `[originX, originY, width, height]` for V3 JNI. */
    internal fun packDefaultCropXywh(
        defaultCrop: DngDefaultCrop?,
        rawWidth: Int,
        rawHeight: Int,
    ): IntArray? {
        if (defaultCrop == null || rawWidth <= 0 || rawHeight <= 0) {
            return null
        }
        val x = defaultCrop.originX
        val y = defaultCrop.originY
        val w = defaultCrop.width
        val h = defaultCrop.height
        if (x < 0 || y < 0 || w <= 0 || h <= 0) {
            return null
        }
        if (x.toLong() + w.toLong() > rawWidth.toLong() || y.toLong() + h.toLong() > rawHeight.toLong()) {
            return null
        }
        return intArrayOf(x, y, w, h)
    }

    /** Packs 3 strictly-positive finite `AnalogBalance` channel gains into 6-int `[num, den]` URATIONALs via Rust `dng-io`. */
    internal fun packAnalogBalanceRational(gains: FloatArray?): IntArray? {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.packAnalogBalanceRationalNative(gains)
    }

    /** Validates a packed 18-int row-major 3x3 SRATIONAL matrix via Rust `dng-io`. */
    internal fun validateSrationalMatrix(
        packed: IntArray?,
        requireNonSingular: Boolean,
    ): IntArray? {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.validateSrational3x3Native(packed, requireNonSingular)
    }

    /**
     * Resolves uncomposed V3 `ColorMatrix1/2`, validated non-singular `CameraCalibration1/2`, and
     * packed positive `AnalogBalance` URATIONALs so Rust `dng_io` writes each DNG 1.4/1.7 tag
     * cleanly without double-applying `CameraCalibration`.
     */
    internal fun resolveV3ColorCalibration(
        rawColorMatrix1Srational: IntArray?,
        rawColorMatrix2Srational: IntArray?,
        rawCalibration1Srational: IntArray?,
        rawCalibration2Srational: IntArray?,
        analogBalanceGains: FloatArray? = null,
    ): ResolvedDngV3ColorCalibration = ResolvedDngV3ColorCalibration(
        colorMatrix1Srational = validateSrationalMatrix(rawColorMatrix1Srational, requireNonSingular = false),
        colorMatrix2Srational = validateSrationalMatrix(rawColorMatrix2Srational, requireNonSingular = false),
        cameraCalibration1Srational = validateSrationalMatrix(rawCalibration1Srational, requireNonSingular = true),
        cameraCalibration2Srational = validateSrationalMatrix(rawCalibration2Srational, requireNonSingular = true),
        analogBalanceRational = packAnalogBalanceRational(analogBalanceGains),
    )

    /** Extracts packed 18-int SRATIONAL `SENSOR_CALIBRATION_TRANSFORM1/2` matrices for DNG metadata. */
    internal fun extractCalibrationTransformsSrational(
        effectiveCharacteristics: CameraCharacteristics,
        logicalCharacteristics: CameraCharacteristics = effectiveCharacteristics,
    ): Pair<IntArray?, IntArray?> {
        val cc1 = (
            effectiveCharacteristics.get(CameraCharacteristics.SENSOR_CALIBRATION_TRANSFORM1)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_CALIBRATION_TRANSFORM1)
            )?.let(::packSrationalTransformOrNull)
        val cc2 = (
            effectiveCharacteristics.get(CameraCharacteristics.SENSOR_CALIBRATION_TRANSFORM2)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_CALIBRATION_TRANSFORM2)
            )?.let(::packSrationalTransformOrNull)
        return cc1 to cc2
    }

    /** Extracts uncomposed `ColorMatrix1/2`, validated `CameraCalibration1/2`, and optional `AnalogBalance` for V3 DNGs. */
    internal fun extractV3ColorCalibration(
        effectiveCharacteristics: CameraCharacteristics,
        logicalCharacteristics: CameraCharacteristics = effectiveCharacteristics,
        analogBalanceGains: FloatArray? = null,
    ): ResolvedDngV3ColorCalibration {
        val (rawCc1, rawCc2) = extractCalibrationTransformsSrational(effectiveCharacteristics, logicalCharacteristics)
        val rawCm1 = (
            effectiveCharacteristics.get(CameraCharacteristics.SENSOR_COLOR_TRANSFORM1)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_COLOR_TRANSFORM1)
            )?.let(::packSrationalTransformOrNull)
        val rawCm2 = (
            effectiveCharacteristics.get(CameraCharacteristics.SENSOR_COLOR_TRANSFORM2)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_COLOR_TRANSFORM2)
            )?.let(::packSrationalTransformOrNull)
        return resolveV3ColorCalibration(
            rawColorMatrix1Srational = rawCm1,
            rawColorMatrix2Srational = rawCm2,
            rawCalibration1Srational = rawCc1,
            rawCalibration2Srational = rawCc2,
            analogBalanceGains = analogBalanceGains,
        )
    }

    /** Pure V3 payload builder validating buffer directness, crop bounds, calibration matrices, and civil UTC offset. */
    internal fun buildV3Payload(
        rawPlaneBuffer: ByteBuffer,
        width: Int, height: Int, rowStride: Int, imageFormat: Int,
        outputPath: String, make: String, model: String, uniqueCameraModel: String,
        capturedAtEpochMs: Long, timeZone: TimeZone = TimeZone.getDefault(),
        orientationExif: Int, cfaArrangement: Int,
        blackLevels: FloatArray, blackLevelsAreRggb: Boolean, cameraWhiteLevel: Int,
        colorCalibration: ResolvedDngV3ColorCalibration,
        fm1Srational: IntArray?, fm2Srational: IntArray?, asShotNeutralRational: IntArray?,
        calibIllum1: Int, calibIllum2: Int,
        lsmCols: Int, lsmRows: Int, lsmRggbGains: FloatArray?,
        compressionMode: Int, exposureTimeNs: Long,
        sensitivityIso: Int, postRawSensitivityBoost: Int,
        fNumber: Float, focalLengthMm: Float, sensorDiagonalMm: Float,
        noiseProfilePairs: DoubleArray?, lensGeometry: ResolvedDngLensGeometry,
        rawHotPixelXyPairs: IntArray?,
    ): SensorRawDngV3Payload {
        require(rawPlaneBuffer.isDirect) { ERROR_DIRECT_BUFFER_REQUIRED }
        val hotPixelXyPairs = RawDngCalibration.mapHotPixelsToRawBuffer(
            sensorXyPairs = rawHotPixelXyPairs,
            rawWidth = width,
            rawHeight = height,
            rawOriginInSensorX = lensGeometry.rawOriginInSensorX,
            rawOriginInSensorY = lensGeometry.rawOriginInSensorY,
        )
        return SensorRawDngV3Payload(
            rawPlaneBuffer = rawPlaneBuffer,
            width = width, height = height, rowStride = rowStride, imageFormat = imageFormat,
            outputPath = outputPath, make = make, model = model, uniqueCameraModel = uniqueCameraModel,
            capturedAtEpochMs = capturedAtEpochMs, orientationExif = orientationExif, cfaArrangement = cfaArrangement,
            blackLevels = blackLevels, blackLevelsAreRggb = blackLevelsAreRggb, cameraWhiteLevel = cameraWhiteLevel,
            cm1Srational = colorCalibration.colorMatrix1Srational,
            cm2Srational = colorCalibration.colorMatrix2Srational,
            calibMat1Srational = colorCalibration.cameraCalibration1Srational,
            calibMat2Srational = colorCalibration.cameraCalibration2Srational,
            analogBalanceRational = colorCalibration.analogBalanceRational,
            defaultCropXywh = packDefaultCropXywh(lensGeometry.defaultCrop, width, height),
            fm1Srational = validateSrationalMatrix(fm1Srational, requireNonSingular = false),
            fm2Srational = validateSrationalMatrix(fm2Srational, requireNonSingular = false),
            asShotNeutralRational = asShotNeutralRational,
            calibIllum1 = calibIllum1, calibIllum2 = calibIllum2,
            lsmCols = lsmCols, lsmRows = lsmRows, lsmRggbGains = lsmRggbGains,
            compressionMode = compressionMode,
            utcOffsetMinutes = resolveUtcOffsetMinutes(capturedAtEpochMs, timeZone),
            exposureTimeNs = exposureTimeNs,
            sensitivityIso = sensitivityIso, postRawSensitivityBoost = postRawSensitivityBoost,
            fNumber = fNumber, focalLengthMm = focalLengthMm, sensorDiagonalMm = sensorDiagonalMm,
            noiseProfilePairs = noiseProfilePairs,
            lensDistortion = lensGeometry.lensDistortion, lensIntrinsics = lensGeometry.lensIntrinsics,
            hotPixelXyPairs = hotPixelXyPairs,
        )
    }

    /** Forwards a built [SensorRawDngV3Payload] to the native V3 DNG writer (defaulting to [FilmicNativePreviewBridge]). */
    internal fun writePayloadToNativeV3(
        payload: SensorRawDngV3Payload,
        writer: (SensorRawDngV3Payload) -> Unit = ::invokeNativeBridgeV3,
    ) {
        writer(payload)
    }

    private fun invokeNativeBridgeV3(payload: SensorRawDngV3Payload) {
        FilmicNativePreviewBridge.writeSensorRawDngV3(
            rawPlaneBuffer = payload.rawPlaneBuffer,
            width = payload.width, height = payload.height,
            rowStride = payload.rowStride, imageFormat = payload.imageFormat,
            outputPath = payload.outputPath, make = payload.make,
            model = payload.model, uniqueCameraModel = payload.uniqueCameraModel,
            capturedAtEpochMs = payload.capturedAtEpochMs,
            orientationExif = payload.orientationExif, cfaArrangement = payload.cfaArrangement,
            blackLevels = payload.blackLevels, blackLevelsAreRggb = payload.blackLevelsAreRggb,
            cameraWhiteLevel = payload.cameraWhiteLevel,
            cm1Srational = payload.cm1Srational, cm2Srational = payload.cm2Srational,
            calibMat1Srational = payload.calibMat1Srational, calibMat2Srational = payload.calibMat2Srational,
            analogBalanceRational = payload.analogBalanceRational, defaultCropXywh = payload.defaultCropXywh,
            fm1Srational = payload.fm1Srational, fm2Srational = payload.fm2Srational,
            asShotNeutralRational = payload.asShotNeutralRational,
            calibIllum1 = payload.calibIllum1, calibIllum2 = payload.calibIllum2,
            lsmCols = payload.lsmCols, lsmRows = payload.lsmRows, lsmRggbGains = payload.lsmRggbGains,
            compressionMode = payload.compressionMode, utcOffsetMinutes = payload.utcOffsetMinutes,
            exposureTimeNs = payload.exposureTimeNs, sensitivityIso = payload.sensitivityIso,
            postRawSensitivityBoost = payload.postRawSensitivityBoost,
            fNumber = payload.fNumber, focalLengthMm = payload.focalLengthMm,
            sensorDiagonalMm = payload.sensorDiagonalMm,
            noiseProfilePairs = payload.noiseProfilePairs,
            lensDistortion = payload.lensDistortion, lensIntrinsics = payload.lensIntrinsics,
            hotPixelXyPairs = payload.hotPixelXyPairs,
        )
    }

    fun writeDng(
        outputFile: File,
        characteristics: CameraCharacteristics,
        result: TotalCaptureResult,
        image: Image,
        orientation: TiffOrientation,
        capturedAtEpochMs: Long = shutterTimestampOverrideMs.get() ?: System.currentTimeMillis(),
        compressionMode: NativeDngCompressionMode = NativeDngCompressionMode.FAST_CAPTURE_STAGING,
        physicalCameraId: String? = null,
        physicalCharacteristicsById: Map<String, CameraCharacteristics> = emptyMap(),
        logicalCharacteristics: CameraCharacteristics = characteristics,
        isMaxResolution: Boolean = false,
    ) {
        val plane = image.planes.firstOrNull()
            ?: throw IllegalArgumentException(ERROR_NO_RAW_PLANES)
        writeDngFromBuffer(
            outputFile = outputFile,
            characteristics = characteristics,
            logicalCharacteristics = logicalCharacteristics,
            result = result,
            rawBuffer = plane.buffer,
            width = image.width,
            height = image.height,
            rowStride = plane.rowStride,
            imageFormat = image.format,
            orientation = orientation,
            capturedAtEpochMs = capturedAtEpochMs,
            compressionMode = compressionMode,
            physicalCameraId = physicalCameraId,
            physicalCharacteristicsById = physicalCharacteristicsById,
            isMaxResolution = isMaxResolution,
        )
    }

    internal fun writeDngFromBuffer(
        outputFile: File,
        characteristics: CameraCharacteristics,
        logicalCharacteristics: CameraCharacteristics = characteristics,
        result: TotalCaptureResult,
        rawBuffer: ByteBuffer,
        width: Int,
        height: Int,
        rowStride: Int,
        imageFormat: Int,
        orientation: TiffOrientation,
        capturedAtEpochMs: Long = shutterTimestampOverrideMs.get() ?: System.currentTimeMillis(),
        compressionMode: NativeDngCompressionMode = NativeDngCompressionMode.FAST_CAPTURE_STAGING,
        physicalCameraId: String? = null,
        physicalCharacteristicsById: Map<String, CameraCharacteristics> = emptyMap(),
        isMaxResolution: Boolean = false,
        analogBalance: FloatArray? = null,
        timeZone: TimeZone = TimeZone.getDefault(),
        nativeWriter: (SensorRawDngV3Payload) -> Unit = ::invokeNativeBridgeV3,
    ) {
        require(rawBuffer.isDirect) { ERROR_DIRECT_BUFFER_REQUIRED }

        val activePhysId = resolveActivePhysicalCameraId(physicalCameraId, result)
        val effectiveChars = if (activePhysId != null) {
            physicalCharacteristicsById[activePhysId] ?: characteristics
        } else {
            characteristics
        }
        val effectiveResult = unwrapPhysicalCaptureResult(result, activePhysId)

        val cfaArrangement = RawDngCalibration.resolveBayerCfaArrangement(
            primaryCfa = effectiveChars.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT),
            fallbackCfa = logicalCharacteristics.get(CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT),
        )
        val cameraWhiteLevel = effectiveChars.get(CameraCharacteristics.SENSOR_INFO_WHITE_LEVEL)
            ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_INFO_WHITE_LEVEL)
            ?: 0
        val (blackLevels, isRggbOrder) = extractBlackLevels(
            characteristics = effectiveChars,
            result = effectiveResult,
            fallbackCharacteristics = logicalCharacteristics,
            fallbackResult = result,
        )

        val lsm = effectiveResult.get(CaptureResult.STATISTICS_LENS_SHADING_CORRECTION_MAP)
            ?: result.get(CaptureResult.STATISTICS_LENS_SHADING_CORRECTION_MAP)
        val lsmCols = lsm?.columnCount ?: 0
        val lsmRows = lsm?.rowCount ?: 0
        val lsmGains = if (lsm != null && lsmCols > 0 && lsmRows > 0) {
            FloatArray(lsmCols * lsmRows * RawDngCalibration.BLACK_LEVEL_CHANNEL_COUNT).also {
                lsm.copyGainFactors(it, 0)
            }
        } else {
            null
        }

        val make = Build.MANUFACTURER.orEmpty().ifBlank { FALLBACK_MAKE }
        val model = Build.MODEL.orEmpty().ifBlank { FALLBACK_MODEL }
        val uniqueModel = "$make $model".trim().ifBlank { FALLBACK_UNIQUE_MODEL }
        val exposureTimeNs = (
            effectiveResult.get(CaptureResult.SENSOR_EXPOSURE_TIME)
                ?: result.get(CaptureResult.SENSOR_EXPOSURE_TIME)
                ?: 0L
            ).coerceAtLeast(0L)
        val postRawBoost = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            effectiveResult.get(CaptureResult.CONTROL_POST_RAW_SENSITIVITY_BOOST)
                ?: result.get(CaptureResult.CONTROL_POST_RAW_SENSITIVITY_BOOST)
        } else {
            null
        }
        val sensitivity = resolveDngSensitivity(
            rawSensorIso = effectiveResult.get(CaptureResult.SENSOR_SENSITIVITY)
                ?: result.get(CaptureResult.SENSOR_SENSITIVITY),
            postRawSensitivityBoost = postRawBoost,
        )
        val fNumber = extractApertureFNumber(effectiveChars, effectiveResult, logicalCharacteristics, result)
        val focalLengthMm = extractFocalLengthMm(effectiveChars, effectiveResult, logicalCharacteristics, result)
        val sensorDiagonalMm = extractSensorDiagonalMm(effectiveChars).let { diag ->
            if (diag > 0f) diag else extractSensorDiagonalMm(logicalCharacteristics)
        }

        val noiseProfilePairs = (
            effectiveResult.get(CaptureResult.SENSOR_NOISE_PROFILE)
                ?: result.get(CaptureResult.SENSOR_NOISE_PROFILE)
            )?.takeIf { it.isNotEmpty() }
            ?.let { pairs ->
                DoubleArray(pairs.size * 2) { idx ->
                    val p = pairs[idx / 2]
                    if (idx % 2 == 0) p.first else p.second
                }
            }

        val lensGeometry = extractLensGeometry(
            effectiveCharacteristics = effectiveChars,
            logicalCharacteristics = logicalCharacteristics,
            rawWidth = width,
            rawHeight = height,
            isMaxResolution = isMaxResolution,
        )
        val rawHotPixels = (
            effectiveResult.get(CaptureResult.STATISTICS_HOT_PIXEL_MAP)
                ?: result.get(CaptureResult.STATISTICS_HOT_PIXEL_MAP)
            )?.takeIf { it.isNotEmpty() }
            ?.let { pts ->
                val count = pts.size.coerceAtMost(RawDngCalibration.MAX_HOT_PIXEL_COUNT)
                IntArray(count * 2) { idx ->
                    val pt = pts[idx / 2]
                    if (idx % 2 == 0) pt.x else pt.y
                }
            }
        val colorCalibration = extractV3ColorCalibration(
            effectiveCharacteristics = effectiveChars,
            logicalCharacteristics = logicalCharacteristics,
            analogBalanceGains = analogBalance,
        )
        val fm1 = (
            effectiveChars.get(CameraCharacteristics.SENSOR_FORWARD_MATRIX1)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_FORWARD_MATRIX1)
            )?.let(::packSrationalTransformOrNull)
        val fm2 = (
            effectiveChars.get(CameraCharacteristics.SENSOR_FORWARD_MATRIX2)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_FORWARD_MATRIX2)
            )?.let(::packSrationalTransformOrNull)
        val asShotNeutral = (
            effectiveResult.get(CaptureResult.SENSOR_NEUTRAL_COLOR_POINT)
                ?: result.get(CaptureResult.SENSOR_NEUTRAL_COLOR_POINT)
            )?.let(::packNeutralRational)
        val calibIllum1 = effectiveChars.get(CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT1)
            ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT1)
            ?: UNSPECIFIED_ILLUMINANT_CODE
        val calibIllum2 = (
            effectiveChars.get(CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT2)
                ?: logicalCharacteristics.get(CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT2)
            )?.let { it.toInt() and CALIB_ILLUMINANT_BYTE_MASK } ?: UNSPECIFIED_ILLUMINANT_CODE

        val payload = buildV3Payload(
            rawPlaneBuffer = rawBuffer,
            width = width, height = height, rowStride = rowStride, imageFormat = imageFormat,
            outputPath = outputFile.absolutePath, make = make, model = model, uniqueCameraModel = uniqueModel,
            capturedAtEpochMs = capturedAtEpochMs, timeZone = timeZone,
            orientationExif = orientation.exifValue, cfaArrangement = cfaArrangement,
            blackLevels = blackLevels, blackLevelsAreRggb = isRggbOrder, cameraWhiteLevel = cameraWhiteLevel,
            colorCalibration = colorCalibration,
            fm1Srational = fm1, fm2Srational = fm2, asShotNeutralRational = asShotNeutral,
            calibIllum1 = calibIllum1, calibIllum2 = calibIllum2,
            lsmCols = lsmCols, lsmRows = lsmRows, lsmRggbGains = lsmGains,
            compressionMode = compressionMode.wireCode, exposureTimeNs = exposureTimeNs,
            sensitivityIso = sensitivity.effectiveIso, postRawSensitivityBoost = sensitivity.postRawSensitivityBoost,
            fNumber = fNumber, focalLengthMm = focalLengthMm, sensorDiagonalMm = sensorDiagonalMm,
            noiseProfilePairs = noiseProfilePairs, lensGeometry = lensGeometry, rawHotPixelXyPairs = rawHotPixels,
        )
        writePayloadToNativeV3(payload, nativeWriter)
    }

    /**
     * Builds the readout-tier [SensorLensCalibrationSource] for [sdkInt], gating 5-term pinhole
     * `CameraCharacteristics.LENS_DISTORTION` (`[kappa_1, kappa_2, kappa_3, kappa_4, kappa_5]`) to
     * API 28+ (`Build.VERSION_CODES.P`) and `MAXIMUM_RESOLUTION` arrays to API 31+
     * (`Build.VERSION_CODES.S`). Never falls back to deprecated `LENS_RADIAL_DISTORTION`, whose
     * 6-term `[kappa_0..kappa_5]` edge-normalized domain is incompatible with DNG `OpcodeList3`
     * `WarpRectilinear` focal-length (`m / f`) scaling.
     */
    internal fun buildCalibrationSourceForSdk(
        isMaxResolution: Boolean,
        sdkInt: Int,
        preCorrectionArray: SensorPixelRect?,
        activeArray: SensorPixelRect?,
        pixelArrayWidth: Int?,
        pixelArrayHeight: Int?,
        intrinsicCalibration: FloatArray?,
        lensDistortion: FloatArray?,
    ): SensorLensCalibrationSource? {
        if (isMaxResolution && sdkInt < Build.VERSION_CODES.S) {
            return null
        }
        return SensorLensCalibrationSource(
            preCorrectionArray = if (isMaxResolution || sdkInt >= Build.VERSION_CODES.M) {
                preCorrectionArray
            } else {
                null
            },
            activeArray = activeArray,
            pixelArrayWidth = pixelArrayWidth,
            pixelArrayHeight = pixelArrayHeight,
            intrinsicCalibration = intrinsicCalibration,
            lensDistortion = if (isMaxResolution || sdkInt >= Build.VERSION_CODES.P) {
                lensDistortion
            } else {
                null
            },
            legacyRadialDistortion = null,
        )
    }

    private fun readCalibrationSource(
        chars: CameraCharacteristics,
        isMaxResolution: Boolean,
    ): SensorLensCalibrationSource? {
        val sdkInt = Build.VERSION.SDK_INT
        if (isMaxResolution) {
            if (sdkInt < Build.VERSION_CODES.S) {
                return null
            }
            val pixelSize = chars.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE_MAXIMUM_RESOLUTION)
            return buildCalibrationSourceForSdk(
                isMaxResolution = true,
                sdkInt = sdkInt,
                preCorrectionArray = chars.get(
                    CameraCharacteristics.SENSOR_INFO_PRE_CORRECTION_ACTIVE_ARRAY_SIZE_MAXIMUM_RESOLUTION,
                )?.let(SensorPixelRect::fromAndroidRect),
                activeArray = chars.get(
                    CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE_MAXIMUM_RESOLUTION,
                )?.let(SensorPixelRect::fromAndroidRect),
                pixelArrayWidth = pixelSize?.width,
                pixelArrayHeight = pixelSize?.height,
                intrinsicCalibration = chars.get(CameraCharacteristics.LENS_INTRINSIC_CALIBRATION_MAXIMUM_RESOLUTION),
                lensDistortion = chars.get(CameraCharacteristics.LENS_DISTORTION_MAXIMUM_RESOLUTION),
            )
        }
        val pixelSize = chars.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE)
        val preCorrection = if (sdkInt >= Build.VERSION_CODES.M) {
            chars.get(CameraCharacteristics.SENSOR_INFO_PRE_CORRECTION_ACTIVE_ARRAY_SIZE)
                ?.let(SensorPixelRect::fromAndroidRect)
        } else {
            null
        }
        val distortion = if (sdkInt >= Build.VERSION_CODES.P) {
            chars.get(CameraCharacteristics.LENS_DISTORTION)
        } else {
            null
        }
        return buildCalibrationSourceForSdk(
            isMaxResolution = false,
            sdkInt = sdkInt,
            preCorrectionArray = preCorrection,
            activeArray = chars.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE)
                ?.let(SensorPixelRect::fromAndroidRect),
            pixelArrayWidth = pixelSize?.width,
            pixelArrayHeight = pixelSize?.height,
            intrinsicCalibration = chars.get(CameraCharacteristics.LENS_INTRINSIC_CALIBRATION),
            lensDistortion = distortion,
        )
    }

    private fun extractLensGeometry(
        effectiveCharacteristics: CameraCharacteristics,
        logicalCharacteristics: CameraCharacteristics,
        rawWidth: Int,
        rawHeight: Int,
        isMaxResolution: Boolean,
    ): ResolvedDngLensGeometry {
        val primary = readCalibrationSource(effectiveCharacteristics, isMaxResolution)
            ?: return ResolvedDngLensGeometry(
                lensIntrinsics = null,
                lensDistortion = null,
                normalizedPreCorrectionCenterX = null,
                normalizedPreCorrectionCenterY = null,
                normalizedRawCenterX = null,
                normalizedRawCenterY = null,
                defaultCrop = null,
                rawOriginInSensorX = 0,
                rawOriginInSensorY = 0,
            )
        val logicalFallback = if (logicalCharacteristics !== effectiveCharacteristics) {
            readCalibrationSource(logicalCharacteristics, isMaxResolution)
        } else {
            null
        }
        return resolveLensAndCropGeometry(
            rawWidth = rawWidth,
            rawHeight = rawHeight,
            isMaxResolution = isMaxResolution,
            primary = primary,
            logicalFallback = logicalFallback,
        )
    }

    internal fun extractApertureFNumber(
        characteristics: CameraCharacteristics,
        result: CaptureResult,
        fallbackCharacteristics: CameraCharacteristics = characteristics,
        fallbackResult: CaptureResult = result,
    ): Float {
        val reported = result.get(CaptureResult.LENS_APERTURE)
            ?.takeIf { it.isFinite() && it > 0f }
            ?: if (result !== fallbackResult) {
                fallbackResult.get(CaptureResult.LENS_APERTURE)?.takeIf { it.isFinite() && it > 0f }
            } else {
                null
            }
        val available = characteristics.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES)
            ?: fallbackCharacteristics.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES)
        return resolveApertureFNumber(reported, available)
    }

    private fun extractFocalLengthMm(
        characteristics: CameraCharacteristics,
        result: CaptureResult,
        fallbackCharacteristics: CameraCharacteristics = characteristics,
        fallbackResult: CaptureResult = result,
    ): Float {
        val reported = result.get(CaptureResult.LENS_FOCAL_LENGTH)
            ?.takeIf { it.isFinite() && it > 0f }
            ?: (if (result !== fallbackResult) {
                fallbackResult.get(CaptureResult.LENS_FOCAL_LENGTH)?.takeIf { it.isFinite() && it > 0f }
            } else {
                null
            })
            ?: characteristics.get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)?.firstOrNull()
            ?: fallbackCharacteristics.get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)?.firstOrNull()
            ?: 0f
        return if (reported.isFinite() && reported > 0f) reported else 0f
    }

    private fun extractSensorDiagonalMm(characteristics: CameraCharacteristics): Float {
        val physicalSize = characteristics.get(CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE) ?: return 0f
        val widthMm = physicalSize.width.toDouble()
        val heightMm = physicalSize.height.toDouble()
        if (!widthMm.isFinite() || !heightMm.isFinite() || widthMm <= 0.0 || heightMm <= 0.0) {
            return 0f
        }
        val diagonal = hypot(widthMm, heightMm).toFloat()
        return if (diagonal.isFinite() && diagonal > 0f) diagonal else 0f
    }

    private fun unpackBlackLevelPattern(pattern: BlackLevelPattern?): FloatArray? =
        pattern?.let {
            floatArrayOf(
                it.getOffsetForIndex(0, 0).toFloat(),
                it.getOffsetForIndex(1, 0).toFloat(),
                it.getOffsetForIndex(0, 1).toFloat(),
                it.getOffsetForIndex(1, 1).toFloat(),
            )
        }

    private fun extractBlackLevels(
        characteristics: CameraCharacteristics,
        result: CaptureResult,
        fallbackCharacteristics: CameraCharacteristics = characteristics,
        fallbackResult: CaptureResult = result,
    ): Pair<FloatArray, Boolean> = RawDngCalibration.resolveBlackLevels(
        primaryDynamicRggb = result.get(CaptureResult.SENSOR_DYNAMIC_BLACK_LEVEL),
        fallbackDynamicRggb = if (fallbackResult !== result) {
            fallbackResult.get(CaptureResult.SENSOR_DYNAMIC_BLACK_LEVEL)
        } else {
            null
        },
        primaryStaticCfa = unpackBlackLevelPattern(
            characteristics.get(CameraCharacteristics.SENSOR_BLACK_LEVEL_PATTERN),
        ),
        logicalStaticCfa = if (fallbackCharacteristics !== characteristics) {
            unpackBlackLevelPattern(
                fallbackCharacteristics.get(CameraCharacteristics.SENSOR_BLACK_LEVEL_PATTERN),
            )
        } else {
            null
        },
    )

    private fun packSrationalTransformOrNull(transform: ColorSpaceTransform): IntArray? {
        val packed = IntArray(RawDngCalibration.SRATIONAL_MATRIX_INT_COUNT)
        var out = 0
        for (row in 0 until RawDngCalibration.MATRIX_DIM) {
            for (col in 0 until RawDngCalibration.MATRIX_DIM) {
                val r = transform.getElement(col, row) ?: return null
                if (r.denominator == 0) {
                    return null
                }
                packed[out++] = r.numerator
                packed[out++] = r.denominator
            }
        }
        return packed
    }

    private fun packNeutralRational(neutral: Array<Rational>): IntArray? {
        if (neutral.size < NEUTRAL_CHANNEL_COUNT) return null
        val packed = IntArray(NEUTRAL_CHANNEL_COUNT * 2)
        for (i in 0 until NEUTRAL_CHANNEL_COUNT) {
            val r = neutral[i]
            if (r.denominator == 0) {
                return null
            }
            packed[i * 2] = r.numerator.coerceAtLeast(0)
            packed[i * 2 + 1] = r.denominator.coerceAtLeast(1)
        }
        return packed
    }
}
