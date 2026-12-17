package co.dmnk.filmic

/** Upright encoder frame size in pixels. */
data class EncodeSize(val width: Int, val height: Int)

/**
 * How a sensor-native camera frame is staged into the upright video encoder buffer: clockwise
 * rotation applied to the sensor image, then an optional horizontal (selfie) mirror.
 */
data class VideoStageTransform(val rotationDegrees: Int, val mirrorHorizontal: Boolean)

/**
 * Thin orientation and sizing adapter delegating transform, encoder rounding, and HD preview YUV
 * selection rules to Rust (`yuv-log::media_utils`).
 */
object VideoFrameGeometry {
    const val FULL_TURN_DEGREES = 360
    const val QUARTER_TURN_DEGREES = 90
    const val THREE_QUARTER_TURN_DEGREES = 270

    /** Rotation hint written into every recorded/developed MP4: pixels are already upright. */
    const val UPRIGHT_ROTATION_HINT_DEGREES = 0

    private const val HALF_QUARTER_TURN_DEGREES = QUARTER_TURN_DEGREES / 2
    private const val DEFAULT_PREVIEW_ASPECT_TOLERANCE = 0.05

    /** Normalizes any angle into `[0, 360)`. */
    fun normalizeDegrees(degrees: Int): Int =
        ((degrees % FULL_TURN_DEGREES) + FULL_TURN_DEGREES) % FULL_TURN_DEGREES

    /** Snaps an arbitrary angle to the nearest quarter turn (`0`, `90`, `180`, `270`). */
    fun snapToQuarterTurn(degrees: Int): Int {
        val normalized = normalizeDegrees(degrees)
        return normalizeDegrees(((normalized + HALF_QUARTER_TURN_DEGREES) / QUARTER_TURN_DEGREES) * QUARTER_TURN_DEGREES)
    }

    /** `true` when the device is held sideways ([deviceOrientationDegrees] `90` or `270`). */
    fun isLandscape(deviceOrientationDegrees: Int): Boolean {
        val snapped = snapToQuarterTurn(deviceOrientationDegrees)
        return snapped == QUARTER_TURN_DEGREES || snapped == THREE_QUARTER_TURN_DEGREES
    }

    fun stageTransform(
        sensorOrientationDegrees: Int,
        facing: LensFacingWire,
        deviceOrientationDegrees: Int,
    ): VideoStageTransform {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val pair = FilmicNativePreviewBridge.computeVideoStageTransformNative(
            sensorOrientationDegrees,
            facing == LensFacingWire.FRONT,
            deviceOrientationDegrees,
        )
        return VideoStageTransform(rotationDegrees = pair[0], mirrorHorizontal = pair[1] != 0)
    }

    /**
     * Upright encoder dimensions matching the sensor's staged rotation (`0°`/`180°` keeps
     * landscape `long x short`; `90°`/`270°` transposes to portrait `short x long`).
     */
    fun uprightRecordingSize(
        requestedWidth: Int,
        requestedHeight: Int,
        sensorOrientationDegrees: Int,
        deviceOrientationDegrees: Int,
        isFrontCamera: Boolean = false,
    ): EncodeSize {
        val longSide = maxOf(requestedWidth, requestedHeight)
        val shortSide = minOf(requestedWidth, requestedHeight)
        val facing = if (isFrontCamera) LensFacingWire.FRONT else LensFacingWire.BACK
        val rotationDegrees = stageTransform(
            sensorOrientationDegrees = sensorOrientationDegrees,
            facing = facing,
            deviceOrientationDegrees = deviceOrientationDegrees,
        ).rotationDegrees
        return if (HardwareCameraPluginRules.isQuarterTurnRotated(rotationDegrees)) {
            EncodeSize(shortSide, longSide)
        } else {
            EncodeSize(longSide, shortSide)
        }
    }

    fun uprightRecordingSize(
        requestedWidth: Int,
        requestedHeight: Int,
        sensorOrientationDegrees: Int,
        facing: LensFacingWire,
        deviceOrientationDegrees: Int,
    ): EncodeSize = uprightRecordingSize(
        requestedWidth = requestedWidth,
        requestedHeight = requestedHeight,
        sensorOrientationDegrees = sensorOrientationDegrees,
        deviceOrientationDegrees = deviceOrientationDegrees,
        isFrontCamera = facing == LensFacingWire.FRONT,
    )

    fun fitEncodeDimensions(
        width: Int,
        height: Int,
        maxLongSide: Int,
        maxShortSide: Int,
        minDimension: Int,
    ): EncodeSize {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val pair = FilmicNativePreviewBridge.fitEvenEncodeDimensionsNative(
            width, height, maxLongSide, maxShortSide, minDimension,
        )
        return EncodeSize(pair[0], pair[1])
    }

    fun selectPreviewYuvSize(
        availableSizes: List<EncodeSize>,
        targetWidth: Int,
        targetHeight: Int,
        negativeWidth: Int,
        negativeHeight: Int,
        aspectTolerance: Double = DEFAULT_PREVIEW_ASPECT_TOLERANCE,
    ): EncodeSize? {
        if (availableSizes.isEmpty()) return null
        FilmicNativePreviewBridge.requireNativeAvailable()
        val flatWh = IntArray(availableSizes.size * 2)
        for (i in availableSizes.indices) {
            flatWh[i * 2] = availableSizes[i].width
            flatWh[i * 2 + 1] = availableSizes[i].height
        }
        val pair = FilmicNativePreviewBridge.selectPreviewYuvSizeNative(
            flatWh, targetWidth, targetHeight, negativeWidth, negativeHeight, aspectTolerance,
        ) ?: return null
        return EncodeSize(pair[0], pair[1])
    }
}
