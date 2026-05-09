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

import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.media.MediaRecorder
import android.util.Log
import android.view.Surface
import java.io.FileDescriptor
import java.util.concurrent.atomic.AtomicBoolean

private const val TAG = "VideoEncoder"

class VideoEncoder(
    private val fileDescriptor: FileDescriptor,
    private val width: Int,
    private val height: Int,
    private val audioEnabled: Boolean = true
) {
    private var videoCodec: MediaCodec? = null
    private var audioCodec: MediaCodec? = null
    private var audioRecord: AudioRecord? = null
    private var mediaMuxer: MediaMuxer? = null
    private var inputSurface: Surface? = null
    private var videoTrackIndex = -1
    private var audioTrackIndex = -1
    private var isMuxerStarted = false
    private val isRecording = AtomicBoolean(false)
    private val muxerLock = Object()
    private var tracksReady = 0

    companion object {
        private const val AUDIO_SAMPLE_RATE = 44100
        private const val AUDIO_BIT_RATE = 128_000
        private const val AUDIO_CHANNEL = AudioFormat.CHANNEL_IN_MONO
        private const val AUDIO_FORMAT = AudioFormat.ENCODING_PCM_16BIT
    }

    fun start() {
        // Video encoder setup
        val videoFormat = MediaFormat.createVideoFormat(
            MediaFormat.MIMETYPE_VIDEO_AVC,
            width,
            height
        )
        videoFormat.setInteger(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface
        )
        videoFormat.setInteger(MediaFormat.KEY_BIT_RATE, 10_000_000)
        videoFormat.setInteger(MediaFormat.KEY_FRAME_RATE, 30)
        videoFormat.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)

        videoCodec = MediaCodec.createEncoderByType(
            MediaFormat.MIMETYPE_VIDEO_AVC
        )
        videoCodec!!.configure(
            videoFormat,
            null,
            null,
            MediaCodec.CONFIGURE_FLAG_ENCODE
        )
        inputSurface = videoCodec!!.createInputSurface()
        videoCodec!!.start()

        // Audio encoder setup
        if (audioEnabled) {
            setupAudio()
        }

        mediaMuxer = MediaMuxer(
            fileDescriptor,
            MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4
        )

        isRecording.set(true)

        // Start video drain thread
        Thread({ drainVideoEncoder() }, "VideoEncoderDrain").start()

        // Start audio recording thread
        if (audioEnabled && audioRecord != null && audioCodec != null) {
            Thread({ recordAudio() }, "AudioRecorder").start()
            Thread({ drainAudioEncoder() }, "AudioEncoderDrain").start()
        }
    }

    private fun setupAudio() {
        val minBufferSize = AudioRecord.getMinBufferSize(
            AUDIO_SAMPLE_RATE,
            AUDIO_CHANNEL,
            AUDIO_FORMAT
        )
        if (minBufferSize == AudioRecord.ERROR ||
            minBufferSize == AudioRecord.ERROR_BAD_VALUE
        ) {
            Log.e(TAG, "Invalid audio buffer size: $minBufferSize")
            return
        }

        try {
            audioRecord = AudioRecord(
                MediaRecorder.AudioSource.MIC,
                AUDIO_SAMPLE_RATE,
                AUDIO_CHANNEL,
                AUDIO_FORMAT,
                minBufferSize * 2
            )

            if (audioRecord?.state != AudioRecord.STATE_INITIALIZED) {
                Log.e(TAG, "AudioRecord failed to initialize")
                audioRecord?.release()
                audioRecord = null
                return
            }

            val audioFormat = MediaFormat.createAudioFormat(
                MediaFormat.MIMETYPE_AUDIO_AAC,
                AUDIO_SAMPLE_RATE,
                1
            )
            audioFormat.setInteger(
                MediaFormat.KEY_AAC_PROFILE,
                MediaCodecInfo.CodecProfileLevel.AACObjectLC
            )
            audioFormat.setInteger(
                MediaFormat.KEY_BIT_RATE,
                AUDIO_BIT_RATE
            )

            audioCodec = MediaCodec.createEncoderByType(
                MediaFormat.MIMETYPE_AUDIO_AAC
            )
            audioCodec!!.configure(
                audioFormat,
                null,
                null,
                MediaCodec.CONFIGURE_FLAG_ENCODE
            )
            audioCodec!!.start()
        } catch (e: SecurityException) {
            Log.e(TAG, "Audio permission denied", e)
            audioRecord = null
            audioCodec = null
        } catch (e: Exception) {
            Log.e(TAG, "Failed to setup audio", e)
            audioRecord?.release()
            audioRecord = null
            audioCodec?.release()
            audioCodec = null
        }
    }

    fun getSurface(): Surface {
        return inputSurface
            ?: throw IllegalStateException("Encoder not started")
    }

    fun stop() {
        isRecording.set(false)

        // Signal end of video stream
        videoCodec?.let {
            try {
                it.signalEndOfInputStream()
            } catch (e: Exception) {
                Log.w(TAG, "Error signaling end of stream", e)
            }
        }

        // Stop audio recording
        audioRecord?.let {
            try {
                it.stop()
            } catch (e: Exception) {
                Log.w(TAG, "Error stopping AudioRecord", e)
            }
        }
    }

    private fun addTrackAndStartMuxer(format: MediaFormat, isVideo: Boolean): Int {
        synchronized(muxerLock) {
            val trackIndex = mediaMuxer!!.addTrack(format)
            if (isVideo) {
                videoTrackIndex = trackIndex
            } else {
                audioTrackIndex = trackIndex
            }
            tracksReady++
            val expectedTracks = if (audioEnabled &&
                audioCodec != null
            ) {
                2
            } else {
                1
            }
            if (tracksReady >= expectedTracks) {
                mediaMuxer!!.start()
                isMuxerStarted = true
                (muxerLock as Object).notifyAll()
            }
            return trackIndex
        }
    }

    private fun waitForMuxer() {
        synchronized(muxerLock) {
            while (!isMuxerStarted && isRecording.get()) {
                try {
                    (muxerLock as Object).wait(100)
                } catch (e: InterruptedException) {
                    Thread.currentThread().interrupt()
                    return
                }
            }
        }
    }

    private fun recordAudio() {
        val bufferSize = AudioRecord.getMinBufferSize(
            AUDIO_SAMPLE_RATE,
            AUDIO_CHANNEL,
            AUDIO_FORMAT
        )
        val buffer = ByteArray(bufferSize)
        audioRecord?.startRecording()

        while (isRecording.get()) {
            val bytesRead = audioRecord?.read(buffer, 0, buffer.size)
                ?: break
            if (bytesRead > 0) {
                val inputIndex = audioCodec?.dequeueInputBuffer(
                    10_000
                ) ?: continue
                if (inputIndex >= 0) {
                    val inputBuffer =
                        audioCodec!!.getInputBuffer(inputIndex) ?: continue
                    inputBuffer.clear()
                    inputBuffer.put(buffer, 0, bytesRead)
                    audioCodec!!.queueInputBuffer(
                        inputIndex,
                        0,
                        bytesRead,
                        System.nanoTime() / 1000,
                        0
                    )
                }
            }
        }

        // Signal EOS on audio encoder
        val inputIndex = audioCodec?.dequeueInputBuffer(10_000) ?: -1
        if (inputIndex >= 0) {
            audioCodec!!.queueInputBuffer(
                inputIndex,
                0,
                0,
                System.nanoTime() / 1000,
                MediaCodec.BUFFER_FLAG_END_OF_STREAM
            )
        }
    }

    private fun drainAudioEncoder() {
        val bufferInfo = MediaCodec.BufferInfo()
        while (true) {
            val outputIndex = audioCodec?.dequeueOutputBuffer(
                bufferInfo,
                10_000
            ) ?: break
            when {
                outputIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    addTrackAndStartMuxer(
                        audioCodec!!.outputFormat,
                        isVideo = false
                    )
                }
                outputIndex >= 0 -> {
                    val data = audioCodec!!.getOutputBuffer(
                        outputIndex
                    ) ?: continue
                    if (bufferInfo.flags and
                        MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0
                    ) {
                        bufferInfo.size = 0
                    }
                    if (bufferInfo.size != 0 && isMuxerStarted) {
                        data.position(bufferInfo.offset)
                        data.limit(
                            bufferInfo.offset + bufferInfo.size
                        )
                        synchronized(muxerLock) {
                            mediaMuxer!!.writeSampleData(
                                audioTrackIndex,
                                data,
                                bufferInfo
                            )
                        }
                    }
                    audioCodec!!.releaseOutputBuffer(
                        outputIndex,
                        false
                    )
                    if (bufferInfo.flags and
                        MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0
                    ) {
                        break
                    }
                }
                outputIndex ==
                    MediaCodec.INFO_TRY_AGAIN_LATER -> {
                    if (!isRecording.get()) {
                        break
                    }
                    Thread.sleep(1)
                }
            }
        }

        audioCodec?.let {
            it.stop()
            it.release()
        }
        audioRecord?.release()
    }

    private fun drainVideoEncoder() {
        val bufferInfo = MediaCodec.BufferInfo()
        while (true) {
            val outputIndex = videoCodec!!.dequeueOutputBuffer(
                bufferInfo,
                10000
            )
            when {
                outputIndex ==
                    MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    addTrackAndStartMuxer(
                        videoCodec!!.outputFormat,
                        isVideo = true
                    )
                    waitForMuxer()
                }
                outputIndex >= 0 -> {
                    val data = videoCodec!!.getOutputBuffer(
                        outputIndex
                    ) ?: continue
                    if (bufferInfo.flags and
                        MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0
                    ) {
                        bufferInfo.size = 0
                    }
                    if (bufferInfo.size != 0 && isMuxerStarted) {
                        data.position(bufferInfo.offset)
                        data.limit(
                            bufferInfo.offset + bufferInfo.size
                        )
                        synchronized(muxerLock) {
                            mediaMuxer!!.writeSampleData(
                                videoTrackIndex,
                                data,
                                bufferInfo
                            )
                        }
                    }
                    videoCodec!!.releaseOutputBuffer(
                        outputIndex,
                        false
                    )
                    if (bufferInfo.flags and
                        MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0
                    ) {
                        break
                    }
                }
                outputIndex ==
                    MediaCodec.INFO_TRY_AGAIN_LATER -> {
                    if (!isRecording.get()) {
                        break
                    }
                    Thread.sleep(1)
                }
            }
        }

        // Cleanup
        videoCodec?.let {
            it.stop()
            it.release()
        }
        synchronized(muxerLock) {
            mediaMuxer?.let {
                if (isMuxerStarted) {
                    try {
                        it.stop()
                    } catch (e: Exception) {
                        Log.w(TAG, "Error stopping muxer", e)
                    }
                }
                it.release()
            }
        }
        isMuxerStarted = false
        videoTrackIndex = -1
        audioTrackIndex = -1
    }
}
