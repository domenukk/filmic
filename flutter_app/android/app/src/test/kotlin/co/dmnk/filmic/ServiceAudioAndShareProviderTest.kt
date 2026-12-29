package co.dmnk.filmic

import android.content.pm.ServiceInfo
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.OutputStream
import java.nio.file.Files
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for Android 14/15 foreground service promotion, `.part.mp4`/`.ckpt.json` cleanup,
 * sample-accurate monotonic A/V synchronization, rate-aware clip timing inspection,
 * `FilmicShareContentProvider` MIME & collision-safe staging, and `SystemMediaStoreWriter`
 * overwrite + JXL `Downloads` fallback.
 */
class ServiceAudioAndShareProviderTest {

    @Test
    fun foregroundServiceTypeSelectionCoversApi26ThroughApi36AndCleansUpCheckpointArtifacts() {
        for (legacyApi in listOf(API_26, API_29, API_31, API_33)) {
            val mode = FilmicVideoDevelopService.selectForegroundPromotionMode(legacyApi)
            assertEquals(FilmicVideoDevelopService.ForegroundPromotionMode.LEGACY_UNTYPED, mode)
            assertNull(mode.serviceTypeOrNull)
        }
        val api34Mode = FilmicVideoDevelopService.selectForegroundPromotionMode(API_34)
        assertEquals(FilmicVideoDevelopService.ForegroundPromotionMode.ANDROID_14_DATA_SYNC, api34Mode)
        assertEquals(ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC, api34Mode.serviceTypeOrNull)

        for (modernApi in listOf(API_35, API_36)) {
            val mode = FilmicVideoDevelopService.selectForegroundPromotionMode(modernApi)
            assertEquals(FilmicVideoDevelopService.ForegroundPromotionMode.ANDROID_15_MEDIA_PROCESSING, mode)
            assertEquals(ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING, mode.serviceTypeOrNull)
        }

        // Terminal FAILED checkpoints are deleted on resume scan, and cleanup removes .part.mp4 + .ckpt.json + .tmp.
        assertEquals(
            FilmicVideoDevelopService.CheckpointResumeDecision.DELETE_FAILED,
            FilmicVideoDevelopService.classifyCheckpointForResume(
                status = "FAILED",
                jobId = "job_42",
                sourceClipPath = "src.mp4",
                outputClipPath = "out.mp4",
                isAlreadyActive = false,
                sourceExists = true,
            ),
        )
        val tempDir = Files.createTempDirectory("filmic_ckpt_cleanup_").toFile()
        try {
            val outputClip = File(tempDir, "developed.mp4")
            val partFile = File("${outputClip.absolutePath}.part.mp4").apply { writeBytes(SAMPLE_BYTES_A) }
            val ckptFile = FilmicVideoDevelopService.checkpointFileForOutput(outputClip.absolutePath)
                .apply { writeText("{\"status\":\"RUNNING\"}") }
            val ckptTmp = File("${ckptFile.absolutePath}.tmp").apply { writeText("{}") }
            FilmicVideoDevelopService.cleanupJobScratchArtifacts("job_42", outputClip.absolutePath, ckptFile)
            assertFalse(partFile.exists())
            assertFalse(ckptFile.exists())
            assertFalse(ckptTmp.exists())
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun videoDevelopServiceStopGuardAndCompletedOutputDetectionNeverWedgeAtZeroPercent() {
        // Service stops ONLY when active jobs, direct tasks, and pending start commands are all 0.
        assertTrue(
            FilmicVideoDevelopService.shouldStopServiceForState(
                activeJobCount = 0,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 0,
            ),
        )
        assertFalse(
            FilmicVideoDevelopService.shouldStopServiceForState(
                activeJobCount = 1,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 0,
            ),
        )
        assertFalse(
            FilmicVideoDevelopService.shouldStopServiceForState(
                activeJobCount = 0,
                activeDirectTaskCount = 1,
                pendingStartCommandCount = 0,
            ),
        )
        assertFalse(
            FilmicVideoDevelopService.shouldStopServiceForState(
                activeJobCount = 0,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 1,
            ),
        )

        val tempDir = Files.createTempDirectory("filmic_completed_video_check_").toFile()
        try {
            val outputClip = File(tempDir, "clip_dev_12345.mp4")
            val stagingPart = File("${outputClip.absolutePath}.part.mp4")
            val ckptFile = FilmicVideoDevelopService.checkpointFileForOutput(outputClip.absolutePath)

            // Missing or empty file is not complete.
            assertFalse(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))
            outputClip.writeBytes(ByteArray(0))
            assertFalse(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))

            // Non-empty file without .part.mp4 or RUNNING checkpoint IS complete.
            outputClip.writeBytes(SAMPLE_BYTES_B)
            assertTrue(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))

            // Active .part.mp4 staging file marks output incomplete.
            stagingPart.writeBytes(SAMPLE_BYTES_A)
            assertFalse(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))
            stagingPart.delete()
            assertTrue(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))

            // RUNNING checkpoint marks output incomplete; COMPLETED checkpoint marks output complete.
            ckptFile.writeText("{\"status\":\"RUNNING\"}")
            assertFalse(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))
            ckptFile.writeText("{\"status\":\"COMPLETED\"}")
            assertTrue(FilmicVideoDevelopService.isOutputAlreadyCompletedOnDisk(outputClip.absolutePath, ckptFile))
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun videoDevelopServiceTeardownGuardRejectsStaleStartIdAndJobAttachDrainIsAtomic() {
        // P1-1 guard: stale startId=1 from a finishing worker cannot tear down a newer startId=2 FGS.
        assertFalse(
            FilmicVideoDevelopService.shouldTeardownServiceForStop(
                isCurrentInstance = true,
                expectedStartId = 1,
                currentLatestStartId = 2,
                activeJobCount = 0,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 0,
            ),
        )
        assertFalse(
            FilmicVideoDevelopService.shouldTeardownServiceForStop(
                isCurrentInstance = false,
                expectedStartId = 2,
                currentLatestStartId = 2,
                activeJobCount = 0,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 0,
            ),
        )
        assertFalse(
            FilmicVideoDevelopService.shouldTeardownServiceForStop(
                isCurrentInstance = true,
                expectedStartId = 2,
                currentLatestStartId = 2,
                activeJobCount = 0,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 1,
            ),
        )
        assertTrue(
            FilmicVideoDevelopService.shouldTeardownServiceForStop(
                isCurrentInstance = true,
                expectedStartId = 2,
                currentLatestStartId = 2,
                activeJobCount = 0,
                activeDirectTaskCount = 0,
                pendingStartCommandCount = 0,
            ),
        )

        // P1-2 guard: duplicate registration for the same jobId attaches to the winning handle
        // without overwriting it, and completion removes the handle atomically with listener drain
        // so late callers can never attach to an already-drained handle and hang at 0%.
        val tempDir = Files.createTempDirectory("filmic_atomic_attach_").toFile()
        try {
            val jobId = "s92_atomic_job_1"
            val ckpt = File(tempDir, "out.mp4.ckpt.json")
            val handle1 = FilmicVideoDevelopService.RunningJobHandle(
                jobId = jobId,
                sourceClipPath = File(tempDir, "src.mp4").absolutePath,
                outputClipPath = File(tempDir, "out.mp4").absolutePath,
                recipeJson = "{}",
                stockName = null,
                logSource = "none",
                checkpointFile = ckpt,
            )
            val handle2 = FilmicVideoDevelopService.RunningJobHandle(
                jobId = jobId,
                sourceClipPath = handle1.sourceClipPath,
                outputClipPath = handle1.outputClipPath,
                recipeJson = "{}",
                stockName = null,
                logSource = "none",
                checkpointFile = ckpt,
            )
            val received = ArrayList<String>()
            val insertedFirst = FilmicVideoDevelopService.registerOrAttachJobHandle(
                candidate = handle1,
                initialProgress = 0.05,
                onSuccess = { received.add("caller1:${it["ok"]}") },
                onError = null,
            )
            val insertedSecond = FilmicVideoDevelopService.registerOrAttachJobHandle(
                candidate = handle2,
                initialProgress = 0.05,
                onSuccess = { received.add("caller2:${it["ok"]}") },
                onError = null,
            )
            assertTrue("First registration must win the active slot", insertedFirst)
            assertFalse("Second concurrent registration must attach rather than overwrite", insertedSecond)
            assertTrue(
                "Late active attach before completion must succeed",
                FilmicVideoDevelopService.tryAttachToActiveJob(
                    jobId = jobId,
                    onSuccess = { received.add("caller3:${it["ok"]}") },
                    onError = null,
                ),
            )

            FilmicVideoDevelopService.completeHandleAndDrainSuccessListeners(
                handle = handle1,
                outMap = mapOf("ok" to "yes"),
            )
            assertEquals(listOf("caller1:yes", "caller2:yes", "caller3:yes"), received)
            assertFalse(
                "After atomic remove+drain, tryAttachToActiveJob must return false (never dangle)",
                FilmicVideoDevelopService.tryAttachToActiveJob(
                    jobId = jobId,
                    onSuccess = { received.add("dangling") },
                    onError = null,
                ),
            )
            assertNull(FilmicVideoDevelopService.peekInMemoryProgress(jobId))

            // Failure path also removes handle atomically with error listener drain.
            val errJobId = "s92_atomic_job_err"
            val errHandle = FilmicVideoDevelopService.RunningJobHandle(
                jobId = errJobId,
                sourceClipPath = handle1.sourceClipPath,
                outputClipPath = handle1.outputClipPath,
                recipeJson = "{}",
                stockName = null,
                logSource = "none",
                checkpointFile = ckpt,
            )
            val errors = ArrayList<String>()
            assertTrue(
                FilmicVideoDevelopService.registerOrAttachJobHandle(
                    candidate = errHandle,
                    initialProgress = 0.05,
                    onSuccess = null,
                    onError = { errors.add(it.message ?: "err") },
                ),
            )
            FilmicVideoDevelopService.failHandleAndDrainErrorListeners(
                handle = errHandle,
                err = IllegalStateException("boom"),
            )
            assertEquals(listOf("boom"), errors)
            assertFalse(FilmicVideoDevelopService.tryAttachToActiveJob(errJobId, null, null))
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun audioPresentationClockAlignsToVideoOriginWithoutDriftOverlapOrBackwardsPts() {
        val originNanos = 500_000_000_000L
        val clock = AudioPresentationClock(
            recordingOriginNanos = originNanos,
            sampleRateHz = VideoRecordingAudio.AUDIO_SAMPLE_RATE,
            channelCount = VideoRecordingAudio.AUDIO_CHANNEL_COUNT,
            bytesPerSample = VideoRecordingAudio.PCM_16BIT_BYTES_PER_SAMPLE,
        )
        val chunkBytes = VideoRecordingAudio.AUDIO_PCM_CHUNK_BYTES // 1024 mono 16-bit frames = 21,333.333 us
        val chunkDurationNs = 21_333_333L
        val initialDelayUs = 12_500L
        val firstReadDoneNs = originNanos + initialDelayUs * 1_000L + chunkDurationNs

        val pts0 = clock.nextChunkPtsUs(chunkBytes, firstReadDoneNs)
        // Simulate severe scheduler wakeup jitter (2 chunks arriving within 1 ms of each other):
        // sample-counted PTS stays exact with zero overlap and zero drift!
        val pts1 = clock.nextChunkPtsUs(chunkBytes, firstReadDoneNs + 500_000L)
        val pts2 = clock.nextChunkPtsUs(chunkBytes, firstReadDoneNs + 900_000L)
        val pts3 = clock.nextChunkPtsUs(chunkBytes, firstReadDoneNs + 90_000_000L)

        assertEquals(initialDelayUs, pts0)
        assertEquals(initialDelayUs + 21_333L, pts1)
        assertEquals(initialDelayUs + 42_666L, pts2)
        // 3 * 1024 = 3072 samples at 48 kHz = exact 64,000 us (zero cumulative truncation error!).
        assertEquals(initialDelayUs + 64_000L, pts3)
        assertEquals(4_096L, clock.submittedFrames())
        // EOS PTS sits at exact end of 4096 samples = initialDelayUs + 85,333 us > pts3.
        assertEquals(initialDelayUs + 85_333L, clock.endOfStreamPtsUs())
        assertTrue(clock.endOfStreamPtsUs() > clock.lastPtsUs())

        // Odd byte counts align cleanly to whole 16-bit sample frames.
        assertEquals(2046, clock.alignToFrameBytes(2047))

        // Muxer output & interleaved remux guards reject negative, duplicate, and backwards timestamps.
        assertEquals(0L, VideoRecordingAudio.normalizeMuxedAudioPtsUs(-500L, -1L))
        assertEquals(21_334L, VideoRecordingAudio.normalizeMuxedAudioPtsUs(21_333L, 21_333L))
        assertEquals(21_335L, VideoRecordingAudio.normalizeMuxedAudioPtsUs(10_000L, 21_334L))
        assertEquals(0L, VideoClipRetrieverFallback.nextInterleavedAudioPtsUs(5_000L, 5_000L, -1L))
        assertEquals(21_333L, VideoClipRetrieverFallback.nextInterleavedAudioPtsUs(26_333L, 5_000L, 0L))
        assertEquals(21_334L, VideoClipRetrieverFallback.nextInterleavedAudioPtsUs(20_000L, 5_000L, 21_333L))
    }

    @Test
    fun resolveClipTimingComputesAccurateCinemaHighSpeedAndCameraFlipRatesAndDurations() {
        // 24 fps cinema clip with a 450 ms mid-clip camera-switch gap keeps exact 24 fps & real duration!
        val flip24Samples = LongArray(24) { idx ->
            val base = (idx.toLong() * 1_000_000L) / 24L
            if (idx >= 12) base + 450_000L else base
        }
        val timing24 = VideoArtifactBuilder.resolveClipTiming(
            sampleTimesUs = flip24Samples,
            fallbackFps = 30,
            fallbackDurationMs = 1_000,
        )
        assertEquals(24, timing24.fps)
        assertEquals(24, timing24.frameCount)
        assertEquals(1_450, timing24.durationMs)

        // 60 fps clip from real sample timestamps (never hardcoded 30 fps).
        val samples60 = LongArray(120) { idx -> (idx.toLong() * 1_000_000L) / 60L }
        val timing60 = VideoArtifactBuilder.resolveClipTiming(
            sampleTimesUs = samples60,
            fallbackFps = 30,
            fallbackDurationMs = 1_000,
        )
        assertEquals(60, timing60.fps)
        assertEquals(120, timing60.frameCount)
        assertEquals(2_000, timing60.durationMs)

        // Fractional NTSC rates (23.976, 29.97, 59.94, 119.88) round cleanly instead of truncating to 23/29/59/119!
        for ((fractional, expected) in listOf(23.976 to 24, 29.97 to 30, 59.94 to 60, 119.88 to 120)) {
            val resolved = VideoArtifactBuilder.resolveClipTiming(
                sampleTimesUs = LongArray(0),
                captureFrameRate = fractional,
                retrieverDurationMs = 2_500,
                fallbackFps = 30,
                fallbackDurationMs = 1_000,
            )
            assertEquals(expected, resolved.fps)
            assertEquals(2_500, resolved.durationMs)
        }

        // Recorded clip duration uses rate-aware frame step (24 fps single frame -> 42 ms, 60 fps -> 17 ms).
        assertEquals(42, VideoRecordingSession.resolveRecordedDurationMs(10L, 0L, 0L, -1L, fps = 24))
        assertEquals(1_000, VideoRecordingSession.resolveRecordedDurationMs(980L, 0L, 983_333L, 990_000L, fps = 60))
    }

    @Test
    fun shareContentProviderMapsMovJxlWebpDngCubeFilmicAndStagesWithoutCollision() {
        val tempRoot = Files.createTempDirectory("filmic_share_provider_").toFile()
        try {
            val cacheDir = File(tempRoot, "cache").apply { mkdirs() }
            val filesDir = File(tempRoot, "files").apply { mkdirs() }
            val extA = File(tempRoot, "external_a").apply { mkdirs() }
            val extB = File(tempRoot, "external_b").apply { mkdirs() }
            val roots = mapOf(
                FilmicShareContentProvider.ROOT_CACHE to cacheDir,
                FilmicShareContentProvider.ROOT_FILES to filesDir,
            )

            val movFile = File(extA, "FMC_20261123.mov").apply { writeBytes(SAMPLE_BYTES_A) }
            val movSameName = File(extB, "FMC_20261123.mov").apply { writeBytes(SAMPLE_BYTES_B) }
            val mp4File = File(filesDir, "clip.mp4").apply { writeBytes(SAMPLE_BYTES_A) }
            val webmFile = File(filesDir, "clip.webm").apply { writeBytes(SAMPLE_BYTES_A) }
            val dngFile = File(filesDir, "negative.dng").apply { writeBytes(DNG_BYTES) }
            val jxlFile = File(filesDir, "photo.jxl").apply { writeBytes(JXL_CODESTREAM_BYTES) }
            val jxlInJpg = File(filesDir, "slot.jpg").apply { writeBytes(JXL_ISOBMFF_BYTES) }
            val webpFile = File(filesDir, "frame.webp").apply { writeBytes(WEBP_BYTES) }
            val filmicFile = File(filesDir, "preset.filmic").apply { writeText("{\"stock\":\"portra\"}") }
            val xmpFile = File(filesDir, "clip.xmp").apply { writeText("<x:xmpmeta/>") }
            val cubeFile = File(filesDir, "grade.cube").apply { writeText("LUT_3D_SIZE 17\n") }

            assertEquals("video/quicktime", FilmicShareContentProvider.mimeTypeForFile(movFile))
            assertEquals("video/mp4", FilmicShareContentProvider.mimeTypeForFile(mp4File))
            assertEquals("video/webm", FilmicShareContentProvider.mimeTypeForFile(webmFile))
            assertEquals("image/x-adobe-dng", FilmicShareContentProvider.mimeTypeForFile(dngFile))
            assertEquals("image/jxl", FilmicShareContentProvider.mimeTypeForFile(jxlFile))
            assertEquals("image/jxl", FilmicShareContentProvider.mimeTypeForFile(jxlInJpg))
            assertEquals("image/webp", FilmicShareContentProvider.mimeTypeForFile(webpFile))
            assertEquals("application/json", FilmicShareContentProvider.mimeTypeForFile(filmicFile))
            assertEquals("application/rdf+xml", FilmicShareContentProvider.mimeTypeForFile(xmpFile))
            assertEquals("text/plain", FilmicShareContentProvider.mimeTypeForFile(cubeFile))

            // Two external files sharing exact basename stage into distinct slots without overwriting!
            val nowMs = 1_765_000_000_000L
            val segsA = FilmicShareContentProvider.resolveSharePathSegments(cacheDir, roots, movFile, nowMs)
            val segsB = FilmicShareContentProvider.resolveSharePathSegments(cacheDir, roots, movSameName, nowMs)
            assertNotEquals("Same-basename staged files must have collision-free URIs", segsA, segsB)

            val resolvedA = FilmicShareContentProvider.resolveFileFromRoots(roots, segsA)
            val resolvedB = FilmicShareContentProvider.resolveFileFromRoots(roots, segsB)
            assertArrayEquals(SAMPLE_BYTES_A, resolvedA.readBytes())
            assertArrayEquals(SAMPLE_BYTES_B, resolvedB.readBytes())
            assertEquals("FMC_20261123.mov", FilmicShareContentProvider.resolveDisplayName(resolvedA))
            assertEquals("FMC_20261123.mov", FilmicShareContentProvider.resolveDisplayName(resolvedB))
            assertEquals("video/quicktime", FilmicShareContentProvider.mimeTypeForFile(resolvedA))

            // Expired share slot is pruned while active share slots survive; path traversal throws SecurityException.
            val exportsDir = File(cacheDir, FilmicShareContentProvider.SHARED_EXPORTS_DIR_NAME)
            val pruned = FilmicShareContentProvider.pruneExpiredStagedShares(
                exportsDir,
                nowEpochMs = nowMs + FilmicShareContentProvider.STAGED_SHARE_TTL_MS + 1_000L,
            )
            assertEquals(2, pruned)
            assertThrows(SecurityException::class.java) {
                FilmicShareContentProvider.resolveFileFromRoots(roots, listOf("cache", "..", "external_a", "FMC_20261123.mov"))
            }
        } finally {
            tempRoot.deleteRecursively()
        }
    }

    @Test
    fun systemMediaStoreWriterPreservesOverwriteDeleteAndJxlDownloadsFallback() {
        val tempDir = Files.createTempDirectory("filmic_mediastore_split_").toFile()
        try {
            val initialJpeg = File(tempDir, "initial.jpg").apply { writeBytes(JPEG_BYTES) }
            val editedJpeg = File(tempDir, "edited.jpg").apply { writeBytes(JPEG_EDITED_BYTES) }
            val jxlFile = File(tempDir, "developed.jxl").apply { writeBytes(JXL_ISOBMFF_BYTES) }
            val dngFile = File(tempDir, "negative.dng").apply { writeBytes(DNG_BYTES) }
            val videoFile = File(tempDir, "clip.mp4").apply { writeBytes(SAMPLE_BYTES_A) }
            val store = FakeMediaStoreOps().apply { rejectJxlInImages = true }
            val writer = SystemMediaStoreWriter(store)

            val firstSave = writer.saveToSystemLibrary(initialJpeg.absolutePath, "FMC_01", null)
            val firstUri = firstSave[CameraKey.SAVED_JPEG_URI] as String
            // Non-destructive replace: inserts pending item, copies, publishes, then deletes old URI (never opens "wt").
            store.denyTruncate.add(firstUri)
            val overwritten = writer.saveToSystemLibrary(editedJpeg.absolutePath, "FMC_01", null, replaceJpegUri = firstUri)
            val replacedUri = overwritten[CameraKey.SAVED_JPEG_URI] as String
            assertNotEquals(firstUri, replacedUri)
            assertFalse(store.items.containsKey(firstUri))
            assertTrue(store.items.getValue(replacedUri).published)
            assertArrayEquals(JPEG_EDITED_BYTES, store.items.getValue(replacedUri).bytes)

            val fallbackUri = writer.saveToSystemLibrary(initialJpeg.absolutePath, "FMC_01", null, replaceJpegUri = replacedUri)[CameraKey.SAVED_JPEG_URI] as String
            assertNotEquals(replacedUri, fallbackUri)
            assertFalse(store.items.containsKey(replacedUri))

            val jxlSave = writer.saveToSystemLibrary(jxlFile.absolutePath, "FMC_02", dngFile.absolutePath, videoFile.absolutePath)
            val jxlUri = jxlSave[CameraKey.SAVED_JPEG_URI] as String
            val dngUri = jxlSave[CameraKey.SAVED_DNG_URI] as String
            val vidUri = jxlSave[CameraKey.SAVED_VIDEO_URI] as String
            assertTrue(jxlUri.startsWith(DOWNLOADS_PREFIX))
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_JXL, store.items.getValue(jxlUri).mimeType)
            assertEquals(SystemMediaStoreWriter.DEFAULT_DOWNLOADS_RELATIVE_PATH, store.items.getValue(jxlUri).relativePath)
            assertEquals(4, writer.deleteFromSystemLibrary(listOf(fallbackUri, fallbackUri, jxlUri, dngUri, vidUri, "file:///ignored")))
            assertTrue(store.items.isEmpty())
        } finally {
            tempDir.deleteRecursively()
        }
    }

    private class FakeMediaStoreOps : MediaStoreOps {
        class Entry(val displayName: String, val mimeType: String, val relativePath: String, var bytes: ByteArray = ByteArray(0), var published: Boolean = false)
        val items = LinkedHashMap<String, Entry>()
        val denyTruncate = HashSet<String>()
        var rejectJxlInImages = false
        private var nextId = 1

        private fun streamFor(entry: Entry): OutputStream = object : ByteArrayOutputStream() {
            override fun close() {
                super.close()
                entry.bytes = toByteArray()
            }
        }

        override fun openTruncatedOutputStream(uriString: String): OutputStream? {
            if (denyTruncate.contains(uriString)) throw SecurityException("denied")
            return items[uriString]?.let(::streamFor)
        }

        override fun insertPendingItem(
            collection: MediaCollectionKind,
            displayName: String,
            mimeType: String,
            relativePath: String,
            capturedAtEpochMs: Long?,
        ): String {
            if (rejectJxlInImages && collection == MediaCollectionKind.IMAGES && mimeType == SystemMediaStoreWriter.MIME_TYPE_JXL) {
                throw IllegalArgumentException("JXL rejected in Images")
            }
            val prefix = when (collection) {
                MediaCollectionKind.IMAGES -> "content://media/external/images/media/"
                MediaCollectionKind.VIDEO -> "content://media/external/video/media/"
                MediaCollectionKind.DOWNLOADS -> DOWNLOADS_PREFIX
            }
            return "$prefix${nextId++}".also { items[it] = Entry(displayName, mimeType, relativePath) }
        }

        override fun openInsertOutputStream(uriString: String): OutputStream? = items[uriString]?.let(::streamFor)
        override fun publishPendingItem(uriString: String) {
            items[uriString]?.published = true
        }
        override fun deleteUri(uriString: String): Int = if (items.remove(uriString) != null) 1 else 0
    }

    private companion object {
        const val API_26 = 26
        const val API_29 = 29
        const val API_31 = 31
        const val API_33 = 33
        const val API_34 = 34
        const val API_35 = 35
        const val API_36 = 36
        const val DOWNLOADS_PREFIX = "content://media/external/downloads/"
        val SAMPLE_BYTES_A = byteArrayOf(0x00, 0x00, 0x00, 0x14, 0x66, 0x74, 0x79, 0x70, 0x71, 0x74)
        val SAMPLE_BYTES_B = byteArrayOf(0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x6D, 0x70, 0x34, 0x32)
        val DNG_BYTES = byteArrayOf(0x49, 0x49, 0x2A, 0x00)
        val JPEG_BYTES = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x01, 0x02)
        val JPEG_EDITED_BYTES = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x05, 0x06, 0x07)
        val JXL_CODESTREAM_BYTES = byteArrayOf(0xFF.toByte(), 0x0A, 0x11, 0x22)
        val JXL_ISOBMFF_BYTES = byteArrayOf(
            0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87.toByte(), 0x0A,
        )
        val WEBP_BYTES = "RIFF\u0008\u0000\u0000\u0000WEBP\u0001".toByteArray(Charsets.ISO_8859_1)
    }
}
