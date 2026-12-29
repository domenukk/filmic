package co.dmnk.filmic

import android.graphics.SurfaceTexture
import android.hardware.HardwareBuffer
import android.view.Surface
import io.flutter.plugin.common.MethodChannel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class PluginTeardownAndBoundedAeTest {
    @Test
    fun disposeGuardSuppressesDetachedResultCallbacksAcrossSuccessAndFailure() {
        var disposed = false
        val uiQueue = ArrayList<Runnable>()
        var successCount = 0
        var errorCount = 0
        val recordingResult = object : MethodChannel.Result {
            override fun success(result: Any?) {
                successCount += 1
            }

            override fun error(code: String, msg: String?, details: Any?) {
                errorCount += 1
            }

            override fun notImplemented() {}
        }
        val exec = Executors.newSingleThreadExecutor()
        val taskDone = CountDownLatch(1)
        try {
            HardwareCameraPluginRules.executeOnCameraExecutorWithUiPoster(
                tag = TEST_TAG,
                postOnUiThread = { uiQueue.add(it) },
                executor = exec,
                result = recordingResult,
                isDisposedProvider = { disposed },
            ) {
                taskDone.countDown()
                true
            }
            assertTrue(taskDone.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            disposed = true
            uiQueue.forEach { it.run() }
            assertEquals(0, successCount)

            HardwareCameraPluginRules.reportResultError(
                tag = TEST_TAG,
                postOnUiThread = { it.run() },
                result = recordingResult,
                err = CameraPluginException.NotActive(),
                isDisposedProvider = { disposed },
            )
            HardwareCameraPluginRules.executeOnCameraExecutorWithUiPoster(
                tag = TEST_TAG,
                postOnUiThread = { it.run() },
                executor = exec,
                result = recordingResult,
                isDisposedProvider = { disposed },
            ) {
                throw IllegalStateException(UNREACHABLE_BLOCK_MESSAGE)
            }
            assertEquals(0, errorCount)
        } finally {
            exec.shutdown()
        }
    }

    @Test
    fun shutdownCaptureExecutorDrainsInFlightCaptureBeforeClosingStillAndCameraThreads() {
        val events = CopyOnWriteArrayList<String>()
        val captureExec = Executors.newSingleThreadExecutor()
        val inFlightStarted = CountDownLatch(1)
        val allowFinish = CountDownLatch(1)
        val threadQuitDone = CountDownLatch(1)
        captureExec.execute {
            inFlightStarted.countDown()
            allowFinish.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            events.add(EVENT_CAPTURE_FINISHED)
        }
        assertTrue(inFlightStarted.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
        HardwareCameraPluginRules.shutdownCaptureExecutorAndCloseThreads(
            tag = TEST_TAG,
            captureExecutor = captureExec,
            closeStillCapture = { events.add(EVENT_STILL_CLOSED) },
            quitCameraThread = {
                events.add(EVENT_CAMERA_QUIT)
                threadQuitDone.countDown()
            },
        )
        assertTrue(events.isEmpty())
        allowFinish.countDown()
        assertTrue(threadQuitDone.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
        assertEquals(
            listOf(EVENT_CAPTURE_FINISHED, EVENT_STILL_CLOSED, EVENT_CAMERA_QUIT),
            events,
        )

        // Already-shut-down executor falls back synchronously without leaking threads.
        val fallbackEvents = ArrayList<String>()
        HardwareCameraPluginRules.shutdownCaptureExecutorAndCloseThreads(
            tag = TEST_TAG,
            captureExecutor = captureExec,
            closeStillCapture = { fallbackEvents.add(EVENT_STILL_CLOSED) },
            quitCameraThread = { fallbackEvents.add(EVENT_CAMERA_QUIT) },
        )
        assertEquals(listOf(EVENT_STILL_CLOSED, EVENT_CAMERA_QUIT), fallbackEvents)
    }

    @Test
    fun previewFramePumpThrottlesCpuYuvReadbackToOneHzWhenVulkanTexturePollsIdle() {
        assertEquals(
            FilmicPreviewFramePump.MIN_TEXTURE_IDLE_READBACK_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = true,
                preferFullRate = false,
                observedPollCadenceMs = 1_000L,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = true,
                preferFullRate = false,
                observedPollCadenceMs = 90L,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_PREVIEW_CONVERT_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = true,
                preferFullRate = true,
                observedPollCadenceMs = 1_000L,
            ),
        )
    }

    @Test
    fun vulkanPreviewSinkRebindsSwapchainWithoutDestroyingContextOnResize() {
        var initCalls = 0
        var suspendCalls = 0
        var rebindCalls = 0
        var destroyCalls = 0
        val fakeOps = object : VulkanPreviewNativeOps {
            override fun initVulkanPreviewSurface(surface: Surface): Long {
                initCalls += 1
                return 42L
            }

            override fun renderVulkanPreviewHardwareBuffer(
                handle: Long,
                buffer: HardwareBuffer,
                sensorOrientationDegrees: Int,
                mirrorHorizontal: Boolean,
                cropFactor: Double,
            ): Boolean = true

            override fun suspendVulkanPreviewSurface(handle: Long): Boolean {
                suspendCalls += 1
                return true
            }

            override fun rebindVulkanPreviewSurface(handle: Long, surface: Surface): Boolean {
                rebindCalls += 1
                return true
            }

            override fun destroyVulkanPreviewSurface(handle: Long) {
                destroyCalls += 1
            }
        }
        val sink = FilmicVulkanPreviewSink(nativeOps = fakeOps, apiLevel = 33, asyncPresent = false)
        val surface = Surface(SurfaceTexture(0))
        assertTrue(sink.bind(RegisteredPreviewTexture(1L, surface, 1080, 1440)))
        assertTrue(sink.isVulkanGradedActive)
        sink.suspendForResize()
        assertFalse(sink.isVulkanGradedActive)
        assertTrue(sink.bind(RegisteredPreviewTexture(1L, surface, 1440, 1080)))
        assertTrue(sink.isVulkanGradedActive)
        assertEquals(1, initCalls)
        assertEquals(1, suspendCalls)
        assertEquals(1, rebindCalls)
        assertEquals(0, destroyCalls)
        sink.detach()
        assertEquals(1, destroyCalls)
    }

    @Test
    fun vulkanPreviewSinkGuardsSuspendedUnavailableAndClosedBind() {
        var initCalls = 0
        var destroyCalls = 0
        var fallbackCalls = 0
        val fakeOps = object : VulkanPreviewNativeOps {
            override fun initVulkanPreviewSurface(surface: Surface): Long {
                initCalls += 1
                return 77L
            }

            override fun renderVulkanPreviewHardwareBuffer(
                handle: Long,
                buffer: HardwareBuffer,
                sensorOrientationDegrees: Int,
                mirrorHorizontal: Boolean,
                cropFactor: Double,
            ): Boolean = true

            override fun suspendVulkanPreviewSurface(handle: Long): Boolean = true

            override fun rebindVulkanPreviewSurface(handle: Long, surface: Surface): Boolean = true

            override fun destroyVulkanPreviewSurface(handle: Long) {
                destroyCalls += 1
            }
        }
        val sink = FilmicVulkanPreviewSink(
            nativeOps = fakeOps,
            apiLevel = 33,
            asyncPresent = false,
            maxConsecutiveRenderFailures = 1,
            onFallbackToEngineStream = { fallbackCalls += 1 },
        )
        val surface = Surface(SurfaceTexture(0))
        assertTrue(sink.bind(RegisteredPreviewTexture(1L, surface, 1080, 1440)))
        sink.suspendForResize()

        // While suspended, unavailable HardwareBuffer callbacks must NOT destroy the warm handle.
        sink.recordUnavailableHardwareBuffer()
        assertEquals(0, destroyCalls)
        assertEquals(0, fallbackCalls)

        // Closing the sink prevents any racing bind() from creating a leaked VulkanContext handle.
        sink.close()
        assertEquals(1, destroyCalls)
        assertFalse(sink.bind(RegisteredPreviewTexture(2L, surface, 1080, 1440)))
        assertEquals(1, initCalls)
    }

    @Test
    fun vulkanPreviewSinkDestroysHandleWhenSuspendFailsAndHandlesNeedsRebind() {
        assertEquals(-2, FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_NEEDS_REBIND)
        val unsafeClass = Class.forName("sun.misc.Unsafe")
        val unsafe = unsafeClass.getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val alloc = unsafeClass.getMethod("allocateInstance", Class::class.java)
        val hb = HardwareBuffer::class.java.cast(alloc.invoke(unsafe, HardwareBuffer::class.java))!!

        var nextHandle = 100L
        var rebindCalls = 0
        var destroyCalls = 0
        var fallbackCalls = 0
        val fakeOps = object : VulkanPreviewNativeOps {
            override fun initVulkanPreviewSurface(surface: Surface): Long = nextHandle++
            override fun renderVulkanPreviewHardwareBufferSlot(
                handle: Long,
                buffer: HardwareBuffer,
                nextFallbackSlot: Int,
                sensorOrientationDegrees: Int,
                mirrorHorizontal: Boolean,
                cropFactor: Double,
                thermalThrottled: Boolean,
            ): Int = FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_NEEDS_REBIND

            override fun suspendVulkanPreviewSurface(handle: Long): Boolean = false
            override fun rebindVulkanPreviewSurface(handle: Long, surface: Surface): Boolean {
                rebindCalls += 1
                return true
            }

            override fun destroyVulkanPreviewSurface(handle: Long) {
                destroyCalls += 1
            }
        }
        val sink = FilmicVulkanPreviewSink(
            nativeOps = fakeOps,
            apiLevel = 33,
            asyncPresent = false,
            maxConsecutiveRenderFailures = 2,
            onFallbackToEngineStream = { fallbackCalls += 1 },
        )
        val surface = Surface(SurfaceTexture(0))
        val reg = RegisteredPreviewTexture(1L, surface, 1080, 1440)
        assertTrue(sink.bind(reg))

        // Failed suspend tears down the handle cleanly so the next bind creates a fresh context.
        sink.suspendForResize()
        assertFalse(sink.isVulkanGradedActive)
        assertEquals(1, destroyCalls)
        assertTrue(sink.bind(reg))
        assertEquals(101L, sink.activeNativeHandle)

        // NEEDS_REBIND returns false, clears bound size so bind() rebinds, and increments failure counter.
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertTrue(sink.isVulkanGradedActive)
        assertTrue(sink.bind(reg))
        assertEquals(1, rebindCalls)

        // Two consecutive NEEDS_REBIND outcomes trip fallback and destroy the handle.
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertFalse(sink.isVulkanGradedActive)
        assertEquals(2, destroyCalls)
        assertEquals(1, fallbackCalls)
    }

    @Test
    fun gravityStreamHandlerDeadbandDriftLifecycleAndInvalidInput() {
        val context = object : android.content.ContextWrapper(null) {
            override fun getSystemService(name: String): Any? = null
        }
        val handler = GravityStreamHandler(context)
        val emitted = ArrayList<Map<Any?, Any?>>()
        val sink = object : io.flutter.plugin.common.EventChannel.EventSink {
            override fun success(event: Any?) {
                val raw = event as? Map<*, *> ?: error("Expected Map gravity payload")
                emitted.add(HashMap(raw))
            }

            override fun error(errorCode: String?, errorMessage: String?, errorDetails: Any?) = Unit

            override fun endOfStream() = Unit
        }
        val g = android.hardware.SensorManager.GRAVITY_EARTH

        // Short and non-finite inputs are ignored cleanly without caching or emitting.
        handler.dispatchRawValues(floatArrayOf(0f, g), sink, GravitySource.GRAVITY)
        handler.dispatchRawValues(floatArrayOf(Float.NaN, g, 0f), sink, GravitySource.GRAVITY)
        handler.dispatchRawValues(floatArrayOf(0f, Float.POSITIVE_INFINITY, 0f), sink, GravitySource.GRAVITY)
        assertEquals(0, emitted.size)

        // First valid sample emits; sub-deadband jitter (< 0.002 g) is suppressed.
        handler.dispatchRawValues(floatArrayOf(0f, g, 0f), sink, GravitySource.GRAVITY)
        handler.dispatchRawValues(floatArrayOf(0.001f * g, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(1, emitted.size)

        // Cumulative slow drift crossing >= 0.002 g relative to last emitted sample emits.
        handler.dispatchRawValues(floatArrayOf(0.0025f * g, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(2, emitted.size)

        // pause() resets last-sample state so an identical sample emits again after resume.
        handler.pause()
        handler.dispatchRawValues(floatArrayOf(0.0025f * g, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(3, emitted.size)
        assertEquals(ORIENTATION_0_DEG, handler.latestDeviceOrientationDegrees)

        // Rotated 90° CW (top edge pointing right -> Android accel (-g, 0, 0)):
        handler.dispatchRawValues(floatArrayOf(-g, 0f, 0f), sink, GravitySource.GRAVITY)
        assertEquals(ORIENTATION_90_DEG, handler.latestDeviceOrientationDegrees)

        // Flat on table (Android accel (0, 0, +g)) preserves previous orientation:
        handler.dispatchRawValues(floatArrayOf(0f, 0f, g), sink, GravitySource.GRAVITY)
        assertEquals(ORIENTATION_90_DEG, handler.latestDeviceOrientationDegrees)

        // Rotated 270° CW (top edge pointing left -> Android accel (+g, 0, 0)):
        handler.dispatchRawValues(floatArrayOf(g, 0f, 0f), sink, GravitySource.GRAVITY)
        assertEquals(ORIENTATION_270_DEG, handler.latestDeviceOrientationDegrees)

        // dispose() clears cached orientation back to 0°.
        handler.dispose()
        assertEquals(ORIENTATION_0_DEG, handler.latestDeviceOrientationDegrees)
    }

    private companion object {
        const val TEST_TAG = "PluginTeardownTest"
        const val UNREACHABLE_BLOCK_MESSAGE = "unreachable after dispose"
        const val LATCH_TIMEOUT_MS = 2_000L
        const val EVENT_CAPTURE_FINISHED = "capture_finished"
        const val EVENT_STILL_CLOSED = "still_closed"
        const val EVENT_CAMERA_QUIT = "camera_quit"
        const val ORIENTATION_0_DEG = 0
        const val ORIENTATION_90_DEG = 90
        const val ORIENTATION_270_DEG = 270
    }
}
