package co.dmnk.filmic

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.util.Log
import java.io.File
import java.io.FileInputStream
import java.io.IOException
import java.io.OutputStream

internal enum class MediaCollectionKind {
    IMAGES,
    VIDEO,
    DOWNLOADS,
}

internal interface MediaStoreOps {
    fun openTruncatedOutputStream(uriString: String): OutputStream?

    fun insertPendingItem(
        collection: MediaCollectionKind,
        displayName: String,
        mimeType: String,
        relativePath: String,
        capturedAtEpochMs: Long? = null,
    ): String?

    fun openInsertOutputStream(uriString: String): OutputStream?

    fun publishPendingItem(uriString: String)

    fun deleteUri(uriString: String): Int

    /** MIME type of an existing item, or `null` when unknown. */
    fun queryMimeType(uriString: String): String? = null
}

private class ContentResolverMediaStoreOps(
    private val resolver: ContentResolver,
) : MediaStoreOps {
    override fun openTruncatedOutputStream(uriString: String): OutputStream? =
        resolver.openOutputStream(Uri.parse(uriString), MODE_WRITE_TRUNCATE)

    override fun insertPendingItem(
        collection: MediaCollectionKind,
        displayName: String,
        mimeType: String,
        relativePath: String,
        capturedAtEpochMs: Long?,
    ): String? {
        val collectionUri = when (collection) {
            MediaCollectionKind.IMAGES -> MediaStore.Images.Media.EXTERNAL_CONTENT_URI
            MediaCollectionKind.VIDEO -> MediaStore.Video.Media.EXTERNAL_CONTENT_URI
            MediaCollectionKind.DOWNLOADS -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                MediaStore.Downloads.EXTERNAL_CONTENT_URI
            } else {
                MediaStore.Files.getContentUri(EXTERNAL_VOLUME_NAME)
            }
        }
        val columnMap = SystemMediaStoreWriter.buildInsertColumnValues(
            displayName = displayName,
            mimeType = mimeType,
            relativePath = relativePath,
            capturedAtEpochMs = capturedAtEpochMs,
            includeScopedPendingFields = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q,
        )
        return resolver.insert(collectionUri, toContentValues(columnMap))?.toString()
    }

    override fun openInsertOutputStream(uriString: String): OutputStream? =
        resolver.openOutputStream(Uri.parse(uriString))

    override fun publishPendingItem(uriString: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val publishValues = toContentValues(SystemMediaStoreWriter.buildPublishColumnValues())
            resolver.update(Uri.parse(uriString), publishValues, null, null)
        }
    }

    override fun deleteUri(uriString: String): Int =
        resolver.delete(Uri.parse(uriString), null, null)

    override fun queryMimeType(uriString: String): String? =
        try {
            resolver.getType(Uri.parse(uriString))
        } catch (err: SecurityException) {
            Log.w(TAG, "Cannot query MIME type of $uriString", err)
            null
        } catch (err: IllegalArgumentException) {
            Log.w(TAG, "Invalid MediaStore URI when querying MIME type: $uriString", err)
            null
        }

    private fun toContentValues(columns: Map<String, Any>): ContentValues =
        ContentValues().apply {
            for ((key, value) in columns) {
                when (value) {
                    is String -> put(key, value)
                    is Int -> put(key, value)
                    is Long -> put(key, value)
                    else -> throw IllegalArgumentException("Unsupported MediaStore value type for $key")
                }
            }
        }

    companion object {
        private const val TAG = "FilmicMediaStoreWriter"
        private const val MODE_WRITE_TRUNCATE = "wt"
        private const val EXTERNAL_VOLUME_NAME = "external"
    }
}

/**
 * Writes developed JPEG/WebP photos, optional DNG negatives, and MP4 video clips into Android's
 * system gallery (`MediaStore.Images.Media.EXTERNAL_CONTENT_URI` / `MediaStore.Video.Media`,
 * `RELATIVE_PATH = "DCIM/Filmic"`, `IS_PENDING = 1` -> `0`) with `DATE_TAKEN`/`DATE_ADDED`/
 * `DATE_MODIFIED` timestamps, in-place re-save overwrite (`replaceJpegUri` / `replacePhotoUri`),
 * and single-export deletion (`S6`, `S38.2`).
 */
class SystemMediaStoreWriter internal constructor(
    private val ops: MediaStoreOps,
) {
    constructor(context: Context) : this(ContentResolverMediaStoreOps(context.contentResolver))

    fun saveToSystemLibrary(
        jpegPath: String?,
        basename: String,
        dngPath: String?,
        videoPath: String? = null,
        relativePath: String = DEFAULT_RELATIVE_PATH,
        replaceJpegUri: String? = null,
        capturedAtEpochMs: Long? = null,
    ): Map<String, Any?> {
        val cleanStem = basename.trim().ifEmpty {
            throw CameraPluginException.InvalidArgument("basename must not be empty")
        }
        val hasJpeg = !jpegPath.isNullOrBlank()
        val hasDng = !dngPath.isNullOrBlank()
        val hasVideo = !videoPath.isNullOrBlank()
        if (!hasJpeg && !hasDng && !hasVideo) {
            throw CameraPluginException.InvalidArgument(
                "At least one of jpegPath, dngPath, or videoPath must be provided"
            )
        }
        val targetRelativePath = relativePath.trim().ifEmpty { DEFAULT_RELATIVE_PATH }
        val validCapturedAtMs = capturedAtEpochMs?.takeIf { it > 0L }

        val jpegUri = if (!jpegPath.isNullOrBlank()) {
            val photoFile = requireExistingFile(jpegPath, LABEL_PHOTO)
            val (photoExt, photoMime) = developedPhotoExtensionAndMime(photoFile)
            val candidateReplace = replaceJpegUri?.trim()?.takeIf {
                it.startsWith(CONTENT_URI_PREFIX)
            }?.takeIf { uri ->
                // Only overwrite in place when the container type is unchanged (JPEG ↔ WebP
                // switches insert a correctly typed item and delete the old one instead).
                ops.queryMimeType(uri)?.equals(photoMime, ignoreCase = true) ?: true
            }
            val overwrittenUri = if (candidateReplace != null) {
                tryOverwriteExistingItem(candidateReplace, photoFile)
            } else {
                null
            }
            if (overwrittenUri != null) {
                overwrittenUri
            } else {
                val insertedUri = writeMediaStoreItem(
                    collection = MediaCollectionKind.IMAGES,
                    sourceFile = photoFile,
                    displayName = "$cleanStem.$photoExt",
                    mimeType = photoMime,
                    relativePath = targetRelativePath,
                    capturedAtEpochMs = validCapturedAtMs,
                )
                val superseded = replaceJpegUri?.trim()?.takeIf { it.startsWith(CONTENT_URI_PREFIX) }
                if (superseded != null && superseded != insertedUri) {
                    deleteSupersededItemQuietly(superseded)
                }
                insertedUri
            }
        } else {
            null
        }

        val dngUri = if (!dngPath.isNullOrBlank()) {
            val dngFile = requireExistingFile(dngPath, LABEL_DNG)
            val (rawExt, rawMime) = resolveRawNegativeExtensionAndMime(dngFile)
            writeMediaStoreItem(
                collection = MediaCollectionKind.IMAGES,
                sourceFile = dngFile,
                displayName = "$cleanStem.$rawExt",
                mimeType = rawMime,
                relativePath = targetRelativePath,
                capturedAtEpochMs = validCapturedAtMs,
            )
        } else {
            null
        }

        val videoUri = if (!videoPath.isNullOrBlank()) {
            val videoFile = requireExistingFile(videoPath, LABEL_VIDEO)
            val (videoExt, videoMime) = resolveVideoExtensionAndMime(videoFile.name)
            writeMediaStoreItem(
                collection = MediaCollectionKind.VIDEO,
                sourceFile = videoFile,
                displayName = "$cleanStem.$videoExt",
                mimeType = videoMime,
                relativePath = targetRelativePath,
                capturedAtEpochMs = validCapturedAtMs,
            )
        } else {
            null
        }

        val result = mutableMapOf<String, Any?>(
            CameraKey.SAVED to true,
            CameraKey.SAVED_JPEG_URI to jpegUri,
            CameraKey.SAVED_DNG_URI to dngUri,
        )
        if (videoUri != null) {
            result[CameraKey.SAVED_VIDEO_URI] = videoUri
        }
        return result
    }

    fun deleteFromSystemLibrary(uris: List<String>): Int =
        deleteFromSystemLibrary(ops, uris)

    private fun tryOverwriteExistingItem(
        targetUri: String,
        sourceFile: File,
    ): String? =
        try {
            val outputStream = ops.openTruncatedOutputStream(targetUri)
            if (outputStream == null) {
                null
            } else {
                outputStream.use { out ->
                    FileInputStream(sourceFile).use { input ->
                        input.copyTo(out, COPY_BUFFER_BYTES)
                    }
                    out.flush()
                }
                targetUri
            }
        } catch (err: IOException) {
            Log.w(TAG, "In-place overwrite unavailable for $targetUri; falling back to insert", err)
            null
        } catch (err: SecurityException) {
            Log.w(TAG, "Permission denied overwriting $targetUri; falling back to insert", err)
            null
        } catch (err: IllegalArgumentException) {
            Log.w(TAG, "Invalid replaceJpegUri $targetUri; falling back to insert", err)
            null
        }

    private fun deleteSupersededItemQuietly(supersededUri: String) {
        try {
            ops.deleteUri(supersededUri)
        } catch (err: SecurityException) {
            Log.w(TAG, "Permission denied deleting superseded MediaStore item $supersededUri", err)
        } catch (err: IllegalArgumentException) {
            Log.w(TAG, "Invalid superseded MediaStore URI $supersededUri", err)
        } catch (err: Exception) {
            Log.w(TAG, "Failed deleting superseded MediaStore item $supersededUri", err)
        }
    }

    /**
     * Developed photos are JPEG, WebP, or JPEG XL; the container is identified by its magic bytes
     * first, falling back to the filename suffix only when magic bytes are inconclusive.
     */
    internal fun developedPhotoExtensionAndMime(file: File): Pair<String, String> {
        val header = ByteArray(WEBP_MAGIC_BYTES)
        val read = try {
            FileInputStream(file).use { it.read(header) }
        } catch (err: IOException) {
            Log.w(TAG, "Cannot sniff ${file.name}; falling back to extension", err)
            0
        }
        if (hasJxlMagic(header, read)) {
            return JXL_EXTENSION to MIME_TYPE_JXL
        }
        if (read == WEBP_MAGIC_BYTES &&
            String(header, 0, FOURCC_BYTES, Charsets.US_ASCII) == RIFF_MAGIC &&
            String(header, WEBP_FOURCC_OFFSET, FOURCC_BYTES, Charsets.US_ASCII) == WEBP_MAGIC
        ) {
            return WEBP_EXTENSION to MIME_TYPE_WEBP
        }
        if (read >= JPEG_SOI_BYTES && header[0] == JPEG_SOI_0 && header[1] == JPEG_SOI_1) {
            return JPEG_EXTENSION to MIME_TYPE_JPEG
        }
        return resolvePhotoExtensionAndMime(file.name)
    }

    internal fun resolvePhotoExtensionAndMime(fileName: String): Pair<String, String> {
        val lower = fileName.lowercase()
        return when {
            lower.endsWith(".$WEBP_EXTENSION") -> WEBP_EXTENSION to MIME_TYPE_WEBP
            lower.endsWith(".$JXL_EXTENSION") -> JXL_EXTENSION to MIME_TYPE_JXL
            else -> JPEG_EXTENSION to MIME_TYPE_JPEG
        }
    }

    internal fun resolveRawNegativeExtensionAndMime(file: File): Pair<String, String> {
        val header = ByteArray(RAW_MAGIC_SNIFF_BYTES)
        val read = try {
            FileInputStream(file).use { it.read(header) }
        } catch (err: IOException) {
            Log.w(TAG, "Cannot sniff RAW negative ${file.name}; falling back to extension", err)
            0
        }
        if (read >= FUJI_RAF_MAGIC.length &&
            String(header, 0, FUJI_RAF_MAGIC.length, Charsets.US_ASCII) == FUJI_RAF_MAGIC
        ) {
            return RAF_EXTENSION to MIME_TYPE_RAF
        }
        if (read >= FOURCC_BYTES) {
            val fourCc = String(header, 0, FOURCC_BYTES, Charsets.ISO_8859_1)
            if (fourCc == OLYMPUS_IIRO_MAGIC || fourCc == OLYMPUS_IIRS_MAGIC || fourCc == OLYMPUS_MMOR_MAGIC) {
                return ORF_EXTENSION to MIME_TYPE_ORF
            }
            if (fourCc == PANASONIC_RW2_MAGIC) {
                return RW2_EXTENSION to MIME_TYPE_RW2
            }
        }
        if (read >= CANON_CR2_SIG_END &&
            String(header, 0, FOURCC_BYTES, Charsets.ISO_8859_1) == TIFF_LE_MAGIC &&
            header[CANON_CR2_SIG_OFFSET] == 'C'.code.toByte() &&
            header[CANON_CR2_SIG_OFFSET + 1] == 'R'.code.toByte()
        ) {
            return CR2_EXTENSION to MIME_TYPE_CR2
        }
        val lower = file.name.lowercase()
        return when {
            lower.endsWith(".$CR2_EXTENSION") -> CR2_EXTENSION to MIME_TYPE_CR2
            lower.endsWith(".$NEF_EXTENSION") -> NEF_EXTENSION to MIME_TYPE_NEF
            lower.endsWith(".$ARW_EXTENSION") -> ARW_EXTENSION to MIME_TYPE_ARW
            lower.endsWith(".$ORF_EXTENSION") -> ORF_EXTENSION to MIME_TYPE_ORF
            lower.endsWith(".$RW2_EXTENSION") -> RW2_EXTENSION to MIME_TYPE_RW2
            lower.endsWith(".$RAF_EXTENSION") -> RAF_EXTENSION to MIME_TYPE_RAF
            lower.endsWith(".$PEF_EXTENSION") -> PEF_EXTENSION to MIME_TYPE_PEF
            lower.endsWith(".$SRW_EXTENSION") -> SRW_EXTENSION to MIME_TYPE_SRW
            else -> DNG_EXTENSION to MIME_TYPE_DNG
        }
    }

    internal fun resolveVideoExtensionAndMime(fileName: String): Pair<String, String> {
        val lower = fileName.lowercase()
        return when {
            lower.endsWith(".$MOV_EXTENSION") -> MOV_EXTENSION to MIME_TYPE_QUICKTIME
            lower.endsWith(".$WEBM_EXTENSION") -> WEBM_EXTENSION to MIME_TYPE_WEBM
            else -> MP4_EXTENSION to MIME_TYPE_MP4
        }
    }

    private fun requireExistingFile(path: String, label: String): File {
        val file = File(path)
        if (!file.isFile) {
            throw CameraPluginException.InvalidArgument("$label file does not exist: $path")
        }
        return file
    }

    private fun writeMediaStoreItem(
        collection: MediaCollectionKind,
        sourceFile: File,
        displayName: String,
        mimeType: String,
        relativePath: String,
        capturedAtEpochMs: Long?,
    ): String {
        val itemUri = insertWithJxlDownloadsFallback(
            collection = collection,
            displayName = displayName,
            mimeType = mimeType,
            relativePath = relativePath,
            capturedAtEpochMs = capturedAtEpochMs,
        ) ?: throw CameraPluginException.MediaStoreWriteFailed(
            "MediaStore rejected insert for $displayName in $relativePath",
            IOException("insertPendingItem returned null"),
        )
        try {
            val outputStream = ops.openInsertOutputStream(itemUri)
                ?: throw IOException("ContentResolver returned null OutputStream for $itemUri")
            outputStream.use { out ->
                FileInputStream(sourceFile).use { input ->
                    input.copyTo(out, COPY_BUFFER_BYTES)
                }
                out.flush()
            }
            ops.publishPendingItem(itemUri)
            return itemUri
        } catch (err: Exception) {
            try {
                ops.deleteUri(itemUri)
            } catch (deleteErr: Exception) {
                Log.w(TAG, "Failed to delete aborted MediaStore item $itemUri", deleteErr)
            }
            throw CameraPluginException.MediaStoreWriteFailed(
                "Failed writing $displayName to MediaStore ($relativePath): ${err.message}",
                err,
            )
        }
    }

    /**
     * Inserts into `MediaStore.Images` (`DCIM/Filmic`) first so Android releases with native
     * `image/jxl` `MediaProvider` support index JPEG XL directly in the Photos gallery, falling
     * back cleanly to `MediaStore.Downloads` (`Download/Filmic`) on Android releases where
     * `MediaStore.Images` throws `IllegalArgumentException("Unsupported MIME type image/jxl")`.
     */
    private fun insertWithJxlDownloadsFallback(
        collection: MediaCollectionKind,
        displayName: String,
        mimeType: String,
        relativePath: String,
        capturedAtEpochMs: Long?,
    ): String? =
        try {
            ops.insertPendingItem(
                collection = collection,
                displayName = displayName,
                mimeType = mimeType,
                relativePath = relativePath,
                capturedAtEpochMs = capturedAtEpochMs,
            )
        } catch (err: IllegalArgumentException) {
            if (collection == MediaCollectionKind.IMAGES &&
                (mimeType == MIME_TYPE_JXL || isVendorRawFallbackMime(mimeType))
            ) {
                Log.w(
                    TAG,
                    "MediaStore.Images rejected $mimeType for $displayName; exporting to $DEFAULT_DOWNLOADS_RELATIVE_PATH",
                    err,
                )
                ops.insertPendingItem(
                    collection = MediaCollectionKind.DOWNLOADS,
                    displayName = displayName,
                    mimeType = mimeType,
                    relativePath = DEFAULT_DOWNLOADS_RELATIVE_PATH,
                    capturedAtEpochMs = capturedAtEpochMs,
                )
            } else {
                throw err
            }
        }

    companion object {
        private const val TAG = "FilmicMediaStoreWriter"
        const val CONTENT_URI_PREFIX = "content://"
        const val DEFAULT_RELATIVE_PATH = "DCIM/Filmic"
        const val DEFAULT_DOWNLOADS_RELATIVE_PATH = "Download/Filmic"
        const val MIME_TYPE_JPEG = "image/jpeg"
        const val MIME_TYPE_WEBP = "image/webp"
        const val MIME_TYPE_JXL = "image/jxl"
        const val MIME_TYPE_DNG = "image/x-adobe-dng"
        const val MIME_TYPE_CR2 = "image/x-canon-cr2"
        const val MIME_TYPE_NEF = "image/x-nikon-nef"
        const val MIME_TYPE_ARW = "image/x-sony-arw"
        const val MIME_TYPE_ORF = "image/x-olympus-orf"
        const val MIME_TYPE_RW2 = "image/x-panasonic-rw2"
        const val MIME_TYPE_RAF = "image/x-fuji-raf"
        const val MIME_TYPE_PEF = "image/x-pentax-pef"
        const val MIME_TYPE_SRW = "image/x-samsung-srw"
        const val MIME_TYPE_MP4 = "video/mp4"
        const val MIME_TYPE_QUICKTIME = "video/quicktime"
        const val MIME_TYPE_WEBM = "video/webm"
        private const val LABEL_PHOTO = "Photo"
        private const val LABEL_DNG = "DNG"
        private const val LABEL_VIDEO = "Video"
        private const val JPEG_EXTENSION = "jpg"
        private const val WEBP_EXTENSION = "webp"
        private const val JXL_EXTENSION = "jxl"
        private const val DNG_EXTENSION = "dng"
        private const val CR2_EXTENSION = "cr2"
        private const val NEF_EXTENSION = "nef"
        private const val ARW_EXTENSION = "arw"
        private const val ORF_EXTENSION = "orf"
        private const val RW2_EXTENSION = "rw2"
        private const val RAF_EXTENSION = "raf"
        private const val PEF_EXTENSION = "pef"
        private const val SRW_EXTENSION = "srw"
        private const val RAW_MAGIC_SNIFF_BYTES = 16
        private const val FUJI_RAF_MAGIC = "FUJIFILMCCD-RAW "
        private const val OLYMPUS_IIRO_MAGIC = "IIRO"
        private const val OLYMPUS_IIRS_MAGIC = "IIRS"
        private const val OLYMPUS_MMOR_MAGIC = "MMOR"
        private const val PANASONIC_RW2_MAGIC = "IIU\u0000"
        private const val TIFF_LE_MAGIC = "II*\u0000"
        private const val CANON_CR2_SIG_OFFSET = 8
        private const val CANON_CR2_SIG_END = 10

        private fun isVendorRawFallbackMime(mimeType: String): Boolean =
            mimeType == MIME_TYPE_CR2 ||
                mimeType == MIME_TYPE_NEF ||
                mimeType == MIME_TYPE_ARW ||
                mimeType == MIME_TYPE_ORF ||
                mimeType == MIME_TYPE_RW2 ||
                mimeType == MIME_TYPE_RAF ||
                mimeType == MIME_TYPE_PEF ||
                mimeType == MIME_TYPE_SRW
        private const val WEBP_MAGIC_BYTES = 12
        private const val FOURCC_BYTES = 4
        private const val WEBP_FOURCC_OFFSET = 8
        private const val RIFF_MAGIC = "RIFF"
        private const val WEBP_MAGIC = "WEBP"
        private const val JPEG_SOI_BYTES = 2
        private const val JPEG_SOI_0: Byte = 0xFF.toByte()
        private const val JPEG_SOI_1: Byte = 0xD8.toByte()
        private const val JXL_CODESTREAM_1: Byte = 0x0A
        private val JXL_CONTAINER_MAGIC = byteArrayOf(
            0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87.toByte(), 0x0A,
        )

        private fun hasJxlMagic(header: ByteArray, read: Int): Boolean {
            if (read >= JPEG_SOI_BYTES && header[0] == JPEG_SOI_0 && header[1] == JXL_CODESTREAM_1) {
                return true
            }
            if (read < JXL_CONTAINER_MAGIC.size) {
                return false
            }
            for (i in JXL_CONTAINER_MAGIC.indices) {
                if (header[i] != JXL_CONTAINER_MAGIC[i]) {
                    return false
                }
            }
            return true
        }
        private const val MP4_EXTENSION = "mp4"
        private const val MOV_EXTENSION = "mov"
        private const val WEBM_EXTENSION = "webm"
        private const val COPY_BUFFER_BYTES = 64 * 1024
        internal const val PENDING_ACTIVE = 1
        internal const val PENDING_PUBLISHED = 0
        private const val MILLIS_PER_SECOND = 1_000L
        /** Matches `MediaStore.MediaColumns.DATE_TAKEN` ("datetaken") across API levels. */
        internal const val DATE_TAKEN_COLUMN = "datetaken"

        /**
         * Builds the initial `insert(...)` column map while `IS_PENDING = 1` (the only lifecycle
         * phase where Android 14/15 `MediaProvider` accepts `datetaken` / `date_added` /
         * `date_modified` without logging `Ignoring mutation of ...`).
         */
        internal fun buildInsertColumnValues(
            displayName: String,
            mimeType: String,
            relativePath: String,
            capturedAtEpochMs: Long?,
            includeScopedPendingFields: Boolean = true,
        ): Map<String, Any> {
            val columns = LinkedHashMap<String, Any>()
            columns[MediaStore.MediaColumns.DISPLAY_NAME] = displayName
            columns[MediaStore.MediaColumns.MIME_TYPE] = mimeType
            if (capturedAtEpochMs != null && capturedAtEpochMs > 0L) {
                val epochSeconds = capturedAtEpochMs / MILLIS_PER_SECOND
                columns[DATE_TAKEN_COLUMN] = capturedAtEpochMs
                columns[MediaStore.MediaColumns.DATE_ADDED] = epochSeconds
                columns[MediaStore.MediaColumns.DATE_MODIFIED] = epochSeconds
            }
            if (includeScopedPendingFields) {
                columns[MediaStore.MediaColumns.RELATIVE_PATH] = relativePath
                columns[MediaStore.MediaColumns.IS_PENDING] = PENDING_ACTIVE
            }
            return columns
        }

        /**
         * Builds the post-write publish `update(...)` column map: strictly `IS_PENDING = 0` so
         * `MediaProvider` never logs `Ignoring mutation of date_modified / datetaken / date_added`.
         */
        internal fun buildPublishColumnValues(): Map<String, Any> =
            mapOf(MediaStore.MediaColumns.IS_PENDING to PENDING_PUBLISHED)

        fun deleteFromSystemLibrary(context: Context, uris: List<String>): Int =
            deleteFromSystemLibrary(ContentResolverMediaStoreOps(context.contentResolver), uris)

        internal fun deleteFromSystemLibrary(ops: MediaStoreOps, uris: List<String>): Int {
            var deletedCount = 0
            val seen = LinkedHashSet<String>()
            for (rawUri in uris) {
                val trimmed = rawUri.trim()
                if (!trimmed.startsWith(CONTENT_URI_PREFIX) || !seen.add(trimmed)) {
                    continue
                }
                try {
                    val rows = ops.deleteUri(trimmed)
                    if (rows > 0) {
                        deletedCount += rows
                    }
                } catch (err: SecurityException) {
                    Log.w(TAG, "Permission denied deleting MediaStore URI $trimmed", err)
                } catch (err: IllegalArgumentException) {
                    Log.w(TAG, "Invalid MediaStore URI $trimmed", err)
                }
            }
            return deletedCount
        }
    }
}
