package co.dmnk.filmic

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VideoTimelineTest {
    private val nanosPerMilli = 1_000_000L
    private val origin = 5_000L * nanosPerMilli

    private fun atMs(ms: Long) = origin + ms * nanosPerMilli

    @Test
    fun firstFrameIsAnchoredAtZeroEvenAfterStartupStall() {
        val clock = VideoPresentationClock(origin)
        assertEquals(VideoPresentationClock.NO_PTS, clock.lastPtsUs())
        // First camera frame only arrives 400 ms after startRecording.
        assertEquals(0L, clock.ptsUsFor(atMs(400)))
        assertEquals(433_000L, clock.ptsUsFor(atMs(433)))
        assertEquals(466_000L, clock.ptsUsFor(atMs(466)))
    }

    @Test
    fun ptsStayStrictlyIncreasingForDuplicateOrLateArrivals() {
        val clock = VideoPresentationClock(origin)
        clock.ptsUsFor(atMs(0))
        val a = clock.ptsUsFor(atMs(33))
        val b = clock.ptsUsFor(atMs(33))
        val c = clock.ptsUsFor(atMs(20))
        assertTrue(b > a)
        assertTrue(c > b)
        assertEquals(33_000L + 2 * VideoPresentationClock.MIN_PTS_STEP_US, c)
    }

    @Test
    fun ptsAreContinuousAcrossCameraSwitchGap() {
        val clock = VideoPresentationClock(origin)
        val framePeriodMs = 33L
        var t = 0L
        val pts = ArrayList<Long>()
        while (t <= 2_000L) {
            pts.add(clock.ptsUsFor(atMs(t)))
            t += framePeriodMs
        }
        // Camera switch: ~700 ms without frames, then the new camera resumes (its sensor
        // timestamps use another time base, but arrival times stay on the same clock).
        val lastBeforeSwitch = pts.last()
        val resumeMs = t + 700L
        val firstAfterSwitch = clock.ptsUsFor(atMs(resumeMs))
        assertEquals(resumeMs * 1_000L, firstAfterSwitch)
        assertTrue(firstAfterSwitch - lastBeforeSwitch >= 700_000L)
        var u = resumeMs + framePeriodMs
        while (u <= 4_000L) {
            pts.add(clock.ptsUsFor(atMs(u)))
            u += framePeriodMs
        }
        // Track spans the full wall-clock duration (no reset, no compression).
        assertTrue(clock.lastPtsUs() >= 3_960_000L)
        assertTrue(pts.zipWithNext().all { (p, q) -> q > p })
    }

    @Test
    fun clipTimelineRebasesAndSortsDecodeOrderSamples() {
        val timeline = ClipFrameTimeline.fromSampleTimes(longArrayOf(1_066_000, 1_000_000, 1_033_000, -1, 1_033_000), 30)
        assertEquals(3, timeline.frameCount)
        assertEquals(0L, timeline.ptsUsFor(0))
        assertEquals(33_000L, timeline.ptsUsFor(1))
        assertEquals(66_000L, timeline.ptsUsFor(2))
        // Extrapolates beyond the last known sample at the nominal frame step.
        assertEquals(66_000L + 2 * 33_333L, timeline.ptsUsFor(4))
    }

    @Test
    fun clipTimelineKeepsSwitchGapHold() {
        val samples = longArrayOf(0, 33_000, 66_000, 800_000, 833_000)
        val timeline = ClipFrameTimeline.fromSampleTimes(samples, 30)
        assertEquals(800_000L, timeline.ptsUsFor(3))
    }

    @Test
    fun emptyClipTimelineFallsBackToUniformSteps() {
        val timeline = ClipFrameTimeline.fromSampleTimes(LongArray(0), 25)
        assertEquals(0, timeline.frameCount)
        assertEquals(80_000L, timeline.ptsUsFor(2))
    }

    @Test
    fun posterBlacknessCheck() {
        val w = 64
        val h = 36
        val black = ByteArray(w * h * 3)
        assertTrue(PosterFrameCheck.isEffectivelyBlack(black, w, h))
        val nearBlack = ByteArray(w * h * 3) { PosterFrameCheck.BLACK_CHANNEL_THRESHOLD.toByte() }
        assertTrue(PosterFrameCheck.isEffectivelyBlack(nearBlack, w, h))
        val dimScene = ByteArray(w * h * 3) { 40 }
        assertFalse(PosterFrameCheck.isEffectivelyBlack(dimScene, w, h))
        val brightCorner = black.copyOf().also { it[0] = 0xFF.toByte() }
        assertFalse(PosterFrameCheck.isEffectivelyBlack(brightCorner, w, h))
        assertTrue(PosterFrameCheck.isEffectivelyBlack(null, w, h))
        assertTrue(PosterFrameCheck.isEffectivelyBlack(ByteArray(10), w, h))
        assertTrue(PosterFrameCheck.isEffectivelyBlack(dimScene, 0, h))
    }

    @Test
    fun recordedClipMapMatchesDartDecoderContract() {
        val poster = byteArrayOf(0x42, 0x4D, 1)
        val map = VideoChannelMaps.recordedClip(
            videoFilePath = "/cache/captures/clip.mp4",
            xmpSidecarPath = null,
            posterBmpBytes = poster,
            size = EncodeSize(1080, 1920),
            fps = 30,
            durationMs = 4_120,
            droppedFrames = 2,
            is10BitLog = false,
            logSource = LogSourceWire.NONE.wire,
            mp4ColrBoxBytes = null,
        )
        // Keys/types required by `decodeRecordedVideoClip` in hardware_camera_channel.dart.
        assertEquals("/cache/captures/clip.mp4", map[CameraKey.VIDEO_FILE_PATH])
        assertEquals(1080, map[CameraKey.WIDTH])
        assertEquals(1920, map[CameraKey.HEIGHT])
        assertEquals(30, map[CameraKey.FPS])
        assertEquals(4_120, map[CameraKey.DURATION_MS])
        assertEquals(2, map[CameraKey.DROPPED_FRAMES])
        assertEquals(0, map[CameraKey.ORIENTATION_DEGREES])
        assertEquals(false, map[CameraKey.IS_10_BIT_LOG])
        assertEquals("none", map[CameraKey.LOG_SOURCE])
        assertArrayEquals(poster, map[CameraKey.POSTER_BMP_BYTES] as ByteArray)
        assertTrue(map.containsKey(CameraKey.XMP_SIDECAR_PATH))
        assertTrue(map.containsKey(CameraKey.MP4_COLR_BOX_BYTES))
    }

    @Test
    fun developedClipMapMatchesDartDecoderContract() {
        val poster = byteArrayOf(0x42, 0x4D)
        val map = VideoChannelMaps.developedClip("/out/graded.mp4", poster, developedFrames = 120, developElapsedMs = 900)
        assertEquals(
            setOf(
                CameraKey.VIDEO_FILE_PATH,
                CameraKey.POSTER_BMP_BYTES,
                CameraKey.DEVELOPED_FRAMES,
                CameraKey.DEVELOP_ELAPSED_MS,
            ),
            map.keys,
        )
        assertEquals("/out/graded.mp4", map[CameraKey.VIDEO_FILE_PATH])
        assertEquals(120, map[CameraKey.DEVELOPED_FRAMES])
        assertEquals(900, map[CameraKey.DEVELOP_ELAPSED_MS])
        val noPoster = VideoChannelMaps.developedClip("/out/graded.mp4", ByteArray(0), developedFrames = -1, developElapsedMs = -5)
        assertNull(noPoster[CameraKey.POSTER_BMP_BYTES])
        assertEquals(0, noPoster[CameraKey.DEVELOPED_FRAMES])
        assertEquals(0, noPoster[CameraKey.DEVELOP_ELAPSED_MS])
    }

    @Test
    fun channelKeysMatchDartWireNames() {
        assertEquals("videoFilePath", CameraKey.VIDEO_FILE_PATH)
        assertEquals("posterBmpBytes", CameraKey.POSTER_BMP_BYTES)
        assertEquals("developedFrames", CameraKey.DEVELOPED_FRAMES)
        assertEquals("developElapsedMs", CameraKey.DEVELOP_ELAPSED_MS)
        assertEquals("orientationDegrees", CameraKey.ORIENTATION_DEGREES)
        assertEquals("supportsCameraSwitchWhileRecording", CameraKey.SUPPORTS_CAMERA_SWITCH_WHILE_RECORDING)
        assertEquals("supportsStillCaptureWhileRecording", CameraKey.SUPPORTS_STILL_CAPTURE_WHILE_RECORDING)
    }

    @Test
    fun parseTrimRangeUsExtractsValidBoundsAndIgnoresUnsetJson() {
        val none = VideoClipDeveloper.parseTrimRangeUs("""{"contrast":1.0}""")
        assertFalse(none.hasTrim)
        assertEquals(0L, none.startUs)
        assertNull(none.endUs)

        val trimmed = VideoClipDeveloper.parseTrimRangeUs(
            """{"contrast":1.0,"video_trim_start_ms":500,"video_trim_end_ms":2500}""",
        )
        assertTrue(trimmed.hasTrim)
        assertEquals(500_000L, trimmed.startUs)
        assertEquals(2_500_000L, trimmed.endUs)
        assertEquals(2_000, trimmed.effectiveDurationMs(3_000))

        val slowTrimmed = VideoClipDeveloper.parseTrimRangeUs(
            """{"video_trim_start_ms":500,"video_trim_end_ms":2500,"video_playback_speed":0.5}""",
        )
        assertTrue(slowTrimmed.hasTrim)
        assertTrue(slowTrimmed.hasCustomSpeed)
        assertEquals(4_000, slowTrimmed.effectiveDurationMs(3_000))
        assertEquals(1_000_000L, slowTrimmed.scaleRebasedPtsUs(500_000L))

        val fastOnly = VideoClipDeveloper.parseTrimRangeUs("""{"video_playback_speed":2.0}""")
        assertFalse(fastOnly.hasTrim)
        assertTrue(fastOnly.hasCustomSpeed)
        assertEquals(1_500, fastOnly.effectiveDurationMs(3_000))
        assertEquals(250_000L, fastOnly.scaleRebasedPtsUs(500_000L))
    }

    @Test
    fun hevcSdrBitrateIsSignificantlySmallerThanAvcWhileKeepingLogArchival() {
        val hevc1080 = VideoEncoderConfigurator.calculateTargetBitrate(
            encodeWidth = 1080,
            encodeHeight = 1920,
            fps = 30,
            isTrue10BitLog = false,
            useHevcSdr = true,
        )
        val avc1080 = VideoEncoderConfigurator.calculateTargetBitrate(
            encodeWidth = 1080,
            encodeHeight = 1920,
            fps = 30,
            isTrue10BitLog = false,
            useHevcSdr = false,
        )
        val log1080 = VideoEncoderConfigurator.calculateTargetBitrate(
            encodeWidth = 1080,
            encodeHeight = 1920,
            fps = 30,
            isTrue10BitLog = true,
        )
        assertTrue("HEVC 1080p bitrate ($hevc1080) should be smaller than AVC ($avc1080)", hevc1080 < avc1080)
        assertTrue("10-bit Log bitrate ($log1080) should exceed SDR AVC ($avc1080)", log1080 > avc1080)
    }

    @Test
    fun scrubAndSingleFrameResolutionCapsShareOrderedSingleSourceOfTruth() {
        assertEquals(128, VideoClipMediaInspector.MIN_SCRUB_MAX_EDGE)
        assertEquals(480, VideoClipMediaInspector.DEFAULT_SCRUB_MAX_EDGE)
        assertEquals(1080, VideoClipMediaInspector.DEFAULT_SINGLE_FRAME_MAX_EDGE)
        assertEquals(1280, VideoClipMediaInspector.MAX_SCRUB_MAX_EDGE)
        assertEquals(
            VideoClipMediaInspector.DEFAULT_SCRUB_MAX_EDGE,
            HardwareCameraVideoAndLibraryHandler.DEFAULT_SCRUB_MAX_EDGE,
        )
        assertEquals(
            VideoClipMediaInspector.DEFAULT_SINGLE_FRAME_MAX_EDGE,
            HardwareCameraVideoAndLibraryHandler.DEFAULT_SINGLE_FRAME_MAX_EDGE,
        )
        assertTrue(VideoClipMediaInspector.MIN_SCRUB_MAX_EDGE < VideoClipMediaInspector.DEFAULT_SCRUB_MAX_EDGE)
        assertTrue(VideoClipMediaInspector.DEFAULT_SCRUB_MAX_EDGE < VideoClipMediaInspector.DEFAULT_SINGLE_FRAME_MAX_EDGE)
        assertTrue(VideoClipMediaInspector.DEFAULT_SINGLE_FRAME_MAX_EDGE <= VideoClipMediaInspector.MAX_SCRUB_MAX_EDGE)
    }

    @Test
    fun inspectedVideoTransferClassifiesHlg10AndTenBitBt2020SeparatelyFromSdr() {
        val hlgDirect = VideoClipMediaInspector.resolveInspectedVideoTransfer(
            colorTransfer = android.media.MediaFormat.COLOR_TRANSFER_HLG,
            colorStandard = android.media.MediaFormat.COLOR_STANDARD_BT2020,
            codecProfile = null,
            mime = android.media.MediaFormat.MIMETYPE_VIDEO_HEVC,
        )
        assertEquals(true to LogSourceWire.HLG10, hlgDirect)

        val hevcMain10Bt2020 = VideoClipMediaInspector.resolveInspectedVideoTransfer(
            colorTransfer = null,
            colorStandard = android.media.MediaFormat.COLOR_STANDARD_BT2020,
            codecProfile = android.media.MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10,
            mime = android.media.MediaFormat.MIMETYPE_VIDEO_HEVC,
        )
        assertEquals(true to LogSourceWire.HLG10, hevcMain10Bt2020)

        val sdrBt709 = VideoClipMediaInspector.resolveInspectedVideoTransfer(
            colorTransfer = android.media.MediaFormat.COLOR_TRANSFER_SDR_VIDEO,
            colorStandard = android.media.MediaFormat.COLOR_STANDARD_BT709,
            codecProfile = android.media.MediaCodecInfo.CodecProfileLevel.HEVCProfileMain,
            mime = android.media.MediaFormat.MIMETYPE_VIDEO_HEVC,
        )
        assertEquals(false to LogSourceWire.NONE, sdrBt709)

        assertEquals(".mp4", ExternalMediaImportChannel.resolveFallbackExtensionForMime("video/mp4"))
        assertEquals(".mov", ExternalMediaImportChannel.resolveFallbackExtensionForMime("video/quicktime"))
        assertEquals(".m4v", ExternalMediaImportChannel.resolveFallbackExtensionForMime("video/x-m4v"))
        assertEquals(".webm", ExternalMediaImportChannel.resolveFallbackExtensionForMime("video/webm"))
        assertTrue(VideoClipAudioRetimer.isMp4DirectRemuxAudioMime("audio/mp4a-latm"))
        assertFalse(VideoClipAudioRetimer.isMp4DirectRemuxAudioMime("audio/opus"))
        assertFalse(VideoClipAudioRetimer.isMp4DirectRemuxAudioMime("audio/vorbis"))
        assertFalse(VideoClipAudioRetimer.isMp4DirectRemuxAudioMime(null))
    }

    @Test
    fun nativeRustWsolaAudioTimeStretchPreservesPitchAndScalesDurationOverJni() {
        val sampleRate = 48_000
        val channels = 2
        val frames = sampleRate / 2 // 0.5s
        val pcm = ShortArray(frames * channels)
        for (i in 0 until frames) {
            val t = i.toDouble() / sampleRate.toDouble()
            val v = kotlin.math.round(kotlin.math.sin(2.0 * kotlin.math.PI * 440.0 * t) * 16_000.0).toInt().toShort()
            pcm[i * 2] = v
            pcm[i * 2 + 1] = v
        }

        val slowed = VideoClipAudioRetimer.stretchPcm16Interleaved(pcm, sampleRate, channels, 0.5)
        assertEquals(frames * 2 * channels, slowed!!.size)
        val sped = VideoClipAudioRetimer.stretchPcm16Interleaved(pcm, sampleRate, channels, 2.0)
        assertEquals((frames / 2) * channels, sped!!.size)

        fun estimateLeftHz(samples: ShortArray): Double {
            val totalFrames = samples.size / channels
            val start = totalFrames / 6
            val end = (totalFrames * 5) / 6
            var crossings = 0
            for (f in (start + 1) until end) {
                if (samples[(f - 1) * channels] <= 0 && samples[f * channels] > 0) {
                    crossings += 1
                }
            }
            val secs = (end - start).toDouble() / sampleRate.toDouble()
            return crossings.toDouble() / secs
        }
        assertTrue("0.5x pitch drifted: ${estimateLeftHz(slowed)}", kotlin.math.abs(estimateLeftHz(slowed) - 440.0) <= 18.0)
        assertTrue("2.0x pitch drifted: ${estimateLeftHz(sped)}", kotlin.math.abs(estimateLeftHz(sped) - 440.0) <= 18.0)
        assertEquals(500_000L, VideoClipAudioRetimer.computeAudioPtsUs(24_000L, sampleRate))
        assertEquals(0L, VideoClipAudioRetimer.computeAudioPtsUs(0L, sampleRate))
    }

    @Test
    fun jniEdgeCasesZeroSkewAlignmentAndMultiChunkCrossfadeContinuity() {
        val sampleRate = 48_000

        // 1. Empty, 1-frame mono, 15-frame stereo, and invalid/unaligned JNI inputs.
        val empty = VideoClipAudioRetimer.stretchPcm16Interleaved(ShortArray(0), sampleRate, 2, 0.5)
        assertEquals(0, empty!!.size)

        val oneMono = VideoClipAudioRetimer.stretchPcm16Interleaved(shortArrayOf(12_000), sampleRate, 1, 0.25)
        assertEquals(4, oneMono!!.size)

        val shortStereo = ShortArray(30) { idx -> ((idx * 900) - 12_000).toShort() }
        val shortStretched = VideoClipAudioRetimer.stretchPcm16Interleaved(shortStereo, sampleRate, 2, 0.5)
        assertEquals(60, shortStretched!!.size)

        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2), sampleRate, 0, 0.5))
        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2), sampleRate, 9, 0.5))
        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2), 4_000, 2, 0.5))
        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2), sampleRate, 2, 0.0))
        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2), sampleRate, 2, Double.NaN))
        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2), sampleRate, 2, Double.POSITIVE_INFINITY))
        assertNull(FilmicNativePreviewBridge.timeStretchPcm16Native(shortArrayOf(1, 2, 3), sampleRate, 2, 0.5))

        // 2. Zero-PDC transient lip-sync alignment over JNI (click at 200 ms -> 400 ms at 0.5x, 100 ms at 2.0x).
        val inFrames = 24_000
        val clickCenter = 9_600
        val clickPcm = ShortArray(inFrames * 2)
        for (offset in 0 until 48) {
            val f = clickCenter - 24 + offset
            val sign = if (offset % 2 == 0) 1 else -1
            clickPcm[f * 2] = (25_000 * sign).toShort()
            clickPcm[f * 2 + 1] = (22_000 * sign).toShort()
        }
        for (speed in doubleArrayOf(0.5, 2.0)) {
            val out = VideoClipAudioRetimer.stretchPcm16Interleaved(clickPcm, sampleRate, 2, speed)!!
            val outFrames = out.size / 2
            var peakFrame = 0
            var peakEnergy = 0L
            for (f in 0 until outFrames) {
                val l = out[f * 2].toLong()
                val r = out[f * 2 + 1].toLong()
                val e = l * l + r * r
                if (e > peakEnergy) {
                    peakEnergy = e
                    peakFrame = f
                }
            }
            val expectedPeak = kotlin.math.round(clickCenter.toDouble() / speed).toInt()
            assertTrue(
                "JNI transient skew too large at ${speed}x: peak=$peakFrame expected=$expectedPeak",
                kotlin.math.abs(peakFrame - expectedPeak) <= 576,
            )
        }

        // 3. Multi-chunk raised-cosine overlap-crossfade streaming: exact frame count & zero seam clicks.
        val totalFrames = 24_000
        val fullSine = ShortArray(totalFrames * 2)
        for (i in 0 until totalFrames) {
            val t = i.toDouble() / sampleRate.toDouble()
            val l = kotlin.math.round(kotlin.math.sin(2.0 * Math.PI * 440.0 * t) * 16_000.0).toInt().toShort()
            val r = kotlin.math.round(kotlin.math.sin(2.0 * Math.PI * 440.0 * t + 0.6) * 14_000.0).toInt().toShort()
            fullSine[i * 2] = l
            fullSine[i * 2 + 1] = r
        }
        for (speed in doubleArrayOf(0.25, 0.5, 1.0, 2.0, 4.0)) {
            val chunksOut = ArrayList<ShortArray>()
            val chunker = VideoClipAudioRetimer.ChunkedAudioTimeStretcher(
                sampleRateHz = sampleRate,
                channels = 2,
                playbackSpeed = speed,
                chunkDurationFrames = 4_000,
                onStretchedPcm = { chunksOut.add(it) },
            )
            // Feed in irregular decoder-like 1,024-frame AAC buffers across 6+ chunk boundaries.
            var cursor = 0
            val feedStepSamples = 1_024 * 2
            while (cursor < fullSine.size) {
                val n = minOf(feedStepSamples, fullSine.size - cursor)
                chunker.appendInterleaved(fullSine, cursor, n)
                cursor += n
            }
            chunker.finish()

            val totalSamples = chunksOut.sumOf { it.size }
            val joined = ShortArray(totalSamples)
            var writePos = 0
            for (part in chunksOut) {
                System.arraycopy(part, 0, joined, writePos, part.size)
                writePos += part.size
            }
            val expectedFrames = kotlin.math.round(totalFrames.toDouble() / speed).toInt()
            assertEquals("Exact cumulative multi-chunk frames at ${speed}x", expectedFrames * 2, joined.size)

            // Verify zero click spikes across all 6 chunk seams (theoretical max 440 Hz step ~922).
            var maxDeltaL = 0
            val outFrames = joined.size / 2
            for (f in 1 until outFrames) {
                val dl = kotlin.math.abs(joined[f * 2].toInt() - joined[(f - 1) * 2].toInt())
                if (dl > maxDeltaL) maxDeltaL = dl
            }
            assertTrue(
                "Multi-chunk seam click detected at ${speed}x: maxDeltaL=$maxDeltaL",
                maxDeltaL < 2_600,
            )

            // Stateful JNI OfflineStretchSession must match one-shot output sample-for-sample!
            val oneshot = VideoClipAudioRetimer.stretchPcm16Interleaved(fullSine, sampleRate, 2, speed)!!
            assertEquals("Streaming vs one-shot length at ${speed}x", oneshot.size, joined.size)
            var maxDiff = 0
            for (i in joined.indices) {
                val d = kotlin.math.abs(joined[i].toInt() - oneshot[i].toInt())
                if (d > maxDiff) maxDiff = d
            }
            assertTrue(
                "Streaming JNI session diverged from one-shot at ${speed}x: maxDiff=$maxDiff",
                maxDiff <= 1,
            )
        }
    }

    @Test
    fun jniStretchSessionEdgeCasesAlternatingStereoAndAudioTailCap() {
        val sampleRate = 48_000
        FilmicNativePreviewBridge.requireNativeAvailable()

        // Invalid session handles fail cleanly (null / no-op, never crash).
        for (badHandle in longArrayOf(0L, -1L, 999_999L)) {
            assertNull(FilmicNativePreviewBridge.pushAudioStretchSessionPcm16Native(badHandle, shortArrayOf(1, 2)))
            assertNull(FilmicNativePreviewBridge.flushAudioStretchSessionPcm16Native(badHandle))
            FilmicNativePreviewBridge.destroyAudioStretchSessionNative(badHandle)
        }
        assertEquals(0L, FilmicNativePreviewBridge.createAudioStretchSessionNative(sampleRate, 0, 0.5))
        assertEquals(0L, FilmicNativePreviewBridge.createAudioStretchSessionNative(sampleRate, 2, 0.1))

        // Unaligned push returns null; empty/double flush return empty arrays safely.
        val handle = FilmicNativePreviewBridge.createAudioStretchSessionNative(sampleRate, 2, 0.5)
        assertTrue("expected non-zero session handle", handle > 0L)
        try {
            assertNull(FilmicNativePreviewBridge.pushAudioStretchSessionPcm16Native(handle, shortArrayOf(1, 2, 3)))
            assertEquals(0, FilmicNativePreviewBridge.flushAudioStretchSessionPcm16Native(handle)!!.size)
            assertEquals(0, FilmicNativePreviewBridge.flushAudioStretchSessionPcm16Native(handle)!!.size)
        } finally {
            FilmicNativePreviewBridge.destroyAudioStretchSessionNative(handle)
        }

        // ChunkedAudioTimeStretcher fails loudly when given invalid speed.
        var threw = false
        try {
            VideoClipAudioRetimer.ChunkedAudioTimeStretcher(sampleRate, 2, 9.0) {}
        } catch (_: IllegalStateException) {
            threw = true
        }
        assertTrue("expected IllegalStateException for invalid speed", threw)

        // Equal-amplitude alternating-dominance stereo streams cleanly with zero flip-flop clicks.
        val frames = 16_000
        val altStereo = ShortArray(frames * 2)
        for (i in 0 until frames) {
            val t = i.toDouble() / sampleRate.toDouble()
            val wobble = 0.08 * kotlin.math.sin(2.0 * Math.PI * 13.0 * t)
            val ph = 2.0 * Math.PI * 523.25 * t
            altStereo[i * 2] = kotlin.math.round((0.5 + wobble) * kotlin.math.sin(ph) * 28_000.0).toInt().toShort()
            altStereo[i * 2 + 1] = kotlin.math.round((0.5 - wobble) * kotlin.math.sin(ph + 0.9) * 28_000.0).toInt().toShort()
        }
        val altChunks = ArrayList<ShortArray>()
        VideoClipAudioRetimer.ChunkedAudioTimeStretcher(sampleRate, 2, 0.75, 3_000) {
            altChunks.add(it)
        }.use { stretcher ->
            stretcher.appendInterleaved(altStereo)
            stretcher.finish()
        }
        val altJoined = ShortArray(altChunks.sumOf { it.size })
        var pos = 0
        for (c in altChunks) {
            System.arraycopy(c, 0, altJoined, pos, c.size)
            pos += c.size
        }
        val outFrames = altJoined.size / 2
        var maxStep = 0
        for (f in (outFrames / 5) until ((outFrames * 4) / 5 - 1)) {
            maxStep = maxOf(
                maxStep,
                kotlin.math.abs(altJoined[(f + 1) * 2].toInt() - altJoined[f * 2].toInt()),
                kotlin.math.abs(altJoined[(f + 1) * 2 + 1].toInt() - altJoined[f * 2 + 1].toInt()),
            )
        }
        assertTrue("Alternating-stereo JNI flip-flop click: maxStep=$maxStep", maxStep < 2_800)

        // Audio tail cap aligns trailing audio cleanly to muxed video end PTS.
        assertNull(VideoClipAudioRetimer.resolveAudioTailCapPtsUs(-1L, -1L))
        assertEquals(6_590_311L, VideoClipAudioRetimer.resolveAudioTailCapPtsUs(0L, 6_590_311L))
        assertEquals(6_590_000L, VideoClipAudioRetimer.resolveAudioTailCapPtsUs(100_000L, 6_690_000L))
        assertEquals(0L, VideoClipAudioRetimer.resolveAudioTailCapPtsUs(200_000L, 100_000L))
    }
}
