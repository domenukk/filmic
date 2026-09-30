package com.example.filmic_flutter_ui

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.DngCreator
import android.hardware.camera2.TotalCaptureResult
import android.media.Image
import android.util.Log
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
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
 * DNGs go through [DngCreator] (sensor-native pixels + the Rust-computed
 * orientation tag); hardware JPEGs are stored byte-for-byte.
 */
class CaptureCache(cacheRoot: File) {
    private val directory = File(cacheRoot, CAPTURE_SUBDIR)
    private val sequence = AtomicLong(0)

    fun writeDng(
        characteristics: CameraCharacteristics,
        result: TotalCaptureResult,
        image: Image,
        orientation: TiffOrientation,
    ): CachedNegative = write(NegativeKind.DNG) { out ->
        DngCreator(characteristics, result).use { creator ->
            creator.setOrientation(orientation.exifValue)
            creator.writeImage(out, image)
        }
    }

    fun writeJpeg(image: Image): CachedNegative = write(NegativeKind.JPEG) { out ->
        val buffer = image.planes.first().buffer
        val bytes = ByteArray(buffer.remaining())
        buffer.get(bytes)
        out.write(bytes)
    }

    private fun write(kind: NegativeKind, body: (FileOutputStream) -> Unit): CachedNegative {
        if (!directory.isDirectory && !directory.mkdirs()) {
            throw CameraPluginException.CacheWriteFailed("Cannot create $directory", null)
        }
        val file = File(
            directory,
            "$FILE_PREFIX${System.currentTimeMillis()}_${sequence.incrementAndGet()}${kind.extension}",
        )
        try {
            FileOutputStream(file).use(body)
        } catch (err: IOException) {
            deletePartial(file)
            throw CameraPluginException.CacheWriteFailed("Writing ${file.name} failed: ${err.message}", err)
        } catch (err: IllegalArgumentException) {
            deletePartial(file)
            throw CameraPluginException.CacheWriteFailed("DngCreator rejected ${file.name}: ${err.message}", err)
        }
        return CachedNegative(file, kind)
    }

    private fun deletePartial(file: File) {
        if (file.exists() && !file.delete()) {
            Log.e(TAG, "Could not delete partial negative ${file.absolutePath}")
        }
    }

    private companion object {
        const val TAG = "FilmicCaptureCache"
        const val CAPTURE_SUBDIR = "captures"
        const val FILE_PREFIX = "filmic_"
    }
}
