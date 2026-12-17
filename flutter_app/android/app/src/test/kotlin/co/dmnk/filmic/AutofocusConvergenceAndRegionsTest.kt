package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureResult
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

class AutofocusConvergenceAndRegionsTest {

    private class TestDelayedTaskScheduler : DelayedTaskScheduler {
        data class ScheduledEntry(val task: Runnable, val executeAtMs: Long)

        var nowMs: Long = 0L
            private set
        private val queue = ArrayList<ScheduledEntry>()

        val pendingCount: Int
            get() = queue.size

        override fun postDelayed(task: Runnable, delayMs: Long) {
            queue.add(ScheduledEntry(task, nowMs + delayMs))
        }

        override fun removeCallbacks(task: Runnable) {
            queue.removeAll { it.task === task }
        }

        fun advanceBy(deltaMs: Long) {
            nowMs += deltaMs
            while (true) {
                val due = queue.firstOrNull { it.executeAtMs <= nowMs } ?: break
                queue.remove(due)
                due.task.run()
            }
        }
    }

    private class RecordingStillFocusSink : StillFocusRequestSink {
        var oisEnabled: Boolean = false
        var recordedAfRegions: List<WeightedMeteringRegion>? = null
        var recordedAeRegions: List<WeightedMeteringRegion>? = null
        var manualFocusDiopters: Float? = null
        var lockedAutoFocusIdle: Boolean = false
        var continuousAfMode: Int? = null
        var afModeApplied: Int? = null
        var afTriggerApplied: Int? = null

        override fun enableOpticalStabilization() {
            oisEnabled = true
        }

        override fun setAfRegions(regions: List<WeightedMeteringRegion>) {
            recordedAfRegions = regions
        }

        override fun setAeRegions(regions: List<WeightedMeteringRegion>) {
            recordedAeRegions = regions
        }

        override fun setManualFocusDistance(diopters: Float) {
            manualFocusDiopters = diopters
            afModeApplied = CameraMetadata.CONTROL_AF_MODE_OFF
        }

        override fun setLockedAutoFocusIdle() {
            lockedAutoFocusIdle = true
            afModeApplied = CameraMetadata.CONTROL_AF_MODE_AUTO
            afTriggerApplied = CameraMetadata.CONTROL_AF_TRIGGER_IDLE
        }

        override fun setContinuousAutoFocus(afMode: Int) {
            continuousAfMode = afMode
            afModeApplied = afMode
        }
    }

    private fun makeStillRequest(
        mode: CaptureModeWire = CaptureModeWire.SINGLE_RAW_DNG,
        duringVideoRecording: Boolean = false,
    ): StillRequest = StillRequest(
        mode = mode,
        iso = DEFAULT_ISO,
        shutterSpeedS = DEFAULT_SHUTTER_S,
        orientation = TiffOrientation.NORMAL,
        duringVideoRecording = duringVideoRecording,
    )

    @Test
    fun awaitPreCaptureAfIfScanningWaitsForScanAndLensMovingSkipsFixedOrManualAndBoundsTimeout() {
        val scheduler = TestDelayedTaskScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler)

        // 1. Already converged (`FOCUSED_LOCKED` + stationary lens) releases immediately.
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
        )
        assertTrue(
            StillCapture.awaitPreCaptureAfIfScanning(
                coordinator = coordinator,
                request = makeStillRequest(),
                minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            ),
        )

        // 2. Active scan + moving lens waits on CountDownLatch until BOTH AF settles AND lens stops moving.
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
        )
        val workerExec = Executors.newSingleThreadExecutor()
        val enteredWait = CountDownLatch(1)
        val waitCompleted = CountDownLatch(1)
        val waitResult = AtomicBoolean(false)
        try {
            workerExec.execute {
                enteredWait.countDown()
                val ok = StillCapture.awaitPreCaptureAfIfScanning(
                    coordinator = coordinator,
                    request = makeStillRequest(),
                    minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
                )
                waitResult.set(ok)
                waitCompleted.countDown()
            }
            assertTrue(enteredWait.await(LATCH_WAIT_BOUND_MS, TimeUnit.MILLISECONDS))

            // AF reports FOCUSED_LOCKED while VCM is still LENS_STATE_MOVING -> must keep waiting!
            coordinator.recordPreviewCaptureMetadata(
                focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
                afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
                lensState = CameraMetadata.LENS_STATE_MOVING,
                afSceneChanged = false,
                apertureFNumber = WIDE_OPEN_APERTURE,
                activePhysicalCameraId = MAIN_PHYSICAL_ID,
                afAssistPulseActive = false,
            )
            assertFalse(waitCompleted.await(SHORT_NON_SETTLE_CHECK_MS, TimeUnit.MILLISECONDS))

            // Next preview frame reports LENS_STATE_STATIONARY -> unblocks immediately!
            coordinator.recordPreviewCaptureMetadata(
                focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
                afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
                lensState = CameraMetadata.LENS_STATE_STATIONARY,
                afSceneChanged = false,
                apertureFNumber = WIDE_OPEN_APERTURE,
                activePhysicalCameraId = MAIN_PHYSICAL_ID,
                afAssistPulseActive = false,
            )
            assertTrue(waitCompleted.await(LATCH_WAIT_BOUND_MS, TimeUnit.MILLISECONDS))
            assertTrue(waitResult.get())
        } finally {
            workerExec.shutdownNow()
        }

        // 3. Fixed-focus (`minFocusDistanceDiopters == 0.0`), manual focus, and mid-video capture skip wait!
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = 0.0f,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
        )
        assertTrue(
            StillCapture.awaitPreCaptureAfIfScanning(
                coordinator = coordinator,
                request = makeStillRequest(),
                minFocusDistanceDiopters = FIXED_FOCUS_DIOPTERS,
                timeoutOverrideMs = BOUNDED_SHORT_TIMEOUT_MS,
            ),
        )
        assertTrue(
            StillCapture.awaitPreCaptureAfIfScanning(
                coordinator = coordinator,
                request = makeStillRequest(duringVideoRecording = true),
                minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
                timeoutOverrideMs = BOUNDED_SHORT_TIMEOUT_MS,
            ),
        )
        coordinator.setManualFocus(MANUAL_FOCUS_DIOPTERS.toDouble(), AF_CAPABLE_MIN_DIOPTERS)
        assertTrue(
            StillCapture.awaitPreCaptureAfIfScanning(
                coordinator = coordinator,
                request = makeStillRequest(),
                minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
                timeoutOverrideMs = BOUNDED_SHORT_TIMEOUT_MS,
            ),
        )
        coordinator.setManualFocus(CLEAR_MANUAL_FOCUS_SENTINEL, AF_CAPABLE_MIN_DIOPTERS)

        // 4. Timeout is strictly bounded (450 ms normal, 850 ms low-light / AF-assist).
        assertEquals(
            StillCapture.STILL_AF_CONVERGENCE_TIMEOUT_MS,
            StillCapture.resolvePreCaptureAfTimeoutMs(afAssistPulseActive = false, sceneIsLowLight = false),
        )
        assertEquals(
            StillCapture.STILL_AF_CONVERGENCE_LOW_LIGHT_TIMEOUT_MS,
            StillCapture.resolvePreCaptureAfTimeoutMs(afAssistPulseActive = true, sceneIsLowLight = false),
        )
        assertEquals(
            StillCapture.STILL_AF_CONVERGENCE_LOW_LIGHT_TIMEOUT_MS,
            StillCapture.resolvePreCaptureAfTimeoutMs(afAssistPulseActive = false, sceneIsLowLight = true),
        )
        val startedNs = System.nanoTime()
        val timedOutConverged = StillCapture.awaitPreCaptureAfIfScanning(
            coordinator = coordinator,
            request = makeStillRequest(),
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            timeoutOverrideMs = BOUNDED_SHORT_TIMEOUT_MS,
        )
        val elapsedMs = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - startedNs)
        assertFalse(timedOutConverged)
        assertTrue("Expected bounded timeout wait < ${LATCH_WAIT_BOUND_MS}ms, got ${elapsedMs}ms", elapsedMs < LATCH_WAIT_BOUND_MS)
    }

    @Test
    fun stillRequestsApplyFocusAndRegionsPreservesManualFocusRegionsLockAndOisAcrossRawAndJpeg() {
        val activeRect = SensorPixelRect(0, 0, UNBINNED_SENSOR_W, UNBINNED_SENSOR_H)
        val aeRegions = listOf(
            WeightedMeteringRegion(
                CameraSessionConfigurer.buildMeteringPixelRect(
                    activeRect = activeRect,
                    normX = CENTER_NORM,
                    normY = CENTER_NORM,
                    sensorLeft = TAP_SUB_LEFT,
                    sensorTop = TAP_SUB_TOP,
                    sensorRight = TAP_SUB_RIGHT,
                    sensorBottom = TAP_SUB_BOTTOM,
                    negativeWidth = BINNED_NEGATIVE_W,
                    negativeHeight = BINNED_NEGATIVE_H,
                ),
                CameraSessionConfigurer.AF_CORE_WEIGHT,
            ),
        )
        val afRegions = CameraSessionConfigurer.buildDualWeightAfRegions(
            activeRect = activeRect,
            focusCenterX = aeRegions.first().rect.centerX,
            focusCenterY = aeRegions.first().rect.centerY,
            maxAfRegions = DUAL_AF_REGIONS_SUPPORTED,
            cropFactor = UNZOOMED_CROP,
        )

        // Manual focus (`OFF` + `LENS_FOCUS_DISTANCE`) + OIS + regions on RAW (`LIVE_AE`) and JPEG (`LIVE_AE`).
        for (source in listOf(StillMeteringSource.LIVE_AE, StillMeteringSource.LOCKED_PREVIEW)) {
            val sink = RecordingStillFocusSink()
            StillRequests.applyFocusAndRegionsToSink(
                sink = sink,
                supportsOpticalStabilization = true,
                supportsFocusRegions = true,
                supportsExposureRegions = true,
                afRegions = afRegions,
                aeRegions = aeRegions,
                manualFocusDiopters = MANUAL_FOCUS_DIOPTERS,
                latestPreviewFocusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
                isAfLockedOrTapPinned = false,
                preferredContinuousAfMode = CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
                meteringSource = source,
            )
            assertTrue(sink.oisEnabled)
            assertEquals(afRegions, sink.recordedAfRegions)
            assertEquals(aeRegions, sink.recordedAeRegions)
            assertEquals(CameraMetadata.CONTROL_AF_MODE_OFF, sink.afModeApplied)
            assertEquals(MANUAL_FOCUS_DIOPTERS, sink.manualFocusDiopters)
        }

        // Tap-pinned / AE-AF-locked VCM hold (`CONTROL_AF_MODE_AUTO` + `CONTROL_AF_TRIGGER_IDLE`) on JPEG & RAW.
        val lockedSink = RecordingStillFocusSink()
        StillRequests.applyFocusAndRegionsToSink(
            sink = lockedSink,
            supportsOpticalStabilization = true,
            supportsFocusRegions = true,
            supportsExposureRegions = true,
            afRegions = afRegions,
            aeRegions = aeRegions,
            manualFocusDiopters = null,
            latestPreviewFocusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            isAfLockedOrTapPinned = true,
            preferredContinuousAfMode = CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
            meteringSource = StillMeteringSource.LIVE_AE,
        )
        assertTrue(lockedSink.oisEnabled)
        assertTrue(lockedSink.lockedAutoFocusIdle)
        assertEquals(CameraMetadata.CONTROL_AF_MODE_AUTO, lockedSink.afModeApplied)
        assertEquals(CameraMetadata.CONTROL_AF_TRIGGER_IDLE, lockedSink.afTriggerApplied)
        assertNull(lockedSink.manualFocusDiopters)

        // Isolated max-RAW session (`LOCKED_PREVIEW`) locks `latestPreviewFocusDistanceDiopters` with `OFF`.
        val isolatedRawSink = RecordingStillFocusSink()
        StillRequests.applyFocusAndRegionsToSink(
            sink = isolatedRawSink,
            supportsOpticalStabilization = true,
            supportsFocusRegions = true,
            supportsExposureRegions = true,
            afRegions = afRegions,
            aeRegions = aeRegions,
            manualFocusDiopters = null,
            latestPreviewFocusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            isAfLockedOrTapPinned = false,
            preferredContinuousAfMode = CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
            meteringSource = StillMeteringSource.LOCKED_PREVIEW,
        )
        assertEquals(CameraMetadata.CONTROL_AF_MODE_OFF, isolatedRawSink.afModeApplied)
        assertEquals(SAMPLE_FOCUS_DIOPTERS, isolatedRawSink.manualFocusDiopters)

        // Continuous AF (`CONTINUOUS_PICTURE` / `CONTINUOUS_VIDEO`) when unlocked on `LIVE_AE`.
        val cafSink = RecordingStillFocusSink()
        val preferredCaf = StillRequests.selectPreferredContinuousAfMode(
            availableModes = intArrayOf(
                CameraMetadata.CONTROL_AF_MODE_OFF,
                CameraMetadata.CONTROL_AF_MODE_AUTO,
                CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
                CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO,
            ),
            videoRecordingActive = false,
        )
        StillRequests.applyFocusAndRegionsToSink(
            sink = cafSink,
            supportsOpticalStabilization = false,
            supportsFocusRegions = true,
            supportsExposureRegions = true,
            afRegions = afRegions,
            aeRegions = aeRegions,
            manualFocusDiopters = null,
            latestPreviewFocusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            isAfLockedOrTapPinned = false,
            preferredContinuousAfMode = preferredCaf,
            meteringSource = StillMeteringSource.LIVE_AE,
        )
        assertFalse(cafSink.oisEnabled)
        assertEquals(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE, cafSink.continuousAfMode)
    }

    @Test
    fun dualWeightPdafRegionsKeepCoreAboveSixPercentAcrossZoomsAndScaleNonZeroActiveOrigin() {
        val activeRect = SensorPixelRect(
            left = OPTICAL_BLACK_LEFT,
            top = OPTICAL_BLACK_TOP,
            right = OPTICAL_BLACK_LEFT + UNBINNED_SENSOR_W,
            bottom = OPTICAL_BLACK_TOP + UNBINNED_SENSOR_H,
        )

        // Explicit `negativeSize` sub-rect centered on `(2040, 1530)` in `4080x3060` scales onto
        // `activeRect` `(32..8192, 24..6144)` (`8160x6120`) at exact center `(4112, 3084)`.
        val scaledAeRect = CameraSessionConfigurer.buildMeteringPixelRect(
            activeRect = activeRect,
            normX = CENTER_NORM,
            normY = CENTER_NORM,
            sensorLeft = TAP_SUB_LEFT,
            sensorTop = TAP_SUB_TOP,
            sensorRight = TAP_SUB_RIGHT,
            sensorBottom = TAP_SUB_BOTTOM,
            negativeWidth = BINNED_NEGATIVE_W,
            negativeHeight = BINNED_NEGATIVE_H,
        )
        assertEquals(activeRect.centerX, scaledAeRect.centerX)
        assertEquals(activeRect.centerY, scaledAeRect.centerY)
        assertEquals(OPTICAL_BLACK_LEFT + TAP_SUB_LEFT * QUAD_BAYER_SCALE, scaledAeRect.left)
        assertEquals(OPTICAL_BLACK_TOP + TAP_SUB_TOP * QUAD_BAYER_SCALE, scaledAeRect.top)

        for (zoom in listOf(UNZOOMED_CROP, ZOOM_2X_CROP, ZOOM_4X_CROP)) {
            val dual = CameraSessionConfigurer.buildDualWeightAfRegions(
                activeRect = activeRect,
                focusCenterX = scaledAeRect.centerX,
                focusCenterY = scaledAeRect.centerY,
                maxAfRegions = DUAL_AF_REGIONS_SUPPORTED,
                cropFactor = zoom,
            )
            assertEquals(EXPECTED_DUAL_REGION_COUNT, dual.size)
            val core = dual[0]
            val surround = dual[1]
            assertEquals(CameraSessionConfigurer.AF_CORE_WEIGHT, core.weight)
            assertEquals(CameraSessionConfigurer.AF_SURROUND_WEIGHT, surround.weight)

            val coreWidthFrac = core.rect.width.toDouble() / activeRect.width.toDouble()
            val coreHeightFrac = core.rect.height.toDouble() / activeRect.height.toDouble()
            assertTrue(
                "Core width fraction ($coreWidthFrac) at ${zoom}x must stay >= 6%",
                coreWidthFrac >= CameraSessionConfigurer.AF_CORE_MIN_ACTIVE_FRACTION,
            )
            assertTrue(
                "Core height fraction ($coreHeightFrac) at ${zoom}x must stay >= 6%",
                coreHeightFrac >= CameraSessionConfigurer.AF_CORE_MIN_ACTIVE_FRACTION,
            )
            assertTrue(coreWidthFrac <= CameraSessionConfigurer.AF_CORE_MAX_ACTIVE_FRACTION)
            assertTrue(coreHeightFrac <= CameraSessionConfigurer.AF_CORE_MAX_ACTIVE_FRACTION)
            assertTrue("Surround must strictly exceed core width at ${zoom}x", surround.rect.width > core.rect.width)
            assertTrue("Surround must strictly exceed core height at ${zoom}x", surround.rect.height > core.rect.height)
        }

        // Single-region HAL (`maxAfRegions == 1`) emits only the [6%, 14%] core at weight 1000.
        val single = CameraSessionConfigurer.buildDualWeightAfRegions(
            activeRect = activeRect,
            focusCenterX = activeRect.left + EDGE_TAP_OFFSET_PX,
            focusCenterY = activeRect.top + EDGE_TAP_OFFSET_PX,
            maxAfRegions = SINGLE_AF_REGION_SUPPORTED,
            cropFactor = ZOOM_4X_CROP,
        )
        assertEquals(SINGLE_AF_REGION_SUPPORTED, single.size)
        assertEquals(CameraSessionConfigurer.AF_CORE_WEIGHT, single.first().weight)
        assertTrue(single.first().rect.left >= activeRect.left)
        assertTrue(
            single.first().rect.width.toDouble() / activeRect.width.toDouble() >=
                CameraSessionConfigurer.AF_CORE_MIN_ACTIVE_FRACTION,
        )

        // Logical multi-camera fallback applies `ispZoomBaseRatio` when `physicalCameraId` is stripped.
        assertEquals(
            UNZOOMED_RATIO_FLOAT,
            CameraSessionConfigurer.resolveBaseControlZoomRatio(
                unzoomedControlZoomRatio = UNZOOMED_RATIO_FLOAT,
                ispZoomBaseRatio = TELE_5X_ZOOM_RATIO,
                strippedPhysicalCameraId = false,
            ),
            FLOAT_EPS,
        )
        assertEquals(
            TELE_5X_ZOOM_RATIO,
            CameraSessionConfigurer.resolveBaseControlZoomRatio(
                unzoomedControlZoomRatio = UNZOOMED_RATIO_FLOAT,
                ispZoomBaseRatio = TELE_5X_ZOOM_RATIO,
                strippedPhysicalCameraId = true,
            ),
            FLOAT_EPS,
        )
    }

    @Test
    fun mapDetectedFacesMirrorsFrontCameraAppliesPreviewCropAndDiscardsOutOfFrameFaces() {
        val activeRect = SensorPixelRect(0, 0, FACE_SENSOR_SIZE, FACE_SENSOR_SIZE)
        // Sensor orientation 0: rawCx = 0.65, rawCy = 0.55, rawW = 0.10, rawH = 0.12
        val inFrameFace = DetectedFaceInput(
            bounds = SensorPixelRect(600, 490, 700, 610),
            score = HIGH_FACE_SCORE,
        )
        // Edge face at rawCx = 0.10 -> zoomed out of frame (< 0.0) at 2.0x crop!
        val edgeFace = DetectedFaceInput(
            bounds = SensorPixelRect(50, 450, 150, 550),
            score = HIGH_FACE_SCORE,
        )

        val backUnzoomed = CameraSessionConfigurer.mapDetectedFaceInputs(
            faces = listOf(inFrameFace, edgeFace),
            activeRect = activeRect,
            sensorOrientation = ROTATION_ZERO,
            lensFacing = LensFacingWire.BACK,
            previewCropFactor = UNZOOMED_CROP,
        )
        assertEquals(EXPECTED_TWO_FACES, backUnzoomed.size)
        assertEquals(EXPECTED_BACK_CX_1X, backUnzoomed[0].getValue(CameraKey.CENTER_X_NORM), DOUBLE_EPS)

        val frontUnzoomed = CameraSessionConfigurer.mapDetectedFaceInputs(
            faces = listOf(inFrameFace),
            activeRect = activeRect,
            sensorOrientation = ROTATION_ZERO,
            lensFacing = LensFacingWire.FRONT,
            previewCropFactor = UNZOOMED_CROP,
        )
        assertEquals(1, frontUnzoomed.size)
        // Front camera mirrors cx: 1.0 - 0.65 = 0.35!
        assertEquals(EXPECTED_FRONT_MIRRORED_CX_1X, frontUnzoomed[0].getValue(CameraKey.CENTER_X_NORM), DOUBLE_EPS)

        val frontZoomed2x = CameraSessionConfigurer.mapDetectedFaceInputs(
            faces = listOf(inFrameFace, edgeFace),
            activeRect = activeRect,
            sensorOrientation = ROTATION_ZERO,
            lensFacing = LensFacingWire.FRONT,
            previewCropFactor = ZOOM_2X_CROP,
        )
        // `edgeFace` (mirrored cx = 0.90 -> zoomed 0.5 + 0.40 * 2.0 = 1.30 > 1.0) is discarded!
        // `inFrameFace` (mirrored cx = 0.35 -> zoomed 0.5 + (0.35 - 0.5) * 2.0 = 0.20; w = 0.10 * 2.0 = 0.20).
        assertEquals(1, frontZoomed2x.size)
        assertEquals(EXPECTED_FRONT_ZOOMED_2X_CX, frontZoomed2x[0].getValue(CameraKey.CENTER_X_NORM), DOUBLE_EPS)
        assertEquals(EXPECTED_ZOOMED_2X_CY, frontZoomed2x[0].getValue(CameraKey.CENTER_Y_NORM), DOUBLE_EPS)
        assertEquals(EXPECTED_ZOOMED_2X_WIDTH, frontZoomed2x[0].getValue(CameraKey.WIDTH_NORM), DOUBLE_EPS)
        assertEquals(EXPECTED_ZOOMED_2X_HEIGHT, frontZoomed2x[0].getValue(CameraKey.HEIGHT_NORM), DOUBLE_EPS)
    }

    @Test
    fun nonBlockingTapAfSceneChangeAeAfLockAwbAndVariableApertureBehaveDeterministically() {
        val scheduler = TestDelayedTaskScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val tracker = BoundedAutoExposureTracker()
        val bounds = SensorExposureBounds(SENSOR_MIN_EXP_NS, SENSOR_MAX_EXP_NS, SENSOR_MIN_ISO, SENSOR_MAX_ISO)
        val activeRect = SensorPixelRect(0, 0, BINNED_NEGATIVE_W, BINNED_NEGATIVE_H)
        val regions = CameraSessionConfigurer.buildDualWeightAfRegions(
            activeRect = activeRect,
            focusCenterX = activeRect.centerX,
            focusCenterY = activeRect.centerY,
            maxAfRegions = DUAL_AF_REGIONS_SUPPORTED,
        )

        // 1. Non-blocking tap-AF with AF-assist pulse stays armed past 650 ms until 1,100 ms timeout or convergence.
        val disarmCount = AtomicInteger(0)
        val firstScanDone = AtomicBoolean(false)
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            pulsedAfAssist = true,
            shutterCapturePending = false,
            isSessionClosed = false,
            onDisarmAfAssist = { disarmCount.incrementAndGet() },
            applyRepeatingUpdate = {},
            onComplete = { firstScanDone.set(true) },
        )
        assertTrue(coordinator.tapPointAfPinned)
        assertEquals(1, scheduler.pendingCount)
        scheduler.advanceBy(LEGACY_PREMATURE_DISARM_MS)
        assertEquals("AF-assist pulse must NOT extinguish prematurely at 650ms", 0, disarmCount.get())
        assertFalse(firstScanDone.get())

        // Newer tap supersedes previous scan cleanly; then `FOCUSED_LOCKED` completes immediately & disarms assist.
        val secondOutcome = AtomicBoolean(false)
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            pulsedAfAssist = true,
            shutterCapturePending = false,
            isSessionClosed = false,
            onDisarmAfAssist = { disarmCount.incrementAndGet() },
            applyRepeatingUpdate = {},
            onComplete = { converged -> secondOutcome.set(converged) },
        )
        assertTrue("Superseded scan must invoke its completion callback cleanly", firstScanDone.get())
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = true,
        )
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = STOPPED_DOWN_APERTURE,
            activePhysicalCameraId = TELE_PHYSICAL_ID,
            afAssistPulseActive = true,
        )
        assertTrue(secondOutcome.get())
        assertEquals(1, disarmCount.get())
        assertEquals(0, scheduler.pendingCount)
        assertEquals(STOPPED_DOWN_APERTURE, coordinator.latestPreviewAperture)
        assertEquals(TELE_PHYSICAL_ID, coordinator.latestActivePhysicalCameraId)

        // 2. Dart's 1,800 ms continuous-AF handoff with the SAME region transitions to CAF (`tapPointAfPinned = false`)!
        var handoffAction: RepeatingUpdateAction? = null
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = true,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = { handoffAction = it },
        )
        assertFalse(coordinator.tapPointAfPinned)
        assertTrue(coordinator.continuousTrackingRegions)
        assertEquals(RepeatingUpdateAction(triggerAf = false, cancelAf = true), handoffAction)

        // 3. Re-pin tap AF, then a post-grace `false -> true` `CONTROL_AF_SCENE_CHANGE_DETECTED` rising edge
        //    auto-releases back to CAF (`cancelAf = true`) once.
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
        )
        scheduler.advanceBy(CameraAutofocusCoordinator.TAP_AF_SCAN_TIMEOUT_MS)
        assertFalse(coordinator.hasPendingAfScan)
        assertTrue(coordinator.tapPointAfPinned)
        scheduler.advanceBy(CameraAutofocusCoordinator.POST_LOCK_SCENE_CHANGE_GRACE_MS)
        val sceneOutcome = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = true,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
        )
        assertTrue(sceneOutcome.autoReleasedSceneChange)
        assertFalse(coordinator.tapPointAfPinned)
        assertTrue(coordinator.continuousTrackingRegions)
        assertTrue(coordinator.consumeAfSceneChanged())
        assertFalse(coordinator.consumeAfSceneChanged())

        // 4. `setAeAfLock(true)` sets `awbLocked` and skips redundant AF trigger when already converged;
        //    `setAeAfLock(false)` clears `awbLocked` and preserves active manual exposure!
        assertTrue(tracker.applyManualSensorExposureLocked(MANUAL_EXP_NS, MANUAL_ISO, bounds, 0L))
        assertTrue(tracker.isManualExposureActive)

        val convergedLockAction = coordinator.setAeAfLock(
            locked = true,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        assertTrue(coordinator.aeLocked)
        assertTrue(coordinator.afLocked)
        assertTrue(coordinator.awbLocked)
        assertFalse("Already FOCUSED_LOCKED must not re-trigger AF sweep", convergedLockAction.triggerAf)

        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_PASSIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
        )
        val scanningLockAction = coordinator.setAeAfLock(
            locked = true,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        assertTrue("Scanning AF state must trigger AF lock convergence", scanningLockAction.triggerAf)

        val unlockAction = coordinator.setAeAfLock(
            locked = false,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        assertFalse(coordinator.aeLocked)
        assertFalse(coordinator.afLocked)
        assertFalse(coordinator.awbLocked)
        assertTrue(unlockAction.cancelAf)
        assertTrue("setAeAfLock(false) must preserve active manual exposure", tracker.isManualExposureActive)
        assertEquals(MANUAL_EXP_NS, tracker.manualExposureTimeNs)
        assertEquals(MANUAL_ISO, tracker.manualIso)

        // 5. `CameraSelector` & `RawDngWriter` variable aperture & positive min aperture resolution.
        assertFalse(CameraSelector.computeSupportsVariableAperture(null))
        assertFalse(CameraSelector.computeSupportsVariableAperture(floatArrayOf(0.0f, INVALID_NEGATIVE_APERTURE)))
        assertFalse(CameraSelector.computeSupportsVariableAperture(floatArrayOf(WIDE_OPEN_APERTURE, WIDE_OPEN_APERTURE)))
        assertTrue(CameraSelector.computeSupportsVariableAperture(floatArrayOf(WIDE_OPEN_APERTURE, STOPPED_DOWN_APERTURE)))

        val minPos = CameraSelector.minPositiveApertureOrNull(
            floatArrayOf(0.0f, INVALID_NEGATIVE_APERTURE, STOPPED_DOWN_APERTURE, WIDE_OPEN_APERTURE),
        )
        assertNotNull(minPos)
        assertEquals(WIDE_OPEN_APERTURE, minPos ?: 0.0f, FLOAT_EPS)
        assertEquals(
            WIDE_OPEN_APERTURE,
            RawDngWriter.resolveApertureFNumber(
                reportedAperture = 0.0f,
                availableApertures = floatArrayOf(0.0f, STOPPED_DOWN_APERTURE, WIDE_OPEN_APERTURE),
            ),
            FLOAT_EPS,
        )
        assertEquals(
            STOPPED_DOWN_APERTURE,
            RawDngWriter.resolveApertureFNumber(
                reportedAperture = STOPPED_DOWN_APERTURE,
                availableApertures = floatArrayOf(WIDE_OPEN_APERTURE, STOPPED_DOWN_APERTURE),
            ),
            FLOAT_EPS,
        )
        assertEquals(
            TELE_PHYSICAL_ID,
            RawDngWriter.resolveActivePhysicalId(explicitPhysicalCameraId = null, resultActivePhysicalId = TELE_PHYSICAL_ID),
        )
        assertEquals(
            MAIN_PHYSICAL_ID,
            RawDngWriter.resolveActivePhysicalId(
                explicitPhysicalCameraId = MAIN_PHYSICAL_ID,
                resultActivePhysicalId = TELE_PHYSICAL_ID,
            ),
        )
    }

    @Test
    fun standaloneWhiteBalanceLockIsIndependentOfAeAfLockAndMeteringReset() {
        val scheduler = TestDelayedTaskScheduler()
        val coordinator = CameraAutofocusCoordinator(scheduler, nowElapsedMs = { scheduler.nowMs })
        val tracker = BoundedAutoExposureTracker()
        val activeRect = SensorPixelRect(0, 0, BINNED_NEGATIVE_W, BINNED_NEGATIVE_H)
        val regions = CameraSessionConfigurer.buildDualWeightAfRegions(
            activeRect = activeRect,
            focusCenterX = activeRect.centerX,
            focusCenterY = activeRect.centerY,
            maxAfRegions = DUAL_AF_REGIONS_SUPPORTED,
        )

        assertEquals(EXPECTED_SET_WHITE_BALANCE_LOCK_WIRE, CameraMethod.SET_WHITE_BALANCE_LOCK)
        assertTrue(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.SET_WHITE_BALANCE_LOCK))
        assertEquals(
            CameraExecutionLane.CONTROL,
            HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.SET_WHITE_BALANCE_LOCK),
        )
        assertFalse(coordinator.awbLocked)

        // Standalone WB lock sets CONTROL_AWB_LOCK without locking AE/AF or canceling active AF scans.
        coordinator.setWhiteBalanceLock(true)
        assertTrue(coordinator.awbLocked)
        assertFalse(coordinator.aeLocked)
        assertFalse(coordinator.afLocked)

        val wbOnlyDecision = ActiveCameraPreviewRequests.resolvePreview3AControls(
            availableAfModes = intArrayOf(
                CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
                CameraMetadata.CONTROL_AF_MODE_AUTO,
            ),
            supportsFocusRegions = true,
            supportsExposureRegions = true,
            supportsAeLock = true,
            supportsAfLock = true,
            supportsManualFocus = true,
            hasAfRegions = coordinator.afRegionSpecs != null,
            hasAeRegions = coordinator.aeRegionSpecs != null,
            manualFocusDiopters = coordinator.manualFocusDiopters,
            isAfLockedOrTapPinned = coordinator.isAfLockedOrTapPinned,
            isAeLockedOrTapPinned = coordinator.isAeLockedOrTapPinned,
            awbLocked = coordinator.awbLocked,
            videoRecordingActive = false,
            isManualOrBoundedAeOverride = false,
        )
        assertTrue(wbOnlyDecision.awbLocked)
        assertFalse(wbOnlyDecision.aeLocked)

        // Tap-to-focus preserves standalone WB lock, and WB toggling does not disturb pending AF scans.
        coordinator.beginFocusMeteringPoint(
            aeRegions = listOf(regions.first()),
            afRegions = regions,
            continuousTracking = false,
            supportsFocusRegions = true,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
            pulsedAfAssist = false,
            shutterCapturePending = false,
            isSessionClosed = false,
            onDisarmAfAssist = {},
            applyRepeatingUpdate = {},
        )
        assertTrue(coordinator.hasPendingAfScan)
        assertTrue(coordinator.awbLocked)
        coordinator.setWhiteBalanceLock(true)
        assertTrue(coordinator.hasPendingAfScan)

        // Converging tap-AF and AE latches tapPointAePinned even while standalone WB lock is active.
        coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_ACTIVE_SCAN,
            lensState = CameraMetadata.LENS_STATE_MOVING,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
        )
        val aeHoldOutcome = coordinator.recordPreviewCaptureMetadata(
            focusDistanceDiopters = SAMPLE_FOCUS_DIOPTERS,
            afState = CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED,
            lensState = CameraMetadata.LENS_STATE_STATIONARY,
            afSceneChanged = false,
            apertureFNumber = WIDE_OPEN_APERTURE,
            activePhysicalCameraId = MAIN_PHYSICAL_ID,
            afAssistPulseActive = false,
            aeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
        )
        assertTrue(aeHoldOutcome.latchedTapAeHold)
        assertTrue(coordinator.tapPointAePinned)
        assertTrue(coordinator.awbLocked)

        // `resetToFullFrameMetering` preserves explicit manual WB lock.
        coordinator.resetToFullFrameMetering(
            isSessionClosed = false,
            applyRepeatingUpdate = {},
        )
        assertTrue(coordinator.awbLocked)
        assertFalse(coordinator.aeLocked)

        // Unlocking long-press AE/AF lock preserves explicit manual WB lock.
        coordinator.setAeAfLock(
            locked = true,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        assertTrue(coordinator.awbLocked)
        coordinator.setAeAfLock(
            locked = false,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        assertFalse(coordinator.aeLocked)
        assertFalse(coordinator.afLocked)
        assertTrue(coordinator.awbLocked)

        // Releasing standalone WB lock clears `awbLocked` once AE/AF lock is off.
        coordinator.setWhiteBalanceLock(false)
        assertFalse(coordinator.awbLocked)

        // Releasing standalone WB lock while AE/AF lock is still held keeps `awbLocked = true`.
        coordinator.setWhiteBalanceLock(true)
        coordinator.setAeAfLock(
            locked = true,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        coordinator.setWhiteBalanceLock(false)
        assertTrue(coordinator.awbLocked)
        coordinator.setAeAfLock(
            locked = false,
            exposureTracker = tracker,
            minFocusDistanceDiopters = AF_CAPABLE_MIN_DIOPTERS,
        )
        assertFalse(coordinator.awbLocked)

        // Closing the session resets both manual and AE/AF AWB lock flags cleanly.
        coordinator.setWhiteBalanceLock(true)
        assertTrue(coordinator.awbLocked)
        coordinator.onSessionClosed()
        assertFalse(coordinator.awbLocked)
    }

    private companion object {
        const val EXPECTED_SET_WHITE_BALANCE_LOCK_WIRE = "setWhiteBalanceLock"
        const val DEFAULT_ISO = 100
        const val DEFAULT_SHUTTER_S = 1.0 / 125.0
        const val AF_CAPABLE_MIN_DIOPTERS = 10.0
        const val FIXED_FOCUS_DIOPTERS = 0.0
        const val SAMPLE_FOCUS_DIOPTERS = 1.25f
        const val MANUAL_FOCUS_DIOPTERS = 3.5f
        const val CLEAR_MANUAL_FOCUS_SENTINEL = -1.0
        const val WIDE_OPEN_APERTURE = 1.4f
        const val STOPPED_DOWN_APERTURE = 4.0f
        const val INVALID_NEGATIVE_APERTURE = -1.0f
        const val MAIN_PHYSICAL_ID = "2"
        const val MACRO_PHYSICAL_ID = "3"
        const val TELE_PHYSICAL_ID = "4"
        const val MACRO_FOCAL_MM = 2.2
        const val MACRO_SENSOR_W_MM = 5.6
        const val MACRO_SENSOR_H_MM = 4.2
        const val MACRO_EQUIV_MM = 12.0
        const val POINT_A_START_FRAME = 96L
        const val POINT_A_CONVERGED_FRAME = 98L
        const val PRE_CANCEL_IN_FLIGHT_FRAME = 99L
        const val CANCEL_REQUEST_FRAME = 100L
        const val PRE_START_REPEATING_FRAME = 101L
        const val POINT_B_TRIGGER_START_FRAME = 102L
        const val POINT_B_CONVERGED_FRAME = 104L
        const val LATCH_WAIT_BOUND_MS = 1_500L
        const val SHORT_NON_SETTLE_CHECK_MS = 35L
        const val BOUNDED_SHORT_TIMEOUT_MS = 45L
        const val LEGACY_PREMATURE_DISARM_MS = 650L
        const val OPTICAL_BLACK_LEFT = 32
        const val OPTICAL_BLACK_TOP = 24
        const val BINNED_NEGATIVE_W = 4080
        const val BINNED_NEGATIVE_H = 3060
        const val QUAD_BAYER_SCALE = 2
        const val UNBINNED_SENSOR_W = BINNED_NEGATIVE_W * QUAD_BAYER_SCALE
        const val UNBINNED_SENSOR_H = BINNED_NEGATIVE_H * QUAD_BAYER_SCALE
        const val TAP_SUB_LEFT = 1840
        const val TAP_SUB_TOP = 1380
        const val TAP_SUB_RIGHT = 2240
        const val TAP_SUB_BOTTOM = 1680
        const val EDGE_TAP_OFFSET_PX = 20
        const val SINGLE_AF_REGION_SUPPORTED = 1
        const val DUAL_AF_REGIONS_SUPPORTED = 2
        const val EXPECTED_DUAL_REGION_COUNT = 2
        const val CENTER_NORM = 0.5
        const val UNZOOMED_CROP = 1.0
        const val ZOOM_2X_CROP = 2.0
        const val ZOOM_4X_CROP = 4.0
        const val UNZOOMED_RATIO_FLOAT = 1.0f
        const val TELE_5X_ZOOM_RATIO = 5.0f
        const val FACE_SENSOR_SIZE = 1000
        const val HIGH_FACE_SCORE = 90
        const val ROTATION_ZERO = 0
        const val EXPECTED_TWO_FACES = 2
        const val EXPECTED_BACK_CX_1X = 0.65
        const val EXPECTED_FRONT_MIRRORED_CX_1X = 0.35
        const val EXPECTED_FRONT_ZOOMED_2X_CX = 0.20
        const val EXPECTED_ZOOMED_2X_CY = 0.60
        const val EXPECTED_ZOOMED_2X_WIDTH = 0.20
        const val EXPECTED_ZOOMED_2X_HEIGHT = 0.24
        const val SENSOR_MIN_EXP_NS = 50_000L
        const val SENSOR_MAX_EXP_NS = 500_000_000L
        const val SENSOR_MIN_ISO = 50
        const val SENSOR_MAX_ISO = 12_800
        const val MANUAL_EXP_NS = 4_000_000L
        const val MANUAL_ISO = 400
        const val SLOW_METERED_EXP_NS = 100_000_000L
        const val HANDHELD_LIMIT_EXP_NS = 16_666_667L
        const val GRACE_EDGE_BEFORE_MS = 1L
        const val POST_GRACE_MARGIN_MS = 25L
        const val PUMP_TEST_WIDTH = 640
        const val PUMP_TEST_HEIGHT = 480
        const val FLOAT_EPS = 1e-4f
        const val DOUBLE_EPS = 1e-6
    }
}
