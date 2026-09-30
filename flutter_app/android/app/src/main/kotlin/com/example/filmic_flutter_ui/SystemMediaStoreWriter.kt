package com.example.filmic_flutter_ui

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import java.io.File
import java.io.FileInputStream
import java.io.IOException

/**
 * Writes developed JPEG photos and optional DNG negatives into Android's
 * system gallery (`MediaStore.Images.Media.EXTERNAL_CONTENT_URI`,
 * `RELATIVE_PATH = "DCIM/Filmic"`, `IS_PENDING = 1` while streaming bytes
 * then `0` upon completion) (`S6`).
 */
class SystemMediaStoreWriter(private val context: Context) {

    fun saveToSystemLibrary(
        jpegPath: String,
        basename: String,
        dngPath: String?,
        relativePath: String = DEFAULT_RELATIVE_PATH,
    ): Map<String, Any?> {
        val jpegFile = File(jpegPath)
        if (!jpegFile.isFile) {
            throw CameraPluginException.InvalidArgument("JPEG file does not exist: $jpegPath")
        }
        val cleanStem = basename.trim().ifEmpty {
            throw CameraPluginException.InvalidArgument("basename must not be empty")
        }
        val targetRelativePath = relativePath.trim().ifEmpty { DEFAULT_RELATIVE_PATH }
        val resolver = context.contentResolver

        val jpegUri = writeMediaStoreItem(
            resolver = resolver,
            sourceFile = jpegFile,
            displayName = "$cleanStem.$JPEG_EXTENSION",
            mimeType = MIME_TYPE_JPEG,
            relativePath = targetRelativePath,
        )

        val dngUri = if (!dngPath.isNullOrBlank()) {
            val dngFile = File(dngPath)
            if (!dngFile.isFile) {
                throw CameraPluginException.InvalidArgument("DNG file does not exist: $dngPath")
            }
            writeMediaStoreItem(
                resolver = resolver,
                sourceFile = dngFile,
                displayName = "$cleanStem.$DNG_EXTENSION",
                mimeType = MIME_TYPE_DNG,
                relativePath = targetRelativePath,
            )
        } else {
            null
        }

        return mapOf(
            CameraKey.SAVED to true,
            CameraKey.SAVED_JPEG_URI to jpegUri.toString(),
            CameraKey.SAVED_DNG_URI to dngUri?.toString(),
        )
    }

    private fun writeMediaStoreItem(
        resolver: ContentResolver,
        sourceFile: File,
        displayName: String,
        mimeType: String,
        relativePath: String,
    ): Uri {
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, displayName)
            put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
                put(MediaStore.MediaColumns.IS_PENDING, PENDING_ACTIVE)
            }
        }
        val collectionUri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        val itemUri = resolver.insert(collectionUri, values)
            ?: throw CameraPluginException.CacheWriteFailed(
                "MediaStore rejected insert for $displayName in $relativePath",
                IOException("resolver.insert returned null"),
            )
        try {
            val outputStream = resolver.openOutputStream(itemUri)
                ?: throw IOException("ContentResolver returned null OutputStream for $itemUri")
            outputStream.use { out ->
                FileInputStream(sourceFile).use { input ->
                    input.copyTo(out, COPY_BUFFER_BYTES)
                }
                out.flush()
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val publishValues = ContentValues().apply {
                    put(MediaStore.MediaColumns.IS_PENDING, PENDING_PUBLISHED)
                }
                resolver.update(itemUri, publishValues, null, null)
            }
            return itemUri
        } catch (err: Exception) {
            resolver.delete(itemUri, null, null)
            throw CameraPluginException.CacheWriteFailed(
                "Failed writing $displayName to MediaStore ($relativePath): ${err.message}",
                err,
            )
        }
    }

    companion object {
        const val DEFAULT_RELATIVE_PATH = "DCIM/Filmic"
        const val MIME_TYPE_JPEG = "image/jpeg"
        const val MIME_TYPE_DNG = "image/x-adobe-dng"
        private const val JPEG_EXTENSION = "jpg"
        private const val DNG_EXTENSION = "dng"
        private const val PENDING_ACTIVE = 1
        private const val PENDING_PUBLISHED = 0
        private const val COPY_BUFFER_BYTES = 64 * 1024
    }
}
