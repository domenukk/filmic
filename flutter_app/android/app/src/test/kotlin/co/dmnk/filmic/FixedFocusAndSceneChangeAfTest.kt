package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureResult
import java.util.concurrent.atomic.AtomicBoolean
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for fixed-focus ultrawide capability honesty (`CameraSelector`), fixed-focus
 * Camera2 spot-exposure metering + AE hold (`CameraAutofocusCoordinator`, `ActiveCameraPreviewRequests`,
 * `StillRequests`), post-lock `CONTROL_AF_SCENE_CHANGE` edge gating, and pre-trigger AF frame filtering.
 */
class FixedFocusAndSceneChangeAfTest {

    private class TestScheduler : DelayedTaskScheduler {
        private data class Entry(val task: Runnable, val dueMs: Long)

        var nowMs: Long = 0L
            private set
        private val queue = ArrayList<Entry>()

        override fun postDelayed(task: Runnable, delayMs: Long) {
            queue.add(Entry(task, nowMs + delayMs))
        }

        override fun removeCallbacks(task: Runnable) {
            queue.removeAll { it.task === task }
        }

        fun advanceBy(deltaMs: Long) {
            nowMs += deltaMs
            while (true) {
                val due = queue.firstOrNull { it.dueMs <= nowMs } ?: break
                queue.remove(due)
                due.task.run()
            }
        }
    }

    @Test
    fun fixedFocusUltrawideNeverLeaksLogicalAfRegionsWhilePreservingSpotAeAndAeLock() {
        // Pixel Fold / Pixel 6/7 / Galaxy base fixed-focus ultrawide: MFD=0.0, afModes=[OFF],
        // physicalMaxAfRegions=null (or even bogus 1), logicalMaxAfRegions=1, logicalMaxAeRegions=1.
        for (afModes in listOf(
            intArrayOf(CameraMetadata.CONTROL_AF_MODE_OFF),
            intArrayOf(CameraMetadata.CONTROL_AF_MODE_OFF, CameraMetadata.CONTROL_AF_MODE_EDOF),
            IntArray(0),
        )) {
            for (physMaxAf in listOf<Int?>(null, 0, 1)) {
                val caps = CameraSelector.resolveControlCapabilitiesFromMetadata(
                    physicalMaxAfRegions = physMaxAf,
                    logicalMaxAfRegions = 1,
                    physicalMaxAeRegions = null,
                    logicalMaxAeRegions = 1,
                    physicalAeLockAvailable = null,
                    logicalAeLockAvailable = true,
                    afModes = afModes,
                    rawMinFocusDiopters = 0.0f,
                    faceDetectModes = intArrayOf(CameraMetadata.STATISTICS_FACE_DETECT_MODE_SIMPLE),
                    rawFocusCalibration = CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_CALIBRATED,
                    isPhysicalSubCamera = true,
                )
                assertEquals(0, caps.maxAfRegions)
                assertFalse(caps.supportsFocusRegions)
                assertFalse(caps.supportsAfLock)
                assertFalse(caps.supportsManualFocus)
                assertEquals(0.0, caps.minFocusDiopters, DOUBLE_EPS)
                assertEquals(FocusCalibrationWire.UNCALIBRATED, caps.focusCalibration)
                assertEquals(1, caps.maxAeRegions)
                assertTrue(caps.supportsExposureRegions)
                assertTrue(caps.supportsAeLock)
                assertTrue(caps.supportsFaceDetection)
            }
        }

        // AF-capable macro ultrawide (MFD=12.5, afModes=[OFF, AUTO, MACRO, CONTINUOUS_PICTURE]) keeps full PDAF + AE.
        val afUltrawide = CameraSelector.resolveControlCapabilitiesFromMetadata(
            physicalMaxAfRegions = null,
            logicalMaxAfRegions = 1,
            physicalMaxAeRegions = 1,
            logicalMaxAeRegions = 1,
            physicalAeLockAvailable = true,
            logicalAeLockAvailable = true,
            afModes = intArrayOf(
                CameraMetadata.CONTROL_AF_MODE_OFF,
                CameraMetadata.CONTROL_AF_MODE_AUTO,
                CameraMetadata.CONTROL_AF_MODE_MACRO,
                CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
            ),
            rawMinFocusDiopters = MACRO_UW_DIOPTERS,
            faceDetectModes = IntArray(0),
            rawFocusCalibration = CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_CALIBRATED,
            isPhysicalSubCamera = true,
        )
        assertEquals(1, afUltrawide.maxAfRegions)
        assertTrue(afUltrawide.supportsFocusRegions)
        assertTrue(afUltrawide.supportsAfLock)
        assertTrue(afUltrawide.supportsManualFocus)
        assertTrue(afUltrawide.supportsExposureRegions)
        assertTrue(afUltrawide.supportsAeLock)
        assertEquals(FocusCalibrationWire.CALIBRATED, afUltrawide.focusCalibration)

        val vendorFaceAndNoManual = CameraSelector.resolveControlCapabilitiesFromMetadata(
            physicalMaxAfRegions = 1,
            logicalMaxAfRegions = 1,
            physicalMaxAeRegions = 1,
            logicalMaxAeRegions = 1,
            physicalAeLockAvailable = true,
            logicalAeLockAvailable = true,
            afModes = intArrayOf(
                CameraMetadata.CONTROL_AF_MODE_OFF,
                CameraMetadata.CONTROL_AF_MODE_AUTO,
            ),
            rawMinFocusDiopters = MACRO_UW_DIOPTERS,
            faceDetectModes = intArrayOf(
                CameraMetadata.STATISTICS_FACE_DETECT_MODE_OFF,
                CameraMetadata.STATISTICS_FACE_DETECT_MODE_SIMPLE,
                CameraMetadata.STATISTICS_FACE_DETECT_MODE_FULL,
                100,
            ),
            rawFocusCalibration = CameraMetadata.LENS_INFO_FOCUS_DISTANCE_CALIBRATION_CALIBRATED,
            isPhysicalSubCamera = false,
            hasManualSensorCapability = false,
        )
        assertEquals(CameraMetadata.STATISTICS_FACE_DETECT_MODE_FULL, vendorFaceAndNoManual.maxFaceDetectMode)
        assertFalse(vendorFaceAndNoManual.supportsManualFocus)
    }

    @Test
    fun fixedFocusSpotExposureMetersRoiSkipsAfTriggerKeepsAfModeOffAndLatchesAeHoldWithoutAwbLock() {
        val scheduler = TestScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val tracker = BoundedAutoExposureTracker()
        val activeRect = SensorPixelRect(0, 0, UW_W, UW_H)
        val tappedAeRect = CameraSessionConfigurer.buildMeteringPixelRect(
            activeRect = activeRect,
            normX = 0.25,
            normY = 0.35,
            sensorLeft = 800,
            sensorTop = 900,
            sensorRight = 1200,
            sensorBottom = 1300,
        )
        val aeRegions = listOf(WeightedMeteringRegion(tappedAeRect, CameraSessionConfigurer.AF_CORE_WEIGHT))
        val fixedAfModes = intArrayOf(CameraMetadata.CONTROL_AF_MODE_OFF)

        var firstAction: RepeatingUpdateAction? = null
        val completed = AtomicBoolean(false)
        val accepted = coordinator.beginFocusMeteringPoint(
            aeRegions = aeRegions,
            afRegions = emptyList(),
            continuousTracking = false,
            supportsFocusRegions = false,
            minFocusDistanceDiopters = CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            isManualExposureActive = false,
            supportsExposureRegions = true,
            supportsAfLock = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = { firstAction = it },
            onComplete = { ok -> completed.set(ok) },
        )
        assertTrue(accepted)
        assertTrue(completed.get())
        assertEquals(RepeatingUpdateAction(triggerAf = false, cancelAf = false), firstAction)
        assertEquals(aeRegions, coordinator.aeRegionSpecs)
        assertNull(coordinator.afRegionSpecs)
        assertNull(coordinator.afMeteringRegions)
        assertFalse(coordinator.tapPointAfPinned)
        assertFalse(coordinator.afLocked)
        assertTrue(coordinator.hasPendingTapAeHold)
        assertFalse(coordinator.tapPointAePinned)
        assertFalse(coordinator.awbLocked)

        // While metering tapped ROI: AF mode is CONTROL_AF_MODE_OFF, AE regions applied, AE & AWB unlocked.
        val meteringDecision = ActiveCameraPreviewRequests.resolvePreview3AControls(
            availableAfModes = fixedAfModes,
            supportsFocusRegions = false,
            supportsExposureRegions = true,
            supportsAeLock = true,
            supportsAfLock = false,
            supportsManualFocus = false,
            hasAfRegions = coordinator.afRegionSpecs != null,
            hasAeRegions = coordinator.aeRegionSpecs != null,
            manualFocusDiopters = coordinator.manualFocusDiopters,
            isAfLockedOrTapPinned = coordinator.isAfLockedOrTapPinned,
            isAeLockedOrTapPinned = coordinator.isAeLockedOrTapPinned,
            awbLocked = coordinator.awbLocked,
            videoRecordingActive = false,
            isManualOrBoundedAeOverride = false,
        )
        assertEquals(CameraMetadata.CONTROL_AF_MODE_OFF, meteringDecision.afMode)
        assertNull(meteringDecision.manualFocusDistanceDiopters)
        assertFalse(meteringDecision.applyAfRegions)
        assertTrue(meteringDecision.applyAeRegions)
        assertFalse(meteringDecision.aeLocked)
        assertFalse(meteringDecision.awbLocked)

        // AE searches on tapped spot -> then reaches CONTROL_AE_STATE_CONVERGED -> latches AE hold!
        scheduler.advanceBy(FRAME_MS)
        val searching = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = 0.0f,
            afState = CaptureResult.CONTROL_AF_STATE_INACTIVE,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = UW_APERTURE,
            activePhysicalCameraId = UW_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        assertFalse(searching.latchedTapAeHold)
        assertFalse(coordinator.tapPointAePinned)

        scheduler.advanceBy(FRAME_MS)
        val converged = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = 0.0f,
            afState = CaptureResult.CONTROL_AF_STATE_INACTIVE,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = UW_APERTURE,
            activePhysicalCameraId = UW_PHYS_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
        )
        assertTrue(converged.latchedTapAeHold)
        assertTrue(coordinator.tapPointAePinned)
        assertTrue(coordinator.isAeLockedOrTapPinned)
        assertFalse(coordinator.aeLocked)
        assertFalse(coordinator.awbLocked)
        assertFalse(coordinator.tapPointAfPinned)

        val lockedDecision = ActiveCameraPreviewRequests.resolvePreview3AControls(
            availableAfModes = fixedAfModes,
            supportsFocusRegions = false,
            supportsExposureRegions = true,
            supportsAeLock = true,
            supportsAfLock = false,
            supportsManualFocus = false,
            hasAfRegions = coordinator.afRegionSpecs != null,
            hasAeRegions = coordinator.aeRegionSpecs != null,
            manualFocusDiopters = coordinator.manualFocusDiopters,
            isAfLockedOrTapPinned = coordinator.isAfLockedOrTapPinned,
            isAeLockedOrTapPinned = coordinator.isAeLockedOrTapPinned,
            awbLocked = coordinator.awbLocked,
            videoRecordingActive = false,
            isManualOrBoundedAeOverride = false,
        )
        assertEquals(CameraMetadata.CONTROL_AF_MODE_OFF, lockedDecision.afMode)
        assertFalse(lockedDecision.applyAfRegions)
        assertTrue(lockedDecision.applyAeRegions)
        assertTrue(lockedDecision.aeLocked)
        assertFalse(lockedDecision.awbLocked)

        // Second tap (low light -> FLASH_REQUIRED) never sends AF_TRIGGER_CANCEL or AF_TRIGGER_START,
        // and still latches tapPointAePinned = true with CONTROL_AWB_LOCK = false!
        var secondAction: RepeatingUpdateAction? = null
        coordinator.beginFocusMeteringPoint(
            aeRegions = aeRegions,
            afRegions = emptyList(),
            continuousTracking = false,
            supportsFocusRegions = false,
            minFocusDistanceDiopters = 0.0,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            supportsExposureRegions = true,
            supportsAfLock = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = { secondAction = it },
        )
        assertEquals(RepeatingUpdateAction(triggerAf = false, cancelAf = false), secondAction)
        coordinator.recordPreviewCaptureMetadata(
            0.0f, CaptureResult.CONTROL_AF_STATE_INACTIVE, CameraMetadata.LENS_STATE_STATIONARY,
            false, UW_APERTURE, UW_PHYS_ID, false, CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        val flashReqConverged = coordinator.recordPreviewCaptureMetadata(
            0.0f, CaptureResult.CONTROL_AF_STATE_INACTIVE, CameraMetadata.LENS_STATE_STATIONARY,
            false, UW_APERTURE, UW_PHYS_ID, false, CaptureResult.CONTROL_AE_STATE_FLASH_REQUIRED,
        )
        assertTrue(flashReqConverged.latchedTapAeHold)
        assertTrue(coordinator.tapPointAePinned)
        assertFalse(coordinator.awbLocked)

        // Explicit AE lock on fixed-focus camera locks AE+AWB without setting afLocked or AF triggers.
        val lockAction = coordinator.setAeAfLock(true, tracker, minFocusDistanceDiopters = 0.0, supportsAfLock = false)
        assertEquals(RepeatingUpdateAction(triggerAf = false, cancelAf = false), lockAction)
        assertTrue(coordinator.aeLocked)
        assertTrue(coordinator.awbLocked)
        assertFalse(coordinator.afLocked)
        val unlockAction = coordinator.setAeAfLock(false, tracker, minFocusDistanceDiopters = 0.0, supportsAfLock = false)
        assertEquals(RepeatingUpdateAction(triggerAf = false, cancelAf = false), unlockAction)

        // Camera supporting neither AF nor AE regions rejects tap cleanly.
        assertFalse(
            coordinator.beginFocusMeteringPoint(
                aeRegions = aeRegions,
                afRegions = emptyList(),
                continuousTracking = false,
                supportsFocusRegions = false,
                minFocusDistanceDiopters = 0.0,
                pulsedAfAssist = false,
                shutterCapturePending = false,
                isSessionClosed = false,
                supportsExposureRegions = false,
                supportsAfLock = false,
                onDisarmAfAssist = {},
                applyRepeatingUpdate = {},
            ),
        )
        assertEquals(
            CameraMetadata.CONTROL_AF_MODE_OFF,
            StillRequests.selectPreferredContinuousAfMode(fixedAfModes, videoRecordingActive = true),
        )
    }

    @Test
    fun afSceneChangedRisingEdgeEmptyPollPreservationAndPreTriggerFrameGating() {
        val scheduler = TestScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val pump = FilmicPreviewFramePump(false, null) { scheduler.nowMs }
        val telemetry = object : PreviewFrameTelemetrySource {
            override val latestPreviewExposureTimeNs: Long = 4_000_000L
            override val latestPreviewIso: Int = 100
            override val latestPreviewPostRawSensitivityBoost: Int =
                HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST
            override val latestPreviewFocusDistanceDiopters: Float? get() = coordinator.latestPreviewFocusDistanceDiopters
            override val latestPreviewAperture: Float = 1.7f
            override val latestActivePhysicalCameraId: String = MAIN_PHYS_ID
            override val latestDetectedFaces: List<Map<String, Double>> = emptyList()
            override val latestPreviewAfState: Int? get() = coordinator.latestPreviewAfState
            override fun consumeAfSceneChanged(): Boolean = coordinator.consumeAfSceneChanged()
        }
        val activeRect = SensorPixelRect(0, 0, BINNED_W, BINNED_H)
        val pointA = CameraSessionConfigurer.buildDualWeightAfRegions(activeRect, 1400, 1100, 2)
        val pointB = CameraSessionConfigurer.buildDualWeightAfRegions(activeRect, 2600, 1900, 2)

        // Tap A -> sustained sceneChanged=true never false-triggers; dropping false then true after grace releases once.
        var epochA: Long? = null
        coordinator.beginFocusMeteringPoint(
            listOf(pointA.first()), pointA, false, true, AF_DIOPTERS, false, false, false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = { action ->
                epochA = action.triggerScanEpoch
                action.triggerScanEpoch?.let { coordinator.notifyAfTriggerCaptureSubmitting(it) }
            },
        )
        coordinator.onAfTriggerCaptureStarted(checkNotNull(epochA), 50L)
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN, CameraMetadata.LENS_STATE_MOVING, true, 1.7f, MAIN_PHYS_ID, false, frameNumber = 50L)
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED, CameraMetadata.LENS_STATE_STATIONARY, true, 1.7f, MAIN_PHYS_ID, false, frameNumber = 52L)
        scheduler.advanceBy(CameraAutofocusCoordinator.POST_LOCK_SCENE_CHANGE_GRACE_MS + 25L)
        assertFalse(coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED, CameraMetadata.LENS_STATE_STATIONARY, true, 1.7f, MAIN_PHYS_ID, false, frameNumber = 70L).autoReleasedSceneChange)
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED, CameraMetadata.LENS_STATE_STATIONARY, false, 1.7f, MAIN_PHYS_ID, false, frameNumber = 71L)
        assertTrue(coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED, CameraMetadata.LENS_STATE_STATIONARY, true, 1.7f, MAIN_PHYS_ID, false, frameNumber = 72L).autoReleasedSceneChange)

        assertNull(pump.pollFrameMap(telemetry))
        pump.stagePreviewSnapshotForTest(640, 480, 1.0, MAIN_PHYS_ID)
        assertEquals(true, checkNotNull(pump.pollFrameMap(telemetry))[CameraKey.AF_SCENE_CHANGED])
        pump.stagePreviewSnapshotForTest(640, 480, 1.0, MAIN_PHYS_ID)
        assertEquals(false, checkNotNull(pump.pollFrameMap(telemetry))[CameraKey.AF_SCENE_CHANGED])

        // Re-tap B ignores pre-trigger-start FOCUSED_LOCKED frames and completes only on >= start frame.
        val doneB = AtomicBoolean(false)
        var actionB: RepeatingUpdateAction? = null
        coordinator.beginFocusMeteringPoint(
            listOf(pointB.first()), pointB, false, true, AF_DIOPTERS, false, false, false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = { action ->
                actionB = action
                action.triggerScanEpoch?.let { coordinator.notifyAfTriggerCaptureSubmitting(it) }
            },
            onComplete = { doneB.set(true) },
        )
        coordinator.onAfTriggerCaptureStarted(checkNotNull(actionB?.triggerScanEpoch), 102L)
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_INACTIVE, CameraMetadata.LENS_STATE_STATIONARY, false, 1.7f, MAIN_PHYS_ID, false, frameNumber = 100L)
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED, CameraMetadata.LENS_STATE_STATIONARY, false, 1.7f, MAIN_PHYS_ID, false, frameNumber = 101L)
        assertFalse(doneB.get())
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN, CameraMetadata.LENS_STATE_MOVING, false, 1.7f, MAIN_PHYS_ID, false, frameNumber = 102L)
        coordinator.recordPreviewCaptureMetadata(1.2f, CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED, CameraMetadata.LENS_STATE_STATIONARY, false, 1.7f, MAIN_PHYS_ID, false, frameNumber = 104L)
        assertTrue(doneB.get())

        val specMap = PhysicalCameraSpecWire(UW_PHYS_ID, LensFacingWire.BACK, 2.2, 5.6, 4.2, UW_W, UW_H, 13.0, UW_APERTURE.toDouble(), 0.0).toChannelMap()
        assertNotNull(specMap[CameraKey.MIN_FOCUS_DISTANCE_DIOPTERS])
        assertEquals(0.0, specMap[CameraKey.MIN_FOCUS_DISTANCE_DIOPTERS] as Double, DOUBLE_EPS)
    }

    @Test
    fun resetToFullFrameMeteringClearsRegionsToNullAndDetectsFullFrameRect() {
        assertTrue(
            CameraSessionConfigurer.isFullFrameSensorRect(
                sensorLeft = 0,
                sensorTop = 0,
                sensorRight = UW_W,
                sensorBottom = UW_H,
                negativeWidth = UW_W,
                negativeHeight = UW_H,
            ),
        )
        assertFalse(
            CameraSessionConfigurer.isFullFrameSensorRect(
                sensorLeft = 800,
                sensorTop = 900,
                sensorRight = 1200,
                sensorBottom = 1300,
                negativeWidth = UW_W,
                negativeHeight = UW_H,
            ),
        )

        val scheduler = TestScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val activeRect = SensorPixelRect(0, 0, BINNED_W, BINNED_H)
        val spotRegions = CameraSessionConfigurer.buildDualWeightAfRegions(activeRect, 1400, 1100, 2)
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(spotRegions.first()),
            afRegions = spotRegions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        assertNotNull(coordinator.aeRegionSpecs)
        assertNotNull(coordinator.afRegionSpecs)
        assertTrue(coordinator.tapPointAfPinned)

        var resetAction: RepeatingUpdateAction? = null
        val completed = AtomicBoolean(false)
        val ok = coordinator.resetToFullFrameMetering(
            isSessionClosed = false,
            applyRepeatingUpdate = { resetAction = it },
            onComplete = { completed.set(it) },
        )
        assertTrue(ok)
        assertTrue(completed.get())
        assertEquals(RepeatingUpdateAction(triggerAf = false, cancelAf = true), resetAction)
        assertNull(coordinator.aeRegionSpecs)
        assertNull(coordinator.afRegionSpecs)
        assertNull(coordinator.meteringRegions)
        assertNull(coordinator.afMeteringRegions)
        assertFalse(coordinator.tapPointAfPinned)
        assertFalse(coordinator.tapPointAePinned)
        assertFalse(coordinator.continuousTrackingRegions)

        val decision = ActiveCameraPreviewRequests.resolvePreview3AControls(
            availableAfModes = intArrayOf(
                CameraMetadata.CONTROL_AF_MODE_AUTO,
                CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
            ),
            supportsFocusRegions = true,
            supportsExposureRegions = true,
            supportsAeLock = true,
            supportsAfLock = true,
            supportsManualFocus = true,
            hasAfRegions = !coordinator.afMeteringRegions.isNullOrEmpty(),
            hasAeRegions = !coordinator.meteringRegions.isNullOrEmpty(),
            manualFocusDiopters = coordinator.manualFocusDiopters,
            isAfLockedOrTapPinned = coordinator.isAfLockedOrTapPinned,
            isAeLockedOrTapPinned = coordinator.isAeLockedOrTapPinned,
            awbLocked = coordinator.awbLocked,
            videoRecordingActive = false,
            isManualOrBoundedAeOverride = false,
        )
        assertFalse(decision.applyAfRegions)
        assertFalse(decision.applyAeRegions)
        assertFalse(decision.aeLocked)
        assertEquals(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE, decision.afMode)
    }

    private companion object {
        const val UW_W = 4000
        const val UW_H = 3000
        const val BINNED_W = 4080
        const val BINNED_H = 3060
        const val UW_PHYS_ID = "3"
        const val MAIN_PHYS_ID = "2"
        const val UW_APERTURE = 2.2f
        const val MACRO_UW_DIOPTERS = 12.5f
        const val AF_DIOPTERS = 10.0
        const val FRAME_MS = 33L
        const val DOUBLE_EPS = 1e-6
    }
}
