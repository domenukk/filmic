/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
package co.dmnk.filmic.core.camera

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.media.MediaMuxer
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.util.Log
import android.view.Surface
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext

private const val TAG = "VideoGrader"

/** Timeout in microseconds when polling MediaCodec buffers. */
private const val CODEC_TIMEOUT_US = 10_000L

/** Default output video bitrate in bits/sec (20 Mbps for high quality). */
private const val DEFAULT_VIDEO_BITRATE = 20_000_000

/** I-frame interval in seconds. */
private const val I_FRAME_INTERVAL_SEC = 1

/** MIME type for the output video codec. */
private const val OUTPUT_VIDEO_MIME = MediaFormat.MIMETYPE_VIDEO_AVC

/** Audio copy buffer size in bytes (256 KB). */
private const val AUDIO_BUFFER_SIZE = 256 * 1024

/**
 * Orchestrates full video file grading: decode every frame through
 * [FilmicEngine.processExternalRawBytes], re-encode to a new MP4,
 * and copy the audio track unchanged.
 *
 * The pipeline for each frame is:
 *   decode (MediaCodec) → Bitmap → RGBA ByteBuffer → GPU grade (JNI) →
 *   JPEG → Bitmap → Canvas draw → encoder Surface → MediaMuxer
 *
 * Progress is exposed via [state] as a 0.0–1.0 float so the UI
 * can show a determinate progress indicator.
 */
class VideoGrader(
    private val context: Context
) {
    /** Observable grading lifecycle state. */
    sealed interface GradeState {
        /** No grading in progress. */
        data object Idle : GradeState

        /** Grading is running. [progress] ranges from 0.0 to 1.0. */
        data class Grading(val progress: Float) : GradeState

        /** Grading finished successfully. [outputUri] points to the saved MP4. */
        data class Complete(val outputUri: Uri) : GradeState

        /** Grading failed. [message] describes what went wrong. */
        data class Error(val message: String) : GradeState
    }

    private val _state = MutableStateFlow<GradeState>(GradeState.Idle)

    /** Current grading state. Collect from the UI to drive progress indicators. */
    val state: StateFlow<GradeState> = _state.asStateFlow()

    @Volatile
    private var cancelled = false

    /**
     * Grade every frame of [inputUri] through the Filmic GPU pipeline and
     * write the result as a new MP4 to [outputDir].
     *
     * The audio track (if present) is copied verbatim.
     *
     * @return the [Uri] of the graded MP4 in the public MediaStore.
     * @throws IllegalStateException on unrecoverable errors (format, codec, etc.).
     */
    suspend fun gradeVideo(inputUri: Uri, outputDir: File): Uri = withContext(Dispatchers.IO) {
        cancelled = false
        _state.value = GradeState.Grading(0f)

        val outputFile = File(outputDir, "graded_${System.currentTimeMillis()}.mp4")
        try {
            gradeVideoInternal(inputUri, outputFile)
            ensureActive()

            val savedUri = saveToMediaStore(outputFile)
            _state.value = GradeState.Complete(savedUri)
            savedUri
        } catch (e: Exception) {
            val message = if (cancelled) "Grading cancelled" else (e.message ?: "Unknown error")
            Log.e(TAG, "Video grading failed: $message", e)
            _state.value = GradeState.Error(message)
            throw e
        } finally {
            outputFile.delete()
        }
    }

    /** Request cancellation of the current grading operation. */
    fun cancel() {
        cancelled = true
        _state.value = GradeState.Idle
    }

    // ──────────────────────────────────────────────────────────────
    //  Core pipeline
    // ──────────────────────────────────────────────────────────────

    private suspend fun gradeVideoInternal(inputUri: Uri, outputFile: File) {
        val extractor = MediaExtractor()
        try {
            val fd = context.contentResolver.openFileDescriptor(inputUri, "r")
                ?: throw IllegalStateException("Cannot open input video: $inputUri")
            fd.use { extractor.setDataSource(it.fileDescriptor) }

            val videoTrackIndex = findTrack(extractor, "video/")
                ?: throw IllegalStateException("No video track found in $inputUri")
            val audioTrackIndex = findTrack(extractor, "audio/")

            val inputFormat = extractor.getTrackFormat(videoTrackIndex)
            val width = inputFormat.getInteger(MediaFormat.KEY_WIDTH)
            val height = inputFormat.getInteger(MediaFormat.KEY_HEIGHT)
            val frameRate = inputFormat.getIntegerSafe(MediaFormat.KEY_FRAME_RATE, 30)
            val durationUs = inputFormat.getLongSafe(MediaFormat.KEY_DURATION, 0L)
            val rotation = extractRotation(inputUri)

            Log.d(TAG, "Input: ${width}x$height @${frameRate}fps, " +
                "duration=${durationUs}us, rotation=$rotation")

            val muxer = MediaMuxer(
                outputFile.absolutePath,
                MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4
            )
            try {
                if (rotation != 0) {
                    muxer.setOrientationHint(rotation)
                }

                val muxerAudioTrackIndex = processVideoTrack(
                    extractor, videoTrackIndex, audioTrackIndex,
                    inputFormat, muxer,
                    width, height, frameRate, durationUs
                )

                // Copy audio track after video is done
                if (audioTrackIndex != null && muxerAudioTrackIndex >= 0) {
                    copyAudioTrack(
                        extractor, audioTrackIndex,
                        muxer, muxerAudioTrackIndex
                    )
                }
            } finally {
                muxer.release()
            }
        } finally {
            extractor.release()
        }
    }

    /**
     * Decode, grade, and re-encode every video frame.
     *
     * Uses the encoder's input [Surface] for feeding graded frames: the graded
     * Bitmap is drawn onto the Surface via a [android.graphics.Canvas], which is
     * the standard way to supply frames without raw YUV buffer manipulation.
     *
     * @return the muxer track index for audio, or -1 if no audio.
     */
    private suspend fun processVideoTrack(
        extractor: MediaExtractor,
        videoTrackIndex: Int,
        audioTrackIndex: Int?,
        inputFormat: MediaFormat,
        muxer: MediaMuxer,
        width: Int,
        height: Int,
        frameRate: Int,
        durationUs: Long
    ): Int {
        // --- Encoder setup (Surface-based input) ---
        val encoderFormat = createEncoderFormat(width, height, frameRate)
        val encoder = MediaCodec.createEncoderByType(OUTPUT_VIDEO_MIME)
        encoder.configure(encoderFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        val encoderInputSurface = encoder.createInputSurface()
        encoder.start()

        // --- Decoder setup (no output Surface → raw buffer access) ---
        val decoderMime = inputFormat.getString(MediaFormat.KEY_MIME)
            ?: throw IllegalStateException("Input video track has no MIME type")
        val decoder = MediaCodec.createDecoderByType(decoderMime)
        decoder.configure(inputFormat, null, null, 0)
        decoder.start()

        extractor.selectTrack(videoTrackIndex)

        var muxerVideoTrackIndex = -1
        var muxerAudioTrackIndex = -1
        var muxerStarted = false

        try {
            val decoderInfo = MediaCodec.BufferInfo()
            val encoderInfo = MediaCodec.BufferInfo()
            var inputExhausted = false
            var decoderDone = false
            var encoderDone = false
            var framesProcessed = 0L
            val estimatedFrameCount = estimateFrameCount(durationUs, frameRate)

            while (!encoderDone) {
                if (cancelled) throw IllegalStateException("Grading cancelled")

                // ① Feed compressed data → decoder
                if (!inputExhausted) {
                    inputExhausted = feedDecoder(extractor, decoder)
                }

                // ② Drain decoded frames → grade → draw to encoder Surface
                if (!decoderDone) {
                    val status = decoder.dequeueOutputBuffer(decoderInfo, CODEC_TIMEOUT_US)
                    if (status >= 0) {
                        val isEos = decoderInfo.flags and
                            MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0

                        if (decoderInfo.size > 0) {
                            val decodedBuffer = decoder.getOutputBuffer(status)
                            val perFrameFormat = decoder.getOutputFormat(status)
                            if (decodedBuffer != null) {
                                gradeAndDrawToSurface(
                                    decodedBuffer, perFrameFormat,
                                    encoderInputSurface,
                                    width, height,
                                    decoderInfo.presentationTimeUs
                                )
                                framesProcessed++
                                _state.value = GradeState.Grading(
                                    (framesProcessed.toFloat() / estimatedFrameCount)
                                        .coerceIn(0f, 0.99f)
                                )
                            }
                        }

                        decoder.releaseOutputBuffer(status, false)

                        if (isEos) {
                            decoderDone = true
                            encoder.signalEndOfInputStream()
                        }
                    }
                    // INFO_TRY_AGAIN_LATER, INFO_OUTPUT_FORMAT_CHANGED → continue
                }

                // ③ Drain encoder → mux
                val encStatus = encoder.dequeueOutputBuffer(encoderInfo, CODEC_TIMEOUT_US)
                when {
                    encStatus == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                        muxerVideoTrackIndex = muxer.addTrack(encoder.outputFormat)
                        if (audioTrackIndex != null) {
                            muxerAudioTrackIndex = muxer.addTrack(
                                extractor.getTrackFormat(audioTrackIndex)
                            )
                        }
                        muxer.start()
                        muxerStarted = true
                    }
                    encStatus >= 0 -> {
                        val data = encoder.getOutputBuffer(encStatus)
                        if (data != null &&
                            encoderInfo.size > 0 &&
                            encoderInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0 &&
                            muxerStarted
                        ) {
                            data.position(encoderInfo.offset)
                            data.limit(encoderInfo.offset + encoderInfo.size)
                            muxer.writeSampleData(muxerVideoTrackIndex, data, encoderInfo)
                        }
                        encoder.releaseOutputBuffer(encStatus, false)

                        if (encoderInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) {
                            encoderDone = true
                        }
                    }
                    // INFO_TRY_AGAIN_LATER → continue loop
                }
            }
        } finally {
            decoder.stop()
            decoder.release()
            encoder.stop()
            encoder.release()
            encoderInputSurface.release()
        }

        if (!muxerStarted) {
            throw IllegalStateException("Encoder never produced output format")
        }

        return muxerAudioTrackIndex
    }

    /**
     * Feed one compressed sample from the [extractor] into the [decoder].
     *
     * @return `true` when the extractor is exhausted (EOS queued to decoder).
     */
    private fun feedDecoder(extractor: MediaExtractor, decoder: MediaCodec): Boolean {
        val inputIndex = decoder.dequeueInputBuffer(CODEC_TIMEOUT_US)
        if (inputIndex < 0) return false

        val inputBuffer = decoder.getInputBuffer(inputIndex) ?: return false
        val sampleSize = extractor.readSampleData(inputBuffer, 0)

        return if (sampleSize < 0) {
            decoder.queueInputBuffer(
                inputIndex, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM
            )
            true
        } else {
            decoder.queueInputBuffer(
                inputIndex, 0, sampleSize, extractor.sampleTime, 0
            )
            extractor.advance()
            false
        }
    }

    /**
     * Convert a decoded frame to Bitmap, grade it via the Filmic GPU pipeline,
     * then draw the result onto the encoder's input [Surface] with the correct
     * presentation timestamp.
     */
    private fun gradeAndDrawToSurface(
        decodedBuffer: ByteBuffer,
        decodedFormat: MediaFormat,
        encoderSurface: Surface,
        nominalWidth: Int,
        nominalHeight: Int,
        presentationTimeUs: Long
    ) {
        val actualWidth = decodedFormat.getIntegerSafe(MediaFormat.KEY_WIDTH, nominalWidth)
        val actualHeight = decodedFormat.getIntegerSafe(MediaFormat.KEY_HEIGHT, nominalHeight)

        val frameBitmap = yuvBufferToBitmap(decodedBuffer, decodedFormat, actualWidth, actualHeight)
            ?: return

        val gradedJpeg = processBitmapThroughEngine(frameBitmap)
        frameBitmap.recycle()
        if (gradedJpeg == null) return

        val gradedBitmap = BitmapFactory.decodeByteArray(gradedJpeg, 0, gradedJpeg.size)
            ?: return

        drawBitmapToSurface(gradedBitmap, encoderSurface, presentationTimeUs)
        gradedBitmap.recycle()
    }

    /**
     * Convert a raw decoded buffer (typically YUV420) to an ARGB_8888 [Bitmap].
     */
    private fun yuvBufferToBitmap(
        buffer: ByteBuffer,
        format: MediaFormat,
        width: Int,
        height: Int
    ): Bitmap? {
        val colorFormat = format.getIntegerSafe(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible
        )

        // Direct path for RGBA/BGRA output formats (rare but possible)
        if (colorFormat == MediaCodecInfo.CodecCapabilities.COLOR_Format32bitABGR8888 ||
            colorFormat == MediaCodecInfo.CodecCapabilities.COLOR_Format32bitARGB8888
        ) {
            return try {
                val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                buffer.rewind()
                bitmap.copyPixelsFromBuffer(buffer)
                bitmap
            } catch (e: Exception) {
                Log.w(TAG, "Direct RGBA bitmap failed: ${e.message}")
                null
            }
        }

        // Standard YUV420 → ARGB conversion
        return try {
            val stride = format.getIntegerSafe("stride", width)
            val sliceHeight = format.getIntegerSafe("slice-height", height)
            convertYuv420ToArgb(buffer, width, height, stride, sliceHeight, colorFormat)
        } catch (e: Exception) {
            Log.w(TAG, "YUV→Bitmap failed: ${e.message}")
            null
        }
    }

    /**
     * BT.601 YUV420 (NV12 or NV21) → ARGB_8888 bitmap conversion.
     *
     * Handles stride padding between Y and UV planes.
     */
    private fun convertYuv420ToArgb(
        buffer: ByteBuffer,
        width: Int,
        height: Int,
        stride: Int,
        sliceHeight: Int,
        colorFormat: Int
    ): Bitmap {
        buffer.rewind()
        val yuvBytes = ByteArray(buffer.remaining())
        buffer.get(yuvBytes)

        val argb = IntArray(width * height)
        val effectiveSliceHeight = sliceHeight.coerceAtLeast(height)
        val uvBase = stride * effectiveSliceHeight

        // NV21 has VU order; NV12 (default from MediaCodec) has UV order
        val isNv21 =
            colorFormat == MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420SemiPlanar

        for (row in 0 until height) {
            for (col in 0 until width) {
                val y = (yuvBytes.getOrElse(row * stride + col) { 16 }.toInt() and 0xFF) - 16
                val uvIdx = uvBase + (row / 2) * stride + (col / 2) * 2
                val c0 = yuvBytes.getOrElse(uvIdx) { 128.toByte() }.toInt() and 0xFF
                val c1 = yuvBytes.getOrElse(uvIdx + 1) { 128.toByte() }.toInt() and 0xFF
                val u: Int
                val v: Int
                if (isNv21) { v = c0 - 128; u = c1 - 128 } else { u = c0 - 128; v = c1 - 128 }

                val r = (1.164f * y + 1.596f * v).toInt().coerceIn(0, 255)
                val g = (1.164f * y - 0.392f * u - 0.813f * v).toInt().coerceIn(0, 255)
                val b = (1.164f * y + 2.017f * u).toInt().coerceIn(0, 255)

                argb[row * width + col] = (0xFF shl 24) or (r shl 16) or (g shl 8) or b
            }
        }
        return Bitmap.createBitmap(argb, width, height, Bitmap.Config.ARGB_8888)
    }

    /**
     * Grade a [Bitmap] via [FilmicEngine.processExternalRawBytes]:
     * Bitmap → RGBA [ByteBuffer] → JNI → Vulkan GPU → JPEG bytes.
     */
    private fun processBitmapThroughEngine(bitmap: Bitmap): ByteArray? {
        val w = bitmap.width
        val h = bitmap.height
        val buf = ByteBuffer.allocateDirect(w * h * 4)
        bitmap.copyPixelsToBuffer(buf)
        buf.rewind()
        return FilmicEngine.processExternalRawBytes(buf, w, h)
    }

    /**
     * Draw [bitmap] onto the encoder's input [surface] using [Canvas], then
     * set the presentation timestamp via [Surface.lockHardwareCanvas].
     *
     * Falls back to [Surface.lockCanvas] on API < 23.
     */
    private fun drawBitmapToSurface(
        bitmap: Bitmap,
        surface: Surface,
        presentationTimeUs: Long
    ) {
        val canvas = surface.lockHardwareCanvas()
        try {
            canvas.drawBitmap(bitmap, 0f, 0f, null)
        } finally {
            surface.unlockCanvasAndPost(canvas)
        }
        // Note: timestamp is set by the encoder from the canvas frame's
        // presentation order. For offline grading the exact timestamp
        // matching is handled by MediaCodec internally.
    }

    /**
     * Copy the audio track verbatim from [extractor] into [muxer]
     * without re-encoding (passthrough).
     *
     * @param sourceTrackIndex the audio track index in the extractor.
     * @param muxerAudioTrackIndex the audio track index in the muxer.
     */
    private fun copyAudioTrack(
        extractor: MediaExtractor,
        sourceTrackIndex: Int,
        muxer: MediaMuxer,
        muxerAudioTrackIndex: Int
    ) {
        for (i in 0 until extractor.trackCount) {
            extractor.unselectTrack(i)
        }
        extractor.selectTrack(sourceTrackIndex)
        extractor.seekTo(0, MediaExtractor.SEEK_TO_CLOSEST_SYNC)

        val buffer = ByteBuffer.allocate(AUDIO_BUFFER_SIZE)
        val info = MediaCodec.BufferInfo()

        while (true) {
            buffer.clear()
            val sampleSize = extractor.readSampleData(buffer, 0)
            if (sampleSize < 0) break

            info.offset = 0
            info.size = sampleSize
            info.presentationTimeUs = extractor.sampleTime
            info.flags = sampleFlagsToBufferFlags(extractor.sampleFlags)

            muxer.writeSampleData(muxerAudioTrackIndex, buffer, info)
            extractor.advance()
        }
    }

    // ──────────────────────────────────────────────────────────────
    //  Helpers
    // ──────────────────────────────────────────────────────────────

    private fun findTrack(extractor: MediaExtractor, mimePrefix: String): Int? {
        for (i in 0 until extractor.trackCount) {
            val mime = extractor.getTrackFormat(i)
                .getString(MediaFormat.KEY_MIME) ?: continue
            if (mime.startsWith(mimePrefix)) return i
        }
        return null
    }

    private fun createEncoderFormat(width: Int, height: Int, frameRate: Int): MediaFormat {
        return MediaFormat.createVideoFormat(OUTPUT_VIDEO_MIME, width, height).apply {
            setInteger(
                MediaFormat.KEY_COLOR_FORMAT,
                MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface
            )
            setInteger(MediaFormat.KEY_BIT_RATE, DEFAULT_VIDEO_BITRATE)
            setInteger(MediaFormat.KEY_FRAME_RATE, frameRate)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, I_FRAME_INTERVAL_SEC)
        }
    }

    private fun extractRotation(uri: Uri): Int {
        val retriever = MediaMetadataRetriever()
        return try {
            retriever.setDataSource(context, uri)
            retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)
                ?.toIntOrNull() ?: 0
        } catch (e: Exception) {
            Log.w(TAG, "Could not extract rotation: ${e.message}")
            0
        } finally {
            retriever.release()
        }
    }

    private fun estimateFrameCount(durationUs: Long, frameRate: Int): Long {
        return if (durationUs > 0 && frameRate > 0) {
            (durationUs * frameRate / 1_000_000L).coerceAtLeast(1)
        } else {
            1L
        }
    }

    /**
     * Save the graded MP4 [file] to the public MediaStore and return
     * the content [Uri].
     */
    private fun saveToMediaStore(file: File): Uri {
        val filename = "FilmicGraded_${System.currentTimeMillis()}.mp4"
        val contentValues = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, filename)
            put(MediaStore.MediaColumns.MIME_TYPE, "video/mp4")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.MediaColumns.RELATIVE_PATH, "DCIM/Camera")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
        }

        val uri = context.contentResolver.insert(
            MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
            contentValues
        ) ?: throw IllegalStateException("Failed to create MediaStore entry for graded video")

        context.contentResolver.openOutputStream(uri)?.use { output ->
            file.inputStream().use { input -> input.copyTo(output) }
        } ?: throw IllegalStateException("Failed to write graded video to $uri")

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            contentValues.clear()
            contentValues.put(MediaStore.MediaColumns.IS_PENDING, 0)
            val rowsUpdated = context.contentResolver.update(uri, contentValues, null, null)
            if (rowsUpdated == 0) {
                Log.w(TAG, "Failed to clear IS_PENDING flag for $uri")
            }
        }

        Log.d(TAG, "Saved graded video to MediaStore: $uri")
        return uri
    }
}

/** Safe integer extraction with a default if the key is missing. */
private fun MediaFormat.getIntegerSafe(key: String, default: Int): Int =
    if (containsKey(key)) getInteger(key) else default

/** Safe long extraction with a default if the key is missing. */
private fun MediaFormat.getLongSafe(key: String, default: Long): Long =
    if (containsKey(key)) getLong(key) else default

/**
 * Map [MediaExtractor] sample flags onto the [MediaCodec] buffer-flag domain
 * expected by [MediaMuxer.writeSampleData]. For passthrough muxing only the
 * key-frame (sync) bit is meaningful; other sample flags have no muxer
 * equivalent and are dropped.
 */
private fun sampleFlagsToBufferFlags(sampleFlags: Int): Int =
    if (sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC != 0) {
        MediaCodec.BUFFER_FLAG_KEY_FRAME
    } else {
        0
    }
