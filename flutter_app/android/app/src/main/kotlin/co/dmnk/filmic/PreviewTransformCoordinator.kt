package co.dmnk.filmic

import android.app.Activity
import android.content.Context
import android.hardware.camera2.CameraManager
import android.os.Build
import android.util.Log
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.ExecutorService
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.abs

/**
 * Immutable atomic snapshot coupling the currently bound Vulkan swapchain dimensions
 * `(swapchainWidth, swapchainHeight)` with the exact [displayRotationDegrees] they were sized for.
 *
 * Coupling these three fields prevents `FilmicPreviewFramePump` from feeding a newly rotated
 * `displayRotationDegrees` into an un-resized previous swapchain (which would cause a transient
 * `1.78×` anamorphic stretch during foldable/tablet rotation).
 */
internal data class PreviewTransformState(
    val swapchainWidth: Int,
    val swapchainHeight: Int,
    val displayRotationDegrees: Int,
) {
    val hasValidSwapchainSize: Boolean
        get() = swapchainWidth > 0 && swapchainHeight > 0
}

/**
 * Decision produced when Android reports a display or configuration change.
 */
internal data class DisplayConfigChangeDecision(
    val rotationChanged: Boolean,
    val needsRefresh: Boolean,
)

/**
 * Coordinates atomic [PreviewTransformState], aspect-strict swapchain compatibility checks, and
 * deferred display-configuration key commits so rotation refreshes are never silently dropped while
 * a camera switch, inactive session, or surface recording is in progress.
 */
internal class PreviewTransformCoordinator(
    initialDisplayRotationDegrees: Int = DEFAULT_DISPLAY_ROTATION_DEGREES,
    initialDisplayConfigKey: Long = UNCOMMITTED_DISPLAY_CONFIG_KEY,
) {
    private val transformRef = AtomicReference(
        PreviewTransformState(
            swapchainWidth = 0,
            swapchainHeight = 0,
            displayRotationDegrees = VideoFrameGeometry.snapToQuarterTurn(initialDisplayRotationDegrees),
        ),
    )

    @Volatile
    private var observedDisplayRotationDegrees: Int =
        VideoFrameGeometry.snapToQuarterTurn(initialDisplayRotationDegrees)

    @Volatile
    private var committedDisplayConfigKey: Long = initialDisplayConfigKey

    @Volatile
    private var latestObservedDisplayConfigKey: Long = initialDisplayConfigKey

    /** Latest snapped OS display rotation (`0`/`90`/`180`/`270`), safe for stills/video/gravity. */
    val latestDisplayRotationDegrees: Int
        get() = observedDisplayRotationDegrees

    /** Atomic snapshot used by `FilmicPreviewFramePump` to match swapchain geometry 1:1. */
    val activeTransformState: PreviewTransformState
        get() = transformRef.get()

    /**
     * Records an observed OS display rotation and configuration key without committing
     * [committedDisplayConfigKey]. Call [commitDisplayConfigKey] only after the refresh actually
     * runs against an active, non-recording session.
     */
    fun onDisplayConfigObserved(
        nextDisplayRotationDegrees: Int,
        nextConfigKey: Long,
    ): DisplayConfigChangeDecision {
        val snapped = VideoFrameGeometry.snapToQuarterTurn(nextDisplayRotationDegrees)
        val rotationChanged = snapped != observedDisplayRotationDegrees
        observedDisplayRotationDegrees = snapped
        latestObservedDisplayConfigKey = nextConfigKey
        val needsRefresh = nextConfigKey != committedDisplayConfigKey || rotationChanged
        return DisplayConfigChangeDecision(
            rotationChanged = rotationChanged,
            needsRefresh = needsRefresh,
        )
    }

    /**
     * Updates the observed display rotation from synchronous paths (`onResume`, still capture,
     * video start) and invalidates [committedDisplayConfigKey] whenever the rotation actually
     * moved so the next coordinated refresh resizes the Vulkan swapchain cleanly.
     */
    fun syncObservedDisplayRotation(nextDisplayRotationDegrees: Int): Boolean {
        val snapped = VideoFrameGeometry.snapToQuarterTurn(nextDisplayRotationDegrees)
        val changed = snapped != observedDisplayRotationDegrees
        observedDisplayRotationDegrees = snapped
        if (changed) {
            committedDisplayConfigKey = UNCOMMITTED_DISPLAY_CONFIG_KEY
        }
        return changed
    }

    /** Returns `true` when an observed display/config change has not yet been applied. */
    fun hasPendingDisplayConfigRefresh(currentConfigKey: Long): Boolean =
        currentConfigKey != committedDisplayConfigKey ||
            latestObservedDisplayConfigKey != committedDisplayConfigKey

    /** Marks [configKey] as applied without clobbering any newer observed display config key. */
    fun commitDisplayConfigKey(configKey: Long) {
        committedDisplayConfigKey = configKey
    }

    /**
     * Atomically commits the active swapchain `(width, height)` together with the exact
     * [displayRotationDegrees] used to compute those dimensions.
     */
    fun commitBoundSwapchainTransform(
        swapchainWidth: Int,
        swapchainHeight: Int,
        displayRotationDegrees: Int,
    ): PreviewTransformState {
        val next = PreviewTransformState(
            swapchainWidth = swapchainWidth.coerceAtLeast(0),
            swapchainHeight = swapchainHeight.coerceAtLeast(0),
            displayRotationDegrees = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegrees),
        )
        transformRef.set(next)
        return next
    }

    /**
     * Updates only [PreviewTransformState.displayRotationDegrees] when no Vulkan swapchain is
     * currently bound (e.g. CPU `engineFrameStream` mode where every frame carries its own size).
     */
    fun syncUnboundRotation(displayRotationDegrees: Int) {
        val snapped = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegrees)
        while (true) {
            val current = transformRef.get()
            if (current.hasValidSwapchainSize) {
                return
            }
            val next = current.copy(displayRotationDegrees = snapped)
            if (transformRef.compareAndSet(current, next)) {
                return
            }
        }
    }

    /** Clears bound swapchain dimensions when the Vulkan preview texture is detached/unregistered. */
    fun clearBoundSwapchain() {
        transformRef.set(
            PreviewTransformState(
                swapchainWidth = 0,
                swapchainHeight = 0,
                displayRotationDegrees = observedDisplayRotationDegrees,
            ),
        )
    }

    internal fun dispatchPreviewTextureChanged(
        activity: Activity,
        controlChannel: MethodChannel,
        isDisposedProvider: () -> Boolean,
        renderMode: PreviewRenderModeWire,
        textureId: Long?,
        width: Int?,
        height: Int?,
    ) {
        val payload = FilmicAndroidPreviewTexture.buildPreviewTextureChangedPayload(
            renderMode = renderMode,
            textureId = textureId,
            width = width,
            height = height,
        )
        HardwareCameraPluginRules.dispatchToUiThreadIfActive(activity::runOnUiThread, isDisposedProvider) {
            runCatching {
                controlChannel.invokeMethod(CameraMethod.ON_PREVIEW_TEXTURE_CHANGED, payload)
            }.onFailure { err ->
                Log.d(TAG, "onPreviewTextureChanged dispatch skipped: ${err.message}")
            }
        }
    }

    internal fun reconcilePendingDisplayConfig(
        activity: Activity,
        isDisposed: Boolean,
        isCameraOwner: Boolean,
        isSurfaceRecording: Boolean,
        activeSession: ActiveCameraSession?,
        lensAndHlgCoordinator: HardwareCameraLensAndHlgSwitchCoordinator,
        previewFramePump: FilmicPreviewFramePump,
    ) {
        val active = activeSession ?: return
        if (isDisposed || !isCameraOwner || active.isClosed || isSurfaceRecording) return
        val currentRotation = queryActivityDisplayRotationDegrees(activity)
        val currentKey = queryActivityDisplayConfigKey(activity, currentRotation)
        onDisplayConfigObserved(currentRotation, currentKey)
        if (!hasPendingDisplayConfigRefresh(currentKey)) return
        val resized = lensAndHlgCoordinator.refreshPreviewTextureForDisplayRotation(
            selection = active.selection,
            previewTarget = active.previewTarget,
            sourceAspectSize = active.effectivePreviewAspectSourceSize,
        )
        commitDisplayConfigKey(currentKey)
        if (resized) {
            previewFramePump.clearSnapshots()
        }
    }

    internal fun handleDisplayOrConfigurationChanged(
        activity: Activity,
        isDisposedProvider: () -> Boolean,
        isCameraOwnerProvider: () -> Boolean,
        isSurfaceRecordingProvider: () -> Boolean,
        activeSessionProvider: () -> ActiveCameraSession?,
        cameraManager: CameraManager?,
        controlExecutor: ExecutorService,
        gravityStreamHandler: GravityStreamHandler,
        lensAndHlgCoordinator: HardwareCameraLensAndHlgSwitchCoordinator,
        previewFramePump: FilmicPreviewFramePump,
    ) {
        if (isDisposedProvider() || !isCameraOwnerProvider()) return
        val nextRotation = queryActivityDisplayRotationDegrees(activity)
        val nextKey = queryActivityDisplayConfigKey(activity, nextRotation)
        val decision = onDisplayConfigObserved(nextRotation, nextKey)
        if (decision.rotationChanged) {
            gravityStreamHandler.notifyDisplayRotationChanged(nextRotation)
        }
        if (!decision.needsRefresh) return
        val cur = activeSessionProvider() ?: return
        if (cur.isClosed || isSurfaceRecordingProvider()) return
        runCatching {
            controlExecutor.execute {
                if (isDisposedProvider() || !isCameraOwnerProvider() || isSurfaceRecordingProvider()) {
                    return@execute
                }
                val active = activeSessionProvider() ?: return@execute
                if (active.isClosed) return@execute
                if (cameraManager != null &&
                    active.selection.lensFacing == LensFacingWire.FRONT &&
                    !FoldableCameraPostureFilter.isPostureCurrent(cameraManager, active.selection)
                ) {
                    val nextFront = runCatching { CameraSelector.select(cameraManager, LensFacingWire.FRONT) }
                        .onFailure { err -> Log.d(TAG, "Display-change front refresh skipped: ${err.message}", err) }
                        .getOrNull()
                    if (nextFront != null && nextFront.cameraId != active.selection.cameraId) {
                        Log.i(
                            TAG,
                            "Display change switched active front sensor ${active.selection.cameraId} -> ${nextFront.cameraId}",
                        )
                        lensAndHlgCoordinator.selectPhysicalCamera(nextFront.cameraId)
                        commitDisplayConfigKey(nextKey)
                        return@execute
                    }
                }
                val resized = lensAndHlgCoordinator.refreshPreviewTextureForDisplayRotation(
                    selection = active.selection,
                    previewTarget = active.previewTarget,
                    sourceAspectSize = active.effectivePreviewAspectSourceSize,
                )
                commitDisplayConfigKey(nextKey)
                if (resized || decision.rotationChanged) {
                    previewFramePump.clearSnapshots()
                }
            }
        }.onFailure { err ->
            Log.d(TAG, "Display change camera refresh skipped: ${err.message}", err)
        }
    }

    companion object {
        private const val TAG = "FilmicPreviewTransform"
        private const val DEFAULT_DISPLAY_ROTATION_DEGREES = 0
        private const val DISPLAY_KEY_ROTATION_SHIFT = 40
        private const val DISPLAY_KEY_WIDTH_SHIFT = 20
        private const val DISPLAY_KEY_EXTENT_MASK = 0xFFFFFL
        internal const val UNCOMMITTED_DISPLAY_CONFIG_KEY = Long.MIN_VALUE
        internal const val MAX_SWAPCHAIN_ASPECT_REL_DIFF = 0.01

        internal fun queryActivityDisplayRotationDegrees(activity: Activity): Int {
            val rotation = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                runCatching { activity.display?.rotation }
                    .onFailure { err -> Log.d(TAG, "Activity display rotation query failed: ${err.message}", err) }
                    .getOrNull()
            } else {
                runCatching {
                    val dm = activity.getSystemService(Context.DISPLAY_SERVICE) as? android.hardware.display.DisplayManager
                    dm?.getDisplay(android.view.Display.DEFAULT_DISPLAY)?.rotation
                }.onFailure { err -> Log.d(TAG, "DisplayManager rotation query failed: ${err.message}", err) }
                    .getOrNull()
            }
            return HardwareCameraPluginRules.surfaceRotationToDegrees(rotation ?: android.view.Surface.ROTATION_0)
        }

        internal fun queryActivityDisplayConfigKey(activity: Activity, rotationDegrees: Int): Long {
            val (w, h) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val bounds = runCatching { activity.windowManager.maximumWindowMetrics.bounds }
                    .onFailure { err -> Log.d(TAG, "Maximum window bounds query failed: ${err.message}", err) }
                    .getOrNull()
                (bounds?.width() ?: 0) to (bounds?.height() ?: 0)
            } else {
                val dm = activity.resources.displayMetrics
                dm.widthPixels to dm.heightPixels
            }
            return (rotationDegrees.toLong() shl DISPLAY_KEY_ROTATION_SHIFT) or
                ((w.toLong() and DISPLAY_KEY_EXTENT_MASK) shl DISPLAY_KEY_WIDTH_SHIFT) or
                (h.toLong() and DISPLAY_KEY_EXTENT_MASK)
        }

        /**
         * Returns `true` iff an existing swapchain `(existingWidth, existingHeight)` matches the
         * orientation, long-edge resolution, AND aspect ratio (within [maxRelativeAspectDiff],
         * default `1%`) of `(targetWidth, targetHeight)`.
         *
         * Rejects cross-lens mismatches such as `24mm` `4:3 (1.333)` vs `104mm` tele `1.453`
         * (`+9.1%` aspect delta) or `P010_HLG10` `16:9 (1.778)` so Vulkan never stretches pixels.
         */
        internal fun isSwapchainAspectCompatible(
            existingWidth: Int,
            existingHeight: Int,
            targetWidth: Int,
            targetHeight: Int,
            maxRelativeAspectDiff: Double = MAX_SWAPCHAIN_ASPECT_REL_DIFF,
        ): Boolean {
            if (existingWidth <= 0 || existingHeight <= 0 || targetWidth <= 0 || targetHeight <= 0) {
                return false
            }
            if ((existingWidth > existingHeight) != (targetWidth > targetHeight)) {
                return false
            }
            if (maxOf(existingWidth, existingHeight) != maxOf(targetWidth, targetHeight)) {
                return false
            }
            val existingAspect = existingWidth.toDouble() / existingHeight.toDouble()
            val targetAspect = targetWidth.toDouble() / targetHeight.toDouble()
            val relativeDiff = abs(existingAspect - targetAspect) / targetAspect
            return relativeDiff <= maxRelativeAspectDiff
        }
    }
}
