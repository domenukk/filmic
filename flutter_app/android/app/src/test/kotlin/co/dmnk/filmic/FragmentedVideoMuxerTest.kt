package co.dmnk.filmic

import android.media.MediaCodec
import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets

@OptIn(UnstableApi::class)
class FragmentedVideoMuxerTest {
    @get:Rule
    val tempFolder = TemporaryFolder()

    private data class IsoBmffBox(
        val type: String,
        val offset: Int,
        val size: Int,
    )

    private fun parseTopLevelBoxes(bytes: ByteArray, startOffset: Int = 0, endOffset: Int = bytes.size): List<IsoBmffBox> {
        val boxes = mutableListOf<IsoBmffBox>()
        var cursor = startOffset
        val wrapped = ByteBuffer.wrap(bytes).order(ByteOrder.BIG_ENDIAN)
        while (cursor + BOX_HEADER_BYTES <= endOffset) {
            val size32 = wrapped.getInt(cursor)
            val type = String(bytes, cursor + BOX_TYPE_OFFSET, BOX_TYPE_BYTES, StandardCharsets.US_ASCII)
            val boxSize = when {
                size32 == EXTENDED_SIZE_MARKER && cursor + EXTENDED_BOX_HEADER_BYTES <= endOffset -> {
                    wrapped.getLong(cursor + BOX_HEADER_BYTES).toInt()
                }
                size32 == BOX_TO_EOF_MARKER -> endOffset - cursor
                else -> size32
            }
            if (boxSize < BOX_HEADER_BYTES || cursor + boxSize > endOffset) {
                break
            }
            boxes.add(IsoBmffBox(type = type, offset = cursor, size = boxSize))
            cursor += boxSize
        }
        return boxes
    }

    private fun buildAvcFormat(): Format = Format.Builder()
        .setSampleMimeType(MimeTypes.VIDEO_H264)
        .setWidth(TEST_VIDEO_WIDTH)
        .setHeight(TEST_VIDEO_HEIGHT)
        .setFrameRate(TEST_VIDEO_FPS.toFloat())
        .setInitializationData(listOf(ANNEX_B_H264_SPS, ANNEX_B_H264_PPS))
        .build()

    private fun makeBufferInfo(size: Int, ptsUs: Long, isKeyFrame: Boolean): MediaCodec.BufferInfo =
        MediaCodec.BufferInfo().apply {
            offset = 0
            this.size = size
            presentationTimeUs = ptsUs
            flags = if (isKeyFrame) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0
        }

    @Test
    fun midRecordingSigkillLeavesPlayableFragmentedMp4WithMultipleMoofMdatPairsOnDisk() {
        val videoFile = File(tempFolder.root, "sigkill_recording.mp4")
        val muxer = FragmentedMp4RecordingMuxer(
            videoFile = videoFile,
            fragmentDurationMs = FragmentedMp4RecordingMuxer.DEFAULT_RECORDING_FRAGMENT_DURATION_MS,
        )
        muxer.setOrientationHint(ORIENTATION_90_DEGREES)
        muxer.setLocation(SAMPLE_LAT_DEG, SAMPLE_LON_DEG)
        val videoTrack = muxer.addMedia3Track(buildAvcFormat())
        muxer.start()

        // Stream 3.0 seconds (0 ms .. 3,000 ms) at 30 fps with an IDR keyframe every 1 second.
        val totalFrames = TEST_VIDEO_FPS * THREE_SECONDS + 1
        for (frameIndex in 0 until totalFrames) {
            val isKeyFrame = (frameIndex % TEST_VIDEO_FPS) == 0
            val payload = if (isKeyFrame) ANNEX_B_H264_IDR else ANNEX_B_H264_P_SLICE
            val ptsUs = (frameIndex.toLong() * MICROS_PER_SECOND) / TEST_VIDEO_FPS.toLong()
            val sampleBuf = ByteBuffer.wrap(payload)
            val info = makeBufferInfo(
                size = payload.size,
                ptsUs = ptsUs,
                isKeyFrame = isKeyFrame,
            )
            muxer.writeSampleData(videoTrack, sampleBuf, info)
        }

        // Simulate hard OS SIGKILL: inspect raw bytes on disk WITHOUT calling stop() or release().
        val rawBytes = videoFile.readBytes()
        assertTrue("Expected non-empty fragmented MP4 on disk before stop()", rawBytes.size > MIN_VALID_FMP4_BYTES)

        val topBoxes = parseTopLevelBoxes(rawBytes)
        assertTrue("Expected at least 6 top-level boxes (ftyp, moov, 2x moof+mdat), got $topBoxes", topBoxes.size >= 6)
        assertEquals(BOX_FTYP, topBoxes.first().type)

        val moovBox = topBoxes.firstOrNull { it.type == BOX_MOOV }
        assertTrue("Expected moov initialization box before stop()", moovBox != null)
        val moovChildren = parseTopLevelBoxes(
            bytes = rawBytes,
            startOffset = moovBox!!.offset + BOX_HEADER_BYTES,
            endOffset = moovBox.offset + moovBox.size,
        )
        assertTrue(
            "Expected mvex child box inside moov (fragmented MP4), got ${moovChildren.map { it.type }}",
            moovChildren.any { it.type == BOX_MVEX },
        )

        var completeMoofMdatPairs = 0
        for (idx in 0 until topBoxes.size - 1) {
            val current = topBoxes[idx]
            val next = topBoxes[idx + 1]
            if (current.type == BOX_MOOF &&
                next.type == BOX_MDAT &&
                current.size > BOX_HEADER_BYTES &&
                next.size > BOX_HEADER_BYTES
            ) {
                completeMoofMdatPairs += 1
            }
        }
        assertTrue(
            "Expected >= $MIN_EXPECTED_SIGKILL_FRAGMENTS complete moof+mdat fragments flushed before SIGKILL, " +
                "got $completeMoofMdatPairs in ${topBoxes.map { "${it.type}(${it.size})" }}",
            completeMoofMdatPairs >= MIN_EXPECTED_SIGKILL_FRAGMENTS,
        )
    }

    @Test
    fun normalStopFlushesFinalPartialFragmentAndIsIdempotent() {
        val videoFile = File(tempFolder.root, "normal_stop_recording.mp4")
        val muxer = FragmentedMp4RecordingMuxer(
            videoFile = videoFile,
            fragmentDurationMs = FragmentedMp4RecordingMuxer.DEFAULT_RECORDING_FRAGMENT_DURATION_MS,
        )
        muxer.setOrientationHint(ORIENTATION_0_DEGREES)
        val videoTrack = muxer.addMedia3Track(buildAvcFormat())
        muxer.start()

        // 1.5 seconds: 1st fragment flushes at t=1.0s keyframe; final 0.5s fragment flushes on stop().
        val totalFrames = (TEST_VIDEO_FPS * THREE_HALVES_NUMERATOR) / THREE_HALVES_DENOMINATOR
        for (frameIndex in 0 until totalFrames) {
            val isKeyFrame = (frameIndex % TEST_VIDEO_FPS) == 0
            val payload = if (isKeyFrame) ANNEX_B_H264_IDR else ANNEX_B_H264_P_SLICE
            val ptsUs = (frameIndex.toLong() * MICROS_PER_SECOND) / TEST_VIDEO_FPS.toLong()
            muxer.writeSampleData(
                videoTrack,
                ByteBuffer.wrap(payload),
                makeBufferInfo(size = payload.size, ptsUs = ptsUs, isKeyFrame = isKeyFrame),
            )
        }

        // Stop and release repeatedly to assert strict idempotency.
        muxer.stop()
        muxer.stop()
        muxer.release()
        muxer.release()

        val rawBytes = videoFile.readBytes()
        val topBoxes = parseTopLevelBoxes(rawBytes)
        assertEquals(BOX_FTYP, topBoxes.first().type)
        assertTrue(topBoxes.any { it.type == BOX_MOOV })
        val moofCount = topBoxes.count { it.type == BOX_MOOF }
        val mdatCount = topBoxes.count { it.type == BOX_MDAT }
        assertTrue("Expected >= 2 moof boxes after stop(), got $moofCount", moofCount >= 2)
        assertEquals("Every moof must be paired with an mdat", moofCount, mdatCount)
    }

    @Test
    fun startRecordingAndInspectVideoClipChannelContractsMatchSpec() {
        assertEquals(
            CameraExecutionLane.MEDIA_STORE_IO,
            HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.INSPECT_VIDEO_CLIP),
        )

        val meta = VideoRecordingSession.ActiveRecordingMetadata(
            videoFilePath = "/data/user/0/co.dmnk.filmic/files/roll/videos/clip_1.mp4",
            xmpSidecarPath = "/data/user/0/co.dmnk.filmic/files/roll/videos/clip_1.xmp",
            width = TEST_VIDEO_WIDTH,
            height = TEST_VIDEO_HEIGHT,
            fps = TEST_VIDEO_FPS,
            orientationDegrees = ORIENTATION_90_DEGREES,
            record10BitLog = true,
            logSource = LogSourceWire.HLG10.wire,
        )
        val startedResponse = HardwareCameraVideoAndLibraryHandler.buildStartVideoRecordingResponse(
            started = true,
            audioPermissionDenied = false,
            recordingMetadata = meta,
        )
        assertEquals(true, startedResponse[CameraKey.STARTED])
        assertEquals(false, startedResponse[CameraKey.AUDIO_PERMISSION_DENIED])
        assertEquals(meta.videoFilePath, startedResponse[CameraKey.VIDEO_FILE_PATH])
        assertEquals(meta.xmpSidecarPath, startedResponse[CameraKey.XMP_SIDECAR_PATH])
        assertEquals(TEST_VIDEO_WIDTH, startedResponse[CameraKey.WIDTH])
        assertEquals(TEST_VIDEO_HEIGHT, startedResponse[CameraKey.HEIGHT])
        assertEquals(TEST_VIDEO_FPS, startedResponse[CameraKey.FPS])
        assertEquals(ORIENTATION_90_DEGREES, startedResponse[CameraKey.ORIENTATION_DEGREES])
        assertEquals(true, startedResponse[CameraKey.IS_10_BIT_LOG])
        assertEquals(LogSourceWire.HLG10.wire, startedResponse[CameraKey.LOG_SOURCE])

        val failedResponse = HardwareCameraVideoAndLibraryHandler.buildStartVideoRecordingResponse(
            started = false,
            audioPermissionDenied = true,
            recordingMetadata = meta,
        )
        assertEquals(false, failedResponse[CameraKey.STARTED])
        assertNull(failedResponse[CameraKey.VIDEO_FILE_PATH])

        val invalidInspect = HardwareCameraVideoAndLibraryHandler.buildInspectVideoClipResponse(null)
        assertEquals(false, invalidInspect[CameraKey.VALID])
        assertFalse(invalidInspect.containsKey(CameraKey.DURATION_MS))

        val posterBytes = byteArrayOf(0x42, 0x4D, 0x01, 0x02)
        val validInspect = HardwareCameraVideoAndLibraryHandler.buildInspectVideoClipResponse(
            VideoClipMediaInspector.InspectedVideoClip(
                width = TEST_VIDEO_WIDTH,
                height = TEST_VIDEO_HEIGHT,
                fps = TEST_VIDEO_FPS,
                durationMs = SAMPLE_DURATION_MS,
                orientationDegrees = ORIENTATION_0_DEGREES,
                posterBmpBytes = posterBytes,
            ),
        )
        assertEquals(true, validInspect[CameraKey.VALID])
        assertEquals(TEST_VIDEO_WIDTH, validInspect[CameraKey.WIDTH])
        assertEquals(TEST_VIDEO_HEIGHT, validInspect[CameraKey.HEIGHT])
        assertEquals(TEST_VIDEO_FPS, validInspect[CameraKey.FPS])
        assertEquals(SAMPLE_DURATION_MS, validInspect[CameraKey.DURATION_MS])
        assertEquals(ORIENTATION_0_DEGREES, validInspect[CameraKey.ORIENTATION_DEGREES])
        assertEquals(posterBytes, validInspect[CameraKey.POSTER_BMP_BYTES])
    }

    @Test
    fun normalizeAvcInitializationDataSplitsConcatenatedAnnexBSpsPpsAndMuxesCleanly() {
        val concatenatedFourByte = ANNEX_B_H264_SPS + ANNEX_B_H264_PPS
        val splitFourByte = normalizeAvcInitializationData(
            mime = MimeTypes.VIDEO_H264,
            initData = listOf(concatenatedFourByte),
        )
        assertEquals(2, splitFourByte.size)
        assertTrue(splitFourByte[0].contentEquals(ANNEX_B_H264_SPS))
        assertTrue(splitFourByte[1].contentEquals(ANNEX_B_H264_PPS))

        val spsThreeByte = ANNEX_B_H264_SPS.copyOfRange(1, ANNEX_B_H264_SPS.size)
        val ppsThreeByte = ANNEX_B_H264_PPS.copyOfRange(1, ANNEX_B_H264_PPS.size)
        val splitThreeByte = normalizeAvcInitializationData(
            mime = MimeTypes.VIDEO_H264,
            initData = listOf(spsThreeByte + ppsThreeByte),
        )
        assertEquals(2, splitThreeByte.size)
        assertTrue(splitThreeByte[0].contentEquals(spsThreeByte))
        assertTrue(splitThreeByte[1].contentEquals(ppsThreeByte))

        // Non-AVC, already-split, and single-NAL inputs remain unchanged.
        val hevcSingle = listOf(concatenatedFourByte)
        assertEquals(hevcSingle, normalizeAvcInitializationData(MimeTypes.VIDEO_H265, hevcSingle))
        val alreadySplit = listOf(ANNEX_B_H264_SPS, ANNEX_B_H264_PPS)
        assertEquals(alreadySplit, normalizeAvcInitializationData(MimeTypes.VIDEO_H264, alreadySplit))
        val singleNal = listOf(ANNEX_B_H264_SPS)
        assertEquals(singleNal, normalizeAvcInitializationData(MimeTypes.VIDEO_H264, singleNal))

        // Feed the concatenated OEM-style single csd-0 Format straight into FragmentedMp4RecordingMuxer.
        val videoFile = File(tempFolder.root, "oem_single_csd0.mp4")
        val oemFormat = Format.Builder()
            .setSampleMimeType(MimeTypes.VIDEO_H264)
            .setWidth(TEST_VIDEO_WIDTH)
            .setHeight(TEST_VIDEO_HEIGHT)
            .setFrameRate(TEST_VIDEO_FPS.toFloat())
            .setInitializationData(listOf(concatenatedFourByte))
            .build()
        val muxer = FragmentedMp4RecordingMuxer(
            videoFile = videoFile,
            fragmentDurationMs = FragmentedMp4RecordingMuxer.DEFAULT_RECORDING_FRAGMENT_DURATION_MS,
        )
        val videoTrack = muxer.addMedia3Track(oemFormat)
        muxer.start()
        val totalFrames = (TEST_VIDEO_FPS * THREE_HALVES_NUMERATOR) / THREE_HALVES_DENOMINATOR
        for (frameIndex in 0 until totalFrames) {
            val isKeyFrame = (frameIndex % TEST_VIDEO_FPS) == 0
            val payload = if (isKeyFrame) ANNEX_B_H264_IDR else ANNEX_B_H264_P_SLICE
            val ptsUs = (frameIndex.toLong() * MICROS_PER_SECOND) / TEST_VIDEO_FPS.toLong()
            muxer.writeSampleData(
                videoTrack,
                ByteBuffer.wrap(payload),
                makeBufferInfo(size = payload.size, ptsUs = ptsUs, isKeyFrame = isKeyFrame),
            )
        }
        muxer.stop()
        muxer.release()

        val rawBytes = videoFile.readBytes()
        val topBoxes = parseTopLevelBoxes(rawBytes)
        assertEquals(BOX_FTYP, topBoxes.first().type)
        assertTrue(topBoxes.any { it.type == BOX_MOOV })
        val moofCount = topBoxes.count { it.type == BOX_MOOF }
        assertTrue("Expected >= 2 moof boxes for OEM single-csd-0 stream, got $moofCount", moofCount >= 2)
    }

    @Test
    fun emptyEndOfStreamBufferOnEmptyTrackIsSafeNoOp() {
        val videoFile = File(tempFolder.root, "empty_eos_track.mp4")
        val muxer = FragmentedMp4RecordingMuxer(
            videoFile = videoFile,
            fragmentDurationMs = FragmentedMp4RecordingMuxer.DEFAULT_RECORDING_FRAGMENT_DURATION_MS,
        )
        val videoTrack = muxer.addMedia3Track(buildAvcFormat())
        muxer.start()

        val emptyEosInfo = MediaCodec.BufferInfo().apply {
            offset = 0
            size = 0
            presentationTimeUs = 0L
            flags = MediaCodec.BUFFER_FLAG_END_OF_STREAM
        }
        muxer.writeSampleData(videoTrack, ByteBuffer.allocate(0), emptyEosInfo)
        muxer.stop()
        muxer.release()

        assertEquals(0L, videoFile.length())
    }

    companion object {
        private const val TEST_VIDEO_WIDTH = 1920
        private const val TEST_VIDEO_HEIGHT = 1080
        private const val TEST_VIDEO_FPS = 30
        private const val THREE_SECONDS = 3
        private const val THREE_HALVES_NUMERATOR = 3
        private const val THREE_HALVES_DENOMINATOR = 2
        private const val MICROS_PER_SECOND = 1_000_000L
        private const val SAMPLE_DURATION_MS = 2_400
        private const val ORIENTATION_0_DEGREES = 0
        private const val ORIENTATION_90_DEGREES = 90
        private const val SAMPLE_LAT_DEG = 47.3769f
        private const val SAMPLE_LON_DEG = 8.5417f
        private const val BOX_HEADER_BYTES = 8
        private const val EXTENDED_BOX_HEADER_BYTES = 16
        private const val BOX_TYPE_OFFSET = 4
        private const val BOX_TYPE_BYTES = 4
        private const val EXTENDED_SIZE_MARKER = 1
        private const val BOX_TO_EOF_MARKER = 0
        private const val MIN_VALID_FMP4_BYTES = 128
        private const val MIN_EXPECTED_SIGKILL_FRAGMENTS = 2
        private const val BOX_FTYP = "ftyp"
        private const val BOX_MOOV = "moov"
        private const val BOX_MVEX = "mvex"
        private const val BOX_MOOF = "moof"
        private const val BOX_MDAT = "mdat"

        // Minimal Annex-B H.264 High Profile SPS (1920x1080), PPS, IDR slice, and P-slice NALUs.
        private val ANNEX_B_H264_SPS = byteArrayOf(
            0x00, 0x00, 0x00, 0x01,
            0x67, 0x64, 0x00, 0x28, 0xAC.toByte(), 0xD9.toByte(), 0x40, 0x78,
            0x02, 0x27, 0xE5.toByte(), 0xC0.toByte(), 0x44, 0x00, 0x00, 0x03,
            0x00, 0x04, 0x00, 0x00, 0x03, 0x00, 0xF0.toByte(), 0x3C, 0x60, 0xC6.toByte(), 0x58,
        )
        private val ANNEX_B_H264_PPS = byteArrayOf(
            0x00, 0x00, 0x00, 0x01,
            0x68, 0xEB.toByte(), 0xE3.toByte(), 0xCB.toByte(), 0x22, 0xC0.toByte(),
        )
        private val ANNEX_B_H264_IDR = byteArrayOf(
            0x00, 0x00, 0x00, 0x01,
            0x65, 0x88.toByte(), 0x84.toByte(), 0x00, 0x33, 0xFF.toByte(), 0xFE.toByte(), 0xF6.toByte(),
            0xF0.toByte(), 0xFE.toByte(), 0x05, 0x36, 0x56, 0x04, 0x50, 0x96.toByte(),
        )
        private val ANNEX_B_H264_P_SLICE = byteArrayOf(
            0x00, 0x00, 0x00, 0x01,
            0x41, 0x9A.toByte(), 0x24, 0x6C, 0x41, 0xFF.toByte(), 0x00, 0x80.toByte(),
        )
    }
}
