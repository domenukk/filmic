package co.dmnk.filmic

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.URI
import java.net.URISyntaxException
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicLong

internal interface ExternalImportTransport {
    fun setHandler(handler: MethodChannel.MethodCallHandler?)
    fun invokeOnExternalFilesOpened(
        payloads: List<Map<String, String>>,
        result: MethodChannel.Result,
    )
}

private class MethodChannelTransport(
    private val methodChannel: MethodChannel,
) : ExternalImportTransport {
    override fun setHandler(handler: MethodChannel.MethodCallHandler?) {
        methodChannel.setMethodCallHandler(handler)
    }

    override fun invokeOnExternalFilesOpened(
        payloads: List<Map<String, String>>,
        result: MethodChannel.Result,
    ) {
        methodChannel.invokeMethod(
            ExternalMediaImportChannel.METHOD_ON_EXTERNAL_FILES_OPENED,
            payloads,
            result,
        )
    }
}

/**
 * Receives external RAW (`.dng`, `.tiff`) and photo (`image/jpeg`, `image/png`, `image/webp`) files opened via Android
 * `Intent.ACTION_VIEW` ("Open with Filmic") or `Intent.ACTION_SEND` / `ACTION_SEND_MULTIPLE`
 * ("Share to Filmic"), stages them into private cache storage, and delivers `{path, fileName}`
 * payloads to Flutter's `file_drop_service_io.dart` for immediate Darkroom development.
 */
class ExternalMediaImportChannel internal constructor(
    private val appContext: Context?,
    private val postToMainThread: (Runnable) -> Unit,
    private val executorFactory: () -> ExecutorService,
    private val onMediaStoreLocationPermissionNeeded: (() -> Unit)? = null,
) : MethodChannel.MethodCallHandler {

    constructor(
        appContext: Context,
        onMediaStoreLocationPermissionNeeded: (() -> Unit)? = null,
    ) : this(
        appContext = appContext,
        postToMainThread = { runnable -> Handler(Looper.getMainLooper()).post(runnable) },
        executorFactory = { createDefaultIoExecutor() },
        onMediaStoreLocationPermissionNeeded = onMediaStoreLocationPermissionNeeded,
    )

    private var transport: ExternalImportTransport? = null
    @Volatile
    private var dartListenerReady = false
    private val pendingPayloads = CopyOnWriteArrayList<Map<String, String>>()
    private val executorLock = Any()
    private var isDetached = false
    private var ioExecutor: ExecutorService? = null

    fun attach(messenger: BinaryMessenger) {
        attachTransport(MethodChannelTransport(MethodChannel(messenger, CHANNEL_NAME)))
    }

    internal fun attachTransport(newTransport: ExternalImportTransport) {
        synchronized(executorLock) {
            isDetached = false
            ensureIoExecutorLocked()
        }
        dartListenerReady = false
        transport?.setHandler(null)
        newTransport.setHandler(this)
        transport = newTransport
    }

    fun detach() {
        dartListenerReady = false
        transport?.setHandler(null)
        transport = null
        val executorToShutdown = synchronized(executorLock) {
            isDetached = true
            ioExecutor.also { ioExecutor = null }
        }
        executorToShutdown?.shutdown()
    }

    fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) {
            return
        }
        val uris = extractSupportedUris(intent)
        if (uris.isEmpty()) {
            return
        }
        enqueueStagingTask {
            val staged = ArrayList<Map<String, String>>(uris.size)
            for (uri in uris) {
                val entry = stageIncomingUri(uri)
                if (entry != null) {
                    staged.add(entry)
                }
            }
            staged
        }
    }

    internal fun enqueueStagingTask(stageBatch: () -> List<Map<String, String>>) {
        val executor = synchronized(executorLock) {
            if (isDetached) null else ensureIoExecutorLocked()
        } ?: return
        try {
            executor.execute {
                val staged = stageBatch()
                if (staged.isEmpty()) {
                    return@execute
                }
                postToMainThread(Runnable { deliverStagedPayloads(staged) })
            }
        } catch (err: RejectedExecutionException) {
            Log.d(TAG, "Ignoring external import task after executor shutdown: ${err.message}")
        }
    }

    private fun deliverStagedPayloads(staged: List<Map<String, String>>) {
        val activeTransport = transport
        if (!dartListenerReady || activeTransport == null) {
            pendingPayloads.addAll(staged)
            return
        }
        activeTransport.invokeOnExternalFilesOpened(
            payloads = staged,
            result = object : MethodChannel.Result {
                override fun success(result: Any?) = Unit

                override fun error(errorCode: String, errorMessage: String?, errorDetails: Any?) {
                    Log.w(
                        TAG,
                        "Dart external import failed ($errorCode: $errorMessage); " +
                            "re-queueing ${staged.size} payload(s)",
                    )
                    pendingPayloads.addAll(staged)
                }

                override fun notImplemented() {
                    Log.w(
                        TAG,
                        "Dart external import handler not implemented; " +
                            "re-queueing ${staged.size} payload(s)",
                    )
                    dartListenerReady = false
                    pendingPayloads.addAll(staged)
                }
            },
        )
    }

    private fun ensureIoExecutorLocked(): ExecutorService {
        val existing = ioExecutor
        if (existing != null && !existing.isShutdown) {
            return existing
        }
        return executorFactory().also { ioExecutor = it }
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            METHOD_CONSUME_PENDING_IMPORTS -> {
                dartListenerReady = true
                val snapshot = ArrayList(pendingPayloads)
                pendingPayloads.clear()
                result.success(snapshot)
            }
            else -> result.notImplemented()
        }
    }

    private fun extractSupportedUris(intent: Intent): List<Uri> {
        val action = intent.action ?: return emptyList()
        val collected = LinkedHashSet<Uri>()
        when (action) {
            Intent.ACTION_VIEW -> {
                val data = intent.data
                if (data != null) {
                    collected.add(data)
                }
            }
            Intent.ACTION_SEND -> {
                val streamUri = IntentCompat.getParcelableExtra(
                    intent,
                    Intent.EXTRA_STREAM,
                    Uri::class.java,
                )
                if (streamUri != null) {
                    collected.add(streamUri)
                }
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val streamUris = IntentCompat.getParcelableArrayListExtra(
                    intent,
                    Intent.EXTRA_STREAM,
                    Uri::class.java,
                )
                if (streamUris != null) {
                    collected.addAll(streamUris.filterNotNull())
                }
            }
            else -> return emptyList()
        }
        val clip = intent.clipData
        if (clip != null && (action == Intent.ACTION_VIEW || action == Intent.ACTION_SEND || action == Intent.ACTION_SEND_MULTIPLE)) {
            for (i in 0 until clip.itemCount) {
                val uri = clip.getItemAt(i)?.uri
                if (uri != null) {
                    collected.add(uri)
                }
            }
        }
        return collected.toList()
    }

    private fun stageIncomingUri(uri: Uri): Map<String, String>? {
        val context = appContext ?: return null
        if (isDisallowedImportUri(uri.scheme, uri.authority, FilmicShareContentProvider.authorityFor(context))) {
            Log.w(TAG, "Rejected disallowed external media URI: $uri")
            return null
        }
        if (isRecipeDeepLinkUri(uri.toString())) {
            return stageDeepLinkPayload(context.cacheDir, uri.toString())
        }
        var stagedFile: File? = null
        return try {
            val displayName = truncateDisplayName(resolveUriDisplayName(context, uri))
            val importsDir = File(context.cacheDir, INCOMING_IMPORTS_DIR).apply { mkdirs() }
            val availableBytes = VideoStorageGuard.queryAvailableBytes(importsDir)
            val declaredSize = queryUriSizeBytes(context, uri)
            if (declaredSize != null && declaredSize > MAX_IMPORT_BYTES) {
                Log.w(TAG, "Rejected external import exceeding max size ($declaredSize > $MAX_IMPORT_BYTES): $uri")
                return null
            }
            val requiredSpace = if (declaredSize != null && declaredSize > 0L) declaredSize else MIN_IMPORT_FREE_BYTES
            if (availableBytes < requiredSpace) {
                Log.w(TAG, "Insufficient storage for external import ($availableBytes < $requiredSpace): $uri")
                return null
            }
            val slot = importSequence.incrementAndGet()
            val targetFile = File(importsDir, "import_${System.currentTimeMillis()}_${slot}_$displayName")
            stagedFile = targetFile
            val input = openIncomingInputStream(context, uri)
                ?: throw IllegalStateException("ContentResolver returned null stream for $uri")
            val copyLimit = minOf(MAX_IMPORT_BYTES, availableBytes)
            input.use { src ->
                targetFile.outputStream().use { dst ->
                    copyBounded(src, dst, copyLimit)
                }
            }
            if (!targetFile.isFile || targetFile.length() <= 0L) {
                targetFile.delete()
                return null
            }
            mapOf(
                KEY_PATH to targetFile.absolutePath,
                KEY_FILE_NAME to displayName,
            )
        } catch (err: Exception) {
            stagedFile?.let { partial ->
                runCatching { partial.delete() }
                    .onFailure { delErr -> Log.d(TAG, "Partial import delete ignored: ${delErr.message}") }
            }
            Log.w(TAG, "Failed to stage external media URI $uri: ${err.message}", err)
            null
        }
    }

    private fun queryUriSizeBytes(context: Context, uri: Uri): Long? =
        try {
            context.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.SIZE),
                null,
                null,
                null,
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (idx >= 0 && !cursor.isNull(idx)) cursor.getLong(idx).takeIf { it >= 0L } else null
                } else {
                    null
                }
            }
        } catch (err: Exception) {
            Log.d(TAG, "Size query unavailable for $uri: ${err.message}")
            null
        }

    private fun openIncomingInputStream(context: Context, uri: Uri): InputStream? {
        val hasMediaLocationPermission = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.ACCESS_MEDIA_LOCATION,
            ) == PackageManager.PERMISSION_GRANTED
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            shouldRequestOriginalMediaLocation(
                sdkInt = Build.VERSION.SDK_INT,
                uriAuthority = uri.authority,
                hasMediaLocationPermission = hasMediaLocationPermission,
            )
        ) {
            try {
                val originalUri = MediaStore.setRequireOriginal(uri)
                val stream = context.contentResolver.openInputStream(originalUri)
                if (stream != null) {
                    return stream
                }
            } catch (err: UnsupportedOperationException) {
                Log.d(TAG, "MediaStore.setRequireOriginal unsupported for $uri; falling back: ${err.message}")
            } catch (err: SecurityException) {
                Log.d(TAG, "MediaStore.setRequireOriginal denied for $uri; falling back: ${err.message}")
            }
        } else if (shouldPromptForMediaLocation(
                sdkInt = Build.VERSION.SDK_INT,
                uriAuthority = uri.authority,
                hasMediaLocationPermission = hasMediaLocationPermission,
            )
        ) {
            onMediaStoreLocationPermissionNeeded?.invoke()
        }
        return context.contentResolver.openInputStream(uri)
    }

    private fun resolveUriDisplayName(context: Context, uri: Uri): String {
        try {
            context.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME),
                null,
                null,
                null,
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) {
                        val name = cursor.getString(idx)?.trim()
                        if (!name.isNullOrEmpty()) {
                            return FilmicShareContentProvider.sanitizeDisplayFileName(name)
                        }
                    }
                }
            }
        } catch (err: Exception) {
            Log.d(TAG, "Display name query unavailable for $uri: ${err.message}")
        }
        val fallback = uri.lastPathSegment?.substringAfterLast('/')?.trim()
        val mime = context.contentResolver.getType(uri)?.lowercase()
        val base = if (!fallback.isNullOrEmpty()) {
            FilmicShareContentProvider.sanitizeDisplayFileName(fallback)
        } else {
            DEFAULT_IMPORT_BASENAME
        }
        if (base.contains('.')) {
            return base
        }
        val ext = resolveFallbackExtensionForMime(mime)
        return "$base$ext"
    }

    companion object {
        private const val TAG = "FilmicExternalImport"
        const val CHANNEL_NAME = "co.dmnk.filmic/external_import"
        internal const val METHOD_CONSUME_PENDING_IMPORTS = "consumePendingImports"
        internal const val METHOD_ON_EXTERNAL_FILES_OPENED = "onExternalFilesOpened"
        internal const val MAX_DEEP_LINK_BYTES = 256 * 1024
        internal const val MAX_IMPORT_BYTES: Long = 2L * 1024L * 1024L * 1024L
        internal const val MAX_DISPLAY_NAME_STEM_UTF8_BYTES = 180
        private const val MAX_PRESERVED_EXTENSION_LENGTH = 16
        private const val MIN_IMPORT_FREE_BYTES: Long = 1024L * 1024L
        private const val COPY_BUFFER_BYTES = 64 * 1024
        private const val UTF8_ONE_BYTE_MAX = 0x7F
        private const val UTF8_TWO_BYTE_MAX = 0x7FF
        private const val UTF8_THREE_BYTE_MAX = 0xFFFF
        private const val UTF8_THREE_BYTES = 3
        private const val UTF8_FOUR_BYTES = 4
        private const val KEY_PATH = "path"
        private const val KEY_FILE_NAME = "fileName"
        private const val SCHEME_FILE = "file"
        private const val SCHEME_HTTPS = "https"
        private const val DEEP_LINK_PREFIX = "filmic://"
        private const val ALLOWED_RECIPE_PATH_PREFIX = "/filmic/app"
        private val ALLOWED_RECIPE_HOSTS = setOf("domenukk.github.io", "dmnk.co")
        private const val QUERY_RECIPE_TOKEN = "recipe="
        private const val QUERY_JSON_TOKEN = "json="
        private const val INCOMING_IMPORTS_DIR = "incoming_imports"
        private const val DEFAULT_IMPORT_BASENAME = "imported_photo"
        private val importSequence = AtomicLong(0L)

        internal fun isDisallowedImportUri(
            scheme: String?,
            authority: String?,
            selfAuthority: String,
        ): Boolean {
            if (scheme?.lowercase() == SCHEME_FILE) {
                return true
            }
            return authority != null && authority == selfAuthority
        }

        internal fun copyBounded(src: InputStream, dst: OutputStream, maxBytes: Long): Long {
            val buffer = ByteArray(COPY_BUFFER_BYTES)
            var total = 0L
            while (true) {
                val read = src.read(buffer)
                if (read < 0) {
                    break
                }
                total += read.toLong()
                if (total > maxBytes) {
                    throw IOException("External import exceeds maximum allowed size ($maxBytes bytes)")
                }
                dst.write(buffer, 0, read)
            }
            return total
        }

        internal fun truncateDisplayName(
            sanitized: String,
            maxStemBytes: Int = MAX_DISPLAY_NAME_STEM_UTF8_BYTES,
        ): String {
            val dotIdx = sanitized.lastIndexOf('.')
            val hasExt = dotIdx > 0 &&
                dotIdx < sanitized.length - 1 &&
                (sanitized.length - dotIdx) <= MAX_PRESERVED_EXTENSION_LENGTH
            val stem = if (hasExt) sanitized.substring(0, dotIdx) else sanitized
            val ext = if (hasExt) sanitized.substring(dotIdx) else ""
            if (stem.toByteArray(Charsets.UTF_8).size <= maxStemBytes) {
                return sanitized
            }
            val sb = StringBuilder()
            var usedBytes = 0
            var idx = 0
            while (idx < stem.length) {
                val codePoint = stem.codePointAt(idx)
                val charCount = Character.charCount(codePoint)
                val cpBytes = when {
                    codePoint <= UTF8_ONE_BYTE_MAX -> 1
                    codePoint <= UTF8_TWO_BYTE_MAX -> 2
                    codePoint <= UTF8_THREE_BYTE_MAX -> UTF8_THREE_BYTES
                    else -> UTF8_FOUR_BYTES
                }
                if (usedBytes + cpBytes > maxStemBytes) {
                    break
                }
                sb.append(stem, idx, idx + charCount)
                usedBytes += cpBytes
                idx += charCount
            }
            val truncatedStem = sb.toString().ifEmpty { DEFAULT_IMPORT_BASENAME }
            return "$truncatedStem$ext"
        }

        internal fun isRecipeDeepLinkUri(rawUri: String): Boolean {
            val trimmed = rawUri.trim()
            val lower = trimmed.lowercase()
            if (lower.startsWith(DEEP_LINK_PREFIX)) {
                return true
            }
            val parsed = try {
                URI(trimmed)
            } catch (err: URISyntaxException) {
                Log.d(TAG, "Ignoring malformed deep link URI: ${err.message}")
                return false
            }
            if (parsed.scheme?.lowercase() != SCHEME_HTTPS) {
                return false
            }
            val host = parsed.host?.lowercase() ?: return false
            if (host !in ALLOWED_RECIPE_HOSTS) {
                return false
            }
            val path = parsed.rawPath ?: return false
            if (path != ALLOWED_RECIPE_PATH_PREFIX && !path.startsWith("$ALLOWED_RECIPE_PATH_PREFIX/")) {
                return false
            }
            val query = parsed.rawQuery?.lowercase() ?: return false
            return query.contains(QUERY_RECIPE_TOKEN) || query.contains(QUERY_JSON_TOKEN)
        }

        internal fun shouldRequestOriginalMediaLocation(
            sdkInt: Int,
            uriAuthority: String?,
            hasMediaLocationPermission: Boolean,
        ): Boolean =
            sdkInt >= Build.VERSION_CODES.Q &&
                uriAuthority == MediaStore.AUTHORITY &&
                hasMediaLocationPermission

        internal fun shouldPromptForMediaLocation(
            sdkInt: Int,
            uriAuthority: String?,
            hasMediaLocationPermission: Boolean,
        ): Boolean =
            sdkInt >= Build.VERSION_CODES.Q &&
                uriAuthority == MediaStore.AUTHORITY &&
                !hasMediaLocationPermission

        internal fun stageDeepLinkPayload(cacheDir: File, rawDeepLink: String): Map<String, String>? {
            val trimmed = rawDeepLink.trim()
            if (!isRecipeDeepLinkUri(trimmed)) {
                return null
            }
            val utf8Bytes = trimmed.toByteArray(Charsets.UTF_8)
            if (utf8Bytes.isEmpty() || utf8Bytes.size > MAX_DEEP_LINK_BYTES) {
                return null
            }
            return try {
                val importsDir = File(cacheDir, INCOMING_IMPORTS_DIR).apply { mkdirs() }
                val slot = importSequence.incrementAndGet()
                val fileName = "deep_link_${System.currentTimeMillis()}_${slot}.filmic"
                val stagedFile = File(importsDir, fileName)
                stagedFile.writeBytes(utf8Bytes)
                mapOf(
                    KEY_PATH to stagedFile.absolutePath,
                    KEY_FILE_NAME to fileName,
                )
            } catch (err: Exception) {
                Log.w(TAG, "Failed staging filmic:// deep link: ${err.message}", err)
                null
            }
        }

        internal fun resolveFallbackExtensionForMime(rawMime: String?): String {
            val mime = rawMime?.lowercase()?.trim() ?: return ".jpg"
            return when {
                mime.contains("filmic") -> ".filmic"
                mime.contains("cube") -> ".cube"
                mime.contains("dng") -> ".dng"
                mime.contains("canon-cr2") || mime.endsWith("/cr2") -> ".cr2"
                mime.contains("canon-cr3") || mime.endsWith("/cr3") -> ".cr3"
                mime.contains("canon-crw") || mime.endsWith("/crw") -> ".crw"
                mime.contains("nikon-nef") || mime.endsWith("/nef") -> ".nef"
                mime.contains("nikon-nrw") || mime.endsWith("/nrw") -> ".nrw"
                mime.contains("sony-arw") || mime.endsWith("/arw") -> ".arw"
                mime.contains("sony-srf") || mime.endsWith("/srf") -> ".srf"
                mime.contains("sony-sr2") || mime.endsWith("/sr2") -> ".sr2"
                mime.contains("olympus-orf") || mime.endsWith("/orf") -> ".orf"
                mime.contains("panasonic-rw2") || mime.contains("panasonic-raw") || mime.endsWith("/rw2") -> ".rw2"
                mime.contains("fuji-raf") || mime.endsWith("/raf") -> ".raf"
                mime.contains("pentax-pef") || mime.endsWith("/pef") -> ".pef"
                mime.contains("samsung-srw") || mime.endsWith("/srw") -> ".srw"
                mime.contains("minolta-mrw") || mime.endsWith("/mrw") -> ".mrw"
                mime.contains("hasselblad-3fr") || mime.endsWith("/3fr") -> ".3fr"
                mime.contains("phaseone-iiq") || mime.endsWith("/iiq") -> ".iiq"
                mime.contains("tiff") || mime.endsWith("/tif") -> ".tif"
                mime.contains("heic") -> ".heic"
                mime.contains("heif") -> ".heif"
                mime.contains("avif") -> ".avif"
                mime.contains("png") -> ".png"
                mime.contains("webp") -> ".webp"
                mime.contains("jxl") -> ".jxl"
                mime.contains("bmp") -> ".bmp"
                mime == "video/quicktime" || mime.endsWith("/mov") -> ".mov"
                mime == "video/x-m4v" || mime.endsWith("/m4v") -> ".m4v"
                mime == "video/webm" || mime.endsWith("/webm") -> ".webm"
                mime.startsWith("video/") -> ".mp4"
                else -> ".jpg"
            }
        }

        private fun createDefaultIoExecutor(): ExecutorService =
            Executors.newSingleThreadExecutor { runnable ->
                Thread(runnable, "filmic-external-import").apply { isDaemon = true }
            }
    }
}
