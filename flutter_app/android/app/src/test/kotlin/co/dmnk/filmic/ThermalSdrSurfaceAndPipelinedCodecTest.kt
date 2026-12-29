package co.dmnk.filmic

import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.os.PowerManager
import android.view.Surface
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files
import java.util.Collections
import java.util.concurrent.CancellationException
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

class ThermalSdrSurfaceAndPipelinedCodecTest {
    private companion object {
        const val API_28 = Build.VERSION_CODES.P
        const val API_29 = Build.VERSION_CODES.Q
        const val API_34 = Build.VERSION_CODES.UPSIDE_DOWN_CAKE
        const val UNKNOWN_NEGATIVE_THERMAL = -1
        const val FUTURE_EXTREME_THERMAL = 99
        const val FHD_W = 1920
        const val FHD_H = 1080
        const val FPS_24 = 24
        const val FPS_30 = 30
        const val FPS_60 = 60
        const val SENSOR_ROT_90 = 90
        const val DEVICE_PORTRAIT_0 = 0
        const val FRAME_60FPS_STEP_NS = 16_666_667L
        const val FRAME_30FPS_US = 33_333L
        const val PIPELINE_FRAME_COUNT = 24
        const val LATCH_TIMEOUT_MS = 3_000L
        const val THREAD_SETTLE_TIMEOUT_MS = 1_500L
    }

    private class FakeThermalSource(
        var initialStatus: Int? = PowerManager.THERMAL_STATUS_NONE,
    ) : ThermalStatusSource {
        var listener: ((Int) -> Unit)? = null
        val registerCount = AtomicInteger(0)
        val closeCount = AtomicInteger(0)

        override fun currentStatusOrNull(): Int? = initialStatus

        override fun register(onStatusChanged: (Int) -> Unit): AutoCloseable {
            registerCount.incrementAndGet()
            listener = onStatusChanged
            return AutoCloseable {
                closeCount.incrementAndGet()
                listener = null
            }
        }

        fun emit(status: Int) {
            listener?.invoke(status)
        }
    }

    @Test
    fun thermalStatusMappingCoversAllPowerManagerLevelsAndThrottleThreshold() {
        assertEquals(ThermalPressureWire.NOMINAL, FilmicThermalPressureMonitor.mapThermalStatus(UNKNOWN_NEGATIVE_THERMAL))
        assertEquals(ThermalPressureWire.NOMINAL, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_NONE))
        assertEquals(ThermalPressureWire.FAIR, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_LIGHT))
        assertEquals(ThermalPressureWire.FAIR, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_MODERATE))
        assertEquals(ThermalPressureWire.SERIOUS, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_SEVERE))
        assertEquals(ThermalPressureWire.CRITICAL, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_CRITICAL))
        assertEquals(ThermalPressureWire.CRITICAL, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_EMERGENCY))
        assertEquals(ThermalPressureWire.CRITICAL, FilmicThermalPressureMonitor.mapThermalStatus(PowerManager.THERMAL_STATUS_SHUTDOWN))
        assertEquals(ThermalPressureWire.CRITICAL, FilmicThermalPressureMonitor.mapThermalStatus(FUTURE_EXTREME_THERMAL))

        assertFalse(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_NONE))
        assertFalse(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_LIGHT))
        assertFalse(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_MODERATE))
        assertTrue(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_SEVERE))
        assertTrue(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_CRITICAL))
        assertTrue(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_EMERGENCY))
        assertTrue(FilmicThermalPressureMonitor.isStatusThrottled(PowerManager.THERMAL_STATUS_SHUTDOWN))
    }

    @Test
    fun thermalMonitorDispatchesOnMainThreadDeduplicatesAndUnregistersOnDetach() {
        val source = FakeThermalSource(initialStatus = PowerManager.THERMAL_STATUS_NONE)
        val throttled = AtomicBoolean(false)
        val pendingMainTasks = ArrayDeque<Runnable>()
        val emitted = mutableListOf<Pair<String, Map<String, Any>>>()
        val monitor = FilmicThermalPressureMonitor(
            source = source,
            sdkInt = API_29,
            isThermalThrottled = throttled,
            postOnUiThread = { task -> pendingMainTasks.addLast(task) },
            emitControlMethod = { method, payload -> emitted.add(method to payload) },
        )

        monitor.attach()
        monitor.attach() // idempotent
        assertEquals(1, source.registerCount.get())
        assertFalse(throttled.get())
        assertTrue(pendingMainTasks.isEmpty())

        source.emit(PowerManager.THERMAL_STATUS_LIGHT)
        source.emit(PowerManager.THERMAL_STATUS_MODERATE) // also "fair" -> deduplicated
        assertFalse(throttled.get())
        assertEquals(1, pendingMainTasks.size)
        pendingMainTasks.removeFirst().run()
        assertEquals(CameraMethod.ON_THERMAL_PRESSURE_CHANGED, emitted.last().first)
        assertEquals("fair", emitted.last().second[CameraKey.THERMAL_STATE])
        assertEquals("fair", emitted.last().second[CameraKey.SYSTEM_PRESSURE_LEVEL])
        assertEquals(emptyList<String>(), emitted.last().second[CameraKey.SYSTEM_PRESSURE_FACTORS])

        source.emit(PowerManager.THERMAL_STATUS_SEVERE)
        assertTrue(throttled.get())
        pendingMainTasks.removeFirst().run()
        assertEquals("serious", emitted.last().second[CameraKey.THERMAL_STATE])
        assertEquals(
            listOf(ThermalPressureWire.FACTOR_SYSTEM_TEMPERATURE),
            emitted.last().second[CameraKey.SYSTEM_PRESSURE_FACTORS],
        )

        source.emit(PowerManager.THERMAL_STATUS_EMERGENCY)
        assertTrue(throttled.get())
        pendingMainTasks.removeFirst().run()
        assertEquals("critical", emitted.last().second[CameraKey.THERMAL_STATE])

        // Queue a callback, then detach before main-thread runnable runs -> suppressed cleanly.
        source.emit(PowerManager.THERMAL_STATUS_NONE)
        assertFalse(throttled.get())
        assertEquals(1, pendingMainTasks.size)

        source.emit(PowerManager.THERMAL_STATUS_SHUTDOWN)
        assertTrue(throttled.get())
        monitor.detach()
        monitor.detach() // idempotent
        assertEquals(1, source.closeCount.get())
        assertFalse(throttled.get())

        val emittedBeforeDrain = emitted.size
        while (pendingMainTasks.isNotEmpty()) {
            pendingMainTasks.removeFirst().run()
        }
        assertEquals(emittedBeforeDrain, emitted.size)
        assertNull(source.listener)

        // Pre-API 29 never registers a listener.
        val legacySource = FakeThermalSource()
        val legacyMonitor = FilmicThermalPressureMonitor(
            source = legacySource,
            sdkInt = API_28,
            postOnUiThread = { it.run() },
            emitControlMethod = { _, _ -> },
        )
        legacyMonitor.attach()
        assertEquals(0, legacySource.registerCount.get())
    }

    @Test
    fun vulkanPreviewSinkPacesFramesAndClosesSkippedLeasesWhenThermalThrottled() {
        val throttled = AtomicBoolean(true)
        val clockNs = AtomicLong(1_000_000_000L)
        val acquireCalls = AtomicInteger(0)
        val skippedLeasesClosed = AtomicInteger(0)
        val fakeOps = object : VulkanPreviewNativeOps {
            override fun initVulkanPreviewSurface(surface: Surface): Long = 77L
            override fun renderVulkanPreviewHardwareBuffer(
                handle: Long,
                buffer: android.hardware.HardwareBuffer,
                sensorOrientationDegrees: Int,
                mirrorHorizontal: Boolean,
                cropFactor: Double,
            ): Boolean = true
            override fun destroyVulkanPreviewSurface(handle: Long) = Unit
        }
        val sink = FilmicVulkanPreviewSink(
            nativeOps = fakeOps,
            apiLevel = API_29,
            isThermalThrottled = throttled,
            nowElapsedNanos = clockNs::get,
        )
        val surface = Surface(android.graphics.SurfaceTexture(0))
        assertTrue(sink.bind(RegisteredPreviewTexture(1L, surface, FHD_W, FHD_H)))
        assertSame(throttled, sink.isThermalThrottled)

        // Frame 0 accepted (acquireHardwareBuffer runs; returning null is fine for 1st frame < threshold 3).
        sink.presentHardwareBufferSource(frameLease = AutoCloseable { skippedLeasesClosed.incrementAndGet() }) {
            acquireCalls.incrementAndGet()
            null
        }
        assertEquals(1, acquireCalls.get())

        // Frame 1 only 16.6 ms later while throttled -> cleanly skipped & lease closed without GPU acquire!
        clockNs.addAndGet(FRAME_60FPS_STEP_NS)
        val skipped = sink.presentHardwareBufferSource(
            frameLease = AutoCloseable { skippedLeasesClosed.incrementAndGet() },
        ) {
            acquireCalls.incrementAndGet()
            null
        }
        assertTrue(skipped)
        assertEquals(1, acquireCalls.get())
        assertEquals(1, skippedLeasesClosed.get())
        assertTrue(sink.isVulkanGradedActive)

        // Frame 2 past 41.6 ms interval -> accepted again!
        clockNs.addAndGet(FilmicVulkanPreviewSink.THERMAL_THROTTLE_MIN_FRAME_INTERVAL_NS)
        sink.presentHardwareBufferSource {
            acquireCalls.incrementAndGet()
            null
        }
        assertEquals(2, acquireCalls.get())
        sink.close()
    }

    @Test
    fun sdrSurfaceFormatAndPlanEnforceBt709SdrLimitedRangeAndRecorded10BitFalse() {
        assertTrue(Hlg10SurfaceRecording.canUseSdrSurface(API_34, record10BitLog = false, surfaceEncoderMime = MediaFormat.MIMETYPE_VIDEO_HEVC))
        assertTrue(Hlg10SurfaceRecording.canUseSdrSurface(API_29, record10BitLog = false, surfaceEncoderMime = MediaFormat.MIMETYPE_VIDEO_AVC))
        assertFalse(Hlg10SurfaceRecording.canUseSdrSurface(API_34, record10BitLog = true, surfaceEncoderMime = MediaFormat.MIMETYPE_VIDEO_HEVC))
        assertFalse(Hlg10SurfaceRecording.canUseSdrSurface(API_34, record10BitLog = false, surfaceEncoderMime = null))

        for (targetFps in listOf(FPS_24, FPS_30, FPS_60)) {
            val hevcPlan = Hlg10SurfaceRecording.buildSdrSurfacePlan(
                availableSizes = listOf(EncodeSize(FHD_W, FHD_H)),
                requestedWidth = FHD_H,
                requestedHeight = FHD_W,
                fps = targetFps,
                sensorOrientationDegrees = SENSOR_ROT_90,
                facing = LensFacingWire.BACK,
                deviceOrientationDegrees = DEVICE_PORTRAIT_0,
                codecMime = MediaFormat.MIMETYPE_VIDEO_HEVC,
            )
            assertNotNull(hevcPlan)
            hevcPlan!!
            assertFalse(hevcPlan.is10BitLog)
            assertEquals(Hlg10SurfaceRecording.MODE_SURFACE_SDR, hevcPlan.telemetryMode)
            assertEquals(EncodeSize(FHD_W, FHD_H), hevcPlan.sensorSize)
            assertEquals(EncodeSize(FHD_H, FHD_W), hevcPlan.uprightSize)
            assertEquals(SENSOR_ROT_90, hevcPlan.muxerRotationDegrees)
            assertEquals(targetFps, hevcPlan.fps)

            val spec = Hlg10SurfaceRecording.buildSurfaceEncoderFormatSpec(hevcPlan)
            assertEquals(MediaFormat.MIMETYPE_VIDEO_HEVC, spec.mime)
            assertEquals(MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface, spec.colorFormat)
            assertEquals(MediaCodecInfo.CodecProfileLevel.HEVCProfileMain, spec.profile)
            assertEquals(MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR, spec.bitrateMode)
            assertEquals(MediaFormat.COLOR_STANDARD_BT709, spec.colorStandard)
            assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, spec.colorTransfer)
            assertEquals(MediaFormat.COLOR_RANGE_LIMITED, spec.colorRange)
            assertFalse(spec.recorded10BitLog)
            assertEquals(LogSourceWire.NONE.wire, spec.logSource)
            assertEquals("surface-sdr", spec.telemetryMode)
            assertEquals(targetFps, spec.fps)
        }

        val avcPlan = Hlg10SurfaceRecording.buildSdrSurfacePlan(
            availableSizes = listOf(EncodeSize(FHD_W, FHD_H)),
            requestedWidth = FHD_W,
            requestedHeight = FHD_H,
            fps = FPS_30,
            sensorOrientationDegrees = 0,
            facing = LensFacingWire.BACK,
            deviceOrientationDegrees = 0,
            codecMime = MediaFormat.MIMETYPE_VIDEO_AVC,
        )!!
        val avcSpec = Hlg10SurfaceRecording.buildSurfaceEncoderFormatSpec(avcPlan)
        assertEquals(MediaFormat.MIMETYPE_VIDEO_AVC, avcSpec.mime)
        assertEquals(MediaCodecInfo.CodecProfileLevel.AVCProfileHigh, avcSpec.profile)
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, avcSpec.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, avcSpec.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, avcSpec.colorRange)
        assertFalse(avcSpec.recorded10BitLog)
    }

    @Test
    fun sdrSurfaceSidecarTelemetryAndStopArtifactPreserve8BitSdrRecipeContract() {
        val customRecipe = """{"film_stock":"tungsten800T","grain_amount":0.32}"""
        assertEquals(customRecipe, Hlg10SurfaceRecording.resolveEffectiveRecipeJson(customRecipe))
        assertEquals("{}", Hlg10SurfaceRecording.resolveEffectiveRecipeJson(null))
        assertEquals("{}", Hlg10SurfaceRecording.resolveEffectiveRecipeJson("   "))

        val tempDir = Files.createTempDirectory("filmic_sdr_surface_test").toFile()
        try {
            val effectiveRecipe = Hlg10SurfaceRecording.resolveEffectiveRecipeJson(customRecipe)
            val (videoFile, xmpFile) = VideoEncoderConfigurator.createVideoArtifactFiles(
                directory = tempDir,
                timestamp = 1_700_000_000_000L,
                isTrue10BitLog = false,
                recipeJson = effectiveRecipe,
            )
            assertTrue(videoFile.name.endsWith("_sdr.mp4"))
            assertNotNull(xmpFile)
            assertTrue(xmpFile!!.name.endsWith("_sdr.xmp"))

            val defaultSidecar = VideoEncoderConfigurator.createVideoArtifactFiles(
                directory = tempDir,
                timestamp = 1_700_000_000_001L,
                isTrue10BitLog = false,
                recipeJson = Hlg10SurfaceRecording.resolveEffectiveRecipeJson(null),
            ).second
            assertNotNull("SDR surface must always create companion .xmp sidecar", defaultSidecar)

            val mockSurface = Surface(android.graphics.SurfaceTexture(1))
            val state = VideoRecordingSession.ActiveRecordingState(
                width = FHD_H,
                height = FHD_W,
                encodeWidth = FHD_W,
                encodeHeight = FHD_H,
                fps = FPS_30,
                orientationDegrees = DEVICE_PORTRAIT_0,
                record10BitLog = false,
                logSource = LogSourceWire.NONE.wire,
                recipeJson = effectiveRecipe,
                gradeParams = VideoArtifactBuilder.RecipeGradeParams(),
                videoFile = videoFile,
                xmpSidecarFile = xmpFile,
                videoCodec = null,
                inputSurface = mockSurface,
                muxer = null,
                audioRecord = null,
                startedElapsedMs = 0L,
            )
            state.encodedFrames.set(FPS_30)
            val summary = state.stats.summary(state, elapsedMs = 1_000L)
            assertTrue("Expected mode=surface-sdr in: $summary", summary.startsWith("mode=surface-sdr "))

            val clipMap = VideoChannelMaps.recordedClip(
                videoFilePath = videoFile.absolutePath,
                xmpSidecarPath = xmpFile.absolutePath,
                posterBmpBytes = ByteArray(0),
                size = EncodeSize(FHD_H, FHD_W),
                fps = FPS_30,
                durationMs = 1_000,
                droppedFrames = 0,
                is10BitLog = false,
                logSource = LogSourceWire.NONE.wire,
                mp4ColrBoxBytes = null,
                frameCount = FPS_30,
            )
            assertEquals(false, clipMap[CameraKey.IS_10_BIT_LOG])
            assertEquals(LogSourceWire.NONE.wire, clipMap[CameraKey.LOG_SOURCE])
            assertNull(clipMap[CameraKey.MP4_COLR_BOX_BYTES])
            assertEquals(xmpFile.absolutePath, clipMap[CameraKey.XMP_SIDECAR_PATH])
            assertEquals(FHD_H, clipMap[CameraKey.WIDTH])
            assertEquals(FHD_W, clipMap[CameraKey.HEIGHT])
            assertEquals(FPS_30, clipMap[CameraKey.FPS])
            assertEquals(FPS_30, clipMap[CameraKey.FRAME_COUNT])
            assertEquals(1_000, clipMap[CameraKey.DURATION_MS])
            assertEquals(0, clipMap[CameraKey.DROPPED_FRAMES])

            assertEquals(
                VideoRecordingNoiseProfile.SDR,
                ActiveCameraPreviewRequests.resolveRecordingNoiseProfile(false),
            )
            assertEquals(
                VideoRecordingNoiseProfile.LOG_10BIT,
                ActiveCameraPreviewRequests.resolveRecordingNoiseProfile(true),
            )
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun surfaceRecordingHelperFallsBackGracefullyOnUnavailableOrRejectedSurface() {
        var cpuCalls = 0
        var abortCalls = 0

        // 1. Happy path: surface succeeds -> zero CPU fallback, zero abort.
        val surfaceOk = HardwareCameraVideoAndLibraryHandler.startRecordingWithSurfaceFallback(
            tag = "TestTag",
            prepareSurface = { "prepared-sdr-surface" },
            attachAndActivateSurface = { token -> assertEquals("prepared-sdr-surface", token) },
            abortPreparedSurface = { abortCalls += 1 },
            startCpuFallback = {
                cpuCalls += 1
                true
            },
        )
        assertTrue(surfaceOk)
        assertEquals(0, cpuCalls)
        assertEquals(0, abortCalls)

        // 2. prepareSurface returns null -> falls back to CPU-staged recording.
        val nullPrepFallback = HardwareCameraVideoAndLibraryHandler.startRecordingWithSurfaceFallback<String>(
            tag = "TestTag",
            prepareSurface = { null },
            attachAndActivateSurface = { error("must not attach null surface") },
            abortPreparedSurface = { abortCalls += 1 },
            startCpuFallback = {
                cpuCalls += 1
                true
            },
        )
        assertTrue(nullPrepFallback)
        assertEquals(1, cpuCalls)
        assertEquals(0, abortCalls)

        // 3. prepareSurface throws codec/HAL error -> falls back cleanly to CPU-staged recording.
        val throwPrepFallback = HardwareCameraVideoAndLibraryHandler.startRecordingWithSurfaceFallback<String>(
            tag = "TestTag",
            prepareSurface = { throw IllegalStateException("quirky HAL surface alloc failure") },
            attachAndActivateSurface = { error("must not attach") },
            abortPreparedSurface = { abortCalls += 1 },
            startCpuFallback = {
                cpuCalls += 1
                true
            },
        )
        assertTrue(throwPrepFallback)
        assertEquals(2, cpuCalls)
        assertEquals(0, abortCalls)

        // 4. Camera2 session attach rejects surface -> aborts prepared surface AND runs CPU fallback.
        val attachFailFallback = HardwareCameraVideoAndLibraryHandler.startRecordingWithSurfaceFallback(
            tag = "TestTag",
            prepareSurface = { "prepared-sdr-surface" },
            attachAndActivateSurface = { throw CameraPluginException.SessionConfigureFailed("HAL stream rejected") },
            abortPreparedSurface = { abortCalls += 1 },
            startCpuFallback = {
                cpuCalls += 1
                true
            },
        )
        assertTrue(attachFailFallback)
        assertEquals(3, cpuCalls)
        assertEquals(1, abortCalls)

        // 5. Explicit InvalidArgument precondition is preserved, never swallowed.
        assertThrows(CameraPluginException.InvalidArgument::class.java) {
            HardwareCameraVideoAndLibraryHandler.startRecordingWithSurfaceFallback<String>(
                tag = "TestTag",
                prepareSurface = { throw CameraPluginException.InvalidArgument("unsupported 10-bit") },
                attachAndActivateSurface = {},
                abortPreparedSurface = {},
                startCpuFallback = { true },
            )
        }

        // 6. Closed session throws NotActive instead of running CPU fallback after surface rejection.
        val cpuCallsBeforeClosed = cpuCalls
        assertThrows(CameraPluginException.NotActive::class.java) {
            HardwareCameraVideoAndLibraryHandler.startRecordingWithSurfaceFallback<String>(
                tag = "TestTag",
                prepareSurface = { "prepared-sdr-surface" },
                attachAndActivateSurface = { throw CameraPluginException.SessionConfigureFailed("closed") },
                abortPreparedSurface = {},
                startCpuFallback = {
                    cpuCalls += 1
                    true
                },
                isSessionClosed = { true },
            )
        }
        assertEquals(cpuCallsBeforeClosed, cpuCalls)
    }

    @Test
    fun pipelinedCodecStagesPreserveStrictPtsOrderBoundInFlightToTwoAndReleaseAllSlots() {
        val consumedPts = CopyOnWriteArrayList<Long>()
        val drainedPts = CopyOnWriteArrayList<Long>()
        val releasedSlots = Collections.synchronizedSet(mutableSetOf<Int>())
        val trim = VideoClipDeveloper.VideoTrimRangeUs(startUs = 100_000L, endUs = null, playbackSpeed = 2.0)

        val summary = VideoClipCodecPipeline.runBoundedPipelinedStages<Pair<Int, Long>>(
            maxInFlight = VideoClipCodecPipeline.MAX_IN_FLIGHT_BUFFERS,
            produce = { emit, isAborted ->
                var prevPts = -1L
                for (i in 0 until PIPELINE_FRAME_COUNT) {
                    if (isAborted()) break
                    val rawUs = 100_000L + i * FRAME_30FPS_US
                    val ptsUs = VideoClipCodecPipeline.computeSafeRebasedPtsUs(rawUs, trim, prevPts)
                    prevPts = ptsUs
                    if (!emit(i to ptsUs)) break
                }
            },
            consume = { (slotIdx, ptsUs), index, _ ->
                assertEquals(slotIdx, index)
                Thread.sleep(2L) // Slow consumer forces producer to hit the 2-buffer cap.
                consumedPts.add(ptsUs)
                ptsUs
            },
            drainStep = { ptsUs ->
                Thread.sleep(1L)
                drainedPts.add(ptsUs)
            },
            releaseItem = { (slotIdx, _) ->
                assertTrue("Double release of slot $slotIdx", releasedSlots.add(slotIdx))
            },
        )

        assertEquals(PIPELINE_FRAME_COUNT, summary.processedCount)
        assertTrue(
            "Peak in-flight ${summary.peakInFlight} exceeded MAX_IN_FLIGHT_BUFFERS=2",
            summary.peakInFlight in 1..VideoClipCodecPipeline.MAX_IN_FLIGHT_BUFFERS,
        )
        assertEquals(PIPELINE_FRAME_COUNT, consumedPts.size)
        for (i in 1 until consumedPts.size) {
            assertTrue("Non-monotonic consumed PTS at $i", consumedPts[i] > consumedPts[i - 1])
        }
        assertTrue(drainedPts.isNotEmpty())
        for (i in 1 until drainedPts.size) {
            assertTrue("Non-monotonic drained PTS at $i", drainedPts[i] >= drainedPts[i - 1])
        }
        assertEquals(consumedPts.last(), drainedPts.last())
        assertEquals((0 until PIPELINE_FRAME_COUNT).toSet(), releasedSlots)
        assertNoLeakedPipelineThreads()
    }

    @Test
    fun pipelinedCodecCancellationAndErrorsReleaseEverySlotWithoutLeakingThreads() {
        // 1. Mid-stream thread interruption -> CancellationException + 100% slot release.
        val cancelProduced = Collections.synchronizedSet(mutableSetOf<Int>())
        val cancelReleased = Collections.synchronizedSet(mutableSetOf<Int>())
        val thirdFrameReached = CountDownLatch(1)
        val caughtCancel = AtomicBoolean(false)
        val runner = Thread {
            try {
                VideoClipCodecPipeline.runBoundedPipelinedStages<Int>(
                    produce = { emit, isAborted ->
                        var idx = 0
                        while (idx < 200 && !isAborted()) {
                            cancelProduced.add(idx)
                            if (!emit(idx)) break
                            idx += 1
                        }
                    },
                    consume = { slot, idx, _ ->
                        if (idx == 2) {
                            thirdFrameReached.countDown()
                            Thread.sleep(500L)
                        }
                        slot.toLong() * FRAME_30FPS_US
                    },
                    drainStep = {},
                    releaseItem = { slot -> cancelReleased.add(slot) },
                )
            } catch (_: CancellationException) {
                caughtCancel.set(true)
            } catch (_: InterruptedException) {
                caughtCancel.set(true)
            }
        }
        runner.start()
        assertTrue(thirdFrameReached.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
        runner.interrupt()
        runner.join(LATCH_TIMEOUT_MS)
        assertFalse("Cancelled pipeline thread must exit promptly", runner.isAlive)
        assertTrue("Expected CancellationException on interrupt", caughtCancel.get())
        assertEquals(cancelProduced, cancelReleased)

        // 2. Drain-worker failure propagates cleanly and releases every emitted decoder buffer.
        val drainProduced = Collections.synchronizedSet(mutableSetOf<Int>())
        val drainReleased = Collections.synchronizedSet(mutableSetOf<Int>())
        val drainErr = assertThrows(IllegalStateException::class.java) {
            VideoClipCodecPipeline.runBoundedPipelinedStages<Int>(
                produce = { emit, isAborted ->
                    for (idx in 0 until PIPELINE_FRAME_COUNT) {
                        if (isAborted()) break
                        drainProduced.add(idx)
                        if (!emit(idx)) break
                    }
                },
                consume = { slot, _, _ ->
                    Thread.sleep(2L)
                    slot.toLong() * FRAME_30FPS_US
                },
                drainStep = { ptsUs ->
                    if (ptsUs >= 2L * FRAME_30FPS_US) {
                        throw IllegalStateException("muxer write failed")
                    }
                },
                releaseItem = { slot -> drainReleased.add(slot) },
            )
        }
        assertEquals("muxer write failed", drainErr.message)
        assertEquals(drainProduced, drainReleased)

        // 3. Producer failure propagates cleanly after releasing all emitted buffers.
        val prodProduced = Collections.synchronizedSet(mutableSetOf<Int>())
        val prodReleased = Collections.synchronizedSet(mutableSetOf<Int>())
        val prodErr = assertThrows(IllegalArgumentException::class.java) {
            VideoClipCodecPipeline.runBoundedPipelinedStages<Int>(
                produce = { emit, _ ->
                    for (idx in 0 until 4) {
                        prodProduced.add(idx)
                        emit(idx)
                    }
                    throw IllegalArgumentException("corrupt annex-b nal")
                },
                consume = { slot, _, _ -> slot.toLong() * FRAME_30FPS_US },
                drainStep = {},
                releaseItem = { slot -> prodReleased.add(slot) },
            )
        }
        assertEquals("corrupt annex-b nal", prodErr.message)
        assertEquals(prodProduced, prodReleased)
        assertNoLeakedPipelineThreads()
    }

    private fun assertNoLeakedPipelineThreads() {
        val deadline = System.currentTimeMillis() + THREAD_SETTLE_TIMEOUT_MS
        while (System.currentTimeMillis() < deadline) {
            val alive = Thread.getAllStackTraces().keys.filter { thread ->
                thread.isAlive && (thread.name == "FilmicClipDecode" || thread.name == "FilmicClipDrain")
            }
            if (alive.isEmpty()) return
            Thread.sleep(10L)
        }
        val leaked = Thread.getAllStackTraces().keys
            .filter { it.isAlive && (it.name == "FilmicClipDecode" || it.name == "FilmicClipDrain") }
            .map { it.name }
        assertTrue("Leaked pipeline worker threads: $leaked", leaked.isEmpty())
    }
}
