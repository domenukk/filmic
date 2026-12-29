package co.dmnk.filmic

import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CaptureFailure
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/** Result of one shutter release, sent to Dart as a map. */
data class CapturePayload(
    val tier: CaptureTier,
    val width: Int,
    val height: Int,
    val negatives: List<CachedNegative>,
    val selection: CameraSelection,
    val fallbackReason: String?,
    val exposureLatencyMs: Int = 0,
    val apertureFNumber: Double? = null,
    val activePhysicalCameraId: String? = selection.physicalCameraId,
    val displayRotationDegrees: Int = 0,
) {
    fun toChannelMap(): Map<String, Any?> = mapOf(
        CameraKey.TIER to tier.wire,
        CameraKey.CAMERA_ID to selection.cameraId,
        CameraKey.WIDTH to width,
        CameraKey.HEIGHT to height,
        CameraKey.DEVICE_MAKE to Build.MANUFACTURER,
        CameraKey.DEVICE_MODEL to Build.MODEL,
        CameraKey.NEGATIVES to negatives.map { it.toChannelMap() },
        CameraKey.SENSOR_ORIENTATION_DEGREES to selection.sensorOrientationDegrees,
        CameraKey.DISPLAY_ROTATION_DEGREES to displayRotationDegrees,
        CameraKey.LENS_FACING to selection.lensFacing.wire,
        CameraKey.FALLBACK_REASON to fallbackReason,
        CameraKey.EXPOSURE_LATENCY_MS to exposureLatencyMs,
        CameraKey.APERTURE_F_NUMBER to apertureFNumber,
        CameraKey.ACTIVE_PHYSICAL_CAMERA_ID to activePhysicalCameraId,
    )
}

/**
 * Captures full-resolution negatives into the [CaptureCache].
 *
 * RAW is tried first; the only degradation is RAW → hardware JPEG, reported
 * as the JPEG tier with a reason. Preview frames are never returned as photos.
 * Blocking waits run on the caller's thread while Camera2 calls back on
 * [handler], so this must not be called from the handler's looper.
 */
class StillCapture(
    private val handler: Handler,
    private val cache: CaptureCache,
    private val hasQueuedCaptureProvider: () -> Boolean = { false },
) {
    private val stillImageThread = HandlerThread(STILL_IMAGE_THREAD_NAME).apply { start() }
    private val stillImageHandler = Handler(stillImageThread.looper)

    fun close() {
        if (!stillImageThread.quitSafely()) {
            Log.d(TAG, "Still image HandlerThread was already quitting")
        }
    }

    fun capture(active: ActiveCameraSession, request: StillRequest): CapturePayload =
        executeCapture(
            active = active,
            request = request,
            preferZslTemplate = !request.mode.isBurst &&
                !StillRequests.shouldLockStillExposureToManual(
                    isManualExposureActive = active.isManualExposureActive,
                    isBoundedAutoExposureActive = active.isBoundedAutoExposureActive,
                    hasNativeAutoExposureLimits = active.hasAutoExposureLimits,
                    enforceBoundedExposure = request.enforceBoundedExposure,
                ),
        )

    /**
     * Releases the shutter from the ZSL RAW ring (`S6`), using `TEMPLATE_ZERO_SHUTTER_LAG`
     * when supported by the HAL and recording `exposureLatencyMs`.
     */
    fun releaseFromZslRing(active: ActiveCameraSession, request: StillRequest): CapturePayload =
        executeCapture(active, request, preferZslTemplate = true)

    private fun armStillCaptureGate(active: ActiveCameraSession) {
        active.notifyShutterCaptureStarting()
        FilmicNativePreviewBridge.setStillCaptureActive(true)
    }

    private fun releaseStillCaptureGate(active: ActiveCameraSession) {
        FilmicNativePreviewBridge.setStillCaptureActive(false)
        active.clearShutterCapturePending()
    }

    private fun executeCapture(
        active: ActiveCameraSession,
        request: StillRequest,
        preferZslTemplate: Boolean,
    ): CapturePayload = try {
        executeCaptureLocked(active, request, preferZslTemplate)
    } finally {
        releaseStillCaptureGate(active)
    }

    private fun executeCaptureLocked(
        active: ActiveCameraSession,
        request: StillRequest,
        preferZslTemplate: Boolean,
    ): CapturePayload {
        if (active.isClosed) {
            throw CameraPluginException.NotActive()
        }
        armStillCaptureGate(active)
        val releaseStartMs = SystemClock.elapsedRealtime()
        val effectiveFlashMode = effectiveStillFlashMode(active, request)
        awaitPreCaptureAfIfScanning(active, request)
        if (!effectiveFlashMode.isContinuousTorch) {
            active.disarmAfAssistPulse()
        }
        val wantsFlashStrobe = effectiveFlashMode.wantsStillStrobe &&
            active.selection.supportsFlash &&
            !request.mode.isBurst &&
            !request.duringVideoRecording
        val effectivePreferZsl = preferZslTemplate && !wantsFlashStrobe
        if (active.isSurfaceRecordingActive) {
            if (request.mode.isBurst) {
                throw CameraPluginException.CaptureFailed(
                    "RAW burst/bracket mode is unavailable during 10-bit HLG Surface recording",
                )
            }
            if (!active.isJpegAttachedInSession) {
                throw CameraPluginException.CaptureFailed(
                    "Camera ${active.selection.cameraId} does not support simultaneous JPEG during 10-bit HLG recording",
                )
            }
            return captureJpeg(
                active = active,
                request = request,
                reason = "10-bit HLG Surface recording active; captured hardware JPEG",
                releaseStartMs = releaseStartMs,
                preferZslTemplate = false,
            )
        }
        val maxRawSpec = active.selection.maxRaw
        if (request.mode.wantsRaw && !request.mode.isBurst && request.preferMaxResolution && maxRawSpec != null &&
            (active.maxRawReader != null || !request.duringVideoRecording)
        ) {
            try {
                val attachedMaxReader = active.maxRawReader
                if (attachedMaxReader != null) {
                    return captureRaw(
                        active = active,
                        session = active.session,
                        rawReader = attachedMaxReader,
                        rawSpec = maxRawSpec,
                        request = request,
                        preferZslTemplate = false,
                        releaseStartMs = releaseStartMs,
                    )
                }
                return active.withTemporaryMaxRawSession(maxRawSpec) { tempSession, tempReader ->
                    captureRaw(
                        active = active,
                        session = tempSession,
                        rawReader = tempReader,
                        rawSpec = maxRawSpec,
                        request = request,
                        preferZslTemplate = false,
                        releaseStartMs = releaseStartMs,
                        meteringSource = StillMeteringSource.LOCKED_PREVIEW,
                    )
                }
            } catch (err: CameraPluginException.CacheWriteFailed) {
                throw err
            } catch (err: CameraPluginException.InsufficientStorage) {
                throw err
            } catch (err: Exception) {
                Log.w(TAG, "Max-resolution RAW capture (${maxRawSpec.size}) failed; falling back to standard RAW", err)
                if (active.isClosed) {
                    throw CameraPluginException.NotActive()
                }
                armStillCaptureGate(active)
            }
        }
        val rawReader = active.rawReader
        val rawSpec = active.selection.raw
        if (request.mode.wantsRaw && rawReader != null && rawSpec != null) {
            try {
                return captureRaw(
                    active = active,
                    session = active.session,
                    rawReader = rawReader,
                    rawSpec = rawSpec,
                    request = request,
                    preferZslTemplate = effectivePreferZsl,
                    releaseStartMs = releaseStartMs,
                )
            } catch (err: CameraPluginException.CacheWriteFailed) {
                throw err
            } catch (err: CameraPluginException.InsufficientStorage) {
                throw err
            } catch (err: Exception) {
                if (request.mode.isBurst) {
                    Log.w(TAG, "RAW burst/bracket capture failed: ${err.message}", err)
                    throw CameraPluginException.CaptureFailed("RAW burst/bracket capture failed: ${err.message}", err)
                }
                if (active.isClosed) {
                    throw CameraPluginException.NotActive()
                }
                var lastRawError: Exception = err
                if (effectivePreferZsl) {
                    Log.w(TAG, "ZSL RAW_SENSOR capture failed (${err.message}); retrying with STILL_CAPTURE template", err)
                    armStillCaptureGate(active)
                    try {
                        return captureRaw(
                            active = active,
                            session = active.session,
                            rawReader = rawReader,
                            rawSpec = rawSpec,
                            request = request,
                            preferZslTemplate = false,
                            releaseStartMs = releaseStartMs,
                        )
                    } catch (retryErr: CameraPluginException.CacheWriteFailed) {
                        throw retryErr
                    } catch (retryErr: CameraPluginException.InsufficientStorage) {
                        throw retryErr
                    } catch (retryErr: Exception) {
                        lastRawError = retryErr
                    }
                }
                if (active.isClosed) {
                    throw CameraPluginException.NotActive()
                }
                Log.w(TAG, "RAW_SENSOR capture failed; using the hardware JPEG tier", lastRawError)
                armStillCaptureGate(active)
                return captureJpeg(
                    active = active,
                    request = request,
                    reason = "RAW_SENSOR capture failed (${lastRawError.message}); captured hardware JPEG",
                    releaseStartMs = releaseStartMs,
                    preferZslTemplate = false,
                )
            }
        }
        if (request.mode.isBurst) {
            throw CameraPluginException.CaptureFailed(
                "Burst/bracket mode requires RAW_SENSOR stream, but none is available on camera ${active.selection.cameraId}",
            )
        }
        val reason = if (request.mode.wantsRaw) {
            "Camera ${active.selection.cameraId} (${Build.MANUFACTURER} ${Build.MODEL}) has no RAW_SENSOR; " +
                "captured hardware JPEG"
        } else {
            "JPEG capture mode selected"
        }
        return captureJpegWithTemplateFallback(
            active = active,
            request = request,
            reason = reason,
            releaseStartMs = releaseStartMs,
            preferZslTemplate = effectivePreferZsl,
        )
    }

    private fun captureJpegWithTemplateFallback(
        active: ActiveCameraSession,
        request: StillRequest,
        reason: String,
        releaseStartMs: Long,
        preferZslTemplate: Boolean,
    ): CapturePayload {
        if (!preferZslTemplate || request.duringVideoRecording) {
            return captureJpeg(
                active = active,
                request = request,
                reason = reason,
                releaseStartMs = releaseStartMs,
                preferZslTemplate = false,
            )
        }
        return try {
            captureJpeg(
                active = active,
                request = request,
                reason = reason,
                releaseStartMs = releaseStartMs,
                preferZslTemplate = true,
            )
        } catch (err: CameraPluginException.CacheWriteFailed) {
            throw err
        } catch (err: CameraPluginException.InsufficientStorage) {
            throw err
        } catch (err: Exception) {
            if (active.isClosed) {
                throw CameraPluginException.NotActive()
            }
            Log.w(TAG, "ZSL JPEG capture failed (${err.message}); retrying with STILL_CAPTURE template", err)
            armStillCaptureGate(active)
            captureJpeg(
                active = active,
                request = request,
                reason = reason,
                releaseStartMs = releaseStartMs,
                preferZslTemplate = false,
            )
        }
    }

    private fun buildRawCaptureRequests(
        active: ActiveCameraSession,
        rawReader: ImageReader,
        rawSpec: StillStreamSpec,
        request: StillRequest,
        preferZslTemplate: Boolean,
        meteringSource: StillMeteringSource,
    ): List<CaptureRequest> {
        val chars = active.selection.characteristics
        val logicalChars = active.selection.logicalCharacteristics
        val useZslTemplate = preferZslTemplate &&
            !request.mode.isBurst &&
            meteringSource == StillMeteringSource.LIVE_AE &&
            !StillRequests.shouldLockStillExposureToManual(
                isManualExposureActive = active.isManualExposureActive,
                isBoundedAutoExposureActive = active.isBoundedAutoExposureActive,
                hasNativeAutoExposureLimits = active.hasAutoExposureLimits,
                enforceBoundedExposure = request.enforceBoundedExposure,
            )
        return request.mode.evStops.map { evStop ->
            createStillOrZslBuilder(active.device, useZslTemplate).apply {
                addTarget(rawReader.surface)
                StillRequests.applyRawPurity(this, chars)
                StillRequests.applyZoom(this, logicalChars, active.stillCaptureZoomRatio)
                StillRequests.applyExposure(this, chars, active, request, evStop, meteringSource)
                StillRequests.applyFocusAndRegions(this, chars, active, meteringSource)
                StillRequests.applyReadout(this, rawSpec.readout)
            }.build()
        }
    }

    private fun createStillOrZslBuilder(
        device: CameraDevice,
        preferZslTemplate: Boolean,
    ): CaptureRequest.Builder {
        if (preferZslTemplate) {
            try {
                return device.createCaptureRequest(CameraDevice.TEMPLATE_ZERO_SHUTTER_LAG)
            } catch (err: Exception) {
                Log.w(TAG, "TEMPLATE_ZERO_SHUTTER_LAG not supported by HAL, falling back to STILL_CAPTURE", err)
            }
        }
        return device.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE)
    }

    private fun elapsedMillisSince(startMs: Long): Int =
        (SystemClock.elapsedRealtime() - startMs).toInt().coerceAtLeast(0)

    private fun effectiveStillFlashMode(active: ActiveCameraSession, request: StillRequest): FlashModeWire =
        if (request.flashMode != FlashModeWire.OFF) {
            request.flashMode
        } else {
            active.activeFlashConfiguration.flashMode
        }

    private fun <T> withFlashAePrecaptureIfNeeded(
        active: ActiveCameraSession,
        request: StillRequest,
        meteringSource: StillMeteringSource = StillMeteringSource.LIVE_AE,
        block: () -> T,
    ): T {
        if (meteringSource != StillMeteringSource.LIVE_AE ||
            StillRequests.shouldLockStillExposureToManual(
                isManualExposureActive = active.isManualExposureActive,
                isBoundedAutoExposureActive = active.isBoundedAutoExposureActive,
                hasNativeAutoExposureLimits = active.hasAutoExposureLimits,
                enforceBoundedExposure = request.enforceBoundedExposure,
            )
        ) {
            return block()
        }
        val effectiveFlash = effectiveStillFlashMode(active, request)
        val chars = active.selection.characteristics
        val availableAeModes = chars.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES)
            ?: active.selection.logicalCharacteristics.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES)
        val lowLight = FlashControl.isSceneLowLight(active.currentReferenceLumaY, active.latestPreviewIso)
        val (aeMode, _) = FlashControl.resolveAutoExposedStillFlashModes(
            availableAeModes = availableAeModes,
            supportsFlash = active.selection.supportsFlash,
            supportsTorch = active.selection.supportsTorch,
            flashMode = effectiveFlash,
            isBurstOrBracket = request.mode.isBurst,
            duringVideoRecording = request.duringVideoRecording,
            sceneIsLowLight = lowLight,
        )
        if (!FlashControl.requiresAePrecaptureForStill(
                aeMode = aeMode,
                flashMode = effectiveFlash,
                supportsFlash = active.selection.supportsFlash,
                isBurstOrBracket = request.mode.isBurst,
                duringVideoRecording = request.duringVideoRecording,
            ) || shouldSkipConvergedAutoFlashPrecapture(
                flashMode = effectiveFlash,
                latestPreviewAeState = active.latestPreviewAeState,
            )
        ) {
            return block()
        }
        val precaptureLatch = CountDownLatch(1)
        val sawPrecapture = AtomicBoolean(false)
        val startElapsedMs = SystemClock.elapsedRealtime()
        val precaptureCallback = object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureCompleted(
                session: CameraCaptureSession,
                request: CaptureRequest,
                result: TotalCaptureResult,
            ) {
                val aeState = result.get(CaptureResult.CONTROL_AE_STATE) ?: return
                if (aeState == CaptureResult.CONTROL_AE_STATE_PRECAPTURE ||
                    aeState == CaptureResult.CONTROL_AE_STATE_SEARCHING
                ) {
                    sawPrecapture.set(true)
                    return
                }
                val settled = aeState == CaptureResult.CONTROL_AE_STATE_CONVERGED ||
                    aeState == CaptureResult.CONTROL_AE_STATE_FLASH_REQUIRED ||
                    aeState == CaptureResult.CONTROL_AE_STATE_LOCKED
                if (settled && (sawPrecapture.get() || SystemClock.elapsedRealtime() - startElapsedMs >= PRECAPTURE_SETTLE_GRACE_MS)) {
                    precaptureLatch.countDown()
                }
            }
        }
        try {
            active.addCloseListener { precaptureLatch.countDown() }.use {
                if (active.beginStillFlashAePrecapture(aeMode, precaptureCallback)) {
                    precaptureLatch.await(FLASH_AE_PRECAPTURE_TIMEOUT_MS, TimeUnit.MILLISECONDS)
                }
            }
            if (active.isClosed) {
                throw CameraPluginException.NotActive()
            }
            return block()
        } finally {
            active.endStillFlashAePrecapture()
        }
    }

    private fun captureRaw(
        active: ActiveCameraSession,
        session: CameraCaptureSession,
        rawReader: ImageReader,
        rawSpec: StillStreamSpec,
        request: StillRequest,
        preferZslTemplate: Boolean,
        releaseStartMs: Long,
        meteringSource: StillMeteringSource = StillMeteringSource.LIVE_AE,
    ): CapturePayload = withFlashAePrecaptureIfNeeded(active, request, meteringSource) {
        val shutterFiredAtEpochMs = System.currentTimeMillis()
        val chars = active.selection.characteristics
        val logicalChars = active.selection.logicalCharacteristics
        val isMaxResolution = rawSpec.readout == SensorReadout.MAXIMUM_RESOLUTION
        val requests = buildRawCaptureRequests(
            active = active,
            rawReader = rawReader,
            rawSpec = rawSpec,
            request = request,
            preferZslTemplate = preferZslTemplate,
            meteringSource = meteringSource,
        )
        val explicitPhysId = if (active.isPhysicalCameraIdStripped) null else active.selection.physicalCameraId
        val compressionMode: NativeDngCompressionMode
        val resolvedAperture: Double?
        val resolvedPhysId: String?
        val exposureLatencyMs: Int
        val negatives: List<CachedNegative>
        if (request.mode.isBurst || requests.size > 1) {
            val burstFrames = collectBurstRawSnapshots(active, session, rawReader, requests, request)
            exposureLatencyMs = elapsedMillisSince(releaseStartMs)
            releaseStillCaptureGate(active)
            compressionMode = cache.resolveNextRawCompressionMode(
                isBurst = true,
                hasQueuedCapture = hasQueuedCaptureProvider(),
            )
            val primaryResult = burstFrames[burstFrames.size / 2].second
            val telemetry = resolveStillTelemetry(active, primaryResult)
            resolvedAperture = telemetry.first
            resolvedPhysId = telemetry.second
            negatives = RawDngWriter.withShutterTimestamp(shutterFiredAtEpochMs) {
                val written = ArrayList<CachedNegative>(burstFrames.size)
                for (index in burstFrames.indices) {
                    val (snapshot, result) = burstFrames[index]
                    burstFrames[index] = null to result
                    val snap = checkNotNull(snapshot)
                    written.add(
                        cache.writeDngFromSnapshot(
                            characteristics = chars,
                            logicalCharacteristics = logicalChars,
                            result = result,
                            rawBuffer = snap.directBuffer,
                            width = snap.width,
                            height = snap.height,
                            rowStride = snap.rowStride,
                            imageFormat = snap.format,
                            orientation = request.orientation,
                            physicalCameraId = explicitPhysId,
                            compressionMode = compressionMode,
                            physicalCharacteristicsById = active.selection.physicalCharacteristicsById,
                            isMaxResolution = isMaxResolution,
                        ),
                    )
                }
                written
            }
        } else {
            val frames = collectSingleRawFrame(active, session, rawReader, requests, request)
            exposureLatencyMs = elapsedMillisSince(releaseStartMs)
            releaseStillCaptureGate(active)
            compressionMode = cache.resolveNextRawCompressionMode(
                isBurst = false,
                hasQueuedCapture = hasQueuedCaptureProvider(),
            )
            val primaryResult = frames[frames.size / 2].result
            val telemetry = resolveStillTelemetry(active, primaryResult)
            resolvedAperture = telemetry.first
            resolvedPhysId = telemetry.second
            negatives = CameraSessionConfigurer.withReaderReadLock(rawReader) {
                try {
                    if (active.isClosed) {
                        throw CameraPluginException.NotActive()
                    }
                    RawDngWriter.withShutterTimestamp(shutterFiredAtEpochMs) {
                        frames.map { frame ->
                            frame.image.use { img ->
                                cache.writeDng(
                                    characteristics = chars,
                                    result = frame.result,
                                    image = img,
                                    orientation = request.orientation,
                                    physicalCameraId = explicitPhysId,
                                    compressionMode = compressionMode,
                                    physicalCharacteristicsById = active.selection.physicalCharacteristicsById,
                                    logicalCharacteristics = logicalChars,
                                    isMaxResolution = isMaxResolution,
                                )
                            }
                        }
                    }
                } finally {
                    frames.forEach { frame ->
                        runCatching { frame.image.close() }
                            .onFailure { err -> Log.d(TAG, "RAW image already closed: ${err.message}") }
                    }
                }
            }
        }
        return@withFlashAePrecaptureIfNeeded CapturePayload(
            tier = if (request.mode.isBurst) CaptureTier.RAW_BURST else CaptureTier.RAW16_DNG,
            width = rawSpec.size.width,
            height = rawSpec.size.height,
            negatives = negatives,
            selection = active.selection,
            fallbackReason = null,
            exposureLatencyMs = exposureLatencyMs,
            apertureFNumber = resolvedAperture,
            activePhysicalCameraId = resolvedPhysId,
        )
    }

    private class RawFrame(val image: Image, val result: TotalCaptureResult)

    private fun registerSingleRawImageListener(
        active: ActiveCameraSession,
        rawReader: ImageReader,
        collectLock: Any,
        isCollectingProvider: () -> Boolean,
        images: ConcurrentHashMap<Long, Image>,
        allAcquired: MutableList<Image>,
        imageLatch: CountDownLatch,
    ) {
        rawReader.setOnImageAvailableListener({ reader ->
            CameraSessionConfigurer.withReaderReadLock(reader) {
                if (active.isClosed) {
                    return@withReaderReadLock
                }
                synchronized(collectLock) {
                    if (!isCollectingProvider()) {
                        StillFrameCollector.drainStaleImages(reader)
                        return@withReaderReadLock
                    }
                    val image = try {
                        reader.acquireNextImage()
                    } catch (err: IllegalStateException) {
                        Log.w(TAG, "Raw reader closed while acquiring image", err)
                        null
                    } ?: return@withReaderReadLock
                    allAcquired.add(image)
                    val previous = images.put(image.timestamp, image)
                    if (previous != null && previous !== image) {
                        runCatching { previous.close() }
                            .onFailure { Log.d(TAG, "Superseded RAW image close ignored: ${it.message}") }
                    }
                    imageLatch.countDown()
                }
            }
        }, stillImageHandler)
    }

    private fun createRawCallback(
        results: ConcurrentHashMap<Long, TotalCaptureResult>,
        resultLatch: CountDownLatch,
        imageLatch: CountDownLatch,
        failure: AtomicReference<String?>,
    ): CameraCaptureSession.CaptureCallback = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureCompleted(
            session: CameraCaptureSession,
            request: CaptureRequest,
            result: TotalCaptureResult,
        ) {
            val timestamp = result.get(CaptureResult.SENSOR_TIMESTAMP)
            if (timestamp == null) {
                failure.compareAndSet(null, "capture result without SENSOR_TIMESTAMP")
                StillFrameCollector.releaseLatch(resultLatch)
                StillFrameCollector.releaseLatch(imageLatch)
            } else {
                results[timestamp] = result
                resultLatch.countDown()
            }
        }

        override fun onCaptureFailed(
            session: CameraCaptureSession,
            request: CaptureRequest,
            captureFailure: CaptureFailure,
        ) {
            failure.compareAndSet(null, describeCaptureFailureReason(captureFailure.reason))
            StillFrameCollector.releaseLatch(resultLatch)
            StillFrameCollector.releaseLatch(imageLatch)
        }
    }

    /**
     * Captures a multi-frame burst or HDR bracket, immediately copying each RAW frame's bytes and
     * calling `image.close()` in `try/finally` so the [ImageReader] buffer pool never starves.
     */
    private fun collectBurstRawSnapshots(
        active: ActiveCameraSession,
        session: CameraCaptureSession,
        rawReader: ImageReader,
        requests: List<CaptureRequest>,
        stillRequest: StillRequest,
    ): MutableList<Pair<CapturedRawSnapshot?, TotalCaptureResult>> {
        val expected = requests.size
        val isCollecting = AtomicBoolean(true)
        val snapshots = ConcurrentHashMap<Long, CapturedRawSnapshot>()
        val results = ConcurrentHashMap<Long, TotalCaptureResult>()
        val imageLatch = CountDownLatch(expected)
        val resultLatch = CountDownLatch(expected)
        val failure = AtomicReference<String?>(null)

        CameraSessionConfigurer.withReaderReadLock(rawReader) {
            if (!active.isClosed) {
                StillFrameCollector.drainStaleImages(rawReader)
            }
        }
        rawReader.setOnImageAvailableListener({ reader ->
            CameraSessionConfigurer.withReaderReadLock(reader) {
                if (active.isClosed) {
                    return@withReaderReadLock
                }
                if (!isCollecting.get()) {
                    StillFrameCollector.drainStaleImages(reader)
                    return@withReaderReadLock
                }
                StillFrameCollector.drainBurstImagesIntoMap(
                    isCollecting = isCollecting,
                    acquireNext = { reader.acquireNextImage()?.let(StillFrameCollector::wrapAndroidImage) },
                    snapshots = snapshots,
                    imageLatch = imageLatch,
                    resultLatch = resultLatch,
                    failure = failure,
                )
            }
        }, stillImageHandler)
        val callback = createRawCallback(results, resultLatch, imageLatch, failure)

        try {
            val completed = active.addCloseListener {
                StillFrameCollector.releaseLatch(resultLatch)
                StillFrameCollector.releaseLatch(imageLatch)
            }.use {
                session.captureBurst(requests, callback, handler)
                val timeoutSeconds = computeCaptureTimeoutSeconds(stillRequest, expected)
                awaitLatchesWithSharedDeadline(
                    firstLatch = resultLatch,
                    secondLatch = imageLatch,
                    timeoutNanos = TimeUnit.SECONDS.toNanos(timeoutSeconds),
                )
            }
            if (active.isClosed) {
                throw CameraPluginException.NotActive()
            }
            failure.get()?.let { reason -> throw CameraPluginException.CaptureFailed(reason) }
            if (!completed) {
                val timeoutSeconds = computeCaptureTimeoutSeconds(stillRequest, expected)
                throw CameraPluginException.Timeout(
                    "RAW_SENSOR burst timed out after ${timeoutSeconds}s: " +
                        "${snapshots.size}/$expected images, ${results.size}/$expected results",
                )
            }
            isCollecting.set(false)
            rawReader.setOnImageAvailableListener(null, null)
            val paired = StillFrameCollector.pairBySensorTimestamp(results, snapshots)
            snapshots.clear()
            return paired.mapTo(ArrayList(paired.size)) { (snap, res) -> snap to res }
        } catch (err: Exception) {
            Log.w(TAG, "collectBurstRawSnapshots failed: ${err.message}", err)
            isCollecting.set(false)
            rawReader.setOnImageAvailableListener(null, null)
            snapshots.clear()
            CameraSessionConfigurer.withReaderReadLock(rawReader) {
                if (!active.isClosed) {
                    StillFrameCollector.drainStaleImages(rawReader)
                }
            }
            throw err
        } finally {
            isCollecting.set(false)
            rawReader.setOnImageAvailableListener(null, null)
        }
    }

    /** Fires a single RAW request and pairs its [Image] with its [TotalCaptureResult] by timestamp. */
    private fun collectSingleRawFrame(
        active: ActiveCameraSession,
        session: CameraCaptureSession,
        rawReader: ImageReader,
        requests: List<CaptureRequest>,
        stillRequest: StillRequest,
    ): List<RawFrame> {
        val expected = requests.size
        val collectLock = Any()
        var isCollecting = true
        val images = ConcurrentHashMap<Long, Image>()
        val allAcquired = ArrayList<Image>()
        val results = ConcurrentHashMap<Long, TotalCaptureResult>()
        val imageLatch = CountDownLatch(expected)
        val resultLatch = CountDownLatch(expected)
        val failure = AtomicReference<String?>(null)

        fun stopCollectingAndDrainAcquired(): List<Image> = synchronized(collectLock) {
            isCollecting = false
            allAcquired.toList().also { allAcquired.clear() }
        }

        CameraSessionConfigurer.withReaderReadLock(rawReader) {
            if (!active.isClosed) {
                StillFrameCollector.drainStaleImages(rawReader)
            }
        }
        registerSingleRawImageListener(
            active = active,
            rawReader = rawReader,
            collectLock = collectLock,
            isCollectingProvider = { isCollecting },
            images = images,
            allAcquired = allAcquired,
            imageLatch = imageLatch,
        )
        val callback = createRawCallback(results, resultLatch, imageLatch, failure)

        try {
            val completed = active.addCloseListener {
                StillFrameCollector.releaseLatch(resultLatch)
                StillFrameCollector.releaseLatch(imageLatch)
            }.use {
                session.captureBurst(requests, callback, handler)
                val timeoutSeconds = computeCaptureTimeoutSeconds(stillRequest, expected)
                awaitLatchesWithSharedDeadline(
                    firstLatch = resultLatch,
                    secondLatch = imageLatch,
                    timeoutNanos = TimeUnit.SECONDS.toNanos(timeoutSeconds),
                )
            }
            if (active.isClosed) {
                throw CameraPluginException.NotActive()
            }
            failure.get()?.let { reason -> throw CameraPluginException.CaptureFailed(reason) }
            if (!completed) {
                val timeoutSeconds = computeCaptureTimeoutSeconds(stillRequest, expected)
                throw CameraPluginException.Timeout(
                    "RAW_SENSOR timed out after ${timeoutSeconds}s: ${images.size}/$expected images, ${results.size}/$expected results",
                )
            }
            rawReader.setOnImageAvailableListener(null, null)
            val acquiredSnapshot = stopCollectingAndDrainAcquired()
            val paired = StillFrameCollector.pairBySensorTimestamp(results, images)
            val consumed = paired.mapTo(HashSet()) { it.first }
            val unmatched = CopyOnWriteArrayList(acquiredSnapshot.filterNot { consumed.contains(it) })
            CameraSessionConfigurer.withReaderReadLock(rawReader) {
                StillFrameCollector.closeAllImages(unmatched, "Failed to close unmatched RAW image")
            }
            return paired.map { (image, result) -> RawFrame(image, result) }
        } catch (err: Exception) {
            Log.w(TAG, "collectSingleRawFrame failed: ${err.message}", err)
            rawReader.setOnImageAvailableListener(null, null)
            val acquiredSnapshot = stopCollectingAndDrainAcquired()
            CameraSessionConfigurer.withReaderReadLock(rawReader) {
                if (!active.isClosed) {
                    StillFrameCollector.drainStaleImages(rawReader)
                }
                StillFrameCollector.closeAllImages(
                    CopyOnWriteArrayList(acquiredSnapshot),
                    "Failed to close RAW image on error",
                )
            }
            throw err
        } finally {
            rawReader.setOnImageAvailableListener(null, null)
            val remaining = stopCollectingAndDrainAcquired()
            if (remaining.isNotEmpty()) {
                CameraSessionConfigurer.withReaderReadLock(rawReader) {
                    StillFrameCollector.closeAllImages(
                        CopyOnWriteArrayList(remaining),
                        "Failed to close remaining RAW image",
                    )
                }
            }
        }
    }

    private fun buildJpegCaptureRequest(
        active: ActiveCameraSession,
        jpegReader: ImageReader,
        request: StillRequest,
        preferZslTemplate: Boolean,
    ): CaptureRequest {
        val builder = if (request.duringVideoRecording) {
            runCatching { active.device.createCaptureRequest(CameraDevice.TEMPLATE_VIDEO_SNAPSHOT) }
                .onFailure { err ->
                    Log.w(TAG, "TEMPLATE_VIDEO_SNAPSHOT unavailable, falling back to STILL_CAPTURE: ${err.message}", err)
                }
                .getOrElse { active.device.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE) }
        } else {
            createStillOrZslBuilder(
                device = active.device,
                preferZslTemplate = preferZslTemplate &&
                    !StillRequests.shouldLockStillExposureToManual(
                        isManualExposureActive = active.isManualExposureActive,
                        isBoundedAutoExposureActive = active.isBoundedAutoExposureActive,
                        hasNativeAutoExposureLimits = active.hasAutoExposureLimits,
                        enforceBoundedExposure = request.enforceBoundedExposure,
                    ),
            )
        }
        return builder.apply {
            addTarget(jpegReader.surface)
            set(CaptureRequest.JPEG_QUALITY, JPEG_QUALITY)
            // Pixels stay sensor-native; Rust bakes the rotation during development.
            set(CaptureRequest.JPEG_ORIENTATION, JPEG_SENSOR_NATIVE_ORIENTATION)
            StillRequests.applyPreviewQuality(
                this,
                active.selection.characteristics,
                preserveHdrTonemap = request.duringVideoRecording,
                preferHighQuality = !request.duringVideoRecording,
            )
            StillRequests.applyZoom(this, active.selection.logicalCharacteristics, active.stillCaptureZoomRatio)
            StillRequests.applyExposure(this, active.selection.characteristics, active, request, DEFAULT_JPEG_EV_STOP)
            StillRequests.applyFocusAndRegions(
                this,
                active.selection.characteristics,
                active,
                StillMeteringSource.LIVE_AE,
            )
            StillRequests.applyReadout(this, active.selection.jpeg.readout)
        }.build()
    }

    private fun captureJpeg(
        active: ActiveCameraSession,
        request: StillRequest,
        reason: String,
        releaseStartMs: Long,
        preferZslTemplate: Boolean,
    ): CapturePayload = withFlashAePrecaptureIfNeeded(active, request) {
        val jpegReader = active.jpegReader
        val isCollecting = AtomicBoolean(true)
        val latch = CountDownLatch(1)
        val capturedJpeg = AtomicReference<Triple<Int, Int, ByteArray>?>(null)
        val failure = AtomicReference<String?>(null)

        StillFrameCollector.drainStaleImages(jpegReader)
        jpegReader.setOnImageAvailableListener({ reader ->
            if (!isCollecting.get()) {
                StillFrameCollector.drainStaleImages(reader)
                return@setOnImageAvailableListener
            }
            val image = try {
                reader.acquireLatestImage()
            } catch (err: IllegalStateException) {
                Log.w(TAG, "Jpeg reader closed while acquiring image", err)
                null
            } ?: return@setOnImageAvailableListener
            if (!isCollecting.get() || capturedJpeg.get() != null) {
                image.close()
                return@setOnImageAvailableListener
            }
            try {
                val copied = StillFrameCollector.copyAndCloseJpegImage(image)
                if (isCollecting.get() && capturedJpeg.compareAndSet(null, copied)) {
                    latch.countDown()
                }
            } catch (copyErr: Exception) {
                Log.w(TAG, "Failed copying JPEG plane bytes: ${copyErr.message}", copyErr)
                failure.compareAndSet(null, copyErr.message ?: "JPEG buffer copy failed")
                latch.countDown()
            }
        }, stillImageHandler)

        val captureReq = buildJpegCaptureRequest(active, jpegReader, request, preferZslTemplate)
        val completedResult = AtomicReference<TotalCaptureResult?>(null)
        val callback = object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureCompleted(
                session: CameraCaptureSession,
                request: CaptureRequest,
                result: TotalCaptureResult,
            ) {
                completedResult.set(result)
            }

            override fun onCaptureFailed(
                session: CameraCaptureSession,
                request: CaptureRequest,
                captureFailure: CaptureFailure,
            ) {
                failure.compareAndSet(null, describeCaptureFailureReason(captureFailure.reason))
                latch.countDown()
            }
        }
        try {
            val timeoutSeconds = computeCaptureTimeoutSeconds(request, frameCount = 1)
            val completed = active.addCloseListener { latch.countDown() }.use {
                active.session.capture(captureReq, callback, handler)
                latch.await(timeoutSeconds, TimeUnit.SECONDS)
            }
            if (active.isClosed) {
                throw CameraPluginException.NotActive()
            }
            failure.get()?.let { message -> throw CameraPluginException.CaptureFailed("JPEG: $message") }
            if (!completed) {
                capturedJpeg.set(null)
                throw CameraPluginException.Timeout("JPEG capture timed out after ${timeoutSeconds}s")
            }
        } catch (err: Exception) {
            Log.w(TAG, "captureJpeg failed: ${err.message}", err)
            capturedJpeg.set(null)
            throw err
        } finally {
            isCollecting.set(false)
            jpegReader.setOnImageAvailableListener(null, null)
        }
        val exposureLatencyMs = elapsedMillisSince(releaseStartMs)
        val (jpegWidth, jpegHeight, jpegBytes) = capturedJpeg.getAndSet(null)
            ?: throw CameraPluginException.CaptureFailed("JPEG image missing")
        releaseStillCaptureGate(active)
        val (resolvedAperture, resolvedPhysId) = resolveStillTelemetry(active, completedResult.get())
        return@withFlashAePrecaptureIfNeeded CapturePayload(
            tier = CaptureTier.JPEG,
            width = jpegWidth,
            height = jpegHeight,
            negatives = listOf(cache.writeJpegBytes(jpegBytes)),
            selection = active.selection,
            fallbackReason = reason,
            exposureLatencyMs = exposureLatencyMs,
            apertureFNumber = resolvedAperture,
            activePhysicalCameraId = resolvedPhysId,
        )
    }

    private fun resolveStillTelemetry(
        active: ActiveCameraSession,
        result: TotalCaptureResult?,
    ): Pair<Double?, String?> {
        if (result == null) {
            return active.latestPreviewAperture?.toDouble() to
                (active.latestActivePhysicalCameraId ?: active.selection.physicalCameraId)
        }
        val explicitPhysId = if (active.isPhysicalCameraIdStripped) null else active.selection.physicalCameraId
        val activePhysId = RawDngWriter.resolveActivePhysicalCameraId(explicitPhysId, result)
            ?: active.latestActivePhysicalCameraId
            ?: active.selection.physicalCameraId
        val effectiveChars = active.selection.characteristicsForPhysicalId(activePhysId)
        val effectiveResult = RawDngWriter.unwrapPhysicalCaptureResult(result, activePhysId)
        val fNumber = RawDngWriter.extractApertureFNumber(
            characteristics = effectiveChars,
            result = effectiveResult,
            fallbackCharacteristics = active.selection.characteristics,
            fallbackResult = result,
        ).takeIf { it > 0f }?.toDouble() ?: active.latestPreviewAperture?.toDouble()
        return fNumber to activePhysId
    }

    internal companion object {
        private const val TAG = "FilmicStillCapture"
        private const val STILL_IMAGE_THREAD_NAME = "filmic-still-image"
        const val CAPTURE_TIMEOUT_SECONDS = StillFrameCollector.CAPTURE_TIMEOUT_SECONDS
        const val STILL_AF_CONVERGENCE_TIMEOUT_MS = 450L
        const val STILL_AF_CONVERGENCE_LOW_LIGHT_TIMEOUT_MS = 850L
        private const val FLASH_AE_PRECAPTURE_TIMEOUT_MS = 900L
        private const val PRECAPTURE_SETTLE_GRACE_MS = 120L
        private const val JPEG_QUALITY: Byte = 95
        private const val JPEG_SENSOR_NATIVE_ORIENTATION = 0
        private const val DEFAULT_JPEG_EV_STOP = 0.0

        internal fun shouldSkipConvergedAutoFlashPrecapture(
            flashMode: FlashModeWire,
            latestPreviewAeState: Int?,
        ): Boolean = flashMode == FlashModeWire.AUTO &&
            (latestPreviewAeState == CaptureResult.CONTROL_AE_STATE_CONVERGED ||
                latestPreviewAeState == CaptureResult.CONTROL_AE_STATE_LOCKED)

        internal fun awaitPreCaptureAfIfScanning(active: ActiveCameraSession, request: StillRequest): Boolean =
            awaitPreCaptureAfIfScanning(
                coordinator = active.afCoordinator,
                request = request,
                minFocusDistanceDiopters = active.selection.minFocusDistanceDiopters,
                afAssistPulseActive = active.isAfAssistPulseActive,
                sceneIsLowLight = FlashControl.isSceneLowLight(active.currentReferenceLumaY, active.latestPreviewIso),
                isSessionClosed = { active.isClosed },
            )

        internal fun resolvePreCaptureAfTimeoutMs(
            afAssistPulseActive: Boolean,
            sceneIsLowLight: Boolean,
        ): Long = if (afAssistPulseActive || sceneIsLowLight) {
            STILL_AF_CONVERGENCE_LOW_LIGHT_TIMEOUT_MS
        } else {
            STILL_AF_CONVERGENCE_TIMEOUT_MS
        }

        internal fun awaitPreCaptureAfIfScanning(
            coordinator: CameraAutofocusCoordinator,
            request: StillRequest,
            minFocusDistanceDiopters: Double,
            afAssistPulseActive: Boolean = false,
            sceneIsLowLight: Boolean = false,
            timeoutOverrideMs: Long? = null,
            isSessionClosed: () -> Boolean = { false },
        ): Boolean {
            if (isSessionClosed()) {
                return false
            }
            if (request.duringVideoRecording ||
                minFocusDistanceDiopters <= CameraAutofocusCoordinator.FIXED_FOCUS_MAX_DIOPTERS ||
                coordinator.manualFocusDiopters != null
            ) {
                return true
            }
            val timeoutMs = timeoutOverrideMs ?: resolvePreCaptureAfTimeoutMs(
                afAssistPulseActive = afAssistPulseActive,
                sceneIsLowLight = sceneIsLowLight,
            )
            return coordinator.awaitPreCaptureAfConvergence(timeoutMs, isSessionClosed)
        }

        internal fun computeCaptureTimeoutSeconds(request: StillRequest, frameCount: Int): Long =
            StillFrameCollector.computeCaptureTimeoutSeconds(request, frameCount)

        internal fun describeCaptureFailureReason(reason: Int): String =
            StillFrameCollector.describeCaptureFailureReason(reason)

        internal fun awaitLatchesWithSharedDeadline(
            firstLatch: CountDownLatch,
            secondLatch: CountDownLatch,
            timeoutNanos: Long,
        ): Boolean = StillFrameCollector.awaitLatchesWithSharedDeadline(firstLatch, secondLatch, timeoutNanos)
    }
}
