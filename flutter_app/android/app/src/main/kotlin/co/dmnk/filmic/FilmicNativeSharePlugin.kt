package co.dmnk.filmic

import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException

/**
 * Android MethodChannel handler for `co.dmnk.filmic/camera` native share sheet operations
 * (`shareFiles` and `shareText`), matching the iOS and macOS `FilmicNativeSharePlugin` contract.
 */
class FilmicNativeSharePlugin(
    private val appContext: Context,
    private var activity: Activity?,
) : MethodChannel.MethodCallHandler {

    private var channel: MethodChannel? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val executorLock = Any()
    private var shareExecutor: ExecutorService? = null
    @Volatile
    private var isDetached = false

    fun attach(messenger: BinaryMessenger) {
        synchronized(executorLock) {
            isDetached = false
            ensureShareExecutorLocked()
        }
        val methodChannel = MethodChannel(messenger, CHANNEL_NAME)
        methodChannel.setMethodCallHandler(this)
        channel = methodChannel
    }

    fun setActivity(currentActivity: Activity?) {
        activity = currentActivity
    }

    fun detach() {
        channel?.setMethodCallHandler(null)
        channel = null
        activity = null
        val toShutdown = synchronized(executorLock) {
            isDetached = true
            shareExecutor.also { shareExecutor = null }
        }
        toShutdown?.shutdown()
    }

    private fun ensureShareExecutorLocked(): ExecutorService {
        val existing = shareExecutor
        if (existing != null && !existing.isShutdown) {
            return existing
        }
        return Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, SHARE_THREAD_NAME).apply { isDaemon = true }
        }.also { shareExecutor = it }
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            CameraChannelContract.METHOD_SHARE_FILES -> handleShareFiles(call, result)
            CameraChannelContract.METHOD_SHARE_TEXT -> handleShareText(call, result)
            else -> result.notImplemented()
        }
    }

    private fun handleShareFiles(call: MethodCall, result: MethodChannel.Result) {
        val rawPaths = call.argument<List<*>>(CameraChannelContract.ARG_PATHS)
        val paths = rawPaths
            ?.mapNotNull { it as? String }
            ?.filter { it.isNotBlank() }
            ?: emptyList()
        if (paths.isEmpty()) {
            result.error(ERR_INVALID_ARGS, "Non-empty file paths required for shareFiles", null)
            return
        }
        val rawDisplayNames = call.argument<List<*>>(CameraChannelContract.ARG_DISPLAY_NAMES)
        val displayNames = rawDisplayNames?.map { (it as? String)?.takeIf { s -> s.isNotBlank() } }
        val subject = call.argument<String>(CameraChannelContract.ARG_SUBJECT)
        val text = call.argument<String>(CameraChannelContract.ARG_TEXT)
        val executor = synchronized(executorLock) {
            if (isDetached) null else ensureShareExecutorLocked()
        }
        if (executor == null) {
            result.error(ERR_SHARE_FAILED, "Share plugin is detached", null)
            return
        }
        try {
            executor.execute {
                try {
                    val existingEntries = paths.mapIndexedNotNull { idx, rawPath ->
                        val file = File(rawPath)
                        if (file.exists() && file.isFile) {
                            file to displayNames?.getOrNull(idx)
                        } else {
                            null
                        }
                    }
                    if (existingEntries.isEmpty()) {
                        postIfAttached {
                            result.error(ERR_FILE_NOT_FOUND, "None of the requested files exist on disk", null)
                        }
                        return@execute
                    }
                    val uris = ArrayList<Uri>(existingEntries.size)
                    for ((file, explicitName) in existingEntries) {
                        uris.add(FilmicShareContentProvider.uriForFile(appContext, file, explicitName))
                    }
                    val distinctMimeTypes = existingEntries
                        .map { (file, _) -> FilmicShareContentProvider.mimeTypeForFile(file) }
                        .distinct()
                    val mimeType = resolveShareMimeType(distinctMimeTypes)
                    val sendIntent = if (uris.size == 1) {
                        Intent(Intent.ACTION_SEND).apply {
                            type = mimeType
                            putExtra(Intent.EXTRA_STREAM, uris[0])
                        }
                    } else {
                        Intent(Intent.ACTION_SEND_MULTIPLE).apply {
                            type = mimeType
                            putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
                        }
                    }
                    if (!subject.isNullOrBlank()) {
                        sendIntent.putExtra(Intent.EXTRA_SUBJECT, subject)
                    }
                    if (!text.isNullOrBlank()) {
                        sendIntent.putExtra(Intent.EXTRA_TEXT, text)
                    }
                    sendIntent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    val clipDescription = ClipDescription(
                        subject ?: DEFAULT_CLIP_LABEL,
                        distinctMimeTypes.toTypedArray(),
                    )
                    val clipData = ClipData(clipDescription, ClipData.Item(uris[0]))
                    for (i in 1 until uris.size) {
                        clipData.addItem(ClipData.Item(uris[i]))
                    }
                    sendIntent.clipData = clipData
                    postIfAttached {
                        try {
                            launchChooser(sendIntent, subject)
                            result.success(true)
                        } catch (launchErr: Exception) {
                            Log.w(TAG, "shareFiles chooser failed: ${launchErr.message}", launchErr)
                            result.error(ERR_SHARE_FAILED, launchErr.message ?: "Failed to launch share sheet", null)
                        }
                    }
                } catch (err: Exception) {
                    Log.w(TAG, "shareFiles failed: ${err.message}", err)
                    postIfAttached {
                        result.error(ERR_SHARE_FAILED, err.message ?: "Failed to launch share sheet", null)
                    }
                }
            }
        } catch (err: RejectedExecutionException) {
            Log.w(TAG, "shareFiles rejected during shutdown: ${err.message}", err)
            result.error(ERR_SHARE_FAILED, "Share plugin is shutting down", null)
        }
    }

    private fun postIfAttached(action: () -> Unit) {
        if (isDetached) return
        mainHandler.post {
            if (!isDetached) {
                action()
            }
        }
    }

    private fun handleShareText(call: MethodCall, result: MethodChannel.Result) {
        val text = call.argument<String>(CameraChannelContract.ARG_TEXT)?.trim() ?: ""
        if (text.isEmpty()) {
            result.error(ERR_INVALID_ARGS, "Non-empty text required for shareText", null)
            return
        }
        val subject = call.argument<String>(CameraChannelContract.ARG_SUBJECT)
        try {
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = MIME_TEXT_PLAIN
                putExtra(Intent.EXTRA_TEXT, text)
                if (!subject.isNullOrBlank()) {
                    putExtra(Intent.EXTRA_SUBJECT, subject)
                }
            }
            launchChooser(sendIntent, subject)
            result.success(true)
        } catch (err: Exception) {
            Log.w(TAG, "shareText failed: ${err.message}", err)
            result.error(ERR_SHARE_FAILED, err.message ?: "Failed to launch text share sheet", null)
        }
    }

    private fun launchChooser(sendIntent: Intent, title: String?) {
        val chooser = Intent.createChooser(sendIntent, title).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            if (sendIntent.clipData != null) {
                clipData = sendIntent.clipData
            }
        }
        val hostActivity = activity
        if (hostActivity != null && !hostActivity.isFinishing && !hostActivity.isDestroyed) {
            hostActivity.startActivity(chooser)
        } else {
            chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            appContext.startActivity(chooser)
        }
    }

    private fun resolveShareMimeType(allMimeTypes: List<String>): String {
        val primaryMediaMimeTypes = allMimeTypes.filter {
            it.startsWith(MIME_PREFIX_IMAGE) || it.startsWith(MIME_PREFIX_VIDEO)
        }
        val mimeTypes = primaryMediaMimeTypes.ifEmpty { allMimeTypes }
        if (mimeTypes.size == 1) {
            return mimeTypes[0]
        }
        val prefixes = mimeTypes.map { it.substringBefore(MIME_SEPARATOR) }.distinct()
        return if (prefixes.size == 1) "${prefixes[0]}$MIME_SUBTYPE_WILDCARD" else MIME_WILDCARD_ALL
    }

    companion object {
        private const val TAG = "FilmicNativeShare"
        private const val SHARE_THREAD_NAME = "filmic-native-share"
        const val CHANNEL_NAME = CameraChannelContract.SHARE_CHANNEL
        private const val DEFAULT_CLIP_LABEL = "Filmic"
        private const val MIME_TEXT_PLAIN = "text/plain"
        private const val MIME_PREFIX_IMAGE = "image/"
        private const val MIME_PREFIX_VIDEO = "video/"
        private const val MIME_SEPARATOR = '/'
        private const val MIME_SUBTYPE_WILDCARD = "/*"
        private const val MIME_WILDCARD_ALL = "*/*"
        private const val ERR_INVALID_ARGS = "INVALID_ARGUMENTS"
        private const val ERR_FILE_NOT_FOUND = "FILE_NOT_FOUND"
        private const val ERR_SHARE_FAILED = "SHARE_FAILED"
    }
}
