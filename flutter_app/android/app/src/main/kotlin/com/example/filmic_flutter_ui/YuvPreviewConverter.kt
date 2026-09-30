package com.example.filmic_flutter_ui

import android.media.Image

/**
 * Nearest-neighbour `YUV_420_888` → packed RGB8 downscale for the polled
 * preview. Temporary: the S1 texture viewfinder replaces preview polling.
 */
object YuvPreviewConverter {
    private const val RGB_CHANNELS = 3
    private const val BYTE_MASK = 0xFF
    private const val CHROMA_OFFSET = 128
    private const val CHANNEL_MAX = 255
    private const val CHROMA_SUBSAMPLING = 2
    private const val U_PLANE = 1
    private const val V_PLANE = 2

    // BT.601 full-range YUV → RGB coefficients.
    private const val V_TO_R = 1.370705f
    private const val U_TO_G = 0.337633f
    private const val V_TO_G = 0.698001f
    private const val U_TO_B = 1.732446f

    fun toRgb(image: Image, targetWidth: Int, targetHeight: Int): ByteArray {
        val srcWidth = image.width
        val srcHeight = image.height
        val yPlane = image.planes.first()
        val uPlane = image.planes[U_PLANE]
        val vPlane = image.planes[V_PLANE]
        val yBuffer = yPlane.buffer
        val uBuffer = uPlane.buffer
        val vBuffer = vPlane.buffer
        val yRowStride = yPlane.rowStride
        val uvRowStride = uPlane.rowStride
        val uvPixelStride = uPlane.pixelStride

        val out = ByteArray(targetWidth * targetHeight * RGB_CHANNELS)
        var dstIdx = 0
        for (ty in 0 until targetHeight) {
            val sy = (ty * srcHeight) / targetHeight
            val yRowOffset = sy * yRowStride
            val uvRowOffset = (sy / CHROMA_SUBSAMPLING) * uvRowStride
            for (tx in 0 until targetWidth) {
                val sx = (tx * srcWidth) / targetWidth
                val yVal = yBuffer.get(yRowOffset + sx).toInt() and BYTE_MASK
                val uvOffset = uvRowOffset + (sx / CHROMA_SUBSAMPLING) * uvPixelStride
                val uVal = (uBuffer.get(uvOffset).toInt() and BYTE_MASK) - CHROMA_OFFSET
                val vVal = (vBuffer.get(uvOffset).toInt() and BYTE_MASK) - CHROMA_OFFSET

                val r = (yVal + (V_TO_R * vVal).toInt()).coerceIn(0, CHANNEL_MAX)
                val g = (yVal - (U_TO_G * uVal).toInt() - (V_TO_G * vVal).toInt()).coerceIn(0, CHANNEL_MAX)
                val b = (yVal + (U_TO_B * uVal).toInt()).coerceIn(0, CHANNEL_MAX)

                out[dstIdx] = r.toByte()
                out[dstIdx + 1] = g.toByte()
                out[dstIdx + 2] = b.toByte()
                dstIdx += RGB_CHANNELS
            }
        }
        return out
    }
}
