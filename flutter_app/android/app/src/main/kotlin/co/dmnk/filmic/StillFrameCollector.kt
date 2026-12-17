package co.dmnk.filmic

import android.hardware.camera2.CaptureFailure
import android.hardware.camera2.TotalCaptureResult
import android.media.Image
import android.media.ImageReader
import android.util.Log
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.pow

/**
 * Snapshot of one sensor RAW plane copied into an owned direct [ByteBuffer] so the backing
 * Camera2 [Image] can be returned to its [ImageReader] immediately without starving multi-frame
 * burst/bracket queues (`maxImages`).
 */
internal class CapturedRawSnapshot(
    val timestamp: Long,
    val width: Int,
    val height: Int,
    val rowStride: Int,
    val format: Int,
    val directBuffer: ByteBuffer,
)

/** Clean adapter enabling deterministic JVM unit testing of immediate RAW burst copying and `close()`. */
internal interface RawImageHandle : AutoCloseable {
    val timestamp: Long
    val width: Int
    val height: Int
    val rowStride: Int
    val format: Int
    val planeBuffer: ByteBuffer
    override fun close()
}

private class AndroidRawImageHandle(private val image: Image) : RawImageHandle {
    override val timestamp: Long get() = image.timestamp
    override val width: Int get() = image.width
    override val height: Int get() = image.height
    override val format: Int get() = image.format
    override val rowStride: Int
        get() = image.planes.firstOrNull()?.rowStride
            ?: throw IllegalArgumentException("Sensor RAW image has no planes")
    override val planeBuffer: ByteBuffer
        get() = image.planes.firstOrNull()?.buffer
            ?: throw IllegalArgumentException("Sensor RAW image has no planes")

    override fun close() {
        image.close()
    }
}

/**
 * Burst-safe RAW/JPEG frame snapshot copying, sensor-timestamp pairing, timeout computation,
 * and shared-deadline latch helpers for [StillCapture].
 */
internal object StillFrameCollector {
    private const val TAG = "FilmicStillCapture"
    const val CAPTURE_TIMEOUT_SECONDS = 5L
    private const val EXPOSURE_TIMEOUT_THRESHOLD_SECONDS = 1.0
    private const val MAX_SINGLE_FRAME_TIMEOUT_SECONDS = 40L
    private const val MAX_TOTAL_CAPTURE_TIMEOUT_SECONDS = 60L
    private const val EV_STOP_BASE = 2.0
    const val TIMESTAMP_TOLERANCE_NS = 25_000_000L

    /** Copies [source] bytes into a freshly allocated direct [ByteBuffer] without mutating [source] state. */
    fun copyPlaneToDirectBuffer(
        source: ByteBuffer,
        allocator: (Int) -> ByteBuffer = ByteBuffer::allocateDirect,
    ): ByteBuffer {
        val dup = source.duplicate()
        val byteCount = dup.remaining()
        require(byteCount > 0) { "Sensor RAW plane buffer is empty" }
        val copy = allocator(byteCount)
        copy.clear()
        copy.put(dup)
        copy.flip()
        return copy
    }

    /** Copies [handle]'s RAW plane immediately and guarantees `handle.close()` in `finally`. */
    fun snapshotAndCloseHandle(
        handle: RawImageHandle,
        allocator: (Int) -> ByteBuffer = ByteBuffer::allocateDirect,
    ): CapturedRawSnapshot = try {
        val copied = copyPlaneToDirectBuffer(handle.planeBuffer, allocator)
        CapturedRawSnapshot(
            timestamp = handle.timestamp,
            width = handle.width,
            height = handle.height,
            rowStride = handle.rowStride,
            format = handle.format,
            directBuffer = copied,
        )
    } finally {
        try {
            handle.close()
        } catch (closeErr: Exception) {
            Log.w(TAG, "Failed closing RAW image handle after snapshot copy", closeErr)
        }
    }

    /** Wraps an Android Camera2 [Image] in a [RawImageHandle] for immediate burst copy + close. */
    fun wrapAndroidImage(image: Image): RawImageHandle = AndroidRawImageHandle(image)

    /** Copies hardware JPEG bytes out of [image] and closes [image] immediately in `finally`. */
    fun copyAndCloseJpegImage(image: Image): Triple<Int, Int, ByteArray> = try {
        val plane = image.planes.firstOrNull()
            ?: throw IllegalArgumentException("JPEG image has no planes")
        val dup = plane.buffer.duplicate()
        val bytes = ByteArray(dup.remaining())
        dup.get(bytes)
        Triple(image.width, image.height, bytes)
    } finally {
        try {
            image.close()
        } catch (closeErr: Exception) {
            Log.w(TAG, "Failed closing JPEG image after byte copy", closeErr)
        }
    }

    /**
     * Drains every currently queued RAW frame from [acquireNext], immediately copying bytes and
     * closing each frame in `try/finally` so an [ImageReader] with small `maxImages` never starves
     * across multi-frame bursts or exposure brackets.
     */
    fun drainBurstImagesIntoMap(
        isCollecting: AtomicBoolean,
        acquireNext: () -> RawImageHandle?,
        snapshots: ConcurrentHashMap<Long, CapturedRawSnapshot>,
        imageLatch: CountDownLatch,
        resultLatch: CountDownLatch,
        failure: AtomicReference<String?>,
        allocator: (Int) -> ByteBuffer = ByteBuffer::allocateDirect,
    ) {
        while (true) {
            val handle = try {
                acquireNext()
            } catch (err: IllegalStateException) {
                Log.w(TAG, "Raw reader closed or unavailable while acquiring burst frame", err)
                null
            } ?: break

            if (!isCollecting.get()) {
                try {
                    handle.close()
                } catch (closeErr: Exception) {
                    Log.w(TAG, "Failed closing post-collection RAW frame", closeErr)
                }
                continue
            }
            try {
                val snapshot = snapshotAndCloseHandle(handle, allocator)
                if (isCollecting.get()) {
                    snapshots[snapshot.timestamp] = snapshot
                    imageLatch.countDown()
                }
            } catch (err: Throwable) {
                Log.e(TAG, "Failed snapshotting burst RAW frame: ${err.message}", err)
                failure.compareAndSet(null, "RAW burst snapshot failed: ${err.message ?: err.javaClass.simpleName}")
                releaseLatch(resultLatch)
                releaseLatch(imageLatch)
                return
            }
        }
    }

    /** Pairs capture results with timestamped items (`Image` or [CapturedRawSnapshot]) within 25 ms tolerance. */
    fun <T> pairBySensorTimestamp(
        results: Map<Long, TotalCaptureResult>,
        itemsByTimestamp: ConcurrentHashMap<Long, T>,
    ): List<Pair<T, TotalCaptureResult>> =
        results.entries.sortedBy { it.key }.map { (timestamp, result) ->
            val matched = itemsByTimestamp.remove(timestamp)
                ?: if (results.size == 1 && itemsByTimestamp.size == 1) {
                    val fallbackKey = itemsByTimestamp.keys().nextElement()
                    itemsByTimestamp.remove(fallbackKey)
                } else {
                    val nearestKey = itemsByTimestamp.keys().toList().minByOrNull { abs(it - timestamp) }
                    if (nearestKey != null && abs(nearestKey - timestamp) <= TIMESTAMP_TOLERANCE_NS) {
                        itemsByTimestamp.remove(nearestKey)
                    } else {
                        null
                    }
                }
                ?: throw CameraPluginException.CaptureFailed("No RAW image for sensor timestamp $timestamp")
            matched to result
        }

    fun drainStaleImages(reader: ImageReader) {
        try {
            while (true) {
                val stale = reader.acquireLatestImage() ?: break
                try {
                    stale.close()
                } catch (closeErr: Exception) {
                    Log.w(TAG, "Failed closing stale reader image", closeErr)
                }
            }
        } catch (err: Exception) {
            Log.w(TAG, "ImageReader closed or unavailable while draining stale images", err)
        }
    }

    fun closeAllImages(images: CopyOnWriteArrayList<Image>, logMessage: String) {
        images.forEach { image ->
            try {
                image.close()
            } catch (closeErr: Exception) {
                Log.w(TAG, logMessage, closeErr)
            }
        }
    }

    fun releaseLatch(latch: CountDownLatch) {
        while (latch.count > 0) {
            latch.countDown()
        }
    }

    fun computeCaptureTimeoutSeconds(request: StillRequest, frameCount: Int): Long {
        val safeFrames = frameCount.coerceAtLeast(1)
        val maxEvStop = request.mode.evStops.maxOrNull() ?: 0.0
        val maxExposureSeconds = if (request.shutterSpeedS.isFinite() && request.shutterSpeedS > 0.0) {
            request.shutterSpeedS * EV_STOP_BASE.pow(maxEvStop)
        } else {
            0.0
        }
        val exposureExtraSeconds = if (maxExposureSeconds > EXPOSURE_TIMEOUT_THRESHOLD_SECONDS) {
            ceil(maxExposureSeconds).toLong()
        } else {
            0L
        }
        val perFrameSeconds = (CAPTURE_TIMEOUT_SECONDS + exposureExtraSeconds)
            .coerceAtMost(MAX_SINGLE_FRAME_TIMEOUT_SECONDS)
        return (perFrameSeconds * safeFrames).coerceAtMost(MAX_TOTAL_CAPTURE_TIMEOUT_SECONDS)
    }

    fun describeCaptureFailureReason(reason: Int): String = when (reason) {
        CaptureFailure.REASON_ERROR -> "HAL capture error (REASON_ERROR)"
        CaptureFailure.REASON_FLUSHED -> "capture flushed by session change (REASON_FLUSHED)"
        else -> "HAL capture failure (reason $reason)"
    }

    fun awaitLatchesWithSharedDeadline(
        firstLatch: CountDownLatch,
        secondLatch: CountDownLatch,
        timeoutNanos: Long,
    ): Boolean {
        val boundedNs = timeoutNanos.coerceAtLeast(0L)
        val deadlineNs = System.nanoTime() + boundedNs
        if (!firstLatch.await(boundedNs, TimeUnit.NANOSECONDS)) {
            return false
        }
        val remainingNs = (deadlineNs - System.nanoTime()).coerceAtLeast(0L)
        return secondLatch.await(remainingNs, TimeUnit.NANOSECONDS)
    }
}
