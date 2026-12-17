package co.dmnk.filmic

import android.hardware.HardwareBuffer
import android.media.MediaRecorder
import android.os.Build
import android.view.Surface
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

private class FakePreviewTextureHandle(
    override val textureId: Long,
    override var surface: Surface?,
    private val eventLog: MutableList<String>? = null,
) : PreviewTextureSurfaceHandle {
    var width: Int = 0
        private set
    var height: Int = 0
        private set
    var releaseCount: Int = 0
        private set
    private var cleanupCb: (() -> Unit)? = null
    private var availableCb: (() -> Unit)? = null

    override fun setSize(width: Int, height: Int) {
        this.width = width
        this.height = height
        eventLog?.add("surfaceSetSize:${width}x$height")
    }

    override fun setLifecycleCallbacks(onCleanup: () -> Unit, onAvailable: () -> Unit) {
        cleanupCb = onCleanup
        availableCb = onAvailable
    }

    override fun release() {
        releaseCount += 1
        eventLog?.add("surfaceRelease:$textureId")
    }

    fun triggerCleanup() {
        cleanupCb?.invoke()
    }

    fun triggerAvailable() {
        availableCb?.invoke()
    }
}

private data class RecordedVulkanRender(
    val handle: Long,
    val sensorOrientationDegrees: Int,
    val mirrorHorizontal: Boolean,
    val cropFactor: Double,
    val thermalThrottled: Boolean = false,
)

private class FakeVulkanPreviewNativeOps(
    private val eventLog: MutableList<String> = mutableListOf(),
    var nextInitHandle: () -> Long = { 1001L },
    var renderResult: (Long, HardwareBuffer) -> Boolean = { _, _ -> true },
) : VulkanPreviewNativeOps {
    val initSurfaces = mutableListOf<Surface>()
    val renderedHandles = mutableListOf<Long>()
    val recordedRenders = mutableListOf<RecordedVulkanRender>()
    val flushedHandles = mutableListOf<Long>()
    val destroyedHandles = mutableListOf<Long>()

    override fun initVulkanPreviewSurface(surface: Surface): Long {
        initSurfaces.add(surface)
        val handle = nextInitHandle()
        eventLog.add("vkInit:$handle")
        return handle
    }

    override fun renderVulkanPreviewHardwareBufferSlot(
        handle: Long,
        buffer: HardwareBuffer,
        nextFallbackSlot: Int,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        thermalThrottled: Boolean,
    ): Int {
        renderedHandles.add(handle)
        recordedRenders.add(
            RecordedVulkanRender(
                handle = handle,
                sensorOrientationDegrees = sensorOrientationDegrees,
                mirrorHorizontal = mirrorHorizontal,
                cropFactor = cropFactor,
                thermalThrottled = thermalThrottled,
            ),
        )
        eventLog.add("vkRender:$handle")
        return if (renderResult(handle, buffer)) {
            FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_SLOT_BASE + nextFallbackSlot
        } else {
            FilmicNativePreviewBridge.VULKAN_RENDER_OUTCOME_FAILED
        }
    }

    override fun flushVulkanPreviewInputs(handle: Long) {
        flushedHandles.add(handle)
        eventLog.add("vkFlush:$handle")
    }

    override fun destroyVulkanPreviewSurface(handle: Long) {
        destroyedHandles.add(handle)
        eventLog.add("vkDestroy:$handle")
    }
}

class AndroidPreviewTextureTest {
    private fun <T> allocateStub(clazz: Class<T>): T {
        val unsafeClass = Class.forName("sun.misc.Unsafe")
        val theUnsafe = unsafeClass.getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val allocateInstance = unsafeClass.getMethod("allocateInstance", Class::class.java)
        return clazz.cast(allocateInstance.invoke(theUnsafe, clazz))!!
    }

    private fun fakeSurface(): Surface = allocateStub(Surface::class.java)

    private fun fakeHardwareBuffer(): HardwareBuffer = allocateStub(HardwareBuffer::class.java)

    @Test
    fun previewRenderModeWireParsesStronglyAndDefaultsToEngineFrameStream() {
        assertEquals(PreviewRenderModeWire.FLUTTER_TEXTURE, PreviewRenderModeWire.fromWireOrDefault("flutterTexture"))
        assertEquals(
            PreviewRenderModeWire.ENGINE_FRAME_STREAM,
            PreviewRenderModeWire.fromWireOrDefault("engineFrameStream"),
        )
        assertEquals(PreviewRenderModeWire.ENGINE_FRAME_STREAM, PreviewRenderModeWire.fromWireOrDefault(null))
        assertEquals(PreviewRenderModeWire.ENGINE_FRAME_STREAM, PreviewRenderModeWire.fromWireOrDefault("unknown"))
    }

    @Test
    fun registerResizeCleanupAndUnregisterLifecycleMaintainsHonestState() {
        val surface = fakeSurface()
        val createdHandles = mutableListOf<FakePreviewTextureHandle>()
        var cleanupNotifications = 0
        val host = FilmicAndroidPreviewTexture(
            factory = {
                FakePreviewTextureHandle(
                    textureId = 42L + createdHandles.size,
                    surface = surface,
                ).also { createdHandles.add(it) }
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
            onSurfaceCleanedUp = { cleanupNotifications += 1 },
        )

        assertFalse(host.isRegistered)
        assertNull(host.textureId)
        assertNull(host.activeSurface())

        val first = host.registerOrResize(1280, 960)
        assertNotNull(first)
        assertEquals(42L, first!!.textureId)
        assertSame(surface, first.surface)
        assertTrue(host.isRegistered)
        assertEquals(42L, host.textureId)
        assertSame(surface, host.activeSurface())
        assertEquals(1280, createdHandles[0].width)
        assertEquals(960, createdHandles[0].height)

        // Resizing an active producer reuses the texture ID without recreating it.
        val resized = host.registerOrResize(1920, 1080)
        assertNotNull(resized)
        assertEquals(42L, resized!!.textureId)
        assertEquals(1, createdHandles.size)
        assertEquals(1920, createdHandles[0].width)
        assertEquals(1080, createdHandles[0].height)

        // Surface cleanup hides activeSurface() and triggers the session teardown callback.
        createdHandles[0].triggerCleanup()
        assertEquals(1, cleanupNotifications)
        assertNull(host.activeSurface())

        // Surface re-availability restores activeSurface().
        createdHandles[0].triggerAvailable()
        assertSame(surface, host.activeSurface())

        // Unregister releases cleanly and is idempotent.
        host.unregister()
        host.unregister()
        assertFalse(host.isRegistered)
        assertNull(host.textureId)
        assertNull(host.activeSurface())
        assertEquals(1, createdHandles[0].releaseCount)
    }

    @Test
    fun registrationFailureAndTimeoutFallBackHonestlyToEngineFrameStream() {
        val noFactory = FilmicAndroidPreviewTexture(factory = null)
        assertNull(noFactory.registerOrResize(1280, 960))
        assertFalse(noFactory.isRegistered)

        val throwingFactory = FilmicAndroidPreviewTexture(
            factory = { error("SurfaceProducer unavailable") },
            runOnMainThreadSync = { action ->
                action()
                true
            },
        )
        assertNull(throwingFactory.registerOrResize(1280, 960))
        assertFalse(throwingFactory.isRegistered)

        val nullSurfaceHandle = FakePreviewTextureHandle(textureId = 7L, surface = null)
        val nullSurfaceHost = FilmicAndroidPreviewTexture(
            factory = { nullSurfaceHandle },
            runOnMainThreadSync = { action ->
                action()
                true
            },
        )
        assertNull(nullSurfaceHost.registerOrResize(1280, 960))
        assertFalse(nullSurfaceHost.isRegistered)
        assertEquals(1, nullSurfaceHandle.releaseCount)

        val timedOutHost = FilmicAndroidPreviewTexture(
            factory = { FakePreviewTextureHandle(textureId = 9L, surface = fakeSurface()) },
            runOnMainThreadSync = { false },
        )
        assertNull(timedOutHost.registerOrResize(1280, 960))
        assertFalse(timedOutHost.isRegistered)
    }

    @Test
    fun startLiveStreamPayloadMatchesRegisteredTextureHonesty() {
        val surface = fakeSurface()
        val withTexture = FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
            started = true,
            registered = RegisteredPreviewTexture(99L, surface, 1280, 960),
        )
        assertEquals(true, withTexture[CameraKey.STARTED])
        assertEquals(99L, withTexture[CameraKey.PREVIEW_TEXTURE_ID])
        assertEquals(PreviewRenderModeWire.FLUTTER_TEXTURE.wire, withTexture[CameraKey.PREVIEW_RENDER_MODE])

        val fallback = FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
            started = true,
            registered = null,
        )
        assertEquals(true, fallback[CameraKey.STARTED])
        assertNull(fallback[CameraKey.PREVIEW_TEXTURE_ID])
        assertEquals(PreviewRenderModeWire.ENGINE_FRAME_STREAM.wire, fallback[CameraKey.PREVIEW_RENDER_MODE])
    }

    @Test
    fun previewImageReaderRequestsGpuSampledAndCpuReadHardwareBufferFlagsOnApi29Plus() {
        assertNull(CameraSessionConfigurer.previewImageReaderUsageFlags(Build.VERSION_CODES.P))
        val qFlags = CameraSessionConfigurer.previewImageReaderUsageFlags(Build.VERSION_CODES.Q)
        assertNotNull(qFlags)
        assertEquals(
            HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE or HardwareBuffer.USAGE_CPU_READ_OFTEN,
            qFlags,
        )
    }

    @Test
    fun audioInputModeWireAndPreferredAudioSourceSelectUnprocessedOnApi24Plus() {
        assertEquals(AudioInputModeWire.STANDARD, AudioInputModeWire.fromWireOrDefault(null))
        assertEquals(AudioInputModeWire.STANDARD, AudioInputModeWire.fromWireOrDefault("standard"))
        assertEquals(AudioInputModeWire.UNPROCESSED, AudioInputModeWire.fromWireOrDefault("unprocessed"))
        assertEquals(
            MediaRecorder.AudioSource.CAMCORDER,
            VideoRecordingAudio.resolvePreferredAudioSource(unprocessedAudio = false, apiLevel = Build.VERSION_CODES.N),
        )
        assertEquals(
            MediaRecorder.AudioSource.CAMCORDER,
            VideoRecordingAudio.resolvePreferredAudioSource(unprocessedAudio = true, apiLevel = Build.VERSION_CODES.M),
        )
        assertEquals(
            MediaRecorder.AudioSource.UNPROCESSED,
            VideoRecordingAudio.resolvePreferredAudioSource(unprocessedAudio = true, apiLevel = Build.VERSION_CODES.N),
        )

        // Verify zero-alloc PCM-16 RMS/peak calculation and AtomicLong publish/read/reset.
        val halfScalePcm = ByteArray(8)
        for (i in 0 until 4) {
            val sample = if (i % 2 == 0) 16_384 else -16_384
            halfScalePcm[i * 2] = (sample and 0xFF).toByte()
            halfScalePcm[i * 2 + 1] = ((sample shr 8) and 0xFF).toByte()
        }
        val (rms, peak) = VideoRecordingAudio.computePcm16Amplitude(halfScalePcm, halfScalePcm.size)
        assertEquals(0.5f, rms, 1e-4f)
        assertEquals(0.5f, peak, 1e-4f)
        VideoRecordingAudio.publishLiveAmplitude(rms, peak)
        val (readRms, readPeak) = VideoRecordingAudio.latestLiveAmplitude()
        assertEquals(0.5, readRms, 1e-4)
        assertEquals(0.5, readPeak, 1e-4)
        VideoRecordingAudio.resetLiveAmplitude()
        val (zeroRms, zeroPeak) = VideoRecordingAudio.latestLiveAmplitude()
        assertEquals(0.0, zeroRms, 1e-6)
        assertEquals(0.0, zeroPeak, 1e-6)

        assertEquals(VideoStabilizationModeWire.OFF, VideoStabilizationModeWire.fromWireOrNull("off"))
        assertEquals(VideoStabilizationModeWire.OPTICAL, VideoStabilizationModeWire.fromWireOrNull("optical"))
        assertEquals(VideoStabilizationModeWire.ELECTRONIC, VideoStabilizationModeWire.fromWireOrNull("electronic"))
        assertNull(VideoStabilizationModeWire.fromWireOrNull(null))
    }

    @Test
    fun vulkanPreviewSinkBindRenderResizeAndTeardownEnforcesStrictDestroyBeforeReleaseOrder() {
        val events = mutableListOf<String>()
        val surface = fakeSurface()
        val hb = fakeHardwareBuffer()
        var nextHandle = 1001L
        val ops = FakeVulkanPreviewNativeOps(
            eventLog = events,
            nextInitHandle = { nextHandle++ },
        )
        val createdHandles = mutableListOf<FakePreviewTextureHandle>()
        lateinit var sink: FilmicVulkanPreviewSink
        val host = FilmicAndroidPreviewTexture(
            factory = {
                FakePreviewTextureHandle(
                    textureId = 55L + createdHandles.size,
                    surface = surface,
                    eventLog = events,
                ).also { createdHandles.add(it) }
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
            beforeSurfaceRelease = { sink.detach() },
            onSurfaceCleanedUp = { events.add("onSurfaceCleanedUp") },
        )
        sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.Q,
        )

        val binding = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertNotNull(binding.registeredTexture)
        assertEquals(55L, binding.registeredTexture!!.textureId)
        assertSame(surface, binding.registeredTexture.surface)
        // Camera2 MUST NOT attach SurfaceProducer.surface while Vulkan owns the swapchain.
        assertNull(binding.camera2PreviewSurface)
        assertTrue(sink.isVulkanGradedActive)
        assertEquals(1001L, sink.activeNativeHandle)
        assertEquals(1, ops.initSurfaces.size)
        assertTrue(sink.presentHardwareBufferSource { hb })
        assertEquals(listOf(false), ops.recordedRenders.map { it.thermalThrottled })
        sink.isThermalThrottled.set(true)
        assertTrue(sink.presentHardwareBufferSource { hb })
        assertEquals(listOf(false, true), ops.recordedRenders.map { it.thermalThrottled })
        sink.isThermalThrottled.set(false)
        assertEquals(listOf(1001L, 1001L), ops.renderedHandles)

        // Same-size prepare reuses the bound Vulkan context without recreating swapchain.
        val sameSize = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertEquals(55L, sameSize.registeredTexture!!.textureId)
        assertNull(sameSize.camera2PreviewSurface)
        assertEquals(1001L, sink.activeNativeHandle)
        assertEquals(1, ops.initSurfaces.size)

        // Resizing detaches the old Vulkan swapchain BEFORE SurfaceProducer.setSize, then re-binds.
        events.clear()
        val resized = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1920,
            height = 1080,
            previewTexture = host,
        )
        assertEquals(55L, resized.registeredTexture!!.textureId)
        assertNull(resized.camera2PreviewSurface)
        assertEquals(1002L, sink.activeNativeHandle)
        assertEquals(listOf("vkDestroy:1001", "surfaceSetSize:1920x1080", "vkInit:1002"), events)

        // onSurfaceCleanup destroys Vulkan handle strictly BEFORE notifying session cleanup.
        events.clear()
        createdHandles[0].triggerCleanup()
        assertFalse(sink.isVulkanGradedActive)
        assertNull(host.activeSurface())
        assertEquals(listOf("vkDestroy:1002", "onSurfaceCleanedUp"), events)

        // Re-available surface + re-bind + unregister destroys Vulkan strictly BEFORE surfaceRelease.
        createdHandles[0].triggerAvailable()
        assertTrue(sink.bind(RegisteredPreviewTexture(55L, surface, 1920, 1080)))
        assertEquals(1003L, sink.activeNativeHandle)
        events.clear()
        host.unregister()
        host.unregister()
        sink.detach()
        assertFalse(sink.isVulkanGradedActive)
        assertFalse(host.isRegistered)
        assertEquals(listOf("vkDestroy:1003", "surfaceRelease:55"), events)
        assertEquals(1, createdHandles[0].releaseCount)
    }

    @Test
    fun vulkanPreviewSinkFallsBackHonestlyBelowApi29AndNeverDoubleBinds() {
        val surface = fakeSurface()
        val ops = FakeVulkanPreviewNativeOps()
        var factoryCalls = 0
        val host = FilmicAndroidPreviewTexture(
            factory = {
                factoryCalls += 1
                FakePreviewTextureHandle(textureId = 10L, surface = surface)
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
        )
        val sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.P,
        )

        assertFalse(sink.isSupportedApiLevel)
        val binding = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertNull(binding.registeredTexture)
        assertNull(binding.camera2PreviewSurface)
        assertFalse(sink.isVulkanGradedActive)
        assertFalse(host.isRegistered)
        assertEquals(0, factoryCalls)
        assertTrue(ops.initSurfaces.isEmpty())

        val payload = FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
            started = true,
            registered = binding.registeredTexture,
        )
        assertNull(payload[CameraKey.PREVIEW_TEXTURE_ID])
        assertEquals(PreviewRenderModeWire.ENGINE_FRAME_STREAM.wire, payload[CameraKey.PREVIEW_RENDER_MODE])

        // Direct bind attempt on API 28 also fails cleanly without touching native ops.
        assertFalse(sink.bind(RegisteredPreviewTexture(10L, surface, 1280, 960)))
        assertFalse(sink.isVulkanGradedActive)
        assertTrue(ops.initSurfaces.isEmpty())
    }

    @Test
    fun vulkanPreviewSinkInitZeroUnregistersTextureAndFallsBackToEngineFrameStream() {
        val surface = fakeSurface()
        val ops = FakeVulkanPreviewNativeOps(nextInitHandle = { 0L })
        val created = mutableListOf<FakePreviewTextureHandle>()
        lateinit var sink: FilmicVulkanPreviewSink
        val host = FilmicAndroidPreviewTexture(
            factory = {
                FakePreviewTextureHandle(textureId = 71L, surface = surface).also { created.add(it) }
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
            beforeSurfaceRelease = { sink.detach() },
        )
        sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.Q,
        )

        val binding = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertEquals(1, ops.initSurfaces.size)
        assertNull(binding.registeredTexture)
        assertNull(binding.camera2PreviewSurface)
        assertFalse(sink.isVulkanGradedActive)
        assertFalse(host.isRegistered)
        assertNull(host.textureId)
        assertEquals(1, created.size)
        assertEquals(1, created[0].releaseCount)

        val payload = FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
            started = true,
            registered = binding.registeredTexture,
        )
        assertNull(payload[CameraKey.PREVIEW_TEXTURE_ID])
        assertEquals(PreviewRenderModeWire.ENGINE_FRAME_STREAM.wire, payload[CameraKey.PREVIEW_RENDER_MODE])
    }

    @Test
    fun vulkanPreviewSinkConsecutiveRenderFailuresTearDownAndFallBackToEngineFrameStream() {
        val events = mutableListOf<String>()
        val surface = fakeSurface()
        val hb = fakeHardwareBuffer()
        var allowRender = false
        val ops = FakeVulkanPreviewNativeOps(
            eventLog = events,
            nextInitHandle = { 77L },
            renderResult = { _, _ -> allowRender },
        )
        val created = mutableListOf<FakePreviewTextureHandle>()
        lateinit var host: FilmicAndroidPreviewTexture
        lateinit var sink: FilmicVulkanPreviewSink
        host = FilmicAndroidPreviewTexture(
            factory = {
                FakePreviewTextureHandle(
                    textureId = 88L + created.size,
                    surface = surface,
                    eventLog = events,
                ).also { created.add(it) }
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
            beforeSurfaceRelease = { sink.detach() },
        )
        sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.Q,
            maxConsecutiveRenderFailures = 3,
            onFallbackToEngineStream = {
                events.add("fallbackToEngineStream")
                host.unregister()
            },
        )

        val binding = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertNotNull(binding.registeredTexture)
        assertNull(binding.camera2PreviewSurface)
        assertTrue(sink.isVulkanGradedActive)

        // Two failures followed by a success reset the failure counter without tearing down.
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertTrue(sink.isVulkanGradedActive)
        allowRender = true
        assertTrue(sink.presentHardwareBufferSource { hb })
        assertTrue(sink.isVulkanGradedActive)

        // Three consecutive failures destroy Vulkan handle strictly BEFORE fallback & surfaceRelease.
        events.clear()
        allowRender = false
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertTrue(sink.isVulkanGradedActive)
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertTrue(sink.isVulkanGradedActive)
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertFalse(sink.isVulkanGradedActive)
        assertFalse(host.isRegistered)
        assertEquals(1, created[0].releaseCount)
        assertEquals(
            listOf(
                "vkRender:77",
                "vkRender:77",
                "vkRender:77",
                "vkDestroy:77",
                "fallbackToEngineStream",
                "surfaceRelease:88",
            ),
            events,
        )

        // Subsequent renders are cleanly ignored without touching native ops.
        val renderCallsBefore = ops.renderedHandles.size
        assertFalse(sink.presentHardwareBufferSource { hb })
        assertEquals(renderCallsBefore, ops.renderedHandles.size)

        // Missing Image.hardwareBuffer also trips fallback cleanly at threshold.
        val rebound = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertNotNull(rebound.registeredTexture)
        assertTrue(sink.isVulkanGradedActive)
        events.clear()
        sink.recordUnavailableHardwareBuffer()
        sink.recordUnavailableHardwareBuffer()
        assertTrue(sink.isVulkanGradedActive)
        sink.recordUnavailableHardwareBuffer()
        assertFalse(sink.isVulkanGradedActive)
        assertFalse(host.isRegistered)
        assertEquals(
            listOf("vkDestroy:77", "fallbackToEngineStream", "surfaceRelease:89"),
            events,
        )
    }

    @Test
    fun previewFramePumpThrottlesCpuScopeReadbackWhenVulkanTextureIsActive() {
        assertTrue(
            "Texture scope readback interval (${FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS}ms) " +
                "must target ~10-12 Hz (80..100 ms)",
            FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS in 80L..100L,
        )
        assertTrue(
            FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS >
                FilmicPreviewFramePump.MIN_RECORDING_PREVIEW_CONVERT_INTERVAL_MS,
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = true,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = true,
                isVulkanTextureActive = true,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_PREVIEW_CONVERT_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = false,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_RECORDING_PREVIEW_CONVERT_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = true,
                isVulkanTextureActive = false,
            ),
        )

        val pump = FilmicPreviewFramePump(isDebuggable = false, videoRecordingSession = null)
        pump.stagePreviewSnapshotForTest(width = 480, height = 640, cropFactor = 1.0, cameraId = "0")
        val textureMap = pump.pollFrameMap(
            active = null,
            previewRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            previewTextureId = 77L,
        )
        assertNotNull(textureMap)
        assertEquals(PreviewRenderModeWire.FLUTTER_TEXTURE.wire, textureMap!![CameraKey.PREVIEW_RENDER_MODE])
        assertEquals(77L, textureMap[CameraKey.PREVIEW_TEXTURE_ID])

        pump.stagePreviewSnapshotForTest(width = 480, height = 640, cropFactor = 1.0, cameraId = "0")
        val fallbackMap = pump.pollFrameMap(
            active = null,
            previewRenderMode = PreviewRenderModeWire.ENGINE_FRAME_STREAM,
            previewTextureId = null,
        )
        assertNotNull(fallbackMap)
        assertEquals(PreviewRenderModeWire.ENGINE_FRAME_STREAM.wire, fallbackMap!![CameraKey.PREVIEW_RENDER_MODE])
        assertNull(fallbackMap[CameraKey.PREVIEW_TEXTURE_ID])
    }

    @Test
    fun vulkanPreviewSinkAndFramePumpForwardSensorOrientationMirrorAndCropFactor() {
        val surface = fakeSurface()
        val hb = fakeHardwareBuffer()
        val ops = FakeVulkanPreviewNativeOps(nextInitHandle = { 404L })
        val host = FilmicAndroidPreviewTexture(
            factory = { FakePreviewTextureHandle(textureId = 19L, surface = surface) },
            runOnMainThreadSync = { action ->
                action()
                true
            },
        )
        val sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.Q,
        )
        val pump = FilmicPreviewFramePump(
            isDebuggable = false,
            videoRecordingSession = null,
            vulkanPreviewSink = sink,
        )

        // Inactive sink does not dispatch.
        assertFalse(
            pump.dispatchVulkanPreviewFrame(
                sensorOrientationDegrees = 90,
                mirrorHorizontal = true,
                cropFactor = 2.0,
            ) { hb },
        )
        assertTrue(ops.recordedRenders.isEmpty())

        val binding = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 720,
            height = 960,
            previewTexture = host,
        )
        assertNotNull(binding.registeredTexture)
        assertNull(binding.camera2PreviewSurface)

        // Direct sink presentation forwards exact orientation, mirror, and crop factor.
        assertTrue(
            sink.presentHardwareBufferSource(
                sensorOrientationDegrees = 90,
                mirrorHorizontal = true,
                cropFactor = 2.0,
            ) { hb },
        )
        assertEquals(
            RecordedVulkanRender(
                handle = 404L,
                sensorOrientationDegrees = 90,
                mirrorHorizontal = true,
                cropFactor = 2.0,
            ),
            ops.recordedRenders.last(),
        )

        // FilmicPreviewFramePump forwards exact transform into FilmicVulkanPreviewSink -> native ops.
        assertTrue(
            pump.dispatchVulkanPreviewFrame(
                sensorOrientationDegrees = 270,
                mirrorHorizontal = false,
                cropFactor = 1.5,
            ) { hb },
        )
        assertEquals(
            RecordedVulkanRender(
                handle = 404L,
                sensorOrientationDegrees = 270,
                mirrorHorizontal = false,
                cropFactor = 1.5,
            ),
            ops.recordedRenders.last(),
        )
        assertEquals(2, ops.recordedRenders.size)
    }

    @Test
    fun physicalCameraSwitchNeverExposesSurfaceProducerToCamera2AndRePreparesVulkan() {
        val surface = fakeSurface()
        var nextHandle = 500L
        val ops = FakeVulkanPreviewNativeOps(nextInitHandle = { nextHandle++ })
        val created = mutableListOf<FakePreviewTextureHandle>()
        lateinit var sink: FilmicVulkanPreviewSink
        val host = FilmicAndroidPreviewTexture(
            factory = {
                FakePreviewTextureHandle(
                    textureId = 120L + created.size,
                    surface = surface,
                ).also { created.add(it) }
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
            beforeSurfaceRelease = { sink.detach() },
        )
        sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.Q,
        )

        // 1. Engine-stream mode (unregistered texture, inactive Vulkan): keeps texture unregistered
        //    and returns camera2PreviewSurface = null.
        val engineModeBinding = FilmicHardwareCameraPlugin.resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = 1280,
            previewTargetHeight = 960,
            previewTexture = host,
            vulkanPreviewSink = sink,
        )
        assertNull(engineModeBinding.registeredTexture)
        assertNull(engineModeBinding.camera2PreviewSurface)
        assertFalse(host.isRegistered)
        assertFalse(sink.isVulkanGradedActive)
        assertTrue(ops.initSurfaces.isEmpty())

        // 2. Active Vulkan-graded FlutterTexture mode: preserves Vulkan handle without recreating
        //    swapchain and keeps camera2PreviewSurface = null.
        val initial = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 1280,
            height = 960,
            previewTexture = host,
        )
        assertNotNull(initial.registeredTexture)
        assertEquals(500L, sink.activeNativeHandle)
        val activeSwitch = FilmicHardwareCameraPlugin.resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = 1280,
            previewTargetHeight = 960,
            previewTexture = host,
            vulkanPreviewSink = sink,
        )
        assertNotNull(activeSwitch.registeredTexture)
        assertEquals(120L, activeSwitch.registeredTexture!!.textureId)
        assertNull(activeSwitch.camera2PreviewSurface)
        assertEquals(500L, sink.activeNativeHandle)
        assertEquals(1, ops.initSurfaces.size)

        // 3. Registered texture with detached Vulkan sink (the exact regression case where
        //    androidPreviewTexture.activeSurface() previously leaked to Camera2): re-prepares
        //    Vulkan cleanly and STILL keeps camera2PreviewSurface = null.
        sink.detach()
        assertFalse(sink.isVulkanGradedActive)
        assertNotNull(host.activeSurface())
        val rebindSwitch = FilmicHardwareCameraPlugin.resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = 1280,
            previewTargetHeight = 960,
            previewTexture = host,
            vulkanPreviewSink = sink,
        )
        assertNotNull(rebindSwitch.registeredTexture)
        assertNull(rebindSwitch.camera2PreviewSurface)
        assertTrue(sink.isVulkanGradedActive)
        assertEquals(501L, sink.activeNativeHandle)

        // 4. Registered texture with detached Vulkan sink when Vulkan init fails: unregisters
        //    texture cleanly (never leaking ungraded Camera2 frames onto SurfaceProducer.surface)
        //    and returns camera2PreviewSurface = null.
        sink.detach()
        ops.nextInitHandle = { 0L }
        assertNotNull(host.activeSurface())
        val fallbackSwitch = FilmicHardwareCameraPlugin.resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = 1280,
            previewTargetHeight = 960,
            previewTexture = host,
            vulkanPreviewSink = sink,
        )
        assertNull(fallbackSwitch.registeredTexture)
        assertNull(fallbackSwitch.camera2PreviewSurface)
        assertFalse(sink.isVulkanGradedActive)
        assertFalse(host.isRegistered)
        assertNull(host.activeSurface())
        assertEquals(1, created[0].releaseCount)
    }

    @Test
    fun uprightTextureDimensionsAndLensSelfieSwitchesMaintainVulkanTextureContinuity() {
        // Portrait phone sensor (90 deg / 270 deg) -> portrait 3:4 upright texture.
        assertEquals(
            720 to 960,
            HardwareCameraPluginRules.computeUprightTextureDimensions(
                negativeWidth = 4032,
                negativeHeight = 3024,
                sensorOrientationDegrees = 90,
                previewWidth = 720,
                previewHeight = 960,
            ),
        )
        assertEquals(
            720 to 960,
            HardwareCameraPluginRules.computeUprightTextureDimensions(
                negativeWidth = 4032,
                negativeHeight = 3024,
                sensorOrientationDegrees = 270,
                previewWidth = 960,
                previewHeight = 720,
            ),
        )
        // Landscape unfolded/tablet sensor (0 deg / 180 deg) -> landscape 4:3 upright texture.
        assertEquals(
            960 to 720,
            HardwareCameraPluginRules.computeUprightTextureDimensions(
                negativeWidth = 4032,
                negativeHeight = 3024,
                sensorOrientationDegrees = 0,
                previewWidth = 720,
                previewHeight = 960,
            ),
        )
        assertEquals(
            960 to 720,
            HardwareCameraPluginRules.computeUprightTextureDimensions(
                negativeWidth = 4032,
                negativeHeight = 3024,
                sensorOrientationDegrees = 180,
                previewWidth = 960,
                previewHeight = 720,
            ),
        )

        // Multi-lens (16mm -> 24mm -> 104mm) + Selfie flip preserves textureId while resizing cleanly.
        val events = mutableListOf<String>()
        val surface = fakeSurface()
        var nextHandle = 900L
        val ops = FakeVulkanPreviewNativeOps(eventLog = events, nextInitHandle = { nextHandle++ })
        val created = mutableListOf<FakePreviewTextureHandle>()
        var restoreCallbacks = 0
        lateinit var sink: FilmicVulkanPreviewSink
        val host = FilmicAndroidPreviewTexture(
            factory = {
                FakePreviewTextureHandle(
                    textureId = 314L + created.size,
                    surface = surface,
                    eventLog = events,
                ).also { created.add(it) }
            },
            runOnMainThreadSync = { action ->
                action()
                true
            },
            beforeSurfaceRelease = { sink.detach() },
            onSurfaceRestored = { restoreCallbacks += 1 },
        )
        sink = FilmicVulkanPreviewSink(nativeOps = ops, apiLevel = Build.VERSION_CODES.Q)

        // 24mm rear camera (4:3, 90 deg -> 720x960).
        val initial = sink.preparePreviewTexture(
            requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            width = 720,
            height = 960,
            previewTexture = host,
        )
        assertEquals(314L, initial.registeredTexture!!.textureId)
        assertEquals(900L, sink.activeNativeHandle)

        // 16mm ultrawide & 104mm tele (same 720x960): reuses same textureId & Vulkan swapchain handle.
        val teleSwitch = FilmicHardwareCameraPlugin.resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = 720,
            previewTargetHeight = 960,
            previewTexture = host,
            vulkanPreviewSink = sink,
        )
        assertEquals(314L, teleSwitch.registeredTexture!!.textureId)
        assertNull(teleSwitch.camera2PreviewSurface)
        assertEquals(900L, sink.activeNativeHandle)

        // Unfolded selfie camera (4:3, 0 deg -> 960x720): keeps same textureId, destroys old Vulkan
        // swapchain strictly before SurfaceProducer.setSize, then re-initializes Vulkan at 960x720.
        events.clear()
        val selfieSwitch = FilmicHardwareCameraPlugin.resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = 960,
            previewTargetHeight = 720,
            previewTexture = host,
            vulkanPreviewSink = sink,
        )
        assertEquals(314L, selfieSwitch.registeredTexture!!.textureId)
        assertNull(selfieSwitch.camera2PreviewSurface)
        assertEquals(901L, sink.activeNativeHandle)
        assertEquals(1, created.size)
        assertEquals(listOf("vkDestroy:900", "surfaceSetSize:960x720", "vkInit:901"), events)

        // Activity background/resume surface cleanup + availability fires onSurfaceRestored once.
        created[0].triggerCleanup()
        assertFalse(sink.isVulkanGradedActive)
        created[0].triggerAvailable()
        assertEquals(1, restoreCallbacks)

        // Self-heal coordinator preserves FLUTTER_TEXTURE across facing updates without downgrading.
        val selfHeal = CameraStreamSelfHealCoordinator("TestRenderMode")
        val stubSize = allocateStub(android.util.Size::class.java)
        selfHeal.markStreamDesired(stubSize, LensFacingWire.BACK, PreviewRenderModeWire.FLUTTER_TEXTURE)
        assertEquals(PreviewRenderModeWire.FLUTTER_TEXTURE, selfHeal.lastRequestedRenderMode)
        // HLG10 mid-recording camera flip passes null renderMode and must preserve FLUTTER_TEXTURE.
        selfHeal.markStreamDesired(stubSize, LensFacingWire.FRONT)
        assertEquals(PreviewRenderModeWire.FLUTTER_TEXTURE, selfHeal.lastRequestedRenderMode)
    }

    @Test
    fun previewFramePumpHonorsPreferFullRateOverrideDuringActiveVulkanTexture() {
        assertEquals("preferFullRate", CameraArg.PREFER_FULL_RATE)

        // Resting Vulkan FlutterTexture keeps ~11 Hz scope readback throttle.
        assertEquals(
            FilmicPreviewFramePump.MIN_TEXTURE_SCOPE_READBACK_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = true,
                preferFullRate = false,
            ),
        )
        // Overlay / compare / loupe mode (preferFullRate = true) immediately restores full-rate 8 ms cadence.
        assertEquals(
            FilmicPreviewFramePump.MIN_PREVIEW_CONVERT_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = false,
                isVulkanTextureActive = true,
                preferFullRate = true,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_PREVIEW_CONVERT_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = true,
                isVulkanTextureActive = true,
                preferFullRate = true,
            ),
        )
        assertEquals(
            FilmicPreviewFramePump.MIN_PREVIEW_CONVERT_INTERVAL_MS,
            FilmicPreviewFramePump.resolvePreviewConvertIntervalMs(
                isRecordingStaged = true,
                isVulkanTextureActive = false,
                preferFullRate = true,
            ),
        )

        val pump = FilmicPreviewFramePump(isDebuggable = false, videoRecordingSession = null)
        assertFalse(pump.isPreferFullRateActive)

        pump.pollFrameMap(
            active = null,
            previewRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            previewTextureId = 77L,
            preferFullRate = true,
        )
        assertTrue(pump.isPreferFullRateActive)

        pump.pollFrameMap(
            active = null,
            previewRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            previewTextureId = 77L,
            preferFullRate = false,
        )
        assertFalse(pump.isPreferFullRateActive)

        pump.pollFrameMap(
            active = null,
            previewRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
            previewTextureId = 77L,
            preferFullRate = true,
        )
        assertTrue(pump.isPreferFullRateActive)
        pump.reset()
        assertFalse(pump.isPreferFullRateActive)
    }

    @Test
    fun registerOrResizeMarshalsSurfaceSetSizeOnMainThreadWithoutHoldingLock() {
        val mainThreadName = "filmic-test-main-looper"
        val mainExecutor = Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, mainThreadName)
        }
        try {
            val surface = fakeSurface()
            val setSizeThreads = mutableListOf<String>()
            val mainDispatchCount = AtomicInteger(0)
            val reentrantTidOnResize = AtomicReference<Long?>(null)
            lateinit var host: FilmicAndroidPreviewTexture
            var createdHandle: PreviewTextureSurfaceHandle? = null

            host = FilmicAndroidPreviewTexture(
                factory = {
                    object : PreviewTextureSurfaceHandle {
                        override val textureId: Long = 61L
                        override val surface: Surface = surface
                        override fun setSize(width: Int, height: Int) {
                            setSizeThreads.add(Thread.currentThread().name)
                            // Acquires host's lock from the main thread: deadlocks if caller held lock.
                            reentrantTidOnResize.set(host.textureId)
                        }
                        override fun setLifecycleCallbacks(onCleanup: () -> Unit, onAvailable: () -> Unit) {}
                        override fun release() {}
                    }.also { createdHandle = it }
                },
                runOnMainThreadSync = { action ->
                    mainDispatchCount.incrementAndGet()
                    val future = mainExecutor.submit(action)
                    try {
                        future.get(2L, TimeUnit.SECONDS)
                        true
                    } catch (_: Throwable) {
                        false
                    }
                },
            )

            val initial = host.registerOrResize(1280, 960)
            assertNotNull(initial)
            assertEquals(61L, initial!!.textureId)
            assertEquals(1, mainDispatchCount.get())
            assertEquals(listOf(mainThreadName), setSizeThreads)

            val resized = host.registerOrResize(1920, 1080)
            assertNotNull(resized)
            assertNotNull(createdHandle)
            assertEquals(61L, resized!!.textureId)
            assertEquals(1920, resized.width)
            assertEquals(1080, resized.height)
            assertEquals(2, mainDispatchCount.get())
            assertEquals(listOf(mainThreadName, mainThreadName), setSizeThreads)
            assertEquals(61L, reentrantTidOnResize.get())

            // Same-size call does not re-dispatch setSize to main thread.
            val sameSize = host.registerOrResize(1920, 1080)
            assertNotNull(sameSize)
            assertEquals(2, mainDispatchCount.get())
        } finally {
            mainExecutor.shutdownNow()
        }
    }

    @Test
    fun asyncPresentCoalescesIntermediateFramesAndKeepsIsActiveLockFree() {
        val firstRenderEntered = java.util.concurrent.CountDownLatch(1)
        val releaseFirstRender = java.util.concurrent.CountDownLatch(1)
        val secondRenderDone = java.util.concurrent.CountDownLatch(1)
        val thirdRenderDone = java.util.concurrent.CountDownLatch(1)
        val renderIndex = AtomicInteger(0)
        val ops = FakeVulkanPreviewNativeOps(
            renderResult = { _, _ ->
                when (renderIndex.incrementAndGet()) {
                    1 -> {
                        firstRenderEntered.countDown()
                        releaseFirstRender.await(2L, TimeUnit.SECONDS)
                    }
                    2 -> secondRenderDone.countDown()
                    3 -> thirdRenderDone.countDown()
                }
                true
            },
        )
        val sink = FilmicVulkanPreviewSink(
            nativeOps = ops,
            apiLevel = Build.VERSION_CODES.Q,
            asyncPresent = true,
        )
        val leaseCloses = Array(4) { AtomicInteger(0) }
        fun lease(idx: Int) = AutoCloseable { leaseCloses[idx].incrementAndGet() }
        try {
            val registered = RegisteredPreviewTexture(77L, fakeSurface(), 1080, 1440)
            assertTrue(sink.bind(registered))

            // Submit frame 0 (slot 0, blocks on worker thread), then frames 1 & 2 rapidly on cameraThread.
            assertTrue(sink.presentHardwareBufferSource(cropFactor = 1.0, frameLease = lease(0)) { fakeHardwareBuffer() })
            assertTrue(firstRenderEntered.await(2L, TimeUnit.SECONDS))
            assertEquals(0, leaseCloses[0].get())

            // While render #1 holds sink.lock, isVulkanGradedActive must remain lock-free (< 50 ms).
            val checkExecutor = Executors.newSingleThreadExecutor()
            try {
                val activeWhileBlocked = checkExecutor.submit<Boolean> {
                    sink.isVulkanGradedActive
                }.get(200L, TimeUnit.MILLISECONDS)
                assertTrue(activeWhileBlocked)
            } finally {
                checkExecutor.shutdownNow()
            }

            assertTrue(sink.presentHardwareBufferSource(cropFactor = 2.0, frameLease = lease(1)) { fakeHardwareBuffer() })
            assertTrue(sink.presentHardwareBufferSource(cropFactor = 3.0, frameLease = lease(2)) { fakeHardwareBuffer() })
            // Superseded pending frame 1 is closed immediately; in-flight frame 0 & queued frame 2 stay retained.
            assertEquals(1, leaseCloses[1].get())
            assertEquals(0, leaseCloses[0].get())
            assertEquals(0, leaseCloses[2].get())

            releaseFirstRender.countDown()
            assertTrue(secondRenderDone.await(2L, TimeUnit.SECONDS))
            Thread.sleep(20L)
            // Frames 0 (slot 0) and 2 (slot 1) remain pinned across the 2-slot GPU in-flight window.
            assertEquals(0, leaseCloses[0].get())
            assertEquals(0, leaseCloses[2].get())

            // Submitting frame 3 reuses slot 0 after fence wait, releasing frame 0 while retaining 2 & 3.
            assertTrue(sink.presentHardwareBufferSource(cropFactor = 4.0, frameLease = lease(3)) { fakeHardwareBuffer() })
            assertTrue(thirdRenderDone.await(2L, TimeUnit.SECONDS))
            Thread.sleep(20L)
            assertEquals(1, leaseCloses[0].get())
            assertEquals(0, leaseCloses[2].get())
            assertEquals(0, leaseCloses[3].get())

            // flushRetainedFrames() synchronizes GPU idle and closes all remaining in-flight leases.
            sink.flushRetainedFrames()
            assertEquals(listOf(1001L), ops.flushedHandles)
            assertEquals(1, leaseCloses[2].get())
            assertEquals(1, leaseCloses[3].get())

            assertEquals(3, ops.recordedRenders.size)
            assertEquals(1.0, ops.recordedRenders[0].cropFactor, 1e-6)
            assertEquals(3.0, ops.recordedRenders[1].cropFactor, 1e-6)
            assertEquals(4.0, ops.recordedRenders[2].cropFactor, 1e-6)
        } finally {
            sink.close()
        }
    }
}
