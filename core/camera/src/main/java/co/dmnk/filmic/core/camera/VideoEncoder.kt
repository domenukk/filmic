package co.dmnk.filmic.core.camera

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.view.Surface
import java.io.FileDescriptor
import java.nio.ByteBuffer

class VideoEncoder(
    private val fileDescriptor: FileDescriptor,
    private val width: Int,
    private val height: Int
) {
    private var mediaCodec: MediaCodec? = null
    private var mediaMuxer: MediaMuxer? = null
    private var inputSurface: Surface? = null
    private var trackIndex = -1
    private var isMuxerStarted = false
    private var isRecording = false

    fun start() {
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
        format.setInteger(MediaFormat.KEY_BIT_RATE, 10_000_000) // 10 Mbps
        format.setInteger(MediaFormat.KEY_FRAME_RATE, 30)
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)

        mediaCodec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        mediaCodec!!.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        inputSurface = mediaCodec!!.createInputSurface()
        mediaCodec!!.start()

        mediaMuxer = MediaMuxer(fileDescriptor, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)

        isRecording = true
        // Start a thread to drain the encoder
        Thread { drainEncoder() }.start()
    }

    fun getSurface(): Surface {
        return inputSurface ?: throw IllegalStateException("Encoder not started")
    }

    fun stop() {
        isRecording = false
        mediaCodec?.let {
            try {
                it.signalEndOfInputStream()
            } catch (e: Exception) {
                // Handle exception or ignore if already stopped
            }
        }
    }

    private fun drainEncoder() {
        val bufferInfo = MediaCodec.BufferInfo()
        while (isRecording || trackIndex == -1) {
            val outputBufferIndex = mediaCodec!!.dequeueOutputBuffer(bufferInfo, 10000)
            if (outputBufferIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                val newFormat = mediaCodec!!.outputFormat
                trackIndex = mediaMuxer!!.addTrack(newFormat)
                mediaMuxer!!.start()
                isMuxerStarted = true
            } else if (outputBufferIndex >= 0) {
                val encodedData = mediaCodec!!.getOutputBuffer(outputBufferIndex) ?: continue
                if (bufferInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                    bufferInfo.size = 0
                }
                if (bufferInfo.size != 0 && isMuxerStarted) {
                    encodedData.position(bufferInfo.offset)
                    encodedData.limit(bufferInfo.offset + bufferInfo.size)
                    mediaMuxer!!.writeSampleData(trackIndex, encodedData, bufferInfo)
                }
                mediaCodec!!.releaseOutputBuffer(outputBufferIndex, false)
                if (bufferInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) {
                    break
                }
            } else if (outputBufferIndex == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (!isRecording && trackIndex != -1) {
                     break // Exit loop if stopped and nothing to drain
                }
            }
        }
        
        // Cleanup after loop exits
        mediaCodec?.let {
            it.stop()
            it.release()
        }
        mediaMuxer?.let {
            if (isMuxerStarted) {
                try {
                    it.stop()
                } catch (e: Exception) {
                    // Handle exception
                }
            }
            it.release()
        }
        isMuxerStarted = false
        trackIndex = -1
    }
}
