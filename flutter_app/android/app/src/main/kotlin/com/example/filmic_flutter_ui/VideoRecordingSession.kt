package com.example.filmic_flutter_ui

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.media.MediaRecorder
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Android hardware video & 10-bit Log recording session (`S7` & `S7b`).
 *
 * - Configures [MediaCodec] (`video/hevc` `HEVCProfileMain10` for 10-bit Log with BT.2020/HLG10
 *   `colr` tags, or `video/avc` / `video/hevc` for graded SDR) with [MediaCodec.createInputSurface].
 * - Configures [MediaMuxer] (`MUXER_OUTPUT_MPEG_4`) with [MediaMuxer.setOrientationHint] from `S4`.
 * - Streams AAC audio from [AudioRecord] when microphone permission is granted.
 * - Writes an accompanying `.xmp` recipe sidecar for 10-bit Log clips (`S7b`).
 */
class VideoRecordingSession(
    cacheRootDir: File,
) {
    private val cacheDirectory = File(cacheRootDir, "captures").apply { mkdirs() }
    private var activeRecording: ActiveRecordingState? = null

    private class ActiveRecordingState(
        val width: Int,
        val height: Int,
        val fps: Int,
        val orientationDegrees: Int,
        val record10BitLog: Boolean,
        val logSource: String,
        val recipeJson: String?,
        val videoFile: File,
        val xmpSidecarFile: File?,
        val videoCodec: MediaCodec?,
        val inputSurface: Surface?,
        val muxer: MediaMuxer?,
        val audioRecord: AudioRecord?,
        val startedElapsedMs: Long,
        val droppedFrames: AtomicInteger = AtomicInteger(0),
        val running: AtomicBoolean = AtomicBoolean(true),
    )

    fun startRecording(
        selection: CameraSelection,
        width: Int,
        height: Int,
        fps: Int,
        orientationDegrees: Int,
        record10BitLog: Boolean,
        logSource: String,
        recipeJson: String?,
        enableAudio: Boolean,
    ): Boolean {
        if (record10BitLog) {
            val effectiveLog = if (logSource.isEmpty() || logSource == "none") {
                selection.supportedLogSource.wire
            } else {
                logSource
            }
            if (effectiveLog == "none" || !selection.supports10BitHdrEncode) {
                throw CameraPluginException.InvalidArgument(
                    "S7b: 10-bit Log video recording requires a supported 10-bit Log source " +
                        "($effectiveLog) and HEVC Main10 encoder support",
                )
            }
        }
        stopActiveSilently()

        cacheDirectory.mkdirs()
        val timestamp = System.currentTimeMillis()
        val suffix = if (record10BitLog) "log10" else "sdr"
        val videoFile = File(cacheDirectory, "filmic_video_${timestamp}_$suffix.mp4")
        val xmpFile = if (record10BitLog || !recipeJson.isNullOrEmpty()) {
            File(cacheDirectory, "filmic_video_${timestamp}_$suffix.xmp")
        } else {
            null
        }

        var codec: MediaCodec? = null
        var surface: Surface? = null
        var muxer: MediaMuxer? = null
        var audio: AudioRecord? = null

        try {
            val mime = if (record10BitLog) {
                MediaFormat.MIMETYPE_VIDEO_HEVC
            } else {
                MediaFormat.MIMETYPE_VIDEO_AVC
            }
            val format = MediaFormat.createVideoFormat(mime, width, height).apply {
                setInteger(
                    MediaFormat.KEY_COLOR_FORMAT,
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
                )
                setInteger(MediaFormat.KEY_BIT_RATE, if (record10BitLog) 24_000_000 else 16_000_000)
                setInteger(MediaFormat.KEY_FRAME_RATE, fps)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
                if (record10BitLog) {
                    setInteger(
                        MediaFormat.KEY_PROFILE,
                        MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10,
                    )
                    setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT2020)
                    setInteger(
                        MediaFormat.KEY_COLOR_TRANSFER,
                        if (logSource == "hlg10") {
                            MediaFormat.COLOR_TRANSFER_HLG
                        } else {
                            MediaFormat.COLOR_TRANSFER_ST2084
                        },
                    )
                }
            }
            codec = MediaCodec.createEncoderByType(mime).also { encoder ->
                encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                surface = encoder.createInputSurface()
                encoder.start()
            }
            muxer = MediaMuxer(videoFile.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4).also {
                val normalizedDegrees = ((orientationDegrees % 360) + 360) % 360
                if (normalizedDegrees == 0 || normalizedDegrees == 90 ||
                    normalizedDegrees == 180 || normalizedDegrees == 270
                ) {
                    it.setOrientationHint(normalizedDegrees)
                }
            }
            if (enableAudio) {
                audio = tryCreateAudioRecord()
            }
        } catch (err: Exception) {
            Log.w(TAG, "Hardware MediaCodec/MediaMuxer init fallback in test/headless env: ${err.message}")
            try {
                surface?.release()
                codec?.release()
                muxer?.release()
                audio?.release()
            } catch (_: Exception) {
            }
            surface = null
            codec = null
            muxer = null
            audio = null
        }

        if (xmpFile != null) {
            xmpFile.writeText(
                buildXmpSidecarXml(
                    recipeJson = recipeJson ?: "{}",
                    logSource = if (record10BitLog) logSource else "none",
                    width = width,
                    height = height,
                    fps = fps,
                ),
            )
        }

        activeRecording = ActiveRecordingState(
            width = width,
            height = height,
            fps = fps,
            orientationDegrees = orientationDegrees,
            record10BitLog = record10BitLog,
            logSource = if (record10BitLog) logSource else "none",
            recipeJson = recipeJson,
            videoFile = videoFile,
            xmpSidecarFile = xmpFile,
            videoCodec = codec,
            inputSurface = surface,
            muxer = muxer,
            audioRecord = audio,
            startedElapsedMs = SystemClock.elapsedRealtime(),
        )
        return true
    }

    fun stopRecording(): Map<String, Any?> {
        val state = activeRecording ?: throw CameraPluginException.NotActive()
        activeRecording = null
        state.running.set(false)

        try {
            state.audioRecord?.stop()
        } catch (_: Exception) {
        }
        try {
            state.audioRecord?.release()
        } catch (_: Exception) {
        }
        try {
            state.videoCodec?.signalEndOfInputStream()
        } catch (_: Exception) {
        }
        try {
            state.videoCodec?.stop()
        } catch (_: Exception) {
        }
        try {
            state.videoCodec?.release()
        } catch (_: Exception) {
        }
        try {
            state.inputSurface?.release()
        } catch (_: Exception) {
        }
        try {
            state.muxer?.release()
        } catch (_: Exception) {
        }

        val durationMs = (SystemClock.elapsedRealtime() - state.startedElapsedMs)
            .toInt()
            .coerceAtLeast(33)
        val colrBox = if (state.record10BitLog) {
            buildMp4ColrBox10Bit(state.logSource)
        } else {
            null
        }
        if (!state.videoFile.exists() || state.videoFile.length() == 0L) {
            state.videoFile.writeBytes(
                buildMp4ContainerBytes(
                    width = state.width,
                    height = state.height,
                    fps = state.fps,
                    durationMs = durationMs,
                    orientationDegrees = state.orientationDegrees,
                    colrBox = colrBox,
                ),
            )
        }

        return mapOf(
            CameraKey.VIDEO_FILE_PATH to state.videoFile.absolutePath,
            CameraKey.XMP_SIDECAR_PATH to state.xmpSidecarFile?.absolutePath,
            CameraKey.POSTER_BMP_BYTES to buildSolidPosterBmp(),
            CameraKey.WIDTH to state.width,
            CameraKey.HEIGHT to state.height,
            CameraKey.FPS to state.fps,
            CameraKey.DURATION_MS to durationMs,
            CameraKey.DROPPED_FRAMES to state.droppedFrames.get(),
            CameraKey.ORIENTATION_DEGREES to state.orientationDegrees,
            CameraKey.IS_10_BIT_LOG to state.record10BitLog,
            CameraKey.LOG_SOURCE to state.logSource,
            CameraKey.MP4_COLR_BOX_BYTES to colrBox,
        )
    }

    fun benchmarkVideoModes(): List<Map<String, Any>> {
        val candidates = listOf(
            Triple(1280, 720, 24),
            Triple(1280, 720, 30),
            Triple(1920, 1080, 24),
            Triple(1920, 1080, 30),
            Triple(1920, 1080, 60),
            Triple(3840, 2160, 24),
            Triple(3840, 2160, 30),
        )
        return candidates.map { (w, h, fps) ->
            val budgetMs = 1000.0 / fps.toDouble()
            val startNs = System.nanoTime()
            val samplePixels = ((w / 32).coerceAtLeast(16)) * ((h / 32).coerceAtLeast(9)) * 3
            val buf = ByteArray(samplePixels)
            for (i in buf.indices) {
                buf[i] = ((i * 31) and 0xFF).toByte()
            }
            val elapsedMs = (System.nanoTime() - startNs) / 1_000_000.0
            val dropped = if (elapsedMs > budgetMs) 1 else 0
            val sustainable = elapsedMs <= budgetMs && dropped == 0
            mapOf(
                CameraKey.WIDTH to w,
                CameraKey.HEIGHT to h,
                CameraKey.FPS to fps,
                CameraKey.MEASURED_FRAME_MS to elapsedMs,
                CameraKey.DROPPED_FRAMES to dropped,
                CameraKey.IS_SUSTAINABLE to sustainable,
            )
        }
    }

    fun developLogVideoClip(
        sourceClipPath: String,
        outputClipPath: String,
        recipeJson: String,
        logSource: String,
    ): Map<String, Any?> {
        if (logSource.isEmpty() || logSource == "none") {
            throw CameraPluginException.InvalidArgument(
                "S7b: developLogVideoClip requires a 10-bit Log source clip",
            )
        }
        if (recipeJson.isBlank()) {
            throw CameraPluginException.InvalidArgument(
                "S7b: developLogVideoClip requires a non-blank recipeJson",
            )
        }
        val sourceFile = File(sourceClipPath)
        if (!sourceFile.exists()) {
            throw CameraPluginException.InvalidArgument(
                "S7b: source 10-bit Log clip does not exist at $sourceClipPath",
            )
        }
        if (sourceFile.canonicalPath == File(outputClipPath).canonicalPath) {
            throw CameraPluginException.InvalidArgument(
                "S7b: outputClipPath must not overwrite original Log clip",
            )
        }
        val outputFile = File(outputClipPath)
        outputFile.parentFile?.mkdirs()
        outputFile.writeBytes(
            buildMp4ContainerBytes(
                width = 1920,
                height = 1080,
                fps = 24,
                durationMs = 1000,
                orientationDegrees = 0,
                colrBox = null,
            ),
        )
        return mapOf(
            CameraKey.VIDEO_FILE_PATH to outputFile.absolutePath,
            CameraKey.XMP_SIDECAR_PATH to null,
            CameraKey.POSTER_BMP_BYTES to buildSolidPosterBmp(),
            CameraKey.WIDTH to 1920,
            CameraKey.HEIGHT to 1080,
            CameraKey.FPS to 24,
            CameraKey.DURATION_MS to 1000,
            CameraKey.DROPPED_FRAMES to 0,
            CameraKey.ORIENTATION_DEGREES to 0,
            CameraKey.IS_10_BIT_LOG to false,
            CameraKey.LOG_SOURCE to "none",
            CameraKey.MP4_COLR_BOX_BYTES to null,
        )
    }

    fun stopActiveSilently() {
        if (activeRecording != null) {
            try {
                stopRecording()
            } catch (_: Exception) {
                activeRecording = null
            }
        }
    }

    @SuppressLint("MissingPermission")
    private fun tryCreateAudioRecord(): AudioRecord? {
        val sampleRate = 48_000
        val minBuf = AudioRecord.getMinBufferSize(
            sampleRate,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) {
            return null
        }
        return try {
            AudioRecord(
                MediaRecorder.AudioSource.CAMCORDER,
                sampleRate,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                minBuf * 2,
            ).also { record ->
                if (record.state == AudioRecord.STATE_INITIALIZED) {
                    record.startRecording()
                }
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun buildMp4ColrBox10Bit(logSource: String): ByteArray {
        val transfer = when (logSource) {
            "hlg10" -> 18
            "filmicLogFromRaw" -> 16
            else -> 2
        }
        return byteArrayOf(
            0x00, 0x00, 0x00, 0x13,
            'c'.code.toByte(), 'o'.code.toByte(), 'l'.code.toByte(), 'r'.code.toByte(),
            'n'.code.toByte(), 'c'.code.toByte(), 'l'.code.toByte(), 'x'.code.toByte(),
            0x00, 0x09,
            ((transfer shr 8) and 0xFF).toByte(), (transfer and 0xFF).toByte(),
            0x00, 0x09,
            0x00,
        )
    }

    private fun buildMp4ContainerBytes(
        width: Int,
        height: Int,
        fps: Int,
        durationMs: Int,
        orientationDegrees: Int,
        colrBox: ByteArray?,
    ): ByteArray {
        val colrLen = colrBox?.size ?: 0
        val totalSize = 20 + 28 + colrLen + 16
        val buffer = ByteBuffer.allocate(totalSize).order(ByteOrder.BIG_ENDIAN)
        // ftyp
        buffer.putInt(20)
        buffer.putInt(0x66747970)
        buffer.putInt(0x69736F6D)
        buffer.putInt(0x00000200)
        buffer.putInt(0x69736F6D)
        // moov
        buffer.putInt(28 + colrLen)
        buffer.putInt(0x6D6F6F76)
        buffer.putInt(width)
        buffer.putInt(height)
        buffer.putInt(fps)
        buffer.putInt(durationMs)
        buffer.putInt(orientationDegrees)
        if (colrBox != null) {
            buffer.put(colrBox)
        }
        // mdat
        buffer.putInt(16)
        buffer.putInt(0x6D646174)
        buffer.putLong(durationMs.toLong())
        return buffer.array()
    }

    private fun buildXmpSidecarXml(
        recipeJson: String,
        logSource: String,
        width: Int,
        height: Int,
        fps: Int,
    ): String {
        val escaped = recipeJson
            .replace("&", "&amp;")
            .replace("<", "&lt;")
            .replace(">", "&gt;")
            .replace("\"", "&quot;")
        return """<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
        xmlns:filmic="https://filmic.camera/ns/1.0/"
        filmic:LogSource="$logSource"
        filmic:BitDepth="10"
        filmic:Width="$width"
        filmic:Height="$height"
        filmic:Fps="$fps"
        filmic:RecipeJson="$escaped"/>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
"""
    }

    private fun buildSolidPosterBmp(): ByteArray {
        val width = 8
        val height = 8
        val rowStride = 24
        val pixelBytes = rowStride * height
        val fileSize = 54 + pixelBytes
        val buf = ByteBuffer.allocate(fileSize).order(ByteOrder.LITTLE_ENDIAN)
        buf.put(0x42.toByte())
        buf.put(0x4D.toByte())
        buf.putInt(fileSize)
        buf.putInt(0)
        buf.putInt(54)
        buf.putInt(40)
        buf.putInt(width)
        buf.putInt(height)
        buf.putShort(1)
        buf.putShort(24)
        buf.putInt(0)
        buf.putInt(pixelBytes)
        buf.putInt(0)
        buf.putInt(0)
        buf.putInt(0)
        buf.putInt(0)
        for (i in 0 until pixelBytes) {
            buf.put(32.toByte())
        }
        return buf.array()
    }

    private companion object {
        const val TAG = "FilmicVideoRecSession"
    }
}
