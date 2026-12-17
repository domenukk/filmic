package co.dmnk.filmic

import android.graphics.ImageFormat
import android.media.Image
import android.util.Range
import java.nio.ByteBuffer

/**
 * Thin Android Camera2 adapter delegating Y-plane / `YCBCR_P010` preview luma sampling and
 * energy-preserving bounded auto-exposure math to Rust (`camera-metering::bounded_ae`).
 */
internal object CameraExposureMath {
    private const val MIN_PIXEL_SPAN = 1

    fun samplePreviewLumaY(image: Image, spotNormRect: NormalizedRoi? = null): Double? {
        val yPlane = image.planes.firstOrNull() ?: return null
        val rawBuffer = yPlane.buffer ?: return null
        val yBuffer = if (image.format == ImageFormat.YCBCR_P010) {
            FilmicNativePreviewBridge.sliceP010MsbPlane(rawBuffer) ?: return null
        } else {
            rawBuffer
        }
        return sampleYPlaneLuma(
            buffer = yBuffer,
            width = image.width,
            height = image.height,
            rowStride = yPlane.rowStride,
            pixelStride = yPlane.pixelStride,
            spotNormRect = spotNormRect,
        )
    }

    fun sampleYPlaneLuma(
        buffer: ByteBuffer,
        width: Int,
        height: Int,
        rowStride: Int,
        pixelStride: Int = MIN_PIXEL_SPAN,
        spotNormRect: NormalizedRoi? = null,
    ): Double? {
        if (width <= 0 || height <= 0) return null
        FilmicNativePreviewBridge.requireNativeAvailable()
        val safePixelStride = pixelStride.coerceAtLeast(MIN_PIXEL_SPAN)
        val spot = spotNormRect?.takeIf { it.isValid }
        val hasSpot = spot != null
        val left = spot?.left ?: 0.0
        val top = spot?.top ?: 0.0
        val right = spot?.right ?: 0.0
        val bottom = spot?.bottom ?: 0.0
        val raw = if (buffer.isDirect) {
            FilmicNativePreviewBridge.sampleYPlaneLumaDirectNative(
                buffer, buffer.limit(), width, height, rowStride, safePixelStride,
                hasSpot, left, top, right, bottom,
            )
        } else if (buffer.hasArray()) {
            FilmicNativePreviewBridge.sampleYPlaneLumaBytesNative(
                buffer.array(), buffer.arrayOffset(), buffer.limit(),
                width, height, rowStride, safePixelStride,
                hasSpot, left, top, right, bottom,
            )
        } else {
            val dup = buffer.duplicate()
            dup.position(0)
            val copy = ByteArray(dup.remaining())
            dup.get(copy)
            FilmicNativePreviewBridge.sampleYPlaneLumaBytesNative(
                copy, 0, copy.size, width, height, rowStride, safePixelStride,
                hasSpot, left, top, right, bottom,
            )
        }
        return raw.takeIf { it.isFinite() }
    }

    fun estimateSceneMeteredExposureFromLuma(
        appliedExposureTimeNs: Long,
        appliedIso: Int,
        measuredLumaY: Double,
        targetLumaY: Double,
        sensorMinExpNs: Long,
        sensorMaxExpNs: Long,
        sensorMinIso: Int,
        sensorMaxIso: Int,
    ): Pair<Long, Int> {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val pair = FilmicNativePreviewBridge.estimateSceneMeteredExposureFromLumaNative(
            appliedExposureTimeNs, appliedIso, measuredLumaY, targetLumaY,
            sensorMinExpNs, sensorMaxExpNs, sensorMinIso, sensorMaxIso,
        )
        return pair[0] to pair[1].toInt()
    }

    fun resolveBoundedAutoExposure(
        meteredExposureTimeNs: Long,
        meteredIso: Int,
        expRange: Range<Long>?,
        isoRange: Range<Int>?,
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
        forceResolve: Boolean = false,
    ): Pair<Long, Int>? {
        if (expRange == null || isoRange == null) {
            return null
        }
        return resolveBoundedAutoExposureBounds(
            meteredExposureTimeNs = meteredExposureTimeNs,
            meteredIso = meteredIso,
            sensorMinExpNs = expRange.lower,
            sensorMaxExpNs = expRange.upper,
            sensorMinIso = isoRange.lower,
            sensorMaxIso = isoRange.upper,
            minExposureTimeNs = minExposureTimeNs,
            maxExposureTimeNs = maxExposureTimeNs,
            minIso = minIso,
            maxIso = maxIso,
            forceResolve = forceResolve,
        )
    }

    fun resolveBoundedAutoExposureBounds(
        meteredExposureTimeNs: Long,
        meteredIso: Int,
        sensorMinExpNs: Long,
        sensorMaxExpNs: Long,
        sensorMinIso: Int,
        sensorMaxIso: Int,
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
        forceResolve: Boolean = false,
    ): Pair<Long, Int>? {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val pair = FilmicNativePreviewBridge.resolveBoundedAutoExposureNative(
            meteredExposureTimeNs, meteredIso,
            sensorMinExpNs, sensorMaxExpNs, sensorMinIso, sensorMaxIso,
            minExposureTimeNs, maxExposureTimeNs, minIso, maxIso, forceResolve,
        ) ?: return null
        return pair[0] to pair[1].toInt()
    }

    fun evaluateClampedAeRelease(
        meteredExposureTimeNs: Long,
        meteredIso: Int,
        sensorMinExpNs: Long,
        sensorMaxExpNs: Long,
        sensorMinIso: Int,
        sensorMaxIso: Int,
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
    ): Boolean {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.evaluateClampedAeReleaseNative(
            meteredExposureTimeNs, meteredIso,
            sensorMinExpNs, sensorMaxExpNs, sensorMinIso, sensorMaxIso,
            minExposureTimeNs, maxExposureTimeNs, minIso, maxIso,
        )
    }
}
