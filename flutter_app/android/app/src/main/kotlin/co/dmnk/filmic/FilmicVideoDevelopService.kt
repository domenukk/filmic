package co.dmnk.filmic

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import org.json.JSONObject
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import java.util.concurrent.Future
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * Android foreground/background [Service] that executes offline Log and SDR video clip development
 * (`S7`, `S7b`) with partial wake-lock protection, `.ckpt.json` progress checkpointing, atomic
 * output staging, and automatic resume of interrupted jobs.
 */
class FilmicVideoDevelopService : Service() {

    @Volatile
    private var wakeLock: PowerManager.WakeLock? = null

    @Volatile
    private var isInForeground = false

    override fun onCreate() {
        super.onCreate()
        ensureNotificationChannel()
        synchronized(serviceStateLock) {
            activeServiceInstance = this
            acquireWakeLockLocked()
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureNotificationChannel()
        val progressPercent = intent?.getIntExtra(EXTRA_PROGRESS_PERCENT, 0) ?: 0
        val promoted = promoteToForegroundSafely(progressPercent)
        synchronized(serviceStateLock) {
            activeServiceInstance = this
            latestStartId = startId
            if (pendingStartCommands > 0) {
                pendingStartCommands -= 1
            }
            if (shouldStopServiceLocked() || !promoted) {
                stopForegroundAndSelfLocked(if (!promoted) NO_START_ID else startId)
            } else {
                isInForeground = true
                acquireWakeLockLocked()
            }
        }
        return START_NOT_STICKY
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        Log.w(
            TAG,
            "Media processing foreground service timed out (startId=$startId, fgsType=$fgsType); cancelling jobs and stopping",
        )
        val cancelledJobs = synchronized(serviceStateLock) {
            val snapshot = activeJobs.values.toList()
            activeJobs.clear()
            videoDevelopProgress.clear()
            val drained = snapshot.map { handle ->
                handle.cancelled = true
                jobCheckpointFiles.remove(handle.jobId)
                val listeners = handle.onErrorListeners.toList()
                handle.onErrorListeners.clear()
                handle.onSuccessListeners.clear()
                handle to listeners
            }
            stopForegroundAndSelfLocked(NO_START_ID)
            drained
        }
        val timeoutErr = java.util.concurrent.CancellationException(
            "Foreground media processing timed out (fgsType=$fgsType)",
        )
        for ((handle, listeners) in cancelledJobs) {
            handle.future?.cancel(true)
            for (listener in listeners) {
                listener(timeoutErr)
            }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        synchronized(serviceStateLock) {
            isInForeground = false
            releaseWakeLockLocked()
            if (activeServiceInstance === this) {
                activeServiceInstance = null
                latestStartId = NO_START_ID
            }
        }
        cancelProgressNotificationSafely()
        super.onDestroy()
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            NOTIFICATION_CHANNEL_ID,
            NOTIFICATION_CHANNEL_NAME,
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = NOTIFICATION_CHANNEL_DESC
            setShowBadge(false)
        }
        manager.createNotificationChannel(channel)
    }

    private fun buildProgressNotification(progressPercent: Int): Notification {
        val clamped = progressPercent.coerceIn(0, MAX_PROGRESS_PERCENT)
        return NotificationCompat.Builder(this, NOTIFICATION_CHANNEL_ID)
            .setContentTitle(NOTIFICATION_TITLE)
            .setContentText("$NOTIFICATION_TEXT_PREFIX $clamped%")
            .setSmallIcon(R.drawable.ic_stat_filmic)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setProgress(MAX_PROGRESS_PERCENT, clamped, clamped == 0)
            .build()
    }

    @Volatile private var lastNotifiedPercent = -1
    @Volatile private var lastNotifiedAtMs = 0L
    @Volatile private var lastWakeLockRefreshAtMs = 0L

    internal fun updateForegroundProgress(progressFraction: Double) {
        val percent = (progressFraction.coerceIn(0.0, 1.0) * MAX_PROGRESS_PERCENT).roundToInt()
        // NotificationManager sheds updates above ~5/s per app (logged as "rate limit exceeded"),
        // and every notify() is a binder call on the develop thread. Only post visible changes,
        // at most once per NOTIFICATION_MIN_INTERVAL_MS, except for the final 100%.
        val now = SystemClock.elapsedRealtime()
        if (percent == lastNotifiedPercent) return
        if (percent < MAX_PROGRESS_PERCENT && now - lastNotifiedAtMs < NOTIFICATION_MIN_INTERVAL_MS) return
        val notification = buildProgressNotification(percent)
        val manager = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            getSystemService(NotificationManager::class.java)
        } else {
            getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        }
        synchronized(serviceStateLock) {
            if (activeServiceInstance !== this || !isInForeground) return
            lastNotifiedPercent = percent
            lastNotifiedAtMs = now
            if (now - lastWakeLockRefreshAtMs >= WAKE_LOCK_REFRESH_INTERVAL_MS) {
                acquireWakeLockLocked()
            }
            runCatching { manager?.notify(NOTIFICATION_ID, notification) }
                .onFailure { Log.d(TAG, "Progress notification update ignored: ${it.message}") }
        }
    }

    private fun promoteToForegroundSafely(progressPercent: Int): Boolean {
        val notification = buildProgressNotification(progressPercent)
        val promotion = selectForegroundPromotionMode(Build.VERSION.SDK_INT)
        try {
            val fgsType = promotion.serviceTypeOrNull
            if (fgsType != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(NOTIFICATION_ID, notification, fgsType)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            return true
        } catch (err: Throwable) {
            Log.w(TAG, "Foreground promotion ($promotion) deferred or restricted by OS: ${err.message}", err)
            if (promotion == ForegroundPromotionMode.LEGACY_UNTYPED) {
                return runCatching {
                    startForeground(NOTIFICATION_ID, notification)
                    true
                }.onFailure { fallbackErr ->
                    Log.w(TAG, "Fallback startForeground failed: ${fallbackErr.message}", fallbackErr)
                }.getOrDefault(false)
            }
            return false
        }
    }

    private fun cancelProgressNotificationSafely() {
        val manager = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            getSystemService(NotificationManager::class.java)
        } else {
            getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        }
        runCatching { manager?.cancel(NOTIFICATION_ID) }
            .onFailure { Log.d(TAG, "Progress notification cancel ignored: ${it.message}") }
    }

    internal fun stopForegroundAndSelfIfIdle(expectedStartId: Int = NO_START_ID): Boolean {
        synchronized(serviceStateLock) {
            if (
                !shouldTeardownServiceForStop(
                    isCurrentInstance = activeServiceInstance === this,
                    expectedStartId = expectedStartId,
                    currentLatestStartId = latestStartId,
                    activeJobCount = activeJobs.size,
                    activeDirectTaskCount = activeDirectTasks.get(),
                    pendingStartCommandCount = pendingStartCommands,
                )
            ) {
                return false
            }
            stopForegroundAndSelfLocked(expectedStartId)
            return true
        }
    }

    private fun stopForegroundAndSelfLocked(startId: Int) {
        releaseWakeLockLocked()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
                .onFailure { Log.d(TAG, "stopForeground ignored: ${it.message}") }
        }
        cancelProgressNotificationSafely()
        isInForeground = false
        runCatching {
            if (startId != NO_START_ID) {
                stopSelf(startId)
            } else {
                stopSelf()
            }
        }.onFailure { Log.d(TAG, "stopSelf ignored: ${it.message}") }
    }

    private fun acquireWakeLockLocked() {
        val existing = wakeLock
        if (existing != null) {
            runCatching { existing.acquire(WAKE_LOCK_TIMEOUT_MS) }
                .onSuccess { lastWakeLockRefreshAtMs = SystemClock.elapsedRealtime() }
                .onFailure { Log.w(TAG, "WakeLock refresh failed: ${it.message}") }
            return
        }
        val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
        val lock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, WAKE_LOCK_TAG).apply {
            setReferenceCounted(false)
        }
        runCatching { lock.acquire(WAKE_LOCK_TIMEOUT_MS) }
            .onSuccess { lastWakeLockRefreshAtMs = SystemClock.elapsedRealtime() }
            .onFailure { Log.w(TAG, "WakeLock acquire failed: ${it.message}") }
        wakeLock = lock
    }

    private fun releaseWakeLockLocked() {
        val lock = wakeLock ?: return
        wakeLock = null
        if (lock.isHeld) {
            runCatching { lock.release() }
                .onFailure { Log.d(TAG, "WakeLock release ignored: ${it.message}") }
        }
    }

    internal class RunningJobHandle(
        val jobId: String,
        val sourceClipPath: String,
        val outputClipPath: String,
        val recipeJson: String,
        val stockName: String?,
        val logSource: String,
        val checkpointFile: File,
        val onSuccessListeners: CopyOnWriteArrayList<(Map<String, Any?>) -> Unit> = CopyOnWriteArrayList(),
        val onErrorListeners: CopyOnWriteArrayList<(Exception) -> Unit> = CopyOnWriteArrayList(),
        @Volatile var future: Future<*>? = null,
        @Volatile var cancelled: Boolean = false,
    )

    /**
     * API-level foreground service promotion mode:
     * - API < 34: 2-arg `startForeground(id, notification)` (`serviceTypeOrNull == null`).
     * - API 34 (Android 14): `ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC` (avoids
     *   `MissingForegroundServiceTypeException` before API 35 introduced `MEDIA_PROCESSING`).
     * - API 35+ (Android 15+): `ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING`.
     */
    internal enum class ForegroundPromotionMode(val serviceTypeOrNull: Int?) {
        LEGACY_UNTYPED(null),
        ANDROID_14_DATA_SYNC(ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC),
        ANDROID_15_MEDIA_PROCESSING(ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING),
    }

    internal enum class CheckpointResumeDecision {
        DELETE_COMPLETED,
        DELETE_FAILED,
        DELETE_STALE_MISSING_SOURCE,
        DELETE_STALE_EXPIRED,
        RESUME_RUNNING,
        SKIP,
    }

    companion object {
        private const val TAG = "FilmicVideoDevService"
        private const val THREAD_NAME = "FilmicVideoDevelopServiceWorker"
        private const val NOTIFICATION_CHANNEL_ID = "co.dmnk.filmic.video_develop"
        private const val NOTIFICATION_CHANNEL_NAME = "Filmic Video Lab"
        private const val NOTIFICATION_CHANNEL_DESC = "Background film-stock grading for recorded video clips"
        private const val NOTIFICATION_TITLE = "Developing cinema clip"
        private const val NOTIFICATION_TEXT_PREFIX = "Grading film stock"
        private const val NOTIFICATION_ID = 4701
        internal const val API_LEVEL_ANDROID_14 = Build.VERSION_CODES.UPSIDE_DOWN_CAKE
        internal const val API_LEVEL_ANDROID_15 = Build.VERSION_CODES.VANILLA_ICE_CREAM
        private const val EXTRA_PROGRESS_PERCENT = "progress_percent"
        private const val NO_START_ID = -1
        private const val COMPLETED_RECONCILE_ELAPSED_MS = 1
        private const val WAKE_LOCK_TAG = "Filmic:VideoDevelopWakeLock"
        private const val WAKE_LOCK_TIMEOUT_MS = 10L * 60L * 1000L
        private const val WAKE_LOCK_REFRESH_INTERVAL_MS = 60_000L
        private const val MAX_PROGRESS_PERCENT = 100
        private const val NOTIFICATION_MIN_INTERVAL_MS = 500L
        private const val INITIAL_PROGRESS = 0.05
        private const val MAX_IN_FLIGHT_PROGRESS = 0.999
        private const val CHECKPOINT_PROGRESS_STEP = 0.04
        private const val CHECKPOINT_SUFFIX = ".ckpt.json"
        private const val CHECKPOINT_TMP_SUFFIX = ".ckpt.json.tmp"
        private const val STAGING_PART_SUFFIX = ".part.mp4"
        private const val FALLBACK_DEVELOPED_FRAMES = 0
        internal const val MAX_RESUME_CHECKPOINT_AGE_MS = 24L * 60L * 60L * 1000L

        internal fun selectForegroundPromotionMode(sdkInt: Int): ForegroundPromotionMode = when {
            sdkInt >= API_LEVEL_ANDROID_15 -> ForegroundPromotionMode.ANDROID_15_MEDIA_PROCESSING
            sdkInt >= API_LEVEL_ANDROID_14 -> ForegroundPromotionMode.ANDROID_14_DATA_SYNC
            else -> ForegroundPromotionMode.LEGACY_UNTYPED
        }

        private const val KEY_JOB_ID = "jobId"
        private const val KEY_STOCK_NAME = "stockName"
        private const val KEY_PROGRESS = "progress"
        private const val KEY_ELAPSED_MS = "elapsedMs"
        private const val KEY_UPDATED_AT_MS = "updatedAtMs"

        private const val STATUS_RUNNING = "RUNNING"
        private const val STATUS_COMPLETED = "COMPLETED"
        private const val STATUS_FAILED = "FAILED"

        /**
         * Development worker. It runs at normal priority (background priority pushed it onto the
         * little cores and made developing ~60% slower) and instead pauses entirely while a live
         * recording runs ([VideoClipDeveloper]), so it never competes with the camera.
         */
        internal const val WORKER_THREAD_NAME = THREAD_NAME
        private val developExecutor = Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, THREAD_NAME).apply { isDaemon = true }
        }
        private val activeJobs = ConcurrentHashMap<String, RunningJobHandle>()
        private val activeDirectTasks = java.util.concurrent.atomic.AtomicInteger(0)
        private val videoDevelopProgress = ConcurrentHashMap<String, Double>()
        private val jobCheckpointFiles = ConcurrentHashMap<String, File>()

        /**
         * Enqueues a one-shot background video development task onto [developExecutor] so
         * `developLogVideoClip` never blocks Camera2's control or still-capture executors.
         */
        internal fun <T> enqueue(
            context: Context?,
            onSuccess: (T) -> Unit = {},
            onError: (Throwable) -> Unit = {},
            block: () -> T,
        ) {
            synchronized(serviceStateLock) {
                activeDirectTasks.incrementAndGet()
            }
            if (context != null) {
                startAndroidServiceSafely(context)
            }
            try {
                developExecutor.execute {
                    try {
                        val value = block()
                        onSuccess(value)
                    } catch (err: Throwable) {
                        onError(err)
                    } finally {
                        val shouldStop = synchronized(serviceStateLock) {
                            activeDirectTasks.decrementAndGet() == 0 && activeJobs.isEmpty()
                        }
                        if (shouldStop) {
                            stopAndroidServiceSafely()
                        }
                    }
                }
            } catch (err: Throwable) {
                val shouldStop = synchronized(serviceStateLock) {
                    activeDirectTasks.decrementAndGet() == 0 && activeJobs.isEmpty()
                }
                if (shouldStop) {
                    stopAndroidServiceSafely()
                }
                onError(err)
            }
        }

        private val serviceStateLock = Any()

        @Volatile
        private var activeServiceInstance: FilmicVideoDevelopService? = null

        private var pendingStartCommands: Int = 0
        private var latestStartId: Int = NO_START_ID

        internal fun shouldStopServiceForState(
            activeJobCount: Int,
            activeDirectTaskCount: Int,
            pendingStartCommandCount: Int,
        ): Boolean = activeJobCount <= 0 &&
            activeDirectTaskCount <= 0 &&
            pendingStartCommandCount <= 0

        internal fun shouldTeardownServiceForStop(
            isCurrentInstance: Boolean,
            expectedStartId: Int,
            currentLatestStartId: Int,
            activeJobCount: Int,
            activeDirectTaskCount: Int,
            pendingStartCommandCount: Int,
        ): Boolean = isCurrentInstance &&
            (expectedStartId == NO_START_ID || expectedStartId == currentLatestStartId) &&
            shouldStopServiceForState(
                activeJobCount = activeJobCount,
                activeDirectTaskCount = activeDirectTaskCount,
                pendingStartCommandCount = pendingStartCommandCount,
            )

        private fun shouldStopServiceLocked(): Boolean = shouldStopServiceForState(
            activeJobCount = activeJobs.size,
            activeDirectTaskCount = activeDirectTasks.get(),
            pendingStartCommandCount = pendingStartCommands,
        )

        internal fun isOutputAlreadyCompletedOnDisk(
            outputClipPath: String,
            checkpointFile: File = checkpointFileForOutput(outputClipPath),
        ): Boolean {
            if (outputClipPath.isEmpty()) return false
            val outputFile = File(outputClipPath)
            if (!outputFile.exists() || outputFile.length() <= 0L) return false
            val stagingFile = File("$outputClipPath$STAGING_PART_SUFFIX")
            if (stagingFile.exists()) return false
            if (!checkpointFile.exists()) return true
            val ckptStatus = runCatching {
                HardwareCameraVideoAndLibraryHandler.extractJsonStringProperty(
                    checkpointFile.readText(),
                    CameraKey.STATUS,
                )
            }
                .onFailure { err ->
                    Log.d(TAG, "Ignoring unreadable checkpoint ${checkpointFile.name} during completion check: ${err.message}")
                }
                .getOrNull()
            return ckptStatus == STATUS_COMPLETED
        }

        internal fun checkpointFileForOutput(outputClipPath: String): File =
            File("$outputClipPath$CHECKPOINT_SUFFIX")

        internal fun activeFilePaths(): Set<String> = buildSet {
            for (job in activeJobs.values) {
                add(job.sourceClipPath)
                add(job.outputClipPath)
                add("${job.outputClipPath}$STAGING_PART_SUFFIX")
                add(job.checkpointFile.absolutePath)
            }
        }

        internal fun listCheckpointFiles(searchDirs: List<File>): List<File> {
            val result = ArrayList<File>()
            for (dir in searchDirs) {
                if (!dir.exists()) continue
                val files = dir.listFiles { _, name -> name.endsWith(CHECKPOINT_SUFFIX) } ?: continue
                result.addAll(files)
            }
            return result
        }

        internal fun queryProgress(jobId: String, searchDir: File? = null): Double? =
            queryProgress(jobId, listOfNotNull(searchDir))

        internal fun peekInMemoryProgress(jobId: String): Double? = videoDevelopProgress[jobId]

        internal fun queryProgress(jobId: String, searchDirs: List<File>): Double? {
            videoDevelopProgress[jobId]?.let { return it }
            val knownCkpt = jobCheckpointFiles[jobId]
            if (knownCkpt != null && knownCkpt.exists()) {
                readProgressFromCheckpoint(knownCkpt, jobId)?.let { return it }
            }
            for (file in listCheckpointFiles(searchDirs)) {
                readProgressFromCheckpoint(file, jobId)?.let { return it }
            }
            return null
        }

        private fun readProgressFromCheckpoint(file: File, expectedJobId: String): Double? {
            return try {
                val json = JSONObject(file.readText())
                if (json.optString(KEY_JOB_ID) != expectedJobId) return null
                val status = json.optString(CameraKey.STATUS)
                if (status == STATUS_COMPLETED) return 1.0
                if (status == STATUS_RUNNING) {
                    json.optDouble(KEY_PROGRESS, 0.0).coerceIn(0.0, MAX_IN_FLIGHT_PROGRESS)
                } else {
                    null
                }
            } catch (err: Exception) {
                Log.d(TAG, "Ignoring unreadable checkpoint ${file.name}: ${err.message}")
                null
            }
        }

        internal fun tryAttachToActiveJob(
            jobId: String,
            onSuccess: ((Map<String, Any?>) -> Unit)?,
            onError: ((Exception) -> Unit)?,
        ): Boolean = synchronized(serviceStateLock) {
            val existing = activeJobs[jobId] ?: return@synchronized false
            if (onSuccess != null) existing.onSuccessListeners.add(onSuccess)
            if (onError != null) existing.onErrorListeners.add(onError)
            true
        }

        internal fun registerOrAttachJobHandle(
            candidate: RunningJobHandle,
            initialProgress: Double,
            onSuccess: ((Map<String, Any?>) -> Unit)?,
            onError: ((Exception) -> Unit)?,
        ): Boolean = synchronized(serviceStateLock) {
            val existing = activeJobs[candidate.jobId]
            if (existing != null) {
                if (onSuccess != null) existing.onSuccessListeners.add(onSuccess)
                if (onError != null) existing.onErrorListeners.add(onError)
                false
            } else {
                if (onSuccess != null) candidate.onSuccessListeners.add(onSuccess)
                if (onError != null) candidate.onErrorListeners.add(onError)
                jobCheckpointFiles[candidate.jobId] = candidate.checkpointFile
                videoDevelopProgress[candidate.jobId] = initialProgress
                activeJobs[candidate.jobId] = candidate
                true
            }
        }

        internal fun enqueueOrAttachJob(
            context: Context,
            session: VideoRecordingSession,
            jobId: String,
            sourceClipPath: String,
            outputClipPath: String,
            recipeJson: String,
            stockName: String?,
            logSource: String,
            onSuccess: ((Map<String, Any?>) -> Unit)? = null,
            onError: ((Exception) -> Unit)? = null,
        ) {
            val appContext = context.applicationContext ?: context
            if (tryAttachToActiveJob(jobId, onSuccess, onError)) {
                startAndroidServiceSafely(appContext)
                return
            }
            val ckptFile = checkpointFileForOutput(outputClipPath)
            val handle = RunningJobHandle(
                jobId = jobId,
                sourceClipPath = sourceClipPath,
                outputClipPath = outputClipPath,
                recipeJson = recipeJson,
                stockName = stockName,
                logSource = logSource,
                checkpointFile = ckptFile,
            )
            if (!registerOrAttachJobHandle(handle, INITIAL_PROGRESS, onSuccess, onError)) {
                startAndroidServiceSafely(appContext)
                return
            }
            val stillActive = synchronized(serviceStateLock) {
                !handle.cancelled && activeJobs[jobId] === handle
            }
            if (!stillActive) {
                return
            }
            startAndroidServiceSafely(appContext)
            val future = try {
                developExecutor.submit {
                    executeJob(session, handle)
                }
            } catch (err: Throwable) {
                val reported = (err as? Exception)
                    ?: RuntimeException("Video develop submit failed (${err.javaClass.simpleName}): ${err.message}", err)
                failHandleAndDrainErrorListeners(handle, reported)
                stopAndroidServiceSafely()
                return
            }
            handle.future = future
            if (handle.cancelled) {
                future.cancel(true)
                runCatching {
                    developExecutor.execute {
                        val shouldCleanupScratch = synchronized(serviceStateLock) {
                            val current = activeJobs[jobId]
                            current == null || current === handle
                        }
                        if (shouldCleanupScratch) {
                            cleanupJobScratchArtifacts(jobId, outputClipPath, ckptFile)
                        }
                        stopAndroidServiceSafely()
                    }
                }.onFailure { err ->
                    Log.d(TAG, "Cancelled job cleanup enqueue ignored: ${err.message}")
                }
            }
        }

        private fun throwIfCancelled(handle: RunningJobHandle) {
            if (handle.cancelled || Thread.currentThread().isInterrupted) {
                throw java.util.concurrent.CancellationException("Video develop job ${handle.jobId} cancelled")
            }
        }

        private fun deleteFileQuietly(file: File?, label: String) {
            if (file == null) return
            runCatching { file.delete() }
                .onFailure { Log.d(TAG, "$label ignored: ${it.message}") }
        }

        internal fun completeHandleAndDrainSuccessListeners(
            handle: RunningJobHandle,
            outMap: Map<String, Any?>,
        ) {
            val listeners = synchronized(serviceStateLock) {
                if (activeJobs[handle.jobId] === handle) {
                    videoDevelopProgress.remove(handle.jobId)
                    activeJobs.remove(handle.jobId, handle)
                }
                val snapshot = handle.onSuccessListeners.toList()
                handle.onSuccessListeners.clear()
                handle.onErrorListeners.clear()
                snapshot
            }
            for (listener in listeners) {
                listener(outMap)
            }
        }

        internal fun failHandleAndDrainErrorListeners(handle: RunningJobHandle, err: Exception) {
            val listeners = synchronized(serviceStateLock) {
                if (activeJobs[handle.jobId] === handle) {
                    videoDevelopProgress.remove(handle.jobId)
                    activeJobs.remove(handle.jobId, handle)
                }
                val snapshot = handle.onErrorListeners.toList()
                handle.onErrorListeners.clear()
                handle.onSuccessListeners.clear()
                snapshot
            }
            for (listener in listeners) {
                listener(err)
            }
        }

        private fun executeJob(
            session: VideoRecordingSession,
            handle: RunningJobHandle,
        ) {
            val started = SystemClock.elapsedRealtime()
            var lastCheckpointedProgress = INITIAL_PROGRESS
            try {
                throwIfCancelled(handle)
                if (isOutputAlreadyCompletedOnDisk(handle.outputClipPath, handle.checkpointFile)) {
                    Log.i(TAG, "Reusing already-completed developed video output for job ${handle.jobId}: ${handle.outputClipPath}")
                    cleanupJobScratchArtifacts(handle.jobId, handle.outputClipPath, handle.checkpointFile)
                    val poster = runCatching {
                        VideoArtifactBuilder.extractPosterBmpFromClip(File(handle.outputClipPath))
                    }.onFailure { err ->
                        Log.d(TAG, "Poster extract for completed video ${handle.outputClipPath} skipped: ${err.message}")
                    }.getOrNull()
                    completeHandleAndDrainSuccessListeners(
                        handle,
                        VideoChannelMaps.developedClip(
                            videoFilePath = handle.outputClipPath,
                            posterBmpBytes = poster,
                            developedFrames = FALLBACK_DEVELOPED_FRAMES,
                            developElapsedMs = COMPLETED_RECONCILE_ELAPSED_MS,
                        ),
                    )
                    return
                }
                val priorProgress = readProgressFromCheckpoint(handle.checkpointFile, handle.jobId) ?: 0.0
                val initialProgress = max(priorProgress, INITIAL_PROGRESS).coerceIn(0.0, MAX_IN_FLIGHT_PROGRESS)
                lastCheckpointedProgress = initialProgress
                synchronized(serviceStateLock) {
                    if (!handle.cancelled && activeJobs[handle.jobId] === handle) {
                        videoDevelopProgress[handle.jobId] = initialProgress
                    }
                }
                if (!handle.cancelled) {
                    writeCheckpointJournal(
                        handle = handle,
                        status = STATUS_RUNNING,
                        progress = initialProgress,
                    )
                }
                throwIfCancelled(handle)
                VideoClipDeveloper.yieldToLiveRecording(session)
                throwIfCancelled(handle)
                val developed = session.developVideoClip(
                    sourceClipPath = handle.sourceClipPath,
                    outputClipPath = handle.outputClipPath,
                    recipeJson = handle.recipeJson,
                    logSource = handle.logSource.ifEmpty { LogSourceWire.NONE.wire },
                    stockName = handle.stockName,
                    onProgress = { rawProgress ->
                        throwIfCancelled(handle)
                        val nextProgress = max(
                            videoDevelopProgress[handle.jobId] ?: initialProgress,
                            rawProgress.coerceIn(0.0, MAX_IN_FLIGHT_PROGRESS),
                        )
                        videoDevelopProgress[handle.jobId] = nextProgress
                        activeServiceInstance?.updateForegroundProgress(nextProgress)
                        if (nextProgress - lastCheckpointedProgress >= CHECKPOINT_PROGRESS_STEP) {
                            lastCheckpointedProgress = nextProgress
                            writeCheckpointJournal(
                                handle = handle,
                                status = STATUS_RUNNING,
                                progress = nextProgress,
                            )
                        }
                    },
                )
                throwIfCancelled(handle)
                videoDevelopProgress[handle.jobId] = 1.0
                activeServiceInstance?.updateForegroundProgress(1.0)
                val elapsedMs = (SystemClock.elapsedRealtime() - started).coerceAtLeast(1L).toInt()
                val frames = (developed[CameraKey.DEVELOPED_FRAMES] as? Int)
                    ?: FALLBACK_DEVELOPED_FRAMES
                val outMap = VideoChannelMaps.developedClip(
                    videoFilePath = (developed[CameraKey.VIDEO_FILE_PATH] as? String)
                        ?.takeIf { it.isNotEmpty() }
                        ?: handle.outputClipPath,
                    posterBmpBytes = developed[CameraKey.POSTER_BMP_BYTES] as? ByteArray,
                    developedFrames = frames,
                    developElapsedMs = elapsedMs,
                )
                cleanupJobScratchArtifacts(handle.jobId, handle.outputClipPath, handle.checkpointFile)
                completeHandleAndDrainSuccessListeners(handle, outMap)
            } catch (err: Throwable) {
                val reported = (err as? Exception)
                    ?: RuntimeException("Video develop failed (${err.javaClass.simpleName}): ${err.message}", err)
                handleJobFailure(handle, reported)
            } finally {
                val shouldCleanupScratch = synchronized(serviceStateLock) {
                    val current = activeJobs[handle.jobId]
                    if (current === handle) {
                        videoDevelopProgress.remove(handle.jobId)
                        activeJobs.remove(handle.jobId, handle)
                        true
                    } else {
                        current == null
                    }
                }
                if (shouldCleanupScratch) {
                    cleanupJobScratchArtifacts(handle.jobId, handle.outputClipPath, handle.checkpointFile)
                }
                stopAndroidServiceSafely()
            }
        }

        internal fun cleanupJobScratchArtifacts(
            jobId: String,
            outputClipPath: String,
            checkpointFile: File = checkpointFileForOutput(outputClipPath),
        ) {
            jobCheckpointFiles.remove(jobId)
            deleteFileQuietly(File("$outputClipPath$STAGING_PART_SUFFIX"), "Staging .part.mp4 cleanup")
            deleteFileQuietly(File("$outputClipPath$CHECKPOINT_TMP_SUFFIX"), "Checkpoint .tmp cleanup")
            deleteFileQuietly(checkpointFile, "Checkpoint .ckpt.json cleanup")
        }

        private fun handleJobFailure(
            handle: RunningJobHandle,
            err: Exception,
        ) {
            Log.e(TAG, "Video develop failed for job ${handle.jobId}: ${err.message}", err)
            val shouldCleanupScratch = synchronized(serviceStateLock) {
                val current = activeJobs[handle.jobId]
                current == null || current === handle
            }
            if (shouldCleanupScratch) {
                cleanupJobScratchArtifacts(handle.jobId, handle.outputClipPath, handle.checkpointFile)
            }
            failHandleAndDrainErrorListeners(handle, err)
        }

        internal fun cancelJob(jobId: String) {
            val removed = synchronized(serviceStateLock) {
                val handle = activeJobs.remove(jobId)
                videoDevelopProgress.remove(jobId)
                val ckpt = handle?.checkpointFile ?: jobCheckpointFiles.remove(jobId)
                jobCheckpointFiles.remove(jobId)
                val listeners = if (handle != null) {
                    handle.cancelled = true
                    val snapshot = handle.onErrorListeners.toList()
                    handle.onErrorListeners.clear()
                    handle.onSuccessListeners.clear()
                    snapshot
                } else {
                    emptyList()
                }
                Triple(handle, ckpt, listeners)
            }
            val handle = removed.first
            val ckpt = removed.second
            val errorListeners = removed.third
            handle?.future?.cancel(true)
            deleteFileQuietly(ckpt, "Checkpoint delete on cancel")
            if (handle != null) {
                deleteFileQuietly(File("${handle.outputClipPath}$STAGING_PART_SUFFIX"), "Staging delete on cancel")
                val cancelErr = java.util.concurrent.CancellationException("Video develop job $jobId cancelled")
                for (listener in errorListeners) {
                    listener(cancelErr)
                }
            }
            stopAndroidServiceSafely()
        }

        internal fun pruneTerminalAndStaleCheckpoints(
            searchDirs: List<File>,
            nowMs: Long = System.currentTimeMillis(),
        ) {
            for (searchDir in searchDirs) {
                scanCheckpointsInDir(
                    searchDir = searchDir,
                    nowMs = nowMs,
                    onResumeRunning = null,
                )
            }
        }

        internal fun pruneOrphanedStagingArtifacts(searchDir: File) {
            if (!searchDir.exists()) return
            val activeOutputs = activeJobs.values.mapTo(HashSet()) { it.outputClipPath }
            val stagingFiles = searchDir.listFiles { _, name -> name.endsWith(STAGING_PART_SUFFIX) }
            if (stagingFiles != null) {
                for (partFile in stagingFiles) {
                    val outputPath = partFile.absolutePath.removeSuffix(STAGING_PART_SUFFIX)
                    if (!activeOutputs.contains(outputPath)) {
                        deleteFileQuietly(partFile, "Orphaned staging delete")
                    }
                }
            }
        }

        internal fun classifyCheckpointForResume(
            status: String,
            jobId: String,
            sourceClipPath: String,
            outputClipPath: String,
            isAlreadyActive: Boolean,
            sourceExists: Boolean,
            outputAlreadyCompleted: Boolean = false,
            isExpired: Boolean = false,
        ): CheckpointResumeDecision {
            if (status == STATUS_COMPLETED) {
                return CheckpointResumeDecision.DELETE_COMPLETED
            }
            if (status == STATUS_FAILED) {
                return CheckpointResumeDecision.DELETE_FAILED
            }
            if (jobId.isEmpty() || sourceClipPath.isEmpty() || outputClipPath.isEmpty()) {
                return CheckpointResumeDecision.SKIP
            }
            if (status != STATUS_RUNNING || isAlreadyActive) {
                return CheckpointResumeDecision.SKIP
            }
            if (outputAlreadyCompleted) {
                return CheckpointResumeDecision.DELETE_COMPLETED
            }
            if (!sourceExists) {
                return CheckpointResumeDecision.DELETE_STALE_MISSING_SOURCE
            }
            if (isExpired) {
                return CheckpointResumeDecision.DELETE_STALE_EXPIRED
            }
            return CheckpointResumeDecision.RESUME_RUNNING
        }

        private fun scanCheckpointsInDir(
            searchDir: File,
            nowMs: Long,
            onResumeRunning: ((String, String, String, JSONObject) -> Unit)?,
        ) {
            if (!searchDir.exists()) return
            pruneOrphanedStagingArtifacts(searchDir)
            val files = searchDir.listFiles { _, name -> name.endsWith(CHECKPOINT_SUFFIX) } ?: return
            for (ckptFile in files) {
                try {
                    val json = JSONObject(ckptFile.readText())
                    val status = json.optString(CameraKey.STATUS)
                    val jobId = json.optString(KEY_JOB_ID)
                    val sourceClipPath = json.optString(CameraArg.SOURCE_CLIP_PATH)
                    val outputClipPath = json.optString(CameraArg.OUTPUT_CLIP_PATH)
                    val outputFile = outputClipPath.takeIf { it.isNotEmpty() }?.let(::File)
                    val stagingFile = outputClipPath.takeIf { it.isNotEmpty() }
                        ?.let { File("$it$STAGING_PART_SUFFIX") }
                    val outputAlreadyCompleted = outputFile != null &&
                        outputFile.exists() &&
                        outputFile.length() > 0L &&
                        stagingFile?.exists() != true
                    val updatedAtMs = json.optLong(KEY_UPDATED_AT_MS, ckptFile.lastModified())
                    val isExpired = updatedAtMs > 0L &&
                        nowMs - updatedAtMs > MAX_RESUME_CHECKPOINT_AGE_MS
                    when (
                        classifyCheckpointForResume(
                            status = status,
                            jobId = jobId,
                            sourceClipPath = sourceClipPath,
                            outputClipPath = outputClipPath,
                            isAlreadyActive = activeJobs.containsKey(jobId),
                            sourceExists = sourceClipPath.isNotEmpty() && File(sourceClipPath).exists(),
                            outputAlreadyCompleted = outputAlreadyCompleted,
                            isExpired = isExpired,
                        )
                    ) {
                        CheckpointResumeDecision.DELETE_COMPLETED,
                        CheckpointResumeDecision.DELETE_FAILED -> {
                            if (jobId.isNotEmpty()) {
                                jobCheckpointFiles.remove(jobId)
                            }
                            deleteFileQuietly(ckptFile, "Terminal checkpoint delete")
                        }
                        CheckpointResumeDecision.DELETE_STALE_MISSING_SOURCE,
                        CheckpointResumeDecision.DELETE_STALE_EXPIRED -> {
                            jobCheckpointFiles.remove(jobId)
                            deleteFileQuietly(ckptFile, "Stale checkpoint delete")
                        }
                        CheckpointResumeDecision.SKIP -> Unit
                        CheckpointResumeDecision.RESUME_RUNNING -> {
                            onResumeRunning?.invoke(jobId, sourceClipPath, outputClipPath, json)
                        }
                    }
                } catch (err: Exception) {
                    Log.w(TAG, "Skipping malformed video develop checkpoint ${ckptFile.name}: ${err.message}")
                }
            }
        }

        private fun writeCheckpointJournal(
            handle: RunningJobHandle,
            status: String,
            progress: Double,
            developedFrames: Int = 0,
            elapsedMs: Int = 0,
        ) {
            try {
                handle.checkpointFile.parentFile?.mkdirs()
                val payload = JSONObject().apply {
                    put(KEY_JOB_ID, handle.jobId)
                    put(CameraArg.SOURCE_CLIP_PATH, handle.sourceClipPath)
                    put(CameraArg.OUTPUT_CLIP_PATH, handle.outputClipPath)
                    put(CameraArg.RECIPE_JSON, handle.recipeJson)
                    put(KEY_STOCK_NAME, handle.stockName ?: "")
                    put(CameraArg.LOG_SOURCE, handle.logSource)
                    put(CameraKey.STATUS, status)
                    put(KEY_PROGRESS, progress)
                    put(CameraKey.DEVELOPED_FRAMES, developedFrames)
                    put(KEY_ELAPSED_MS, elapsedMs)
                    put(KEY_UPDATED_AT_MS, System.currentTimeMillis())
                }
                val tmpFile = File("${handle.checkpointFile.absolutePath}.tmp")
                tmpFile.writeText(payload.toString())
                if (!tmpFile.renameTo(handle.checkpointFile)) {
                    tmpFile.copyTo(handle.checkpointFile, overwrite = true)
                    tmpFile.delete()
                }
            } catch (err: Exception) {
                Log.w(TAG, "Failed writing video develop checkpoint ${handle.checkpointFile.name}: ${err.message}")
            }
        }

        private fun startAndroidServiceSafely(context: Context) {
            val shouldStart = synchronized(serviceStateLock) {
                if (activeJobs.isEmpty() && activeDirectTasks.get() == 0) {
                    false
                } else if (activeServiceInstance?.isInForeground == true || pendingStartCommands > 0) {
                    false
                } else {
                    pendingStartCommands += 1
                    true
                }
            }
            if (!shouldStart) return
            try {
                val appContext = context.applicationContext ?: context
                val intent = Intent(appContext, FilmicVideoDevelopService::class.java)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    appContext.startForegroundService(intent)
                } else {
                    appContext.startService(intent)
                }
            } catch (err: Exception) {
                synchronized(serviceStateLock) {
                    if (pendingStartCommands > 0) {
                        pendingStartCommands -= 1
                    }
                }
                Log.w(TAG, "Starting FilmicVideoDevelopService fallback to in-process worker: ${err.message}")
            }
        }

        private fun stopAndroidServiceSafely() {
            synchronized(serviceStateLock) {
                val instance = activeServiceInstance ?: return
                instance.stopForegroundAndSelfIfIdle(latestStartId)
            }
        }
    }
}
