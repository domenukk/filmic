package co.dmnk.filmic

import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.os.Build
import android.util.Log
import android.view.Surface
import java.io.File

/**
 * Hardware [MediaCodec] + [MediaMuxer] configuration, bitrate selection, artifact naming,
 * poster recovery, and deterministic resource teardown for [VideoRecordingSession].
 */
internal object VideoEncoderConfigurator {
    private const val TAG = "FilmicVideoRecSession"
    private const val MIN_ENCODE_DIM = 64
    private const val MAX_ENCODE_LONG_SIDE = 3840
    private const val MAX_ENCODE_SHORT_SIDE = 2160
    private const val BITS_PER_PIXEL_LOG = 0.25
    private const val BITS_PER_PIXEL_SDR_HEVC = 0.115
    private const val BITS_PER_PIXEL_SDR_AVC = 0.16
    private const val DEVELOPED_SDR_I_FRAME_INTERVAL_SECONDS = 2
    private const val LIVE_RECORDING_I_FRAME_INTERVAL_SECONDS = 1
    private const val SUFFIX_LOG10 = "log10"
    private const val SUFFIX_SDR = "sdr"
    private const val KEY_MAX_B_FRAMES_STR = "max-bframes"
    private const val MIN_LOG_BITRATE_BPS = 12_000_000
    private const val MAX_LOG_BITRATE_BPS = 60_000_000
    private const val MIN_SDR_HEVC_BITRATE_BPS = 5_500_000
    private const val MAX_SDR_HEVC_BITRATE_BPS = 28_000_000
    private const val MIN_SDR_AVC_BITRATE_BPS = 7_500_000
    private const val MAX_SDR_AVC_BITRATE_BPS = 38_000_000

    fun calculateDimensionBounds(
        width: Int,
        height: Int,
        record10BitLog: Boolean,
    ): Pair<Int, Int> {
        val size = VideoFrameGeometry.fitEncodeDimensions(
            width = width,
            height = height,
            maxLongSide = MAX_ENCODE_LONG_SIDE,
            maxShortSide = MAX_ENCODE_SHORT_SIDE,
            minDimension = MIN_ENCODE_DIM,
        )
        return size.width to size.height
    }

    fun createVideoArtifactFiles(
        directory: File,
        timestamp: Long,
        isTrue10BitLog: Boolean,
        recipeJson: String?,
    ): Pair<File, File?> {
        val suffix = if (isTrue10BitLog) SUFFIX_LOG10 else SUFFIX_SDR
        val videoFile = File(directory, "filmic_video_${timestamp}_$suffix.mp4")
        val xmpFile = if (isTrue10BitLog || !recipeJson.isNullOrEmpty()) {
            File(directory, "filmic_video_${timestamp}_$suffix.xmp")
        } else {
            null
        }
        return videoFile to xmpFile
    }

    fun calculateTargetBitrate(
        encodeWidth: Int,
        encodeHeight: Int,
        fps: Int,
        isTrue10BitLog: Boolean,
        useHevcSdr: Boolean = false,
    ): Int {
        val pixelCount = encodeWidth.toLong() * encodeHeight.toLong()
        val safeFps = fps.coerceAtLeast(1)
        val bitsPerPixel = when {
            isTrue10BitLog -> BITS_PER_PIXEL_LOG
            useHevcSdr -> BITS_PER_PIXEL_SDR_HEVC
            else -> BITS_PER_PIXEL_SDR_AVC
        }
        val calculated = (pixelCount * safeFps * bitsPerPixel).toLong()
        return when {
            isTrue10BitLog ->
                calculated.coerceIn(MIN_LOG_BITRATE_BPS.toLong(), MAX_LOG_BITRATE_BPS.toLong()).toInt()
            useHevcSdr ->
                calculated.coerceIn(MIN_SDR_HEVC_BITRATE_BPS.toLong(), MAX_SDR_HEVC_BITRATE_BPS.toLong()).toInt()
            else ->
                calculated.coerceIn(MIN_SDR_AVC_BITRATE_BPS.toLong(), MAX_SDR_AVC_BITRATE_BPS.toLong()).toInt()
        }
    }

    /**
     * Builds an honest 8-bit BT.709 `MediaFormat` for CPU-staged recording and offline clip
     * development (prefers VBR HEVC Main on hardware-capable API 29+ devices for ~37% smaller
     * files with sharper film grain, falling back to VBR H.264 High Profile).
     */
    fun createCpuVideoFormat(
        mime: String,
        encodeWidth: Int,
        encodeHeight: Int,
        fps: Int,
        logSource: String = LogSourceWire.NONE.wire,
        iFrameIntervalSeconds: Int = DEVELOPED_SDR_I_FRAME_INTERVAL_SECONDS,
    ): MediaFormat = MediaFormat.createVideoFormat(mime, encodeWidth, encodeHeight).apply {
        val safeFps = fps.coerceAtLeast(1)
        val isHevc = mime.equals(MediaFormat.MIMETYPE_VIDEO_HEVC, ignoreCase = true)
        setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
        setInteger(
            MediaFormat.KEY_BIT_RATE,
            calculateTargetBitrate(
                encodeWidth = encodeWidth,
                encodeHeight = encodeHeight,
                fps = safeFps,
                isTrue10BitLog = false,
                useHevcSdr = isHevc,
            ),
        )
        setInteger(MediaFormat.KEY_BITRATE_MODE, MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR)
        setInteger(MediaFormat.KEY_FRAME_RATE, safeFps)
        setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, iFrameIntervalSeconds.coerceAtLeast(1))
        if (isHevc) {
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.HEVCProfileMain)
        } else {
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileHigh)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            runCatching { setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0) }
                .onFailure { err -> Log.w(TAG, "KEY_MAX_B_FRAMES not supported: ${err.message}", err) }
        } else {
            setInteger(KEY_MAX_B_FRAMES_STR, 0)
        }
        val colorMeta = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = false,
            logSource = logSource,
            isHardwareSurface = false,
        )
        setInteger(MediaFormat.KEY_COLOR_STANDARD, colorMeta.colorStandard)
        setInteger(MediaFormat.KEY_COLOR_TRANSFER, colorMeta.colorTransfer)
        setInteger(MediaFormat.KEY_COLOR_RANGE, colorMeta.colorRange)
    }

    fun createMediaMuxer(videoFile: File, orientationDegrees: Int): MediaMuxer =
        MediaMuxer(videoFile.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4).also {
            it.setOrientationHint(VideoFrameGeometry.snapToQuarterTurn(orientationDegrees))
        }

    fun createRecordingMuxer(
        videoFile: File,
        orientationDegrees: Int,
        muxerKind: RecordingMuxerKind = RecordingMuxerKind.FRAGMENTED_MP4,
    ): VideoRecordingMuxer = when (muxerKind) {
        RecordingMuxerKind.FRAGMENTED_MP4 ->
            FragmentedMp4RecordingMuxer(videoFile).also {
                it.setOrientationHint(orientationDegrees)
            }
        RecordingMuxerKind.STANDARD_MP4 ->
            PlatformMediaMuxerAdapter(createMediaMuxer(videoFile, orientationDegrees))
    }

    private fun createCpuEncoder(mime: String, format: MediaFormat, codecName: String? = null): MediaCodec {
        val codec = if (codecName != null) {
            MediaCodec.createByCodecName(codecName)
        } else {
            MediaCodec.createEncoderByType(mime)
        }
        try {
            val caps = codec.codecInfo.getCapabilitiesForType(mime)
            val videoCaps = caps.videoCapabilities
            if (videoCaps != null && format.containsKey(MediaFormat.KEY_BIT_RATE)) {
                val requestedBitrate = format.getInteger(MediaFormat.KEY_BIT_RATE)
                val clampedBitrate = videoCaps.bitrateRange.clamp(requestedBitrate)
                if (clampedBitrate != requestedBitrate) {
                    format.setInteger(MediaFormat.KEY_BIT_RATE, clampedBitrate)
                }
            }
            if (format.containsKey(MediaFormat.KEY_PROFILE)) {
                val requestedProfile = format.getInteger(MediaFormat.KEY_PROFILE)
                val matchingLevel = caps.profileLevels
                    .filter { it.profile == requestedProfile }
                    .maxByOrNull { it.level }
                if (matchingLevel != null) {
                    format.setInteger(MediaFormat.KEY_LEVEL, matchingLevel.level)
                } else {
                    format.removeKey(MediaFormat.KEY_PROFILE)
                }
            }
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            return codec
        } catch (err: Exception) {
            Log.e(TAG, "Failed configuring encoder for $mime: ${err.message}", err)
            runCatching { codec.release() }
                .onFailure { cleanupErr ->
                    Log.w(TAG, "Failed releasing unconfigured codec: ${cleanupErr.message}", cleanupErr)
                }
            throw err
        }
    }

    private fun openPreferredCpuEncoder(
        encodeWidth: Int,
        encodeHeight: Int,
        fps: Int,
        logSource: String,
        iFrameIntervalSeconds: Int,
    ): MediaCodec {
        val hevcEncoderName = VideoArtifactBuilder.findHardware8BitHevcEncoderName(encodeWidth, encodeHeight, fps)
        if (hevcEncoderName != null) {
            val hevcFormat = createCpuVideoFormat(
                mime = MediaFormat.MIMETYPE_VIDEO_HEVC,
                encodeWidth = encodeWidth,
                encodeHeight = encodeHeight,
                fps = fps,
                logSource = logSource,
                iFrameIntervalSeconds = iFrameIntervalSeconds,
            )
            try {
                return createCpuEncoder(MediaFormat.MIMETYPE_VIDEO_HEVC, hevcFormat, hevcEncoderName)
            } catch (err: Exception) {
                Log.w(
                    TAG,
                    "Hardware HEVC 8-bit encoder unavailable for ${encodeWidth}x${encodeHeight}@$fps; " +
                        "falling back to H.264 High Profile: ${err.message}",
                )
            }
        }
        val avcFormat = createCpuVideoFormat(
            mime = MediaFormat.MIMETYPE_VIDEO_AVC,
            encodeWidth = encodeWidth,
            encodeHeight = encodeHeight,
            fps = fps,
            logSource = logSource,
            iFrameIntervalSeconds = iFrameIntervalSeconds,
        )
        return createCpuEncoder(MediaFormat.MIMETYPE_VIDEO_AVC, avcFormat)
    }

    fun initCpuHardwareEncoder(
        encodeWidth: Int,
        encodeHeight: Int,
        fps: Int,
        orientationDegrees: Int,
        videoFile: File,
        enableAudio: Boolean,
        logSource: String = LogSourceWire.NONE.wire,
        unprocessedAudio: Boolean = false,
        muxerKind: RecordingMuxerKind = RecordingMuxerKind.FRAGMENTED_MP4,
    ): VideoRecordingSession.HardwareEncoderSetup {
        var codec: MediaCodec? = null
        var muxer: VideoRecordingMuxer? = null
        var audio: AudioRecord? = null
        var audioCodec: MediaCodec? = null
        var audioTrackFormat: MediaFormat? = null
        val iFrameIntervalSeconds = when (muxerKind) {
            RecordingMuxerKind.FRAGMENTED_MP4 -> LIVE_RECORDING_I_FRAME_INTERVAL_SECONDS
            RecordingMuxerKind.STANDARD_MP4 -> DEVELOPED_SDR_I_FRAME_INTERVAL_SECONDS
        }
        try {
            codec = openPreferredCpuEncoder(
                encodeWidth = encodeWidth,
                encodeHeight = encodeHeight,
                fps = fps,
                logSource = logSource,
                iFrameIntervalSeconds = iFrameIntervalSeconds,
            )
            muxer = createRecordingMuxer(videoFile, orientationDegrees, muxerKind)
            if (enableAudio) {
                val audioPipe = VideoRecordingAudio.tryCreateAudioPipeline(
                    unprocessedAudio = unprocessedAudio,
                )
                audio = audioPipe?.first
                audioCodec = audioPipe?.second
                audioTrackFormat = audioPipe?.third
            }
        } catch (err: Exception) {
            Log.e(TAG, "Failed initializing hardware video encoder: ${err.message}", err)
            releaseEncoderAndAudioHandles(
                audio = audio,
                audioCodec = audioCodec,
                videoCodec = codec,
                inputSurface = null,
                muxer = muxer,
                suffix = " on abort",
            )
            throw CameraPluginException.CaptureFailed(
                "Failed to initialize hardware video encoder: ${err.message}",
                err,
            )
        }
        return VideoRecordingSession.HardwareEncoderSetup(codec, null, muxer, audio, audioCodec, audioTrackFormat)
    }

    fun releaseEncoderAndAudioHandles(
        audio: AudioRecord?,
        audioCodec: MediaCodec?,
        videoCodec: MediaCodec?,
        inputSurface: Surface?,
        muxer: VideoRecordingMuxer?,
        stopMuxer: Boolean = false,
        suffix: String = "",
    ) {
        runCatching { audio?.stop() }.onFailure { Log.d(TAG, "AudioRecord stop ignored$suffix: ${it.message}") }
        runCatching { audio?.release() }.onFailure { Log.d(TAG, "AudioRecord release ignored$suffix: ${it.message}") }
        runCatching { audioCodec?.stop() }.onFailure { Log.d(TAG, "AudioCodec stop ignored$suffix: ${it.message}") }
        runCatching { audioCodec?.release() }.onFailure { Log.d(TAG, "AudioCodec release ignored$suffix: ${it.message}") }
        runCatching { videoCodec?.stop() }.onFailure { Log.d(TAG, "VideoCodec stop ignored$suffix: ${it.message}") }
        runCatching { videoCodec?.release() }.onFailure { Log.d(TAG, "VideoCodec release ignored$suffix: ${it.message}") }
        runCatching { inputSurface?.release() }.onFailure { Log.d(TAG, "InputSurface release ignored$suffix: ${it.message}") }
        if (stopMuxer) {
            runCatching { muxer?.stop() }.onFailure { Log.w(TAG, "VideoRecordingMuxer stop failed$suffix: ${it.message}", it) }
        }
        runCatching { muxer?.release() }.onFailure { Log.d(TAG, "VideoRecordingMuxer release ignored$suffix: ${it.message}") }
    }

    fun resolveRecordedPosterBmp(state: VideoRecordingSession.ActiveRecordingState): ByteArray {
        VideoArtifactBuilder.extractPosterBmpFromClip(state.videoFile)?.let { return it }
        if (state.inputSurface == null) {
            val scratchPoster = FilmicNativePreviewBridge.encodeScratchPosterBmp()
            if (scratchPoster != null && scratchPoster.isNotEmpty()) {
                return scratchPoster
            }
        }
        Log.w(TAG, "No decodable poster frame for ${state.videoFile.name}; Dart keeps its live poster")
        return ByteArray(0)
    }
}
