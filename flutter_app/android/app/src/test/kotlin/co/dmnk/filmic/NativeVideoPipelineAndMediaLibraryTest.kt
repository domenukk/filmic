package co.dmnk.filmic

import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.view.KeyEvent
import io.flutter.plugin.common.MethodCall
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.OutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files

class NativeVideoPipelineAndMediaLibraryTest {

    @Test
    fun cpuStagedFallbackTagsHonest8BitBt709SdrWhileHardwareHlg10SurfaceTagsBt2020Hlg() {
        val sdr = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = false,
            logSource = LogSourceWire.NONE.wire,
            isHardwareSurface = false,
        )
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, sdr.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, sdr.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, sdr.colorRange)
        assertNull(sdr.hevcProfileOrNull)

        // CPU fallback never bit-shifts 8-bit SDR YUV_420_888 via <<2 or claims Main10 Log.
        val cpuHlg10Fallback = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = true,
            logSource = LogSourceWire.HLG10.wire,
            isHardwareSurface = false,
        )
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, cpuHlg10Fallback.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, cpuHlg10Fallback.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, cpuHlg10Fallback.colorRange)
        assertNull(cpuHlg10Fallback.hevcProfileOrNull)

        assertEquals(
            LogSourceWire.NONE.wire,
            VideoRecordingSession.resolveCpuStagedLogSource(
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
                record10BitLog = true,
                logSource = LogSourceWire.HLG10.wire,
            ),
        )
        assertEquals(
            LogSourceWire.NONE.wire,
            VideoRecordingSession.resolveCpuStagedLogSource(
                supportedLogSource = LogSourceWire.HLG10,
                supports10BitHdrEncode = true,
                record10BitLog = false,
                logSource = LogSourceWire.HLG10.wire,
            ),
        )

        val hwHlg10 = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = true,
            logSource = LogSourceWire.HLG10.wire,
            isHardwareSurface = true,
        )
        assertEquals(MediaFormat.COLOR_STANDARD_BT2020, hwHlg10.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_HLG, hwHlg10.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, hwHlg10.colorRange)
        assertEquals(MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10, hwHlg10.hevcProfileOrNull)

        // VideoClipDeveloper defaults 10-bit tracks to BT.2020 HLG limited, and honors explicit track tags.
        val sdrDecoded = VideoClipDeveloper.defaultDecodedColor(tenBit = false, containerRotationDegrees = 0)
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, sdrDecoded.standard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, sdrDecoded.transfer)
        assertFalse(sdrDecoded.fullRange)

        val hwDecoded = VideoClipDeveloper.defaultDecodedColor(tenBit = true, containerRotationDegrees = 90)
        assertEquals(MediaFormat.COLOR_STANDARD_BT2020, hwDecoded.standard)
        assertEquals(MediaFormat.COLOR_TRANSFER_HLG, hwDecoded.transfer)
        assertFalse(hwDecoded.fullRange)
        assertEquals(90, hwDecoded.containerRotationDegrees)

        VideoClipDeveloper.applyDecodedColorTags(
            into = hwDecoded,
            colorStandard = MediaFormat.COLOR_STANDARD_BT709,
            colorTransfer = MediaFormat.COLOR_TRANSFER_SDR_VIDEO,
            colorRange = MediaFormat.COLOR_RANGE_FULL,
        )
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, hwDecoded.standard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, hwDecoded.transfer)
        assertTrue(hwDecoded.fullRange)
    }

    @Test
    fun videoGopIntervalIsOneSecondAndAudioIs48kHz() {
        assertEquals(EXPECTED_GOP_SECONDS, VideoRecordingSession.VIDEO_I_FRAME_INTERVAL_SECONDS)
        assertEquals(EXPECTED_GOP_SECONDS, Hlg10SurfaceRecording.HLG10_I_FRAME_INTERVAL_SECONDS)
        assertEquals(EXPECTED_AUDIO_SAMPLE_RATE_HZ, VideoRecordingAudio.AUDIO_SAMPLE_RATE)
        assertEquals(EXPECTED_AUDIO_CHUNK_DURATION_US, VideoRecordingAudio.AUDIO_CHUNK_DURATION_US)
    }

    @Test
    fun videoStorageGuardEnforcesRecordAndDevelopFreeSpaceFloors() {
        val tempDir = Files.createTempDirectory(STORAGE_TEST_PREFIX).toFile()
        try {
            assertEquals(EXPECTED_MIN_RECORD_BYTES, VideoStorageGuard.requiredFreeBytesForRecording())
            assertEquals(
                EXPECTED_MIN_DEVELOP_BYTES,
                VideoStorageGuard.requiredFreeBytesForDevelop(SMALL_SOURCE_BYTES),
            )
            assertEquals(
                LARGE_SOURCE_BYTES * 2L,
                VideoStorageGuard.requiredFreeBytesForDevelop(LARGE_SOURCE_BYTES),
            )

            // Below 150 MiB fails fast with INSUFFICIENT_STORAGE.
            try {
                VideoStorageGuard.ensureRecordingSpace(tempDir) { EXPECTED_MIN_RECORD_BYTES - 1L }
                fail("Expected InsufficientStorage when below recording floor")
            } catch (err: CameraPluginException.InsufficientStorage) {
                assertEquals(CameraErrorCode.INSUFFICIENT_STORAGE, err.code)
            }

            // At or above 150 MiB passes cleanly.
            VideoStorageGuard.ensureRecordingSpace(tempDir) { EXPECTED_MIN_RECORD_BYTES }

            // Develop requires max(100 MiB, 2 * sourceSize).
            try {
                VideoStorageGuard.ensureDevelopSpace(tempDir, LARGE_SOURCE_BYTES) {
                    LARGE_SOURCE_BYTES * 2L - 1L
                }
                fail("Expected InsufficientStorage when below 2x source size floor")
            } catch (err: CameraPluginException.InsufficientStorage) {
                assertEquals(CameraErrorCode.INSUFFICIENT_STORAGE, err.code)
            }
            VideoStorageGuard.ensureDevelopSpace(tempDir, LARGE_SOURCE_BYTES) {
                LARGE_SOURCE_BYTES * 2L
            }
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun orphanTempSweepRemovesTempEmptyAndStaleCacheFilesWhileKeepingActiveAndValidFiles() {
        val rootDir = Files.createTempDirectory(ORPHAN_TEST_PREFIX).toFile()
        try {
            val filesDir = File(rootDir, "files").apply { mkdirs() }
            val cacheDir = File(rootDir, "cache").apply { mkdirs() }
            val rollVideosDir = File(filesDir, "roll/videos").apply { mkdirs() }
            val cacheCapturesDir = File(cacheDir, "captures").apply { mkdirs() }
            val videoCapturesDir = File(cacheDir, "filmic_video_captures").apply { mkdirs() }

            val nowMs = FIXED_NOW_MS
            val startupCutoffMs = nowMs - ONE_MINUTE_MS
            val preStartupMs = startupCutoffMs - ONE_MINUTE_MS
            val staleTimeMs = nowMs - VideoStorageGuard.ORPHAN_MAX_AGE_MS - ONE_MINUTE_MS
            val freshTimeMs = nowMs - ONE_MINUTE_MS

            val orphanTmp = File(rollVideosDir, "clip_1.tmp").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(preStartupMs)
            }
            val orphanPart = File(rollVideosDir, "clip_2.mp4.part.mp4").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(preStartupMs)
            }
            val emptyVideo = File(rollVideosDir, "aborted.mp4").apply {
                createNewFile()
                setLastModified(preStartupMs)
            }
            val inFlightZeroByteRecording = File(rollVideosDir, "live_recording.mp4").apply {
                createNewFile()
                setLastModified(nowMs)
            }
            val inFlightDevelopPart = File(rollVideosDir, "resumed_job.mp4.part.mp4").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(startupCutoffMs)
            }
            val activeTmp = File(rollVideosDir, "active_job.part.mp4").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(preStartupMs)
            }
            val validRollVideo = File(rollVideosDir, "good_clip.mp4").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(staleTimeMs)
            }
            val staleCacheFile = File(cacheCapturesDir, "old_negative.dng").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(staleTimeMs)
            }
            val freshCacheFile = File(cacheCapturesDir, "recent_negative.dng").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(freshTimeMs)
            }
            val staleVideoCapture = File(videoCapturesDir, "crashed_capture.mp4").apply {
                writeBytes(NON_EMPTY_BYTES)
                setLastModified(staleTimeMs)
            }

            val swept = VideoStorageGuard.sweepPluginOrphans(
                filesDir = filesDir,
                cacheDir = cacheDir,
                activePaths = setOf(activeTmp.absolutePath),
                nowMs = nowMs,
                maxModifiedEpochMs = startupCutoffMs,
            )

            assertEquals(EXPECTED_SWEPT_ORPHAN_COUNT, swept)
            assertFalse(orphanTmp.exists())
            assertFalse(orphanPart.exists())
            assertFalse(emptyVideo.exists())
            assertFalse(staleCacheFile.exists())
            assertFalse(staleVideoCapture.exists())
            assertTrue("In-flight 0-byte recording after startup cutoff must survive", inFlightZeroByteRecording.exists())
            assertTrue("Resumed develop .part.mp4 at startup cutoff must survive", inFlightDevelopPart.exists())
            assertTrue("Explicitly active pre-startup job must survive", activeTmp.exists())
            assertTrue(validRollVideo.exists())
            assertTrue(freshCacheFile.exists())
        } finally {
            rootDir.deleteRecursively()
        }
    }

    @Test
    fun videoClipDeveloperFailsFastWithoutWritingUngradedOrSyntheticFallback() {
        val tempDir = Files.createTempDirectory(DEVELOP_TEST_PREFIX).toFile()
        val session = VideoRecordingSession(tempDir, tempDir)
        try {
            val sourceFile = File(tempDir, "negative_log10.mp4").apply { writeBytes(NON_EMPTY_BYTES) }
            val outputFile = File(tempDir, "graded_out.mp4")
            val extractedNoFrame = VideoArtifactBuilder.ExtractedClipSource(
                width = TEST_VIDEO_WIDTH,
                height = TEST_VIDEO_HEIGHT,
                fps = TEST_VIDEO_FPS,
                durationMs = TEST_VIDEO_DURATION_MS,
                orientationDegrees = 0,
                posterRgb = ByteArray(TEST_POSTER_RGB_BYTES),
                posterWidth = TEST_POSTER_DIM,
                posterHeight = TEST_POSTER_DIM,
                decodedRealFrame = false,
            )

            try {
                VideoClipDeveloper.writeDevelopedSdrClip(
                    session = session,
                    sourceFile = sourceFile,
                    outputFile = outputFile,
                    extracted = extractedNoFrame,
                    gradedPosterRgb = ByteArray(TEST_POSTER_RGB_BYTES),
                    gradeParams = VideoArtifactBuilder.RecipeGradeParams(),
                    recipeJson = "{}",
                    logSource = LogSourceWire.FILMIC_LOG_FROM_RAW.wire,
                    isAlreadyLogEncoded = true,
                    availableBytesProvider = { EXPECTED_MIN_RECORD_BYTES * 4L },
                )
                fail("Expected CaptureFailed when no frames could be decoded")
            } catch (err: CameraPluginException.CaptureFailed) {
                assertEquals(CameraErrorCode.CAPTURE_FAILED, err.code)
            }
            assertFalse("Failed develop must never create output MP4", outputFile.exists())
            assertFalse(
                "Failed develop must not leave staging .part.mp4",
                File("${outputFile.absolutePath}.part.mp4").exists(),
            )

            // Storage-full check must fail fast with INSUFFICIENT_STORAGE before transcoding.
            val extractedReal = extractedNoFrame.copy(decodedRealFrame = true)
            try {
                VideoClipDeveloper.writeDevelopedSdrClip(
                    session = session,
                    sourceFile = sourceFile,
                    outputFile = outputFile,
                    extracted = extractedReal,
                    gradedPosterRgb = ByteArray(TEST_POSTER_RGB_BYTES),
                    gradeParams = VideoArtifactBuilder.RecipeGradeParams(),
                    recipeJson = "{}",
                    logSource = LogSourceWire.FILMIC_LOG_FROM_RAW.wire,
                    isAlreadyLogEncoded = true,
                    availableBytesProvider = { 1024L },
                )
                fail("Expected InsufficientStorage when disk space is below develop floor")
            } catch (err: CameraPluginException.InsufficientStorage) {
                assertEquals(CameraErrorCode.INSUFFICIENT_STORAGE, err.code)
            }
            assertFalse(outputFile.exists())
        } finally {
            session.dispose()
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun mediaStoreWriterSupportsCapturedAtTimestampsWebpAndMp4() {
        val tempDir = Files.createTempDirectory(MEDIA_TEST_PREFIX).toFile()
        try {
            val webpFile = File(tempDir, "developed.webp").apply { writeBytes(WEBP_V1_BYTES) }
            val webpV2File = File(tempDir, "developed_v2.webp").apply { writeBytes(WEBP_V2_BYTES) }
            val dngFile = File(tempDir, "negative.dng").apply { writeBytes(DNG_BYTES) }
            val mp4File = File(tempDir, "developed_clip.mp4").apply { writeBytes(MP4_BYTES) }

            val fakeOps = RecordingMediaStoreOps()
            val writer = SystemMediaStoreWriter(fakeOps)

            val saved = writer.saveToSystemLibrary(
                jpegPath = webpFile.absolutePath,
                basename = TEST_STEM,
                dngPath = dngFile.absolutePath,
                videoPath = mp4File.absolutePath,
                capturedAtEpochMs = CAPTURED_AT_EPOCH_MS,
            )

            val webpUri = saved[CameraKey.SAVED_JPEG_URI] as String
            val dngUri = saved[CameraKey.SAVED_DNG_URI] as String
            val videoUri = saved[CameraKey.SAVED_VIDEO_URI] as String

            val webpItem = fakeOps.items.getValue(webpUri)
            assertEquals("$TEST_STEM.webp", webpItem.displayName)
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_WEBP, webpItem.mimeType)
            assertEquals(CAPTURED_AT_EPOCH_MS, webpItem.capturedAtEpochMs)
            assertArrayEquals(WEBP_V1_BYTES, webpItem.bytes)
            assertTrue(webpItem.published)

            val dngItem = fakeOps.items.getValue(dngUri)
            assertEquals("$TEST_STEM.dng", dngItem.displayName)
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_DNG, dngItem.mimeType)
            assertEquals(CAPTURED_AT_EPOCH_MS, dngItem.capturedAtEpochMs)

            val videoItem = fakeOps.items.getValue(videoUri)
            assertEquals("$TEST_STEM.mp4", videoItem.displayName)
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_MP4, videoItem.mimeType)
            assertEquals(CAPTURED_AT_EPOCH_MS, videoItem.capturedAtEpochMs)

            // insert(...) while IS_PENDING = 1 sets capture timestamps; publishPendingItem() ONLY sets IS_PENDING = 0.
            val insertColumns = SystemMediaStoreWriter.buildInsertColumnValues(
                displayName = "$TEST_STEM.jpg",
                mimeType = SystemMediaStoreWriter.MIME_TYPE_JPEG,
                relativePath = SystemMediaStoreWriter.DEFAULT_RELATIVE_PATH,
                capturedAtEpochMs = CAPTURED_AT_EPOCH_MS,
                includeScopedPendingFields = true,
            )
            assertEquals(CAPTURED_AT_EPOCH_MS, insertColumns[SystemMediaStoreWriter.DATE_TAKEN_COLUMN])
            assertEquals(CAPTURED_AT_EPOCH_SECONDS, insertColumns[android.provider.MediaStore.MediaColumns.DATE_ADDED])
            assertEquals(CAPTURED_AT_EPOCH_SECONDS, insertColumns[android.provider.MediaStore.MediaColumns.DATE_MODIFIED])
            assertEquals(SystemMediaStoreWriter.PENDING_ACTIVE, insertColumns[android.provider.MediaStore.MediaColumns.IS_PENDING])
            val publishColumns = SystemMediaStoreWriter.buildPublishColumnValues()
            assertEquals(
                mapOf<String, Any>(android.provider.MediaStore.MediaColumns.IS_PENDING to SystemMediaStoreWriter.PENDING_PUBLISHED),
                publishColumns,
            )

            // Non-destructive replace on WebP inserts a new IS_PENDING item, copies, publishes, and deletes the old row.
            val replaced = writer.saveToSystemLibrary(
                jpegPath = webpV2File.absolutePath,
                basename = TEST_STEM,
                dngPath = null,
                replaceJpegUri = webpUri,
                capturedAtEpochMs = UPDATED_CAPTURED_AT_EPOCH_MS,
            )
            val replacedWebpUri = replaced[CameraKey.SAVED_JPEG_URI] as String
            org.junit.Assert.assertNotEquals(webpUri, replacedWebpUri)
            assertFalse(fakeOps.items.containsKey(webpUri))
            assertEquals(EXPECTED_THREE_ITEMS, fakeOps.items.size)
            assertTrue(fakeOps.items.getValue(replacedWebpUri).published)
            assertArrayEquals(WEBP_V2_BYTES, fakeOps.items.getValue(replacedWebpUri).bytes)
            assertEquals(UPDATED_CAPTURED_AT_EPOCH_MS, fakeOps.items.getValue(replacedWebpUri).capturedAtEpochMs)
            assertEquals(EXPECTED_PUBLISH_CALL_COUNT_INITIAL + 1, fakeOps.publishCallCount)

            // MIME-mismatch replace (WebP -> JPEG, or JPEG-named file containing WebP bytes) inserts
            // a newly typed pending item (setting fresh timestamps on insert) and deletes the superseded row.
            val jpegFile = File(tempDir, "developed.jpg").apply { writeBytes(JPEG_SOI_PAYLOAD) }
            val switchedToJpeg = writer.saveToSystemLibrary(
                jpegPath = jpegFile.absolutePath,
                basename = TEST_STEM,
                dngPath = null,
                replaceJpegUri = replacedWebpUri,
                capturedAtEpochMs = UPDATED_CAPTURED_AT_EPOCH_MS,
            )
            val jpegUri = switchedToJpeg[CameraKey.SAVED_JPEG_URI] as String
            assertFalse(fakeOps.items.containsKey(replacedWebpUri))
            assertEquals("$TEST_STEM.jpg", fakeOps.items.getValue(jpegUri).displayName)
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_JPEG, fakeOps.items.getValue(jpegUri).mimeType)
            assertEquals(UPDATED_CAPTURED_AT_EPOCH_MS, fakeOps.items.getValue(jpegUri).capturedAtEpochMs)

            val webpInJpegName = File(tempDir, "developed_roll_slot.jpg").apply { writeBytes(WEBP_V1_BYTES) }
            assertEquals("image/webp", FilmicShareContentProvider.mimeTypeForFile(webpInJpegName))
            assertEquals("image/jpeg", FilmicShareContentProvider.mimeTypeForFile(jpegFile))

            val switchedBackToWebp = writer.saveToSystemLibrary(
                jpegPath = webpInJpegName.absolutePath,
                basename = TEST_STEM,
                dngPath = null,
                replaceJpegUri = jpegUri,
                capturedAtEpochMs = UPDATED_CAPTURED_AT_EPOCH_MS,
            )
            val reWebpUri = switchedBackToWebp[CameraKey.SAVED_JPEG_URI] as String
            assertFalse(fakeOps.items.containsKey(jpegUri))
            assertEquals("$TEST_STEM.webp", fakeOps.items.getValue(reWebpUri).displayName)
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_WEBP, fakeOps.items.getValue(reWebpUri).mimeType)
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun hardwareShutterSingleShotDebounceAndKeyActionRules() {
        val down = HardwareCameraPluginRules.resolveHardwareKeyAction(
            keyCode = KeyEvent.KEYCODE_VOLUME_UP,
            action = KeyEvent.ACTION_DOWN,
            repeatCount = 0,
            enabled = true,
        )
        assertTrue(down.consumed)
        assertEquals(HardwareShutterActionWire.TRIGGER_SHUTTER, down.dispatchAction)

        val repeat = HardwareCameraPluginRules.resolveHardwareKeyAction(
            keyCode = KeyEvent.KEYCODE_VOLUME_UP,
            action = KeyEvent.ACTION_DOWN,
            repeatCount = 1,
            enabled = true,
        )
        assertTrue(repeat.consumed)
        assertNull(repeat.dispatchAction)

        val up = HardwareCameraPluginRules.resolveHardwareKeyAction(
            keyCode = KeyEvent.KEYCODE_VOLUME_UP,
            action = KeyEvent.ACTION_UP,
            repeatCount = 0,
            enabled = true,
        )
        assertTrue(up.consumed)
        assertNull(up.dispatchAction)

        // First trigger allowed, rapid bounce within 200ms rejected, post-200ms trigger allowed.
        assertTrue(
            HardwareCameraPluginRules.shouldDispatchHardwareShutter(
                action = HardwareShutterActionWire.TRIGGER_SHUTTER,
                nowElapsedMs = 1_000L,
                lastTriggerElapsedMs = -1L,
            ),
        )
        assertFalse(
            HardwareCameraPluginRules.shouldDispatchHardwareShutter(
                action = HardwareShutterActionWire.TRIGGER_SHUTTER,
                nowElapsedMs = 1_000L + HardwareCameraPluginRules.HARDWARE_SHUTTER_DEBOUNCE_MS - 1L,
                lastTriggerElapsedMs = 1_000L,
            ),
        )
        assertTrue(
            HardwareCameraPluginRules.shouldDispatchHardwareShutter(
                action = HardwareShutterActionWire.TRIGGER_SHUTTER,
                nowElapsedMs = 1_000L + HardwareCameraPluginRules.HARDWARE_SHUTTER_DEBOUNCE_MS,
                lastTriggerElapsedMs = 1_000L,
            ),
        )
        // Half-press focus is never blocked by the shutter trigger debounce.
        assertTrue(
            HardwareCameraPluginRules.shouldDispatchHardwareShutter(
                action = HardwareShutterActionWire.HALF_PRESS_FOCUS,
                nowElapsedMs = 1_005L,
                lastTriggerElapsedMs = 1_000L,
            ),
        )
    }

    @Test
    fun selfHealCoordinatorBackoffAndGiveUpAfterFourInteractiveFailures() {
        assertEquals(350L, HardwareCameraPluginRules.selfHealRetryIntervalMs(0))
        assertEquals(700L, HardwareCameraPluginRules.selfHealRetryIntervalMs(1))
        assertEquals(1_400L, HardwareCameraPluginRules.selfHealRetryIntervalMs(2))
        assertEquals(2_800L, HardwareCameraPluginRules.selfHealRetryIntervalMs(3))
        assertEquals(2_800L, HardwareCameraPluginRules.selfHealRetryIntervalMs(9))

        val coordinator = CameraStreamSelfHealCoordinator("TestSelfHeal")
        coordinator.recordOpenFailure("HAL error 4")
        repeat(HardwareCameraPluginRules.MAX_SELF_HEAL_FAILURES - 1) {
            coordinator.recordOutcome(opened = false, isScreenInteractive = true)
            assertNull(coordinator.consumePendingDisconnectReason())
        }
        // 4th consecutive interactive failure exhausts budget and surfaces disconnect reason.
        coordinator.recordOutcome(opened = false, isScreenInteractive = true)
        assertEquals("HAL error 4", coordinator.consumePendingDisconnectReason())
        assertNull(coordinator.consumePendingDisconnectReason())

        // Non-interactive failures never exhaust budget.
        coordinator.markActivityResumed()
        coordinator.recordOpenFailure("screen off")
        repeat(10) {
            coordinator.recordOutcome(opened = false, isScreenInteractive = false)
            assertNull(coordinator.consumePendingDisconnectReason())
        }

        // Superseded plugin stops desiring stream and immediately surfaces fatal session loss.
        coordinator.markSuperseded()
        assertFalse(coordinator.streamDesiredByDart)
        coordinator.onFatalSessionLost(
            reason = "evicted",
            isPolicyCameraDisabled = false,
            isCameraOwner = false,
        )
        assertNotNull(coordinator.consumePendingDisconnectReason())
    }

    @Test
    fun hlg10StabilizationControlStateWiresAndResetsAndShutterLockHonorsAutoVsExplicit() {
        assertEquals(EXPECTED_LOCK_180_WIRE, CameraArg.LOCK_180_SHUTTER_ANGLE)

        // 1. HLG10 Surface attach wires stabilization + locked shutter; detach/rollback clears cleanly.
        val controlState = VideoRecordingControlState()
        assertFalse(controlState.isRecordingActive)
        assertNull(controlState.stabilizationMode)
        assertNull(controlState.lockedExposureTimeNs)

        controlState.attachHlg10Surface(
            fps = PAL_BROADCAST_FPS,
            stabilizationMode = VideoStabilizationModeWire.OPTICAL,
            lockedExposureTimeNs = PAL_180_SHUTTER_NS,
        )
        assertTrue(controlState.isRecordingActive)
        assertEquals(PAL_BROADCAST_FPS, controlState.targetFps)
        assertEquals(VideoStabilizationModeWire.OPTICAL, controlState.stabilizationMode)
        assertEquals(PAL_180_SHUTTER_NS, controlState.lockedExposureTimeNs)

        controlState.reset()
        assertFalse(controlState.isRecordingActive)
        assertNull(controlState.stabilizationMode)
        assertNull(controlState.lockedExposureTimeNs)

        // 2. Stabilization mode resolution covers OFF, OPTICAL, and ELECTRONIC across API levels.
        val allEis = listOf(STAB_OFF_CODE, STAB_ON_CODE, STAB_PREVIEW_CODE)
        val oisSupported = intArrayOf(STAB_OFF_CODE, STAB_ON_CODE)
        val offDecision = VideoRecordingRequests.resolveStabilizationDecision(
            stabilizationMode = VideoStabilizationModeWire.OFF,
            availableEisModes = allEis,
            availableOisModes = oisSupported,
            sdkInt = API_33_TIRAMISU,
        )
        assertEquals(STAB_OFF_CODE, offDecision.electronicMode)
        assertEquals(STAB_OFF_CODE, offDecision.opticalMode)

        val opticalDecision = VideoRecordingRequests.resolveStabilizationDecision(
            stabilizationMode = VideoStabilizationModeWire.OPTICAL,
            availableEisModes = allEis,
            availableOisModes = oisSupported,
            sdkInt = API_33_TIRAMISU,
        )
        assertEquals(STAB_OFF_CODE, opticalDecision.electronicMode)
        assertEquals(STAB_ON_CODE, opticalDecision.opticalMode)

        val electronicDecision = VideoRecordingRequests.resolveStabilizationDecision(
            stabilizationMode = VideoStabilizationModeWire.ELECTRONIC,
            availableEisModes = allEis,
            availableOisModes = oisSupported,
            sdkInt = API_33_TIRAMISU,
        )
        assertEquals(STAB_PREVIEW_CODE, electronicDecision.electronicMode)
        assertEquals(STAB_ON_CODE, electronicDecision.opticalMode)

        // 3. Auto shutter (null/0 + lock180=false) yields null override; explicit ns / 180deg at 25p yields clamped lock.
        assertNull(
            VideoRecordingRequests.resolveLockedExposureTimeNs(
                requestedExposureTimeNs = null,
                lock180ShutterAngle = false,
                fps = PAL_BROADCAST_FPS,
            ),
        )
        assertNull(
            VideoRecordingRequests.resolveLockedExposureTimeNs(
                requestedExposureTimeNs = 0L,
                lock180ShutterAngle = false,
                fps = PAL_BROADCAST_FPS,
            ),
        )
        assertEquals(
            PAL_180_SHUTTER_NS,
            VideoRecordingRequests.resolveLockedExposureTimeNs(
                requestedExposureTimeNs = null,
                lock180ShutterAngle = true,
                fps = PAL_BROADCAST_FPS,
            ),
        )
        assertEquals(
            SHUTTER_90_AT_24_NS,
            VideoRecordingRequests.resolveLockedExposureTimeNs(
                requestedExposureTimeNs = SHUTTER_90_AT_24_NS,
                lock180ShutterAngle = false,
                fps = CINEMA_24_FPS,
            ),
        )

        val autoOverride = VideoRecordingRequests.resolveRecordingShutterOverride(
            lockedExposureTimeNs = null,
            isManualExposureActive = false,
            latestMeteredIso = METERED_ISO_SAMPLE,
        )
        assertNull(autoOverride)

        val lockedOverride = VideoRecordingRequests.resolveRecordingShutterOverride(
            lockedExposureTimeNs = PAL_180_SHUTTER_NS,
            isManualExposureActive = false,
            latestMeteredIso = METERED_ISO_SAMPLE,
            sensorExposureMinNs = SENSOR_MIN_EXP_NS,
            sensorExposureMaxNs = SENSOR_MAX_EXP_NS,
            sensorIsoMin = SENSOR_MIN_ISO,
            sensorIsoMax = SENSOR_MAX_ISO,
        )
        assertNotNull(lockedOverride)
        assertEquals(PAL_180_SHUTTER_NS, lockedOverride?.exposureTimeNs)
        assertEquals(METERED_ISO_SAMPLE, lockedOverride?.iso)
    }

    @Test
    fun videoGpsLocationConfigureVideoModeAndLogStockFallbackContracts() {
        assertEquals(EXPECTED_CONFIGURE_VIDEO_MODE_WIRE, CameraMethod.CONFIGURE_VIDEO_MODE)
        assertEquals(EXPECTED_GPS_LAT_WIRE, CameraArg.GPS_LATITUDE)
        assertEquals(EXPECTED_GPS_LON_WIRE, CameraArg.GPS_LONGITUDE)
        assertEquals(EXPECTED_GPS_ALT_WIRE, CameraArg.GPS_ALTITUDE)
        assertEquals(
            CameraExecutionLane.CONTROL,
            HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.CONFIGURE_VIDEO_MODE),
        )

        val validGps = VideoGpsLocation.fromCoordinatesOrNull(
            latitudeDeg = SAMPLE_GPS_LAT,
            longitudeDeg = SAMPLE_GPS_LON,
            altitudeM = SAMPLE_GPS_ALT,
        )
        assertNotNull(validGps)
        assertEquals(SAMPLE_GPS_LAT, validGps!!.latitudeDeg, GPS_DELTA)
        assertEquals(SAMPLE_GPS_LON, validGps.longitudeDeg, GPS_DELTA)
        assertEquals(SAMPLE_GPS_ALT, validGps.altitudeM!!, GPS_DELTA)

        val fromCall = VideoGpsLocation.fromCallOrNull(
            MethodCall(
                CameraMethod.START_VIDEO_RECORDING,
                mapOf(
                    CameraArg.GPS_LATITUDE to SAMPLE_GPS_LAT,
                    CameraArg.GPS_LONGITUDE to SAMPLE_GPS_INT_LON,
                    CameraArg.GPS_ALTITUDE to Double.NaN,
                ),
            ),
        )
        assertNotNull(fromCall)
        assertEquals(SAMPLE_GPS_INT_LON.toDouble(), fromCall!!.longitudeDeg, GPS_DELTA)
        assertNull(fromCall.altitudeM)

        assertNull(VideoGpsLocation.fromCoordinatesOrNull(null, SAMPLE_GPS_LON))
        assertNull(VideoGpsLocation.fromCoordinatesOrNull(OUT_OF_RANGE_LAT, SAMPLE_GPS_LON))
        assertNull(VideoGpsLocation.fromCoordinatesOrNull(SAMPLE_GPS_LAT, OUT_OF_RANGE_LON))
        assertNull(VideoGpsLocation.fromCoordinatesOrNull(Double.POSITIVE_INFINITY, SAMPLE_GPS_LON))

        // Null muxer is a clean no-op across valid and invalid coordinates.
        Hlg10SurfaceRecording.applyMuxerLocationIfValid(null, SAMPLE_GPS_LAT, SAMPLE_GPS_LON)
        Hlg10SurfaceRecording.applyMuxerLocationIfValid(null, OUT_OF_RANGE_LAT, SAMPLE_GPS_LON)

        // Clip-level Log/SDR stock fallback applies only when recipe omits concrete film_stock.
        assertNull(HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName("{}", null))
        assertNull(HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName("{}", "   "))
        assertEquals(
            FALLBACK_STOCK_ID,
            HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName("{}", " $FALLBACK_STOCK_ID "),
        )
        assertEquals(
            FALLBACK_STOCK_ID,
            HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName(
                RECIPE_JSON_NULL_STOCK,
                FALLBACK_STOCK_ID,
            ),
        )
        assertEquals(
            FALLBACK_STOCK_ID,
            HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName(
                RECIPE_JSON_NESTED_NULL_STOCK,
                FALLBACK_STOCK_ID,
            ),
        )
        assertNull(
            HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName(
                RECIPE_JSON_EXPLICIT_STOCK,
                FALLBACK_STOCK_ID,
            ),
        )
        assertNull(
            HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName(
                RECIPE_JSON_NESTED_EXPLICIT_STOCK,
                FALLBACK_STOCK_ID,
            ),
        )
        assertNull(
            HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName(
                "{}",
                FALLBACK_STOCK_ID,
                recipeMap = mapOf(FILM_STOCK_KEY to EXPLICIT_STOCK_ID),
            ),
        )
    }

    @Test
    fun developVideoPreservesIso6709LocationReturnsTrimmedDurationAndStampsSdrNoneXmp() {
        // 1. ISO-6709 parsing for MediaMetadataRetriever.METADATA_KEY_LOCATION.
        val zurich = VideoArtifactBuilder.parseIso6709Location(ISO6709_ZURICH_WITH_ALT)
        assertNotNull(zurich)
        assertEquals(SAMPLE_GPS_LAT, zurich!!.latitudeDeg, GPS_DELTA)
        assertEquals(SAMPLE_GPS_LON, zurich.longitudeDeg, GPS_DELTA)
        assertEquals(SAMPLE_GPS_ALT, zurich.altitudeM!!, GPS_DELTA)

        val mountainView = VideoArtifactBuilder.parseIso6709Location(ISO6709_MOUNTAIN_VIEW)
        assertNotNull(mountainView)
        assertEquals(MOUNTAIN_VIEW_LAT, mountainView!!.latitudeDeg, GPS_DELTA)
        assertEquals(MOUNTAIN_VIEW_LON, mountainView.longitudeDeg, GPS_DELTA)
        assertNull(mountainView.altitudeM)

        val sydney = VideoArtifactBuilder.parseIso6709Location(ISO6709_SYDNEY_CRS)
        assertNotNull(sydney)
        assertEquals(SYDNEY_LAT, sydney!!.latitudeDeg, GPS_DELTA)
        assertEquals(SYDNEY_LON, sydney.longitudeDeg, GPS_DELTA)

        assertNull(VideoArtifactBuilder.parseIso6709Location(null))
        assertNull(VideoArtifactBuilder.parseIso6709Location(""))
        assertNull(VideoArtifactBuilder.parseIso6709Location(ISO6709_INVALID_LAT))
        assertNull(VideoArtifactBuilder.parseIso6709Location(ISO6709_MALFORMED))

        // 2. Developed Log -> SDR result reports trimmedDurationMs (not untrimmed extracted.durationMs)
        //    and stamps logSource = "none" in both the result map and the written .xmp sidecar.
        val tempDir = Files.createTempDirectory(DEVELOP_TEST_PREFIX).toFile()
        try {
            val outMp4 = File(tempDir, "developed_clip.mp4")
            val outXmp = File(tempDir, "developed_clip.xmp")
            val extracted = VideoArtifactBuilder.ExtractedClipSource(
                width = TEST_VIDEO_WIDTH,
                height = TEST_VIDEO_HEIGHT,
                fps = TEST_VIDEO_FPS,
                durationMs = UNTRIMMED_DURATION_MS,
                orientationDegrees = 0,
                posterWidth = TEST_POSTER_DIM,
                posterHeight = TEST_POSTER_DIM,
                posterRgb = ByteArray(TEST_POSTER_RGB_BYTES),
                decodedRealFrame = true,
                frameCount = UNTRIMMED_FRAME_COUNT,
                gpsLocation = zurich,
            )
            val trimRange = VideoClipDeveloper.parseTrimRangeUs(TRIMMED_RECIPE_JSON)
            val trimmedDurationMs = trimRange.effectiveDurationMs(extracted.durationMs)
            assertEquals(EXPECTED_TRIMMED_DURATION_MS, trimmedDurationMs)

            val resultMap = VideoClipDeveloper.buildDevelopedLogClipResultMap(
                outputFile = outMp4,
                outputXmpFile = outXmp,
                posterBmpBytes = NON_EMPTY_BYTES,
                extracted = extracted,
                frames = TRIMMED_FRAME_COUNT,
                durationMs = trimmedDurationMs,
            )
            assertEquals(EXPECTED_TRIMMED_DURATION_MS, resultMap[CameraKey.DURATION_MS])
            assertEquals(false, resultMap[CameraKey.IS_10_BIT_LOG])
            assertEquals(LogSourceWire.NONE.wire, resultMap[CameraKey.LOG_SOURCE])

            VideoClipDeveloper.writeDevelopedSdrSidecarXmp(
                xmpFile = outXmp,
                recipeJson = TRIMMED_RECIPE_JSON,
                extracted = extracted,
            )
            val xmpText = outXmp.readText()
            assertTrue("Developed SDR XMP must stamp logSource=none, got: $xmpText", xmpText.contains(XMP_NONE_LOG_ATTR))
            assertFalse("Developed SDR XMP must not stamp hlg10, got: $xmpText", xmpText.contains(LogSourceWire.HLG10.wire))
            // Trimmed recipes intentionally never cache-hit; untrimmed SDR XMP matches cleanly.
            assertFalse(VideoArtifactBuilder.xmpSidecarMatchesRecipe(xmpText, TRIMMED_RECIPE_JSON))
            VideoClipDeveloper.writeDevelopedSdrSidecarXmp(
                xmpFile = outXmp,
                recipeJson = NEUTRAL_IDENTITY_RECIPE_JSON,
                extracted = extracted,
            )
            val untrimmedXmpText = outXmp.readText()
            assertTrue(untrimmedXmpText.contains(XMP_NONE_LOG_ATTR))
            assertTrue(VideoArtifactBuilder.xmpSidecarMatchesRecipe(untrimmedXmpText, NEUTRAL_IDENTITY_RECIPE_JSON))
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun nonZeroCropRectSlicesP010And8BitYuvPlanesIntoRustJniWithoutDowngrading() {
        val paddedW = PADDED_FRAME_W
        val paddedH = PADDED_FRAME_H
        val cropLeft = NON_ZERO_CROP_LEFT
        val cropTop = NON_ZERO_CROP_TOP
        val cropW = CROPPED_FRAME_W
        val cropH = CROPPED_FRAME_H

        // --- 1. 10-bit P010 semi-planar (yPixelStride=2, u/vPixelStride=4, interleaved CbCr) ---
        val p010YRowStride = paddedW * P010_Y_PIXEL_STRIDE
        val p010UvRowStride = (paddedW / CHROMA_SUBSAMPLE) * P010_UV_PIXEL_STRIDE
        val p010YBuf = ByteBuffer.allocateDirect(p010YRowStride * paddedH).order(ByteOrder.LITTLE_ENDIAN)
        val p010UvBacking = ByteBuffer.allocateDirect(p010UvRowStride * (paddedH / CHROMA_SUBSAMPLE))
            .order(ByteOrder.LITTLE_ENDIAN)

        // Fill padded border with dark limited-range luma (16 << 6), crop interior with bright luma (235 << 6).
        for (row in 0 until paddedH) {
            for (col in 0 until paddedW) {
                val insideCrop = col >= cropLeft && col < cropLeft + cropW && row >= cropTop && row < cropTop + cropH
                val sample16 = if (insideCrop) P010_BRIGHT_LUMA_CODE else P010_DARK_LUMA_CODE
                p010YBuf.putShort(row * p010YRowStride + col * P010_Y_PIXEL_STRIDE, sample16.toShort())
            }
        }
        val chromaCropLeft = cropLeft / CHROMA_SUBSAMPLE
        val chromaCropTop = cropTop / CHROMA_SUBSAMPLE
        val chromaCropW = cropW / CHROMA_SUBSAMPLE
        val chromaCropH = cropH / CHROMA_SUBSAMPLE
        for (cy in 0 until paddedH / CHROMA_SUBSAMPLE) {
            for (cx in 0 until paddedW / CHROMA_SUBSAMPLE) {
                val insideChroma = cx >= chromaCropLeft && cx < chromaCropLeft + chromaCropW &&
                    cy >= chromaCropTop && cy < chromaCropTop + chromaCropH
                val cb = if (insideChroma) P010_INTERIOR_CB_CODE else P010_BORDER_CB_CODE
                val cr = if (insideChroma) P010_INTERIOR_CR_CODE else P010_BORDER_CR_CODE
                val base = cy * p010UvRowStride + cx * P010_UV_PIXEL_STRIDE
                p010UvBacking.putShort(base, cb.toShort())
                p010UvBacking.putShort(base + P010_Y_PIXEL_STRIDE, cr.toShort())
            }
        }
        val p010UBuf = p010UvBacking.duplicate().slice()
        val p010VBuf = p010UvBacking.duplicate().apply { position(P010_Y_PIXEL_STRIDE) }.slice()

        val offsets = VideoClipDeveloper.computeCropPlaneByteOffsets(
            cropLeft = cropLeft,
            cropTop = cropTop,
            cropWidth = cropW,
            cropHeight = cropH,
            yRowStride = p010YRowStride,
            yPixelStride = P010_Y_PIXEL_STRIDE,
            uRowStride = p010UvRowStride,
            uPixelStride = P010_UV_PIXEL_STRIDE,
            vRowStride = p010UvRowStride,
            vPixelStride = P010_UV_PIXEL_STRIDE,
            yLimitBytes = p010YBuf.limit(),
            uLimitBytes = p010UBuf.limit(),
            vLimitBytes = p010VBuf.limit(),
        )
        assertNotNull(offsets)
        assertEquals(cropTop * p010YRowStride + cropLeft * P010_Y_PIXEL_STRIDE, offsets!!.yOffsetBytes)
        assertEquals(
            chromaCropTop * p010UvRowStride + chromaCropLeft * P010_UV_PIXEL_STRIDE,
            offsets.uOffsetBytes,
        )
        assertEquals(offsets.uOffsetBytes, offsets.vOffsetBytes)

        // Negative or out-of-bounds crop rects are cleanly rejected.
        assertNull(
            VideoClipDeveloper.computeCropPlaneByteOffsets(
                cropLeft = -2, cropTop = 0, cropWidth = cropW, cropHeight = cropH,
                yRowStride = p010YRowStride, yPixelStride = P010_Y_PIXEL_STRIDE,
                uRowStride = p010UvRowStride, uPixelStride = P010_UV_PIXEL_STRIDE,
                vRowStride = p010UvRowStride, vPixelStride = P010_UV_PIXEL_STRIDE,
                yLimitBytes = p010YBuf.limit(), uLimitBytes = p010UBuf.limit(), vLimitBytes = p010VBuf.limit(),
            ),
        )
        assertNull(
            VideoClipDeveloper.computeCropPlaneByteOffsets(
                cropLeft = 0, cropTop = paddedH, cropWidth = cropW, cropHeight = cropH,
                yRowStride = p010YRowStride, yPixelStride = P010_Y_PIXEL_STRIDE,
                uRowStride = p010UvRowStride, uPixelStride = P010_UV_PIXEL_STRIDE,
                vRowStride = p010UvRowStride, vPixelStride = P010_UV_PIXEL_STRIDE,
                yLimitBytes = p010YBuf.limit(), uLimitBytes = p010UBuf.limit(), vLimitBytes = p010VBuf.limit(),
            ),
        )

        // End-to-end developDecodedPlanesIntoBuffers slicing proof across P010 Y, U, and V planes.
        assertTrue("libfilmic_engine.so must be loaded for JNI direct-buffer crop proof", FilmicNativePreviewBridge.isAvailable)
        val dstY = ByteBuffer.allocateDirect(cropW * cropH)
        val dstU = ByteBuffer.allocateDirect(chromaCropW * chromaCropH)
        val dstV = ByteBuffer.allocateDirect(chromaCropW * chromaCropH)
        var capturedP010Planes: Triple<ByteBuffer, ByteBuffer, ByteBuffer>? = null
        val p010Ok = FilmicNativePreviewBridge.developDecodedPlanesIntoBuffers(
            srcY = p010YBuf,
            srcU = p010UBuf,
            srcV = p010VBuf,
            srcStrides = intArrayOf(
                p010YRowStride, P010_Y_PIXEL_STRIDE,
                p010UvRowStride, P010_UV_PIXEL_STRIDE,
                p010UvRowStride, P010_UV_PIXEL_STRIDE,
            ),
            decodedCropLeft = cropLeft,
            decodedCropTop = cropTop,
            decodedWidth = cropW,
            decodedHeight = cropH,
            decodedTenBit = true,
            decodedColorStandard = MediaFormat.COLOR_STANDARD_BT2020,
            decodedColorTransfer = MediaFormat.COLOR_TRANSFER_HLG,
            decodedFullRange = false,
            decodedRotationDegrees = 0,
            recipeJson = NEUTRAL_IDENTITY_RECIPE_JSON,
            stockName = null,
            frameIndex = 0L,
            encoderWidth = cropW,
            encoderHeight = cropH,
            encoderTenBit = false,
            dstY = dstY,
            dstU = dstU,
            dstV = dstV,
            dstStrides = intArrayOf(
                cropW, 1,
                chromaCropW, 1,
                chromaCropW, 1,
            ),
            invokeNative = { slicedY, slicedU, slicedV ->
                capturedP010Planes = Triple(slicedY, slicedU, slicedV)
                true
            },
        )
        assertTrue("Non-zero cropRect P010 frame must slice and dispatch cleanly", p010Ok)
        assertEquals("Source Y buffer position must not be mutated", 0, p010YBuf.position())
        assertEquals("Source U buffer position must not be mutated", 0, p010UBuf.position())
        assertEquals("Source V buffer position must not be mutated", 0, p010VBuf.position())
        val (slicedP010Y, slicedP010U, slicedP010V) = capturedP010Planes!!
        val yView = slicedP010Y.order(ByteOrder.LITTLE_ENDIAN)
        val uView = slicedP010U.order(ByteOrder.LITTLE_ENDIAN)
        val vView = slicedP010V.order(ByteOrder.LITTLE_ENDIAN)
        for (row in 0 until cropH) {
            for (col in 0 until cropW) {
                val sample = yView.getShort(row * p010YRowStride + col * P010_Y_PIXEL_STRIDE).toInt() and SHORT_MASK
                assertEquals("P010 Y($col,$row) must read cropped interior", P010_BRIGHT_LUMA_CODE, sample)
            }
        }
        for (cy in 0 until chromaCropH) {
            for (cx in 0 until chromaCropW) {
                val cb = uView.getShort(cy * p010UvRowStride + cx * P010_UV_PIXEL_STRIDE).toInt() and SHORT_MASK
                val cr = vView.getShort(cy * p010UvRowStride + cx * P010_UV_PIXEL_STRIDE).toInt() and SHORT_MASK
                assertEquals("P010 U($cx,$cy) must read cropped interior", P010_INTERIOR_CB_CODE, cb)
                assertEquals("P010 V($cx,$cy) must read cropped interior", P010_INTERIOR_CR_CODE, cr)
            }
        }

        // --- 2. Live Rust JNI GetDirectBufferAddress offset proof on 8-bit YUV plane ---
        val yuv8YBuf = ByteBuffer.allocateDirect(paddedW * paddedH)
        for (row in 0 until paddedH) {
            for (col in 0 until paddedW) {
                val insideCrop = col >= cropLeft && col < cropLeft + cropW && row >= cropTop && row < cropTop + cropH
                yuv8YBuf.put(row * paddedW + col, (if (insideCrop) YUV8_BRIGHT_LUMA else YUV8_DARK_LUMA).toByte())
            }
        }
        val yuv8Offsets = VideoClipDeveloper.computeCropPlaneByteOffsets(
            cropLeft = cropLeft, cropTop = cropTop, cropWidth = cropW, cropHeight = cropH,
            yRowStride = paddedW, yPixelStride = 1,
            uRowStride = paddedW / CHROMA_SUBSAMPLE, uPixelStride = 1,
            vRowStride = paddedW / CHROMA_SUBSAMPLE, vPixelStride = 1,
            yLimitBytes = yuv8YBuf.limit(),
            uLimitBytes = (paddedW / CHROMA_SUBSAMPLE) * (paddedH / CHROMA_SUBSAMPLE),
            vLimitBytes = (paddedW / CHROMA_SUBSAMPLE) * (paddedH / CHROMA_SUBSAMPLE),
        )!!
        val slicedYuv8Y = VideoClipDeveloper.sliceDirectPlaneBuffer(yuv8YBuf, yuv8Offsets.yOffsetBytes)
        val jniMeanLuma = FilmicNativePreviewBridge.sampleYPlaneLumaDirectNative(
            slicedYuv8Y, slicedYuv8Y.limit(), cropW, cropH, paddedW, 1,
            false, 0.0, 0.0, 1.0, 1.0,
        )
        assertEquals(
            "Rust JNI GetDirectBufferAddress on sliced direct ByteBuffer must read bright crop interior",
            YUV8_BRIGHT_LUMA.toDouble(),
            jniMeanLuma,
            LUMA_DELTA,
        )
    }

    private class RecordingMediaStoreOps : MediaStoreOps {
        class Entry(
            val displayName: String,
            val mimeType: String,
            val relativePath: String,
            var capturedAtEpochMs: Long?,
            var bytes: ByteArray = ByteArray(0),
            var published: Boolean = false,
        )

        val items = LinkedHashMap<String, Entry>()
        var publishCallCount = 0
        private var nextId = 1

        private fun captureStream(entry: Entry): OutputStream =
            object : ByteArrayOutputStream() {
                override fun close() {
                    super.close()
                    entry.bytes = toByteArray()
                }
            }

        override fun openTruncatedOutputStream(uriString: String): OutputStream? =
            items[uriString]?.let(::captureStream)

        override fun insertPendingItem(
            collection: MediaCollectionKind,
            displayName: String,
            mimeType: String,
            relativePath: String,
            capturedAtEpochMs: Long?,
        ): String {
            val prefix = if (collection == MediaCollectionKind.IMAGES) {
                "content://media/external/images/media/"
            } else {
                "content://media/external/video/media/"
            }
            val uri = "$prefix${nextId++}"
            items[uri] = Entry(displayName, mimeType, relativePath, capturedAtEpochMs)
            return uri
        }

        override fun openInsertOutputStream(uriString: String): OutputStream? =
            items[uriString]?.let(::captureStream)

        override fun publishPendingItem(uriString: String) {
            publishCallCount += 1
            items[uriString]?.published = true
        }

        override fun deleteUri(uriString: String): Int =
            if (items.remove(uriString) != null) 1 else 0

        override fun queryMimeType(uriString: String): String? =
            items[uriString]?.mimeType
    }

    private companion object {
        const val EXPECTED_GOP_SECONDS = 1
        const val EXPECTED_AUDIO_SAMPLE_RATE_HZ = 48_000
        const val EXPECTED_AUDIO_CHUNK_DURATION_US = 21_333L
        const val EXPECTED_MIN_RECORD_BYTES = 150L * 1024L * 1024L
        const val EXPECTED_MIN_DEVELOP_BYTES = 100L * 1024L * 1024L
        const val SMALL_SOURCE_BYTES = 20L * 1024L * 1024L
        const val LARGE_SOURCE_BYTES = 80L * 1024L * 1024L
        const val FIXED_NOW_MS = 1_760_000_000_000L
        const val ONE_MINUTE_MS = 60_000L
        const val EXPECTED_SWEPT_ORPHAN_COUNT = 5
        const val TEST_VIDEO_WIDTH = 1920
        const val TEST_VIDEO_HEIGHT = 1080
        const val TEST_VIDEO_FPS = 30
        const val TEST_VIDEO_DURATION_MS = 1_000
        const val TEST_POSTER_DIM = 4
        const val TEST_POSTER_RGB_BYTES = TEST_POSTER_DIM * TEST_POSTER_DIM * 3
        const val TEST_STEM = "FMC_20261115_200000_001"
        const val CAPTURED_AT_EPOCH_MS = 1_763_236_800_000L
        const val CAPTURED_AT_EPOCH_SECONDS = 1_763_236_800L
        const val UPDATED_CAPTURED_AT_EPOCH_MS = 1_763_236_860_000L
        const val EXPECTED_THREE_ITEMS = 3
        const val EXPECTED_PUBLISH_CALL_COUNT_INITIAL = 3
        const val STORAGE_TEST_PREFIX = "filmic_storage_test_"
        const val ORPHAN_TEST_PREFIX = "filmic_orphan_test_"
        const val DEVELOP_TEST_PREFIX = "filmic_develop_test_"
        const val MEDIA_TEST_PREFIX = "filmic_media_test_"
        val NON_EMPTY_BYTES = byteArrayOf(0x01, 0x02, 0x03, 0x04)
        val WEBP_V1_BYTES = "RIFF\u0008\u0000\u0000\u0000WEBP\u0001".toByteArray(Charsets.ISO_8859_1)
        val WEBP_V2_BYTES = "RIFF\u0009\u0000\u0000\u0000WEBP\u0002\u0003".toByteArray(Charsets.ISO_8859_1)
        val JPEG_SOI_PAYLOAD = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(), 0x01)
        val DNG_BYTES = byteArrayOf(0x49, 0x49, 0x2A, 0x00)
        val MP4_BYTES = byteArrayOf(0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70)
        const val EXPECTED_LOCK_180_WIRE = "lock180ShutterAngle"
        const val PAL_BROADCAST_FPS = 25
        const val CINEMA_24_FPS = 24
        const val PAL_180_SHUTTER_NS = 20_000_000L
        const val SHUTTER_90_AT_24_NS = 10_416_667L
        const val STAB_OFF_CODE = 0
        const val STAB_ON_CODE = 1
        const val STAB_PREVIEW_CODE = 2
        const val API_33_TIRAMISU = 33
        const val METERED_ISO_SAMPLE = 320
        const val SENSOR_MIN_EXP_NS = 100_000L
        const val SENSOR_MAX_EXP_NS = 1_000_000_000L
        const val SENSOR_MIN_ISO = 50
        const val SENSOR_MAX_ISO = 6_400
        const val EXPECTED_CONFIGURE_VIDEO_MODE_WIRE = "configureVideoMode"
        const val EXPECTED_GPS_LAT_WIRE = "gpsLatitude"
        const val EXPECTED_GPS_LON_WIRE = "gpsLongitude"
        const val EXPECTED_GPS_ALT_WIRE = "gpsAltitude"
        const val SAMPLE_GPS_LAT = 47.3769
        const val SAMPLE_GPS_LON = 8.5417
        const val SAMPLE_GPS_ALT = 408.2
        const val SAMPLE_GPS_INT_LON = -122
        const val OUT_OF_RANGE_LAT = 90.5
        const val OUT_OF_RANGE_LON = -180.5
        const val GPS_DELTA = 1e-6
        const val FALLBACK_STOCK_ID = "golden200"
        const val EXPLICIT_STOCK_ID = "Chrome64"
        const val FILM_STOCK_KEY = "film_stock"
        const val RECIPE_JSON_NULL_STOCK = """{"film_stock":null,"contrast":1.1}"""
        const val RECIPE_JSON_NESTED_NULL_STOCK = """{"recipe":{"film_stock":null}}"""
        const val RECIPE_JSON_EXPLICIT_STOCK = """{"film_stock":"Chrome64"}"""
        const val RECIPE_JSON_NESTED_EXPLICIT_STOCK = """{"recipe":{"film_stock":"Tungsten800T"}}"""
        const val ISO6709_ZURICH_WITH_ALT = "+47.3769+008.5417+408.2/"
        const val ISO6709_MOUNTAIN_VIEW = "+37.4219-122.0840/"
        const val ISO6709_SYDNEY_CRS = "-33.8688+151.2093CRSWGS_84/"
        const val ISO6709_INVALID_LAT = "+95.0000-122.0840/"
        const val ISO6709_MALFORMED = "not-a-coordinate"
        const val MOUNTAIN_VIEW_LAT = 37.4219
        const val MOUNTAIN_VIEW_LON = -122.0840
        const val SYDNEY_LAT = -33.8688
        const val SYDNEY_LON = 151.2093
        const val UNTRIMMED_DURATION_MS = 10_000
        const val UNTRIMMED_FRAME_COUNT = 300
        const val EXPECTED_TRIMMED_DURATION_MS = 2_500
        const val TRIMMED_FRAME_COUNT = 75
        const val TRIMMED_RECIPE_JSON =
            """{"film_stock":"Standard","video_trim_start_ms":2000,"video_trim_end_ms":7000,"video_playback_speed":2.0}"""
        const val XMP_NONE_LOG_ATTR = """filmic:LogSource="none""""
        const val PADDED_FRAME_W = 32
        const val PADDED_FRAME_H = 24
        const val NON_ZERO_CROP_LEFT = 8
        const val NON_ZERO_CROP_TOP = 4
        const val CROPPED_FRAME_W = 16
        const val CROPPED_FRAME_H = 12
        const val CHROMA_SUBSAMPLE = 2
        const val P010_Y_PIXEL_STRIDE = 2
        const val P010_UV_PIXEL_STRIDE = 4
        const val P010_DARK_LUMA_CODE = 16 shl 6
        const val P010_BRIGHT_LUMA_CODE = 235 shl 6
        const val P010_BORDER_CB_CODE = 128 shl 6
        const val P010_BORDER_CR_CODE = 192 shl 6
        const val P010_INTERIOR_CB_CODE = 512 shl 6
        const val P010_INTERIOR_CR_CODE = 640 shl 6
        const val SHORT_MASK = 0xFFFF
        const val YUV8_DARK_LUMA = 16
        const val YUV8_BRIGHT_LUMA = 220
        const val LUMA_DELTA = 0.5
        const val NEUTRAL_IDENTITY_RECIPE_JSON = """{"film_stock":"Standard"}"""
    }
}
