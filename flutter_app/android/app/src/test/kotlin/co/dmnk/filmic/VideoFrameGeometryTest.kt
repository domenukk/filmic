package co.dmnk.filmic

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Orientation math per sensor orientation × facing × device orientation.
 *
 * Besides the expected rotation table, every combination is verified physically: the world "up"
 * direction is traced from the scene through the device rotation and the camera mount into the
 * sensor image, then through the staged transform (clockwise rotation, then optional mirror —
 * the Rust `YuvToRgbParams` contract) and must point up in the recorded frame.
 */
class VideoFrameGeometryTest {
    private val sensorOrientations = listOf(0, 90, 180, 270)
    private val deviceOrientations = listOf(0, 90, 180, 270)

    /** Image-space vector (x right, y down). */
    private data class Vec(val x: Int, val y: Int)

    private val up = Vec(0, -1)

    /** Rotates an image-space direction clockwise (as seen on screen) by quarter turns. */
    private fun rotateCw(v: Vec, degrees: Int): Vec {
        var r = v
        repeat(VideoFrameGeometry.normalizeDegrees(degrees) / VideoFrameGeometry.QUARTER_TURN_DEGREES) {
            r = Vec(-r.y, r.x)
        }
        return r
    }

    private fun rotateCcw(v: Vec, degrees: Int): Vec = rotateCw(v, -degrees)

    private fun mirrorX(v: Vec): Vec = Vec(-v.x, v.y)

    /** World-up direction inside the raw sensor image. */
    private fun worldUpInSensor(sensor: Int, facing: LensFacingWire, device: Int): Vec {
        // Device turned `device`° clockwise: world up appears rotated counter-clockwise on screen.
        val upOnScreen = rotateCcw(up, device)
        // The front camera looks back at the user, so screen left/right appear swapped.
        val upInUprightImage = if (facing == LensFacingWire.FRONT) mirrorX(upOnScreen) else upOnScreen
        // Sensor orientation = clockwise rotation that makes the sensor image upright.
        return rotateCcw(upInUprightImage, sensor)
    }

    @Test
    fun stagedFrameIsUprightForEverySensorFacingAndDeviceOrientation() {
        for (facing in listOf(LensFacingWire.BACK, LensFacingWire.FRONT)) {
            for (sensor in sensorOrientations) {
                for (device in deviceOrientations) {
                    val transform = VideoFrameGeometry.stageTransform(sensor, facing, device)
                    val rotated = rotateCw(worldUpInSensor(sensor, facing, device), transform.rotationDegrees)
                    val staged = if (transform.mirrorHorizontal) mirrorX(rotated) else rotated
                    assertEquals("facing=$facing sensor=$sensor device=$device", up, staged)
                }
            }
        }
    }

    @Test
    fun rotationTableMatchesCamera2JpegOrientationRule() {
        // Back: sensor + device; front (mirrored selfie): sensor - device.
        assertEquals(VideoStageTransform(90, false), VideoFrameGeometry.stageTransform(90, LensFacingWire.BACK, 0))
        assertEquals(VideoStageTransform(180, false), VideoFrameGeometry.stageTransform(90, LensFacingWire.BACK, 90))
        assertEquals(VideoStageTransform(270, false), VideoFrameGeometry.stageTransform(90, LensFacingWire.BACK, 180))
        assertEquals(VideoStageTransform(0, false), VideoFrameGeometry.stageTransform(90, LensFacingWire.BACK, 270))
        assertEquals(VideoStageTransform(270, true), VideoFrameGeometry.stageTransform(270, LensFacingWire.FRONT, 0))
        assertEquals(VideoStageTransform(180, true), VideoFrameGeometry.stageTransform(270, LensFacingWire.FRONT, 90))
        assertEquals(VideoStageTransform(90, true), VideoFrameGeometry.stageTransform(270, LensFacingWire.FRONT, 180))
        assertEquals(VideoStageTransform(0, true), VideoFrameGeometry.stageTransform(270, LensFacingWire.FRONT, 270))
    }

    @Test
    fun stagedFrameShapeMatchesUprightRecordingSize() {
        // A landscape sensor (4:3) rotated by the staged rotation must land on the orientation
        // of the upright recording size across every sensor mount (0°, 90°, 180°, 270°), so the
        // Rust center-crop never squeezes or rotates the picture on foldable 0° inner sensors.
        for (facing in listOf(LensFacingWire.BACK, LensFacingWire.FRONT)) {
            for (sensor in sensorOrientations) {
                for (device in deviceOrientations) {
                    val rotation = VideoFrameGeometry.stageTransform(sensor, facing, device).rotationDegrees
                    val transposed = HardwareCameraPluginRules.isQuarterTurnRotated(rotation)
                    val stagedIsPortrait = transposed // sensor is landscape
                    val size = VideoFrameGeometry.uprightRecordingSize(
                        requestedWidth = FHD_LONG_SIDE,
                        requestedHeight = FHD_SHORT_SIDE,
                        sensorOrientationDegrees = sensor,
                        facing = facing,
                        deviceOrientationDegrees = device,
                    )
                    assertEquals("facing=$facing sensor=$sensor device=$device", size.height > size.width, stagedIsPortrait)
                    val boolOverload = VideoFrameGeometry.uprightRecordingSize(
                        requestedWidth = FHD_LONG_SIDE,
                        requestedHeight = FHD_SHORT_SIDE,
                        sensorOrientationDegrees = sensor,
                        deviceOrientationDegrees = device,
                        isFrontCamera = facing == LensFacingWire.FRONT,
                    )
                    assertEquals("overload parity facing=$facing sensor=$sensor device=$device", size, boolOverload)
                }
            }
        }
    }

    @Test
    fun snapsAndNormalizesArbitraryAngles() {
        assertEquals(ANGLE_0, VideoFrameGeometry.snapToQuarterTurn(NEG_TEN_DEG))
        assertEquals(ANGLE_90, VideoFrameGeometry.snapToQuarterTurn(HUNDRED_DEG))
        assertEquals(ANGLE_270, VideoFrameGeometry.snapToQuarterTurn(-ANGLE_90))
        assertEquals(ANGLE_0, VideoFrameGeometry.snapToQuarterTurn(NEAR_FULL_TURN_DEG))
        assertEquals(ANGLE_180, VideoFrameGeometry.normalizeDegrees(-ANGLE_180))
        assertTrue(VideoFrameGeometry.isLandscape(ANGLE_90))
        assertTrue(VideoFrameGeometry.isLandscape(-ANGLE_90))
        assertFalse(VideoFrameGeometry.isLandscape(ANGLE_180))
    }

    @Test
    fun uprightRecordingSizeFollowsSensorAndDeviceOrientationIncludingFoldableZeroDegreeSensor() {
        // Standard 90° rear & 270° outer-front sensors: portrait at device 0°/180°, landscape at 90°/270°.
        assertEquals(
            EncodeSize(FHD_SHORT_SIDE, FHD_LONG_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_90, ANGLE_0, false),
        )
        assertEquals(
            EncodeSize(FHD_SHORT_SIDE, FHD_LONG_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_SHORT_SIDE, FHD_LONG_SIDE, ANGLE_270, ANGLE_180, true),
        )
        assertEquals(
            EncodeSize(FHD_LONG_SIDE, FHD_SHORT_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_SHORT_SIDE, FHD_LONG_SIDE, ANGLE_90, ANGLE_90, false),
        )
        assertEquals(
            EncodeSize(FHD_LONG_SIDE, FHD_SHORT_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_270, ANGLE_270, true),
        )

        // Foldable 0° inner-front sensor (e.g. cameraId=6): 0° rotation at device 0°/180° stays landscape,
        // while 90°/270° transposes to portrait — matching stageTransform and HLG10 Surface recording.
        assertEquals(
            EncodeSize(FHD_LONG_SIDE, FHD_SHORT_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_0, ANGLE_0, true),
        )
        assertEquals(
            EncodeSize(FHD_LONG_SIDE, FHD_SHORT_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_SHORT_SIDE, FHD_LONG_SIDE, ANGLE_0, ANGLE_180, true),
        )
        assertEquals(
            EncodeSize(FHD_SHORT_SIDE, FHD_LONG_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_0, ANGLE_90, true),
        )
        assertEquals(
            EncodeSize(FHD_SHORT_SIDE, FHD_LONG_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_0, ANGLE_270, true),
        )

        // 180° mounted sensor: landscape at device 0°/180°, portrait at device 90°/270°.
        assertEquals(
            EncodeSize(FHD_LONG_SIDE, FHD_SHORT_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_180, ANGLE_0, false),
        )
        assertEquals(
            EncodeSize(FHD_SHORT_SIDE, FHD_LONG_SIDE),
            VideoFrameGeometry.uprightRecordingSize(FHD_LONG_SIDE, FHD_SHORT_SIDE, ANGLE_180, ANGLE_90, false),
        )
    }

    @Test
    fun resolveStillTiffOrientationHandlesFoldablePostureSwitchEvenWhenDisplayRotationIsZero() {
        // Foldable posture switch at displayRotation = 0°:
        // outer front (270°) -> ROTATE_270; inner front (0°) -> NORMAL, never stale 270°.
        assertEquals(
            TiffOrientation.ROTATE_270,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_270,
                lensFacing = LensFacingWire.FRONT,
                deviceOrientationDegrees = ANGLE_0,
                displayRotationDegrees = ANGLE_0,
            ),
        )
        assertEquals(
            TiffOrientation.NORMAL,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_0,
                lensFacing = LensFacingWire.FRONT,
                deviceOrientationDegrees = ANGLE_0,
                displayRotationDegrees = ANGLE_0,
            ),
        )
        // Sideways handheld shot on portrait-locked screen (displayRotation = 0°, device = 90° CW):
        assertEquals(
            TiffOrientation.ROTATE_270,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_0,
                lensFacing = LensFacingWire.FRONT,
                deviceOrientationDegrees = ANGLE_90,
                displayRotationDegrees = ANGLE_0,
            ),
        )
        assertEquals(
            TiffOrientation.ROTATE_180,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_90,
                lensFacing = LensFacingWire.BACK,
                deviceOrientationDegrees = ANGLE_90,
                displayRotationDegrees = ANGLE_0,
            ),
        )
        // Rotated Activity display (displayRotation != 0°) overrides gravity orientation:
        assertEquals(
            TiffOrientation.ROTATE_90,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_0,
                lensFacing = LensFacingWire.FRONT,
                deviceOrientationDegrees = ANGLE_0,
                displayRotationDegrees = ANGLE_90,
            ),
        )
        assertEquals(
            TiffOrientation.NORMAL,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_90,
                lensFacing = LensFacingWire.BACK,
                deviceOrientationDegrees = ANGLE_180,
                displayRotationDegrees = ANGLE_90,
            ),
        )
        // External camera never rotates with device/display; uses its own sensor mount only.
        assertEquals(
            TiffOrientation.NORMAL,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_0,
                lensFacing = LensFacingWire.EXTERNAL,
                deviceOrientationDegrees = ANGLE_90,
                displayRotationDegrees = ANGLE_90,
            ),
        )
        assertEquals(
            TiffOrientation.ROTATE_90,
            HardwareCameraPluginRules.resolveStillTiffOrientation(
                sensorOrientationDegrees = ANGLE_90,
                lensFacing = LensFacingWire.EXTERNAL,
                deviceOrientationDegrees = ANGLE_270,
                displayRotationDegrees = ANGLE_0,
            ),
        )
    }

    @Test
    fun fitEncodeDimensionsScalesDownPreservingAspectAndEvenSides() {
        val maxLong = 3840
        val maxShort = 2160
        val min = 64
        assertEquals(EncodeSize(1080, 1920), VideoFrameGeometry.fitEncodeDimensions(1080, 1920, maxLong, maxShort, min))
        assertEquals(EncodeSize(3840, 2160), VideoFrameGeometry.fitEncodeDimensions(7680, 4320, maxLong, maxShort, min))
        assertEquals(EncodeSize(2160, 3840), VideoFrameGeometry.fitEncodeDimensions(4320, 7680, maxLong, maxShort, min))
        assertEquals(EncodeSize(1280, 720), VideoFrameGeometry.fitEncodeDimensions(1281, 721, maxLong, maxShort, min))
        assertEquals(EncodeSize(64, 64), VideoFrameGeometry.fitEncodeDimensions(1, 1, maxLong, maxShort, min))
        val scaled = VideoFrameGeometry.fitEncodeDimensions(5000, 3000, maxLong, maxShort, min)
        assertEquals(0, scaled.width % 2)
        assertEquals(0, scaled.height % 2)
        assertTrue(scaled.width <= maxLong && scaled.height <= maxShort)
        assertEquals(5000.0 / 3000.0, scaled.width.toDouble() / scaled.height.toDouble(), 0.01)
    }

    @Test
    fun selectPreviewYuvSizeBoundsBeforeAspectMatchSoFrontSensorAvoidsFullResStream() {
        val frontCameraSizes = listOf(
            EncodeSize(3840, 2736), // 80:57 (1.4035) full-sensor size on Pixel 9 Pro front camera
            EncodeSize(1920, 1440), // 4:3 (1.3333)
            EncodeSize(1920, 1080), // 16:9 (1.7778)
            EncodeSize(1440, 1080), // 4:3
            EncodeSize(1280, 960),  // 4:3
        )
        val chosenFront = VideoFrameGeometry.selectPreviewYuvSize(
            availableSizes = frontCameraSizes,
            targetWidth = 1920,
            targetHeight = 1440,
            negativeWidth = 3840,
            negativeHeight = 2736,
        )
        assertEquals(EncodeSize(1920, 1440), chosenFront)

        val backCameraSizes = listOf(
            EncodeSize(4080, 3072),
            EncodeSize(3840, 2160),
            EncodeSize(1920, 1440),
            EncodeSize(1920, 1080),
            EncodeSize(1440, 1080),
        )
        val chosenBack = VideoFrameGeometry.selectPreviewYuvSize(
            availableSizes = backCameraSizes,
            targetWidth = 1920,
            targetHeight = 1440,
            negativeWidth = 4080,
            negativeHeight = 3072,
        )
        assertEquals(EncodeSize(1920, 1440), chosenBack)

        // Non-4:3 telephoto sensor (e.g. 3976x2736 = 1.453:1) where 720x480 (1.5:1)
        // happens to fall within aspect tolerance must still pick HD 1920x1440 rather
        // than degrading live preview to blurry 480p SD.
        val teleSizesWithSd = listOf(
            EncodeSize(3976, 2736),
            EncodeSize(1920, 1440),
            EncodeSize(1920, 1080),
            EncodeSize(1440, 1080),
            EncodeSize(1280, 960),
            EncodeSize(720, 480),
            EncodeSize(640, 480),
        )
        val chosenTele = VideoFrameGeometry.selectPreviewYuvSize(
            availableSizes = teleSizesWithSd,
            targetWidth = 1920,
            targetHeight = 1440,
            negativeWidth = 3976,
            negativeHeight = 2736,
        )
        assertEquals(EncodeSize(1920, 1440), chosenTele)
    }

    @Test
    fun resolveEffectiveVideoOrientationDegreesMatchesDisplayWhenRotatedAndGravityWhenPortraitLocked() {
        // Portrait-locked phone screen (`display == 0`): preserve gravity-derived CW device angle.
        assertEquals(0, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(0, 0))
        assertEquals(90, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(90, 0))
        assertEquals(180, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(180, 0))
        assertEquals(270, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(270, 0))

        // Rotated Activity (`display != 0`, e.g. unfolded foldable lying flat on a desk): convert CCW
        // Surface rotation to CW device orientation so video matches the live preview.
        assertEquals(270, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(0, 90))
        assertEquals(180, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(0, 180))
        assertEquals(90, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(0, 270))
        assertEquals(270, HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(90, 90))
    }

    private companion object {
        const val ANGLE_0 = 0
        const val ANGLE_90 = 90
        const val ANGLE_180 = 180
        const val ANGLE_270 = 270
        const val NEG_TEN_DEG = -10
        const val HUNDRED_DEG = 100
        const val NEAR_FULL_TURN_DEG = 359
        const val FHD_LONG_SIDE = 1920
        const val FHD_SHORT_SIDE = 1080
    }
}
