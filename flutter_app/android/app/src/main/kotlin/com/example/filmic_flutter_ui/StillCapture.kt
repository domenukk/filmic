package com.example.filmic_flutter_ui

import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CaptureFailure
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/** Result of one shutter release, sent to Dart as a map. */
data class CapturePayload(
    val tier: CaptureTier,
    val width: Int,
    val height: Int,
    val negatives: List<CachedNegative>,
    val selection: CameraSelection,
    val fallbackReason: String?,
    val exposureLatencyMs: Int = 0,
) {
    fun toChannelMap(): Map<String, Any?> = mapOf(
        CameraKey.TIER to tier.wire,
        CameraKey.WIDTH to width,
        CameraKey.HEIGHT to height,
        CameraKey.DEVICE_MAKE to Build.MANUFACTURER,
        CameraKey.DEVICE_MODEL to Build.MODEL,
        CameraKey.NEGATIVES to negatives.map { it.toChannelMap() },
        CameraKey.SENSOR_ORIENTATION_DEGREES to selection.sensorOrientationDegrees,
        CameraKey.LENS_FACING to selection.lensFacing.wire,
        CameraKey.FALLBACK_REASON to fallbackReason,
        CameraKey.EXPOSURE_LATENCY_MS to exposureLatencyMs,
    )
}

/**
 * Captures full-resolution negatives into the [CaptureCache].
 *
 * RAW is tried first; the only degradation is RAW → hardware JPEG, reported
 * as the JPEG tier with a reason. Preview frames are never returned as photos.
 * Blocking waits run on the caller's thread while Camera2 calls back on
 * [handler], so this must not be called from the handler's looper.
 */
class StillCapture(private val handler: Handler, private val cache: CaptureCache) {

    fun capture(active: ActiveCameraSession, request: StillRequest): CapturePayload =
        executeCapture(active, request, preferZslTemplate = false)

    /**
     * Releases the shutter from the ZSL RAW ring (`S6`), using `TEMPLATE_ZERO_SHUTTER_LAG`
     * when supported by the HAL and recording `exposureLatencyMs`.
     */
    fun releaseFromZslRing(active: ActiveCameraSession, request: StillRequest): CapturePayload =
        executeCapture(active, request, preferZslTemplate = true)

    private fun executeCapture(
        active: ActiveCameraSession,
        request: StillRequest,
        preferZslTemplate: Boolean,
    ): CapturePayload {
        val releaseStartMs = SystemClock.elapsedRealtime()
        val rawReader = active.rawReader
        val rawSpec = active.selection.raw
        if (request.mode.wantsRaw && rawReader != null && rawSpec != null) {
            try {
                return captureRaw(
                    active = active,
                    rawReader = rawReader,
                    rawSpec = rawSpec,
                    request = request,
                    preferZslTemplate = preferZslTemplate,
                    releaseStartMs = releaseStartMs,
                )
            } catch (err: CameraPluginException.CaptureFailed) {
                Log.w(TAG, "RAW_SENSOR capture failed; using the hardware JPEG tier", err)
                return captureJpeg(
                    active,
                    "RAW_SENSOR capture failed (${err.message}); captured hardware JPEG",
                    releaseStartMs,
                )
            } catch (err: CameraPluginException.Timeout) {
                Log.w(TAG, "RAW_SENSOR capture timed out; using the hardware JPEG tier", err)
                return captureJpeg(
                    active,
                    "RAW_SENSOR capture timed out (${err.message}); captured hardware JPEG",
                    releaseStartMs,
                )
            }
        }
        val reason = if (request.mode.wantsRaw) {
            "Camera ${active.selection.cameraId} (${Build.MANUFACTURER} ${Build.MODEL}) has no RAW_SENSOR; " +
                "captured hardware JPEG"
        } else {
            "JPEG capture mode selected"
        }
        return captureJpeg(active, reason, releaseStartMs)
    }

    private fun createStillOrZslBuilder(
        device: CameraDevice,
        preferZslTemplate: Boolean,
    ): CaptureRequest.Builder {
        if (preferZslTemplate) {
            try {
                return device.createCaptureRequest(CameraDevice.TEMPLATE_ZERO_SHUTTER_LAG)
            } catch (_: Exception) {
                // Fall back to TEMPLATE_STILL_CAPTURE when the HAL does not support ZSL template.
            }
        }
        return device.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE)
    }

    private fun captureRaw(
        active: ActiveCameraSession,
        rawReader: ImageReader,
        rawSpec: StillStreamSpec,
        request: StillRequest,
        preferZslTemplate: Boolean,
        releaseStartMs: Long,
    ): CapturePayload {
        val chars = active.selection.characteristics
        val requests = request.mode.evStops.map { evStop ->
            createStillOrZslBuilder(active.device, preferZslTemplate).apply {
                addTarget(rawReader.surface)
                StillRequests.applyRawPurity(this)
                StillRequests.applyExposure(this, chars, request, evStop)
                StillRequests.applyReadout(this, rawSpec.readout)
            }.build()
        }
        val frames = collectRawFrames(active.session, rawReader, requests)
        val exposureLatencyMs = (SystemClock.elapsedRealtime() - releaseStartMs).toInt().coerceAtLeast(0)
        val negatives = try {
            frames.map { frame -> cache.writeDng(chars, frame.result, frame.image, request.orientation) }
        } finally {
            frames.forEach { frame -> frame.image.close() }
        }
        return CapturePayload(
            tier = if (request.mode.isBurst) CaptureTier.RAW_BURST else CaptureTier.RAW16_DNG,
            width = rawSpec.size.width,
            height = rawSpec.size.height,
            negatives = negatives,
            selection = active.selection,
            fallbackReason = null,
            exposureLatencyMs = exposureLatencyMs,
        )
    }

    private class RawFrame(val image: Image, val result: TotalCaptureResult)

    /** Fires [requests] and pairs each RAW image with its capture result by sensor timestamp. */
    private fun collectRawFrames(
        session: CameraCaptureSession,
        rawReader: ImageReader,
        requests: List<CaptureRequest>,
    ): List<RawFrame> {
        val expected = requests.size
        val images = ConcurrentHashMap<Long, Image>()
        val results = ConcurrentHashMap<Long, TotalCaptureResult>()
        val imageLatch = CountDownLatch(expected)
        val resultLatch = CountDownLatch(expected)
        val failure = AtomicReference<String?>(null)
        rawReader.setOnImageAvailableListener({ reader ->
            val image = reader.acquireNextImage()
            if (image != null) {
                images[image.timestamp] = image
                imageLatch.countDown()
            }
        }, handler)
        val callback = object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureCompleted(
                session: CameraCaptureSession,
                request: CaptureRequest,
                result: TotalCaptureResult,
            ) {
                val timestamp = result.get(CaptureResult.SENSOR_TIMESTAMP)
                if (timestamp == null) {
                    failure.set("capture result without SENSOR_TIMESTAMP")
                } else {
                    results[timestamp] = result
                }
                resultLatch.countDown()
            }

            override fun onCaptureFailed(
                session: CameraCaptureSession,
                request: CaptureRequest,
                captureFailure: CaptureFailure,
            ) {
                failure.set("HAL capture failure reason ${captureFailure.reason}")
                releaseLatch(resultLatch)
                releaseLatch(imageLatch)
            }
        }
        try {
            session.captureBurst(requests, callback, handler)
            val timeoutSeconds = CAPTURE_TIMEOUT_SECONDS * expected
            val completed = resultLatch.await(timeoutSeconds, TimeUnit.SECONDS) &&
                imageLatch.await(timeoutSeconds, TimeUnit.SECONDS)
            failure.get()?.let { reason -> throw CameraPluginException.CaptureFailed(reason) }
            if (!completed) {
                throw CameraPluginException.Timeout(
                    "RAW_SENSOR: ${images.size}/$expected images, ${results.size}/$expected results",
                )
            }
            return results.entries.sortedBy { it.key }.map { (timestamp, result) ->
                val image = images.remove(timestamp)
                    ?: throw CameraPluginException.CaptureFailed("No RAW image for sensor timestamp $timestamp")
                RawFrame(image, result)
            }
        } catch (err: CameraPluginException) {
            images.values.forEach { image -> image.close() }
            throw err
        } finally {
            rawReader.setOnImageAvailableListener(null, null)
        }
    }

    private fun captureJpeg(
        active: ActiveCameraSession,
        reason: String,
        releaseStartMs: Long,
    ): CapturePayload {
        val jpegReader = active.jpegReader
        val latch = CountDownLatch(1)
        val captured = AtomicReference<Image?>(null)
        val failure = AtomicReference<String?>(null)
        jpegReader.setOnImageAvailableListener({ reader ->
            val image = reader.acquireLatestImage()
            if (image != null) {
                captured.set(image)
                latch.countDown()
            }
        }, handler)
        val request = active.device.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE).apply {
            addTarget(jpegReader.surface)
            set(CaptureRequest.JPEG_QUALITY, JPEG_QUALITY)
            // Pixels stay sensor-native; Rust bakes the rotation during development.
            set(CaptureRequest.JPEG_ORIENTATION, JPEG_SENSOR_NATIVE_ORIENTATION)
            StillRequests.applyReadout(this, active.selection.jpeg.readout)
        }.build()
        val callback = object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureFailed(
                session: CameraCaptureSession,
                request: CaptureRequest,
                captureFailure: CaptureFailure,
            ) {
                failure.set("HAL capture failure reason ${captureFailure.reason}")
                latch.countDown()
            }
        }
        try {
            active.session.capture(request, callback, handler)
            val completed = latch.await(CAPTURE_TIMEOUT_SECONDS, TimeUnit.SECONDS)
            failure.get()?.let { message -> throw CameraPluginException.CaptureFailed("JPEG: $message") }
            if (!completed) {
                throw CameraPluginException.Timeout("Timed out waiting for the JPEG image")
            }
        } finally {
            jpegReader.setOnImageAvailableListener(null, null)
        }
        val exposureLatencyMs = (SystemClock.elapsedRealtime() - releaseStartMs).toInt().coerceAtLeast(0)
        val image = captured.get() ?: throw CameraPluginException.CaptureFailed("JPEG image missing")
        return image.use { jpeg ->
            CapturePayload(
                tier = CaptureTier.JPEG,
                width = jpeg.width,
                height = jpeg.height,
                negatives = listOf(cache.writeJpeg(jpeg)),
                selection = active.selection,
                fallbackReason = reason,
                exposureLatencyMs = exposureLatencyMs,
            )
        }
    }

    private fun releaseLatch(latch: CountDownLatch) {
        while (latch.count > 0) {
            latch.countDown()
        }
    }

    private companion object {
        const val TAG = "FilmicStillCapture"
        const val CAPTURE_TIMEOUT_SECONDS = 5L
        const val JPEG_QUALITY: Byte = 95
        const val JPEG_SENSOR_NATIVE_ORIENTATION = 0
    }
}
