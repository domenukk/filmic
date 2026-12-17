package co.dmnk.filmic

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.os.SystemClock
import android.util.Log
import android.util.Size
import java.util.concurrent.ExecutorService
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Tracks Dart's desired live-stream state, runtime camera disconnect reasons, and budgeted
 * exponential-backoff reopen attempts for [FilmicHardwareCameraPlugin].
 */
internal class CameraStreamSelfHealCoordinator(
    private val tag: String,
) {
    private val pendingRuntimeDisconnectReason = AtomicReference<String?>(null)
    private val selfHealScheduled = AtomicBoolean(false)

    @Volatile
    var streamDesiredByDart: Boolean = false
        private set

    @Volatile
    var lastStreamTargetSize: Size? = null
        private set

    @Volatile
    var lastStreamFacing: LensFacingWire = LensFacingWire.BACK
        private set

    @Volatile
    var lastRequestedRenderMode: PreviewRenderModeWire = PreviewRenderModeWire.ENGINE_FRAME_STREAM
        private set

    @Volatile
    var activityStopped: Boolean = false
        private set

    @Volatile
    private var lastSelfHealAttemptMs: Long = 0L

    @Volatile
    private var consecutiveSelfHealFailures: Int = 0

    @Volatile
    private var selfHealExhausted: Boolean = false

    @Volatile
    private var lastOpenFailureMessage: String? = null

    fun consumePendingDisconnectReason(): String? =
        pendingRuntimeDisconnectReason.getAndSet(null)

    fun clearPendingDisconnectReason() {
        pendingRuntimeDisconnectReason.set(null)
    }

    fun markStreamDesired(
        previewSize: Size,
        facing: LensFacingWire,
        requestedRenderMode: PreviewRenderModeWire? = null,
    ) {
        streamDesiredByDart = true
        lastStreamTargetSize = previewSize
        lastStreamFacing = facing
        if (requestedRenderMode != null) {
            lastRequestedRenderMode = requestedRenderMode
        }
    }

    fun markStreamStopped() {
        streamDesiredByDart = false
    }

    fun markActivityResumed() {
        activityStopped = false
        resetBudget()
    }

    fun markActivityStopped() {
        activityStopped = true
    }

    fun markDisposed() {
        streamDesiredByDart = false
        activityStopped = true
    }

    fun markSuperseded() {
        streamDesiredByDart = false
        selfHealExhausted = true
    }

    fun recordOpenSuccess() {
        lastOpenFailureMessage = null
    }

    fun recordOpenFailure(message: String) {
        lastOpenFailureMessage = message
    }

    fun onFatalSessionLost(
        reason: String,
        isPolicyCameraDisabled: Boolean,
        isCameraOwner: Boolean,
    ) {
        lastOpenFailureMessage = reason
        if (isPolicyCameraDisabled || !isCameraOwner) {
            pendingRuntimeDisconnectReason.set(reason)
        } else {
            Log.i(tag, "Camera session lost ($reason); reopening via self-heal")
        }
    }

    fun resetBudget() {
        consecutiveSelfHealFailures = 0
        selfHealExhausted = false
        lastSelfHealAttemptMs = 0L
    }

    fun scheduleIfNeeded(
        activity: Activity,
        controlExecutor: ExecutorService,
        isScreenInteractiveProvider: () -> Boolean,
        isCameraOwnerProvider: () -> Boolean,
        hasActiveSessionProvider: () -> Boolean,
        reopenStream: (Size, LensFacingWire, PreviewRenderModeWire) -> Unit,
    ) {
        val targetSize = lastStreamTargetSize ?: return
        val facing = lastStreamFacing
        val renderMode = lastRequestedRenderMode
        if (!streamDesiredByDart ||
            activityStopped ||
            !isScreenInteractiveProvider() ||
            selfHealExhausted ||
            !isCameraOwnerProvider()
        ) {
            return
        }
        val nowMs = SystemClock.elapsedRealtime()
        val retryIntervalMs = HardwareCameraPluginRules.selfHealRetryIntervalMs(consecutiveSelfHealFailures)
        if (nowMs - lastSelfHealAttemptMs < retryIntervalMs) return
        if (!selfHealScheduled.compareAndSet(false, true)) return
        lastSelfHealAttemptMs = nowMs
        try {
            controlExecutor.execute {
                try {
                    if (!hasActiveSessionProvider() &&
                        streamDesiredByDart &&
                        !activityStopped &&
                        isScreenInteractiveProvider() &&
                        activity.checkSelfPermission(Manifest.permission.CAMERA) ==
                        PackageManager.PERMISSION_GRANTED
                    ) {
                        runCatching { reopenStream(targetSize, facing, renderMode) }
                            .onFailure { err ->
                                lastOpenFailureMessage = err.message ?: err.toString()
                                Log.w(tag, "Camera stream self-heal attempt failed: ${err.message}", err)
                            }
                        recordOutcome(
                            opened = hasActiveSessionProvider(),
                            isScreenInteractive = isScreenInteractiveProvider(),
                        )
                    }
                } finally {
                    selfHealScheduled.set(false)
                }
            }
        } catch (err: RejectedExecutionException) {
            Log.d(tag, "Self-heal skipped because control executor is shut down: ${err.message}")
            selfHealScheduled.set(false)
        }
    }

    internal fun recordOutcome(opened: Boolean, isScreenInteractive: Boolean) {
        if (opened) {
            consecutiveSelfHealFailures = 0
            return
        }
        if (!isScreenInteractive || activityStopped) return
        consecutiveSelfHealFailures += 1
        if (HardwareCameraPluginRules.shouldSurfaceSelfHealFailure(consecutiveSelfHealFailures)) {
            selfHealExhausted = true
            val reason = lastOpenFailureMessage ?: "camera did not reopen"
            Log.e(tag, "Camera reopen failed $consecutiveSelfHealFailures times; surfacing: $reason")
            pendingRuntimeDisconnectReason.set(reason)
        }
    }
}
