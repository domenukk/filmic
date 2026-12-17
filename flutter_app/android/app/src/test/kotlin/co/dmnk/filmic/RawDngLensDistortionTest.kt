package co.dmnk.filmic

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.os.Build
import java.nio.ByteBuffer
import java.util.TimeZone
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Deterministic unit tests verifying API 28+ (`Build.VERSION_CODES.P`) `CameraCharacteristics.LENS_DISTORTION`
 * (`[kappa_1, kappa_2, kappa_3, kappa_4, kappa_5]`) and API 31+ `LENS_DISTORTION_MAXIMUM_RESOLUTION`
 * extraction in [RawDngWriter] for DNG `OpcodeList3` `WarpRectilinear` serialization, without falling
 * back to deprecated `LENS_RADIAL_DISTORTION` on pre-API-28 (`minSdk = 24..27`) devices.
 */
class RawDngLensDistortionTest {

    @Test
    fun api28PlusPreservesFiveTermLensDistortionOrderAndSignsWhilePreApi28OmitsDistortion() {
        val preRect = SensorPixelRect(OB_LEFT, OB_TOP, OB_LEFT + RAW_WIDTH, OB_TOP + RAW_HEIGHT)
        val activeRect = SensorPixelRect(
            OB_LEFT + CROP_INSET_X,
            OB_TOP + CROP_INSET_Y,
            OB_LEFT + RAW_WIDTH - CROP_INSET_X,
            OB_TOP + RAW_HEIGHT - CROP_INSET_Y,
        )
        val rawIntrinsics = floatArrayOf(
            FOCAL_FX_PX,
            FOCAL_FY_PX,
            OB_LEFT + RAW_WIDTH * HALF_FLOAT + PRINCIPAL_OFFSET_X,
            OB_TOP + RAW_HEIGHT * HALF_FLOAT + PRINCIPAL_OFFSET_Y,
            ZERO_SKEW,
        )
        val camera2Distortion = floatArrayOf(KAPPA_1, KAPPA_2, KAPPA_3, KAPPA_4_TAN_1, KAPPA_5_TAN_2)

        // Pre-API-28 (`minSdk = 24` Nougat .. API 27 Oreo MR1): must NOT emit distortion or legacy radial fallback.
        for (legacySdk in listOf(Build.VERSION_CODES.N, Build.VERSION_CODES.O_MR1)) {
            val legacySource = checkNotNull(
                RawDngWriter.buildCalibrationSourceForSdk(
                    isMaxResolution = false,
                    sdkInt = legacySdk,
                    preCorrectionArray = preRect,
                    activeArray = activeRect,
                    pixelArrayWidth = PIXEL_ARRAY_WIDTH,
                    pixelArrayHeight = PIXEL_ARRAY_HEIGHT,
                    intrinsicCalibration = rawIntrinsics,
                    lensDistortion = camera2Distortion,
                ),
            )
            assertNull("API $legacySdk must omit LENS_DISTORTION", legacySource.lensDistortion)
            assertNull("API $legacySdk must never populate legacyRadialDistortion", legacySource.legacyRadialDistortion)

            val legacyGeom = RawDngWriter.resolveLensAndCropGeometry(
                rawWidth = RAW_WIDTH,
                rawHeight = RAW_HEIGHT,
                isMaxResolution = false,
                primary = legacySource,
            )
            assertNotNull("API $legacySdk still resolves shifted intrinsics", legacyGeom.lensIntrinsics)
            assertNull("API $legacySdk payload must omit WarpRectilinear distortion", legacyGeom.lensDistortion)
            assertNotNull("API $legacySdk still resolves DefaultCrop", legacyGeom.defaultCrop)
        }

        // API 28+ (`Build.VERSION_CODES.P` and `UPSIDE_DOWN_CAKE`): forwards exact `[kappa_1..kappa_5]`
        // (`[k1, k2, k3, p1, p2]`) and RAW-local principal point into `SensorRawDngV3Payload` for Rust
        // `build_camera2_warp_rectilinear_opcode_list3`.
        for (modernSdk in listOf(Build.VERSION_CODES.P, Build.VERSION_CODES.UPSIDE_DOWN_CAKE)) {
            val api28Source = checkNotNull(
                RawDngWriter.buildCalibrationSourceForSdk(
                    isMaxResolution = false,
                    sdkInt = modernSdk,
                    preCorrectionArray = preRect,
                    activeArray = activeRect,
                    pixelArrayWidth = PIXEL_ARRAY_WIDTH,
                    pixelArrayHeight = PIXEL_ARRAY_HEIGHT,
                    intrinsicCalibration = rawIntrinsics,
                    lensDistortion = camera2Distortion,
                ),
            )
            assertNull(api28Source.legacyRadialDistortion)
            val resolvedGeom = RawDngWriter.resolveLensAndCropGeometry(
                rawWidth = RAW_WIDTH,
                rawHeight = RAW_HEIGHT,
                isMaxResolution = false,
                primary = api28Source,
            )
            val payload = buildTestV3Payload(resolvedGeom)
            val forwardedDistortion = checkNotNull(payload.lensDistortion)
            assertNotSame(camera2Distortion, forwardedDistortion)
            assertEquals(RawDngCalibration.LENS_DISTORTION_ELEMENT_COUNT, forwardedDistortion.size)
            assertEquals(KAPPA_1, forwardedDistortion[0], FLOAT_EPS)
            assertEquals(KAPPA_2, forwardedDistortion[1], FLOAT_EPS)
            assertEquals(KAPPA_3, forwardedDistortion[2], FLOAT_EPS)
            assertEquals(KAPPA_4_TAN_1, forwardedDistortion[3], FLOAT_EPS)
            assertEquals(KAPPA_5_TAN_2, forwardedDistortion[4], FLOAT_EPS)

            val forwardedIntrinsics = checkNotNull(payload.lensIntrinsics)
            assertArrayEquals(
                floatArrayOf(
                    FOCAL_FX_PX,
                    FOCAL_FY_PX,
                    RAW_WIDTH * HALF_FLOAT + PRINCIPAL_OFFSET_X,
                    RAW_HEIGHT * HALF_FLOAT + PRINCIPAL_OFFSET_Y,
                    ZERO_SKEW,
                ),
                forwardedIntrinsics,
                FLOAT_EPS,
            )
        }
    }

    @Test
    fun maxResolutionGatesCalibrationToApi31AndLogicalCameraFallbackPreservesApi28Distortion() {
        val maxPre = SensorPixelRect(0, 0, MAX_WIDTH, MAX_HEIGHT)
        val maxIntrinsics = floatArrayOf(MAX_FX_PX, MAX_FY_PX, MAX_WIDTH * HALF_FLOAT, MAX_HEIGHT * HALF_FLOAT, ZERO_SKEW)
        val maxDistortion = floatArrayOf(KAPPA_1, KAPPA_2, KAPPA_3, KAPPA_4_TAN_1, KAPPA_5_TAN_2)

        assertNull(
            RawDngWriter.buildCalibrationSourceForSdk(
                isMaxResolution = true,
                sdkInt = Build.VERSION_CODES.R,
                preCorrectionArray = maxPre,
                activeArray = maxPre,
                pixelArrayWidth = MAX_WIDTH,
                pixelArrayHeight = MAX_HEIGHT,
                intrinsicCalibration = maxIntrinsics,
                lensDistortion = maxDistortion,
            ),
        )
        val api31MaxSource = checkNotNull(
            RawDngWriter.buildCalibrationSourceForSdk(
                isMaxResolution = true,
                sdkInt = Build.VERSION_CODES.S,
                preCorrectionArray = maxPre,
                activeArray = maxPre,
                pixelArrayWidth = MAX_WIDTH,
                pixelArrayHeight = MAX_HEIGHT,
                intrinsicCalibration = maxIntrinsics,
                lensDistortion = maxDistortion,
            ),
        )
        assertNull(api31MaxSource.legacyRadialDistortion)
        val maxGeom = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = MAX_WIDTH,
            rawHeight = MAX_HEIGHT,
            isMaxResolution = true,
            primary = api31MaxSource,
        )
        assertArrayEquals(maxDistortion, checkNotNull(maxGeom.lensDistortion), FLOAT_EPS)

        // Same-tier logical camera fallback supplies API 28+ `LENS_DISTORTION` when physical sub-camera omits it.
        val stdRect = SensorPixelRect(0, 0, RAW_WIDTH, RAW_HEIGHT)
        val stdIntrinsics = floatArrayOf(FOCAL_FX_PX, FOCAL_FY_PX, RAW_WIDTH * HALF_FLOAT, RAW_HEIGHT * HALF_FLOAT, ZERO_SKEW)
        val physicalNoDistortion = checkNotNull(
            RawDngWriter.buildCalibrationSourceForSdk(
                isMaxResolution = false,
                sdkInt = Build.VERSION_CODES.P,
                preCorrectionArray = stdRect,
                activeArray = stdRect,
                pixelArrayWidth = RAW_WIDTH,
                pixelArrayHeight = RAW_HEIGHT,
                intrinsicCalibration = stdIntrinsics,
                lensDistortion = null,
            ),
        )
        val logicalWithDistortion = checkNotNull(
            RawDngWriter.buildCalibrationSourceForSdk(
                isMaxResolution = false,
                sdkInt = Build.VERSION_CODES.P,
                preCorrectionArray = stdRect,
                activeArray = stdRect,
                pixelArrayWidth = RAW_WIDTH,
                pixelArrayHeight = RAW_HEIGHT,
                intrinsicCalibration = stdIntrinsics,
                lensDistortion = maxDistortion,
            ),
        )
        val fallbackGeom = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = RAW_WIDTH,
            rawHeight = RAW_HEIGHT,
            isMaxResolution = false,
            primary = physicalNoDistortion,
            logicalFallback = logicalWithDistortion,
        )
        assertArrayEquals(maxDistortion, checkNotNull(fallbackGeom.lensDistortion), FLOAT_EPS)

        // Short or non-finite `LENS_DISTORTION` arrays degrade cleanly to null without poisoning intrinsics.
        for (malformed in listOf(
            floatArrayOf(KAPPA_1, KAPPA_2, KAPPA_3, KAPPA_4_TAN_1),
            floatArrayOf(Float.NaN, KAPPA_2, KAPPA_3, KAPPA_4_TAN_1, KAPPA_5_TAN_2),
            floatArrayOf(KAPPA_1, Float.POSITIVE_INFINITY, KAPPA_3, KAPPA_4_TAN_1, KAPPA_5_TAN_2),
        )) {
            val badSource = checkNotNull(
                RawDngWriter.buildCalibrationSourceForSdk(
                    isMaxResolution = false,
                    sdkInt = Build.VERSION_CODES.P,
                    preCorrectionArray = stdRect,
                    activeArray = stdRect,
                    pixelArrayWidth = RAW_WIDTH,
                    pixelArrayHeight = RAW_HEIGHT,
                    intrinsicCalibration = stdIntrinsics,
                    lensDistortion = malformed,
                ),
            )
            val geom = RawDngWriter.resolveLensAndCropGeometry(
                rawWidth = RAW_WIDTH,
                rawHeight = RAW_HEIGHT,
                isMaxResolution = false,
                primary = badSource,
            )
            assertNotNull(geom.lensIntrinsics)
            assertNull(geom.lensDistortion)
        }
    }

    private fun buildTestV3Payload(lensGeometry: ResolvedDngLensGeometry): RawDngWriter.SensorRawDngV3Payload =
        RawDngWriter.buildV3Payload(
            rawPlaneBuffer = ByteBuffer.allocateDirect(DIRECT_BUFFER_BYTES),
            width = RAW_WIDTH,
            height = RAW_HEIGHT,
            rowStride = RAW_WIDTH * BYTES_PER_RAW16_PIXEL,
            imageFormat = ImageFormat.RAW_SENSOR,
            outputPath = TEST_OUTPUT_PATH,
            make = TEST_MAKE,
            model = TEST_MODEL,
            uniqueCameraModel = TEST_UNIQUE_MODEL,
            capturedAtEpochMs = TEST_CAPTURED_EPOCH_MS,
            timeZone = TimeZone.getTimeZone(TZ_UTC),
            orientationExif = TiffOrientation.NORMAL.exifValue,
            cfaArrangement = CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB,
            blackLevels = DEFAULT_BLACK_LEVELS,
            blackLevelsAreRggb = true,
            cameraWhiteLevel = WHITE_LEVEL_10BIT,
            colorCalibration = RawDngWriter.resolveV3ColorCalibration(null, null, null, null, null),
            fm1Srational = null,
            fm2Srational = null,
            asShotNeutralRational = null,
            calibIllum1 = ILLUM_D65,
            calibIllum2 = ILLUM_D65,
            lsmCols = 0,
            lsmRows = 0,
            lsmRggbGains = null,
            compressionMode = NativeDngCompressionMode.FAST_CAPTURE_STAGING.wireCode,
            exposureTimeNs = EXPOSURE_TIME_NS,
            sensitivityIso = SENSOR_ISO,
            postRawSensitivityBoost = HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
            fNumber = APERTURE_F_NUMBER,
            focalLengthMm = FOCAL_LENGTH_MM,
            sensorDiagonalMm = SENSOR_DIAGONAL_MM,
            noiseProfilePairs = null,
            lensGeometry = lensGeometry,
            rawHotPixelXyPairs = null,
        )

    private companion object {
        const val RAW_WIDTH = 4080
        const val RAW_HEIGHT = 3060
        const val OB_LEFT = 16
        const val OB_TOP = 12
        const val PIXEL_ARRAY_WIDTH = RAW_WIDTH + OB_LEFT * 2
        const val PIXEL_ARRAY_HEIGHT = RAW_HEIGHT + OB_TOP * 2
        const val CROP_INSET_X = 8
        const val CROP_INSET_Y = 6
        const val FOCAL_FX_PX = 3120f
        const val FOCAL_FY_PX = 3122f
        const val PRINCIPAL_OFFSET_X = 4.25f
        const val PRINCIPAL_OFFSET_Y = -2.75f
        const val MAX_WIDTH = 8160
        const val MAX_HEIGHT = 6120
        const val MAX_FX_PX = 6240f
        const val MAX_FY_PX = 6244f
        const val ZERO_SKEW = 0f
        const val HALF_FLOAT = 0.5f
        const val KAPPA_1 = -0.062f
        const val KAPPA_2 = 0.018f
        const val KAPPA_3 = -0.0035f
        const val KAPPA_4_TAN_1 = 0.0008f
        const val KAPPA_5_TAN_2 = -0.0006f
        const val FLOAT_EPS = 1e-6f
        const val DIRECT_BUFFER_BYTES = 256
        const val BYTES_PER_RAW16_PIXEL = 2
        const val TEST_OUTPUT_PATH = "/tmp/filmic_lens_distortion_test.dng"
        const val TEST_MAKE = "Reference"
        const val TEST_MODEL = "WarpSensor"
        const val TEST_UNIQUE_MODEL = "Reference WarpSensor"
        const val TEST_CAPTURED_EPOCH_MS = 1_768_478_400_000L
        const val TZ_UTC = "UTC"
        const val WHITE_LEVEL_10BIT = 1023
        const val ILLUM_D65 = 21
        const val EXPOSURE_TIME_NS = 8_000_000L
        const val SENSOR_ISO = 100
        const val APERTURE_F_NUMBER = 1.8f
        const val FOCAL_LENGTH_MM = 6.8f
        const val SENSOR_DIAGONAL_MM = 12.0f
        val DEFAULT_BLACK_LEVELS = floatArrayOf(64f, 64f, 64f, 64f)
    }
}
