package co.dmnk.filmic

/** Active-array crop rectangle expressed in captured RAW buffer pixel coordinates (`DefaultCropOrigin`/`Size`). */
internal data class DngDefaultCrop(
    val originX: Int,
    val originY: Int,
    val width: Int,
    val height: Int,
)

/** Sensor calibration snapshot for one readout tier (`STANDARD` or API 31+ `MAXIMUM_RESOLUTION`). */
internal data class SensorLensCalibrationSource(
    val preCorrectionArray: SensorPixelRect?,
    val activeArray: SensorPixelRect?,
    val pixelArrayWidth: Int? = null,
    val pixelArrayHeight: Int? = null,
    val intrinsicCalibration: FloatArray? = null,
    val lensDistortion: FloatArray? = null,
    val legacyRadialDistortion: FloatArray? = null,
)

/** Resolved DNG 1.4/1.7 lens geometry, normalized principal point, buffer origin, and `DefaultCrop`. */
internal data class ResolvedDngLensGeometry(
    val lensIntrinsics: FloatArray?,
    val lensDistortion: FloatArray?,
    val normalizedPreCorrectionCenterX: Double?,
    val normalizedPreCorrectionCenterY: Double?,
    val normalizedRawCenterX: Double?,
    val normalizedRawCenterY: Double?,
    val defaultCrop: DngDefaultCrop?,
    val rawOriginInSensorX: Int,
    val rawOriginInSensorY: Int,
)

/**
 * Thin Android Camera2 adapter delegating 100% of DNG 1.4/1.7 readout-tier geometry,
 * `DefaultCrop`, distortion normalization, black-level precedence, hot-pixel remapping, and
 * `3×3` `SRATIONAL` matrix composition to Rust (`dng-io::calibration::sensor_geometry`).
 */
internal object RawDngCalibration {
    const val INTRINSIC_ELEMENT_COUNT = 5
    const val LENS_DISTORTION_ELEMENT_COUNT = 5
    const val LEGACY_RADIAL_DISTORTION_ELEMENT_COUNT = 6
    const val BLACK_LEVEL_CHANNEL_COUNT = 4
    const val MATRIX_DIM = 3
    const val MATRIX_ELEMENT_COUNT = MATRIX_DIM * MATRIX_DIM
    const val SRATIONAL_MATRIX_INT_COUNT = MATRIX_ELEMENT_COUNT * 2
    const val SRATIONAL_SCALE = 10_000L
    const val DEFAULT_FALLBACK_BLACK_LEVEL = 64f
    const val MAX_HOT_PIXEL_COUNT = 65_536

    private const val GEOM_HAS_INTRINSICS_IDX = 0
    private const val GEOM_INTRINSICS_BASE_IDX = 1
    private const val GEOM_HAS_DISTORTION_IDX = 6
    private const val GEOM_DISTORTION_BASE_IDX = 7
    private const val GEOM_HAS_NORM_CENTERS_IDX = 12
    private const val GEOM_NORM_PRE_X_IDX = 13
    private const val GEOM_NORM_PRE_Y_IDX = 14
    private const val GEOM_NORM_RAW_X_IDX = 15
    private const val GEOM_NORM_RAW_Y_IDX = 16
    private const val GEOM_HAS_CROP_IDX = 17
    private const val GEOM_CROP_X_IDX = 18
    private const val GEOM_CROP_Y_IDX = 19
    private const val GEOM_CROP_W_IDX = 20
    private const val GEOM_CROP_H_IDX = 21
    private const val GEOM_ORIGIN_X_IDX = 22
    private const val GEOM_ORIGIN_Y_IDX = 23
    private const val PRESENT_THRESHOLD = 0.5

    private fun SensorPixelRect?.toIntArrayOrNull(): IntArray? =
        this?.let { intArrayOf(it.left, it.top, it.right, it.bottom) }

    fun resolveLensGeometry(
        rawWidth: Int,
        rawHeight: Int,
        isMaxResolution: Boolean,
        primary: SensorLensCalibrationSource,
        logicalFallback: SensorLensCalibrationSource? = null,
    ): ResolvedDngLensGeometry {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val packed = FilmicNativePreviewBridge.resolveSensorLensGeometryNative(
            rawWidth = rawWidth,
            rawHeight = rawHeight,
            isMaxResolution = isMaxResolution,
            pPre = primary.preCorrectionArray.toIntArrayOrNull(),
            pActive = primary.activeArray.toIntArrayOrNull(),
            pPxW = primary.pixelArrayWidth ?: 0,
            pPxH = primary.pixelArrayHeight ?: 0,
            pIntr = primary.intrinsicCalibration,
            pDist = primary.lensDistortion,
            pLegacy = primary.legacyRadialDistortion,
            hasLogical = logicalFallback != null,
            lPre = logicalFallback?.preCorrectionArray.toIntArrayOrNull(),
            lActive = logicalFallback?.activeArray.toIntArrayOrNull(),
            lPxW = logicalFallback?.pixelArrayWidth ?: 0,
            lPxH = logicalFallback?.pixelArrayHeight ?: 0,
            lIntr = logicalFallback?.intrinsicCalibration,
            lDist = logicalFallback?.lensDistortion,
            lLegacy = logicalFallback?.legacyRadialDistortion,
        )
        val hasIntr = packed[GEOM_HAS_INTRINSICS_IDX] > PRESENT_THRESHOLD
        val hasDist = packed[GEOM_HAS_DISTORTION_IDX] > PRESENT_THRESHOLD
        val hasNorm = packed[GEOM_HAS_NORM_CENTERS_IDX] > PRESENT_THRESHOLD
        val hasCrop = packed[GEOM_HAS_CROP_IDX] > PRESENT_THRESHOLD
        return ResolvedDngLensGeometry(
            lensIntrinsics = if (hasIntr) {
                FloatArray(INTRINSIC_ELEMENT_COUNT) { packed[GEOM_INTRINSICS_BASE_IDX + it].toFloat() }
            } else {
                null
            },
            lensDistortion = if (hasDist) {
                FloatArray(LENS_DISTORTION_ELEMENT_COUNT) { packed[GEOM_DISTORTION_BASE_IDX + it].toFloat() }
            } else {
                null
            },
            normalizedPreCorrectionCenterX = if (hasNorm) packed[GEOM_NORM_PRE_X_IDX] else null,
            normalizedPreCorrectionCenterY = if (hasNorm) packed[GEOM_NORM_PRE_Y_IDX] else null,
            normalizedRawCenterX = if (hasNorm) packed[GEOM_NORM_RAW_X_IDX] else null,
            normalizedRawCenterY = if (hasNorm) packed[GEOM_NORM_RAW_Y_IDX] else null,
            defaultCrop = if (hasCrop) {
                DngDefaultCrop(
                    originX = packed[GEOM_CROP_X_IDX].toInt(),
                    originY = packed[GEOM_CROP_Y_IDX].toInt(),
                    width = packed[GEOM_CROP_W_IDX].toInt(),
                    height = packed[GEOM_CROP_H_IDX].toInt(),
                )
            } else {
                null
            },
            rawOriginInSensorX = packed[GEOM_ORIGIN_X_IDX].toInt(),
            rawOriginInSensorY = packed[GEOM_ORIGIN_Y_IDX].toInt(),
        )
    }

    fun resolveBlackLevels(
        primaryDynamicRggb: FloatArray?,
        fallbackDynamicRggb: FloatArray?,
        primaryStaticCfa: FloatArray?,
        logicalStaticCfa: FloatArray?,
    ): Pair<FloatArray, Boolean> {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val packed = FilmicNativePreviewBridge.resolveSensorBlackLevelsNative(
            primaryDynamicRggb,
            fallbackDynamicRggb,
            primaryStaticCfa,
            logicalStaticCfa,
        )
        return FloatArray(BLACK_LEVEL_CHANNEL_COUNT) { packed[it] } to (packed[BLACK_LEVEL_CHANNEL_COUNT] > PRESENT_THRESHOLD.toFloat())
    }

    /** Validates and returns a strictly 2x2 Bayer mosaic CFA arrangement, rejecting MONO/NIR/RGB. */
    fun resolveBayerCfaArrangement(primaryCfa: Int?, fallbackCfa: Int?): Int {
        val candidate = primaryCfa ?: fallbackCfa
            ?: throw IllegalArgumentException("Camera omits mandatory SENSOR_INFO_COLOR_FILTER_ARRANGEMENT for RAW")
        require(CfaArrangement.isBayerMosaic(candidate)) {
            val label = CfaArrangement.fromCamera2(candidate)?.name ?: "UNKNOWN($candidate)"
            "Non-Bayer CFA arrangement $label ($candidate) cannot be encoded as Bayer sensor DNG"
        }
        return candidate
    }

    fun mapHotPixelsToRawBuffer(
        sensorXyPairs: IntArray?,
        rawWidth: Int,
        rawHeight: Int,
        rawOriginInSensorX: Int,
        rawOriginInSensorY: Int,
    ): IntArray? {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.mapHotPixelsToRawBufferNative(
            sensorXyPairs, rawWidth, rawHeight, rawOriginInSensorX, rawOriginInSensorY,
        )
    }

    fun composeCalibrationAndColorMatrixSrational(
        calibrationSrational: IntArray?,
        colorMatrixSrational: IntArray?,
    ): IntArray? {
        if (colorMatrixSrational == null) {
            return null
        }
        FilmicNativePreviewBridge.requireNativeAvailable()
        val result = FilmicNativePreviewBridge.composeCalibrationAndColorMatrixSrationalNative(
            calibrationSrational, colorMatrixSrational,
        ) ?: return null
        return if (result.contentEquals(colorMatrixSrational)) colorMatrixSrational else result
    }
}
