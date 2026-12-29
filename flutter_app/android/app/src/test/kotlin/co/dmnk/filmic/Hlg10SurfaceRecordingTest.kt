package co.dmnk.filmic

import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * JVM unit tests for Android hardware-Surface HLG10 capture planning, container orientation,
 * timestamp rebasing, and post-grade rotation deduplication (`S7b`).
 */
class Hlg10SurfaceRecordingTest {
    private companion object {
        const val API_32 = 32
        const val API_33 = 33
        const val API_34 = 34

        const val UHD_W = 3840
        const val UHD_H = 2160
        const val FHD_W = 1920
        const val FHD_H = 1080
        const val HD_W = 1280
        const val HD_H = 720
        const val FOUR_THREE_W = 1920
        const val FOUR_THREE_H = 1440
        const val ODD_W = 1921
        const val ODD_H = 1081
        const val EIGHT_K_W = 7680
        const val EIGHT_K_H = 4320

        const val ANGLE_0 = 0
        const val ANGLE_90 = 90
        const val ANGLE_180 = 180
        const val ANGLE_270 = 270

        const val UPTIME_BASE_US = 779_990_000_000L
        const val FRAME_30FPS_US = 33_333L
        const val FPS_30 = 30
        const val FPS_60 = 60
    }

    private data class Vec(val x: Int, val y: Int)

    private val up = Vec(0, -1)

    private fun rotateCw(v: Vec, degrees: Int): Vec {
        var cur = v
        repeat(VideoFrameGeometry.normalizeDegrees(degrees) / VideoFrameGeometry.QUARTER_TURN_DEGREES) {
            cur = Vec(-cur.y, cur.x)
        }
        return cur
    }

    private fun rotateCcw(v: Vec, degrees: Int): Vec = rotateCw(v, -degrees)

    private fun mirrorX(v: Vec): Vec = Vec(-v.x, v.y)

    private fun worldUpInSensor(sensor: Int, facing: LensFacingWire, device: Int): Vec {
        val upOnScreen = rotateCcw(up, device)
        val upInUprightImage = if (facing == LensFacingWire.FRONT) mirrorX(upOnScreen) else upOnScreen
        return rotateCcw(upInUprightImage, sensor)
    }

    @Test
    fun canUseHlg10SurfaceRequiresApi33Hlg10AndMain10Encoder() {
        assertTrue(
            Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = API_33,
                record10BitLog = true,
                effectiveLogSource = LogSourceWire.HLG10.wire,
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
            ),
        )
        assertTrue(
            Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = API_34,
                record10BitLog = true,
                effectiveLogSource = LogSourceWire.HLG10.wire,
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
            ),
        )
        assertFalse(
            Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = API_32,
                record10BitLog = true,
                effectiveLogSource = LogSourceWire.HLG10.wire,
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
            ),
        )
        assertFalse(
            Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = API_34,
                record10BitLog = false,
                effectiveLogSource = LogSourceWire.HLG10.wire,
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
            ),
        )
        assertFalse(
            Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = API_34,
                record10BitLog = true,
                effectiveLogSource = LogSourceWire.FILMIC_LOG_FROM_RAW.wire,
                supportedLogSource = LogSourceWire.FILMIC_LOG_FROM_RAW,
                supports10BitHdrEncode = true,
            ),
        )
        assertFalse(
            Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = API_34,
                record10BitLog = true,
                effectiveLogSource = LogSourceWire.HLG10.wire,
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = false,
            ),
        )
    }

    @Test
    fun selectSensorVideoSizeMatchesAspectBoundsAndRejectsOddDimensions() {
        val sensorSizes = listOf(
            EncodeSize(EIGHT_K_W, EIGHT_K_H),
            EncodeSize(UHD_W, UHD_H),
            EncodeSize(FOUR_THREE_W, FOUR_THREE_H),
            EncodeSize(ODD_W, ODD_H),
            EncodeSize(FHD_W, FHD_H),
            EncodeSize(HD_W, HD_H),
        )
        assertEquals(
            EncodeSize(UHD_W, UHD_H),
            Hlg10SurfaceRecording.selectSensorVideoSize(sensorSizes, UHD_W, UHD_H),
        )
        assertEquals(
            EncodeSize(UHD_W, UHD_H),
            Hlg10SurfaceRecording.selectSensorVideoSize(sensorSizes, UHD_H, UHD_W),
        )
        assertEquals(
            EncodeSize(FHD_W, FHD_H),
            Hlg10SurfaceRecording.selectSensorVideoSize(sensorSizes, FHD_H, FHD_W),
        )
        assertEquals(
            EncodeSize(HD_W, HD_H),
            Hlg10SurfaceRecording.selectSensorVideoSize(sensorSizes, HD_W, HD_H),
        )
        assertNull(
            Hlg10SurfaceRecording.selectSensorVideoSize(listOf(EncodeSize(ODD_W, ODD_H)), FHD_W, FHD_H),
        )
    }

    @Test
    fun muxerOrientationHintAndUprightDisplaySizeAreUprightAcrossAllCombinations() {
        val angles = listOf(ANGLE_0, ANGLE_90, ANGLE_180, ANGLE_270)
        val sensorSize = EncodeSize(UHD_W, UHD_H)
        for (facing in listOf(LensFacingWire.BACK, LensFacingWire.FRONT)) {
            for (sensor in angles) {
                for (device in angles) {
                    val hint = Hlg10SurfaceRecording.muxerOrientationHint(sensor, facing, device)
                    val rotatedUp = rotateCw(worldUpInSensor(sensor, facing, device), hint)
                    assertEquals("facing=$facing sensor=$sensor device=$device", up, rotatedUp)

                    val display = Hlg10SurfaceRecording.uprightDisplaySize(sensorSize, hint)
                    val expectedUpright = VideoFrameGeometry.uprightRecordingSize(
                        requestedWidth = UHD_W,
                        requestedHeight = UHD_H,
                        sensorOrientationDegrees = sensor,
                        facing = facing,
                        deviceOrientationDegrees = device,
                    )
                    assertEquals("display size facing=$facing sensor=$sensor device=$device", expectedUpright, display)
                }
            }
        }
    }

    @Test
    fun normalizeSurfacePtsUsRebasesUptimeAndEnforcesStrictMonotonicity() {
        val first = Hlg10SurfaceRecording.normalizeSurfacePtsUs(
            rawPtsUs = UPTIME_BASE_US,
            currentBasePtsUs = Hlg10SurfaceRecording.NO_BASE_PTS_US,
            lastPtsUs = -1L,
        )
        assertEquals(UPTIME_BASE_US, first.basePtsUs)
        assertEquals(0L, first.presentationTimeUs)

        val second = Hlg10SurfaceRecording.normalizeSurfacePtsUs(
            rawPtsUs = UPTIME_BASE_US + FRAME_30FPS_US,
            currentBasePtsUs = first.basePtsUs,
            lastPtsUs = first.presentationTimeUs,
        )
        assertEquals(FRAME_30FPS_US, second.presentationTimeUs)

        val duplicate = Hlg10SurfaceRecording.normalizeSurfacePtsUs(
            rawPtsUs = UPTIME_BASE_US + FRAME_30FPS_US,
            currentBasePtsUs = second.basePtsUs,
            lastPtsUs = second.presentationTimeUs,
        )
        assertEquals(FRAME_30FPS_US + 1L, duplicate.presentationTimeUs)
    }

    @Test
    fun effectiveDecodedRotationDegreesAvoidsDoubleRotationAndPreservesContainerRotation() {
        assertEquals(
            ANGLE_90,
            VideoClipDeveloper.effectiveDecodedRotationDegrees(
                containerRotationDegrees = ANGLE_90,
                decodedWidth = UHD_W,
                decodedHeight = UHD_H,
                uprightEncodeWidth = UHD_H,
                uprightEncodeHeight = UHD_W,
            ),
        )
        assertEquals(
            ANGLE_270,
            VideoClipDeveloper.effectiveDecodedRotationDegrees(
                containerRotationDegrees = ANGLE_270,
                decodedWidth = UHD_W,
                decodedHeight = UHD_H,
                uprightEncodeWidth = UHD_H,
                uprightEncodeHeight = UHD_W,
            ),
        )
        assertEquals(
            ANGLE_0,
            VideoClipDeveloper.effectiveDecodedRotationDegrees(
                containerRotationDegrees = ANGLE_90,
                decodedWidth = UHD_H,
                decodedHeight = UHD_W,
                uprightEncodeWidth = UHD_H,
                uprightEncodeHeight = UHD_W,
            ),
        )
        assertEquals(
            ANGLE_180,
            VideoClipDeveloper.effectiveDecodedRotationDegrees(
                containerRotationDegrees = ANGLE_180,
                decodedWidth = UHD_W,
                decodedHeight = UHD_H,
                uprightEncodeWidth = UHD_W,
                uprightEncodeHeight = UHD_H,
            ),
        )
    }

    @Test
    fun targetBitrateClampsWithinCinemaBounds() {
        val uhd60 = Hlg10SurfaceRecording.targetBitrateBps(UHD_W, UHD_H, FPS_60)
        val hd30 = Hlg10SurfaceRecording.targetBitrateBps(HD_W, HD_H, FPS_30)
        assertTrue(uhd60 in Hlg10SurfaceRecording.MIN_HLG10_BITRATE_BPS..Hlg10SurfaceRecording.MAX_HLG10_BITRATE_BPS)
        assertTrue(hd30 in Hlg10SurfaceRecording.MIN_HLG10_BITRATE_BPS..Hlg10SurfaceRecording.MAX_HLG10_BITRATE_BPS)
        assertTrue(uhd60 > hd30)
    }

    @Test
    fun hlg10ConstraintsNegotiateMixedStandardOrP010AndRejectFakeCpu10BitInflation() {
        val standardProfile = 1L
        val hlg10Profile = 2L

        // Empty or [STANDARD, HLG10] constraints co-exist directly with standard 8-bit YUV preview.
        assertEquals(
            Hlg10SurfaceRecording.Hlg10PreviewMode.STANDARD_YUV_420,
            Hlg10SurfaceRecording.resolvePreviewMode(emptySet(), standardProfile, hasP010PreviewOutput = false),
        )
        assertEquals(
            Hlg10SurfaceRecording.Hlg10PreviewMode.STANDARD_YUV_420,
            Hlg10SurfaceRecording.resolvePreviewMode(
                setOf(standardProfile, hlg10Profile),
                standardProfile,
                hasP010PreviewOutput = false,
            ),
        )
        assertEquals(
            LogSourceWire.HLG10 to true,
            CameraSelector.resolveLogSourceCapability(
                sdkInt = API_34,
                supportsHlg10Profile = true,
                hlg10Constraints = setOf(standardProfile, hlg10Profile),
                standardProfile = standardProfile,
                hasP010PreviewOutput = false,
                hasHardware10BitEncoder = true,
            ),
        )

        // Exclusive [HLG10] constraints (e.g. Pixel Fold / Pixel 9 Pro) use YCBCR_P010 when offered.
        assertEquals(
            Hlg10SurfaceRecording.Hlg10PreviewMode.P010_HLG10,
            Hlg10SurfaceRecording.resolvePreviewMode(
                setOf(hlg10Profile),
                standardProfile,
                hasP010PreviewOutput = true,
            ),
        )
        assertEquals(
            LogSourceWire.HLG10 to true,
            CameraSelector.resolveLogSourceCapability(
                sdkInt = API_34,
                supportsHlg10Profile = true,
                hlg10Constraints = setOf(hlg10Profile),
                standardProfile = standardProfile,
                hasP010PreviewOutput = true,
                hasHardware10BitEncoder = true,
            ),
        )
        assertEquals(
            EncodeSize(FHD_W, FHD_H),
            Hlg10SurfaceRecording.selectP010PreviewSize(
                availableP010Sizes = listOf(EncodeSize(UHD_W, UHD_H), EncodeSize(FOUR_THREE_W, FOUR_THREE_H), EncodeSize(FHD_W, FHD_H)),
                aspectReferenceWidth = UHD_W,
                aspectReferenceHeight = UHD_H,
            ),
        )

        // Exclusive [HLG10] without YCBCR_P010 reports honest NONE/false instead of fake 10-bit CPU staging.
        assertNull(
            Hlg10SurfaceRecording.resolvePreviewMode(
                setOf(hlg10Profile),
                standardProfile,
                hasP010PreviewOutput = false,
            ),
        )
        assertEquals(
            LogSourceWire.NONE to false,
            CameraSelector.resolveLogSourceCapability(
                sdkInt = API_34,
                supportsHlg10Profile = true,
                hlg10Constraints = setOf(hlg10Profile),
                standardProfile = standardProfile,
                hasP010PreviewOutput = false,
                hasHardware10BitEncoder = true,
            ),
        )
        // Cameras without HLG10 never advertise phantom FILMIC_LOG_FROM_RAW.
        assertEquals(
            LogSourceWire.NONE to false,
            CameraSelector.resolveLogSourceCapability(
                sdkInt = API_34,
                supportsHlg10Profile = false,
                hlg10Constraints = emptySet(),
                standardProfile = standardProfile,
                hasP010PreviewOutput = true,
                hasHardware10BitEncoder = true,
            ),
        )
        assertThrows(CameraPluginException.InvalidArgument::class.java) {
            VideoRecordingSession.validate10BitLog(
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
                logSource = LogSourceWire.FILMIC_LOG_FROM_RAW.wire,
            )
        }

        // Runtime CPU fallback is 100% honest: is10BitLog = false, logSource = "none".
        val fallbackProfile = VideoRecordingSession.resolveCpuStagedRecordingProfile(
            supportedLogSource = LogSourceWire.HLG10,
            supports10BitHdrEncode = true,
            record10BitLog = true,
            logSource = LogSourceWire.HLG10.wire,
        )
        assertFalse(fallbackProfile.is10BitLog)
        assertEquals(LogSourceWire.NONE.wire, fallbackProfile.logSource)
    }

    @Test
    fun sliceP010MsbPlaneExposesTopEightBitsZeroCopyAndAlignsSharedOriginPts() {
        val width = 4
        val height = 2
        val pixelStride = 2
        val rowStride = width * pixelStride
        val tenBitSample = 720 // 720 >> 2 == 180
        val expectedMsb = tenBitSample ushr 2
        val packedP010Word = (tenBitSample shl 6) and 0xFFFF
        val p010Buffer = ByteBuffer.allocateDirect(rowStride * height).order(ByteOrder.nativeOrder())
        repeat(width * height) {
            p010Buffer.putShort(packedP010Word.toShort())
        }
        p010Buffer.flip()

        val msbSlice = FilmicNativePreviewBridge.sliceP010MsbPlane(p010Buffer)
        assertNotNull(msbSlice)
        val slice = checkNotNull(msbSlice)
        assertTrue(slice.isDirect)
        for (y in 0 until height) {
            for (x in 0 until width) {
                val sampleByte = slice.get(y * rowStride + x * pixelStride).toInt() and 0xFF
                assertEquals(expectedMsb, sampleByte)
            }
        }
        val meanLuma = CameraExposureMath.sampleYPlaneLuma(slice, width, height, rowStride, pixelStride)
        assertEquals(expectedMsb.toDouble(), meanLuma ?: 0.0, 1e-6)

        // Shared elapsedRealtime origin preserves initial frame offset relative to audio clock.
        val sharedFirst = Hlg10SurfaceRecording.normalizeSurfacePtsUs(
            rawPtsUs = UPTIME_BASE_US + 18_000L,
            currentBasePtsUs = Hlg10SurfaceRecording.NO_BASE_PTS_US,
            lastPtsUs = -1L,
            recordingOriginUs = UPTIME_BASE_US,
        )
        assertEquals(UPTIME_BASE_US, sharedFirst.basePtsUs)
        assertEquals(18_000L, sharedFirst.presentationTimeUs)
    }

    @Test
    fun p010PreviewBufferCountProvidesFullPipelineHeadroom() {
        assertEquals(8, ActiveCameraSessionLifecycle.P010_PREVIEW_IMAGE_BUFFER_COUNT)
        assertEquals(8, ActiveCameraSessionLifecycle.computeRawImageBufferCount(4000, 3000, android.graphics.ImageFormat.RAW_SENSOR))
        assertEquals(2, ActiveCameraSessionLifecycle.computeRawImageBufferCount(8000, 6000, android.graphics.ImageFormat.RAW_SENSOR))
        assertEquals(2, ActiveCameraSessionLifecycle.computeRawImageBufferCount(16000, 12000, android.graphics.ImageFormat.RAW_SENSOR))
        assertEquals(2, ActiveCameraSessionLifecycle.computeRawImageBufferCount(0, 0, android.graphics.ImageFormat.RAW_SENSOR))
        assertEquals(
            listOf(EncodeSize(FHD_W, FHD_H), EncodeSize(HD_W, HD_H)),
            CameraSessionConfigurer.filterSizesWithinBounds(
                listOf(EncodeSize(UHD_W, UHD_H), EncodeSize(FOUR_THREE_W, FOUR_THREE_H), EncodeSize(FHD_W, FHD_H), EncodeSize(HD_W, HD_H)),
                CameraSessionConfigurer.FALLBACK_PREVIEW_MAX_LONG_SIDE,
                CameraSessionConfigurer.FALLBACK_PREVIEW_MAX_SHORT_SIDE,
            ),
        )
        assertTrue(CameraSessionConfigurer.isLegacyHardwareLevel(android.hardware.camera2.CameraMetadata.INFO_SUPPORTED_HARDWARE_LEVEL_LEGACY))
        assertFalse(CameraSessionConfigurer.isLegacyHardwareLevel(android.hardware.camera2.CameraMetadata.INFO_SUPPORTED_HARDWARE_LEVEL_FULL))
    }
}
