package co.dmnk.filmic

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.util.concurrent.atomic.AtomicLong

/**
 * Scoped [ContentProvider] that exposes exported Filmic photo, video, DNG, `.cube`, and `.filmic`
 * sidecar files from the app's private cache/files directories as read-only `content://` URIs for
 * `Intent.ACTION_SEND` / `Intent.ACTION_SEND_MULTIPLE` share sheets.
 *
 * Files staged into `cache/shared_exports/` use collision-safe per-share slot subdirectories so
 * concurrent or multi-item shares with identical filenames never overwrite one another while still
 * reporting the clean user-visible basename via [OpenableColumns.DISPLAY_NAME].
 */
class FilmicShareContentProvider : ContentProvider() {

    override fun onCreate(): Boolean = true

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor {
        val file = resolveExistingFileForUri(uri)
        val requestedColumns = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val columnNames = ArrayList<String>(requestedColumns.size)
        val rowValues = ArrayList<Any?>(requestedColumns.size)
        for (column in requestedColumns) {
            when (column) {
                OpenableColumns.DISPLAY_NAME -> {
                    columnNames.add(OpenableColumns.DISPLAY_NAME)
                    rowValues.add(
                        resolveDisplayName(
                            file,
                            uri.getQueryParameter(QUERY_DISPLAY_NAME),
                        ),
                    )
                }
                OpenableColumns.SIZE -> {
                    columnNames.add(OpenableColumns.SIZE)
                    rowValues.add(file.length())
                }
            }
        }
        val cursor = MatrixCursor(columnNames.toTypedArray(), SINGLE_CURSOR_ROW_CAPACITY)
        cursor.addRow(rowValues.toArray())
        return cursor
    }

    override fun getType(uri: Uri): String? =
        try {
            val file = resolveFileForUri(uri)
            if (file.isFile) mimeTypeForFile(file) else null
        } catch (err: FileNotFoundException) {
            Log.d(TAG, "getType missing/invalid URI $uri: ${err.message}")
            null
        } catch (err: SecurityException) {
            Log.w(TAG, "getType rejected URI $uri: ${err.message}")
            null
        } catch (err: IllegalStateException) {
            Log.w(TAG, "getType unavailable for URI $uri: ${err.message}")
            null
        }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != READ_ONLY_MODE) {
            throw SecurityException("FilmicShareContentProvider is read-only (requested mode: $mode)")
        }
        val file = resolveExistingFileForUri(uri)
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    private fun resolveExistingFileForUri(uri: Uri): File {
        val file = resolveFileForUri(uri)
        if (!file.isFile) {
            throw FileNotFoundException("Shared file does not exist: ${uri.path}")
        }
        return file
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? {
        throw UnsupportedOperationException("FilmicShareContentProvider does not support insert")
    }

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int {
        throw UnsupportedOperationException("FilmicShareContentProvider does not support delete")
    }

    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int {
        throw UnsupportedOperationException("FilmicShareContentProvider does not support update")
    }

    private fun resolveFileForUri(uri: Uri): File {
        val ctx = context ?: throw IllegalStateException("ContentProvider context is unavailable")
        return resolveFileFromRoots(allowedRoots(ctx), uri.pathSegments, uri.toString())
    }

    companion object {
        private const val TAG = "FilmicShareProvider"
        private const val AUTHORITY_SUFFIX = ".fileprovider"
        private const val SCHEME_CONTENT = "content"
        internal const val QUERY_DISPLAY_NAME = "displayName"
        private const val READ_ONLY_MODE = "r"
        internal const val ROOT_SHARED_EXPORTS = "shared_exports"
        internal const val ROOT_SHARE_STAGING = "share_staging"
        internal const val ROOT_CACHE = "cache"
        internal const val ROOT_FILES = "files"
        internal const val ROOT_APP_FLUTTER = "app_flutter"
        internal const val ROOT_EXTERNAL_CACHE = "ext_cache"
        internal const val ROOT_EXTERNAL_FILES = "ext_files"
        private const val FLUTTER_DATA_DIR_NAME = "flutter"
        internal const val SHARED_EXPORTS_DIR_NAME = "shared_exports"
        internal const val SHARE_STAGING_DIR_NAME = "filmic_share_staging"
        private const val STAGED_SLOT_PREFIX = "share_"
        private const val FALLBACK_SHARED_FILENAME = "shared_export"
        internal const val STAGED_SHARE_TTL_MS = 6L * 60L * 60L * 1000L
        private const val ALLOWED_ROOTS_INITIAL_CAPACITY = 7
        private const val SINGLE_CURSOR_ROW_CAPACITY = 1
        private const val MIN_URI_PATH_SEGMENTS = 2

        private const val EXT_JPG = "jpg"
        private const val EXT_JPEG = "jpeg"
        private const val EXT_PNG = "png"
        private const val EXT_DNG = "dng"
        private const val EXT_WEBP = "webp"
        private const val EXT_JXL = "jxl"
        private const val EXT_MP4 = "mp4"
        private const val EXT_M4V = "m4v"
        private const val EXT_MOV = "mov"
        private const val EXT_WEBM = "webm"
        private const val EXT_FILMIC = "filmic"
        private const val EXT_JSON = "json"
        private const val EXT_XMP = "xmp"
        private const val EXT_CUBE = "cube"

        internal const val MIME_DNG = "image/x-adobe-dng"
        internal const val MIME_JPEG = "image/jpeg"
        internal const val MIME_PNG = "image/png"
        internal const val MIME_WEBP = "image/webp"
        internal const val MIME_JXL = "image/jxl"
        internal const val MIME_MP4 = "video/mp4"
        internal const val MIME_QUICKTIME = "video/quicktime"
        internal const val MIME_WEBM = "video/webm"
        internal const val MIME_JSON = "application/json"
        internal const val MIME_XMP = "application/rdf+xml"
        internal const val MIME_CUBE = "text/plain"
        internal const val MIME_OCTET_STREAM = "application/octet-stream"

        private const val RIFF_HEADER_BYTES = 12
        private const val FOURCC_BYTES = 4
        private const val WEBP_FOURCC_OFFSET = 8
        private const val RIFF_MAGIC = "RIFF"
        private const val WEBP_MAGIC = "WEBP"
        private val JXL_CONTAINER_MAGIC = byteArrayOf(
            0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87.toByte(), 0x0A,
        )
        private const val JXL_CODESTREAM_1: Byte = 0x0A
        private const val JPEG_SOI_BYTES = 2
        private const val JPEG_SOI_0: Byte = 0xFF.toByte()
        private const val JPEG_SOI_1: Byte = 0xD8.toByte()
        private val stagedShareSequence = AtomicLong(0L)

        fun authorityFor(context: Context): String = "${context.packageName}$AUTHORITY_SUFFIX"

        fun allowedRoots(context: Context): Map<String, File> {
            val roots = LinkedHashMap<String, File>(ALLOWED_ROOTS_INITIAL_CAPACITY)
            roots[ROOT_SHARE_STAGING] = File(context.cacheDir, SHARE_STAGING_DIR_NAME)
            roots[ROOT_SHARED_EXPORTS] = File(context.cacheDir, SHARED_EXPORTS_DIR_NAME)
            roots[ROOT_CACHE] = context.cacheDir
            roots[ROOT_FILES] = context.filesDir
            roots[ROOT_APP_FLUTTER] = context.getDir(FLUTTER_DATA_DIR_NAME, Context.MODE_PRIVATE)
            context.externalCacheDir?.let { roots[ROOT_EXTERNAL_CACHE] = it }
            context.getExternalFilesDir(null)?.let { roots[ROOT_EXTERNAL_FILES] = it }
            return roots
        }

        internal fun resolveFileFromRoots(
            roots: Map<String, File>,
            segments: List<String>,
            uriDescription: String = segments.joinToString("/"),
        ): File {
            if (segments.size < MIN_URI_PATH_SEGMENTS) {
                throw FileNotFoundException("Malformed share URI path: $uriDescription")
            }
            val rootTag = segments[0]
            val relativePath = segments.subList(1, segments.size).joinToString(File.separator)
            val rootDir = roots[rootTag]
                ?: throw FileNotFoundException("Unknown share root '$rootTag' in URI: $uriDescription")
            val rootCanonical = rootDir.canonicalFile
            val candidate = File(rootCanonical, relativePath).canonicalFile
            val rootPrefix = rootCanonical.path + File.separator
            if (candidate.path != rootCanonical.path && !candidate.path.startsWith(rootPrefix)) {
                throw SecurityException("Share URI path escapes root directory: $uriDescription")
            }
            return candidate
        }

        /** Sanitizes a basename into a clean single-component display filename for [OpenableColumns.DISPLAY_NAME]. */
        internal fun sanitizeDisplayFileName(rawName: String): String {
            val trimmed = rawName
                .replace('/', '_')
                .replace('\\', '_')
                .replace('\u0000', '_')
                .trim()
            return if (trimmed.isEmpty() || trimmed == "." || trimmed == "..") {
                FALLBACK_SHARED_FILENAME
            } else {
                trimmed
            }
        }

        /** Clean user-visible filename exposed through [OpenableColumns.DISPLAY_NAME] (free of slot IDs). */
        internal fun resolveDisplayName(file: File, explicitDisplayName: String? = null): String {
            if (!explicitDisplayName.isNullOrBlank()) {
                return sanitizeDisplayFileName(explicitDisplayName)
            }
            return sanitizeDisplayFileName(file.name)
        }

        /** Prunes staged share slot directories older than [maxAgeMs] so cache usage stays bounded. */
        internal fun pruneExpiredStagedShares(
            stagedExportsRoot: File,
            nowEpochMs: Long = System.currentTimeMillis(),
            maxAgeMs: Long = STAGED_SHARE_TTL_MS,
        ): Int {
            val entries = stagedExportsRoot.listFiles() ?: return 0
            var deleted = 0
            for (entry in entries) {
                val ageMs = nowEpochMs - entry.lastModified()
                if (ageMs > maxAgeMs) {
                    val ok = runCatching { entry.deleteRecursively() }
                        .onFailure { Log.d(TAG, "Stale staged share cleanup ignored: ${it.message}") }
                        .getOrDefault(false)
                    if (ok) {
                        deleted += 1
                    }
                }
            }
            return deleted
        }

        /**
         * Copies an external file into a unique per-share slot subdirectory
         * `cache/shared_exports/share_<epochMs>_<seq>/<cleanDisplayName>` so concurrent or
         * multi-item shares with identical filenames never collide while retaining the exact
         * clean user-visible [OpenableColumns.DISPLAY_NAME].
         */
        internal fun stageFileForShare(
            cacheDir: File,
            sourceFile: File,
            nowEpochMs: Long = System.currentTimeMillis(),
        ): Pair<List<String>, File> {
            val canonicalSource = sourceFile.canonicalFile
            val exportsRoot = File(cacheDir.canonicalFile, SHARED_EXPORTS_DIR_NAME).apply { mkdirs() }
            pruneExpiredStagedShares(exportsRoot, nowEpochMs)
            val seq = stagedShareSequence.incrementAndGet()
            val slotName = "$STAGED_SLOT_PREFIX${nowEpochMs}_$seq"
            val slotDir = File(exportsRoot, slotName)
            if (!slotDir.mkdirs() && !slotDir.isDirectory) {
                throw IOException("Cannot create share staging directory: ${slotDir.path}")
            }
            val cleanName = sanitizeDisplayFileName(canonicalSource.name)
            val stagedFile = File(slotDir, cleanName)
            try {
                canonicalSource.copyTo(stagedFile, overwrite = true)
                stagedFile.setLastModified(nowEpochMs)
                slotDir.setLastModified(nowEpochMs)
            } catch (err: Throwable) {
                runCatching { slotDir.deleteRecursively() }
                    .onFailure { delErr -> Log.d(TAG, "Failed cleaning share slot ${slotDir.name}: ${delErr.message}") }
                throw err
            }
            val segments = listOf(ROOT_CACHE, SHARED_EXPORTS_DIR_NAME, slotName, cleanName)
            return segments to stagedFile
        }

        /** Resolves root-relative URI path segments (staging collision-safely when outside [roots]). */
        internal fun resolveSharePathSegments(
            cacheDir: File,
            roots: Map<String, File>,
            file: File,
            nowEpochMs: Long = System.currentTimeMillis(),
        ): List<String> {
            val canonicalTarget = file.canonicalFile
            for ((tag, rootDir) in roots) {
                val canonicalRoot = rootDir.canonicalFile
                val rootPrefix = canonicalRoot.path + File.separator
                if (canonicalTarget.path.startsWith(rootPrefix)) {
                    val rel = canonicalTarget.path.substring(rootPrefix.length)
                    val parts = rel.split(File.separatorChar).filter { it.isNotEmpty() }
                    if (parts.isNotEmpty()) {
                        return listOf(tag) + parts
                    }
                }
            }
            return stageFileForShare(cacheDir, canonicalTarget, nowEpochMs).first
        }

        fun uriForFile(
            context: Context,
            file: File,
            displayName: String? = null,
        ): Uri {
            val segments = resolveSharePathSegments(context.cacheDir, allowedRoots(context), file)
            val builder = Uri.Builder()
                .scheme(SCHEME_CONTENT)
                .authority(authorityFor(context))
            for (segment in segments) {
                builder.appendPath(segment)
            }
            if (!displayName.isNullOrBlank()) {
                builder.appendQueryParameter(QUERY_DISPLAY_NAME, sanitizeDisplayFileName(displayName))
            }
            return builder.build()
        }

        private fun fallbackMimeForPhotoExtension(fallbackExtension: String): String =
            when (fallbackExtension) {
                EXT_WEBP -> MIME_WEBP
                EXT_JXL -> MIME_JXL
                else -> MIME_JPEG
            }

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

        internal fun sniffPhotoMimeType(file: File, fallbackExtension: String): String {
            if (!file.isFile) {
                return fallbackMimeForPhotoExtension(fallbackExtension)
            }
            val header = ByteArray(RIFF_HEADER_BYTES)
            val read = try {
                file.inputStream().use { it.read(header) }
            } catch (err: IOException) {
                Log.w(TAG, "Cannot inspect photo header for ${file.name}", err)
                0
            }
            if (hasJxlMagic(header, read)) {
                return MIME_JXL
            }
            if (read == RIFF_HEADER_BYTES &&
                String(header, 0, FOURCC_BYTES, Charsets.US_ASCII) == RIFF_MAGIC &&
                String(header, WEBP_FOURCC_OFFSET, FOURCC_BYTES, Charsets.US_ASCII) == WEBP_MAGIC
            ) {
                return MIME_WEBP
            }
            if (read >= JPEG_SOI_BYTES && header[0] == JPEG_SOI_0 && header[1] == JPEG_SOI_1) {
                return MIME_JPEG
            }
            return fallbackMimeForPhotoExtension(fallbackExtension)
        }

        fun mimeTypeForFile(file: File): String {
            val ext = file.extension.lowercase()
            return when (ext) {
                EXT_JPG, EXT_JPEG, EXT_WEBP, EXT_JXL -> sniffPhotoMimeType(file, ext)
                EXT_PNG -> MIME_PNG
                EXT_DNG -> MIME_DNG
                EXT_MOV -> MIME_QUICKTIME
                EXT_MP4, EXT_M4V -> MIME_MP4
                EXT_WEBM -> MIME_WEBM
                EXT_FILMIC, EXT_JSON -> MIME_JSON
                EXT_XMP -> MIME_XMP
                EXT_CUBE -> MIME_CUBE
                else -> runCatching { MimeTypeMap.getSingleton()?.getMimeTypeFromExtension(ext) }
                    .onFailure { Log.d(TAG, "MimeTypeMap lookup unavailable for .$ext: ${it.message}") }
                    .getOrNull()
                    ?: MIME_OCTET_STREAM
            }
        }
    }
}
