package co.dmnk.filmic

import android.media.MediaCodec
import android.media.MediaFormat
import android.media.MediaMuxer
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.util.MediaFormatUtil
import androidx.media3.common.util.UnstableApi
import androidx.media3.container.Mp4LocationData
import androidx.media3.container.Mp4OrientationData
import androidx.media3.muxer.FragmentedMp4Muxer
import androidx.media3.muxer.MuxerUtil
import java.io.File
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.channels.WritableByteChannel

/** Container muxer strategy selected for live recording vs. offline clip development. */
internal enum class RecordingMuxerKind {
    /** 1-second crash-safe fragmented MP4 (`ftyp` + `moov/mvex` + periodic `moof/mdat` flushes). */
    FRAGMENTED_MP4,

    /** Standard finalized non-fragmented MP4 for atomic `.part.mp4 -> .mp4` offline development. */
    STANDARD_MP4,
}

/**
 * Unified muxer abstraction shared by live crash-safe fragmented MP4 recording
 * ([FragmentedMp4RecordingMuxer]) and offline finalized clip development
 * ([PlatformMediaMuxerAdapter]).
 */
internal interface VideoRecordingMuxer {
    fun setOrientationHint(degrees: Int)
    fun setLocation(latitude: Float, longitude: Float)
    fun addTrack(format: MediaFormat): Int
    fun start()
    fun writeSampleData(
        trackIndex: Int,
        byteBuf: ByteBuffer,
        bufferInfo: MediaCodec.BufferInfo,
    )
    fun stop()
    fun release()
}

/** Wraps Android's platform [MediaMuxer] for finalized offline graded `.mp4` exports. */
internal class PlatformMediaMuxerAdapter(
    private val muxer: MediaMuxer,
) : VideoRecordingMuxer {
    override fun setOrientationHint(degrees: Int) {
        muxer.setOrientationHint(VideoFrameGeometry.snapToQuarterTurn(degrees))
    }

    override fun setLocation(latitude: Float, longitude: Float) {
        muxer.setLocation(latitude, longitude)
    }

    override fun addTrack(format: MediaFormat): Int = muxer.addTrack(format)

    override fun start() {
        muxer.start()
    }

    override fun writeSampleData(
        trackIndex: Int,
        byteBuf: ByteBuffer,
        bufferInfo: MediaCodec.BufferInfo,
    ) {
        muxer.writeSampleData(trackIndex, byteBuf, bufferInfo)
    }

    override fun stop() {
        muxer.stop()
    }

    override fun release() {
        muxer.release()
    }
}

/**
 * Crash-safe fragmented MP4 recording muxer backed by Media3 [FragmentedMp4Muxer].
 *
 * Commits a self-contained playable `moof` + `mdat` fragment every [fragmentDurationMs]
 * (default `1,000 ms`, aligned with our 1-second IDR keyframe interval) directly to the
 * underlying [FileChannel], so every completed second survives hard process death (`SIGKILL` /
 * battery loss) as a playable fragmented MP4 without requiring `stop()` to run. On normal
 * close, forces metadata + data to storage via `FileChannel.force(true)`.
 */
@OptIn(UnstableApi::class)
internal class FragmentedMp4RecordingMuxer(
    private val videoFile: File,
    fragmentDurationMs: Long = DEFAULT_RECORDING_FRAGMENT_DURATION_MS,
) : VideoRecordingMuxer {
    private val fileOutputStream: FileOutputStream
    private val outputChannel: ForceOnCloseByteChannel
    private val muxer: FragmentedMp4Muxer
    private var started: Boolean = false
    private var closed: Boolean = false
    private var wroteAnySample: Boolean = false

    init {
        val safeFragmentMs = fragmentDurationMs.coerceAtLeast(MIN_FRAGMENT_DURATION_MS)
        // Media3's FragmentedMp4Writer checks `(lastPendingPts - firstPendingPts) >= fragmentDurationUs`
        // BEFORE appending the arriving IDR keyframe. At 24–60 fps with a 1 s GOP, `lastPendingPts`
        // precedes the next IDR by one frame (~16.7–41.7 ms), so subtracting a small keyframe
        // boundary slack guarantees every 1 s IDR flushes its completed fragment instead of skipping
        // to the 2 s IDR.
        val effectiveMedia3FragmentMs = if (safeFragmentMs > KEYFRAME_BOUNDARY_SLACK_MS) {
            safeFragmentMs - KEYFRAME_BOUNDARY_SLACK_MS
        } else {
            safeFragmentMs
        }
        val stream = FileOutputStream(videoFile)
        val wrappedChannel = ForceOnCloseByteChannel(stream.channel, videoFile.name)
        try {
            muxer = FragmentedMp4Muxer.Builder(wrappedChannel)
                .setFragmentDurationMs(effectiveMedia3FragmentMs)
                .setSampleCopyingEnabled(true)
                .build()
            fileOutputStream = stream
            outputChannel = wrappedChannel
        } catch (err: Exception) {
            runCatching { stream.close() }
                .onFailure { closeErr ->
                    Log.w(TAG, "Failed closing stream after muxer init error: ${closeErr.message}", closeErr)
                }
            throw err
        }
    }

    override fun setOrientationHint(degrees: Int) {
        if (closed || wroteAnySample) {
            return
        }
        val snapped = VideoFrameGeometry.snapToQuarterTurn(degrees)
        muxer.addMetadataEntry(Mp4OrientationData(snapped))
    }

    override fun setLocation(latitude: Float, longitude: Float) {
        if (closed || wroteAnySample) {
            return
        }
        muxer.addMetadataEntry(Mp4LocationData(latitude, longitude))
    }

    override fun addTrack(format: MediaFormat): Int {
        val media3Format = MediaFormatUtil.createFormatFromMediaFormat(format)
        return addMedia3Track(media3Format)
    }

    /** Direct Media3 [Format] overload used by [addTrack] and pure-JVM muxer verification tests. */
    internal fun addMedia3Track(format: Format): Int {
        check(!closed) { "FragmentedMp4RecordingMuxer is already closed for ${videoFile.name}" }
        val normalizedInitData = normalizeAvcInitializationData(
            mime = format.sampleMimeType,
            initData = format.initializationData,
        )
        val effectiveFormat = if (normalizedInitData !== format.initializationData) {
            format.buildUpon().setInitializationData(normalizedInitData).build()
        } else {
            format
        }
        return muxer.addTrack(effectiveFormat)
    }

    override fun start() {
        check(!closed) { "Cannot start closed FragmentedMp4RecordingMuxer for ${videoFile.name}" }
        started = true
    }

    override fun writeSampleData(
        trackIndex: Int,
        byteBuf: ByteBuffer,
        bufferInfo: MediaCodec.BufferInfo,
    ) {
        if (closed || !started || trackIndex < 0 || bufferInfo.size <= 0) {
            return
        }
        val start = bufferInfo.offset.coerceIn(0, byteBuf.capacity())
        val end = (start + bufferInfo.size).coerceIn(start, byteBuf.capacity())
        if (end <= start) {
            return
        }
        val sampleSlice = byteBuf.duplicate().apply {
            position(start)
            limit(end)
        }.slice()
        val muxerBufferInfo = MuxerUtil.getMuxerBufferInfoFromMediaCodecBufferInfo(bufferInfo)
        muxer.writeSampleData(trackIndex, sampleSlice, muxerBufferInfo)
        wroteAnySample = true
    }

    override fun stop() {
        closeIdempotently()
    }

    override fun release() {
        closeIdempotently()
    }

    private fun closeIdempotently() {
        if (closed) {
            return
        }
        closed = true
        try {
            if (wroteAnySample) {
                muxer.close()
            } else {
                outputChannel.closeWithoutForce()
            }
        } finally {
            runCatching { fileOutputStream.close() }
                .onFailure { err ->
                    Log.d(TAG, "FileOutputStream close ignored for ${videoFile.name}: ${err.message}")
                }
        }
    }

    /**
     * Wraps a [FileChannel] so [FragmentedMp4Muxer.close] flushes the final `moof` + `mdat`
     * fragment and fsyncs to storage immediately before closing the underlying descriptor.
     */
    private class ForceOnCloseByteChannel(
        private val delegate: FileChannel,
        private val fileName: String,
    ) : WritableByteChannel {
        private var channelClosed: Boolean = false

        override fun write(src: ByteBuffer): Int = delegate.write(src)

        override fun isOpen(): Boolean = !channelClosed && delegate.isOpen

        override fun close() {
            if (channelClosed) {
                return
            }
            channelClosed = true
            try {
                if (delegate.isOpen) {
                    runCatching { delegate.force(true) }
                        .onFailure { err ->
                            Log.w(TAG, "FileChannel.force(true) failed for $fileName: ${err.message}", err)
                        }
                }
            } finally {
                delegate.close()
            }
        }

        fun closeWithoutForce() {
            if (channelClosed) {
                return
            }
            channelClosed = true
            if (delegate.isOpen) {
                runCatching { delegate.close() }
                    .onFailure { err ->
                        Log.d(TAG, "FileChannel close ignored for $fileName: ${err.message}")
                    }
            }
        }
    }

    companion object {
        private const val TAG = "FilmicFragmentedMuxer"

        /** 1-second fragment cadence aligned with our 1-second I-frame interval. */
        const val DEFAULT_RECORDING_FRAGMENT_DURATION_MS = 1_000L
        private const val KEYFRAME_BOUNDARY_SLACK_MS = 100L
        private const val MIN_FRAGMENT_DURATION_MS = 1L
    }
}

private const val ANNEX_B_START_CODE_ZERO: Byte = 0x00
private const val ANNEX_B_START_CODE_ONE: Byte = 0x01
private const val ANNEX_B_SHORT_START_CODE_LEN = 3
private const val ANNEX_B_LONG_START_CODE_LEN = 4
private const val AVC_NAL_TYPE_MASK = 0x1F
private const val AVC_NAL_TYPE_SPS = 7
private const val AVC_NAL_TYPE_PPS = 8

/**
 * Splits a single concatenated Annex-B `csd-0` buffer (SPS + PPS) emitted by some OEM H.264
 * encoders into the separate `[sps, pps]` buffers required by Media3's `avcC` box writer.
 *
 * Returns [initData] unchanged when [mime] is not `video/avc`, when [initData] already contains
 * multiple entries, or when the single buffer does not contain both SPS (NAL 7) and PPS (NAL 8).
 */
internal fun normalizeAvcInitializationData(
    mime: String?,
    initData: List<ByteArray>,
): List<ByteArray> {
    if (mime != MediaFormat.MIMETYPE_VIDEO_AVC || initData.size != 1) {
        return initData
    }
    val buffer = initData[0]
    if (buffer.size < ANNEX_B_SHORT_START_CODE_LEN + 1) {
        return initData
    }
    val starts = ArrayList<Int>(2)
    val payloadStarts = ArrayList<Int>(2)
    var index = 0
    while (index + ANNEX_B_SHORT_START_CODE_LEN < buffer.size) {
        val startCodeLen = when {
            index + ANNEX_B_LONG_START_CODE_LEN < buffer.size &&
                buffer[index] == ANNEX_B_START_CODE_ZERO &&
                buffer[index + 1] == ANNEX_B_START_CODE_ZERO &&
                buffer[index + 2] == ANNEX_B_START_CODE_ZERO &&
                buffer[index + 3] == ANNEX_B_START_CODE_ONE -> ANNEX_B_LONG_START_CODE_LEN
            buffer[index] == ANNEX_B_START_CODE_ZERO &&
                buffer[index + 1] == ANNEX_B_START_CODE_ZERO &&
                buffer[index + 2] == ANNEX_B_START_CODE_ONE -> ANNEX_B_SHORT_START_CODE_LEN
            else -> 0
        }
        if (startCodeLen > 0) {
            starts.add(index)
            payloadStarts.add(index + startCodeLen)
            index += startCodeLen
        } else {
            index += 1
        }
    }
    if (starts.size < 2) {
        return initData
    }
    var sps: ByteArray? = null
    var pps: ByteArray? = null
    for (i in starts.indices) {
        val nalStart = starts[i]
        val payloadStart = payloadStarts[i]
        val nalEnd = if (i + 1 < starts.size) starts[i + 1] else buffer.size
        if (payloadStart >= nalEnd) {
            continue
        }
        val nalType = buffer[payloadStart].toInt() and AVC_NAL_TYPE_MASK
        when (nalType) {
            AVC_NAL_TYPE_SPS -> if (sps == null) sps = buffer.copyOfRange(nalStart, nalEnd)
            AVC_NAL_TYPE_PPS -> if (pps == null) pps = buffer.copyOfRange(nalStart, nalEnd)
        }
    }
    return if (sps != null && pps != null) {
        listOf(sps, pps)
    } else {
        initData
    }
}
