package co.dmnk.filmic

import android.app.Activity
import android.content.ContentResolver
import android.content.pm.ApplicationInfo
import android.graphics.SurfaceTexture
import android.hardware.HardwareBuffer
import android.hardware.camera2.CaptureResult
import android.os.Build
import android.view.Surface
import io.flutter.plugin.common.BinaryMessenger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.ByteBuffer
import java.nio.file.Files
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

class S92PreviewTransformFpsAndKeepScreenOnTest {

    @Test
    fun swapchainAspectCompatibilityRejectsTeleAndP010AspectMismatches() {
        // 24mm wide 4:3 (1440x1080) vs 104mm tele 1.453:1 (1440x990, +9.1% aspect delta) -> MUST reject!
        assertFalse(
            PreviewTransformCoordinator.isSwapchainAspectCompatible(
                existingWidth = LANDSCAPE_4_3_W,
                existingHeight = LANDSCAPE_4_3_H,
                targetWidth = LANDSCAPE_TELE_W,
                targetHeight = LANDSCAPE_TELE_H,
            ),
        )
        // Portrait 3:4 (1080x1440) vs Portrait tele (990x1440) -> MUST reject!
        assertFalse(
            PreviewTransformCoordinator.isSwapchainAspectCompatible(
                existingWidth = LANDSCAPE_4_3_H,
                existingHeight = LANDSCAPE_4_3_W,
                targetWidth = LANDSCAPE_TELE_H,
                targetHeight = LANDSCAPE_TELE_W,
            ),
        )
        // 4:3 (1440x1080) vs P010_HLG10 16:9 (1440x810) -> MUST reject!
        assertFalse(
            PreviewTransformCoordinator.isSwapchainAspectCompatible(
                existingWidth = LANDSCAPE_4_3_W,
                existingHeight = LANDSCAPE_4_3_H,
                targetWidth = LANDSCAPE_16_9_W,
                targetHeight = LANDSCAPE_16_9_H,
            ),
        )
        // Orientation flip (1440x1080 vs 1080x1440) -> MUST reject!
        assertFalse(
            PreviewTransformCoordinator.isSwapchainAspectCompatible(
                existingWidth = LANDSCAPE_4_3_W,
                existingHeight = LANDSCAPE_4_3_H,
                targetWidth = LANDSCAPE_4_3_H,
                targetHeight = LANDSCAPE_4_3_W,
            ),
        )
        // Minor even-rounding delta within 1% (1440x990 vs 1440x992 = 0.2%) -> allowed!
        assertTrue(
            PreviewTransformCoordinator.isSwapchainAspectCompatible(
                existingWidth = LANDSCAPE_TELE_W,
                existingHeight = LANDSCAPE_TELE_H,
                targetWidth = LANDSCAPE_TELE_W,
                targetHeight = LANDSCAPE_TELE_ROUNDED_H,
            ),
        )
    }

    @Test
    fun previewTransformCoordinatorKeepsSwapchainAtomicAndNeverDropsDeferredConfigRefresh() {
        val coordinator = PreviewTransformCoordinator(
            initialDisplayRotationDegrees = ROT_0,
            initialDisplayConfigKey = KEY_ROT_0,
        )
        coordinator.commitBoundSwapchainTransform(
            swapchainWidth = PORTRAIT_W,
            swapchainHeight = PORTRAIT_H,
            displayRotationDegrees = ROT_0,
        )

        // Display rotates to 90° while session is recording/closing: observed rotation updates for
        // stills/gravity, but activeTransformState stays coupled to the old portrait swapchain AND
        // config key stays uncommitted so refresh is NOT dropped!
        val decision = coordinator.onDisplayConfigObserved(
            nextDisplayRotationDegrees = ROT_90,
            nextConfigKey = KEY_ROT_90,
        )
        assertTrue(decision.rotationChanged)
        assertTrue(decision.needsRefresh)
        assertEquals(ROT_90, coordinator.latestDisplayRotationDegrees)
        assertEquals(
            PreviewTransformState(PORTRAIT_W, PORTRAIT_H, ROT_0),
            coordinator.activeTransformState,
        )
        assertTrue(coordinator.hasPendingDisplayConfigRefresh(KEY_ROT_90))

        // Once swapchain finishes resizing to landscape (1440x1080), both swapchain dims and
        // displayRotationDegrees flip atomically together, and config key commits.
        coordinator.commitBoundSwapchainTransform(
            swapchainWidth = LANDSCAPE_4_3_W,
            swapchainHeight = LANDSCAPE_4_3_H,
            displayRotationDegrees = ROT_90,
        )
        coordinator.commitDisplayConfigKey(KEY_ROT_90)
        assertEquals(
            PreviewTransformState(LANDSCAPE_4_3_W, LANDSCAPE_4_3_H, ROT_90),
            coordinator.activeTransformState,
        )
        assertFalse(coordinator.hasPendingDisplayConfigRefresh(KEY_ROT_90))

        // Synchronous rotation query noticing ROT_270 invalidates committed key so refresh runs.
        assertTrue(coordinator.syncObservedDisplayRotation(ROT_270))
        assertTrue(coordinator.hasPendingDisplayConfigRefresh(KEY_ROT_90))
    }

    @Test
    fun vulkanPreviewThermalThrottlePasses100PercentOf30FpsAndHalves60Fps() {
        val surface = Surface(SurfaceTexture(0))
        val deliveredCount = AtomicInteger(0)
        val skippedLeasesClosed = AtomicInteger(0)
        val ops = object : VulkanPreviewNativeOps {
            override fun initVulkanPreviewSurface(surface: Surface): Long = NATIVE_HANDLE
            override fun renderVulkanPreviewHardwareBuffer(
                handle: Long,
                buffer: HardwareBuffer,
                sensorOrientationDegrees: Int,
                mirrorHorizontal: Boolean,
                cropFactor: Double,
            ): Boolean = true

            override fun destroyVulkanPreviewSurface(handle: Long) = Unit
        }
        val throttled = AtomicBoolean(true)
        val clockNs = AtomicLong(INITIAL_CLOCK_NS)
        val sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.UPSIDE_DOWN_CAKE,
            maxConsecutiveRenderFailures = MAX_TEST_FAILURES,
            isThermalThrottled = throttled,
            nowElapsedNanos = { clockNs.get() },
        )
        assertTrue(sink.bind(RegisteredPreviewTexture(1L, surface, LANDSCAPE_4_3_W, LANDSCAPE_4_3_H)))

        // 1. 30.0 FPS stream (33.33 ms cadence with realistic ±3 ms jitter): 30/30 frames delivered!
        val jitterOffsetsNs = longArrayOf(0L, -3_000_000L, 3_000_000L, -2_000_000L, 2_000_000L)
        for (frameIndex in 0 until FRAMES_30FPS_COUNT) {
            if (frameIndex > 0) {
                val jitter = jitterOffsetsNs[frameIndex % jitterOffsetsNs.size]
                clockNs.addAndGet(FRAME_30FPS_NS + jitter)
            }
            sink.presentHardwareBufferSource(
                frameLease = AutoCloseable { skippedLeasesClosed.incrementAndGet() },
            ) {
                deliveredCount.incrementAndGet()
                null
            }
        }
        assertEquals(
            "Thermal throttle must pass 100% of 30 FPS frames (never alias 30 FPS to 8-15 FPS)",
            FRAMES_30FPS_COUNT,
            deliveredCount.get(),
        )
        assertEquals(0, skippedLeasesClosed.get())

        // 2. 60.0 FPS stream (16.67 ms cadence): cleanly halved to 30/60 (30.0 FPS)!
        throttled.set(false)
        sink.presentHardwareBufferSource { null } // resets thermal timestamp
        deliveredCount.set(0)
        skippedLeasesClosed.set(0)
        throttled.set(true)
        for (frameIndex in 0 until FRAMES_60FPS_COUNT) {
            if (frameIndex > 0) {
                clockNs.addAndGet(FRAME_60FPS_NS)
            }
            sink.presentHardwareBufferSource(
                frameLease = AutoCloseable { skippedLeasesClosed.incrementAndGet() },
            ) {
                deliveredCount.incrementAndGet()
                null
            }
        }
        assertEquals(
            "Thermal throttle must halve 60 FPS stream cleanly to 30 FPS",
            FRAMES_30FPS_COUNT,
            deliveredCount.get(),
        )
        assertEquals(FRAMES_30FPS_COUNT, skippedLeasesClosed.get())
        sink.close()
    }

    @Test
    fun stillRequestsPreviewFpsSelectorSupports60FpsWhenCompatibleAnd30FpsWhenRawOrThermalCapped() {
        val advertisedRanges = listOf(
            7 to 30,
            15 to 30,
            24 to 30,
            30 to 30,
            15 to 60,
            24 to 60,
            30 to 60,
            60 to 60,
        )

        // JPEG-only / no RAW stream + cool thermals -> 60 FPS enabled (`[30, 60]`).
        assertTrue(
            StillRequests.canStreamPreviewAt60Fps(
                hasRawStream = false,
                rawMinFrameDurationNs = 0L,
                isThermalThrottled = false,
            ),
        )
        val highFpsIdx = StillRequests.selectPreviewFpsRangeIndex(advertisedRanges, allow60Fps = true)
        assertEquals(30 to 60, advertisedRanges[checkNotNull(highFpsIdx)])

        // Fast RAW stream (<= 16.67 ms min duration) + cool thermals -> 60 FPS enabled!
        assertTrue(
            StillRequests.canStreamPreviewAt60Fps(
                hasRawStream = true,
                rawMinFrameDurationNs = FRAME_60FPS_NS,
                isThermalThrottled = false,
            ),
        )

        // Standard RAW_SENSOR capped at 30 FPS (33.33 ms min duration) -> stays at 30 FPS (`[24, 30]`).
        assertFalse(
            StillRequests.canStreamPreviewAt60Fps(
                hasRawStream = true,
                rawMinFrameDurationNs = FRAME_30FPS_NS,
                isThermalThrottled = false,
            ),
        )
        val standardFpsIdx = StillRequests.selectPreviewFpsRangeIndex(advertisedRanges, allow60Fps = false)
        assertEquals(24 to 30, advertisedRanges[checkNotNull(standardFpsIdx)])

        // Under SEVERE+ thermal throttling, even JPEG-only caps cleanly to 30 FPS.
        assertFalse(
            StillRequests.canStreamPreviewAt60Fps(
                hasRawStream = false,
                rawMinFrameDurationNs = 0L,
                isThermalThrottled = true,
            ),
        )

        // Foldable-style range list (`[7, 30], [15, 30], [30, 30]`): selects `[15, 30]`.
        val foldableStyleRanges = listOf(7 to 30, 15 to 30, 30 to 30)
        val foldableIdx = StillRequests.selectPreviewFpsRangeIndex(foldableStyleRanges, allow60Fps = false)
        assertEquals(15 to 30, foldableStyleRanges[checkNotNull(foldableIdx)])
    }

    @Test
    fun stillCaptureSkipsRedundantAutoFlashPrecaptureOnlyWhenAeConverged() {
        assertTrue(
            StillCapture.shouldSkipConvergedAutoFlashPrecapture(
                flashMode = FlashModeWire.AUTO,
                latestPreviewAeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
            ),
        )
        assertTrue(
            StillCapture.shouldSkipConvergedAutoFlashPrecapture(
                flashMode = FlashModeWire.AUTO,
                latestPreviewAeState = CaptureResult.CONTROL_AE_STATE_LOCKED,
            ),
        )
        assertFalse(
            StillCapture.shouldSkipConvergedAutoFlashPrecapture(
                flashMode = FlashModeWire.AUTO,
                latestPreviewAeState = CaptureResult.CONTROL_AE_STATE_FLASH_REQUIRED,
            ),
        )
        assertFalse(
            StillCapture.shouldSkipConvergedAutoFlashPrecapture(
                flashMode = FlashModeWire.AUTO,
                latestPreviewAeState = CaptureResult.CONTROL_AE_STATE_SEARCHING,
            ),
        )
        assertFalse(
            StillCapture.shouldSkipConvergedAutoFlashPrecapture(
                flashMode = FlashModeWire.AUTO,
                latestPreviewAeState = null,
            ),
        )
        assertFalse(
            StillCapture.shouldSkipConvergedAutoFlashPrecapture(
                flashMode = FlashModeWire.ON,
                latestPreviewAeState = CaptureResult.CONTROL_AE_STATE_CONVERGED,
            ),
        )
    }

    @Test
    fun keepScreenOnControllerReleasesOnPauseAndIdleTimeoutUnlessBusy() {
        var isBusy = false
        var scheduledTask: Runnable? = null
        var scheduledDelayMs = -1L
        val appliedStates = mutableListOf<Boolean>()
        val controller = ForegroundKeepScreenOnController(
            scheduleIdleCheck = { delayMs, task ->
                scheduledDelayMs = delayMs
                scheduledTask = task
            },
            cancelIdleCheck = { scheduledTask = null },
            isBusyProvider = { isBusy },
            applyKeepScreenOnFlag = { appliedStates.add(it) },
        )

        controller.onResumed()
        assertTrue(controller.isKeepScreenOnActive)
        assertEquals(ForegroundKeepScreenOnController.IDLE_KEEP_SCREEN_ON_TIMEOUT_MS, scheduledDelayMs)
        assertEquals(listOf(true), appliedStates)

        // While recording/developing is busy, idle timeout keeps screen on and reschedules.
        isBusy = true
        checkNotNull(scheduledTask).run()
        assertTrue(controller.isKeepScreenOnActive)
        assertEquals(listOf(true), appliedStates)

        // Once idle, timeout clears FLAG_KEEP_SCREEN_ON so unattended device sleeps safely.
        isBusy = false
        checkNotNull(scheduledTask).run()
        assertFalse(controller.isKeepScreenOnActive)
        assertEquals(listOf(true, false), appliedStates)

        // Touch/key interaction in foreground re-arms FLAG_KEEP_SCREEN_ON.
        controller.onUserInteraction()
        assertTrue(controller.isKeepScreenOnActive)
        assertEquals(listOf(true, false, true), appliedStates)

        // Pausing immediately clears FLAG_KEEP_SCREEN_ON and cancels idle timer.
        controller.onPausedOrStopped()
        assertFalse(controller.isKeepScreenOnActive)
        assertEquals(null, scheduledTask)
        assertEquals(listOf(true, false, true, false), appliedStates)
    }

    @Test
    fun startLiveStreamPayloadIncludesExactTextureDimensions() {
        val surface = Surface(SurfaceTexture(0))
        val payload = FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
            started = true,
            registered = RegisteredPreviewTexture(TEXTURE_ID, surface, LANDSCAPE_TELE_W, LANDSCAPE_TELE_H),
        )
        assertEquals(TEXTURE_ID, payload[CameraKey.PREVIEW_TEXTURE_ID])
        assertEquals(LANDSCAPE_TELE_W, payload[CameraKey.PREVIEW_TEXTURE_WIDTH])
        assertEquals(LANDSCAPE_TELE_H, payload[CameraKey.PREVIEW_TEXTURE_HEIGHT])
        assertEquals(PreviewRenderModeWire.FLUTTER_TEXTURE.wire, payload[CameraKey.PREVIEW_RENDER_MODE])
    }

    @Test
    fun filmicHardwareCameraPluginConstructsAndDisposesWithoutInitOrderNpe() {
        val tempRoot = Files.createTempDirectory("filmic_plugin_ctor_test_").toFile()
        val cacheDir = File(tempRoot, "cache").apply { mkdirs() }
        val filesDir = File(tempRoot, "files").apply { mkdirs() }
        val dataDir = File(tempRoot, "data").apply { mkdirs() }
        val appInfo = ApplicationInfo().apply { this.dataDir = dataDir.absolutePath }
        val registeredChannels = mutableSetOf<String>()
        val messenger = object : BinaryMessenger {
            override fun send(channel: String, message: ByteBuffer?) = Unit
            override fun send(channel: String, message: ByteBuffer?, callback: BinaryMessenger.BinaryReply?) = Unit
            override fun setMessageHandler(channel: String, handler: BinaryMessenger.BinaryMessageHandler?) {
                if (handler != null) {
                    registeredChannels.add(channel)
                }
            }
        }
        val stubActivity = object : Activity() {
            private val resolver = object : ContentResolver(null) {}
            override fun getCacheDir(): File = cacheDir
            override fun getFilesDir(): File = filesDir
            override fun getApplicationInfo(): ApplicationInfo = appInfo
            override fun getContentResolver(): ContentResolver = resolver
            override fun getSystemService(name: String): Any? = null
        }
        try {
            val plugin = FilmicHardwareCameraPlugin(
                activity = stubActivity,
                messenger = messenger,
                textureRegistry = null,
            )
            assertTrue(registeredChannels.contains(CameraChannelContract.METHOD_CHANNEL))
            assertTrue(registeredChannels.contains(CameraChannelContract.CONTROL_CHANNEL))
            assertTrue(registeredChannels.contains(CameraChannelContract.ORIENTATION_CHANNEL))
            plugin.dispose()
        } finally {
            tempRoot.deleteRecursively()
        }
    }

    @Test
    fun manualPreviewFrameDurationFloorsAt30FpsAndPreservesLongExposures() {
        assertEquals(
            ActiveCameraPreviewRequests.MANUAL_PREVIEW_MIN_FRAME_DURATION_NS,
            ActiveCameraPreviewRequests.resolveManualPreviewFrameDurationNs(EXPOSURE_1_4000_S_NS),
        )
        assertEquals(
            ActiveCameraPreviewRequests.MANUAL_PREVIEW_MIN_FRAME_DURATION_NS,
            ActiveCameraPreviewRequests.resolveManualPreviewFrameDurationNs(FRAME_30FPS_NS),
        )
        assertEquals(
            EXPOSURE_1_10_S_NS,
            ActiveCameraPreviewRequests.resolveManualPreviewFrameDurationNs(EXPOSURE_1_10_S_NS),
        )
    }

    @Test
    fun uprightTextureDimensionsClampLongEdgeTo1080WithoutAspectStretch() {
        assertEquals(
            1080 to 810,
            HardwareCameraPluginRules.computeUprightTextureDimensions(
                negativeWidth = 4000,
                negativeHeight = 3000,
                sensorOrientationDegrees = ROT_0,
                previewWidth = LANDSCAPE_4_3_W,
                previewHeight = LANDSCAPE_4_3_H,
            ),
        )
        assertEquals(
            810 to 1080,
            HardwareCameraPluginRules.computeUprightTextureDimensions(
                negativeWidth = 4000,
                negativeHeight = 3000,
                sensorOrientationDegrees = ROT_90,
                previewWidth = PORTRAIT_W,
                previewHeight = PORTRAIT_H,
            ),
        )
    }

    @Test
    fun commitDisplayConfigKeyPreservesNewerObservedRotationKey() {
        val coordinator = PreviewTransformCoordinator(
            initialDisplayRotationDegrees = ROT_0,
            initialDisplayConfigKey = KEY_ROT_0,
        )
        coordinator.onDisplayConfigObserved(ROT_90, KEY_ROT_90)
        // A rapid second rotation arrives before the first finishes committing on controlExecutor.
        coordinator.onDisplayConfigObserved(ROT_270, KEY_ROT_270)
        coordinator.commitDisplayConfigKey(KEY_ROT_90)
        assertTrue(coordinator.hasPendingDisplayConfigRefresh(KEY_ROT_90))
        coordinator.commitDisplayConfigKey(KEY_ROT_270)
        assertFalse(coordinator.hasPendingDisplayConfigRefresh(KEY_ROT_270))
    }

    @Test
    fun videoDevelopCheckpointClassificationDeletesCompletedAndExpiredJobs() {
        assertEquals(
            FilmicVideoDevelopService.CheckpointResumeDecision.DELETE_COMPLETED,
            FilmicVideoDevelopService.classifyCheckpointForResume(
                status = "RUNNING",
                jobId = "job_done",
                sourceClipPath = "src.mp4",
                outputClipPath = "out.mp4",
                isAlreadyActive = false,
                sourceExists = true,
                outputAlreadyCompleted = true,
            ),
        )
        assertEquals(
            FilmicVideoDevelopService.CheckpointResumeDecision.DELETE_STALE_EXPIRED,
            FilmicVideoDevelopService.classifyCheckpointForResume(
                status = "RUNNING",
                jobId = "job_expired",
                sourceClipPath = "src.mp4",
                outputClipPath = "out.mp4",
                isAlreadyActive = false,
                sourceExists = true,
                isExpired = true,
            ),
        )
    }

    @Test
    fun vulkanPreviewSinkPausePresentationImmediatelyStopsSubmissionsAndResumeRestores() {
        val surface = Surface(SurfaceTexture(0))
        val acquireCalls = AtomicInteger(0)
        val leaseCloses = AtomicInteger(0)
        val ops = object : VulkanPreviewNativeOps {
            override fun initVulkanPreviewSurface(surface: Surface): Long = NATIVE_HANDLE
            override fun renderVulkanPreviewHardwareBuffer(
                handle: Long,
                buffer: HardwareBuffer,
                sensorOrientationDegrees: Int,
                mirrorHorizontal: Boolean,
                cropFactor: Double,
            ): Boolean = true

            override fun destroyVulkanPreviewSurface(handle: Long) = Unit
        }
        val sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.UPSIDE_DOWN_CAKE,
            maxConsecutiveRenderFailures = MAX_TEST_FAILURES,
        )
        assertTrue(sink.bind(RegisteredPreviewTexture(TEXTURE_ID, surface, LANDSCAPE_4_3_W, LANDSCAPE_4_3_H)))
        assertFalse(sink.isPresentationPaused)

        // Pausing (e.g. Activity.onPause / KEYCODE_HOME) drops frames before touching GPU/AHB,
        // closes incoming leases cleanly, and keeps the Vulkan swapchain warm.
        sink.pausePresentation()
        assertTrue(sink.isPresentationPaused)
        assertTrue(sink.isVulkanGradedActive)
        val pausedHandled = sink.presentHardwareBufferSource(
            frameLease = AutoCloseable { leaseCloses.incrementAndGet() },
        ) {
            acquireCalls.incrementAndGet()
            null
        }
        assertTrue("Paused sink must consume frame cleanly without falling back to CPU", pausedHandled)
        assertEquals("Paused sink must not acquire/submit new Vulkan frames", 0, acquireCalls.get())
        assertEquals("Paused sink must close skipped frame leases cleanly", 1, leaseCloses.get())
        assertTrue("Paused sink must keep swapchain handle active for fast resume", sink.isVulkanGradedActive)

        // Resuming (Activity.onResume) immediately re-enables frame acquisition/submission.
        sink.resumePresentation()
        assertFalse(sink.isPresentationPaused)
        sink.presentHardwareBufferSource {
            acquireCalls.incrementAndGet()
            null
        }
        assertEquals("Resumed sink must resume Vulkan frame submissions", 1, acquireCalls.get())
        sink.close()
    }

    private companion object {
        const val NATIVE_HANDLE = 42L
        const val TEXTURE_ID = 99L
        const val MAX_TEST_FAILURES = 200
        const val ROT_0 = 0
        const val ROT_90 = 90
        const val ROT_270 = 270
        const val KEY_ROT_0 = 1001L
        const val KEY_ROT_90 = 1002L
        const val KEY_ROT_270 = 1003L
        const val EXPOSURE_1_4000_S_NS = 250_000L
        const val EXPOSURE_1_10_S_NS = 100_000_000L
        const val PORTRAIT_W = 1080
        const val PORTRAIT_H = 1440
        const val LANDSCAPE_4_3_W = 1440
        const val LANDSCAPE_4_3_H = 1080
        const val LANDSCAPE_TELE_W = 1440
        const val LANDSCAPE_TELE_H = 990
        const val LANDSCAPE_TELE_ROUNDED_H = 992
        const val LANDSCAPE_16_9_W = 1440
        const val LANDSCAPE_16_9_H = 810
        const val INITIAL_CLOCK_NS = 10_000_000_000L
        const val FRAME_30FPS_NS = 33_333_333L
        const val FRAME_60FPS_NS = 16_666_667L
        const val FRAMES_30FPS_COUNT = 30
        const val FRAMES_60FPS_COUNT = 60
    }
}
