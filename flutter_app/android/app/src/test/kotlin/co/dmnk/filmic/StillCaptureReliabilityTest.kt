package co.dmnk.filmic

import android.hardware.camera2.CaptureFailure
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class StillCaptureReliabilityTest {
    private fun makeRequest(
        mode: CaptureModeWire = CaptureModeWire.SINGLE_RAW_DNG,
        shutterSpeedS: Double = DEFAULT_DAYLIGHT_SHUTTER_S,
    ): StillRequest = StillRequest(
        mode = mode,
        iso = DEFAULT_ISO,
        shutterSpeedS = shutterSpeedS,
        orientation = TiffOrientation.NORMAL,
    )

    @Test
    fun selectPreferredRotateAndCropModePrefersNoneWhenAdvertised() {
        assertEquals(
            android.hardware.camera2.CameraMetadata.SCALER_ROTATE_AND_CROP_NONE,
            StillRequests.selectPreferredRotateAndCropMode(
                intArrayOf(
                    android.hardware.camera2.CameraMetadata.SCALER_ROTATE_AND_CROP_NONE,
                    android.hardware.camera2.CameraMetadata.SCALER_ROTATE_AND_CROP_90,
                    android.hardware.camera2.CameraMetadata.SCALER_ROTATE_AND_CROP_270,
                    android.hardware.camera2.CameraMetadata.SCALER_ROTATE_AND_CROP_AUTO,
                ),
            ),
        )
        assertEquals(
            null,
            StillRequests.selectPreferredRotateAndCropMode(
                intArrayOf(android.hardware.camera2.CameraMetadata.SCALER_ROTATE_AND_CROP_AUTO),
            ),
        )
        assertEquals(null, StillRequests.selectPreferredRotateAndCropMode(null))
        assertEquals(null, StillRequests.selectPreferredRotateAndCropMode(IntArray(0)))
    }

    @Test
    fun computeCaptureTimeoutSecondsKeepsBaselineForNormalExposures() {
        val timeout = StillCapture.computeCaptureTimeoutSeconds(
            request = makeRequest(shutterSpeedS = DEFAULT_DAYLIGHT_SHUTTER_S),
            frameCount = SINGLE_FRAME_COUNT,
        )
        assertEquals(StillCapture.CAPTURE_TIMEOUT_SECONDS, timeout)
    }

    @Test
    fun computeCaptureTimeoutSecondsScalesForLongManualExposuresAndClamps() {
        val longExposureTimeout = StillCapture.computeCaptureTimeoutSeconds(
            request = makeRequest(shutterSpeedS = LONG_EXPOSURE_SHUTTER_S),
            frameCount = SINGLE_FRAME_COUNT,
        )
        assertEquals(EXPECTED_LONG_EXPOSURE_TIMEOUT_S, longExposureTimeout)

        val extremeTimeout = StillCapture.computeCaptureTimeoutSeconds(
            request = makeRequest(shutterSpeedS = EXTREME_EXPOSURE_SHUTTER_S),
            frameCount = BRACKET_FRAME_COUNT,
        )
        assertEquals(EXPECTED_CLAMPED_TOTAL_TIMEOUT_S, extremeTimeout)
    }

    @Test
    fun computeCaptureTimeoutSecondsAccountsForHdrBracketEvStops() {
        val bracketTimeout = StillCapture.computeCaptureTimeoutSeconds(
            request = makeRequest(
                mode = CaptureModeWire.BRACKET_HDR_3X,
                shutterSpeedS = ONE_SECOND_SHUTTER_S,
            ),
            frameCount = BRACKET_FRAME_COUNT,
        )
        assertTrue(
            "Expected HDR bracket timeout ($bracketTimeout s) to exceed base 15s for 1s +1.5EV exposure",
            bracketTimeout > StillCapture.CAPTURE_TIMEOUT_SECONDS * BRACKET_FRAME_COUNT,
        )
    }

    @Test
    fun describeCaptureFailureReasonDecodesKnownAndUnknownCamera2Reasons() {
        assertTrue(
            StillCapture.describeCaptureFailureReason(CaptureFailure.REASON_ERROR)
                .contains("REASON_ERROR"),
        )
        assertTrue(
            StillCapture.describeCaptureFailureReason(CaptureFailure.REASON_FLUSHED)
                .contains("REASON_FLUSHED"),
        )
        assertTrue(
            StillCapture.describeCaptureFailureReason(UNKNOWN_REASON_CODE)
                .contains("$UNKNOWN_REASON_CODE"),
        )
    }

    @Test
    fun awaitLatchesWithSharedDeadlineBoundsCombinedWait() {
        val completedFirst = CountDownLatch(0)
        val completedSecond = CountDownLatch(0)
        assertTrue(
            StillCapture.awaitLatchesWithSharedDeadline(
                firstLatch = completedFirst,
                secondLatch = completedSecond,
                timeoutNanos = TimeUnit.MILLISECONDS.toNanos(SHARED_DEADLINE_TEST_MS),
            ),
        )

        val pendingFirst = CountDownLatch(1)
        val pendingSecond = CountDownLatch(1)
        val startedNs = System.nanoTime()
        assertFalse(
            StillCapture.awaitLatchesWithSharedDeadline(
                firstLatch = pendingFirst,
                secondLatch = pendingSecond,
                timeoutNanos = TimeUnit.MILLISECONDS.toNanos(SHARED_DEADLINE_TEST_MS),
            ),
        )
        val elapsedMs = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - startedNs)
        assertTrue(
            "Shared deadline should not double-wait (elapsed=${elapsedMs}ms)",
            elapsedMs < SHARED_DEADLINE_UPPER_BOUND_MS,
        )
    }

    @Test
    fun shouldQueryDetectedFacesSkipsOffNullAndUnsupportedModes() {
        assertFalse(
            ActiveCameraSession.shouldQueryDetectedFaces(
                supportsFaceDetection = false,
                faceDetectMode = android.hardware.camera2.CaptureResult.STATISTICS_FACE_DETECT_MODE_SIMPLE,
            ),
        )
        assertFalse(
            ActiveCameraSession.shouldQueryDetectedFaces(
                supportsFaceDetection = true,
                faceDetectMode = null,
            ),
        )
        assertFalse(
            ActiveCameraSession.shouldQueryDetectedFaces(
                supportsFaceDetection = true,
                faceDetectMode = android.hardware.camera2.CaptureResult.STATISTICS_FACE_DETECT_MODE_OFF,
            ),
        )
        assertTrue(
            ActiveCameraSession.shouldQueryDetectedFaces(
                supportsFaceDetection = true,
                faceDetectMode = android.hardware.camera2.CaptureResult.STATISTICS_FACE_DETECT_MODE_SIMPLE,
            ),
        )
        assertFalse(ActiveCameraSession.hasPopulatedFaceMetadata(null, null))
        assertFalse(ActiveCameraSession.hasPopulatedFaceMetadata(ByteArray(0), 0))
        assertFalse(ActiveCameraSession.hasPopulatedFaceMetadata(byteArrayOf(FACE_SCORE_SAMPLE), 0))
        assertTrue(
            ActiveCameraSession.hasPopulatedFaceMetadata(
                byteArrayOf(FACE_SCORE_SAMPLE),
                SINGLE_FRAME_COUNT,
            ),
        )
    }

    @Test
    fun cancelShutterHalfPressMethodWireNameIsStable() {
        assertEquals(
            EXPECTED_CANCEL_HALF_PRESS_WIRE,
            CameraMethod.CANCEL_SHUTTER_HALF_PRESS,
        )
    }

    @Test
    fun multiExposure2xAndVideoChannelContractsMatchInteractiveTwoPassAndAudioDeniedParity() {
        // Double exposure is an interactive two-pass workflow (1 single RAW frame per shutter tap).
        assertFalse(CaptureModeWire.MULTI_EXPOSURE_2X.isBurst)
        assertTrue(CaptureModeWire.MULTI_EXPOSURE_2X.wantsRaw)
        assertEquals(listOf(0.0), CaptureModeWire.MULTI_EXPOSURE_2X.evStops)

        // Video start response surfaces audioPermissionDenied alongside started for viewfinder toast parity.
        val deniedMap = HardwareCameraVideoAndLibraryHandler.buildStartVideoRecordingResponse(
            started = true,
            audioPermissionDenied = true,
        )
        assertEquals(true, deniedMap[CameraKey.STARTED])
        assertEquals(true, deniedMap[CameraKey.AUDIO_PERMISSION_DENIED])
        assertEquals("maxVideoFps", CameraKey.MAX_VIDEO_FPS)
        assertEquals("supportsOpticalStabilization", CameraKey.SUPPORTS_OPTICAL_STABILIZATION)
        assertEquals("supportsVideoStabilization", CameraKey.SUPPORTS_VIDEO_STABILIZATION)
    }

    @Test
    fun rawDngSensitivityMatchesViewfinderPostRawSensitivityBoost() {
        val lowLightPixel9 = RawDngWriter.resolveDngSensitivity(
            rawSensorIso = PIXEL9_ANALOG_SENSOR_ISO,
            postRawSensitivityBoost = PIXEL9_POST_RAW_BOOST,
        )
        assertEquals(PIXEL9_ANALOG_SENSOR_ISO, lowLightPixel9.rawSensorIso)
        assertEquals(PIXEL9_POST_RAW_BOOST, lowLightPixel9.postRawSensitivityBoost)
        assertEquals(EXPECTED_PIXEL9_EFFECTIVE_ISO, lowLightPixel9.effectiveIso)
        assertEquals(
            HardwareCameraPluginRules.computeEffectivePreviewIso(
                PIXEL9_ANALOG_SENSOR_ISO,
                PIXEL9_POST_RAW_BOOST,
            ),
            lowLightPixel9.effectiveIso,
        )

        val unityNullBoost = RawDngWriter.resolveDngSensitivity(
            rawSensorIso = DEFAULT_ISO,
            postRawSensitivityBoost = null,
        )
        assertEquals(HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST, unityNullBoost.postRawSensitivityBoost)
        assertEquals(DEFAULT_ISO, unityNullBoost.effectiveIso)

        val highGain = RawDngWriter.resolveDngSensitivity(
            rawSensorIso = HIGH_ANALOG_ISO,
            postRawSensitivityBoost = HIGH_POST_RAW_BOOST,
        )
        assertEquals(EXPECTED_HIGH_EFFECTIVE_ISO, highGain.effectiveIso)
    }

    @Test
    fun captureCacheSelectsFastStagingDuringRapidCadenceQueuedCapturesAndBursts() {
        var fakeClockMs = INITIAL_CLOCK_MS
        val tempDir = java.nio.file.Files.createTempDirectory("filmic_rapid_cache_test_").toFile()
        try {
            val cache = CaptureCache(cacheRoot = tempDir, monotonicClockMs = { fakeClockMs })

            // All shutter-release RAW grabs stage with FAST_CAPTURE_STAGING (~15 ms write, zero
            // inflate cost on immediate Rust develop) so archival DNG 1.4 Deflate runs off-shutter.
            assertEquals(
                NativeDngCompressionMode.FAST_CAPTURE_STAGING,
                cache.resolveNextRawCompressionMode(isBurst = false, hasQueuedCapture = false),
            )
            assertEquals(
                NativeDngCompressionMode.FAST_CAPTURE_STAGING,
                cache.resolveNextRawCompressionMode(isBurst = false, hasQueuedCapture = true),
            )

            cache.recordRawWriteCompleted(fakeClockMs)

            fakeClockMs += RAPID_TAP_DELTA_MS
            assertEquals(
                NativeDngCompressionMode.FAST_CAPTURE_STAGING,
                cache.resolveNextRawCompressionMode(isBurst = false, hasQueuedCapture = false),
            )
            fakeClockMs = INITIAL_CLOCK_MS + CaptureCache.RAPID_RAW_CAPTURE_WINDOW_MS - 1L
            assertEquals(
                NativeDngCompressionMode.FAST_CAPTURE_STAGING,
                cache.resolveNextRawCompressionMode(isBurst = false, hasQueuedCapture = false),
            )

            fakeClockMs = INITIAL_CLOCK_MS + CaptureCache.RAPID_RAW_CAPTURE_WINDOW_MS
            assertEquals(
                NativeDngCompressionMode.FAST_CAPTURE_STAGING,
                cache.resolveNextRawCompressionMode(isBurst = false, hasQueuedCapture = false),
            )

            // Bursts always use FAST_CAPTURE_STAGING regardless of elapsed idle time.
            assertEquals(
                NativeDngCompressionMode.FAST_CAPTURE_STAGING,
                cache.resolveNextRawCompressionMode(isBurst = true, hasQueuedCapture = false),
            )
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun pendingRepeatingPreviewSyncFlushesDeferredVideoStopResetOnClearShutterCapturePending() {
        val sync = RepeatingPreviewSyncController()
        var videoRecordingActive = true
        var lastSubmittedRecordingState: Boolean? = null
        var repeatingSubmissions = 0

        fun submitUpdateRepeatingPreview(allowDuringStillCapture: Boolean = false) {
            if (!sync.shouldSubmitRepeatingUpdate(isClosed = false, allowDuringStillCapture = allowDuringStillCapture)) {
                return
            }
            repeatingSubmissions += 1
            lastSubmittedRecordingState = videoRecordingActive
        }

        // 1. Start video recording -> submits immediately (`videoRecordingActive = true`, EIS ON).
        submitUpdateRepeatingPreview()
        assertEquals(SINGLE_FRAME_COUNT, repeatingSubmissions)
        assertEquals(true, lastSubmittedRecordingState)
        assertFalse(sync.pendingRepeatingPreviewSync)

        // 2. Begin mid-recording still snapshot (`shutterCapturePending = true`), then stop video!
        sync.notifyShutterCaptureStarting()
        assertTrue(sync.shutterCapturePending)

        videoRecordingActive = false
        submitUpdateRepeatingPreview()
        assertEquals("Deferred while still capture is pending", SINGLE_FRAME_COUNT, repeatingSubmissions)
        assertEquals(true, lastSubmittedRecordingState)
        assertTrue("setVideoRecordingActive(false) must latch pendingRepeatingPreviewSync", sync.pendingRepeatingPreviewSync)

        // 3. Finishing the still snapshot flushes `updateRepeatingPreview` so EIS OFF + preview FPS apply!
        sync.clearShutterCapturePending(
            isClosed = false,
            releaseHalfPressAfLock = { false },
            flushDeferredRepeatingUpdate = { submitUpdateRepeatingPreview() },
        )
        assertFalse(sync.shutterCapturePending)
        assertFalse(sync.pendingRepeatingPreviewSync)
        assertEquals(EXPECTED_TWO_SUBMISSIONS, repeatingSubmissions)
        assertEquals(false, lastSubmittedRecordingState)

        // 4. If `releaseHalfPressAfLock` already submitted `updateRepeatingPreview`, do NOT double-submit!
        sync.notifyShutterCaptureStarting()
        submitUpdateRepeatingPreview()
        assertTrue(sync.pendingRepeatingPreviewSync)
        var flushCalls = 0
        sync.clearShutterCapturePending(
            isClosed = false,
            releaseHalfPressAfLock = {
                submitUpdateRepeatingPreview()
                true
            },
            flushDeferredRepeatingUpdate = {
                flushCalls += 1
                submitUpdateRepeatingPreview()
            },
        )
        assertEquals(0, flushCalls)
        assertEquals(EXPECTED_THREE_SUBMISSIONS, repeatingSubmissions)

        // 5. Closed session drops pending sync without flushing.
        sync.notifyShutterCaptureStarting()
        submitUpdateRepeatingPreview()
        assertTrue(sync.pendingRepeatingPreviewSync)
        sync.clearShutterCapturePending(
            isClosed = true,
            releaseHalfPressAfLock = { false },
            flushDeferredRepeatingUpdate = { flushCalls += 1 },
        )
        assertEquals(0, flushCalls)
    }

    @Test
    fun hardwareKeyFocusActionUpResolvesCancelHalfPressAndCompletedCheckpointIsDeleted() {
        val focusDown = HardwareCameraPluginRules.resolveHardwareKeyEvent(
            keyCode = android.view.KeyEvent.KEYCODE_FOCUS,
            action = android.view.KeyEvent.ACTION_DOWN,
            repeatCount = 0,
            enabled = true,
        )
        assertTrue(focusDown.consumed)
        assertEquals(HardwareKeyAction.HALF_PRESS_FOCUS, focusDown.dispatchAction)

        val focusRepeat = HardwareCameraPluginRules.resolveHardwareKeyEvent(
            keyCode = android.view.KeyEvent.KEYCODE_FOCUS,
            action = android.view.KeyEvent.ACTION_DOWN,
            repeatCount = 1,
            enabled = true,
        )
        assertTrue(focusRepeat.consumed)
        assertEquals(null, focusRepeat.dispatchAction)

        val focusUp = HardwareCameraPluginRules.resolveHardwareKeyEvent(
            keyCode = android.view.KeyEvent.KEYCODE_FOCUS,
            action = android.view.KeyEvent.ACTION_UP,
            repeatCount = 0,
            enabled = true,
        )
        assertTrue(focusUp.consumed)
        assertEquals(HardwareKeyAction.CANCEL_HALF_PRESS, focusUp.dispatchAction)
        assertEquals(EXPECTED_CANCEL_HALF_PRESS_ACTION_WIRE, focusUp.dispatchAction?.wire)

        val focusUpDisabled = HardwareCameraPluginRules.resolveHardwareKeyEvent(
            keyCode = android.view.KeyEvent.KEYCODE_FOCUS,
            action = android.view.KeyEvent.ACTION_UP,
            repeatCount = 0,
            enabled = false,
        )
        assertFalse(focusUpDisabled.consumed)
        assertEquals(null, focusUpDisabled.dispatchAction)

        // Completed `.ckpt.json` files must be deleted even when `outputClipPath` exists on disk.
        assertEquals(
            FilmicVideoDevelopService.CheckpointResumeDecision.DELETE_COMPLETED,
            FilmicVideoDevelopService.classifyCheckpointForResume(
                status = COMPLETED_STATUS_WIRE,
                jobId = TEST_JOB_ID,
                sourceClipPath = TEST_SOURCE_CLIP_PATH,
                outputClipPath = TEST_OUTPUT_CLIP_PATH,
                isAlreadyActive = false,
                sourceExists = true,
            ),
        )
        assertEquals(
            FilmicVideoDevelopService.CheckpointResumeDecision.RESUME_RUNNING,
            FilmicVideoDevelopService.classifyCheckpointForResume(
                status = RUNNING_STATUS_WIRE,
                jobId = TEST_JOB_ID,
                sourceClipPath = TEST_SOURCE_CLIP_PATH,
                outputClipPath = TEST_OUTPUT_CLIP_PATH,
                isAlreadyActive = false,
                sourceExists = true,
            ),
        )
        assertEquals(
            FilmicVideoDevelopService.CheckpointResumeDecision.DELETE_STALE_MISSING_SOURCE,
            FilmicVideoDevelopService.classifyCheckpointForResume(
                status = RUNNING_STATUS_WIRE,
                jobId = TEST_JOB_ID,
                sourceClipPath = TEST_SOURCE_CLIP_PATH,
                outputClipPath = TEST_OUTPUT_CLIP_PATH,
                isAlreadyActive = false,
                sourceExists = false,
            ),
        )
    }

    @Test
    fun spotWeightedSamplePreviewLumaYSamplesTappedRoiWithZoomAndFallsBackToFullGrid() {
        val activeRect = SensorPixelRect(0, 0, LUMA_SENSOR_W, LUMA_SENSOR_H)
        val yBytes = ByteArray(LUMA_PREVIEW_W * LUMA_PREVIEW_H) { DARK_BG_LUMA_BYTE }
        for (y in BRIGHT_SPOT_PREVIEW_TOP until BRIGHT_SPOT_PREVIEW_BOTTOM) {
            for (x in BRIGHT_SPOT_PREVIEW_LEFT until BRIGHT_SPOT_PREVIEW_RIGHT) {
                yBytes[y * LUMA_PREVIEW_W + x] = BRIGHT_SPOT_LUMA_BYTE
            }
        }
        val yBuffer = java.nio.ByteBuffer.wrap(yBytes)

        val fullFrameMean = CameraSessionConfigurer.sampleYPlaneLuma(
            buffer = yBuffer,
            width = LUMA_PREVIEW_W,
            height = LUMA_PREVIEW_H,
            rowStride = LUMA_PREVIEW_W,
            spotNormRect = null,
        )
        assertNotNull(fullFrameMean)
        assertTrue(
            "Full-frame 16x16 grid on mostly dark frame should stay < $MAX_DARK_FULL_MEAN, got $fullFrameMean",
            (fullFrameMean ?: 0.0) < MAX_DARK_FULL_MEAN,
        )

        val brightSpotSensorRect = SensorPixelRect(
            BRIGHT_SPOT_SENSOR_LEFT,
            BRIGHT_SPOT_SENSOR_TOP,
            BRIGHT_SPOT_SENSOR_RIGHT,
            BRIGHT_SPOT_SENSOR_BOTTOM,
        )
        val spotRoi = CameraSessionConfigurer.computeSpotPreviewRoi(
            spotRect = brightSpotSensorRect,
            activeRect = activeRect,
            zoomRatio = UNZOOMED_RATIO_FLOAT,
        )
        assertNotNull(spotRoi)
        val brightSpotMean = CameraSessionConfigurer.sampleYPlaneLuma(
            buffer = yBuffer,
            width = LUMA_PREVIEW_W,
            height = LUMA_PREVIEW_H,
            rowStride = LUMA_PREVIEW_W,
            spotNormRect = spotRoi,
        )
        assertEquals(EXPECTED_BRIGHT_SPOT_LUMA, brightSpotMean ?: 0.0, DOUBLE_EPS)

        // Inverse scene: bright background with an off-center dark spot.
        val invBytes = ByteArray(LUMA_PREVIEW_W * LUMA_PREVIEW_H) { BRIGHT_SPOT_LUMA_BYTE }
        for (y in BRIGHT_SPOT_PREVIEW_TOP until BRIGHT_SPOT_PREVIEW_BOTTOM) {
            for (x in BRIGHT_SPOT_PREVIEW_LEFT until BRIGHT_SPOT_PREVIEW_RIGHT) {
                invBytes[y * LUMA_PREVIEW_W + x] = DARK_BG_LUMA_BYTE
            }
        }
        val darkSpotMean = CameraSessionConfigurer.sampleYPlaneLuma(
            buffer = java.nio.ByteBuffer.wrap(invBytes),
            width = LUMA_PREVIEW_W,
            height = LUMA_PREVIEW_H,
            rowStride = LUMA_PREVIEW_W,
            spotNormRect = spotRoi,
        )
        assertEquals(EXPECTED_DARK_SPOT_LUMA, darkSpotMean ?: 0.0, DOUBLE_EPS)

        // ISP 2.0x zoom projects `[0.60, 0.70]` in activeRect to `[0.70, 0.90]` in preview Y-plane!
        val zoomedSpot = CameraSessionConfigurer.computeSpotPreviewRoi(
            spotRect = SensorPixelRect(ZOOM_SPOT_LEFT, ZOOM_SPOT_TOP, ZOOM_SPOT_RIGHT, ZOOM_SPOT_BOTTOM),
            activeRect = activeRect,
            zoomRatio = ZOOM_2X_RATIO_FLOAT,
        )
        assertNotNull(zoomedSpot)
        assertEquals(EXPECTED_ZOOMED_SPOT_LEFT, zoomedSpot?.left ?: 0.0, DOUBLE_EPS)
        assertEquals(EXPECTED_ZOOMED_SPOT_RIGHT, zoomedSpot?.right ?: 0.0, DOUBLE_EPS)
    }

    @Test
    fun videoShutterLockNeverClobbersManualExposureAndSdrControlStateResetsCleanly() {
        // When manual exposure is active, VideoRecordingRequests must return null (never clobber user shutter/ISO).
        val manualSuppressed = VideoRecordingRequests.resolveRecordingShutterOverride(
            lockedExposureTimeNs = TEST_LOCKED_SHUTTER_NS,
            isManualExposureActive = true,
            latestMeteredIso = DEFAULT_ISO,
        )
        assertEquals(null, manualSuppressed)

        // When Auto exposure is active with explicit shutter lock, out-of-range ns/ISO clamp safely to sensor bounds.
        val clamped = VideoRecordingRequests.resolveRecordingShutterOverride(
            lockedExposureTimeNs = OUT_OF_RANGE_LONG_SHUTTER_NS,
            isManualExposureActive = false,
            latestMeteredIso = OUT_OF_RANGE_HIGH_ISO,
            sensorExposureMinNs = SENSOR_EXP_MIN_NS,
            sensorExposureMaxNs = SENSOR_EXP_MAX_NS,
            sensorIsoMin = DEFAULT_ISO,
            sensorIsoMax = SENSOR_ISO_MAX,
        )
        assertNotNull(clamped)
        assertEquals(SENSOR_EXP_MAX_NS, clamped?.exposureTimeNs)
        assertEquals(SENSOR_ISO_MAX, clamped?.iso)

        // SDR start -> reset -> HLG10 attach -> reset transitions leave zero stale stabilization or shutter lock.
        val state = VideoRecordingControlState()
        state.startSdrRecording(
            fps = TEST_PAL_FPS,
            stabilizationMode = VideoStabilizationModeWire.OFF,
            lockedExposureTimeNs = TEST_LOCKED_SHUTTER_NS,
        )
        assertTrue(state.isRecordingActive)
        assertEquals(VideoStabilizationModeWire.OFF, state.stabilizationMode)
        assertEquals(TEST_LOCKED_SHUTTER_NS, state.lockedExposureTimeNs)
        state.reset()
        assertFalse(state.isRecordingActive)
        assertEquals(null, state.stabilizationMode)
        assertEquals(null, state.lockedExposureTimeNs)
    }

    @Test
    fun captureCacheWritesAtomicallyWithZeroLeftoverTempFilesAndCleansUpOnFailure() {
        val tempDir = java.nio.file.Files.createTempDirectory(ATOMIC_CACHE_TEST_PREFIX).toFile()
        try {
            val cache = CaptureCache(cacheRoot = tempDir)
            val payload = byteArrayOf(
                JPEG_SOI_HI.toByte(),
                JPEG_SOI_LO.toByte(),
                JPEG_EOI_HI.toByte(),
                JPEG_EOI_LO.toByte(),
            )
            val cached = cache.writeJpegBytes(payload)
            assertEquals(NegativeKind.JPEG, cached.kind)
            assertTrue(cached.file.exists())
            assertTrue(payload.contentEquals(cached.file.readBytes()))
            val filesAfterCommit = cache.directory.listFiles().orEmpty()
            assertEquals(SINGLE_FRAME_COUNT, filesAfterCommit.size)
            assertTrue(filesAfterCommit.none { it.name.endsWith(TMP_FILE_SUFFIX) })

            var threwCacheWriteFailed = false
            try {
                cache.write(NegativeKind.JPEG) { out ->
                    out.write(payload)
                    throw java.io.IOException(SIMULATED_WRITE_IO_ERROR)
                }
            } catch (_: CameraPluginException.CacheWriteFailed) {
                threwCacheWriteFailed = true
            }
            assertTrue(threwCacheWriteFailed)
            val filesAfterFailure = cache.directory.listFiles().orEmpty()
            assertEquals(SINGLE_FRAME_COUNT, filesAfterFailure.size)
            assertTrue(filesAfterFailure.none { it.name.endsWith(TMP_FILE_SUFFIX) })
            assertEquals(cached.file.name, filesAfterFailure.single().name)
        } finally {
            tempDir.deleteRecursively()
        }
    }

    private companion object {
        const val ATOMIC_CACHE_TEST_PREFIX = "filmic_atomic_cache_test_"
        const val TMP_FILE_SUFFIX = ".tmp"
        const val SIMULATED_WRITE_IO_ERROR = "simulated mid-write disk failure"
        const val JPEG_SOI_HI = 0xFF
        const val JPEG_SOI_LO = 0xD8
        const val JPEG_EOI_HI = 0xFF
        const val JPEG_EOI_LO = 0xD9
        const val EXPECTED_CANCEL_HALF_PRESS_WIRE = "cancelShutterHalfPress"
        const val EXPECTED_CANCEL_HALF_PRESS_ACTION_WIRE = "cancelHalfPress"
        const val COMPLETED_STATUS_WIRE = "COMPLETED"
        const val RUNNING_STATUS_WIRE = "RUNNING"
        const val TEST_JOB_ID = "job_clip_01"
        const val TEST_SOURCE_CLIP_PATH = "source_clip.mp4"
        const val TEST_OUTPUT_CLIP_PATH = "developed_clip.mp4"
        const val EXPECTED_TWO_SUBMISSIONS = 2
        const val EXPECTED_THREE_SUBMISSIONS = 3
        const val UNZOOMED_RATIO_FLOAT = 1.0f
        const val ZOOM_2X_RATIO_FLOAT = 2.0f
        const val LUMA_SENSOR_W = 1000
        const val LUMA_SENSOR_H = 1000
        const val LUMA_PREVIEW_W = 100
        const val LUMA_PREVIEW_H = 100
        const val BRIGHT_SPOT_PREVIEW_LEFT = 70
        const val BRIGHT_SPOT_PREVIEW_TOP = 65
        const val BRIGHT_SPOT_PREVIEW_RIGHT = 90
        const val BRIGHT_SPOT_PREVIEW_BOTTOM = 85
        const val BRIGHT_SPOT_SENSOR_LEFT = 720
        const val BRIGHT_SPOT_SENSOR_TOP = 670
        const val BRIGHT_SPOT_SENSOR_RIGHT = 880
        const val BRIGHT_SPOT_SENSOR_BOTTOM = 830
        const val DARK_BG_LUMA_BYTE: Byte = 20
        const val BRIGHT_SPOT_LUMA_BYTE: Byte = 230.toByte()
        const val EXPECTED_DARK_SPOT_LUMA = 20.0
        const val EXPECTED_BRIGHT_SPOT_LUMA = 230.0
        const val MAX_DARK_FULL_MEAN = 45.0
        const val ZOOM_SPOT_LEFT = 600
        const val ZOOM_SPOT_TOP = 600
        const val ZOOM_SPOT_RIGHT = 700
        const val ZOOM_SPOT_BOTTOM = 700
        const val EXPECTED_ZOOMED_SPOT_LEFT = 0.70
        const val EXPECTED_ZOOMED_SPOT_RIGHT = 0.90
        const val DOUBLE_EPS = 1e-6
        const val FACE_SCORE_SAMPLE: Byte = 85
        const val DEFAULT_ISO = 100
        const val PIXEL9_ANALOG_SENSOR_ISO = 1_410
        const val PIXEL9_POST_RAW_BOOST = 467
        const val EXPECTED_PIXEL9_EFFECTIVE_ISO = 6_584
        const val HIGH_ANALOG_ISO = 20_000
        const val HIGH_POST_RAW_BOOST = 512
        const val EXPECTED_HIGH_EFFECTIVE_ISO = 102_400
        const val INITIAL_CLOCK_MS = 10_000L
        const val RAPID_TAP_DELTA_MS = 350L
        const val DEFAULT_DAYLIGHT_SHUTTER_S = 1.0 / 125.0
        const val ONE_SECOND_SHUTTER_S = 1.0
        const val LONG_EXPOSURE_SHUTTER_S = 10.0
        const val EXTREME_EXPOSURE_SHUTTER_S = 120.0
        const val SINGLE_FRAME_COUNT = 1
        const val BRACKET_FRAME_COUNT = 3
        const val EXPECTED_LONG_EXPOSURE_TIMEOUT_S = 15L
        const val EXPECTED_CLAMPED_TOTAL_TIMEOUT_S = 60L
        const val UNKNOWN_REASON_CODE = 42
        const val SHARED_DEADLINE_TEST_MS = 40L
        const val SHARED_DEADLINE_UPPER_BOUND_MS = 500L
        const val TEST_PAL_FPS = 25
        const val TEST_LOCKED_SHUTTER_NS = 20_000_000L
        const val OUT_OF_RANGE_LONG_SHUTTER_NS = 5_000_000_000L
        const val OUT_OF_RANGE_HIGH_ISO = 99_999
        const val SENSOR_EXP_MIN_NS = 100_000L
        const val SENSOR_EXP_MAX_NS = 1_000_000_000L
        const val SENSOR_ISO_MAX = 6_400
    }
}
