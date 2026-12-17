package co.dmnk.filmic

import android.media.MediaCodecInfo
import android.media.MediaFormat

/**
 * Resolved MP4 / [MediaFormat] colorimetry and profile tags for true hardware Surface 10-bit
 * HLG10 (`HEVCProfileMain10` limited-range BT.2020 HLG) and honest 8-bit SDR (limited-range BT.709).
 *
 * CPU-staged 8-bit `YUV_420_888` frames are never bit-shifted (`<< 2`) into `P010` or mislabeled
 * as 10-bit Log.
 */
internal data class VideoColorMetadata(
    val colorStandard: Int,
    val colorTransfer: Int,
    val colorRange: Int,
    val hevcProfileOrNull: Int?,
)

/**
 * Honest 10-bit HLG10 vs 8-bit BT.709 SDR colorimetry resolution for [VideoRecordingSession] and
 * [Hlg10SurfaceRecording].
 */
internal object VideoFrameEncoder {
    fun resolveColorMetadata(
        record10BitLog: Boolean,
        logSource: String,
        isHardwareSurface: Boolean = false,
    ): VideoColorMetadata {
        if (record10BitLog && isHardwareSurface && logSource == LogSourceWire.HLG10.wire) {
            return VideoColorMetadata(
                colorStandard = MediaFormat.COLOR_STANDARD_BT2020,
                colorTransfer = MediaFormat.COLOR_TRANSFER_HLG,
                colorRange = MediaFormat.COLOR_RANGE_LIMITED,
                hevcProfileOrNull = MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10,
            )
        }
        return VideoColorMetadata(
            colorStandard = MediaFormat.COLOR_STANDARD_BT709,
            colorTransfer = MediaFormat.COLOR_TRANSFER_SDR_VIDEO,
            colorRange = MediaFormat.COLOR_RANGE_LIMITED,
            hevcProfileOrNull = null,
        )
    }
}
