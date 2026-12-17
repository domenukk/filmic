package co.dmnk.filmic

/**
 * Monotonic presentation clock for live recording (`S7`).
 *
 * Frames are stamped with their capture time in the `SystemClock.elapsedRealtimeNanos` base,
 * relative to the recording start, never with the time the encode worker happened to run. The
 * capture time is the sensor's `Image.timestamp` when the camera reports
 * `SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME` (evenly spaced, and in the same base for every camera),
 * otherwise the frame's arrival time on the camera thread. Either way PTS stay continuous across
 * a front/back camera switch: frames simply resume after the reconfiguration gap and the clip
 * keeps its real-time duration.
 *
 * The first frame is anchored at `0` so a slow first frame after `startRecording` never shortens
 * the clip (the first frame is held instead of the track starting late).
 */
class VideoPresentationClock(private val originNanos: Long) {
    private var lastPtsUs: Long = NO_PTS

    /** Strictly increasing PTS (µs) for a frame that arrived at [captureNanos]. */
    @Synchronized
    fun ptsUsFor(captureNanos: Long): Long {
        val elapsedUs = (captureNanos - originNanos).coerceAtLeast(0L) / NANOS_PER_MICRO
        val pts = when {
            lastPtsUs == NO_PTS -> FIRST_FRAME_PTS_US
            elapsedUs <= lastPtsUs -> lastPtsUs + MIN_PTS_STEP_US
            else -> elapsedUs
        }
        lastPtsUs = pts
        return pts
    }

    /** PTS of the newest stamped frame, or [NO_PTS] before the first frame. */
    @Synchronized
    fun lastPtsUs(): Long = lastPtsUs

    companion object {
        const val NO_PTS = -1L
        const val FIRST_FRAME_PTS_US = 0L
        const val MIN_PTS_STEP_US = 1L
        const val NANOS_PER_MICRO = 1_000L
    }
}

/**
 * Presentation timestamps (µs, display order, rebased to `0`) of every video frame of a source
 * clip, used by the developer so graded clips keep the source timing (including the hold
 * across a camera-switch gap) instead of a uniform re-timing.
 */
class ClipFrameTimeline private constructor(private val ptsUs: LongArray, private val fallbackStepUs: Long) {
    val frameCount: Int get() = ptsUs.size

    /** PTS of display-order frame [index]; extrapolates past the last known sample. */
    fun ptsUsFor(index: Int): Long {
        if (ptsUs.isEmpty()) {
            return index.coerceAtLeast(0).toLong() * fallbackStepUs
        }
        if (index < ptsUs.size) {
            return ptsUs[index.coerceAtLeast(0)]
        }
        return ptsUs.last() + (index - ptsUs.lastIndex).toLong() * fallbackStepUs
    }

    companion object {
        private const val MICROS_PER_SECOND = 1_000_000L

        /**
         * Builds the timeline from raw `MediaExtractor` sample times (decode order, may contain
         * negative or duplicate values); [fps] drives extrapolation and the empty fallback.
         */
        fun fromSampleTimes(sampleTimesUs: LongArray, fps: Int): ClipFrameTimeline {
            FilmicNativePreviewBridge.requireNativeAvailable()
            val stepUs = MICROS_PER_SECOND / fps.coerceAtLeast(1)
            val rebased = FilmicNativePreviewBridge.rebaseDisplaySampleTimesUsNative(sampleTimesUs)
            return ClipFrameTimeline(rebased, stepUs)
        }
    }
}

/**
 * Validity check for poster thumbnails delegated to Rust `yuv_log::is_rgb8_frame_effectively_black`.
 */
object PosterFrameCheck {
    /** Every sampled channel at or below this 8-bit value counts as black. */
    const val BLACK_CHANNEL_THRESHOLD = 12
    /** Samples per axis on the inspection grid. */
    const val SAMPLE_GRID_SIZE = 16

    /** `true` when [rgb] (`width × height` packed RGB8) is missing or effectively solid black. */
    fun isEffectivelyBlack(rgb: ByteArray?, width: Int, height: Int): Boolean {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.isRgb8FrameEffectivelyBlackNative(rgb, width, height)
    }
}

/**
 * Builders for the video result maps returned to Dart. Must match `decodeRecordedVideoClip` and
 * `decodeDevelopedVideoClip` in `flutter_app/lib/src/services/hardware_camera_channel.dart`.
 */
object VideoChannelMaps {
    /** `stopVideoRecording` result (`S7`, `S7b`). Width/height are the upright pixel size. */
    fun recordedClip(
        videoFilePath: String,
        xmpSidecarPath: String?,
        posterBmpBytes: ByteArray,
        size: EncodeSize,
        fps: Int,
        durationMs: Int,
        droppedFrames: Int,
        is10BitLog: Boolean,
        logSource: String,
        mp4ColrBoxBytes: ByteArray?,
        frameCount: Int? = null,
    ): Map<String, Any?> = buildMap {
        put(CameraKey.VIDEO_FILE_PATH, videoFilePath)
        put(CameraKey.XMP_SIDECAR_PATH, xmpSidecarPath)
        put(CameraKey.POSTER_BMP_BYTES, posterBmpBytes)
        put(CameraKey.WIDTH, size.width)
        put(CameraKey.HEIGHT, size.height)
        put(CameraKey.FPS, fps)
        put(CameraKey.DURATION_MS, durationMs)
        put(CameraKey.DROPPED_FRAMES, droppedFrames)
        if (frameCount != null) {
            put(CameraKey.FRAME_COUNT, frameCount.coerceAtLeast(0))
        }
        put(CameraKey.ORIENTATION_DEGREES, VideoFrameGeometry.UPRIGHT_ROTATION_HINT_DEGREES)
        put(CameraKey.IS_10_BIT_LOG, is10BitLog)
        put(CameraKey.LOG_SOURCE, logSource)
        put(CameraKey.MP4_COLR_BOX_BYTES, mp4ColrBoxBytes)
    }

    /** `developVideoClip` result (`S7`, `S7b`). An empty poster is omitted so Dart keeps its own. */
    fun developedClip(
        videoFilePath: String,
        posterBmpBytes: ByteArray?,
        developedFrames: Int,
        developElapsedMs: Int,
    ): Map<String, Any?> = mapOf(
        CameraKey.VIDEO_FILE_PATH to videoFilePath,
        CameraKey.POSTER_BMP_BYTES to posterBmpBytes?.takeIf { it.isNotEmpty() },
        CameraKey.DEVELOPED_FRAMES to developedFrames.coerceAtLeast(0),
        CameraKey.DEVELOP_ELAPSED_MS to developElapsedMs.coerceAtLeast(0),
    )
}
