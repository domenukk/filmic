package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureResult
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for discrete tap focus-and-exposure hold (`tapPointAfPinned` + `tapPointAePinned`)
 * in [CameraAutofocusCoordinator] and its interaction with [BoundedAutoExposureTracker],
 * AF-assist torch pulses, `CONTROL_AF_SCENE_CHANGE`, continuous tracking, and manual overrides.
 */
class TapFocusAndExposureHoldTest {
    private class ManualClockScheduler : DelayedTaskScheduler {
        private data class ScheduledEntry(
            val runnable: Runnable,
            val triggerAtMs: Long,
        )

        var nowMs: Long = 0L
            private set

        private val queue = mutableListOf<ScheduledEntry>()

        override fun postDelayed(task: Runnable, delayMs: Long) {
            queue.add(ScheduledEntry(task, nowMs + delayMs.coerceAtLeast(0L)))
        }

        override fun removeCallbacks(task: Runnable) {
            queue.removeAll { it.runnable === task }
        }

        fun advanceBy(deltaMs: Long) {
            nowMs += deltaMs.coerceAtLeast(0L)
            while (true) {
                val ready = queue
                    .filter { it.triggerAtMs <= nowMs }
                    .minByOrNull { it.triggerAtMs }
                    ?: break
                queue.remove(ready)
                ready.runnable.run()
            }
        }
    }

    private fun buildRegions(): List<WeightedMeteringRegion> {
        val activeRect = SensorPixelRect(0, 0, SENSOR_W, SENSOR_H)
        return CameraSessionConfigurer.buildDualWeightAfRegions(
            activeRect = activeRect,
            focusCenterX = TAP_X,
            focusCenterY = TAP_Y,
            maxAfRegions = DUAL_REGIONS,
        )
    }

    @Test
    fun discreteTapMetersSubjectThenLatchesAeHoldUntilSceneChangeOrTrackingRelease() {
        val scheduler = ManualClockScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val tracker = BoundedAutoExposureTracker()
        val regions = buildRegions()
        var repeatingUpdates = 0

        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = { repeatingUpdates += 1 },
        )

        // Immediately on tap: AF is pinned (`CONTROL_AF_MODE_AUTO`), while AE stays unlocked so
        // Camera2 actively meters the newly tapped `CONTROL_AE_REGIONS`!
        assertEquals(EXPECTED_SINGLE_UPDATE, repeatingUpdates)
        assertTrue(coordinator.tapPointAfPinned)
        assertTrue(coordinator.hasPendingTapAeHold)
        assertFalse(coordinator.tapPointAePinned)
        assertFalse(coordinator.isAeLockedOrTapPinned)
        assertFalse(coordinator.aeLocked)

        // Frame 1: AF scanning + AE searching at tapped subject -> still unlocked while metering.
        scheduler.advanceBy(FRAME_INTERVAL_MS)
        val scanOutcome = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        assertFalse(scanOutcome.latchedTapAeHold)
        assertFalse(coordinator.isAeLockedOrTapPinned)

        // Frame 2: AF locks (`FOCUSED_LOCKED`), AE still searching -> waits for AE convergence!
        scheduler.advanceBy(FRAME_INTERVAL_MS)
        val afDoneAeSearching = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        assertFalse(coordinator.hasPendingAfScan)
        assertFalse(afDoneAeSearching.latchedTapAeHold)
        assertTrue(coordinator.hasPendingTapAeHold)
        assertFalse(coordinator.isAeLockedOrTapPinned)

        // Frame 3: AE converges on the tapped subject -> latches `tapPointAePinned = true` while
        // keeping explicit `aeLocked == false` (so `AE·AF L` badge is not shown and scene-change can release).
        scheduler.advanceBy(FRAME_INTERVAL_MS)
        val convergedOutcome = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
        )
        assertTrue(convergedOutcome.latchedTapAeHold)
        assertTrue(coordinator.tapPointAePinned)
        assertTrue(coordinator.isAeLockedOrTapPinned)
        assertFalse(coordinator.aeLocked)
        assertFalse(coordinator.hasPendingTapAeHold)

        // Bounded AE luma sampling must stay suppressed while `isAeLockedOrTapPinned` holds exposure.
        val bounds = SensorExposureBounds(MIN_EXP_NS, MAX_EXP_NS, MIN_ISO, MAX_ISO)
        tracker.setAutoExposureLimits(
            minExposureTimeNs = 0L,
            maxExposureTimeNs = HANDHELD_SHUTTER_NS,
            minIso = 0,
            maxIso = 0,
            sensorBounds = bounds,
            nowElapsedMs = scheduler.nowMs,
        )
        assertFalse(
            tracker.shouldSamplePreviewLuma(
                nowElapsedMs = scheduler.nowMs + LUMA_SAMPLE_STEP_MS,
                isClosed = false,
                aeLocked = coordinator.isAeLockedOrTapPinned,
                afAssistPulseActive = false,
                autoFlashActive = false,
            ),
        )

        // Post-grace `CONTROL_AF_SCENE_CHANGE` rising edge releases BOTH focus and exposure holds!
        scheduler.advanceBy(CameraAutofocusCoordinator.POST_LOCK_SCENE_CHANGE_GRACE_MS + GRACE_MARGIN_MS)
        val releaseOutcome = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = true,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_LOCKED,
        )
        assertTrue(releaseOutcome.autoReleasedSceneChange)
        assertFalse(releaseOutcome.latchedTapAeHold)
        assertFalse(coordinator.tapPointAfPinned)
        assertFalse(coordinator.tapPointAePinned)
        assertFalse(coordinator.isAeLockedOrTapPinned)
    }

    @Test
    fun afAssistPulseDelaysTapAeHoldUntilTorchDisarmsAndAmbientAeSettles() {
        val scheduler = ManualClockScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val regions = buildRegions()
        var assistActive = true

        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_DIOPTERS,
            pulsedAfAssist = true,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            onDisarmAfAssist = { assistActive = false },
            applyRepeatingUpdate = {},
        )

        // While 20% AF-assist torch is on, AE must NOT latch onto torch-illuminated brightness.
        scheduler.advanceBy(FRAME_INTERVAL_MS)
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = assistActive,
            aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
        )
        assertFalse(coordinator.tapPointAePinned)

        // AF converges -> disarms AF-assist torch, still waits for post-torch ambient AE settle!
        scheduler.advanceBy(FRAME_INTERVAL_MS)
        val afLockFrame = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = true,
            aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
        )
        assertFalse(assistActive)
        assertFalse(afLockFrame.latchedTapAeHold)
        assertFalse(coordinator.tapPointAePinned)

        // Ambient AE searches after LED turns off, then converges -> now `tapPointAePinned` latches!
        scheduler.advanceBy(FRAME_INTERVAL_MS)
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        assertFalse(coordinator.tapPointAePinned)

        scheduler.advanceBy(FRAME_INTERVAL_MS)
        val ambientSettled = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SUBJECT_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
        )
        assertTrue(ambientSettled.latchedTapAeHold)
        assertTrue(coordinator.tapPointAePinned)
    }

    @Test
    fun continuousTrackingManualFocusAndManualExposureReleaseTapAeHoldCleanly() {
        val scheduler = ManualClockScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val regions = buildRegions()

        // Fixed-focus lens (`minFocusDistanceDiopters == 0.0`) still meters & holds AE after steady frames!
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = false,
            minFocusDistanceDiopters = CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        repeat(CameraAutofocusCoordinator.MIN_POST_TAP_AE_CONVERGED_FRAMES) {
            scheduler.advanceBy(STEADY_AE_FRAME_MS)
            coordinator.recordPreviewCaptureMetadata(
                focusDistanceDiopters = FIXED_FOCUS_DIOPTERS,
                afState = CaptureResult.CONTROL_AF_STATE_INACTIVE,
                lensState = CameraMetadata.LENS_STATE_STATIONARY,
                afSceneChanged = false,
                apertureFNumber = DEFAULT_APERTURE,
                activePhysicalCameraId = MAIN_PHYS_ID,
                afAssistPulseActive = false,
                aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
            )
        }
        assertTrue(coordinator.tapPointAePinned)
        assertFalse(coordinator.tapPointAfPinned)
        assertFalse(coordinator.awbLocked)
        assertNull(coordinator.afMeteringRegions)

        // Manual exposure clears `tapPointAePinned` while preserving `tapPointAfPinned` on AF cameras.
        coordinator.clearTapExposureHoldForManualExposure()
        assertFalse(coordinator.tapPointAePinned)
        assertFalse(coordinator.tapPointAfPinned)

        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        coordinator.clearTapExposureHoldForManualExposure()
        assertFalse(coordinator.tapPointAePinned)
        assertTrue(coordinator.tapPointAfPinned)

        // Re-tap and latch via `SEARCHING -> FLASH_REQUIRED`, then release via `continuousTracking = true`.
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = false,
            minFocusDistanceDiopters = CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = FIXED_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_INACTIVE,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = FIXED_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_INACTIVE,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = DEFAULT_APERTURE,
            activePhysicalCameraId = MAIN_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_FLASH_REQUIRED,
        )
        assertTrue(coordinator.tapPointAePinned)

        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = true,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        assertFalse(coordinator.tapPointAfPinned)
        assertFalse(coordinator.tapPointAePinned)

        // `setManualFocus(-1.0)` (`setAutoFocus()`) clears regions and tap AE hold when `!aeLocked`.
        coordinator.setManualFocus(CLEAR_MF_SENTINEL, AF_CAPABLE_DIOPTERS)
        assertNull(coordinator.meteringRegions)
        assertNull(coordinator.afMeteringRegions)
        assertFalse(coordinator.isAeLockedOrTapPinned)
    }

    private companion object {
        const val SENSOR_W = 4080
        const val SENSOR_H = 3060
        const val TAP_X = 1200
        const val TAP_Y = 900
        const val DUAL_REGIONS = 2
        const val EXPECTED_SINGLE_UPDATE = 1
        const val AF_CAPABLE_DIOPTERS = 10.0
        const val SUBJECT_DIOPTERS = 1.2f
        const val FIXED_FOCUS_DIOPTERS = 0.0f
        const val DEFAULT_APERTURE = 1.7f
        const val MAIN_PHYS_ID = "2"
        const val FRAME_INTERVAL_MS = 33L
        const val STEADY_AE_FRAME_MS = 50L
        const val LUMA_SAMPLE_STEP_MS = 200L
        const val GRACE_MARGIN_MS = 25L
        const val MIN_EXP_NS = 50_000L
        const val MAX_EXP_NS = 500_000_000L
        const val HANDHELD_SHUTTER_NS = 16_666_667L
        const val MIN_ISO = 50
        const val MAX_ISO = 12_800
        const val CLEAR_MF_SENTINEL = -1.0
    }
}
