package co.dmnk.filmic

import android.app.Activity
import android.content.Context
import android.content.pm.ApplicationInfo
import android.hardware.camera2.CameraManager
import android.os.Handler
import android.os.Build
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Log
import android.util.Size
import android.view.KeyEvent
import android.view.Surface
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.view.TextureRegistry
import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * Android Camera2 bridge for the Flutter Filmic studio.
 *
 * - Preview (`S1`): streams graded preview frames via `PREVIEW_RENDER_MODE_ENGINE_FRAME_STREAM`.
 * - Full-resolution capture (`S2`, `S6`): largest `RAW_SENSOR`/`RAW10`/`RAW12` stream (unbinned
 *   `SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION` on API 31+ quad-Bayer sensors) via
 *   [RawDngWriter] (native Rust `sensor_dng`), else the largest `JPEG`
 *   stream. Supports half-press AF lock + ZSL release (`S6`).
 * - System library (`S6`): writes JPEG + DNG with identical basename into
 *   `DCIM/Filmic` via [SystemMediaStoreWriter] on [mediaStoreExecutor].
 * - Gravity on [CameraChannelContract.ORIENTATION_CHANNEL] ([GravityStreamHandler]).
 */
class FilmicHardwareCameraPlugin(
    private val activity: Activity,
    messenger: BinaryMessenger,
    textureRegistry: TextureRegistry? = null,
) : MethodChannel.MethodCallHandler {

    constructor(
        activity: Activity,
        flutterPluginBinding: FlutterPlugin.FlutterPluginBinding,
    ) : this(
        activity = activity,
        messenger = flutterPluginBinding.binaryMessenger,
        textureRegistry = flutterPluginBinding.textureRegistry,
    )

    internal val isThermalThrottled = AtomicBoolean(false)

    private val previewTransformCoordinator = PreviewTransformCoordinator(
        initialDisplayRotationDegrees = queryDisplayRotationDegrees(),
        initialDisplayConfigKey = PreviewTransformCoordinator.UNCOMMITTED_DISPLAY_CONFIG_KEY,
    )

    private val vulkanPreviewSink: FilmicVulkanPreviewSink = FilmicVulkanPreviewSink(
        asyncPresent = true,
        isThermalThrottled = isThermalThrottled,
        onFallbackToEngineStream = {
            if (!isDisposed) {
                runCatching { controlExecutor.execute { androidPreviewTexture.unregister() } }
                    .onFailure { err -> Log.w(TAG, "Vulkan fallback texture unregister failed: ${err.message}") }
            }
        },
    )

    private val androidPreviewTexture = FilmicAndroidPreviewTexture(
        activity = activity,
        textureRegistry = textureRegistry,
        beforeSurfaceRelease = { vulkanPreviewSink.detach() },
        beforeSurfaceResize = { vulkanPreviewSink.suspendForResize() },
        onSurfaceCleanedUp = {
            if (!isDisposed) {
                stopVideoAndCloseSessionOnControl("texture-surface-cleanup")
            }
        },
        onSurfaceRestored = {
            if (!isDisposed &&
                selfHealCoordinator.streamDesiredByDart &&
                activeSession == null &&
                !selfHealCoordinator.activityStopped &&
                isScreenInteractive
            ) {
                scheduleStreamSelfHealIfNeeded()
            }
        },
    )

    private val channel = MethodChannel(messenger, CameraChannelContract.METHOD_CHANNEL)
    private val controlChannel = MethodChannel(messenger, CameraChannelContract.CONTROL_CHANNEL)
    private val gravityStreamHandler = GravityStreamHandler(
        context = activity,
        displayRotationDegreesProvider = { previewTransformCoordinator.latestDisplayRotationDegrees },
    )
    private val orientationChannel = EventChannel(messenger, CameraChannelContract.ORIENTATION_CHANNEL)

    private val cameraManager: CameraManager? =
        activity.getSystemService(Context.CAMERA_SERVICE) as? CameraManager
    private val powerManager: android.os.PowerManager? =
        activity.getSystemService(Context.POWER_SERVICE) as? android.os.PowerManager
    private val devicePolicyManager: android.app.admin.DevicePolicyManager? =
        activity.getSystemService(Context.DEVICE_POLICY_SERVICE) as? android.app.admin.DevicePolicyManager

    private val isScreenInteractive: Boolean
        get() = powerManager?.isInteractive ?: true

    private val isPolicyCameraDisabled: Boolean
        get() = runCatching { devicePolicyManager?.getCameraDisabled(null) == true }
            .onFailure { err -> Log.w(TAG, "getCameraDisabled query failed: ${err.message}", err) }
            .getOrDefault(false)

    private val cameraThread = HandlerThread(
        CAMERA_THREAD_NAME,
        android.os.Process.THREAD_PRIORITY_DISPLAY,
    ).apply { start() }
    private val cameraHandler = Handler(cameraThread.looper)
    private val controlExecutor: ExecutorService = Executors.newSingleThreadExecutor()
    private val captureQueue = LinkedBlockingQueue<Runnable>()
    private val captureExecutor: ExecutorService = ThreadPoolExecutor(
        1,
        1,
        0L,
        TimeUnit.MILLISECONDS,
        captureQueue,
    ) { runnable ->
        Thread(runnable, CAPTURE_THREAD_NAME).apply { priority = Thread.MAX_PRIORITY }
    }
    private val mediaStoreExecutor: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, MEDIA_STORE_THREAD_NAME)
    }
    private val videoScrubExecutor: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, VIDEO_SCRUB_THREAD_NAME).apply { isDaemon = true }
    }
    private val texturePrepExecutor: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, TEXTURE_PREP_THREAD_NAME).apply { isDaemon = true }
    }

    internal val isBusyRecordingOrCapturing: Boolean
        get() = videoRecordingSession.isRecording ||
            activeSession?.isShutterCapturePending == true ||
            captureQueue.isNotEmpty()

    private fun emitPreviewTextureChanged(
        renderMode: PreviewRenderModeWire,
        textureId: Long?,
        width: Int?,
        height: Int?,
    ) = previewTransformCoordinator.dispatchPreviewTextureChanged(
        activity = activity,
        controlChannel = controlChannel,
        isDisposedProvider = { isDisposed },
        renderMode = renderMode,
        textureId = textureId,
        width = width,
        height = height,
    )

    private fun queryDisplayRotationDegrees(): Int =
        PreviewTransformCoordinator.queryActivityDisplayRotationDegrees(activity)

    private fun queryDisplayConfigKey(rotationDegrees: Int): Long =
        PreviewTransformCoordinator.queryActivityDisplayConfigKey(activity, rotationDegrees)

    private fun syncDisplayRotationFromActivity(triggerRefreshIfChanged: Boolean = true): Int {
        val nextRotation = queryDisplayRotationDegrees()
        if (previewTransformCoordinator.syncObservedDisplayRotation(nextRotation)) {
            gravityStreamHandler.notifyDisplayRotationChanged(nextRotation)
            if (triggerRefreshIfChanged) {
                onDisplayOrConfigurationChanged()
            }
        }
        return nextRotation
    }

    private fun reconcilePendingDisplayConfigOnControl() =
        previewTransformCoordinator.reconcilePendingDisplayConfig(
            activity = activity,
            isDisposed = isDisposed,
            isCameraOwner = isCameraOwner,
            isSurfaceRecording = videoRecordingSession.isSurfaceRecording,
            activeSession = activeSession,
            lensAndHlgCoordinator = lensAndHlgCoordinator,
            previewFramePump = previewFramePump,
        )

    fun onDisplayOrConfigurationChanged() =
        previewTransformCoordinator.handleDisplayOrConfigurationChanged(
            activity = activity,
            isDisposedProvider = { isDisposed },
            isCameraOwnerProvider = { isCameraOwner },
            isSurfaceRecordingProvider = { videoRecordingSession.isSurfaceRecording },
            activeSessionProvider = { activeSession },
            cameraManager = cameraManager,
            controlExecutor = controlExecutor,
            gravityStreamHandler = gravityStreamHandler,
            lensAndHlgCoordinator = lensAndHlgCoordinator,
            previewFramePump = previewFramePump,
        )

    private val physicalAvailabilityCallback: CameraManager.AvailabilityCallback? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            object : CameraManager.AvailabilityCallback() {
                override fun onPhysicalCameraAvailable(cameraId: String, physicalCameraId: String) {
                    CameraSelector.setPhysicalCameraAvailability(cameraId, physicalCameraId, available = true)
                }

                override fun onPhysicalCameraUnavailable(cameraId: String, physicalCameraId: String) {
                    CameraSelector.setPhysicalCameraAvailability(cameraId, physicalCameraId, available = false)
                    val active = activeSession
                    if (!isDisposed &&
                        active != null &&
                        !active.isClosed &&
                        active.selection.lensFacing == LensFacingWire.FRONT &&
                        active.selection.openableCameraId == cameraId &&
                        active.selection.cameraId == physicalCameraId
                    ) {
                        runCatching {
                            controlExecutor.execute {
                                if (!isDisposed && isCameraOwner && !videoRecordingSession.isSurfaceRecording) {
                                    val mgr = cameraManager ?: return@execute
                                    val cur = activeSession ?: return@execute
                                    if (!cur.isClosed && cur.selection.cameraId == physicalCameraId) {
                                        val nextFront = runCatching {
                                            CameraSelector.select(mgr, LensFacingWire.FRONT)
                                        }.onFailure { err ->
                                            Log.d(TAG, "Fold posture front lookup failed: ${err.message}", err)
                                        }.getOrNull() ?: return@execute
                                        if (nextFront.cameraId != physicalCameraId) {
                                            Log.i(
                                                TAG,
                                                "Fold posture switched active front sensor $physicalCameraId -> ${nextFront.cameraId}",
                                            )
                                            lensAndHlgCoordinator.selectPhysicalCamera(nextFront.cameraId)
                                        }
                                    }
                                }
                            }
                        }.onFailure { err ->
                            Log.d(TAG, "Fold posture front-camera refresh skipped: ${err.message}")
                        }
                    }
                }
            }
        } else {
            null
        }

    private val thermalPressureMonitor = FilmicThermalPressureMonitor.createForPowerManager(
        powerManager = powerManager,
        isThermalThrottled = isThermalThrottled,
        postOnUiThread = activity::runOnUiThread,
        isDisposedProvider = { isDisposed },
        emitControlMethod = { method, payload -> controlChannel.invokeMethod(method, payload) },
        onThermalThrottledChanged = { activeSession?.refreshPreviewForThermalChange() },
    )

    private val captureCache = CaptureCache(activity.cacheDir)
    private val rollVideosDirectory = File(activity.filesDir, ROLL_VIDEOS_SUBPATH)
    private val videoDevelopSearchDirs: List<File>
        get() = listOf(rollVideosDirectory, captureCache.directory)
    private val stillCapture = StillCapture(
        handler = cameraHandler,
        cache = captureCache,
        hasQueuedCaptureProvider = { captureQueue.isNotEmpty() },
    )
    private val videoRecordingSession =
        VideoRecordingSession(activity.cacheDir, File(activity.applicationInfo.dataDir))
    private val mediaStoreWriter = SystemMediaStoreWriter(activity)

    /** Written on [controlExecutor], read on the platform thread during preview polling. */
    @Volatile
    private var activeSession: ActiveCameraSession? = null
    private val captureSessionLock = Any()

    @Volatile
    private var isDisposed = false

    @Volatile
    internal var hardwareShutterEnabled: Boolean = true

    private val lastHardwareShutterTriggerMs = AtomicLong(NO_SHUTTER_TRIGGER_MS)
    private val sessionGeneration = AtomicLong(0L)
    private val selfHealCoordinator = CameraStreamSelfHealCoordinator(TAG)
    private val permissionCoordinator = FilmicPermissionCoordinator(activity)
    private val gpsTracker = FilmicGpsLocationTracker(
        activity = activity,
        isOtherPermissionDialogActive = permissionCoordinator::hasPendingPermissionDialog,
    )
    private val isDebuggable: Boolean =
        (activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
    private val previewFramePump = FilmicPreviewFramePump(isDebuggable, videoRecordingSession, vulkanPreviewSink)
    private val lensAndHlgCoordinator = HardwareCameraLensAndHlgSwitchCoordinator(
        tag = TAG,
        cameraManager = cameraManager,
        videoRecordingSession = videoRecordingSession,
        selfHealCoordinator = selfHealCoordinator,
        androidPreviewTexture = androidPreviewTexture,
        vulkanPreviewSink = vulkanPreviewSink,
        activeSessionProvider = { activeSession },
        closeActiveSession = ::closeActiveSession,
        startLiveStream = { size, facing ->
            startLiveStream(size, facing, selfHealCoordinator.lastRequestedRenderMode)
        },
        openSessionWithSelection = { mgr, sel, size, surface, hlgTarget ->
            openSessionWithSelection(mgr, sel, size, surface, hlgTarget)
        },
        switchSessionOnOpenDevice = { previous, sel, size ->
            switchSessionOnOpenDevice(previous, sel, size)
        },
        runOnControl = ::runOnControl,
        dispatchFocusMeteringPoint = ::dispatchFocusMeteringPoint,
        setHardwareShutterEnabled = { enabled -> hardwareShutterEnabled = enabled },
        setQrScannerEnabled = { enabled -> previewFramePump.setQrScannerEnabled(enabled) },
        displayRotationDegreesProvider = { previewTransformCoordinator.latestDisplayRotationDegrees },
        texturePrepExecutor = texturePrepExecutor,
        previewTransformCoordinator = previewTransformCoordinator,
        onPreviewTextureChanged = ::emitPreviewTextureChanged,
    )
    private val videoAndLibraryHandler = HardwareCameraVideoAndLibraryHandler(
        tag = TAG,
        activity = activity,
        permissionCoordinator = permissionCoordinator,
        videoRecordingSession = videoRecordingSession,
        mediaStoreWriter = mediaStoreWriter,
        videoDevelopSearchDirsProvider = { videoDevelopSearchDirs },
        activeSessionProvider = { activeSession },
        closeActiveSession = ::closeActiveSession,
        onSurfaceRecordingStopped = {
            lensAndHlgCoordinator.reconcilePhysicalLensAfterSurfaceStop()
            reconcilePendingDisplayConfigOnControl()
        },
        onSurfacePreviewSourceChanged = { sel, previewTarget, p010Size ->
            if (lensAndHlgCoordinator.refreshPreviewTextureForSourceSize(sel, previewTarget, p010Size)) {
                previewFramePump.clearSnapshots()
            }
        },
        displayRotationDegreesProvider = { syncDisplayRotationFromActivity() },
        runOnLane = ::runOnLane,
        isDisposedProvider = { isDisposed },
    )

    init {
        // Register channel handlers, thermal/availability callbacks, and background startup work
        // strictly after every `val` coordinator is initialized so neither Flutter nor Camera2
        // callbacks can observe partially-constructed fields.
        channel.setMethodCallHandler(this)
        controlChannel.setMethodCallHandler(this)
        orientationChannel.setStreamHandler(gravityStreamHandler)
        claimCameraOwnership(this)
        thermalPressureMonitor.attach()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            physicalAvailabilityCallback?.let { cb ->
                runCatching { cameraManager?.registerAvailabilityCallback(cb, cameraHandler) }
                    .onFailure { err -> Log.d(TAG, "Camera availability callback registration skipped: ${err.message}") }
            }
        }
        controlExecutor.execute {
            runCatching {
                if (FilmicNativePreviewBridge.isAvailable) {
                    FilmicNativePreviewBridge.syncNativeStageLoggingFromLogcat()
                }
            }.onFailure { Log.d(TAG, "Native bridge warm-up skipped: ${it.message}") }
            if (activity.checkSelfPermission(android.Manifest.permission.CAMERA) ==
                android.content.pm.PackageManager.PERMISSION_GRANTED
            ) {
                cameraManager?.let { mgr ->
                    runCatching { CameraSelector.select(mgr, LensFacingWire.BACK) }
                        .onFailure { Log.d(TAG, "CameraSelector BACK warm-up skipped: ${it.message}") }
                    runCatching { CameraSelector.select(mgr, LensFacingWire.FRONT) }
                        .onFailure { Log.d(TAG, "CameraSelector FRONT warm-up skipped: ${it.message}") }
                }
            }
        }
        val appFilesDir = activity.filesDir
        val appCacheDir = activity.cacheDir
        val startupCutoffMs = System.currentTimeMillis()
        mediaStoreExecutor.execute {
            runCatching {
                val activePaths = FilmicVideoDevelopService.activeFilePaths() +
                    videoRecordingSession.activeFilePaths()
                val swept = VideoStorageGuard.sweepPluginOrphans(
                    filesDir = appFilesDir,
                    cacheDir = appCacheDir,
                    activePaths = activePaths,
                    nowMs = System.currentTimeMillis(),
                    maxModifiedEpochMs = startupCutoffMs,
                )
                if (swept > 0) {
                    Log.i(TAG, "Swept $swept orphan temporary capture file(s) at startup")
                }
            }.onFailure { err ->
                Log.w(TAG, "Startup orphan temp sweep failed: ${err.message}", err)
            }
        }
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (isDisposed) {
            result.error(CameraErrorCode.CAMERA_NOT_ACTIVE, "Camera plugin is disposed", null)
            return
        }
        if (call.method == CameraMethod.OPEN_APP_SETTINGS) {
            result.success(FilmicPermissionCoordinator.openAppSettings(activity))
            return
        }
        if (handlePreviewMethods(call, result)) return
        if (handleCaptureMethods(call, result)) return
        if (videoAndLibraryHandler.handleLibraryCall(call, result)) return
        if (videoAndLibraryHandler.handleVideoCall(call, result)) return
        if (lensAndHlgCoordinator.handleControlSettings(call, result)) return
        if (handleLocationMethods(call, result)) return
        result.notImplemented()
    }

    private fun handlePreviewMethods(call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            CameraMethod.PROBE_CAPABILITIES -> {
                runOnControl(result) {
                    lensAndHlgCoordinator.probeCapabilities(
                        LensFacingWire.fromWire(call.requireArg(CameraArg.LENS_FACING)),
                    )
                }
                return true
            }
            CameraMethod.START_LIVE_STREAM -> {
                val targetSize = Size(call.requireArg(CameraArg.WIDTH), call.requireArg(CameraArg.HEIGHT))
                val facing = LensFacingWire.fromWire(call.requireArg(CameraArg.LENS_FACING))
                val requestedRenderMode = PreviewRenderModeWire.fromWireOrDefault(
                    call.argument<String>(CameraKey.PREVIEW_RENDER_MODE),
                )
                permissionCoordinator.whenCameraDecided { granted ->
                    runOnControl(result) {
                        if (!granted) {
                            throw CameraPluginException.PermissionRequired()
                        }
                        selfHealCoordinator.resetBudget()
                        StartupTrace.mark("camera stream requested")
                        startLiveStream(targetSize, facing, requestedRenderMode).also {
                            StartupTrace.mark("camera session opened")
                        }
                    }
                }
                return true
            }
            CameraMethod.POLL_PREVIEW_FRAME -> {
                selfHealCoordinator.consumePendingDisconnectReason()?.let { disconnectReason ->
                    result.error(CameraErrorCode.CAMERA_OPEN_FAILED, disconnectReason, null)
                    return true
                }
                val active = activeSession
                if ((active == null || active.isClosed) &&
                    selfHealCoordinator.streamDesiredByDart &&
                    !selfHealCoordinator.activityStopped &&
                    isScreenInteractive
                ) {
                    scheduleStreamSelfHealIfNeeded()
                }
                val preferFullRate = call.argument<Boolean>(CameraArg.PREFER_FULL_RATE) == true
                val (liveRenderMode, liveTextureId, liveTexDims) = currentLivePreviewTextureState()
                result.success(
                    previewFramePump.pollFrameMap(
                        active = active?.takeUnless { it.isClosed },
                        previewRenderMode = liveRenderMode,
                        previewTextureId = liveTextureId,
                        previewTextureWidth = liveTexDims?.first,
                        previewTextureHeight = liveTexDims?.second,
                        preferFullRate = preferFullRate,
                    ),
                )
                return true
            }
            CameraMethod.STOP_LIVE_STREAM -> {
                selfHealCoordinator.markStreamStopped()
                runOnControl(result) {
                    stopVideoAndCloseSession()
                    true
                }
                return true
            }
            else -> return false
        }
    }

    private fun handleCaptureMethods(call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            CameraMethod.CAPTURE_STILL_PHOTO -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    executeLockedStillCapture(call, zslRelease = false)
                }
                return true
            }
            CameraMethod.PREPARE_SHUTTER_HALF_PRESS -> {
                runOnControl(result) {
                    val active = activeSession ?: return@runOnControl false
                    if (active.isClosed || active.isShutterCapturePending) {
                        return@runOnControl false
                    }
                    active.prepareShutterHalfPress()
                }
                return true
            }
            CameraMethod.CANCEL_SHUTTER_HALF_PRESS -> {
                runOnControl(result) {
                    val active = activeSession ?: return@runOnControl false
                    if (active.isClosed || active.isShutterCapturePending) {
                        return@runOnControl false
                    }
                    active.cancelShutterHalfPress()
                }
                return true
            }
            CameraMethod.RELEASE_SHUTTER_FROM_ZSL_RING -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    executeLockedStillCapture(call, zslRelease = true)
                }
                return true
            }
            else -> return false
        }
    }

    private fun executeLockedStillCapture(call: MethodCall, zslRelease: Boolean): Map<String, Any?> =
        synchronized(captureSessionLock) {
            val active = activeSession?.takeUnless { it.isClosed }
                ?: throw CameraPluginException.NotActive()
            FilmicNativePreviewBridge.syncNativeStageLoggingFromLogcat()
            try {
                val displayRotationDegrees = syncDisplayRotationFromActivity()
                val baseRequest = parseStillRequest(call)
                val deviceOrientationDegrees =
                    call.argument<Number>(CameraArg.ORIENTATION_DEGREES)?.toInt()
                        ?: gravityStreamHandler.latestDeviceOrientationDegrees
                val resolvedOrientation = HardwareCameraPluginRules.resolveStillTiffOrientation(
                    sensorOrientationDegrees = active.selection.sensorOrientationDegrees,
                    lensFacing = active.selection.lensFacing,
                    deviceOrientationDegrees = deviceOrientationDegrees,
                    displayRotationDegrees = displayRotationDegrees,
                )
                val request = baseRequest.copy(orientation = resolvedOrientation)
                val payload = if (zslRelease) {
                    stillCapture.releaseFromZslRing(active, request)
                } else {
                    stillCapture.capture(active, request)
                }
                payload.copy(displayRotationDegrees = displayRotationDegrees).toChannelMap()
            } catch (err: Throwable) {
                if (active.isShutterCapturePending) {
                    FilmicNativePreviewBridge.setStillCaptureActive(false)
                    active.clearShutterCapturePending()
                }
                throw err
            }
        }

    fun handleHardwareKeyEvent(keyCode: Int, event: KeyEvent?): Boolean =
        HardwareCameraPluginRules.dispatchHardwareKeyEvent(
            tag = TAG,
            activity = activity,
            controlChannel = controlChannel,
            controlExecutor = controlExecutor,
            keyCode = keyCode,
            event = event,
            enabled = hardwareShutterEnabled,
            nowElapsedMs = SystemClock.elapsedRealtime(),
            lastTriggerMs = lastHardwareShutterTriggerMs,
            isDisposedProvider = { isDisposed },
            activeSessionProvider = { activeSession },
        )

    private fun dispatchFocusMeteringPoint(call: MethodCall, result: MethodChannel.Result) =
        HardwareCameraPluginRules.dispatchFocusMeteringPointCall(
            tag = TAG,
            activity = activity,
            controlExecutor = controlExecutor,
            call = call,
            result = result,
            isDisposedProvider = { isDisposed },
            activeSessionProvider = { activeSession },
        )

    private fun handleLocationMethods(call: MethodCall, result: MethodChannel.Result): Boolean =
        HardwareCameraPluginRules.handleLocationMethodCall(
            call = call,
            result = result,
            gpsTracker = gpsTracker,
            runOnControl = ::runOnControl,
        )

    private fun parseStillRequest(call: MethodCall) = HardwareCameraPluginRules.parseStillRequest(
        call = call,
        duringVideoRecording = videoRecordingSession.isRecording,
    )

    private fun startLiveStream(
        previewSize: Size,
        facing: LensFacingWire,
        requestedRenderMode: PreviewRenderModeWire = PreviewRenderModeWire.ENGINE_FRAME_STREAM,
    ): Map<String, Any?> {
        if (!isCameraOwner) {
            Log.i(TAG, "Ignoring startLiveStream on a superseded plugin instance")
            return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                started = false,
                registered = null,
            )
        }
        selfHealCoordinator.markStreamDesired(previewSize, facing, requestedRenderMode)
        val currentActive = activeSession
        if (videoRecordingSession.isSurfaceRecording && currentActive != null) {
            if (facing != currentActive.selection.lensFacing) {
                cameraManager?.let { manager ->
                    val target = lensAndHlgCoordinator.resolveSelection(manager, facing)
                    lensAndHlgCoordinator.switchSurfaceCameraDevice(manager, currentActive, target)
                }
            }
            val activeTid = androidPreviewTexture.textureId
            val activeSurface = androidPreviewTexture.activeSurface()
            val activeDims = androidPreviewTexture.currentDimensions
            val registered = if (activeTid != null && activeSurface != null && vulkanPreviewSink.isVulkanGradedActive) {
                RegisteredPreviewTexture(
                    activeTid,
                    activeSurface,
                    activeDims?.first ?: previewSize.width,
                    activeDims?.second ?: previewSize.height,
                )
            } else {
                null
            }
            return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                started = true,
                registered = registered,
            )
        }
        val manager = cameraManager ?: throw CameraPluginException.NoCamera("CameraManager service unavailable")
        val selection = lensAndHlgCoordinator.resolveSelection(manager, facing)
        selfHealCoordinator.clearPendingDisconnectReason()
        val aspectTarget = HardwareCameraPluginRules.computeAspectPreviewTarget(
            negativeSize = selection.negativeSize,
            previewSize = previewSize,
        )
        val displayRotation = queryDisplayRotationDegrees()
        val displayConfigKey = queryDisplayConfigKey(displayRotation)
        previewTransformCoordinator.onDisplayConfigObserved(displayRotation, displayConfigKey)
        val effectiveRotationDegrees = HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            displayRotationDegrees = displayRotation,
            lensFacing = selection.lensFacing,
        )
        val (textureWidth, textureHeight) = HardwareCameraPluginRules.computeUprightTextureDimensions(
            negativeSize = selection.negativeSize,
            sensorOrientationDegrees = effectiveRotationDegrees,
            previewSize = previewSize,
        )
        val samePreviewLongEdge = currentActive != null &&
            maxOf(currentActive.previewTarget.width, currentActive.previewTarget.height) ==
            maxOf(aspectTarget.width, aspectTarget.height)
        if (currentActive != null &&
            !currentActive.isClosed &&
            isScreenInteractive &&
            currentActive.selection.cameraId == selection.cameraId &&
            samePreviewLongEdge
        ) {
            if (requestedRenderMode == PreviewRenderModeWire.FLUTTER_TEXTURE) {
                val activeTid = androidPreviewTexture.textureId
                val activeSurface = androidPreviewTexture.activeSurface()
                val currentTexDims = androidPreviewTexture.currentDimensions
                if (activeTid != null &&
                    activeSurface != null &&
                    vulkanPreviewSink.isVulkanGradedActive &&
                    currentTexDims != null &&
                    PreviewTransformCoordinator.isSwapchainAspectCompatible(
                        existingWidth = currentTexDims.first,
                        existingHeight = currentTexDims.second,
                        targetWidth = textureWidth,
                        targetHeight = textureHeight,
                    )
                ) {
                    previewTransformCoordinator.commitBoundSwapchainTransform(
                        swapchainWidth = currentTexDims.first,
                        swapchainHeight = currentTexDims.second,
                        displayRotationDegrees = displayRotation,
                    )
                    previewTransformCoordinator.commitDisplayConfigKey(displayConfigKey)
                    return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                        started = true,
                        registered = RegisteredPreviewTexture(
                            activeTid,
                            activeSurface,
                            currentTexDims.first,
                            currentTexDims.second,
                        ),
                    )
                }
                if (vulkanPreviewSink.isVulkanGradedActive || androidPreviewTexture.isRegistered) {
                    val resizedBinding = vulkanPreviewSink.preparePreviewTexture(
                        requestedRenderMode = requestedRenderMode,
                        width = textureWidth,
                        height = textureHeight,
                        previewTexture = androidPreviewTexture,
                    )
                    resizedBinding.registeredTexture?.let { reg ->
                        previewTransformCoordinator.commitBoundSwapchainTransform(
                            swapchainWidth = reg.width,
                            swapchainHeight = reg.height,
                            displayRotationDegrees = displayRotation,
                        )
                    } ?: previewTransformCoordinator.clearBoundSwapchain()
                    previewTransformCoordinator.commitDisplayConfigKey(displayConfigKey)
                    previewFramePump.clearSnapshots()
                    return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                        started = true,
                        registered = resizedBinding.registeredTexture,
                    )
                }
            } else if (!androidPreviewTexture.isRegistered && !vulkanPreviewSink.isVulkanGradedActive) {
                previewTransformCoordinator.syncUnboundRotation(displayRotation)
                previewTransformCoordinator.commitDisplayConfigKey(displayConfigKey)
                return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                    started = true,
                    registered = null,
                )
            }
        }
        val keepTextureForResize = requestedRenderMode == PreviewRenderModeWire.FLUTTER_TEXTURE
        closeActiveSession(releasePreviewTexture = !keepTextureForResize)
        if (!isScreenInteractive) {
            Log.i(TAG, "Deferring camera open while screen is non-interactive; will self-heal on wake")
            vulkanPreviewSink.detach()
            androidPreviewTexture.unregister()
            previewTransformCoordinator.clearBoundSwapchain()
            return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                started = true,
                registered = null,
            )
        }
        val textureBinding = vulkanPreviewSink.preparePreviewTexture(
            requestedRenderMode = requestedRenderMode,
            width = textureWidth,
            height = textureHeight,
            previewTexture = androidPreviewTexture,
        )
        textureBinding.registeredTexture?.let { reg ->
            previewTransformCoordinator.commitBoundSwapchainTransform(
                swapchainWidth = reg.width,
                swapchainHeight = reg.height,
                displayRotationDegrees = displayRotation,
            )
        } ?: previewTransformCoordinator.clearBoundSwapchain()
        try {
            openSessionWithRetry(manager, selection, aspectTarget, textureBinding.camera2PreviewSurface)
            previewTransformCoordinator.commitDisplayConfigKey(displayConfigKey)
            selfHealCoordinator.recordOpenSuccess()
        } catch (err: Throwable) {
            vulkanPreviewSink.detach()
            androidPreviewTexture.unregister()
            previewTransformCoordinator.clearBoundSwapchain()
            selfHealCoordinator.recordOpenFailure(err.message ?: err.toString())
            if (HardwareCameraPluginRules.isTransientScreenOffCameraError(
                    isScreenInteractive = isScreenInteractive,
                    activityStopped = selfHealCoordinator.activityStopped,
                    isPolicyCameraDisabled = isPolicyCameraDisabled,
                    errorMessage = err.message,
                )
            ) {
                Log.w(TAG, "Deferring transient camera open error (${err.message}); will self-heal on interactive poll")
                return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
                    started = true,
                    registered = null,
                )
            } else {
                throw err
            }
        }

        return FilmicAndroidPreviewTexture.buildStartLiveStreamPayload(
            started = true,
            registered = textureBinding.registeredTexture,
        )
    }

    private fun openSessionWithRetry(
        manager: CameraManager,
        selection: CameraSelection,
        previewSize: Size,
        previewSurface: Surface?,
    ) {
        try {
            openSessionWithSelection(manager, selection, previewSize, previewSurface)
        } catch (err: CameraPluginException.PermissionRequired) {
            throw err
        } catch (err: CameraPluginException.NoCamera) {
            throw err
        } catch (err: Throwable) {
            if (isDisposed || !isScreenInteractive || selfHealCoordinator.activityStopped || isPolicyCameraDisabled || !isCameraOwner) throw err
            Log.w(TAG, "Camera open failed (${err.message}); retrying once in ${OPEN_RETRY_DELAY_MS}ms")
            Thread.sleep(OPEN_RETRY_DELAY_MS)
            if (isDisposed || !isScreenInteractive || selfHealCoordinator.activityStopped || isPolicyCameraDisabled || !isCameraOwner) throw err
            closeActiveSession(releasePreviewTexture = false)
            openSessionWithSelection(manager, selection, previewSize, previewSurface)
        }
    }

    private fun buildPreviewFrameListener(
        selection: CameraSelection,
        previewSize: Size,
        cpuWidth: Int,
        cpuHeight: Int,
    ): android.media.ImageReader.OnImageAvailableListener = android.media.ImageReader.OnImageAvailableListener { reader ->
        previewFramePump.processReaderFrame(
            reader = reader,
            selection = selection,
            cpuWidth = cpuWidth,
            cpuHeight = cpuHeight,
            mirrorHorizontal = false,
            activeSessionProvider = { activeSession },
            pendingZoomFactor = lensAndHlgCoordinator.pendingZoomFactor,
            previewRotationDegreesProvider = {
                HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(
                    sensorOrientationDegrees = selection.sensorOrientationDegrees,
                    displayRotationDegrees = previewTransformCoordinator.activeTransformState.displayRotationDegrees,
                    lensFacing = selection.lensFacing,
                )
            },
            cpuDimensionsProvider = {
                val activeP010 = activeSession?.activeP010PreviewSize
                if (activeP010 != null) {
                    HardwareCameraPluginRules.computeClampedCpuPreviewDimensions(
                        negativeSize = activeP010,
                        sensorOrientationDegrees = selection.sensorOrientationDegrees,
                        previewSize = previewSize,
                    )
                } else {
                    cpuWidth to cpuHeight
                }
            },
        )
    }

    private fun applyActiveVideoRecordingState(session: ActiveCameraSession) {
        if (!videoRecordingSession.isRecording) return
        val fps = videoRecordingSession.activeFps
        val stabilizationMode = videoRecordingSession.activeStabilizationMode
        val lockedExposureNs = videoRecordingSession.activeLockedExposureTimeNs
        if (fps != null) {
            session.setVideoRecordingActive(
                active = true,
                fps = fps,
                stabilizationMode = stabilizationMode,
                lockedExposureTimeNs = lockedExposureNs,
            )
        } else {
            session.setVideoRecordingActive(
                active = true,
                stabilizationMode = stabilizationMode,
                lockedExposureTimeNs = lockedExposureNs,
            )
        }
    }

    private fun openSessionWithSelection(
        manager: CameraManager,
        selection: CameraSelection,
        previewSize: Size,
        previewSurface: Surface?,
        initialHlg10Target: Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>? = null,
    ) {
        val (cpuWidth, cpuHeight) = HardwareCameraPluginRules.computeClampedCpuPreviewDimensions(
            negativeSize = selection.negativeSize,
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            previewSize = previewSize,
        )
        previewFramePump.markSessionOpening()
        val generation = sessionGeneration.incrementAndGet()
        val openedSession = ActiveCameraSession.open(
            context = activity,
            manager = manager,
            selection = selection,
            previewTarget = previewSize,
            handler = cameraHandler,
            previewSurface = previewSurface,
            initialHlg10Target = initialHlg10Target,
            initialVideoStabilizationMode = videoRecordingSession.activeStabilizationMode,
            initialVideoLockedExposureTimeNs = videoRecordingSession.activeLockedExposureTimeNs,
            isThermalThrottledProvider = { isThermalThrottled.get() },
            onFatalDeviceError = { reason ->
                if (sessionGeneration.get() != generation) {
                    Log.i(TAG, "Ignoring fatal callback from superseded camera session ($reason)")
                } else {
                    activeSession = null
                    previewFramePump.clearSnapshots()
                    selfHealCoordinator.onFatalSessionLost(
                        reason = reason,
                        isPolicyCameraDisabled = isPolicyCameraDisabled,
                        isCameraOwner = isCameraOwner,
                    )
                }
            },
            previewListener = buildPreviewFrameListener(selection, previewSize, cpuWidth, cpuHeight),
        )
        lensAndHlgCoordinator.applyPendingControlsToSession(openedSession)
        applyActiveVideoRecordingState(openedSession)
        activeSession = openedSession
        reconcilePendingDisplayConfigOnControl()
    }

    private fun switchSessionOnOpenDevice(
        previous: ActiveCameraSession,
        selection: CameraSelection,
        previewSize: Size,
    ): Boolean = synchronized(captureSessionLock) {
        val (cpuWidth, cpuHeight) = HardwareCameraPluginRules.computeClampedCpuPreviewDimensions(
            negativeSize = selection.negativeSize,
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            previewSize = previewSize,
        )
        previewFramePump.reset()
        previewFramePump.markSessionOpening()
        return@synchronized runCatching {
            val replaced = previous.switchPhysicalLensOnOpenDevice(
                nextSelection = selection,
                nextPreviewTarget = previewSize,
                nextPreviewSurface = null,
                initialVideoStabilizationMode = videoRecordingSession.activeStabilizationMode,
                initialVideoLockedExposureTimeNs = videoRecordingSession.activeLockedExposureTimeNs,
                beforeStartReplacement = { vulkanPreviewSink.flushRetainedFrames() },
                nextPreviewListener = buildPreviewFrameListener(selection, previewSize, cpuWidth, cpuHeight),
            )
            lensAndHlgCoordinator.applyPendingControlsToSession(replaced)
            applyActiveVideoRecordingState(replaced)
            activeSession = replaced
            reconcilePendingDisplayConfigOnControl()
            true
        }.onFailure { err ->
            Log.w(TAG, "Fast same-device switch fallback to full reopen: ${err.message}")
        }.getOrDefault(false)
    }

    private fun closeActiveSession(releasePreviewTexture: Boolean = true) {
        synchronized(captureSessionLock) {
            sessionGeneration.incrementAndGet()
            if (releasePreviewTexture) vulkanPreviewSink.detach() else vulkanPreviewSink.flushRetainedFrames()
            activeSession?.close()
            activeSession = null
            previewFramePump.reset()
            if (releasePreviewTexture) {
                androidPreviewTexture.unregister()
                previewTransformCoordinator.clearBoundSwapchain()
            }
        }
    }

    private fun executorForLane(lane: CameraExecutionLane): ExecutorService = when (lane) {
        CameraExecutionLane.CONTROL -> controlExecutor
        CameraExecutionLane.STILL_CAPTURE -> captureExecutor
        CameraExecutionLane.MEDIA_STORE_IO -> mediaStoreExecutor
        CameraExecutionLane.VIDEO_SCRUB -> videoScrubExecutor
        CameraExecutionLane.VIDEO_DEVELOP_BG -> mediaStoreExecutor
    }

    private fun runOnLane(
        lane: CameraExecutionLane,
        result: MethodChannel.Result,
        block: () -> Any?,
    ) = HardwareCameraPluginRules.executeOnCameraExecutor(
        tag = TAG,
        activity = activity,
        executor = executorForLane(lane),
        result = result,
        isDisposedProvider = { isDisposed },
        block = block,
    )

    private fun runOnControl(result: MethodChannel.Result, block: () -> Any?) =
        runOnLane(CameraExecutionLane.CONTROL, result, block)

    private fun currentLivePreviewTextureState(): Triple<PreviewRenderModeWire, Long?, Pair<Int, Int>?> {
        val tid = androidPreviewTexture.textureId
        val dims = androidPreviewTexture.currentDimensions
        return if (tid != null &&
            androidPreviewTexture.activeSurface() != null &&
            vulkanPreviewSink.isVulkanGradedActive
        ) {
            Triple(PreviewRenderModeWire.FLUTTER_TEXTURE, tid, dims)
        } else {
            Triple(PreviewRenderModeWire.ENGINE_FRAME_STREAM, null, null)
        }
    }

    private fun scheduleStreamSelfHealIfNeeded() {
        selfHealCoordinator.scheduleIfNeeded(
            activity = activity,
            controlExecutor = controlExecutor,
            isScreenInteractiveProvider = { isScreenInteractive },
            isCameraOwnerProvider = { isCameraOwner },
            hasActiveSessionProvider = { activeSession != null },
            reopenStream = { size, facing, renderMode -> startLiveStream(size, facing, renderMode) },
        )
    }

    fun onResume() {
        vulkanPreviewSink.resumePresentation()
        syncDisplayRotationFromActivity()
        selfHealCoordinator.markActivityResumed()
        gravityStreamHandler.resume()
        gpsTracker.onActivityResumed()
        mediaStoreExecutor.execute {
            runCatching {
                FilmicVideoDevelopService.pruneTerminalAndStaleCheckpoints(videoDevelopSearchDirs)
            }.onFailure { err ->
                Log.w(TAG, "Checkpoint prune on resume failed: ${err.message}", err)
            }
        }
        if (selfHealCoordinator.streamDesiredByDart && activeSession == null) {
            scheduleStreamSelfHealIfNeeded()
        }
    }

    fun requestMediaLocationPermissionIfNeeded(): Boolean {
        if (isDisposed) {
            return false
        }
        return gpsTracker.requestMediaLocationPermissionIfNeeded()
    }

    fun onRequestPermissionsResult(
        requestCode: Int,
        grantResults: IntArray,
        permissions: Array<out String> = emptyArray(),
    ) {
        if (permissionCoordinator.onRequestPermissionsResult(requestCode, grantResults)) {
            return
        }
        gpsTracker.onRequestPermissionsResult(requestCode, grantResults, permissions)
    }

    private fun stopVideoAndCloseSession() {
        val clip = if (videoRecordingSession.isSurfaceRecording) {
            closeActiveSession()
            videoRecordingSession.stopActiveSilently()
        } else {
            videoRecordingSession.stopActiveSilently().also { closeActiveSession() }
        }
        if (clip != null) {
            Log.i(TAG, "Finalized video on stop: path=${clip[CameraKey.VIDEO_FILE_PATH]} durationMs=${clip[CameraKey.DURATION_MS]}")
        }
    }

    private fun stopVideoAndCloseSessionOnControl(
        contextLabel: String,
        afterClose: (() -> Unit)? = null,
    ) {
        try {
            controlExecutor.execute {
                try {
                    stopVideoAndCloseSession()
                } finally {
                    afterClose?.invoke()
                }
            }
        } catch (err: java.util.concurrent.RejectedExecutionException) {
            Log.w(TAG, "Control executor rejected task on $contextLabel", err)
            try {
                stopVideoAndCloseSession()
            } finally {
                afterClose?.invoke()
            }
        }
    }

    fun onPause() {
        vulkanPreviewSink.pausePresentation()
        gpsTracker.onActivityPaused()
    }

    private fun releaseCachedScrubRetrieverAsync() {
        runCatching { videoScrubExecutor.execute { VideoArtifactBuilder.releaseCachedScrubRetriever() } }
            .onFailure { err ->
                Log.d(TAG, "videoScrubExecutor release submit skipped: ${err.message}")
                VideoArtifactBuilder.releaseCachedScrubRetriever()
            }
    }

    fun onStop() {
        selfHealCoordinator.markActivityStopped()
        gravityStreamHandler.pause()
        gpsTracker.onActivityPaused()
        releaseCachedScrubRetrieverAsync()
        stopVideoAndCloseSessionOnControl("stop")
    }

    fun onDestroy() {
        dispose()
    }

    private val isCameraOwner: Boolean
        get() = cameraOwner === this

    private fun relinquishCameraToNewOwner() {
        Log.i(TAG, "Superseded by a newer plugin instance; releasing camera")
        selfHealCoordinator.markSuperseded()
        stopVideoAndCloseSessionOnControl("superseded")
    }

    fun dispose() {
        if (isDisposed) {
            return
        }
        isDisposed = true
        thermalPressureMonitor.detach()
        physicalAvailabilityCallback?.let { cb ->
            runCatching { cameraManager?.unregisterAvailabilityCallback(cb) }
                .onFailure { err -> Log.d(TAG, "Camera availability callback unregister ignored: ${err.message}") }
        }
        vulkanPreviewSink.close()
        releaseCameraOwnership(this)
        selfHealCoordinator.markDisposed()
        permissionCoordinator.completePendingWithDenial()
        gpsTracker.completePendingLocationPermissionResults(false)
        gpsTracker.stopLocationUpdates()
        gravityStreamHandler.dispose()
        channel.setMethodCallHandler(null)
        controlChannel.setMethodCallHandler(null)
        orientationChannel.setStreamHandler(null)
        stopVideoAndCloseSessionOnControl("dispose") {
            videoRecordingSession.dispose()
            HardwareCameraPluginRules.shutdownCaptureExecutorAndCloseThreads(
                tag = TAG,
                captureExecutor = captureExecutor,
                closeStillCapture = stillCapture::close,
                quitCameraThread = { cameraThread.quitSafely() },
            )
        }
        releaseCachedScrubRetrieverAsync()
        videoScrubExecutor.shutdown()
        mediaStoreExecutor.shutdown()
        previewFramePump.shutdown()
        texturePrepExecutor.shutdown()
        controlExecutor.shutdown()
    }

    companion object {
        @Volatile
        private var cameraOwner: FilmicHardwareCameraPlugin? = null
        private val ownershipLock = Any()

        private fun claimCameraOwnership(plugin: FilmicHardwareCameraPlugin) {
            val previous = synchronized(ownershipLock) {
                cameraOwner.also { cameraOwner = plugin }
            }
            if (previous != null && previous !== plugin) {
                previous.relinquishCameraToNewOwner()
            }
        }

        private fun releaseCameraOwnership(plugin: FilmicHardwareCameraPlugin) {
            synchronized(ownershipLock) {
                if (cameraOwner === plugin) cameraOwner = null
            }
        }

        private const val TAG = "FilmicHwCameraPlugin"
        private const val ROLL_VIDEOS_SUBPATH = "roll/videos"
        private const val CAMERA_THREAD_NAME = "FilmicCamera2Callbacks"
        private const val CAPTURE_THREAD_NAME = "FilmicStillCapture"
        internal const val MEDIA_STORE_THREAD_NAME = "FilmicMediaStoreIo"
        internal const val VIDEO_SCRUB_THREAD_NAME = "FilmicVideoScrub"
        private const val TEXTURE_PREP_THREAD_NAME = "FilmicTexturePrep"
        private const val OPEN_RETRY_DELAY_MS = 150L
        private const val NO_SHUTTER_TRIGGER_MS = -1L

        internal fun resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth: Int,
            previewTargetHeight: Int,
            previewTexture: FilmicAndroidPreviewTexture,
            vulkanPreviewSink: FilmicVulkanPreviewSink,
        ): PreviewTextureBindingResult =
            HardwareCameraLensAndHlgSwitchCoordinator.resolvePhysicalCameraSwitchPreviewBinding(
                previewTargetWidth = previewTargetWidth,
                previewTargetHeight = previewTargetHeight,
                previewTexture = previewTexture,
                vulkanPreviewSink = vulkanPreviewSink,
            )
    }
}
