package co.dmnk.filmic

import android.hardware.camera2.CameraManager
import android.os.Build
import android.util.Log
import android.util.Size
import android.view.Surface
import androidx.annotation.RequiresApi
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.ExecutorService
import java.util.concurrent.Future

/**
 * Coordinates Camera2 capability reporting, physical camera selection, control settings
 * (`zoom`, `flash`, `EV`, `AE/AF lock`, `manual focus/exposure`, `AE limits`), HLG10
 * mid-recording rear/front camera device switching with rollback, and post-recording physical
 * lens reconciliation for [FilmicHardwareCameraPlugin].
 */
internal class HardwareCameraLensAndHlgSwitchCoordinator(
    private val tag: String,
    private val cameraManager: CameraManager?,
    private val videoRecordingSession: VideoRecordingSession,
    private val selfHealCoordinator: CameraStreamSelfHealCoordinator,
    private val androidPreviewTexture: FilmicAndroidPreviewTexture,
    private val vulkanPreviewSink: FilmicVulkanPreviewSink,
    private val activeSessionProvider: () -> ActiveCameraSession?,
    private val closeActiveSession: (Boolean) -> Unit,
    private val startLiveStream: (Size, LensFacingWire) -> Map<String, Any?>,
    private val openSessionWithSelection: (
        CameraManager,
        CameraSelection,
        Size,
        Surface?,
        Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>?,
    ) -> Unit,
    private val switchSessionOnOpenDevice: (
        ActiveCameraSession,
        CameraSelection,
        Size,
    ) -> Boolean,
    private val runOnControl: (MethodChannel.Result, () -> Any?) -> Unit,
    private val dispatchFocusMeteringPoint: (MethodCall, MethodChannel.Result) -> Unit,
    private val setHardwareShutterEnabled: (Boolean) -> Unit,
    private val setQrScannerEnabled: (Boolean) -> Unit = {},
    private val displayRotationDegreesProvider: () -> Int = { 0 },
    private val texturePrepExecutor: ExecutorService? = null,
    private val previewTransformCoordinator: PreviewTransformCoordinator = PreviewTransformCoordinator(),
    private val onPreviewTextureChanged: ((PreviewRenderModeWire, Long?, Int?, Int?) -> Unit)? = null,
) {
    private var selectedCameraIdOverride: String? = null

    @Volatile
    var pendingZoomFactor: Double = MIN_ZOOM_FACTOR
        private set

    @Volatile
    private var pendingFlashConfig: FlashConfiguration = FlashConfiguration()

    @Volatile
    private var pendingAeMinExposureTimeNs: Long = 0L

    @Volatile
    private var pendingAeMaxExposureTimeNs: Long = 0L

    @Volatile
    private var pendingAeMinIso: Int = 0

    @Volatile
    private var pendingAeMaxIso: Int = 0

    fun handleControlSettings(call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            CameraMethod.SELECT_PHYSICAL_CAMERA -> {
                runOnControl(result) {
                    selectPhysicalCamera(call.requireArg(CameraArg.CAMERA_ID))
                }
                return true
            }
            CameraMethod.SET_FOCUS_METERING_POINT -> {
                dispatchFocusMeteringPoint(call, result)
                return true
            }
            CameraMethod.SET_EXPOSURE_BIAS -> {
                runOnControl(result) {
                    val active = activeSessionProvider() ?: throw CameraPluginException.NotActive()
                    active.setExposureBias(call.requireDoubleArg(CameraArg.EV_STOPS))
                }
                return true
            }
            CameraMethod.SET_AE_AF_LOCK -> {
                runOnControl(result) {
                    val active = activeSessionProvider() ?: throw CameraPluginException.NotActive()
                    active.setAeAfLock(call.requireArg(CameraArg.LOCKED))
                }
                return true
            }
            CameraMethod.SET_WHITE_BALANCE_LOCK -> {
                runOnControl(result) {
                    val active = activeSessionProvider() ?: throw CameraPluginException.NotActive()
                    active.setWhiteBalanceLock(call.requireArg(CameraArg.LOCKED))
                }
                return true
            }
            CameraMethod.SET_MANUAL_FOCUS -> {
                runOnControl(result) {
                    val active = activeSessionProvider() ?: throw CameraPluginException.NotActive()
                    active.setManualFocus(call.requireDoubleArg(CameraArg.FOCUS_DIOPTERS_OR_NORM))
                }
                return true
            }
            CameraMethod.SET_MANUAL_EXPOSURE -> {
                runOnControl(result) {
                    val active = activeSessionProvider() ?: throw CameraPluginException.NotActive()
                    active.setManualExposure(
                        exposureTimeNs = call.requireLongArg(CameraArg.EXPOSURE_TIME_NS),
                        iso = call.requireIntArg(CameraArg.ISO),
                    )
                }
                return true
            }
            CameraMethod.SET_AUTO_EXPOSURE_LIMITS -> {
                runOnControl(result) {
                    val limits = HardwareCameraPluginRules.parseAutoExposureLimits(call)
                    pendingAeMinExposureTimeNs = limits.minExposureTimeNs
                    pendingAeMaxExposureTimeNs = limits.maxExposureTimeNs
                    pendingAeMinIso = limits.minIso
                    pendingAeMaxIso = limits.maxIso
                    activeSessionProvider()?.setAutoExposureLimits(
                        minExposureTimeNs = pendingAeMinExposureTimeNs,
                        maxExposureTimeNs = pendingAeMaxExposureTimeNs,
                        minIso = pendingAeMinIso,
                        maxIso = pendingAeMaxIso,
                    ) ?: true
                }
                return true
            }
            CameraMethod.SET_ZOOM_FACTOR -> {
                runOnControl(result) {
                    val zoomFactor = call.requireDoubleArg(CameraArg.ZOOM_FACTOR)
                    pendingZoomFactor = if (zoomFactor.isFinite()) {
                        zoomFactor.coerceIn(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR)
                    } else {
                        MIN_ZOOM_FACTOR
                    }
                    activeSessionProvider()?.setZoomFactor(pendingZoomFactor) ?: true
                }
                return true
            }
            CameraMethod.SET_HARDWARE_SHUTTER_ENABLED -> {
                setHardwareShutterEnabled(call.argument<Boolean>(CameraArg.ENABLED) ?: true)
                result.success(true)
                return true
            }
            CameraMethod.SET_QR_SCANNER_ENABLED -> {
                setQrScannerEnabled(call.argument<Boolean>(CameraArg.ENABLED) ?: true)
                result.success(true)
                return true
            }
            CameraMethod.SET_FLASH_CONFIGURATION -> {
                runOnControl(result) {
                    val config = FlashConfiguration(
                        flashMode = FlashModeWire.fromWireOrOff(call.argument<String>(CameraArg.FLASH_MODE)),
                        afAssistLight = AfAssistLightWire.fromWireOrOff(call.argument<String>(CameraArg.AF_ASSIST_LIGHT)),
                        afAssistTorchFraction = call.argument<Number>(CameraArg.AF_ASSIST_TORCH_FRACTION)?.toDouble()
                            ?: AfAssistLightWire.DEFAULT_LOW_TORCH_FRACTION,
                    )
                    pendingFlashConfig = config
                    activeSessionProvider()?.setFlashConfiguration(config) ?: false
                }
                return true
            }
            else -> return false
        }
    }

    fun applyPendingControlsToSession(openedSession: ActiveCameraSession) {
        openedSession.setZoomFactor(pendingZoomFactor)
        if (pendingFlashConfig.flashMode != FlashModeWire.OFF || pendingFlashConfig.afAssistLight.isEnabled) {
            openedSession.setFlashConfiguration(pendingFlashConfig)
        }
        if (pendingAeMinExposureTimeNs > 0L || pendingAeMaxExposureTimeNs > 0L || pendingAeMinIso > 0 || pendingAeMaxIso > 0) {
            openedSession.setAutoExposureLimits(
                minExposureTimeNs = pendingAeMinExposureTimeNs,
                maxExposureTimeNs = pendingAeMaxExposureTimeNs,
                minIso = pendingAeMinIso,
                maxIso = pendingAeMaxIso,
            )
        }
    }

    fun currentCapabilitiesMap(selection: CameraSelection): Map<String, Any?> {
        val surfaceRecording = videoRecordingSession.isSurfaceRecording
        val stillWhileRecording = if (surfaceRecording) {
            activeSessionProvider()?.isJpegAttachedInSession ?: false
        } else {
            true
        }
        val switchWhileRecording = if (surfaceRecording) {
            canSwitchFacingDuringHlg10(selection.lensFacing)
        } else {
            true
        }
        val canFlip = cameraManager?.let { CameraSelector.hasAlternateFacingCamera(it, selection.lensFacing) } ?: true
        return selection.toCapabilitiesMap(
            supportsCameraFlip = canFlip,
            supportsCameraSwitchWhileRecording = switchWhileRecording,
            supportsStillCaptureWhileRecording = stillWhileRecording,
        )
    }

    private fun canSwitchFacingDuringHlg10(currentFacing: LensFacingWire): Boolean {
        if (Build.VERSION.SDK_INT < Hlg10SurfaceRecording.API_LEVEL_SDR_SURFACE) return false
        val manager = cameraManager ?: return false
        val oppositeFacing = if (currentFacing == LensFacingWire.FRONT) {
            LensFacingWire.BACK
        } else {
            LensFacingWire.FRONT
        }
        val targetSelection = runCatching { resolveSelection(manager, oppositeFacing) }
            .onFailure { err -> Log.d(tag, "Opposite facing lookup failed: ${err.message}", err) }
            .getOrNull()
            ?: return false
        return videoRecordingSession.canSwitchSurfaceCamera(targetSelection)
    }

    fun probeCapabilities(facing: LensFacingWire): Map<String, Any?> {
        val manager = cameraManager
            ?: return CameraSelector.noHardwareMap("CameraManager service unavailable")
        return try {
            val active = activeSessionProvider()
            val selection = if (videoRecordingSession.isSurfaceRecording && active != null && active.selection.lensFacing == facing) {
                val overrideSelection = selectedCameraIdOverride?.let { id ->
                    runCatching { CameraSelector.selectById(manager, id) }
                        .onFailure { err -> Log.d(tag, "Selected camera override $id lookup failed: ${err.message}", err) }
                        .getOrNull()
                        ?.takeIf { it.openableCameraId == active.selection.openableCameraId }
                }
                overrideSelection ?: active.selection
            } else {
                resolveSelection(manager, facing)
            }
            currentCapabilitiesMap(selection)
        } catch (err: CameraPluginException.NoCamera) {
            Log.w(tag, "No hardware camera found for facing ${facing.wire}: ${err.message}", err)
            CameraSelector.noHardwareMap(err.message)
        }
    }

    private fun capabilitiesMapWithLiveTextureState(selection: CameraSelection): Map<String, Any?> {
        val base = currentCapabilitiesMap(selection)
        val activeTid = androidPreviewTexture.textureId
        val activeDims = androidPreviewTexture.currentDimensions
        val vulkanActive = activeTid != null &&
            androidPreviewTexture.activeSurface() != null &&
            vulkanPreviewSink.isVulkanGradedActive
        val renderMode = if (vulkanActive) {
            PreviewRenderModeWire.FLUTTER_TEXTURE
        } else {
            PreviewRenderModeWire.ENGINE_FRAME_STREAM
        }
        return LinkedHashMap<String, Any?>(base.size + LIVE_TEXTURE_STATE_EXTRA_KEYS).apply {
            putAll(base)
            put(CameraKey.PREVIEW_RENDER_MODE, renderMode.wire)
            put(CameraKey.PREVIEW_TEXTURE_ID, if (vulkanActive) activeTid else null)
            put(CameraKey.PREVIEW_TEXTURE_WIDTH, if (vulkanActive) activeDims?.first else null)
            put(CameraKey.PREVIEW_TEXTURE_HEIGHT, if (vulkanActive) activeDims?.second else null)
        }
    }

    fun selectPhysicalCamera(cameraId: String): Map<String, Any?> {
        val manager = cameraManager ?: throw CameraPluginException.NoCamera("CameraManager service unavailable")
        val currentActive = activeSessionProvider()
        if (videoRecordingSession.isSurfaceRecording && currentActive != null) {
            return capabilitiesMapWithLiveTextureState(
                selectCameraSelectionDuringHlg10Recording(manager, currentActive, cameraId),
            )
        }
        val selection = try {
            CameraSelector.selectById(manager, cameraId)
        } catch (err: Throwable) {
            Log.w(tag, "Camera $cameraId unavailable, falling back to default", err)
            selectDefaultCamera(manager)
        }
        selectedCameraIdOverride = selection.cameraId
        pendingZoomFactor = MIN_ZOOM_FACTOR
        val previous = activeSessionProvider()
        if (previous != null) {
            if (previous.selection.cameraId == selection.cameraId) {
                previous.selectPhysicalSubCamera(selection.cameraId)
                selfHealCoordinator.markStreamDesired(previous.previewTarget, previous.selection.lensFacing)
                return capabilitiesMapWithLiveTextureState(previous.selection)
            }
            val previewTarget = previous.previewTarget
            val sameOpenableDevice = !previous.isClosed &&
                !previous.isSurfaceRecordingActive &&
                previous.selection.openableCameraId == selection.openableCameraId
            if (sameOpenableDevice) {
                preparePreservedVulkanTexture(selection, previewTarget)
                if (switchSessionOnOpenDevice(previous, selection, previewTarget)) {
                    val activeSel = activeSessionProvider()?.selection ?: selection
                    selfHealCoordinator.markStreamDesired(previewTarget, activeSel.lensFacing)
                    return capabilitiesMapWithLiveTextureState(activeSel)
                }
            }
            closeActiveSession(false)
            reopenWithPreservedVulkanTexture(manager, selection, previewTarget)
            val activeSel = activeSessionProvider()?.selection ?: selection
            selfHealCoordinator.markStreamDesired(previewTarget, activeSel.lensFacing)
            return capabilitiesMapWithLiveTextureState(activeSel)
        } else if (selfHealCoordinator.streamDesiredByDart && !selfHealCoordinator.activityStopped) {
            selfHealCoordinator.lastStreamTargetSize?.let { targetSize ->
                runCatching {
                    startLiveStream(targetSize, selection.lensFacing)
                }.onFailure { err ->
                    Log.w(tag, "Deferred startLiveStream during selectPhysicalCamera failed: ${err.message}", err)
                }
            }
        }
        return capabilitiesMapWithLiveTextureState(activeSessionProvider()?.selection ?: selection)
    }

    private fun selectCameraSelectionDuringHlg10Recording(
        manager: CameraManager,
        currentActive: ActiveCameraSession,
        cameraId: String,
    ): CameraSelection {
        if (Build.VERSION.SDK_INT < Hlg10SurfaceRecording.API_LEVEL_SDR_SURFACE) {
            return currentActive.selection
        }
        val targetSelection = runCatching { CameraSelector.selectById(manager, cameraId) }
            .onFailure { err -> Log.w(tag, "Surface camera target $cameraId unavailable: ${err.message}") }
            .getOrNull() ?: return currentActive.selection
        if (targetSelection.openableCameraId == currentActive.selection.openableCameraId) {
            selectedCameraIdOverride = targetSelection.cameraId
            pendingZoomFactor = MIN_ZOOM_FACTOR
            currentActive.selectPhysicalSubCamera(targetSelection.cameraId)
            return targetSelection
        }
        return switchSurfaceCameraDevice(
            manager = manager,
            previous = currentActive,
            targetSelection = targetSelection,
        )
    }

    fun switchSurfaceCameraDevice(
        manager: CameraManager,
        previous: ActiveCameraSession,
        targetSelection: CameraSelection,
    ): CameraSelection {
        val switchSpec = videoRecordingSession.resolveSurfaceCameraSwitch(targetSelection)
            ?: return previous.selection
        val modeLabel = switchSpec.initialPlan.telemetryMode
        val previousSelection = previous.selection
        val previousOverride = selectedCameraIdOverride
        val previewTarget = previous.previewTarget
        selectedCameraIdOverride = targetSelection.cameraId
        pendingZoomFactor = MIN_ZOOM_FACTOR
        closeActiveSession(false)
        preparePreservedVulkanTexture(targetSelection, previewTarget)
        videoRecordingSession.armHlg10CameraSwitchFence(switchSpec.extraRotationDegrees)
        return try {
            openSessionWithSelection(
                manager,
                targetSelection,
                previewTarget,
                null,
                switchSpec.surface to switchSpec.targetPlan,
            )
            selfHealCoordinator.markStreamDesired(previewTarget, targetSelection.lensFacing)
            Log.i(
                tag,
                "Switched $modeLabel recording camera ${previousSelection.cameraId} -> ${targetSelection.cameraId} " +
                    "(extraRot=${switchSpec.extraRotationDegrees}°)",
            )
            activeSessionProvider()?.selection ?: targetSelection
        } catch (err: Throwable) {
            Log.w(
                tag,
                "$modeLabel mid-recording camera switch to ${targetSelection.cameraId} failed; rolling back: ${err.message}",
                err,
            )
            videoRecordingSession.cancelPendingHlg10CameraSwitch()
            selectedCameraIdOverride = previousOverride
            closeActiveSession(false)
            preparePreservedVulkanTexture(previousSelection, previewTarget)
            val rollbackPlan = if (switchSpec.initialPlan.is10BitLog &&
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
            ) {
                Hlg10SurfaceRecording.resolveSurfacePlan(
                    selection = previousSelection,
                    requestedWidth = switchSpec.initialPlan.uprightSize.width,
                    requestedHeight = switchSpec.initialPlan.uprightSize.height,
                    fps = switchSpec.initialPlan.fps,
                    deviceOrientationDegrees = switchSpec.deviceOrientationDegrees,
                )
            } else {
                Hlg10SurfaceRecording.resolveSdrSurfacePlan(
                    selection = previousSelection,
                    requestedWidth = switchSpec.initialPlan.uprightSize.width,
                    requestedHeight = switchSpec.initialPlan.uprightSize.height,
                    fps = switchSpec.initialPlan.fps,
                    deviceOrientationDegrees = switchSpec.deviceOrientationDegrees,
                    preferredMime = switchSpec.initialPlan.codecMime,
                )
            } ?: switchSpec.initialPlan
            val rollbackRot = Hlg10SurfaceRecording.computeExtraRotationDegrees(
                initialMuxerRotation = switchSpec.initialPlan.muxerRotationDegrees,
                targetMuxerRotation = rollbackPlan.muxerRotationDegrees,
            )
            videoRecordingSession.armHlg10CameraSwitchFence(rollbackRot)
            openSessionWithSelection(
                manager,
                previousSelection,
                previewTarget,
                null,
                switchSpec.surface to rollbackPlan,
            )
            selfHealCoordinator.markStreamDesired(previewTarget, previousSelection.lensFacing)
            activeSessionProvider()?.selection ?: previousSelection
        }
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    fun switchHlg10CameraDevice(
        manager: CameraManager,
        previous: ActiveCameraSession,
        targetSelection: CameraSelection,
    ): CameraSelection = switchSurfaceCameraDevice(manager, previous, targetSelection)

    internal fun refreshPreviewTextureForDisplayRotation(
        selection: CameraSelection,
        previewTarget: Size,
        sourceAspectSize: Size = selection.negativeSize,
    ): Boolean {
        val displayRotation = displayRotationDegreesProvider()
        if (!vulkanPreviewSink.isVulkanGradedActive && !androidPreviewTexture.isRegistered) {
            previewTransformCoordinator.syncUnboundRotation(displayRotation)
            return false
        }
        val effectiveRotation = effectivePreviewRotationDegrees(selection, displayRotation)
        val (computedW, computedH) = HardwareCameraPluginRules.computeUprightTextureDimensions(
            negativeSize = sourceAspectSize,
            sensorOrientationDegrees = effectiveRotation,
            previewSize = previewTarget,
        )
        val existingDims = androidPreviewTexture.currentDimensions
        if (existingDims != null &&
            PreviewTransformCoordinator.isSwapchainAspectCompatible(
                existingWidth = existingDims.first,
                existingHeight = existingDims.second,
                targetWidth = computedW,
                targetHeight = computedH,
            )
        ) {
            previewTransformCoordinator.commitBoundSwapchainTransform(
                swapchainWidth = existingDims.first,
                swapchainHeight = existingDims.second,
                displayRotationDegrees = displayRotation,
            )
            return false
        }
        preparePreservedVulkanTexture(
            selection = selection,
            previewTarget = previewTarget,
            sourceAspectSize = sourceAspectSize,
            displayRotationOverride = displayRotation,
        )
        return true
    }

    internal fun refreshPreviewTextureForSourceSize(
        selection: CameraSelection,
        previewTarget: Size,
        sourceAspectSize: Size,
    ): Boolean = refreshPreviewTextureForDisplayRotation(
        selection = selection,
        previewTarget = previewTarget,
        sourceAspectSize = sourceAspectSize,
    )

    private fun effectivePreviewRotationDegrees(
        selection: CameraSelection,
        displayRotationDegrees: Int = displayRotationDegreesProvider(),
    ): Int =
        HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            displayRotationDegrees = displayRotationDegrees,
            lensFacing = selection.lensFacing,
        )

    private fun preparePreservedVulkanTexture(
        selection: CameraSelection,
        previewTarget: Size,
        sourceAspectSize: Size = selection.negativeSize,
        displayRotationOverride: Int? = null,
    ) {
        val displayRotation = displayRotationOverride ?: displayRotationDegreesProvider()
        val (computedW, computedH) = HardwareCameraPluginRules.computeUprightTextureDimensions(
            negativeSize = sourceAspectSize,
            sensorOrientationDegrees = effectivePreviewRotationDegrees(selection, displayRotation),
            previewSize = previewTarget,
        )
        // Reuse the live Vulkan swapchain ONLY when orientation, long edge, AND aspect ratio
        // match within 1% (`PreviewTransformCoordinator.MAX_SWAPCHAIN_ASPECT_REL_DIFF`). Never
        // reuse across mismatched lens/P010 aspects (e.g. 24mm 4:3 vs 104mm 1.453:1 telephoto).
        val existingDims = androidPreviewTexture.currentDimensions
        val preservedDims = existingDims?.takeIf { (curW, curH) ->
            vulkanPreviewSink.isVulkanGradedActive &&
                PreviewTransformCoordinator.isSwapchainAspectCompatible(
                    existingWidth = curW,
                    existingHeight = curH,
                    targetWidth = computedW,
                    targetHeight = computedH,
                )
        }
        val texW = preservedDims?.first ?: computedW
        val texH = preservedDims?.second ?: computedH
        // Never bind SurfaceProducer.surface directly to Camera2; Vulkan owns all FlutterTexture
        // presentation so ungraded ISP frames can never bypass live film-stock grading.
        val previewBinding = resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth = texW,
            previewTargetHeight = texH,
            previewTexture = androidPreviewTexture,
            vulkanPreviewSink = vulkanPreviewSink,
        )
        val boundTexture = previewBinding.registeredTexture
        if (boundTexture != null) {
            previewTransformCoordinator.commitBoundSwapchainTransform(
                swapchainWidth = boundTexture.width,
                swapchainHeight = boundTexture.height,
                displayRotationDegrees = displayRotation,
            )
            onPreviewTextureChanged?.invoke(
                PreviewRenderModeWire.FLUTTER_TEXTURE,
                boundTexture.textureId,
                boundTexture.width,
                boundTexture.height,
            )
        } else {
            if (vulkanPreviewSink.isVulkanGradedActive) {
                vulkanPreviewSink.detach()
            }
            previewTransformCoordinator.clearBoundSwapchain()
            onPreviewTextureChanged?.invoke(
                PreviewRenderModeWire.ENGINE_FRAME_STREAM,
                null,
                null,
                null,
            )
        }
    }

    private fun reopenWithPreservedVulkanTexture(
        manager: CameraManager,
        selection: CameraSelection,
        previewTarget: Size,
    ) {
        // Overlap SurfaceProducer resize + Vulkan pipeline rebind (~100 ms on orientation flip)
        // concurrently with CameraDevice.open + CaptureSession configure (~160 ms).
        val prepExec = texturePrepExecutor
        val prepFuture: Future<*>? = if (prepExec != null) {
            runCatching {
                prepExec.submit { preparePreservedVulkanTexture(selection, previewTarget) }
            }.onFailure { err ->
                Log.w(tag, "Async preview texture prep rejected; running inline: ${err.message}")
            }.getOrNull()
        } else {
            null
        }
        if (prepFuture == null) {
            preparePreservedVulkanTexture(selection, previewTarget)
        }
        try {
            openSessionWithSelection(manager, selection, previewTarget, null, null)
            awaitTexturePrep(prepFuture)
        } catch (err: Throwable) {
            awaitTexturePrep(prepFuture)
            Log.e(tag, "Failed to open camera ${selection.cameraId}, falling back to default", err)
            val defaultSelection = runCatching { CameraSelector.select(manager, selection.lensFacing) }
                .onFailure { selectErr ->
                    Log.w(
                        tag,
                        "CameraSelector.select(${selection.lensFacing}) failed; falling back to default: ${selectErr.message}",
                        selectErr,
                    )
                }
                .getOrElse { selectDefaultCamera(manager) }
            selectedCameraIdOverride = defaultSelection.cameraId
            preparePreservedVulkanTexture(defaultSelection, previewTarget)
            openSessionWithSelection(manager, defaultSelection, previewTarget, null, null)
        }
    }

    private fun awaitTexturePrep(future: Future<*>?) {
        if (future == null) return
        runCatching { future.get() }.onFailure { err ->
            Log.w(tag, "Parallel Vulkan preview texture prep failed: ${err.message}")
        }
    }

    fun reconcilePhysicalLensAfterSurfaceStop() {
        val current = activeSessionProvider() ?: return
        if (current.isClosed) return
        val overrideId = selectedCameraIdOverride
        if (overrideId == null || current.selection.cameraId == overrideId) {
            refreshPreviewTextureForSourceSize(
                selection = current.selection,
                previewTarget = current.previewTarget,
                sourceAspectSize = current.effectivePreviewAspectSourceSize,
            )
            return
        }
        val manager = cameraManager ?: return
        val target = runCatching { CameraSelector.selectById(manager, overrideId) }
            .onFailure { err -> Log.d(tag, "Reconcile physical lens $overrideId lookup failed: ${err.message}", err) }
            .getOrNull()
        if (target == null || target.lensFacing != current.selection.lensFacing) {
            refreshPreviewTextureForSourceSize(
                selection = current.selection,
                previewTarget = current.previewTarget,
                sourceAspectSize = current.effectivePreviewAspectSourceSize,
            )
            return
        }
        val previewTarget = current.previewTarget
        closeActiveSession(false)
        reopenWithPreservedVulkanTexture(manager, target, previewTarget)
    }

    private fun selectDefaultCamera(manager: CameraManager): CameraSelection =
        runCatching { CameraSelector.select(manager, LensFacingWire.BACK) }
            .onFailure { err -> Log.w(tag, "BACK camera unavailable; falling back to FRONT: ${err.message}") }
            .getOrElse { CameraSelector.select(manager, LensFacingWire.FRONT) }

    fun resolveSelection(manager: CameraManager, facing: LensFacingWire): CameraSelection {
        val overrideId = selectedCameraIdOverride
        if (overrideId != null) {
            try {
                val candidate = CameraSelector.selectById(manager, overrideId)
                if (candidate.lensFacing == facing) {
                    if (FoldableCameraPostureFilter.isUnavailable(candidate.openableCameraId, candidate.cameraId)) {
                        selectedCameraIdOverride = null
                    } else {
                        selectedCameraIdOverride = candidate.cameraId
                        return candidate
                    }
                }
            } catch (err: CameraPluginException.NoCamera) {
                Log.w(tag, "Camera ID override $overrideId failed resolution", err)
                selectedCameraIdOverride = null
            }
        }
        return CameraSelector.select(manager, facing)
    }

    companion object {
        private const val MIN_ZOOM_FACTOR = 1.0
        private const val MAX_ZOOM_FACTOR = 16.0
        private const val LIVE_TEXTURE_STATE_EXTRA_KEYS = 4

        /**
         * Preserves or re-prepares the Vulkan-graded FlutterTexture across a physical camera switch
         * while guaranteeing `camera2PreviewSurface` is unconditionally `null` so ungraded Camera2
         * ISP frames can never bind to `SurfaceProducer.surface`.
         */
        internal fun resolvePhysicalCameraSwitchPreviewBinding(
            previewTargetWidth: Int,
            previewTargetHeight: Int,
            previewTexture: FilmicAndroidPreviewTexture,
            vulkanPreviewSink: FilmicVulkanPreviewSink,
        ): PreviewTextureBindingResult {
            if (!previewTexture.isRegistered && !vulkanPreviewSink.isVulkanGradedActive) {
                return PreviewTextureBindingResult(
                    registeredTexture = null,
                    camera2PreviewSurface = null,
                )
            }
            val prepared = vulkanPreviewSink.preparePreviewTexture(
                requestedRenderMode = PreviewRenderModeWire.FLUTTER_TEXTURE,
                width = previewTargetWidth,
                height = previewTargetHeight,
                previewTexture = previewTexture,
            )
            return PreviewTextureBindingResult(
                registeredTexture = prepared.registeredTexture,
                camera2PreviewSurface = null,
            )
        }
    }
}
