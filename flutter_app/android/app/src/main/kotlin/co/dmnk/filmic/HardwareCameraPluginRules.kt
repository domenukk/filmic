package co.dmnk.filmic

import android.app.Activity
import android.hardware.camera2.CameraAccessException
import android.util.Log
import android.util.Size
import android.view.KeyEvent
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.ExecutorService
import java.util.concurrent.RejectedExecutionException
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToLong

/** Execution lane for incoming [FilmicHardwareCameraPlugin] MethodChannel requests. */
internal enum class CameraExecutionLane {
    CONTROL,
    STILL_CAPTURE,
    MEDIA_STORE_IO,
    VIDEO_SCRUB,
    VIDEO_DEVELOP_BG,
}

/** Physical camera/volume/focus key actions including half-press release (`KEYCODE_FOCUS` `ACTION_UP`). */
internal enum class HardwareKeyAction(val wire: String) {
    TRIGGER_SHUTTER("triggerShutter"),
    HALF_PRESS_FOCUS("halfPressFocus"),
    CANCEL_HALF_PRESS("cancelHalfPress"),
}

/** Full key-event resolution preserving [HardwareKeyAction.CANCEL_HALF_PRESS] on `KEYCODE_FOCUS` `ACTION_UP`. */
internal data class HardwareKeyEventResolution(
    val consumed: Boolean,
    val dispatchAction: HardwareKeyAction? = null,
) {
    fun toChannelDecision(): HardwareKeyDecision = HardwareKeyDecision(
        consumed = consumed,
        dispatchAction = when (dispatchAction) {
            HardwareKeyAction.TRIGGER_SHUTTER -> HardwareShutterActionWire.TRIGGER_SHUTTER
            HardwareKeyAction.HALF_PRESS_FOCUS -> HardwareShutterActionWire.HALF_PRESS_FOCUS
            HardwareKeyAction.CANCEL_HALF_PRESS, null -> null
        },
    )
}

/**
 * Stateless Camera2 preview sizing, MethodChannel argument parsing, bounded auto-exposure
 * guardrail math, hardware shutter key routing, and transient screen-off classification
 * shared by [FilmicHardwareCameraPlugin].
 */
internal object HardwareCameraPluginRules {
    const val DEFAULT_RECIPROCAL_SAFETY_FACTOR = 1.0
    private const val MIN_RECIPROCAL_SAFETY_FACTOR = 0.25
    private const val MIN_RECIPROCAL_FOCAL_DENOM_MM = 1.0
    private const val NANOS_PER_SECOND_DOUBLE = 1_000_000_000.0
    private const val PREFERRED_CPU_PREVIEW_MAX_SIDE = 480
    private const val MAX_CPU_PREVIEW_DIMENSION = 480
    private const val MIN_CPU_PREVIEW_DIMENSION = 64
    internal const val MAX_VULKAN_PREVIEW_LONG_EDGE = 1080
    private const val SENSOR_ORIENTATION_90 = 90
    private const val SENSOR_ORIENTATION_180 = 180
    private const val SENSOR_ORIENTATION_270 = 270
    private const val FULL_CIRCLE_DEGREES = 360
    const val NEUTRAL_POST_RAW_SENSITIVITY_BOOST = 100
    private const val NEUTRAL_POST_RAW_SENSITIVITY_BOOST_LONG = 100L
    private const val EVEN_DIMENSION_MASK = -2

    fun executionLaneForMethod(method: String): CameraExecutionLane = when (method) {
        CameraMethod.CAPTURE_STILL_PHOTO,
        CameraMethod.RELEASE_SHUTTER_FROM_ZSL_RING -> CameraExecutionLane.STILL_CAPTURE
        CameraMethod.SAVE_TO_SYSTEM_LIBRARY,
        CameraMethod.DELETE_FROM_SYSTEM_LIBRARY,
        CameraMethod.EXTRACT_VIDEO_SCRUB_FRAMES,
        CameraMethod.INSPECT_VIDEO_CLIP -> CameraExecutionLane.MEDIA_STORE_IO
        CameraMethod.EXTRACT_VIDEO_FRAME_AT_MS -> CameraExecutionLane.VIDEO_SCRUB
        CameraMethod.DEVELOP_LOG_VIDEO_CLIP,
        CameraMethod.DEVELOP_VIDEO_CLIP -> CameraExecutionLane.VIDEO_DEVELOP_BG
        else -> CameraExecutionLane.CONTROL
    }

    internal fun dispatchToUiThreadIfActive(
        postOnUiThread: (Runnable) -> Unit,
        isDisposedProvider: () -> Boolean,
        action: () -> Unit,
    ) {
        if (isDisposedProvider()) {
            return
        }
        postOnUiThread(
            Runnable {
                if (!isDisposedProvider()) {
                    action()
                }
            },
        )
    }

    fun reportResultErrorOnUiThread(
        tag: String,
        activity: Activity,
        result: MethodChannel.Result,
        err: Throwable,
        isDisposedProvider: () -> Boolean = { false },
    ) = reportResultError(
        tag = tag,
        postOnUiThread = activity::runOnUiThread,
        result = result,
        err = err,
        isDisposedProvider = isDisposedProvider,
    )

    internal fun reportResultError(
        tag: String,
        postOnUiThread: (Runnable) -> Unit,
        result: MethodChannel.Result,
        err: Throwable,
        isDisposedProvider: () -> Boolean = { false },
    ) {
        when (err) {
            is CameraPluginException -> {
                Log.e(tag, "Camera call failed (${err.code})", err)
                dispatchToUiThreadIfActive(postOnUiThread, isDisposedProvider) {
                    result.error(err.code, err.message, null)
                }
            }
            is CameraAccessException -> {
                Log.e(tag, "Camera access failed", err)
                dispatchToUiThreadIfActive(postOnUiThread, isDisposedProvider) {
                    result.error(CameraErrorCode.CAPTURE_FAILED, err.message, err.reason)
                }
            }
            is IllegalStateException -> {
                Log.e(tag, "Camera in illegal state", err)
                dispatchToUiThreadIfActive(postOnUiThread, isDisposedProvider) {
                    result.error(CameraErrorCode.CAPTURE_FAILED, err.message, null)
                }
            }
            else -> {
                Log.e(tag, "Unexpected camera failure", err)
                dispatchToUiThreadIfActive(postOnUiThread, isDisposedProvider) {
                    result.error(CameraErrorCode.CAPTURE_FAILED, err.message ?: err.toString(), null)
                }
            }
        }
    }

    fun executeOnCameraExecutor(
        tag: String,
        activity: Activity,
        executor: ExecutorService,
        result: MethodChannel.Result,
        isDisposedProvider: () -> Boolean = { false },
        block: () -> Any?,
    ) = executeOnCameraExecutorWithUiPoster(
        tag = tag,
        postOnUiThread = activity::runOnUiThread,
        executor = executor,
        result = result,
        isDisposedProvider = isDisposedProvider,
        block = block,
    )

    internal fun executeOnCameraExecutorWithUiPoster(
        tag: String,
        postOnUiThread: (Runnable) -> Unit,
        executor: ExecutorService,
        result: MethodChannel.Result,
        isDisposedProvider: () -> Boolean = { false },
        block: () -> Any?,
    ) {
        if (isDisposedProvider()) {
            return
        }
        try {
            executor.execute {
                if (isDisposedProvider()) {
                    return@execute
                }
                try {
                    val value = block()
                    dispatchToUiThreadIfActive(postOnUiThread, isDisposedProvider) {
                        result.success(value)
                    }
                } catch (err: Throwable) {
                    reportResultError(tag, postOnUiThread, result, err, isDisposedProvider)
                }
            }
        } catch (err: RejectedExecutionException) {
            Log.w(tag, "Executor rejected execution (shutting down)", err)
            dispatchToUiThreadIfActive(postOnUiThread, isDisposedProvider) {
                result.error(CameraErrorCode.CAPTURE_FAILED, "Camera plugin is shutting down", null)
            }
        }
    }

    internal fun shutdownCaptureExecutorAndCloseThreads(
        tag: String,
        captureExecutor: ExecutorService,
        closeStillCapture: () -> Unit,
        quitCameraThread: () -> Unit,
    ) {
        val teardownTask = Runnable {
            try {
                closeStillCapture()
            } finally {
                quitCameraThread()
            }
        }
        try {
            captureExecutor.execute(teardownTask)
            captureExecutor.shutdown()
        } catch (err: RejectedExecutionException) {
            Log.d(tag, "Capture executor already shut down during teardown: ${err.message}")
            teardownTask.run()
        }
    }

    fun handleLocationMethodCall(
        call: MethodCall,
        result: MethodChannel.Result,
        gpsTracker: FilmicGpsLocationTracker,
        runOnControl: (MethodChannel.Result, () -> Any?) -> Unit,
    ): Boolean {
        when (call.method) {
            CameraMethod.QUERY_GPS_LOCATION -> {
                runOnControl(result) { gpsTracker.queryGpsLocation() }
                return true
            }
            CameraMethod.REQUEST_LOCATION_PERMISSION -> {
                gpsTracker.requestLocationPermissionOnce(result)
                return true
            }
            CameraMethod.START_LOCATION_UPDATES -> {
                runOnControl(result) {
                    gpsTracker.startLocationUpdates()
                    true
                }
                return true
            }
            CameraMethod.STOP_LOCATION_UPDATES -> {
                runOnControl(result) {
                    gpsTracker.stopLocationUpdates()
                    true
                }
                return true
            }
            else -> return false
        }
    }

    fun effectivePreviewIso(baseIso: Int, postRawSensitivityBoost: Int): Int {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.effectivePreviewIsoNative(baseIso, postRawSensitivityBoost)
    }

    fun computeEffectivePreviewIso(baseIso: Int?, postRawSensitivityBoost: Int): Int? {
        val iso = baseIso ?: return null
        return effectivePreviewIso(iso, postRawSensitivityBoost)
    }

    fun computeAspectPreviewTarget(negativeSize: Size, previewSize: Size): Size {
        val negW = maxOf(negativeSize.width, negativeSize.height).coerceAtLeast(1)
        val negH = minOf(negativeSize.width, negativeSize.height).coerceAtLeast(1)
        val maxSide = maxOf(previewSize.width, previewSize.height).coerceAtLeast(MIN_CPU_PREVIEW_DIMENSION)
        val shortSide = ((maxSide.toLong() * negH.toLong()) / negW.toLong()).toInt()
            .and(EVEN_DIMENSION_MASK)
            .coerceAtLeast(MIN_CPU_PREVIEW_DIMENSION)
        return Size(shortSide, maxSide)
    }

    /** Converts an Android [android.view.Surface] rotation enum (`ROTATION_0..270`) to degrees. */
    internal fun surfaceRotationToDegrees(surfaceRotation: Int): Int = when (surfaceRotation) {
        android.view.Surface.ROTATION_90 -> SENSOR_ORIENTATION_90
        android.view.Surface.ROTATION_180 -> SENSOR_ORIENTATION_180
        android.view.Surface.ROTATION_270 -> SENSOR_ORIENTATION_270
        else -> 0
    }

    /**
     * Resolves clockwise device orientation degrees (`0`, `90`, `180`, `270`) for video recording.
     *
     * When the Activity itself is rotated (`displayRotationDegrees != 0`, e.g. unfolded foldable
     * lying flat on a desk in `ROTATION_90` or `ROTATION_270`), converts CCW Android display
     * rotation to CW device rotation (`(360 - display) mod 360`) so recorded video matches the
     * live viewfinder. When `displayRotationDegrees == 0` (portrait-locked cover screen), keeps
     * gravity-derived [gravityOrientationDegrees] so sideways handheld clips still rotate upright.
     */
    internal fun resolveEffectiveVideoOrientationDegrees(
        gravityOrientationDegrees: Int,
        displayRotationDegrees: Int,
    ): Int {
        val snappedDisplay = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegrees)
        return if (snappedDisplay != 0) {
            Math.floorMod(FULL_CIRCLE_DEGREES - snappedDisplay, FULL_CIRCLE_DEGREES)
        } else {
            VideoFrameGeometry.snapToQuarterTurn(gravityOrientationDegrees)
        }
    }

    /**
     * Computes clockwise degrees (`0`, `90`, `180`, `270`) to rotate raw Camera2 sensor frames so
     * they render upright in the current display rotation (`Surface.ROTATION_*`).
     *
     * Matches AOSP Camera2 / CameraX relative rotation:
     * - `FRONT`: `(sensorOrientation + displayRotation) mod 360`
     * - `BACK` / `EXTERNAL`: `(sensorOrientation - displayRotation) mod 360`
     */
    internal fun computeRelativePreviewRotationDegrees(
        sensorOrientationDegrees: Int,
        displayRotationDegrees: Int,
        lensFacing: LensFacingWire,
    ): Int {
        FilmicNativePreviewBridge.requireNativeAvailable()
        return FilmicNativePreviewBridge.computeRelativePreviewRotationDegreesNative(
            sensorOrientationDegrees,
            displayRotationDegrees,
            lensFacing == LensFacingWire.FRONT,
        )
    }

    /**
     * Computes the authoritative EXIF/TIFF still orientation from the live active camera's sensor
     * mount, lens facing, gravity-derived [deviceOrientationDegrees], and current
     * [displayRotationDegrees].
     *
     * Matches Rust `capture::orientation::dng_tiff_orientation` even when a foldable posture
     * switch (`outer front 270° <-> inner front 0°`) occurs while `displayRotationDegrees == 0`
     * and Dart's pre-capture request still carried cached capabilities.
     */
    internal fun resolveStillTiffOrientation(
        sensorOrientationDegrees: Int,
        lensFacing: LensFacingWire,
        deviceOrientationDegrees: Int,
        displayRotationDegrees: Int,
    ): TiffOrientation {
        val effectiveCwDegrees = if (lensFacing == LensFacingWire.EXTERNAL) {
            VideoFrameGeometry.snapToQuarterTurn(sensorOrientationDegrees)
        } else {
            val effectiveDeviceOrientation = resolveEffectiveVideoOrientationDegrees(
                gravityOrientationDegrees = deviceOrientationDegrees,
                displayRotationDegrees = displayRotationDegrees,
            )
            VideoFrameGeometry.stageTransform(
                sensorOrientationDegrees = sensorOrientationDegrees,
                facing = lensFacing,
                deviceOrientationDegrees = effectiveDeviceOrientation,
            ).rotationDegrees
        }
        return TiffOrientation.fromClockwiseDegrees(effectiveCwDegrees)
    }

    /** Returns `true` when [rotationDegrees] swaps width and height (`90°` or `270°`). */
    internal fun isQuarterTurnRotated(rotationDegrees: Int): Boolean {
        val normalized = Math.floorMod(rotationDegrees, FULL_CIRCLE_DEGREES)
        return normalized == SENSOR_ORIENTATION_90 || normalized == SENSOR_ORIENTATION_270
    }

    /**
     * Computes upright, even Vulkan `SurfaceProducer` texture dimensions matching the sensor's
     * aspect ratio and clockwise [sensorOrientationDegrees] (`90°`/`270°` -> portrait `short x long`;
     * `0°`/`180°` -> landscape `long x short`).
     */
    internal fun computeUprightTextureDimensions(
        negativeWidth: Int,
        negativeHeight: Int,
        sensorOrientationDegrees: Int,
        previewWidth: Int,
        previewHeight: Int,
    ): Pair<Int, Int> {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val cappedPreviewW = minOf(previewWidth, MAX_VULKAN_PREVIEW_LONG_EDGE)
        val cappedPreviewH = minOf(previewHeight, MAX_VULKAN_PREVIEW_LONG_EDGE)
        val pair = FilmicNativePreviewBridge.computeUprightTextureDimensionsNative(
            negativeWidth,
            negativeHeight,
            sensorOrientationDegrees,
            cappedPreviewW,
            cappedPreviewH,
        )
        return pair[0] to pair[1]
    }

    internal fun computeUprightTextureDimensions(
        negativeSize: Size,
        sensorOrientationDegrees: Int,
        previewSize: Size,
    ): Pair<Int, Int> = computeUprightTextureDimensions(
        negativeWidth = negativeSize.width,
        negativeHeight = negativeSize.height,
        sensorOrientationDegrees = sensorOrientationDegrees,
        previewWidth = previewSize.width,
        previewHeight = previewSize.height,
    )

    fun computeClampedCpuPreviewDimensions(
        negativeSize: Size,
        sensorOrientationDegrees: Int,
        previewSize: Size,
    ): Pair<Int, Int> {
        val isRotated = sensorOrientationDegrees == SENSOR_ORIENTATION_90 ||
            sensorOrientationDegrees == SENSOR_ORIENTATION_270
        val negW = maxOf(negativeSize.width, negativeSize.height).coerceAtLeast(1)
        val negH = minOf(negativeSize.width, negativeSize.height).coerceAtLeast(1)
        val requestedMaxSide = maxOf(previewSize.width, previewSize.height, PREFERRED_CPU_PREVIEW_MAX_SIDE)
        val clampedMaxSide = minOf(requestedMaxSide, MAX_CPU_PREVIEW_DIMENSION)
            .and(EVEN_DIMENSION_MASK)
            .coerceAtLeast(MIN_CPU_PREVIEW_DIMENSION)
        val clampedShortSide = ((clampedMaxSide.toLong() * negH.toLong()) / negW.toLong()).toInt()
            .and(EVEN_DIMENSION_MASK)
            .coerceAtLeast(MIN_CPU_PREVIEW_DIMENSION)
        val cpuWidth = if (isRotated) clampedShortSide else clampedMaxSide
        val cpuHeight = if (isRotated) clampedMaxSide else clampedShortSide
        return cpuWidth to cpuHeight
    }

    fun parseStillRequest(call: MethodCall, duringVideoRecording: Boolean): StillRequest = StillRequest(
        mode = CaptureModeWire.fromWire(call.requireArg(CameraArg.CAPTURE_MODE)),
        iso = call.requireIntArg(CameraArg.ISO),
        shutterSpeedS = call.requireDoubleArg(CameraArg.SHUTTER_SPEED_S),
        orientation = TiffOrientation.fromCode(call.requireIntArg(CameraArg.TIFF_ORIENTATION)),
        preferMaxResolution = call.argument<Boolean>(CameraArg.PREFER_MAX_RESOLUTION) ?: false,
        enforceBoundedExposure = call.argument<Boolean>(CameraArg.ENFORCE_BOUNDED_EXPOSURE) ?: false,
        duringVideoRecording = duringVideoRecording,
        flashMode = FlashModeWire.fromWireOrOff(call.argument<String>(CameraArg.FLASH_MODE)),
    )

    fun enqueueVideoClipDevelop(
        activity: Activity,
        session: VideoRecordingSession,
        jobId: String,
        sourceClipPath: String,
        outputClipPath: String,
        recipeJson: String,
        stockName: String?,
        logSource: String,
        result: MethodChannel.Result,
        isDisposedProvider: () -> Boolean = { false },
    ) {
        FilmicVideoDevelopService.enqueueOrAttachJob(
            context = activity,
            session = session,
            jobId = jobId,
            sourceClipPath = sourceClipPath,
            outputClipPath = outputClipPath,
            recipeJson = recipeJson,
            stockName = stockName,
            logSource = logSource,
            onSuccess = { outMap ->
                dispatchToUiThreadIfActive(activity::runOnUiThread, isDisposedProvider) {
                    result.success(outMap)
                }
            },
            onError = { err ->
                dispatchToUiThreadIfActive(activity::runOnUiThread, isDisposedProvider) {
                    val errorCode = (err as? CameraPluginException)?.code ?: CameraErrorCode.CAPTURE_FAILED
                    result.error(
                        errorCode,
                        "Video development failed: ${err.message}",
                        null,
                    )
                }
            },
        )
    }

    data class ParsedAutoExposureLimits(
        val minExposureTimeNs: Long,
        val maxExposureTimeNs: Long,
        val minIso: Int,
        val maxIso: Int,
    )

    fun parseAutoExposureLimits(call: MethodCall): ParsedAutoExposureLimits {
        val rawMinExpNs = (call.argument<Number>(CameraArg.MIN_EXPOSURE_TIME_NS)?.toLong() ?: 0L).coerceAtLeast(0L)
        val rawMaxExpNs = (call.argument<Number>(CameraArg.MAX_EXPOSURE_TIME_NS)?.toLong() ?: 0L).coerceAtLeast(0L)
        val minIso = (call.argument<Number>(CameraArg.MIN_ISO)?.toInt() ?: 0).coerceAtLeast(0)
        val maxIso = (call.argument<Number>(CameraArg.MAX_ISO)?.toInt() ?: 0).coerceAtLeast(0)
        val slowestShutterSeconds = call.argument<Number>(CameraArg.SLOWEST_SHUTTER_SECONDS)?.toDouble() ?: 0.0
        val fastestShutterSeconds = call.argument<Number>(CameraArg.FASTEST_SHUTTER_SECONDS)?.toDouble() ?: 0.0
        val enforceReciprocalShutter = call.argument<Boolean>(CameraArg.ENFORCE_RECIPROCAL_SHUTTER) ?: false
        val reciprocalSafetyFactor = call.argument<Number>(CameraArg.RECIPROCAL_SAFETY_FACTOR)?.toDouble()
            ?: DEFAULT_RECIPROCAL_SAFETY_FACTOR
        val effectiveFocalLengthMm = call.argument<Number>(CameraArg.EFFECTIVE_FOCAL_LENGTH_MM)?.toDouble() ?: 0.0
        val (minExpNs, maxExpNs) = resolveAutoExposureLimitExposureNanos(
            minExposureTimeNs = rawMinExpNs,
            maxExposureTimeNs = rawMaxExpNs,
            slowestShutterSeconds = slowestShutterSeconds,
            fastestShutterSeconds = fastestShutterSeconds,
            enforceReciprocalShutter = enforceReciprocalShutter,
            reciprocalSafetyFactor = reciprocalSafetyFactor,
            effectiveFocalLengthMm = effectiveFocalLengthMm,
        )
        return ParsedAutoExposureLimits(minExpNs, maxExpNs, minIso, maxIso)
    }

    fun dispatchFocusMeteringPointCall(
        tag: String,
        activity: Activity,
        controlExecutor: ExecutorService,
        call: MethodCall,
        result: MethodChannel.Result,
        isDisposedProvider: () -> Boolean,
        activeSessionProvider: () -> ActiveCameraSession?,
    ) {
        if (isDisposedProvider()) {
            return
        }
        try {
            controlExecutor.execute {
                if (isDisposedProvider()) {
                    return@execute
                }
                try {
                    val active = activeSessionProvider()?.takeUnless { it.isClosed }
                        ?: throw CameraPluginException.NotActive()
                    active.setFocusMeteringPoint(
                        normX = call.requireDoubleArg(CameraArg.NORM_X),
                        normY = call.requireDoubleArg(CameraArg.NORM_Y),
                        sensorLeft = call.requireIntArg(CameraArg.SENSOR_LEFT),
                        sensorTop = call.requireIntArg(CameraArg.SENSOR_TOP),
                        sensorRight = call.requireIntArg(CameraArg.SENSOR_RIGHT),
                        sensorBottom = call.requireIntArg(CameraArg.SENSOR_BOTTOM),
                        continuousTracking = call.argument<Boolean>(CameraArg.CONTINUOUS_TRACKING) ?: false,
                    ) { converged ->
                        dispatchToUiThreadIfActive(activity::runOnUiThread, isDisposedProvider) {
                            result.success(converged)
                        }
                    }
                } catch (err: Throwable) {
                    reportResultErrorOnUiThread(tag, activity, result, err, isDisposedProvider)
                }
            }
        } catch (err: RejectedExecutionException) {
            Log.w(tag, "Control executor rejected setFocusMeteringPoint", err)
            dispatchToUiThreadIfActive(activity::runOnUiThread, isDisposedProvider) {
                result.error(CameraErrorCode.CAPTURE_FAILED, "Camera plugin is shutting down", null)
            }
        }
    }

    fun dispatchHardwareKeyEvent(
        tag: String,
        activity: Activity,
        controlChannel: MethodChannel,
        controlExecutor: ExecutorService,
        keyCode: Int,
        event: KeyEvent?,
        enabled: Boolean,
        nowElapsedMs: Long,
        lastTriggerMs: java.util.concurrent.atomic.AtomicLong,
        isDisposedProvider: () -> Boolean,
        activeSessionProvider: () -> ActiveCameraSession?,
    ): Boolean {
        val action = event?.action ?: KeyEvent.ACTION_DOWN
        val repeatCount = event?.repeatCount ?: 0
        val decision = resolveHardwareKeyEvent(keyCode, action, repeatCount, enabled)
        val dispatch = decision.dispatchAction
        if (dispatch != null && !isDisposedProvider()) {
            if (dispatch == HardwareKeyAction.CANCEL_HALF_PRESS) {
                runCatching {
                    controlExecutor.execute {
                        if (!isDisposedProvider()) {
                            val active = activeSessionProvider()
                            if (active != null && !active.isClosed && !active.isShutterCapturePending) {
                                active.cancelShutterHalfPress()
                            }
                        }
                    }
                }.onFailure { err -> Log.d(tag, "Hardware half-press cancel skipped: ${err.message}") }
            }
            val shouldSend = if (dispatch == HardwareKeyAction.TRIGGER_SHUTTER) {
                val prevMs = lastTriggerMs.get()
                if (shouldDispatchHardwareShutter(HardwareShutterActionWire.TRIGGER_SHUTTER, nowElapsedMs, prevMs)) {
                    lastTriggerMs.compareAndSet(prevMs, nowElapsedMs)
                } else {
                    false
                }
            } else {
                true
            }
            if (shouldSend) {
                dispatchToUiThreadIfActive(activity::runOnUiThread, isDisposedProvider) {
                    controlChannel.invokeMethod(
                        CameraMethod.ON_HARDWARE_SHUTTER_EVENT,
                        mapOf(CameraArg.SHUTTER_ACTION to dispatch.wire),
                    )
                }
            }
        }
        return decision.consumed
    }

    fun resolveAutoExposureLimitExposureNanos(
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        slowestShutterSeconds: Double,
        fastestShutterSeconds: Double,
        enforceReciprocalShutter: Boolean,
        reciprocalSafetyFactor: Double,
        effectiveFocalLengthMm: Double,
    ): Pair<Long, Long> {
        FilmicNativePreviewBridge.requireNativeAvailable()
        val pair = FilmicNativePreviewBridge.resolveAutoExposureLimitExposureNanosNative(
            minExposureTimeNs, maxExposureTimeNs,
            slowestShutterSeconds, fastestShutterSeconds,
            enforceReciprocalShutter, reciprocalSafetyFactor, effectiveFocalLengthMm,
        )
        return pair[0] to pair[1]
    }

    internal fun resolveHardwareKeyEvent(
        keyCode: Int,
        action: Int,
        repeatCount: Int,
        enabled: Boolean,
    ): HardwareKeyEventResolution {
        if (!enabled) {
            return HardwareKeyEventResolution(consumed = false)
        }
        val isDown = action == KeyEvent.ACTION_DOWN
        val isUp = action == KeyEvent.ACTION_UP
        if (!isDown && !isUp) {
            return HardwareKeyEventResolution(consumed = false)
        }
        return when (keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP,
            KeyEvent.KEYCODE_VOLUME_DOWN,
            KeyEvent.KEYCODE_CAMERA -> HardwareKeyEventResolution(
                consumed = true,
                dispatchAction = if (isDown && repeatCount == 0) HardwareKeyAction.TRIGGER_SHUTTER else null,
            )
            KeyEvent.KEYCODE_FOCUS -> HardwareKeyEventResolution(
                consumed = true,
                dispatchAction = when {
                    isDown && repeatCount == 0 -> HardwareKeyAction.HALF_PRESS_FOCUS
                    isUp -> HardwareKeyAction.CANCEL_HALF_PRESS
                    else -> null
                },
            )
            else -> HardwareKeyEventResolution(consumed = false)
        }
    }

    fun resolveHardwareKeyAction(
        keyCode: Int,
        action: Int,
        repeatCount: Int,
        enabled: Boolean,
    ): HardwareKeyDecision = resolveHardwareKeyEvent(
        keyCode = keyCode,
        action = action,
        repeatCount = repeatCount,
        enabled = enabled,
    ).toChannelDecision()

    /** Minimum elapsed interval between hardware `TRIGGER_SHUTTER` dispatches. */
    const val HARDWARE_SHUTTER_DEBOUNCE_MS = 200L

    /**
     * Guards `TRIGGER_SHUTTER` against double-fires within [HARDWARE_SHUTTER_DEBOUNCE_MS] (for
     * example from a bouncing volume rocker or duplicate key event delivery).
     */
    fun shouldDispatchHardwareShutter(
        action: HardwareShutterActionWire,
        nowElapsedMs: Long,
        lastTriggerElapsedMs: Long,
    ): Boolean {
        if (action != HardwareShutterActionWire.TRIGGER_SHUTTER) {
            return true
        }
        return lastTriggerElapsedMs < 0L || (nowElapsedMs - lastTriggerElapsedMs) >= HARDWARE_SHUTTER_DEBOUNCE_MS
    }

    fun isTransientScreenOffCameraError(
        isScreenInteractive: Boolean,
        activityStopped: Boolean,
        isPolicyCameraDisabled: Boolean,
        errorMessage: String?,
    ): Boolean {
        if (isPolicyCameraDisabled) {
            return false
        }
        if (!isScreenInteractive || activityStopped) {
            return true
        }
        val msg = errorMessage ?: return false
        return msg.contains("error 3") || msg.contains("CAMERA_DISABLED", ignoreCase = true)
    }

    /** Base delay between automatic camera reopen attempts while the screen is interactive. */
    const val SELF_HEAL_BASE_RETRY_INTERVAL_MS = 350L

    /** Consecutive failed reopen attempts (while interactive) before the failure is surfaced to Dart. */
    const val MAX_SELF_HEAL_FAILURES = 4

    private const val MAX_SELF_HEAL_BACKOFF_SHIFT = 3

    /**
     * Exponential backoff between automatic reopen attempts: `350, 700, 1400, 2800 ms`, so a
     * camera that is genuinely unavailable (held by another app, HAL fault) is not hammered.
     */
    fun selfHealRetryIntervalMs(consecutiveFailures: Int): Long =
        SELF_HEAL_BASE_RETRY_INTERVAL_MS shl consecutiveFailures.coerceIn(0, MAX_SELF_HEAL_BACKOFF_SHIFT)

    /**
     * `true` once reopen attempts have failed [MAX_SELF_HEAL_FAILURES] times in a row while the
     * screen was interactive: stop retrying silently and report the error so the viewfinder shows
     * "camera unavailable" instead of a frozen frame.
     */
    fun shouldSurfaceSelfHealFailure(consecutiveFailures: Int): Boolean =
        consecutiveFailures >= MAX_SELF_HEAL_FAILURES
}
