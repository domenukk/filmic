package co.dmnk.filmic

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.TotalCaptureResult
import java.lang.reflect.Method
import java.lang.reflect.Modifier
import java.nio.ByteBuffer
import java.util.SimpleTimeZone
import java.util.TimeZone
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for 12 MP binned and API 31+ 50/200 MP `MAXIMUM_RESOLUTION` DNG geometry,
 * `SENSOR_INFO_PRE_CORRECTION_ACTIVE_ARRAY_SIZE` optical-center offset subtraction, binned
 * intrinsics mismatch rejection, logical distortion/black-level fallbacks, `DefaultCrop`,
 * `CameraCalibration * ColorMatrix` composition, `MONO`/`NIR` CFA rejection, and immediate
 * burst/bracket RAW `Image` copy + `close()`.
 */
class RawDngCalibrationAndBurstTest {

    @Test
    fun binned12MpAndMaxRes50Mp200MpSubtractPreCorrectionOriginAndResolveBufferOffsets() {
        // 1. 12 MP binned (4080x3060) with optical-black border preCorrection = (16, 12, 4096, 3072).
        val binnedPre = SensorPixelRect(BINNED_OB_X, BINNED_OB_Y, BINNED_OB_X + BINNED_W, BINNED_OB_Y + BINNED_H)
        val binnedActive = SensorPixelRect(
            BINNED_OB_X + CROP_INSET_X,
            BINNED_OB_Y + CROP_INSET_Y,
            BINNED_OB_X + BINNED_W - CROP_INSET_X,
            BINNED_OB_Y + BINNED_H - CROP_INSET_Y,
        )
        val binnedSource = SensorLensCalibrationSource(
            preCorrectionArray = binnedPre,
            activeArray = binnedActive,
            pixelArrayWidth = BINNED_W + BINNED_OB_X * 2,
            pixelArrayHeight = BINNED_H + BINNED_OB_Y * 2,
            intrinsicCalibration = floatArrayOf(
                BINNED_FX,
                BINNED_FY,
                BINNED_OB_X + BINNED_W * HALF_FLOAT + DECENTER_PX,
                BINNED_OB_Y + BINNED_H * HALF_FLOAT - DECENTER_PX,
                ZERO_SKEW,
            ),
            lensDistortion = SAMPLE_DISTORTION,
        )
        val binnedResolved = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = BINNED_W,
            rawHeight = BINNED_H,
            isMaxResolution = false,
            primary = binnedSource,
        )
        val binnedIntrinsics = checkNotNull(binnedResolved.lensIntrinsics)
        assertEquals(BINNED_W * HALF_FLOAT + DECENTER_PX, binnedIntrinsics[2], FLOAT_EPS)
        assertEquals(BINNED_H * HALF_FLOAT - DECENTER_PX, binnedIntrinsics[3], FLOAT_EPS)
        assertEquals(
            (BINNED_W * HALF_DOUBLE + DECENTER_PX) / BINNED_W,
            checkNotNull(binnedResolved.normalizedPreCorrectionCenterX),
            DOUBLE_EPS,
        )
        assertEquals(
            (BINNED_H * HALF_DOUBLE - DECENTER_PX) / BINNED_H,
            checkNotNull(binnedResolved.normalizedRawCenterY),
            DOUBLE_EPS,
        )
        assertArrayEquals(SAMPLE_DISTORTION, checkNotNull(binnedResolved.lensDistortion), FLOAT_EPS)
        assertEquals(
            DngDefaultCrop(CROP_INSET_X, CROP_INSET_Y, BINNED_W - CROP_INSET_X * 2, BINNED_H - CROP_INSET_Y * 2),
            binnedResolved.defaultCrop,
        )
        assertEquals(BINNED_OB_X, binnedResolved.rawOriginInSensorX)
        assertEquals(BINNED_OB_Y, binnedResolved.rawOriginInSensorY)

        // When captured RAW matches activeArray size (cropped inside preCorrection), optical center shifts by inset!
        val activeSizedRaw = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = binnedActive.width,
            rawHeight = binnedActive.height,
            isMaxResolution = false,
            primary = binnedSource,
        )
        val activeIntrinsics = checkNotNull(activeSizedRaw.lensIntrinsics)
        assertEquals(binnedActive.width * HALF_FLOAT + DECENTER_PX, activeIntrinsics[2], FLOAT_EPS)
        assertEquals(binnedActive.height * HALF_FLOAT - DECENTER_PX, activeIntrinsics[3], FLOAT_EPS)
        assertEquals(DngDefaultCrop(0, 0, binnedActive.width, binnedActive.height), activeSizedRaw.defaultCrop)

        // When captured RAW equals full pixelArraySize (including OB columns/rows), origin is (0, 0).
        val fullPixelRaw = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = BINNED_W + BINNED_OB_X * 2,
            rawHeight = BINNED_H + BINNED_OB_Y * 2,
            isMaxResolution = false,
            primary = binnedSource,
        )
        assertEquals(0, fullPixelRaw.rawOriginInSensorX)
        assertEquals(BINNED_OB_X + BINNED_W * HALF_FLOAT + DECENTER_PX, checkNotNull(fullPixelRaw.lensIntrinsics)[2], FLOAT_EPS)
        assertEquals(
            DngDefaultCrop(BINNED_OB_X + CROP_INSET_X, BINNED_OB_Y + CROP_INSET_Y, binnedActive.width, binnedActive.height),
            fullPixelRaw.defaultCrop,
        )

        // 2. 50 MP quad-Bayer MAXIMUM_RESOLUTION (8160x6120) with preCorrection = (32, 24, 8192, 6144).
        val max50Pre = SensorPixelRect(MAX50_OB_X, MAX50_OB_Y, MAX50_OB_X + MAX50_W, MAX50_OB_Y + MAX50_H)
        val max50Active = SensorPixelRect(MAX50_OB_X + 16, MAX50_OB_Y + 12, MAX50_OB_X + MAX50_W - 16, MAX50_OB_Y + MAX50_H - 12)
        val max50Resolved = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = MAX50_W,
            rawHeight = MAX50_H,
            isMaxResolution = true,
            primary = SensorLensCalibrationSource(
                preCorrectionArray = max50Pre,
                activeArray = max50Active,
                intrinsicCalibration = floatArrayOf(MAX50_FX, MAX50_FY, MAX50_OB_X + MAX50_W * HALF_FLOAT, MAX50_OB_Y + MAX50_H * HALF_FLOAT, ZERO_SKEW),
                lensDistortion = SAMPLE_DISTORTION,
            ),
        )
        assertEquals(MAX50_W * HALF_FLOAT, checkNotNull(max50Resolved.lensIntrinsics)[2], FLOAT_EPS)
        assertEquals(MAX50_H * HALF_FLOAT, checkNotNull(max50Resolved.lensIntrinsics)[3], FLOAT_EPS)
        assertEquals(HALF_DOUBLE, checkNotNull(max50Resolved.normalizedPreCorrectionCenterX), DOUBLE_EPS)
        assertEquals(DngDefaultCrop(16, 12, MAX50_W - 32, MAX50_H - 24), max50Resolved.defaultCrop)

        // 3. 200 MP hexadeca-Bayer MAXIMUM_RESOLUTION (16320x12240) with preCorrection = (64, 48, 16384, 12288).
        val max200Pre = SensorPixelRect(MAX200_OB_X, MAX200_OB_Y, MAX200_OB_X + MAX200_W, MAX200_OB_Y + MAX200_H)
        val max200Resolved = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = MAX200_W,
            rawHeight = MAX200_H,
            isMaxResolution = true,
            primary = SensorLensCalibrationSource(
                preCorrectionArray = max200Pre,
                activeArray = max200Pre,
                intrinsicCalibration = floatArrayOf(MAX200_FX, MAX200_FY, MAX200_OB_X + MAX200_W * HALF_FLOAT, MAX200_OB_Y + MAX200_H * HALF_FLOAT, ZERO_SKEW),
                lensDistortion = SAMPLE_DISTORTION,
            ),
        )
        assertEquals(MAX200_W * HALF_FLOAT, checkNotNull(max200Resolved.lensIntrinsics)[2], FLOAT_EPS)
        assertEquals(MAX200_H * HALF_FLOAT, checkNotNull(max200Resolved.lensIntrinsics)[3], FLOAT_EPS)
        assertEquals(HALF_DOUBLE, checkNotNull(max200Resolved.normalizedRawCenterX), DOUBLE_EPS)
    }

    @Test
    fun binnedIntrinsicsAreStrictlyRejectedOn50MpAnd200MpMaxResolutionBuffers() {
        val binnedSource = SensorLensCalibrationSource(
            preCorrectionArray = SensorPixelRect(0, 0, BINNED_W, BINNED_H),
            activeArray = SensorPixelRect(0, 0, BINNED_W, BINNED_H),
            intrinsicCalibration = floatArrayOf(BINNED_FX, BINNED_FY, BINNED_W * HALF_FLOAT, BINNED_H * HALF_FLOAT, ZERO_SKEW),
            lensDistortion = SAMPLE_DISTORTION,
        )
        for ((w, h) in listOf(MAX50_W to MAX50_H, MAX200_W to MAX200_H)) {
            val rejected = RawDngWriter.resolveLensAndCropGeometry(
                rawWidth = w,
                rawHeight = h,
                isMaxResolution = true,
                primary = binnedSource,
                logicalFallback = binnedSource,
            )
            assertNull("Binned intrinsics must never apply to ${w}x$h MAX_RES", rejected.lensIntrinsics)
            assertNull("Binned distortion must never apply to ${w}x$h MAX_RES", rejected.lensDistortion)
            assertNull("Binned DefaultCrop must never crop ${w}x$h MAX_RES", rejected.defaultCrop)
        }

        // Buggy HAL pasting binned cx=2040 into an 8160x6120 MAX_RESOLUTION preCorrection array is rejected too.
        val misreportedMax = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = MAX50_W,
            rawHeight = MAX50_H,
            isMaxResolution = true,
            primary = SensorLensCalibrationSource(
                preCorrectionArray = SensorPixelRect(0, 0, MAX50_W, MAX50_H),
                activeArray = SensorPixelRect(0, 0, MAX50_W, MAX50_H),
                intrinsicCalibration = floatArrayOf(BINNED_FX, BINNED_FY, BINNED_W * HALF_FLOAT, BINNED_H * HALF_FLOAT, ZERO_SKEW),
                lensDistortion = SAMPLE_DISTORTION,
            ),
        )
        assertNull(misreportedMax.lensIntrinsics)
        assertNull(misreportedMax.lensDistortion)
    }

    @Test
    fun logicalDistortionRadialFallbackBlackLevelsCalibrationMatricesAndHotPixelsAreExact() {
        val pre = SensorPixelRect(0, 0, BINNED_W, BINNED_H)
        val primaryNoDistortion = SensorLensCalibrationSource(
            preCorrectionArray = pre,
            activeArray = pre,
            intrinsicCalibration = floatArrayOf(BINNED_FX, BINNED_FY, BINNED_W * HALF_FLOAT, BINNED_H * HALF_FLOAT, ZERO_SKEW),
            lensDistortion = null,
        )
        val logicalSameDimsRadial = SensorLensCalibrationSource(
            preCorrectionArray = pre,
            activeArray = pre,
            legacyRadialDistortion = floatArrayOf(2.0f, -0.08f, 0.04f, -0.01f, 0.002f, -0.002f),
        )
        val withLogicalRadial = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = BINNED_W,
            rawHeight = BINNED_H,
            isMaxResolution = false,
            primary = primaryNoDistortion,
            logicalFallback = logicalSameDimsRadial,
        )
        assertArrayEquals(
            floatArrayOf(-0.04f, 0.02f, -0.005f, 0.001f, -0.001f),
            checkNotNull(withLogicalRadial.lensDistortion),
            FLOAT_EPS,
        )

        // Mismatched logical camera size (e.g. main 4080x3060 vs ultrawide 4000x3000) never leaks distortion!
        val uwPre = SensorPixelRect(0, 0, UW_W, UW_H)
        val uwPrimary = SensorLensCalibrationSource(
            preCorrectionArray = uwPre,
            activeArray = uwPre,
            intrinsicCalibration = floatArrayOf(UW_FX, UW_FX, UW_W * HALF_FLOAT, UW_H * HALF_FLOAT, ZERO_SKEW),
        )
        val withMismatchedLogical = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = UW_W,
            rawHeight = UW_H,
            isMaxResolution = false,
            primary = uwPrimary,
            logicalFallback = logicalSameDimsRadial,
        )
        assertNotNull(withMismatchedLogical.lensIntrinsics)
        assertNull(withMismatchedLogical.lensDistortion)

        // Black level fallback order: dynamic -> fallbackDynamic -> physicalStatic -> logicalStatic -> 64f.
        val dyn = floatArrayOf(63.5f, 64.0f, 64.25f, 63.75f)
        val physStatic = floatArrayOf(64f, 65f, 65f, 64f)
        val logStatic = floatArrayOf(16f, 16f, 16f, 16f)
        val r1 = RawDngCalibration.resolveBlackLevels(dyn, null, physStatic, logStatic)
        assertTrue(r1.second)
        assertArrayEquals(dyn, r1.first, FLOAT_EPS)
        val r2 = RawDngCalibration.resolveBlackLevels(null, null, physStatic, logStatic)
        assertFalse(r2.second)
        assertArrayEquals(physStatic, r2.first, FLOAT_EPS)
        val r3 = RawDngCalibration.resolveBlackLevels(null, null, null, logStatic)
        assertFalse(r3.second)
        assertArrayEquals(logStatic, r3.first, FLOAT_EPS)

        // CameraCalibration * ColorMatrix composition: identity preserves CM, diagonal scales rows.
        val identitySr = intArrayOf(1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1)
        val cmSr = intArrayOf(1000, 1000, 0, 1000, 0, 1000, 0, 1000, 1000, 1000, 0, 1000, 0, 1000, 0, 1000, 1000, 1000)
        assertSame(cmSr, RawDngCalibration.composeCalibrationAndColorMatrixSrational(identitySr, cmSr))
        val gainCcSr = intArrayOf(1050, 1000, 0, 1000, 0, 1000, 0, 1000, 1000, 1000, 0, 1000, 0, 1000, 0, 1000, 940, 1000)
        val composed = checkNotNull(RawDngCalibration.composeCalibrationAndColorMatrixSrational(gainCcSr, cmSr))
        assertEquals(1.05, composed[0].toDouble() / composed[1].toDouble(), 1e-4)
        assertEquals(1.00, composed[8].toDouble() / composed[9].toDouble(), 1e-4)
        assertEquals(0.94, composed[16].toDouble() / composed[17].toDouble(), 1e-4)

        // Hot pixel sensor coordinates subtract rawOriginInSensor and drop OB border coordinates.
        val mappedHot = RawDngCalibration.mapHotPixelsToRawBuffer(
            sensorXyPairs = intArrayOf(4, 4, 26, 20, BINNED_OB_X + BINNED_W + 2, 30),
            rawWidth = BINNED_W,
            rawHeight = BINNED_H,
            rawOriginInSensorX = BINNED_OB_X,
            rawOriginInSensorY = BINNED_OB_Y,
        )
        assertArrayEquals(intArrayOf(10, 8), mappedHot)
    }

    @Test
    fun nonBayerMonoNirAndRgbSensorsAreStrictlyRejected() {
        val rawCaps = intArrayOf(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW)
        for (bayer in listOf(
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB,
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_GRBG,
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_GBRG,
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_BGGR,
        )) {
            assertTrue(CameraSelector.isSupportedBayerRawCapability(rawCaps, bayer))
            assertEquals(bayer, RawDngCalibration.resolveBayerCfaArrangement(bayer, null))
            assertFalse(CameraSelector.cfaPatternNameForArrangement(bayer) == "NONE")
        }
        for (nonBayer in listOf(
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_MONO,
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_NIR,
            CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGB,
            null,
            UNKNOWN_CFA_CODE,
        )) {
            assertFalse("Must reject non-Bayer CFA=$nonBayer", CameraSelector.isSupportedBayerRawCapability(rawCaps, nonBayer))
            assertEquals("NONE", CameraSelector.cfaPatternNameForArrangement(nonBayer))
            assertThrows(IllegalArgumentException::class.java) {
                RawDngCalibration.resolveBayerCfaArrangement(nonBayer, null)
            }
        }
    }

    @Test
    fun burstCollectorCopiesAndClosesEveryImageImmediatelyWithoutStarvingMaxImages() {
        val openImages = AtomicInteger(0)
        val peakOpenImages = AtomicInteger(0)
        val closedImages = AtomicInteger(0)
        val frameCount = 5
        var nextIndex = 0

        fun acquireFromBoundedPool(): RawImageHandle? {
            if (nextIndex >= frameCount) return null
            val idx = nextIndex++
            val nowOpen = openImages.incrementAndGet()
            peakOpenImages.accumulateAndGet(nowOpen, ::maxOf)
            check(nowOpen <= STRICT_SINGLE_OPEN_SLOT) { "ImageReader queue starved: $nowOpen open images" }
            val payload = ByteArray(SAMPLE_RAW_BYTES) { byteIdx -> (idx * 17 + byteIdx).toByte() }
            val direct = ByteBuffer.allocateDirect(SAMPLE_RAW_BYTES).apply {
                put(payload)
                flip()
            }
            return object : RawImageHandle {
                private val closed = AtomicBoolean(false)
                override val timestamp: Long = BASE_SENSOR_TS_NS + idx * FRAME_STEP_NS
                override val width: Int = 16
                override val height: Int = 8
                override val rowStride: Int = 32
                override val format: Int = ImageFormat.RAW_SENSOR
                override val planeBuffer: ByteBuffer = direct
                override fun close() {
                    if (closed.compareAndSet(false, true)) {
                        openImages.decrementAndGet()
                        closedImages.incrementAndGet()
                    }
                }
            }
        }

        val snapshots = ConcurrentHashMap<Long, CapturedRawSnapshot>()
        val imageLatch = CountDownLatch(frameCount)
        val resultLatch = CountDownLatch(frameCount)
        val failure = AtomicReference<String?>(null)
        StillFrameCollector.drainBurstImagesIntoMap(
            isCollecting = AtomicBoolean(true),
            acquireNext = ::acquireFromBoundedPool,
            snapshots = snapshots,
            imageLatch = imageLatch,
            resultLatch = resultLatch,
            failure = failure,
        )
        assertNull(failure.get())
        assertEquals(0L, imageLatch.count)
        assertEquals(0, openImages.get())
        assertEquals(STRICT_SINGLE_OPEN_SLOT, peakOpenImages.get())
        assertEquals(frameCount, closedImages.get())
        assertEquals(frameCount, snapshots.size)

        // Verify close() STILL fires in try/finally even if direct buffer allocation throws!
        val closedOnError = AtomicBoolean(false)
        val errFailure = AtomicReference<String?>(null)
        val errImgLatch = CountDownLatch(2)
        val errResLatch = CountDownLatch(2)
        var emitted = false
        StillFrameCollector.drainBurstImagesIntoMap(
            isCollecting = AtomicBoolean(true),
            acquireNext = {
                if (emitted) null else {
                    emitted = true
                    object : RawImageHandle {
                        override val timestamp: Long = BASE_SENSOR_TS_NS
                        override val width: Int = 4
                        override val height: Int = 4
                        override val rowStride: Int = 8
                        override val format: Int = ImageFormat.RAW_SENSOR
                        override val planeBuffer: ByteBuffer = ByteBuffer.allocateDirect(32)
                        override fun close() {
                            closedOnError.set(true)
                        }
                    }
                }
            },
            snapshots = ConcurrentHashMap(),
            imageLatch = errImgLatch,
            resultLatch = errResLatch,
            failure = errFailure,
            allocator = { throw IllegalStateException("simulated native buffer exhaustion") },
        )
        assertTrue("RAW image must close in finally on copy failure", closedOnError.get())
        assertNotNull(errFailure.get())
        assertEquals(0L, errImgLatch.count)
        assertEquals(0L, errResLatch.count)
        assertTrue(TotalCaptureResult::class.java.simpleName.isNotEmpty())
    }

    @Test
    fun writeSensorRawDngV3NativeMatchesExactRustJniDescriptorAndStaticNativeModifiers() {
        val declared = FilmicNativePreviewBridge::class.java.declaredMethods
        val v3NativeMatches = declared.filter { it.name == JNI_V3_NATIVE_METHOD_NAME }
        assertEquals(1, v3NativeMatches.size)
        val v3Native = v3NativeMatches.single()
        assertTrue(Modifier.isStatic(v3Native.modifiers))
        assertTrue(Modifier.isNative(v3Native.modifiers))
        assertEquals(V3_JNI_PARAM_COUNT, v3Native.parameterCount)
        assertEquals(EXPECTED_V3_JNI_DESCRIPTOR, jniMethodDescriptor(v3Native))

        // Verify the 4 V3 calibration/crop int[] slots sit immediately between cm2 and fm1.
        for (slotIdx in V3_CALIB_MAT1_PARAM_IDX..V3_DEFAULT_CROP_PARAM_IDX) {
            assertEquals(IntArray::class.java, v3Native.parameterTypes[slotIdx])
        }
        assertEquals(IntArray::class.java, v3Native.parameterTypes[V3_CM2_PARAM_IDX])
        assertEquals(IntArray::class.java, v3Native.parameterTypes[V3_FM1_PARAM_IDX])

        // Public V3 Kotlin wrapper exists and legacy V1/V2 native entrypoints are retired.
        val v3PublicMatches = declared.filter {
            it.name == JNI_V3_PUBLIC_METHOD_NAME && Modifier.isPublic(it.modifiers) && !Modifier.isNative(it.modifiers)
        }
        assertTrue(v3PublicMatches.any { it.parameterCount == V3_JNI_PARAM_COUNT })
        assertTrue(declared.none { it.name == JNI_V1_NATIVE_METHOD_NAME })
        assertTrue(declared.none { it.name == JNI_V2_NATIVE_METHOD_NAME })
    }

    @Test
    fun v3ColorCalibrationAnalogBalanceDefaultCropAndCivilUtcOffsetExtraction() {
        val resolved = RawDngWriter.resolveV3ColorCalibration(
            rawColorMatrix1Srational = SAMPLE_CM1_SRATIONAL,
            rawColorMatrix2Srational = SAMPLE_CM2_SRATIONAL,
            rawCalibration1Srational = SAMPLE_CC1_SRATIONAL,
            rawCalibration2Srational = SAMPLE_CC2_SRATIONAL,
            analogBalanceGains = SAMPLE_ANALOG_BALANCE_GAINS,
        )
        // V3 keeps ColorMatrix1/2 uncomposed because CameraCalibration1/2 are emitted in their own tags.
        assertArrayEquals(SAMPLE_CM1_SRATIONAL, resolved.colorMatrix1Srational)
        assertArrayEquals(SAMPLE_CM2_SRATIONAL, resolved.colorMatrix2Srational)
        assertArrayEquals(SAMPLE_CC1_SRATIONAL, resolved.cameraCalibration1Srational)
        assertArrayEquals(SAMPLE_CC2_SRATIONAL, resolved.cameraCalibration2Srational)
        assertArrayEquals(EXPECTED_ANALOG_BALANCE_RATIONAL, resolved.analogBalanceRational)

        // Null, empty, short, singular, zero-denominator, and non-positive inputs degrade cleanly to null.
        val allNull = RawDngWriter.resolveV3ColorCalibration(null, null, null, null, null)
        assertNull(allNull.colorMatrix1Srational)
        assertNull(allNull.colorMatrix2Srational)
        assertNull(allNull.cameraCalibration1Srational)
        assertNull(allNull.cameraCalibration2Srational)
        assertNull(allNull.analogBalanceRational)

        val invalidCalib = RawDngWriter.resolveV3ColorCalibration(
            rawColorMatrix1Srational = SAMPLE_CM1_SRATIONAL,
            rawColorMatrix2Srational = IntArray(0),
            rawCalibration1Srational = SINGULAR_ZERO_MATRIX_SRATIONAL,
            rawCalibration2Srational = ZERO_DENOM_MATRIX_SRATIONAL,
            analogBalanceGains = floatArrayOf(0f, 1.0f, 1.0f),
        )
        assertArrayEquals(SAMPLE_CM1_SRATIONAL, invalidCalib.colorMatrix1Srational)
        assertNull(invalidCalib.colorMatrix2Srational)
        assertNull(invalidCalib.cameraCalibration1Srational)
        assertNull(invalidCalib.cameraCalibration2Srational)
        assertNull(invalidCalib.analogBalanceRational)

        for (badGains in listOf(
            null,
            FloatArray(0),
            floatArrayOf(1.0f, 1.0f),
            floatArrayOf(-1.0f, 1.0f, 1.0f),
            floatArrayOf(Float.NaN, 1.0f, 1.0f),
            floatArrayOf(Float.POSITIVE_INFINITY, 1.0f, 1.0f),
        )) {
            assertNull(RawDngWriter.packAnalogBalanceRational(badGains))
        }

        // DefaultCrop packing validates active-array bounds inside the RAW buffer.
        assertArrayEquals(
            intArrayOf(CROP_INSET_X, CROP_INSET_Y, BINNED_W - CROP_INSET_X * 2, BINNED_H - CROP_INSET_Y * 2),
            RawDngWriter.packDefaultCropXywh(
                DngDefaultCrop(CROP_INSET_X, CROP_INSET_Y, BINNED_W - CROP_INSET_X * 2, BINNED_H - CROP_INSET_Y * 2),
                BINNED_W,
                BINNED_H,
            ),
        )
        assertNull(RawDngWriter.packDefaultCropXywh(null, BINNED_W, BINNED_H))
        assertNull(RawDngWriter.packDefaultCropXywh(DngDefaultCrop(-1, 0, BINNED_W, BINNED_H), BINNED_W, BINNED_H))
        assertNull(RawDngWriter.packDefaultCropXywh(DngDefaultCrop(0, 0, 0, BINNED_H), BINNED_W, BINNED_H))
        assertNull(RawDngWriter.packDefaultCropXywh(DngDefaultCrop(CROP_INSET_X, 0, BINNED_W, BINNED_H), BINNED_W, BINNED_H))

        // Local civil UTC offset respects fixed zones, non-hour zones, DST transitions, and ISO clamping.
        assertEquals(UTC_OFFSET_ZERO, RawDngWriter.resolveUtcOffsetMinutes(WINTER_EPOCH_MS, TimeZone.getTimeZone(TZ_UTC)))
        assertEquals(UTC_OFFSET_TOKYO, RawDngWriter.resolveUtcOffsetMinutes(WINTER_EPOCH_MS, TimeZone.getTimeZone(TZ_TOKYO)))
        assertEquals(UTC_OFFSET_KATHMANDU, RawDngWriter.resolveUtcOffsetMinutes(WINTER_EPOCH_MS, TimeZone.getTimeZone(TZ_KATHMANDU)))
        val laTz = TimeZone.getTimeZone(TZ_LOS_ANGELES)
        assertEquals(UTC_OFFSET_PST, RawDngWriter.resolveUtcOffsetMinutes(WINTER_EPOCH_MS, laTz))
        assertEquals(UTC_OFFSET_PDT, RawDngWriter.resolveUtcOffsetMinutes(SUMMER_EPOCH_MS, laTz))
        assertEquals(
            UTC_OFFSET_MAX_CLAMP,
            RawDngWriter.resolveUtcOffsetMinutes(WINTER_EPOCH_MS, SimpleTimeZone(OUT_OF_RANGE_POS_OFFSET_MS, TZ_CUSTOM_POS)),
        )
        assertEquals(
            UTC_OFFSET_MIN_CLAMP,
            RawDngWriter.resolveUtcOffsetMinutes(WINTER_EPOCH_MS, SimpleTimeZone(OUT_OF_RANGE_NEG_OFFSET_MS, TZ_CUSTOM_NEG)),
        )
    }

    @Test
    fun v3PayloadBuilderAndDispatcherForwardCalibrationCropAndTimestampEndToEnd() {
        val preRect = SensorPixelRect(BINNED_OB_X, BINNED_OB_Y, BINNED_OB_X + BINNED_W, BINNED_OB_Y + BINNED_H)
        val activeRect = SensorPixelRect(
            BINNED_OB_X + CROP_INSET_X,
            BINNED_OB_Y + CROP_INSET_Y,
            BINNED_OB_X + BINNED_W - CROP_INSET_X,
            BINNED_OB_Y + BINNED_H - CROP_INSET_Y,
        )
        val lensGeometry = RawDngWriter.resolveLensAndCropGeometry(
            rawWidth = BINNED_W,
            rawHeight = BINNED_H,
            isMaxResolution = false,
            primary = SensorLensCalibrationSource(
                preCorrectionArray = preRect,
                activeArray = activeRect,
                pixelArrayWidth = BINNED_W + BINNED_OB_X * 2,
                pixelArrayHeight = BINNED_H + BINNED_OB_Y * 2,
                intrinsicCalibration = floatArrayOf(
                    BINNED_FX,
                    BINNED_FY,
                    BINNED_OB_X + BINNED_W * HALF_FLOAT + DECENTER_PX,
                    BINNED_OB_Y + BINNED_H * HALF_FLOAT - DECENTER_PX,
                    ZERO_SKEW,
                ),
                lensDistortion = SAMPLE_DISTORTION,
            ),
        )
        val colorCalib = RawDngWriter.resolveV3ColorCalibration(
            rawColorMatrix1Srational = SAMPLE_CM1_SRATIONAL,
            rawColorMatrix2Srational = SAMPLE_CM2_SRATIONAL,
            rawCalibration1Srational = SAMPLE_CC1_SRATIONAL,
            rawCalibration2Srational = SAMPLE_CC2_SRATIONAL,
            analogBalanceGains = SAMPLE_ANALOG_BALANCE_GAINS,
        )
        val directBuf = ByteBuffer.allocateDirect(SAMPLE_RAW_BYTES)
        val payload = RawDngWriter.buildV3Payload(
            rawPlaneBuffer = directBuf,
            width = BINNED_W, height = BINNED_H, rowStride = BINNED_W * 2, imageFormat = ImageFormat.RAW_SENSOR,
            outputPath = SAMPLE_OUTPUT_PATH, make = SAMPLE_MAKE, model = SAMPLE_MODEL, uniqueCameraModel = SAMPLE_UNIQUE_MODEL,
            capturedAtEpochMs = SUMMER_EPOCH_MS, timeZone = TimeZone.getTimeZone(TZ_LOS_ANGELES),
            orientationExif = TiffOrientation.NORMAL.exifValue,
            cfaArrangement = CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB,
            blackLevels = SAMPLE_BLACK_LEVELS, blackLevelsAreRggb = true, cameraWhiteLevel = SAMPLE_WHITE_LEVEL,
            colorCalibration = colorCalib,
            fm1Srational = SAMPLE_FM1_SRATIONAL, fm2Srational = SAMPLE_FM2_SRATIONAL,
            asShotNeutralRational = SAMPLE_NEUTRAL_RATIONAL,
            calibIllum1 = ILLUM_STD_A, calibIllum2 = ILLUM_D65,
            lsmCols = 0, lsmRows = 0, lsmRggbGains = null,
            compressionMode = NativeDngCompressionMode.ARCHIVAL_LOSSLESS.wireCode,
            exposureTimeNs = SAMPLE_EXPOSURE_NS, sensitivityIso = SAMPLE_ISO,
            postRawSensitivityBoost = HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
            fNumber = SAMPLE_F_NUMBER, focalLengthMm = SAMPLE_FOCAL_MM, sensorDiagonalMm = SAMPLE_DIAGONAL_MM,
            noiseProfilePairs = SAMPLE_NOISE_PROFILE, lensGeometry = lensGeometry,
            rawHotPixelXyPairs = intArrayOf(BINNED_OB_X + 10, BINNED_OB_Y + 8, 2, 2),
        )
        var captured: RawDngWriter.SensorRawDngV3Payload? = null
        RawDngWriter.writePayloadToNativeV3(payload) { captured = it }

        val forwarded = checkNotNull(captured)
        assertSame(directBuf, forwarded.rawPlaneBuffer)
        assertArrayEquals(SAMPLE_CM1_SRATIONAL, forwarded.cm1Srational)
        assertArrayEquals(SAMPLE_CM2_SRATIONAL, forwarded.cm2Srational)
        assertArrayEquals(SAMPLE_CC1_SRATIONAL, forwarded.calibMat1Srational)
        assertArrayEquals(SAMPLE_CC2_SRATIONAL, forwarded.calibMat2Srational)
        assertArrayEquals(EXPECTED_ANALOG_BALANCE_RATIONAL, forwarded.analogBalanceRational)
        assertArrayEquals(
            intArrayOf(CROP_INSET_X, CROP_INSET_Y, BINNED_W - CROP_INSET_X * 2, BINNED_H - CROP_INSET_Y * 2),
            forwarded.defaultCropXywh,
        )
        assertArrayEquals(SAMPLE_FM1_SRATIONAL, forwarded.fm1Srational)
        assertArrayEquals(SAMPLE_FM2_SRATIONAL, forwarded.fm2Srational)
        assertArrayEquals(SAMPLE_NEUTRAL_RATIONAL, forwarded.asShotNeutralRational)
        assertEquals(SUMMER_EPOCH_MS, forwarded.capturedAtEpochMs)
        assertEquals(UTC_OFFSET_PDT, forwarded.utcOffsetMinutes)
        assertArrayEquals(intArrayOf(10, 8), forwarded.hotPixelXyPairs)
        assertArrayEquals(SAMPLE_DISTORTION, checkNotNull(forwarded.lensDistortion), FLOAT_EPS)
        assertNotNull(forwarded.lensIntrinsics)

        // Null/empty optional metadata path forwards nulls cleanly without throwing.
        val emptyGeometry = ResolvedDngLensGeometry(
            lensIntrinsics = null, lensDistortion = null,
            normalizedPreCorrectionCenterX = null, normalizedPreCorrectionCenterY = null,
            normalizedRawCenterX = null, normalizedRawCenterY = null,
            defaultCrop = null, rawOriginInSensorX = 0, rawOriginInSensorY = 0,
        )
        val minimalPayload = RawDngWriter.buildV3Payload(
            rawPlaneBuffer = directBuf,
            width = BINNED_W, height = BINNED_H, rowStride = BINNED_W * 2, imageFormat = ImageFormat.RAW_SENSOR,
            outputPath = SAMPLE_OUTPUT_PATH, make = SAMPLE_MAKE, model = SAMPLE_MODEL, uniqueCameraModel = SAMPLE_UNIQUE_MODEL,
            capturedAtEpochMs = WINTER_EPOCH_MS, timeZone = TimeZone.getTimeZone(TZ_UTC),
            orientationExif = TiffOrientation.NORMAL.exifValue,
            cfaArrangement = CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB,
            blackLevels = SAMPLE_BLACK_LEVELS, blackLevelsAreRggb = false, cameraWhiteLevel = SAMPLE_WHITE_LEVEL,
            colorCalibration = RawDngWriter.resolveV3ColorCalibration(null, null, null, null, null),
            fm1Srational = null, fm2Srational = IntArray(0), asShotNeutralRational = null,
            calibIllum1 = ILLUM_STD_A, calibIllum2 = ILLUM_D65,
            lsmCols = 0, lsmRows = 0, lsmRggbGains = null,
            compressionMode = NativeDngCompressionMode.FAST_CAPTURE_STAGING.wireCode,
            exposureTimeNs = SAMPLE_EXPOSURE_NS, sensitivityIso = SAMPLE_ISO,
            postRawSensitivityBoost = HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
            fNumber = SAMPLE_F_NUMBER, focalLengthMm = SAMPLE_FOCAL_MM, sensorDiagonalMm = SAMPLE_DIAGONAL_MM,
            noiseProfilePairs = null, lensGeometry = emptyGeometry, rawHotPixelXyPairs = IntArray(0),
        )
        assertNull(minimalPayload.cm1Srational)
        assertNull(minimalPayload.cm2Srational)
        assertNull(minimalPayload.calibMat1Srational)
        assertNull(minimalPayload.calibMat2Srational)
        assertNull(minimalPayload.analogBalanceRational)
        assertNull(minimalPayload.defaultCropXywh)
        assertNull(minimalPayload.fm1Srational)
        assertNull(minimalPayload.fm2Srational)
        assertNull(minimalPayload.hotPixelXyPairs)
        assertEquals(UTC_OFFSET_ZERO, minimalPayload.utcOffsetMinutes)

        // Heap ByteBuffer must fail loudly before JNI dispatch.
        assertThrows(IllegalArgumentException::class.java) {
            RawDngWriter.buildV3Payload(
                rawPlaneBuffer = ByteBuffer.allocate(SAMPLE_RAW_BYTES),
                width = BINNED_W, height = BINNED_H, rowStride = BINNED_W * 2, imageFormat = ImageFormat.RAW_SENSOR,
                outputPath = SAMPLE_OUTPUT_PATH, make = SAMPLE_MAKE, model = SAMPLE_MODEL, uniqueCameraModel = SAMPLE_UNIQUE_MODEL,
                capturedAtEpochMs = WINTER_EPOCH_MS, timeZone = TimeZone.getTimeZone(TZ_UTC),
                orientationExif = TiffOrientation.NORMAL.exifValue,
                cfaArrangement = CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_RGGB,
                blackLevels = SAMPLE_BLACK_LEVELS, blackLevelsAreRggb = false, cameraWhiteLevel = SAMPLE_WHITE_LEVEL,
                colorCalibration = colorCalib,
                fm1Srational = null, fm2Srational = null, asShotNeutralRational = null,
                calibIllum1 = ILLUM_STD_A, calibIllum2 = ILLUM_D65,
                lsmCols = 0, lsmRows = 0, lsmRggbGains = null,
                compressionMode = NativeDngCompressionMode.FAST_CAPTURE_STAGING.wireCode,
                exposureTimeNs = SAMPLE_EXPOSURE_NS, sensitivityIso = SAMPLE_ISO,
                postRawSensitivityBoost = HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
                fNumber = SAMPLE_F_NUMBER, focalLengthMm = SAMPLE_FOCAL_MM, sensorDiagonalMm = SAMPLE_DIAGONAL_MM,
                noiseProfilePairs = null, lensGeometry = emptyGeometry, rawHotPixelXyPairs = null,
            )
        }
    }

    private fun jniTypeDescriptor(clazz: Class<*>): String = when {
        clazz.isArray -> "[${jniTypeDescriptor(checkNotNull(clazz.componentType))}"
        clazz == java.lang.Boolean.TYPE -> "Z"
        clazz == java.lang.Byte.TYPE -> "B"
        clazz == java.lang.Character.TYPE -> "C"
        clazz == java.lang.Short.TYPE -> "S"
        clazz == java.lang.Integer.TYPE -> "I"
        clazz == java.lang.Long.TYPE -> "J"
        clazz == java.lang.Float.TYPE -> "F"
        clazz == java.lang.Double.TYPE -> "D"
        clazz == java.lang.Void.TYPE -> "V"
        else -> "L${clazz.name.replace('.', '/')};"
    }

    private fun jniMethodDescriptor(method: Method): String = buildString {
        append('(')
        for (paramType in method.parameterTypes) {
            append(jniTypeDescriptor(paramType))
        }
        append(')')
        append(jniTypeDescriptor(method.returnType))
    }

    private companion object {
        const val BINNED_W = 4080
        const val BINNED_H = 3060
        const val BINNED_OB_X = 16
        const val BINNED_OB_Y = 12
        const val CROP_INSET_X = 8
        const val CROP_INSET_Y = 6
        const val BINNED_FX = 3100f
        const val BINNED_FY = 3102f
        const val DECENTER_PX = 3.5f
        const val MAX50_W = 8160
        const val MAX50_H = 6120
        const val MAX50_OB_X = 32
        const val MAX50_OB_Y = 24
        const val MAX50_FX = 6200f
        const val MAX50_FY = 6204f
        const val MAX200_W = 16320
        const val MAX200_H = 12240
        const val MAX200_OB_X = 64
        const val MAX200_OB_Y = 48
        const val MAX200_FX = 12400f
        const val MAX200_FY = 12408f
        const val UW_W = 4000
        const val UW_H = 3000
        const val UW_FX = 1850f
        const val ZERO_SKEW = 0f
        const val HALF_FLOAT = 0.5f
        const val HALF_DOUBLE = 0.5
        const val FLOAT_EPS = 1e-3f
        const val DOUBLE_EPS = 1e-6
        const val UNKNOWN_CFA_CODE = 99
        const val STRICT_SINGLE_OPEN_SLOT = 1
        const val SAMPLE_RAW_BYTES = 256
        const val BASE_SENSOR_TS_NS = 1_000_000_000L
        const val FRAME_STEP_NS = 33_333_333L
        const val JNI_V1_NATIVE_METHOD_NAME = "writeSensorRawDngNative"
        const val JNI_V2_NATIVE_METHOD_NAME = "writeSensorRawDngV2Native"
        const val JNI_V3_NATIVE_METHOD_NAME = "writeSensorRawDngV3Native"
        const val JNI_V3_PUBLIC_METHOD_NAME = "writeSensorRawDngV3"
        const val V1_JNI_PARAM_COUNT = 37
        const val V2_JNI_PARAM_COUNT = 31
        const val V3_JNI_PARAM_COUNT = 41
        const val V3_CM2_PARAM_IDX = 16
        const val V3_CALIB_MAT1_PARAM_IDX = 17
        const val V3_DEFAULT_CROP_PARAM_IDX = 20
        const val V3_FM1_PARAM_IDX = 21
        const val EXPECTED_V3_JNI_DESCRIPTOR =
            "(Ljava/nio/ByteBuffer;IIIILjava/lang/String;Ljava/lang/String;Ljava/lang/String;" +
                "Ljava/lang/String;JII[FZI[I[I[I[I[I[I[I[I[IIIII[FIIJIIFFF[D[F[F[I)Z"
        const val TZ_UTC = "UTC"
        const val TZ_TOKYO = "Asia/Tokyo"
        const val TZ_KATHMANDU = "Asia/Kathmandu"
        const val TZ_LOS_ANGELES = "America/Los_Angeles"
        const val TZ_CUSTOM_POS = "Custom+16"
        const val TZ_CUSTOM_NEG = "Custom-15"
        const val WINTER_EPOCH_MS = 1_768_478_400_000L
        const val SUMMER_EPOCH_MS = 1_784_116_800_000L
        const val UTC_OFFSET_ZERO = 0
        const val UTC_OFFSET_TOKYO = 540
        const val UTC_OFFSET_KATHMANDU = 345
        const val UTC_OFFSET_PST = -480
        const val UTC_OFFSET_PDT = -420
        const val UTC_OFFSET_MAX_CLAMP = 840
        const val UTC_OFFSET_MIN_CLAMP = -720
        const val OUT_OF_RANGE_POS_OFFSET_MS = 16 * 3_600_000
        const val OUT_OF_RANGE_NEG_OFFSET_MS = -15 * 3_600_000
        const val SAMPLE_OUTPUT_PATH = "/tmp/filmic_v3_test.dng"
        const val SAMPLE_MAKE = "Reference"
        const val SAMPLE_MODEL = "SensorTest"
        const val SAMPLE_UNIQUE_MODEL = "Reference SensorTest"
        const val SAMPLE_WHITE_LEVEL = 1023
        const val ILLUM_STD_A = 17
        const val ILLUM_D65 = 21
        const val SAMPLE_EXPOSURE_NS = 10_000_000L
        const val SAMPLE_ISO = 200
        const val SAMPLE_F_NUMBER = 1.8f
        const val SAMPLE_FOCAL_MM = 6.9f
        const val SAMPLE_DIAGONAL_MM = 12.2f
        val SAMPLE_DISTORTION = floatArrayOf(-0.045f, 0.021f, -0.004f, 0.0003f, -0.0002f)
        val SAMPLE_BLACK_LEVELS = floatArrayOf(64f, 64f, 64f, 64f)
        val SAMPLE_NOISE_PROFILE = doubleArrayOf(1.2e-4, 3.5e-7, 1.1e-4, 3.2e-7, 1.1e-4, 3.3e-7, 1.3e-4, 3.8e-7)
        val SAMPLE_ANALOG_BALANCE_GAINS = floatArrayOf(1.125f, 1.0f, 1.25f)
        val EXPECTED_ANALOG_BALANCE_RATIONAL = intArrayOf(11250, 10000, 10000, 10000, 12500, 10000)
        val SAMPLE_CM1_SRATIONAL = intArrayOf(
            9800, 10000, -2100, 10000, -400, 10000,
            -3800, 10000, 11800, 10000, 1800, 10000,
            -700, 10000, 1900, 10000, 6200, 10000,
        )
        val SAMPLE_CM2_SRATIONAL = intArrayOf(
            9200, 10000, -2500, 10000, -600, 10000,
            -4200, 10000, 12100, 10000, 1900, 10000,
            -500, 10000, 1700, 10000, 6700, 10000,
        )
        val SAMPLE_CC1_SRATIONAL = intArrayOf(
            10200, 10000, -100, 10000, 50, 10000,
            0, 10000, 9900, 10000, 100, 10000,
            -50, 10000, 200, 10000, 10300, 10000,
        )
        val SAMPLE_CC2_SRATIONAL = intArrayOf(
            9800, 10000, 150, 10000, 0, 10000,
            -100, 10000, 10100, 10000, 0, 10000,
            0, 10000, -150, 10000, 9700, 10000,
        )
        val SAMPLE_FM1_SRATIONAL = intArrayOf(
            6200, 10000, 2100, 10000, 1340, 10000,
            2400, 10000, 7100, 10000, 500, 10000,
            100, 10000, 900, 10000, 7250, 10000,
        )
        val SAMPLE_FM2_SRATIONAL = intArrayOf(
            6100, 10000, 2200, 10000, 1340, 10000,
            2300, 10000, 7200, 10000, 500, 10000,
            150, 10000, 850, 10000, 7250, 10000,
        )
        val SAMPLE_NEUTRAL_RATIONAL = intArrayOf(4800, 10000, 10000, 10000, 5600, 10000)
        val SINGULAR_ZERO_MATRIX_SRATIONAL = intArrayOf(
            0, 1, 0, 1, 0, 1,
            0, 1, 0, 1, 0, 1,
            0, 1, 0, 1, 0, 1,
        )
        val ZERO_DENOM_MATRIX_SRATIONAL = intArrayOf(
            1, 0, 0, 1, 0, 1,
            0, 1, 1, 1, 0, 1,
            0, 1, 0, 1, 1, 1,
        )
    }
}
