package co.dmnk.filmic

import android.os.StatFs
import android.util.Log
import java.io.File

/**
 * Free-space guards for video capture / development and background orphan temporary-file cleanup.
 */
internal object VideoStorageGuard {
    private const val TAG = "FilmicVideoStorage"

    const val MIN_RECORD_FREE_BYTES: Long = 150L * 1024L * 1024L
    const val MIN_DEVELOP_FREE_BYTES: Long = 100L * 1024L * 1024L
    const val DEVELOP_SOURCE_SIZE_MULTIPLIER: Long = 2L
    const val ORPHAN_MAX_AGE_MS: Long = 24L * 60L * 60L * 1000L
    private const val BYTES_PER_MIB: Long = 1024L * 1024L

    private const val ROLL_VIDEOS_SUBPATH = "roll/videos"
    private const val CAPTURE_CACHE_DIR_NAME = "captures"
    private const val VIDEO_CAPTURES_DIR_NAME = "filmic_video_captures"
    private const val INCOMING_IMPORTS_DIR_NAME = "incoming_imports"
    private const val SHARED_EXPORTS_DIR_NAME = "shared_exports"
    private const val SHARE_STAGING_DIR_NAME = "filmic_share_staging"
    private const val CHECKPOINT_FILE_SUFFIX = ".ckpt.json"
    private val TEMP_FILE_SUFFIXES = listOf(".tmp", ".part.mp4")
    private val VIDEO_FILE_SUFFIXES = listOf(".mp4", ".mov")

    fun requiredFreeBytesForRecording(): Long = MIN_RECORD_FREE_BYTES

    fun requiredFreeBytesForDevelop(sourceFileBytes: Long): Long =
        maxOf(MIN_DEVELOP_FREE_BYTES, sourceFileBytes.coerceAtLeast(0L) * DEVELOP_SOURCE_SIZE_MULTIPLIER)

    fun queryAvailableBytes(directory: File): Long {
        var existing: File? = directory
        while (existing != null && !existing.exists()) {
            existing = existing.parentFile
        }
        val target = existing ?: return 0L
        return StatFs(target.absolutePath).availableBytes
    }

    fun ensureRecordingSpace(
        directory: File,
        availableBytesProvider: (File) -> Long = ::queryAvailableBytes,
    ) {
        ensureSufficientSpace(
            directory = directory,
            requiredBytes = requiredFreeBytesForRecording(),
            operationLabel = "video recording",
            availableBytesProvider = availableBytesProvider,
        )
    }

    fun ensureDevelopSpace(
        outputDirectory: File,
        sourceFileBytes: Long,
        availableBytesProvider: (File) -> Long = ::queryAvailableBytes,
    ) {
        ensureSufficientSpace(
            directory = outputDirectory,
            requiredBytes = requiredFreeBytesForDevelop(sourceFileBytes),
            operationLabel = "video development",
            availableBytesProvider = availableBytesProvider,
        )
    }

    internal fun ensureSufficientSpace(
        directory: File,
        requiredBytes: Long,
        operationLabel: String,
        availableBytesProvider: (File) -> Long = ::queryAvailableBytes,
    ) {
        val availableBytes = try {
            availableBytesProvider(directory)
        } catch (err: Exception) {
            throw CameraPluginException.InsufficientStorage(
                "Unable to verify free storage for $operationLabel in ${directory.absolutePath}: ${err.message}",
                err,
            )
        }
        if (availableBytes < requiredBytes) {
            val availableMiB = availableBytes / BYTES_PER_MIB
            val requiredMiB = (requiredBytes + BYTES_PER_MIB - 1L) / BYTES_PER_MIB
            throw CameraPluginException.InsufficientStorage(
                "Insufficient storage for $operationLabel: ${availableMiB} MiB free, need at least ${requiredMiB} MiB",
            )
        }
    }

    /**
     * Sweeps orphan `.tmp` / `.part.mp4` / 0-byte video files across [directories], plus stale
     * cache artifacts older than [maxStaleAgeMs] inside [staleCacheDirectories]. Files in
     * [activePaths] are never deleted; when [maxModifiedEpochMs] is set, temp and 0-byte video
     * files modified at or after that cutoff are skipped so in-flight captures cannot race the
     * startup sweep.
     */
    fun sweepOrphanTempFiles(
        directories: List<File>,
        staleCacheDirectories: List<File> = emptyList(),
        activePaths: Set<String> = emptySet(),
        nowMs: Long = System.currentTimeMillis(),
        maxStaleAgeMs: Long = ORPHAN_MAX_AGE_MS,
        maxModifiedEpochMs: Long? = null,
    ): Int {
        val canonicalActive = activePaths.mapNotNull { raw ->
            runCatching { File(raw).canonicalPath }
                .onFailure { err -> Log.w(TAG, "Failed resolving canonical active path '$raw': ${err.message}", err) }
                .getOrNull()
        }.toSet()
        val staleRoots = staleCacheDirectories.mapNotNull { dir ->
            runCatching { dir.canonicalPath }
                .onFailure { err -> Log.w(TAG, "Failed resolving canonical stale root '${dir.path}': ${err.message}", err) }
                .getOrNull()
        }.toSet()
        val visited = LinkedHashSet<String>()
        var deletedCount = 0

        for (dir in directories + staleCacheDirectories) {
            if (!dir.isDirectory) {
                continue
            }
            val canonicalDir = runCatching { dir.canonicalPath }
                .onFailure { err -> Log.w(TAG, "Failed resolving canonical dir '${dir.path}': ${err.message}", err) }
                .getOrElse { dir.absolutePath }
            if (!visited.add(canonicalDir)) {
                continue
            }
            val sweepStale = canonicalDir in staleRoots
            val children = dir.listFiles() ?: continue
            for (child in children) {
                val canonicalChild = runCatching { child.canonicalPath }
                    .onFailure { err -> Log.w(TAG, "Failed resolving canonical child '${child.path}': ${err.message}", err) }
                    .getOrElse { child.absolutePath }
                if (canonicalChild in canonicalActive) {
                    continue
                }
                if (child.isDirectory) {
                    if (sweepStale &&
                        child.lastModified() > 0L &&
                        (nowMs - child.lastModified()) >= maxStaleAgeMs
                    ) {
                        val dirPrefix = canonicalChild + File.separator
                        val containsActive = canonicalActive.any { it.startsWith(dirPrefix) }
                        if (!containsActive) {
                            if (child.deleteRecursively()) {
                                deletedCount += 1
                            } else {
                                Log.w(TAG, "Failed deleting orphan cache directory ${child.absolutePath}")
                            }
                        }
                    }
                    continue
                }
                if (!child.isFile) {
                    continue
                }
                if (shouldDeleteOrphan(child, sweepStale, nowMs, maxStaleAgeMs, maxModifiedEpochMs)) {
                    if (child.delete()) {
                        deletedCount += 1
                    } else {
                        Log.w(TAG, "Failed deleting orphan temp file ${child.absolutePath}")
                    }
                }
            }
        }
        return deletedCount
    }

    fun sweepPluginOrphans(
        filesDir: File,
        cacheDir: File,
        activePaths: Set<String> = emptySet(),
        nowMs: Long = System.currentTimeMillis(),
        maxModifiedEpochMs: Long? = null,
    ): Int {
        val rollVideosDir = File(filesDir, ROLL_VIDEOS_SUBPATH)
        val cacheCapturesDir = File(cacheDir, CAPTURE_CACHE_DIR_NAME)
        val cacheVideoCapturesDir = File(cacheDir, VIDEO_CAPTURES_DIR_NAME)
        val filesVideoCapturesDir = File(filesDir, VIDEO_CAPTURES_DIR_NAME)
        val incomingImportsDir = File(cacheDir, INCOMING_IMPORTS_DIR_NAME)
        val sharedExportsDir = File(cacheDir, SHARED_EXPORTS_DIR_NAME)
        val shareStagingDir = File(cacheDir, SHARE_STAGING_DIR_NAME)
        val prunedShares = if (sharedExportsDir.isDirectory) {
            FilmicShareContentProvider.pruneExpiredStagedShares(
                stagedExportsRoot = sharedExportsDir,
                nowEpochMs = nowMs,
            )
        } else {
            0
        }
        return prunedShares + sweepOrphanTempFiles(
            directories = listOf(rollVideosDir),
            staleCacheDirectories = listOf(
                cacheCapturesDir,
                cacheVideoCapturesDir,
                filesVideoCapturesDir,
                incomingImportsDir,
                sharedExportsDir,
                shareStagingDir,
            ),
            activePaths = activePaths,
            nowMs = nowMs,
            maxModifiedEpochMs = maxModifiedEpochMs,
        )
    }

    private fun shouldDeleteOrphan(
        file: File,
        sweepStale: Boolean,
        nowMs: Long,
        maxStaleAgeMs: Long,
        maxModifiedEpochMs: Long?,
    ): Boolean {
        val lowerName = file.name.lowercase()
        val modifiedMs = file.lastModified()
        val eligibleByCutoff = maxModifiedEpochMs == null || (modifiedMs in 1L until maxModifiedEpochMs)
        if (eligibleByCutoff && TEMP_FILE_SUFFIXES.any { lowerName.endsWith(it) }) {
            return true
        }
        if (eligibleByCutoff && file.length() == 0L && VIDEO_FILE_SUFFIXES.any { lowerName.endsWith(it) }) {
            return true
        }
        if ((sweepStale || lowerName.endsWith(CHECKPOINT_FILE_SUFFIX)) &&
            modifiedMs > 0L &&
            (nowMs - modifiedMs) >= maxStaleAgeMs
        ) {
            return true
        }
        return false
    }
}
