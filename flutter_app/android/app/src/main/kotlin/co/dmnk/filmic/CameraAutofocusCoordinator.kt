package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.params.MeteringRectangle
import android.os.Handler
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/** Abstraction over [Handler.postDelayed] / [Handler.removeCallbacks] for deterministic AF scan timeouts. */
internal interface DelayedTaskScheduler {
    fun postDelayed(task: Runnable, delayMs: Long)
    fun removeCallbacks(task: Runnable)
}

/** Android [Handler]-backed [DelayedTaskScheduler] used by [ActiveCameraSession]. */
internal class HandlerDelayedTaskScheduler(private val handler: Handler) : DelayedTaskScheduler {
    override fun postDelayed(task: Runnable, delayMs: Long) {
        handler.postDelayed(task, delayMs)
    }

    override fun removeCallbacks(task: Runnable) {
        handler.removeCallbacks(task)
    }
}

/** Repeating-preview action returned by [CameraAutofocusCoordinator] state transitions. */
internal data class RepeatingUpdateAction(
    val triggerAf: Boolean,
    val cancelAf: Boolean,
    val triggerScanEpoch: Long? = null,
)

/** Tag attached to `CONTROL_AF_TRIGGER_START` [android.hardware.camera2.CaptureRequest]s (`Bug E3`). */
internal data class AfTriggerRequestTag(
    val scanEpoch: Long,
)

/** Outcome of processing one preview [CaptureResult] in [CameraAutofocusCoordinator]. */
internal data class CaptureFrameAfOutcome(
    val shouldDisarmAfAssist: Boolean,
    val autoReleasedSceneChange: Boolean,
    val latchedTapAeHold: Boolean = false,
)

/** Normalized `[0.0, 1.0]` sub-rectangle inside an unrotated preview buffer. */
internal data class NormalizedRoi(
    val left: Double,
    val top: Double,
    val right: Double,
    val bottom: Double,
) {
    val isValid: Boolean
        get() = left.isFinite() && top.isFinite() && right.isFinite() && bottom.isFinite() &&
            right > left && bottom > top
}

/**
 * Lightweight non-blocking tap-AF scan handle completed by `previewCaptureCallback.onCaptureCompleted`
 * on convergence or by [DelayedTaskScheduler] timeout — with zero `Thread.sleep` blocking.
 */
internal class PendingAfScan(
    val epoch: Long,
    val pulsedAfAssist: Boolean,
    private val scheduler: DelayedTaskScheduler,
    private val convergedOnTimeout: () -> Boolean,
    private val onDisarmAfAssist: () -> Unit,
    private val onFinished: (Long) -> Unit,
    private val onComplete: ((Boolean) -> Unit)?,
) {
    private val completed = AtomicBoolean(false)
    @Volatile private var awaitingTriggerStartFrame: Boolean = false
    @Volatile var triggerStartFrameNumber: Long = CameraAutofocusCoordinator.UNSET_FRAME_NUMBER
        private set

    val timeoutRunnable = Runnable {
        complete(converged = convergedOnTimeout(), disarmAssist = true)
    }

    fun markAwaitingTriggerStartFrame() {
        awaitingTriggerStartFrame = true
    }

    fun clearAwaitingTriggerStartFrame() {
        awaitingTriggerStartFrame = false
    }

    fun recordTriggerStartFrame(frameNumber: Long) {
        if (frameNumber < 0L) {
            return
        }
        val current = triggerStartFrameNumber
        if (current == CameraAutofocusCoordinator.UNSET_FRAME_NUMBER || frameNumber < current) {
            triggerStartFrameNumber = frameNumber
        }
    }

    fun isPreTriggerStartFrame(frameNumber: Long): Boolean {
        if (!awaitingTriggerStartFrame) {
            return false
        }
        val startFrame = triggerStartFrameNumber
        return startFrame == CameraAutofocusCoordinator.UNSET_FRAME_NUMBER || frameNumber < startFrame
    }

    fun isEligibleToCompleteAtFrame(frameNumber: Long): Boolean = !isPreTriggerStartFrame(frameNumber)

    fun complete(converged: Boolean, disarmAssist: Boolean = true): Boolean {
        if (!completed.compareAndSet(false, true)) {
            return false
        }
        scheduler.removeCallbacks(timeoutRunnable)
        onFinished(epoch)
        if (disarmAssist && pulsedAfAssist) {
            onDisarmAfAssist()
        }
        onComplete?.invoke(converged)
        return true
    }
}

/**
 * Coordinates Camera2 autofocus regions, non-blocking tap-AF scans, `CONTROL_AF_SCENE_CHANGE`
 * auto-release, `LENS_STATE` tracking, AE/AF/AWB lock state, live physical aperture telemetry,
 * and event-driven pre-capture AF convergence latches for [ActiveCameraSession].
 */
internal class CameraAutofocusCoordinator(
    private val scheduler: DelayedTaskScheduler,
    initialApertureFNumber: Float? = null,
    initialActivePhysicalCameraId: String? = null,
    private val nowElapsedMs: () -> Long = SystemClock::elapsedRealtime,
) {
    private val scanEpochCounter = AtomicLong(0L)
    private val scanLock = Any()
    private val preCaptureWaiters = CopyOnWriteArrayList<CountDownLatch>()
    private val unpolledAfSceneChanged = AtomicBoolean(false)

    @Volatile private var pendingAfScan: PendingAfScan? = null
    @Volatile private var prevRawAfSceneChanged: Boolean = false
    @Volatile private var afSceneChangeArmedAfterMs: Long = Long.MAX_VALUE
    @Volatile private var sawFrameSinceFocusPoint: Boolean = false

    @Volatile var aeRegionSpecs: List<WeightedMeteringRegion>? = null
        private set
    @Volatile var afRegionSpecs: List<WeightedMeteringRegion>? = null
        private set
    @Volatile var meteringRegions: Array<MeteringRectangle>? = null
        private set
    @Volatile var afMeteringRegions: Array<MeteringRectangle>? = null
        private set

    @Volatile var tapPointAfPinned: Boolean = false
        private set
    @Volatile var tapPointAePinned: Boolean = false
        private set
    @Volatile private var tapPointMeteringPinned: Boolean = false
    @Volatile private var pendingTapAeHold: Boolean = false
    @Volatile private var sawPostTapAeSearching: Boolean = false
    @Volatile private var postTapFramesAfterRegionUpdate: Int = 0
    @Volatile private var tapAeHoldEarliestMs: Long = 0L
    @Volatile private var tapAeHoldDeadlineMs: Long = Long.MAX_VALUE
    @Volatile var continuousTrackingRegions: Boolean = false
        private set
    @Volatile var aeLocked: Boolean = false
        private set
    @Volatile var afLocked: Boolean = false
        private set
    @Volatile private var aeAfAwbLocked: Boolean = false
    @Volatile private var manualWbLocked: Boolean = false
    val awbLocked: Boolean
        get() = aeAfAwbLocked || manualWbLocked
    @Volatile var halfPressAfLocked: Boolean = false
        private set
    @Volatile var manualFocusDiopters: Float? = null
        private set

    @Volatile var latestPreviewFocusDistanceDiopters: Float? = null
        private set
    @Volatile var latestPreviewAfState: Int? = null
        private set
    @Volatile var latestPreviewAeState: Int? = null
        private set
    @Volatile var latestLensState: Int? = null
        private set
    @Volatile var latestAfSceneChanged: Boolean = false
        private set
    @Volatile var latestPreviewAperture: Float? = initialApertureFNumber
        private set
    @Volatile var latestActivePhysicalCameraId: String? = initialActivePhysicalCameraId
        private set
    @Volatile var afTriggerSawScanOrInactive: Boolean = false
        private set

    val isAfLockedOrTapPinned: Boolean
        get() = afLocked || tapPointAfPinned

    val isAeLockedOrTapPinned: Boolean
        get() = aeLocked || tapPointAePinned

    val hasPendingTapAeHold: Boolean
        get() = pendingTapAeHold

    val hasPendingAfScan: Boolean
        get() = pendingAfScan != null

    /**
     * One-shot edge-triggered read of whether a post-lock `CONTROL_AF_SCENE_CHANGE_DETECTED`
     * rising edge auto-released tap AF since the last poll.
     */
    fun consumeAfSceneChanged(): Boolean = unpolledAfSceneChanged.getAndSet(false)

    /**
     * Updates AF/AE regions and schedules a non-blocking [PendingAfScan] when [continuousTracking]
     * is `false` on a focus-capable lens. Removing the legacy `keepPinnedTapAfLock` branch ensures
     * Dart's `1,800 ms` continuous-AF handoff transitions smoothly to region-weighted
     * `CONTROL_AF_MODE_CONTINUOUS_PICTURE` at the tapped ROI.
     */
    fun beginFocusMeteringPoint(
        aeRegions: List<WeightedMeteringRegion>,
        afRegions: List<WeightedMeteringRegion>,
        continuousTracking: Boolean,
        supportsFocusRegions: Boolean,
        minFocusDistanceDiopters: Double,
        pulsedAfAssist: Boolean,
        shutterCapturePending: Boolean,
        isSessionClosed: Boolean,
        isManualExposureActive: Boolean = false,
        supportsExposureRegions: Boolean = true,
        supportsAfLock: Boolean = supportsFocusRegions && minFocusDistanceDiopters > FIXED_FOCUS_MAX_DIOPTERS,
        onDisarmAfAssist: () -> Unit,
        applyRepeatingUpdate: (RepeatingUpdateAction) -> Unit,
        onComplete: ((Boolean) -> Unit)? = null,
    ): Boolean {
        if (isSessionClosed) {
            if (pulsedAfAssist) {
                onDisarmAfAssist()
            }
            onComplete?.invoke(false)
            return false
        }
        val canFocus = supportsFocusRegions &&
            supportsAfLock &&
            minFocusDistanceDiopters > FIXED_FOCUS_MAX_DIOPTERS
        val canMeterExposure = supportsExposureRegions && aeRegions.isNotEmpty()
        if (!canFocus && !canMeterExposure) {
            if (pulsedAfAssist) {
                onDisarmAfAssist()
            }
            onComplete?.invoke(false)
            return false
        }
        val wantsDiscreteWait = !continuousTracking && canFocus && !shutterCapturePending
        supersedePendingScan(
            converged = latestPreviewAfState != CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED,
            disarmAssist = !pulsedAfAssist,
        )

        val hadPreviousAfLock = afLocked || tapPointAfPinned
        val nowMs = nowElapsedMs()
        latestAfSceneChanged = false
        unpolledAfSceneChanged.set(false)
        prevRawAfSceneChanged = true
        sawFrameSinceFocusPoint = false
        afSceneChangeArmedAfterMs = if (wantsDiscreteWait) {
            Long.MAX_VALUE
        } else if (!continuousTracking) {
            nowMs + POST_LOCK_SCENE_CHANGE_GRACE_MS
        } else {
            Long.MAX_VALUE
        }
        val effectiveAeRegions = if (canMeterExposure) aeRegions else null
        val effectiveAfRegions = if (canFocus) afRegions.ifEmpty { aeRegions } else null
        aeRegionSpecs = effectiveAeRegions
        afRegionSpecs = effectiveAfRegions
        meteringRegions = effectiveAeRegions?.map { it.toMeteringRectangle() }?.toTypedArray()
        afMeteringRegions = effectiveAfRegions?.map { it.toMeteringRectangle() }?.toTypedArray()
        manualFocusDiopters = null
        afLocked = false
        halfPressAfLocked = false
        tapPointAePinned = false
        sawPostTapAeSearching = false
        postTapFramesAfterRegionUpdate = 0
        if (!continuousTracking && canMeterExposure) {
            aeLocked = false
            aeAfAwbLocked = false
            if (!isManualExposureActive) {
                pendingTapAeHold = true
                tapAeHoldEarliestMs = nowMs + if (pulsedAfAssist) {
                    POST_AF_ASSIST_AE_SETTLE_MS
                } else {
                    MIN_POST_TAP_AE_SETTLE_MS
                }
                tapAeHoldDeadlineMs = nowMs + if (pulsedAfAssist) {
                    TAP_AE_HOLD_ASSIST_MAX_WAIT_MS
                } else {
                    TAP_AE_HOLD_MAX_WAIT_MS
                }
            } else {
                pendingTapAeHold = false
                tapAeHoldDeadlineMs = Long.MAX_VALUE
            }
        } else {
            if (!continuousTracking) {
                aeLocked = false
                aeAfAwbLocked = false
            }
            pendingTapAeHold = false
            tapAeHoldDeadlineMs = Long.MAX_VALUE
        }
        tapPointAfPinned = !continuousTracking && canFocus
        tapPointMeteringPinned = !continuousTracking && canMeterExposure
        continuousTrackingRegions = continuousTracking

        if (!continuousTracking && canFocus) {
            afTriggerSawScanOrInactive = false
            latestPreviewAfState = CaptureResult.CONTROL_AF_STATE_INACTIVE
        }

        val wrappedDisarmAfAssist: () -> Unit = {
            noteAfAssistDisarmedForTapAeHold()
            onDisarmAfAssist()
        }
        if (!wantsDiscreteWait) {
            val action = RepeatingUpdateAction(
                triggerAf = !continuousTracking && canFocus,
                cancelAf = hadPreviousAfLock,
            )
            applyRepeatingUpdate(action)
            if (pulsedAfAssist) {
                wrappedDisarmAfAssist()
            }
            onComplete?.invoke(true)
            return true
        }

        val epoch = scanEpochCounter.incrementAndGet()
        val scan = registerPendingScan(
            epoch = epoch,
            pulsedAfAssist = pulsedAfAssist,
            onDisarmAfAssist = wrappedDisarmAfAssist,
            onComplete = onComplete,
        )
        val action = RepeatingUpdateAction(
            triggerAf = true,
            cancelAf = hadPreviousAfLock,
            triggerScanEpoch = epoch,
        )
        applyRepeatingUpdate(action)
        val timeoutMs = if (pulsedAfAssist) TAP_AF_SCAN_ASSIST_TIMEOUT_MS else TAP_AF_SCAN_TIMEOUT_MS
        synchronized(scanLock) {
            if (pendingAfScan?.epoch == epoch) {
                scheduler.postDelayed(scan.timeoutRunnable, timeoutMs)
            }
        }
        return true
    }

    /**
     * Clears pinned tap-AF/AE spot regions back to `null` so Camera2 resumes default
     * full-frame multi-zone matrix metering and continuous autofocus without touching
     * active manual sensor exposure or explicit AWB lock state.
     */
    fun resetToFullFrameMetering(
        isSessionClosed: Boolean,
        applyRepeatingUpdate: (RepeatingUpdateAction) -> Unit,
        onComplete: ((Boolean) -> Unit)? = null,
    ): Boolean {
        if (isSessionClosed) {
            onComplete?.invoke(false)
            return false
        }
        val hadPreviousAfLock = afLocked || tapPointAfPinned
        supersedePendingScan(converged = false, disarmAssist = true)
        latestAfSceneChanged = false
        unpolledAfSceneChanged.set(false)
        prevRawAfSceneChanged = true
        sawFrameSinceFocusPoint = false
        afSceneChangeArmedAfterMs = Long.MAX_VALUE
        aeRegionSpecs = null
        afRegionSpecs = null
        meteringRegions = null
        afMeteringRegions = null
        manualFocusDiopters = null
        afLocked = false
        halfPressAfLocked = false
        aeLocked = false
        tapPointAfPinned = false
        clearTapExposureHoldForManualExposure()
        continuousTrackingRegions = false
        applyRepeatingUpdate(
            RepeatingUpdateAction(
                triggerAf = false,
                cancelAf = hadPreviousAfLock,
            ),
        )
        onComplete?.invoke(true)
        return true
    }

    fun notifyAfTriggerCaptureSubmitting(scanEpoch: Long) {
        synchronized(scanLock) {
            if (pendingAfScan?.epoch == scanEpoch) {
                pendingAfScan?.markAwaitingTriggerStartFrame()
            }
        }
    }

    fun clearAfTriggerCaptureSubmitting(scanEpoch: Long) {
        synchronized(scanLock) {
            if (pendingAfScan?.epoch == scanEpoch) {
                pendingAfScan?.clearAwaitingTriggerStartFrame()
            }
        }
    }

    fun onAfTriggerCaptureStarted(scanEpoch: Long, frameNumber: Long) {
        synchronized(scanLock) {
            if (pendingAfScan?.epoch == scanEpoch) {
                pendingAfScan?.recordTriggerStartFrame(frameNumber)
            }
        }
    }

    private fun registerPendingScan(
        epoch: Long,
        pulsedAfAssist: Boolean,
        onDisarmAfAssist: () -> Unit,
        onComplete: ((Boolean) -> Unit)?,
    ): PendingAfScan {
        val scan = PendingAfScan(
            epoch = epoch,
            pulsedAfAssist = pulsedAfAssist,
            scheduler = scheduler,
            convergedOnTimeout = { latestPreviewAfState != CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED },
            onDisarmAfAssist = onDisarmAfAssist,
            onFinished = { finishedEpoch ->
                val wasActiveScan = synchronized(scanLock) {
                    if (pendingAfScan?.epoch == finishedEpoch) {
                        pendingAfScan = null
                        true
                    } else {
                        false
                    }
                }
                if (wasActiveScan && tapPointAfPinned) {
                    afSceneChangeArmedAfterMs = nowElapsedMs() + POST_LOCK_SCENE_CHANGE_GRACE_MS
                    if (sawFrameSinceFocusPoint) {
                        prevRawAfSceneChanged = latestAfSceneChanged
                    }
                }
            },
            onComplete = onComplete,
        )
        synchronized(scanLock) {
            pendingAfScan = scan
        }
        return scan
    }

    fun supersedePendingScan(converged: Boolean = false, disarmAssist: Boolean = true) {
        val previous = synchronized(scanLock) {
            val current = pendingAfScan
            pendingAfScan = null
            current
        }
        previous?.complete(converged = converged, disarmAssist = disarmAssist)
    }

    private fun noteAfAssistDisarmedForTapAeHold() {
        if (!pendingTapAeHold) return
        val nowMs = nowElapsedMs()
        sawPostTapAeSearching = false
        postTapFramesAfterRegionUpdate = 0
        tapAeHoldEarliestMs = maxOf(tapAeHoldEarliestMs, nowMs + POST_AF_ASSIST_AE_SETTLE_MS)
        tapAeHoldDeadlineMs = maxOf(tapAeHoldDeadlineMs, nowMs + TAP_AE_HOLD_POST_ASSIST_MAX_WAIT_MS)
    }

    fun clearTapExposureHoldForManualExposure() {
        pendingTapAeHold = false
        sawPostTapAeSearching = false
        postTapFramesAfterRegionUpdate = 0
        tapAeHoldDeadlineMs = Long.MAX_VALUE
        tapPointAePinned = false
        tapPointMeteringPinned = false
    }

    /**
     * Locks or unlocks AE, AF, and AWB together:
     * - `locked == true`: enables `CONTROL_AWB_LOCK = true` and skips redundant `CONTROL_AF_TRIGGER_START`
     *   when AF is unsupported (fixed-focus) or already converged (`FOCUSED_LOCKED` / `PASSIVE_FOCUSED`).
     * - `locked == false`: clears AE/AF-coupled AWB lock while preserving independent [manualWbLocked]
     *   and active manual exposure.
     */
    fun setAeAfLock(
        locked: Boolean,
        exposureTracker: BoundedAutoExposureTracker,
        minFocusDistanceDiopters: Double,
        supportsAfLock: Boolean = minFocusDistanceDiopters > FIXED_FOCUS_MAX_DIOPTERS,
    ): RepeatingUpdateAction {
        val hadActiveAfTrigger = afLocked || tapPointAfPinned
        unpolledAfSceneChanged.set(false)
        latestAfSceneChanged = false
        clearTapExposureHoldForManualExposure()
        aeLocked = locked
        afLocked = locked && supportsAfLock
        aeAfAwbLocked = locked
        halfPressAfLocked = false
        if (locked) {
            val alreadyConverged = latestPreviewAfState == CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED ||
                latestPreviewAfState == CaptureResult.CONTROL_AF_STATE_PASSIVE_FOCUSED
            val shouldTriggerAf = supportsAfLock &&
                manualFocusDiopters == null &&
                minFocusDistanceDiopters > FIXED_FOCUS_MAX_DIOPTERS &&
                !alreadyConverged
            if (shouldTriggerAf) {
                afTriggerSawScanOrInactive = false
            }
            return RepeatingUpdateAction(triggerAf = shouldTriggerAf, cancelAf = false)
        }
        supersedePendingScan(
            converged = latestPreviewAfState != CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED,
            disarmAssist = true,
        )
        afSceneChangeArmedAfterMs = Long.MAX_VALUE
        aeRegionSpecs = null
        afRegionSpecs = null
        meteringRegions = null
        afMeteringRegions = null
        tapPointAfPinned = false
        tapPointMeteringPinned = false
        continuousTrackingRegions = false
        if (!exposureTracker.isManualExposureActive) {
            exposureTracker.clearManualExposure()
        }
        manualFocusDiopters = null
        return RepeatingUpdateAction(triggerAf = false, cancelAf = hadActiveAfTrigger)
    }

    /**
     * Locks or unlocks hardware ISP white balance (`CONTROL_AWB_LOCK`) independently of
     * AE/AF lock without touching [aeLocked], [afLocked], or active AF scans.
     */
    fun setWhiteBalanceLock(locked: Boolean) {
        manualWbLocked = locked
    }

    fun setManualFocus(focusDioptersOrNorm: Double, minFocusDistanceDiopters: Double): RepeatingUpdateAction {
        val hadActiveAfTrigger = afLocked || tapPointAfPinned
        supersedePendingScan(converged = false, disarmAssist = true)
        unpolledAfSceneChanged.set(false)
        latestAfSceneChanged = false
        afSceneChangeArmedAfterMs = Long.MAX_VALUE
        halfPressAfLocked = false
        if (!aeLocked) {
            clearTapExposureHoldForManualExposure()
        }
        if (focusDioptersOrNorm < 0.0 || minFocusDistanceDiopters <= FIXED_FOCUS_MAX_DIOPTERS) {
            manualFocusDiopters = null
            afLocked = false
            tapPointAfPinned = false
            if (!aeLocked) {
                aeRegionSpecs = null
                afRegionSpecs = null
                meteringRegions = null
                afMeteringRegions = null
                continuousTrackingRegions = false
            }
            return RepeatingUpdateAction(triggerAf = false, cancelAf = hadActiveAfTrigger)
        }
        val maxDiopters = minFocusDistanceDiopters.toFloat().coerceAtLeast(0.0f)
        manualFocusDiopters = focusDioptersOrNorm.toFloat().coerceIn(0.0f, maxDiopters)
        aeRegionSpecs = null
        afRegionSpecs = null
        meteringRegions = null
        afMeteringRegions = null
        tapPointAfPinned = false
        tapPointMeteringPinned = false
        continuousTrackingRegions = false
        afLocked = false
        return RepeatingUpdateAction(triggerAf = false, cancelAf = hadActiveAfTrigger)
    }

    fun armShutterHalfPressLock() {
        afTriggerSawScanOrInactive = false
        if (!aeLocked) {
            halfPressAfLocked = true
        }
        afLocked = true
    }

    fun releaseHalfPressAfLockIfNeeded(): Boolean {
        if (!halfPressAfLocked) {
            return false
        }
        halfPressAfLocked = false
        if (!aeLocked && !tapPointAfPinned && manualFocusDiopters == null) {
            afLocked = false
            return true
        }
        return false
    }

    /**
     * Processes per-frame AF/AE/lens/scene-change/aperture metadata on the Camera2 callback thread.
     */
    fun recordPreviewCaptureMetadata(
        focusDistanceDiopters: Float?,
        afState: Int?,
        lensState: Int?,
        afSceneChanged: Boolean,
        apertureFNumber: Float?,
        activePhysicalCameraId: String?,
        afAssistPulseActive: Boolean,
        aeState: Int? = null,
        frameNumber: Long = UNSET_FRAME_NUMBER,
    ): CaptureFrameAfOutcome {
        if (focusDistanceDiopters != null && focusDistanceDiopters >= 0.0f) {
            latestPreviewFocusDistanceDiopters = focusDistanceDiopters
        }
        if (aeState != null) {
            latestPreviewAeState = aeState
        }
        latestLensState = lensState
        if (apertureFNumber != null && apertureFNumber.isFinite() && apertureFNumber > 0.0f) {
            latestPreviewAperture = apertureFNumber
        }
        if (!activePhysicalCameraId.isNullOrEmpty()) {
            latestActivePhysicalCameraId = activePhysicalCameraId
        }

        var shouldDisarmAfAssist = false
        if (afState != null) {
            val activeScan = synchronized(scanLock) { pendingAfScan }
            val preTriggerStart = activeScan?.isPreTriggerStartFrame(frameNumber) ?: false
            if (afState == CaptureResult.CONTROL_AF_STATE_INACTIVE ||
                (!preTriggerStart &&
                    (afState == CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN ||
                        afState == CaptureResult.CONTROL_AF_STATE_PASSIVE_SCAN))
            ) {
                afTriggerSawScanOrInactive = true
            }
            if (!preTriggerStart) {
                latestPreviewAfState = afState
            } else if (afState == CaptureResult.CONTROL_AF_STATE_INACTIVE) {
                latestPreviewAfState = CaptureResult.CONTROL_AF_STATE_INACTIVE
            }
            if (afTriggerSawScanOrInactive &&
                (afState == CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED ||
                    afState == CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED)
            ) {
                val converged = afState != CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED
                if (activeScan != null) {
                    if (activeScan.isEligibleToCompleteAtFrame(frameNumber)) {
                        activeScan.complete(converged = converged, disarmAssist = true)
                    }
                } else if (afAssistPulseActive) {
                    shouldDisarmAfAssist = true
                }
            }
        }

        sawFrameSinceFocusPoint = true
        val noPendingScan = synchronized(scanLock) { pendingAfScan == null }
        val assistStillIlluminated = afAssistPulseActive && !shouldDisarmAfAssist
        if (shouldDisarmAfAssist) {
            noteAfAssistDisarmedForTapAeHold()
        } else if (assistStillIlluminated && pendingTapAeHold) {
            val nowMs = nowElapsedMs()
            sawPostTapAeSearching = false
            postTapFramesAfterRegionUpdate = 0
            tapAeHoldEarliestMs = maxOf(tapAeHoldEarliestMs, nowMs + POST_AF_ASSIST_AE_SETTLE_MS)
            tapAeHoldDeadlineMs = maxOf(tapAeHoldDeadlineMs, nowMs + TAP_AE_HOLD_POST_ASSIST_MAX_WAIT_MS)
        }

        var latchedTapAeHold = false
        if (pendingTapAeHold && !assistStillIlluminated) {
            postTapFramesAfterRegionUpdate += 1
            if (aeState == CaptureResult.CONTROL_AE_STATE_SEARCHING ||
                aeState == CaptureResult.CONTROL_AE_STATE_PRECAPTURE
            ) {
                sawPostTapAeSearching = true
            }
            val nowMs = nowElapsedMs()
            val aeConvergedAfterSearch = sawPostTapAeSearching && isAeConvergedForTapHold(aeState)
            val aeConvergedSteady = postTapFramesAfterRegionUpdate >= MIN_POST_TAP_AE_CONVERGED_FRAMES &&
                nowMs >= tapAeHoldEarliestMs &&
                isAeConvergedForTapHold(aeState)
            val deadlineReached = nowMs >= tapAeHoldDeadlineMs
            if (noPendingScan && (aeConvergedAfterSearch || aeConvergedSteady || deadlineReached)) {
                pendingTapAeHold = false
                tapAeHoldDeadlineMs = Long.MAX_VALUE
                if (tapPointMeteringPinned && !aeLocked && !aeAfAwbLocked) {
                    tapPointAePinned = true
                    latchedTapAeHold = true
                }
            }
        }

        val risingEdge = afSceneChanged && !prevRawAfSceneChanged
        prevRawAfSceneChanged = afSceneChanged
        latestAfSceneChanged = afSceneChanged
        var autoReleasedSceneChange = false
        if (risingEdge &&
            (tapPointAfPinned || tapPointAePinned) &&
            !aeLocked &&
            noPendingScan &&
            nowElapsedMs() >= afSceneChangeArmedAfterMs
        ) {
            tapPointAfPinned = false
            tapPointAePinned = false
            tapPointMeteringPinned = false
            pendingTapAeHold = false
            tapAeHoldDeadlineMs = Long.MAX_VALUE
            latchedTapAeHold = false
            continuousTrackingRegions = true
            afSceneChangeArmedAfterMs = Long.MAX_VALUE
            unpolledAfSceneChanged.set(true)
            autoReleasedSceneChange = true
        }

        if (preCaptureWaiters.isNotEmpty() && isPreCaptureAfSettled(latestPreviewAfState, latestLensState)) {
            preCaptureWaiters.forEach { latch -> latch.countDown() }
        }

        return CaptureFrameAfOutcome(
            shouldDisarmAfAssist = shouldDisarmAfAssist,
            autoReleasedSceneChange = autoReleasedSceneChange,
            latchedTapAeHold = latchedTapAeHold,
        )
    }

    /**
     * Event-driven pre-capture AF convergence barrier using [CountDownLatch] signalled directly
     * from [recordPreviewCaptureMetadata] — zero `Thread.sleep` polling.
     */
    fun awaitPreCaptureAfConvergence(
        timeoutMs: Long,
        isSessionClosed: () -> Boolean = { false },
    ): Boolean {
        if (isSessionClosed()) {
            return false
        }
        if (!isAfScanningOrLensMoving(latestPreviewAfState, latestLensState)) {
            return true
        }
        val latch = CountDownLatch(1)
        preCaptureWaiters.add(latch)
        try {
            if (isSessionClosed() || isPreCaptureAfSettled(latestPreviewAfState, latestLensState)) {
                return !isSessionClosed()
            }
            val convergedInTime = latch.await(timeoutMs.coerceAtLeast(0L), TimeUnit.MILLISECONDS)
            return convergedInTime && !isSessionClosed()
        } catch (err: InterruptedException) {
            Log.w(TAG, "Interrupted while awaiting pre-capture AF convergence", err)
            Thread.currentThread().interrupt()
            return false
        } finally {
            preCaptureWaiters.remove(latch)
        }
    }

    fun onSessionClosed() {
        aeAfAwbLocked = false
        manualWbLocked = false
        supersedePendingScan(converged = false, disarmAssist = false)
        preCaptureWaiters.forEach { latch -> latch.countDown() }
        preCaptureWaiters.clear()
    }

    companion object {
        private const val TAG = "FilmicAfCoordinator"
        const val UNSET_FRAME_NUMBER = -1L
        const val FIXED_FOCUS_MAX_DIOPTERS = 0.0
        const val TAP_AF_SCAN_TIMEOUT_MS = 700L
        const val TAP_AF_SCAN_ASSIST_TIMEOUT_MS = 1_100L
        const val POST_LOCK_SCENE_CHANGE_GRACE_MS = 600L
        const val MIN_POST_TAP_AE_CONVERGED_FRAMES = 4
        const val MIN_POST_TAP_AE_SETTLE_MS = 160L
        const val POST_AF_ASSIST_AE_SETTLE_MS = 220L
        const val TAP_AE_HOLD_MAX_WAIT_MS = 900L
        const val TAP_AE_HOLD_ASSIST_MAX_WAIT_MS = 1_350L
        const val TAP_AE_HOLD_POST_ASSIST_MAX_WAIT_MS = 600L

        fun isAeConvergedForTapHold(aeState: Int?): Boolean =
            aeState == CaptureResult.CONTROL_AE_STATE_CONVERGED ||
                aeState == CaptureResult.CONTROL_AE_STATE_FLASH_REQUIRED ||
                aeState == CaptureResult.CONTROL_AE_STATE_LOCKED

        fun isAfScanningOrLensMoving(afState: Int?, lensState: Int?): Boolean =
            afState == CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN ||
                afState == CaptureResult.CONTROL_AF_STATE_PASSIVE_SCAN ||
                lensState == CameraMetadata.LENS_STATE_MOVING

        fun isPreCaptureAfSettled(afState: Int?, lensState: Int?): Boolean {
            val afSettled = afState == CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED ||
                afState == CaptureResult.CONTROL_AF_STATE_PASSIVE_FOCUSED ||
                afState == CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED ||
                afState == CaptureResult.CONTROL_AF_STATE_PASSIVE_UNFOCUSED
            return afSettled && lensState != CameraMetadata.LENS_STATE_MOVING
        }
    }
}
