package co.dmnk.filmic

import java.io.File
import java.io.IOException

/**
 * Folder a recorded clip is written to (`S7b`).
 *
 * Dart asks for a persistent folder inside the app's private storage (the roll), because Log
 * and SDR originals are kept for grading in post and must not live in the cache, which Android
 * may clear under storage pressure. Without a request, clips stay in [fallback].
 */
internal object ClipDirectory {
    private const val PARENT_DIR_SEGMENT = ".."

    /**
     * The canonical requested folder (created on demand) when it lies inside [allowedRoot], else
     * [fallback] when nothing was requested.
     *
     * @throws CameraPluginException.InvalidArgument for a folder outside [allowedRoot].
     * @throws CameraPluginException.CacheWriteFailed when the folder cannot be created.
     */
    fun resolve(requested: String?, fallback: File, allowedRoot: File): File {
        if (requested.isNullOrEmpty()) {
            return fallback
        }
        val requestedFile = File(requested).normalize()
        val directory = try {
            requestedFile.canonicalFile
        } catch (error: IOException) {
            throw CameraPluginException.InvalidArgument("Clip folder $requested cannot be resolved", error)
        }
        val root = try {
            allowedRoot.canonicalFile
        } catch (error: IOException) {
            throw CameraPluginException.CacheWriteFailed("App storage root cannot be resolved", error)
        }
        if (!directory.path.startsWith(root.path + File.separator)) {
            throw CameraPluginException.InvalidArgument("Clip folder $requested is outside the app storage")
        }
        val normalizedRoot = allowedRoot.normalize()
        val target = if (!requested.split(File.separatorChar).contains(PARENT_DIR_SEGMENT) &&
            requestedFile.path.startsWith(normalizedRoot.path + File.separator)
        ) {
            requestedFile
        } else {
            directory
        }
        if (!target.isDirectory && !target.mkdirs()) {
            throw CameraPluginException.CacheWriteFailed("Cannot create clip folder ${target.path}")
        }
        return target
    }
}
