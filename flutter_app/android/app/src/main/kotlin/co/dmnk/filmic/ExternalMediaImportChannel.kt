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
import java.io.InputStream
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
        if (isRecipeDeepLinkUri(uri.toString())) {
            return stageDeepLinkPayload(context.cacheDir, uri.toString())
        }
        return try {
            val displayName = resolveUriDisplayName(context, uri)
            val importsDir = File(context.cacheDir, INCOMING_IMPORTS_DIR).apply { mkdirs() }
            val slot = importSequence.incrementAndGet()
            val stagedFile = File(importsDir, "import_${System.currentTimeMillis()}_${slot}_$displayName")
            val input = openIncomingInputStream(context, uri)
                ?: throw IllegalStateException("ContentResolver returned null stream for $uri")
            input.use { src ->
                stagedFile.outputStream().use { dst ->
                    src.copyTo(dst)
                }
            }
            if (!stagedFile.isFile || stagedFile.length() <= 0L) {
                stagedFile.delete()
                return null
            }
            mapOf(
                KEY_PATH to stagedFile.absolutePath,
                KEY_FILE_NAME to displayName,
            )
        } catch (err: Exception) {
            Log.w(TAG, "Failed to stage external media URI $uri: ${err.message}", err)
            null
        }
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
        private const val KEY_PATH = "path"
        private const val KEY_FILE_NAME = "fileName"
        private const val DEEP_LINK_PREFIX = "filmic://"
        private const val HTTPS_SCHEME_PREFIX = "https://"
        private const val HTTP_SCHEME_PREFIX = "http://"
        private const val QUERY_RECIPE_TOKEN = "recipe="
        private const val QUERY_JSON_TOKEN = "json="
        private const val INCOMING_IMPORTS_DIR = "incoming_imports"
        private const val DEFAULT_IMPORT_BASENAME = "imported_photo"
        private val importSequence = AtomicLong(0L)

        internal fun isRecipeDeepLinkUri(rawUri: String): Boolean {
            val trimmed = rawUri.trim()
            val lower = trimmed.lowercase()
            if (lower.startsWith(DEEP_LINK_PREFIX)) {
                return true
            }
            if (!lower.startsWith(HTTPS_SCHEME_PREFIX) && !lower.startsWith(HTTP_SCHEME_PREFIX)) {
                return false
            }
            val queryIdx = lower.indexOf('?')
            if (queryIdx < 0 || queryIdx + 1 >= lower.length) {
                return false
            }
            val query = lower.substring(queryIdx + 1).substringBefore('#')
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
