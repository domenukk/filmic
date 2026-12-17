package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.TotalCaptureResult
import android.media.Image
import android.util.Log
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/** A negative written into the capture cache. */
data class CachedNegative(val file: File, val kind: NegativeKind) {
    fun toChannelMap(): Map<String, Any?> = mapOf(
        CameraKey.PATH to file.absolutePath,
        CameraKey.KIND to kind.wire,
    )
}

/**
 * Writes captured negatives into `<app cache>/captures`.
 *
 * DNGs go through [RawDngWriter] (lossless Deflate-compressed sensor-native pixels + the
 * Rust-computed orientation and Camera2 calibration tags); hardware JPEGs are stored byte-for-byte.
 */
class CaptureCache(
    cacheRoot: File,
    private val monotonicClockMs: () -> Long = { TimeUnit.NANOSECONDS.toMillis(System.nanoTime()) },
) {
    internal val directory = File(cacheRoot, CAPTURE_SUBDIR)
    private val sequence = AtomicLong(0)
    private val lastRawWriteCompletedMs = AtomicLong(NO_PREVIOUS_RAW_WRITE_MS)

    /**
     * Always stages RAW DNG captures with [NativeDngCompressionMode.FAST_CAPTURE_STAGING] (~15 ms
     * uncompressed write -> instant `Image.close()` and zero inflate cost in Rust decode);
     * archival lossless DNG 1.4 Deflate compression runs asynchronously off-shutter inside
     * `finalize_staged_dng_file`.
     */
    internal fun resolveNextRawCompressionMode(
        isBurst: Boolean,
        hasQueuedCapture: Boolean = false,
        nowElapsedMs: Long = monotonicClockMs(),
    ): NativeDngCompressionMode = selectRawCompressionMode(
        isBurst = isBurst,
        hasQueuedCapture = hasQueuedCapture,
        nowElapsedMs = nowElapsedMs,
        lastRawWriteFinishedElapsedMs = lastRawWriteCompletedMs.get(),
    )

    internal fun recordRawWriteCompleted(completedAtElapsedMs: Long = monotonicClockMs()) {
        lastRawWriteCompletedMs.set(completedAtElapsedMs)
    }

    fun writeDng(
        characteristics: CameraCharacteristics,
        result: TotalCaptureResult,
        image: Image,
        orientation: TiffOrientation,
        physicalCameraId: String? = null,
        compressionMode: NativeDngCompressionMode = NativeDngCompressionMode.ARCHIVAL_LOSSLESS,
        physicalCharacteristicsById: Map<String, CameraCharacteristics> = emptyMap(),
        logicalCharacteristics: CameraCharacteristics = characteristics,
        isMaxResolution: Boolean = false,
    ): CachedNegative {
        val plane = image.planes.firstOrNull()
            ?: throw CameraPluginException.CacheWriteFailed("Sensor RAW image has no planes", null)
        return writeDngFromSnapshot(
            characteristics = characteristics,
            logicalCharacteristics = logicalCharacteristics,
            result = result,
            rawBuffer = plane.buffer,
            width = image.width,
            height = image.height,
            rowStride = plane.rowStride,
            imageFormat = image.format,
            orientation = orientation,
            physicalCameraId = physicalCameraId,
            compressionMode = compressionMode,
            physicalCharacteristicsById = physicalCharacteristicsById,
            isMaxResolution = isMaxResolution,
        )
    }

    internal fun writeDngFromSnapshot(
        characteristics: CameraCharacteristics,
        logicalCharacteristics: CameraCharacteristics = characteristics,
        result: TotalCaptureResult,
        rawBuffer: java.nio.ByteBuffer,
        width: Int,
        height: Int,
        rowStride: Int,
        imageFormat: Int,
        orientation: TiffOrientation,
        physicalCameraId: String? = null,
        compressionMode: NativeDngCompressionMode = NativeDngCompressionMode.ARCHIVAL_LOSSLESS,
        physicalCharacteristicsById: Map<String, CameraCharacteristics> = emptyMap(),
        isMaxResolution: Boolean = false,
    ): CachedNegative {
        val file = allocateFile(NegativeKind.DNG)
        val tempFile = tempSiblingFor(file)
        val activePhysId = RawDngWriter.resolveActivePhysicalCameraId(physicalCameraId, result)
        val effectiveCharacteristics = if (activePhysId != null) {
            physicalCharacteristicsById[activePhysId] ?: characteristics
        } else {
            characteristics
        }
        try {
            RawDngWriter.writeDngFromBuffer(
                outputFile = tempFile,
                characteristics = effectiveCharacteristics,
                logicalCharacteristics = logicalCharacteristics,
                result = result,
                rawBuffer = rawBuffer,
                width = width,
                height = height,
                rowStride = rowStride,
                imageFormat = imageFormat,
                orientation = orientation,
                compressionMode = compressionMode,
                physicalCameraId = activePhysId,
                physicalCharacteristicsById = physicalCharacteristicsById,
                isMaxResolution = isMaxResolution,
            )
        } catch (err: IOException) {
            failWrite(file, "Writing ${file.name} failed: ${err.message}", err, tempFile = tempFile)
        } catch (err: RuntimeException) {
            failWrite(
                file,
                "Native RAW DNG writer rejected ${file.name}: ${err.message}",
                err,
                tempFile = tempFile,
            )
        }
        commitTempFile(tempFile, file)
        recordRawWriteCompleted()
        return CachedNegative(file, NegativeKind.DNG)
    }

    internal fun writeJpegBytes(jpegBytes: ByteArray): CachedNegative = write(NegativeKind.JPEG) { out ->
        out.write(jpegBytes)
    }

    private fun allocateFile(kind: NegativeKind): File {
        if (!directory.isDirectory && !directory.mkdirs()) {
            throw CameraPluginException.CacheWriteFailed("Cannot create $directory", null)
        }
        return File(
            directory,
            "$FILE_PREFIX${System.currentTimeMillis()}_${sequence.incrementAndGet()}${kind.extension}",
        )
    }

    private fun tempSiblingFor(file: File): File = File(directory, "${file.name}$TEMP_SUFFIX")

    private fun commitTempFile(tempFile: File, finalFile: File) {
        if (!tempFile.renameTo(finalFile)) {
            failWrite(
                finalFile,
                "Atomic rename ${tempFile.name} -> ${finalFile.name} failed",
                IOException("renameTo returned false for ${finalFile.name}"),
                tempFile = tempFile,
            )
        }
    }

    internal fun write(kind: NegativeKind, body: (FileOutputStream) -> Unit): CachedNegative {
        val file = allocateFile(kind)
        val tempFile = tempSiblingFor(file)
        try {
            FileOutputStream(tempFile).use { out ->
                body(out)
                out.flush()
                out.fd.sync()
            }
        } catch (err: IOException) {
            failWrite(file, "Writing ${file.name} failed: ${err.message}", err, tempFile = tempFile)
        } catch (err: IllegalArgumentException) {
            failWrite(
                file,
                "Native capture writer rejected ${file.name}: ${err.message}",
                err,
                tempFile = tempFile,
            )
        }
        commitTempFile(tempFile, file)
        return CachedNegative(file, kind)
    }

    private fun failWrite(
        file: File,
        message: String,
        err: Throwable,
        tempFile: File? = null,
    ): Nothing {
        Log.e(TAG, message, err)
        if (tempFile != null) {
            deletePartial(tempFile)
        }
        deletePartial(file)
        throw CameraPluginException.CacheWriteFailed(message, err)
    }

    private fun deletePartial(file: File) {
        if (file.exists() && !file.delete()) {
            Log.e(TAG, "Could not delete partial negative ${file.absolutePath}")
        }
    }

    internal companion object {
        private const val TAG = "FilmicCaptureCache"
        private const val CAPTURE_SUBDIR = "captures"
        private const val FILE_PREFIX = "filmic_"
        private const val TEMP_SUFFIX = ".tmp"
        const val RAPID_RAW_CAPTURE_WINDOW_MS = 1_500L
        const val NO_PREVIOUS_RAW_WRITE_MS = Long.MIN_VALUE

        fun selectRawCompressionMode(
            isBurst: Boolean,
            hasQueuedCapture: Boolean = false,
            nowElapsedMs: Long,
            lastRawWriteFinishedElapsedMs: Long,
        ): NativeDngCompressionMode {
            // Uncompressed staging (~15 ms write, zero inflate cost on immediate Rust develop)
            // eliminates the ~600 ms shutter-release Deflate stall; Rust's background
            // `finalize_staged_dng_file` writes archival lossless DNG 1.4 Deflate off-shutter.
            return NativeDngCompressionMode.FAST_CAPTURE_STAGING
        }
    }
}
