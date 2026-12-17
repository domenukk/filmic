package co.dmnk.filmic

import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.android.FlutterSurfaceView
import io.flutter.embedding.android.FlutterTextureView
import io.flutter.embedding.engine.FlutterEngine
import kotlin.math.min
import kotlin.math.roundToInt

class MainActivity : FlutterActivity() {
    private var hardwareCameraPlugin: FilmicHardwareCameraPlugin? = null
    private var nativeSharePlugin: FilmicNativeSharePlugin? = null
    private var externalMediaImportChannel: ExternalMediaImportChannel? = null
    private var usbTetherServer: AdbTetherCameraServer? = null
    private var displayListener: DisplayManager.DisplayListener? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val keepScreenOnController = ForegroundKeepScreenOnController(
        scheduleIdleCheck = { delayMs, task ->
            mainHandler.removeCallbacks(task)
            mainHandler.postDelayed(task, delayMs)
        },
        cancelIdleCheck = { task -> mainHandler.removeCallbacks(task) },
        isBusyProvider = {
            hardwareCameraPlugin?.isBusyRecordingOrCapturing == true ||
                FilmicVideoDevelopService.activeFilePaths().isNotEmpty()
        },
        applyKeepScreenOnFlag = { keepOn ->
            val activeWindow = window ?: return@ForegroundKeepScreenOnController
            if (keepOn) {
                activeWindow.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                activeWindow.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
        },
    )

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        maybeStartUsbTetherServer(intent)
        externalMediaImportChannel?.handleIncomingIntent(intent)
    }

    private fun maybeStartUsbTetherServer(candidate: Intent?) {
        if (!AdbTetherCameraServer.isRequestedByIntent(candidate)) {
            return
        }
        val server = usbTetherServer ?: AdbTetherCameraServer { hardwareCameraPlugin }.also {
            usbTetherServer = it
        }
        server.startIfNeeded()
    }

    private fun disableDefaultSystemFocusHighlight() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            return
        }
        val decorRoot = window?.decorView ?: return
        disableDefaultFocusHighlightOnViewTree(decorRoot)
        val contentRoot = findViewById<View>(android.R.id.content)
        if (contentRoot != null && contentRoot.parent == null) {
            disableDefaultFocusHighlightOnViewTree(contentRoot)
        }
    }

    override fun onFlutterSurfaceViewCreated(flutterSurfaceView: FlutterSurfaceView) {
        super.onFlutterSurfaceViewCreated(flutterSurfaceView)
        disableDefaultFocusHighlightOnViewTree(flutterSurfaceView)
    }

    override fun onFlutterTextureViewCreated(flutterTextureView: FlutterTextureView) {
        super.onFlutterTextureViewCreated(flutterTextureView)
        disableDefaultFocusHighlightOnViewTree(flutterTextureView)
    }

    private fun configureEdgeToEdgeSystemBars() {
        val activeWindow = window ?: return
        WindowCompat.setDecorFitsSystemWindows(activeWindow, false)
        val insetsController = WindowInsetsControllerCompat(activeWindow, activeWindow.decorView)
        insetsController.isAppearanceLightStatusBars = false
        insetsController.isAppearanceLightNavigationBars = false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            // Status bar contrast scrim is already disabled across API 29..34 via theme
            // styles (`android:enforceStatusBarContrast`) and Flutter `SystemChrome`, and
            // is removed by the platform on API 35+. Navigation bar contrast stays active
            // on API 29..36+ unless explicitly cleared here.
            activeWindow.isNavigationBarContrastEnforced = false
        }
        val attrs = activeWindow.attributes
        attrs.rotationAnimation = rotationAnimationModeForSdk(Build.VERSION.SDK_INT)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            attrs.layoutInDisplayCutoutMode = displayCutoutModeForSdk(Build.VERSION.SDK_INT)
        }
        activeWindow.attributes = attrs
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        StartupTrace.mark("activity onCreate")
        super.onCreate(savedInstanceState)
        configureEdgeToEdgeSystemBars()
        disableDefaultSystemFocusHighlight()
        applyDeviceOrientationPolicy(resources.configuration)
        registerFoldableDisplayListener()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyDeviceOrientationPolicy(newConfig)
        hardwareCameraPlugin?.onDisplayOrConfigurationChanged()
    }

    private fun registerFoldableDisplayListener() {
        val displayManager = getSystemService(DisplayManager::class.java) ?: return
        val listener = object : DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) = Unit
            override fun onDisplayRemoved(displayId: Int) = Unit
            override fun onDisplayChanged(displayId: Int) {
                applyDeviceOrientationPolicy(resources.configuration)
                hardwareCameraPlugin?.onDisplayOrConfigurationChanged()
            }
        }
        displayListener = listener
        displayManager.registerDisplayListener(listener, Handler(Looper.getMainLooper()))
    }

    private fun unregisterFoldableDisplayListener() {
        val listener = displayListener ?: return
        displayListener = null
        getSystemService(DisplayManager::class.java)?.unregisterDisplayListener(listener)
    }

    /**
     * Phones (`smallestScreenWidthDp < 600`) keep a fixed portrait camera chassis, while tablets
     * and unfolded foldables (`>= 600dp`) lock to the display's natural orientation via
     * [ActivityInfo.SCREEN_ORIENTATION_NOSENSOR] so turning the device never tears or rotates the
     * live camera surface — only on-screen HUD icons and controls smoothly counter-rotate via
     * gravity.
     *
     * Queries `maximumWindowMetrics` on API 30+ alongside `config.smallestScreenWidthDp` so an
     * Activity launched on a folded cover display (`< 600dp`) and subsequently unfolded (`>= 600dp`)
     * switches from `PORTRAIT` to `NOSENSOR` and is never trapped inside Android's portrait
     * size-compat letterbox.
     */
    private fun applyDeviceOrientationPolicy(config: Configuration) {
        val metrics = resources.displayMetrics
        val (maxW, maxH) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds = windowManager.maximumWindowMetrics.bounds
            bounds.width() to bounds.height()
        } else {
            metrics.widthPixels to metrics.heightPixels
        }
        val effectiveSwDp = effectiveSmallestScreenWidthDp(
            configSmallestWidthDp = config.smallestScreenWidthDp,
            maxBoundsWidthPx = maxW,
            maxBoundsHeightPx = maxH,
            density = metrics.density,
        )
        val targetOrientation = targetScreenOrientationForSmallestWidthDp(effectiveSwDp)
        if (requestedOrientation != targetOrientation) {
            requestedOrientation = targetOrientation
        }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        disableDefaultSystemFocusHighlight()
        hardwareCameraPlugin?.dispose()
        hardwareCameraPlugin = FilmicHardwareCameraPlugin(
            activity = this,
            messenger = flutterEngine.dartExecutor.binaryMessenger,
            textureRegistry = flutterEngine.renderer,
        )
        nativeSharePlugin?.detach()
        nativeSharePlugin = FilmicNativeSharePlugin(
            appContext = applicationContext,
            activity = this,
        ).also { it.attach(flutterEngine.dartExecutor.binaryMessenger) }
        externalMediaImportChannel?.detach()
        externalMediaImportChannel = ExternalMediaImportChannel(
            appContext = applicationContext,
            onMediaStoreLocationPermissionNeeded = {
                hardwareCameraPlugin?.requestMediaLocationPermissionIfNeeded()
            },
        ).also {
            it.attach(flutterEngine.dartExecutor.binaryMessenger)
            it.handleIncomingIntent(intent)
        }
        maybeStartUsbTetherServer(intent)
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        usbTetherServer?.close()
        usbTetherServer = null
        externalMediaImportChannel?.detach()
        externalMediaImportChannel = null
        nativeSharePlugin?.detach()
        nativeSharePlugin = null
        hardwareCameraPlugin?.dispose()
        hardwareCameraPlugin = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    override fun onResume() {
        super.onResume()
        disableDefaultSystemFocusHighlight()
        applyDeviceOrientationPolicy(resources.configuration)
        nativeSharePlugin?.setActivity(this)
        hardwareCameraPlugin?.onResume()
        keepScreenOnController.onResumed()
    }

    override fun onUserInteraction() {
        super.onUserInteraction()
        keepScreenOnController.onUserInteraction()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        disableDefaultSystemFocusHighlight()
    }

    override fun onPause() {
        keepScreenOnController.onPausedOrStopped()
        nativeSharePlugin?.setActivity(null)
        hardwareCameraPlugin?.onPause()
        super.onPause()
    }

    override fun onStop() {
        keepScreenOnController.onPausedOrStopped()
        hardwareCameraPlugin?.onStop()
        super.onStop()
    }

    override fun onDestroy() {
        keepScreenOnController.onPausedOrStopped()
        unregisterFoldableDisplayListener()
        usbTetherServer?.close()
        usbTetherServer = null
        externalMediaImportChannel?.detach()
        externalMediaImportChannel = null
        nativeSharePlugin?.detach()
        nativeSharePlugin = null
        hardwareCameraPlugin?.onDestroy()
        hardwareCameraPlugin = null
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        hardwareCameraPlugin?.onRequestPermissionsResult(requestCode, grantResults, permissions)
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        keepScreenOnController.onUserInteraction()
        if (hardwareCameraPlugin?.handleHardwareKeyEvent(event.keyCode, event) == true) {
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    companion object {
        internal const val TABLET_SMALLEST_WIDTH_DP = 600

        internal interface FocusHighlightTreeAdapter<N : Any> {
            fun disableFocusHighlight(node: N)
            fun isViewGroup(node: N): Boolean
            fun childCount(group: N): Int
            fun childAt(group: N, index: Int): N?
            fun attachHierarchyListener(group: N, onChildAdded: (N) -> Unit)
        }

        private object AndroidViewFocusHighlightAdapter : FocusHighlightTreeAdapter<View> {
            private val hierarchyListener = object : ViewGroup.OnHierarchyChangeListener {
                override fun onChildViewAdded(parent: View?, child: View?) {
                    if (child != null) {
                        disableDefaultFocusHighlightOnViewTree(child)
                    }
                }

                override fun onChildViewRemoved(parent: View?, child: View?) = Unit
            }

            override fun disableFocusHighlight(node: View) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    node.defaultFocusHighlightEnabled = false
                }
            }

            override fun isViewGroup(node: View): Boolean = node is ViewGroup

            override fun childCount(group: View): Int = (group as ViewGroup).childCount

            override fun childAt(group: View, index: Int): View? = (group as ViewGroup).getChildAt(index)

            override fun attachHierarchyListener(group: View, onChildAdded: (View) -> Unit) {
                (group as ViewGroup).setOnHierarchyChangeListener(hierarchyListener)
            }
        }

        internal fun disableDefaultFocusHighlightOnViewTree(root: View) {
            disableFocusHighlightTree(
                root = root,
                sdkInt = Build.VERSION.SDK_INT,
                adapter = AndroidViewFocusHighlightAdapter,
            )
        }

        internal fun <N : Any> disableFocusHighlightTree(
            root: N,
            sdkInt: Int,
            adapter: FocusHighlightTreeAdapter<N>,
        ) {
            if (sdkInt < Build.VERSION_CODES.O) {
                return
            }
            visitFocusHighlightNode(root, adapter)
        }

        private fun <N : Any> visitFocusHighlightNode(
            node: N,
            adapter: FocusHighlightTreeAdapter<N>,
        ) {
            adapter.disableFocusHighlight(node)
            if (adapter.isViewGroup(node)) {
                adapter.attachHierarchyListener(node) { addedChild ->
                    visitFocusHighlightNode(addedChild, adapter)
                }
                val count = adapter.childCount(node)
                for (index in 0 until count) {
                    val child = adapter.childAt(node, index)
                    if (child != null) {
                        visitFocusHighlightNode(child, adapter)
                    }
                }
            }
        }

        internal fun effectiveSmallestScreenWidthDp(
            configSmallestWidthDp: Int,
            maxBoundsWidthPx: Int,
            maxBoundsHeightPx: Int,
            density: Float,
        ): Int {
            if (density <= 0f || maxBoundsWidthPx <= 0 || maxBoundsHeightPx <= 0) {
                return configSmallestWidthDp
            }
            val displayShortestDp = (min(maxBoundsWidthPx, maxBoundsHeightPx) / density).roundToInt()
            return maxOf(configSmallestWidthDp, displayShortestDp)
        }

        internal fun targetScreenOrientationForSmallestWidthDp(smallestWidthDp: Int): Int =
            if (smallestWidthDp < TABLET_SMALLEST_WIDTH_DP) {
                ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            } else {
                ActivityInfo.SCREEN_ORIENTATION_NOSENSOR
            }

        internal fun rotationAnimationModeForSdk(sdkInt: Int): Int =
            if (sdkInt >= Build.VERSION_CODES.O) {
                WindowManager.LayoutParams.ROTATION_ANIMATION_SEAMLESS
            } else {
                WindowManager.LayoutParams.ROTATION_ANIMATION_JUMPCUT
            }

        internal fun displayCutoutModeForSdk(sdkInt: Int): Int =
            if (sdkInt >= Build.VERSION_CODES.R) {
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            } else {
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
    }
}

/**
 * Battery- and thermal-safe window-scoped `FLAG_KEEP_SCREEN_ON` controller:
 * - Applies `FLAG_KEEP_SCREEN_ON` ONLY while the Activity is resumed in foreground.
 * - Immediately clears the flag on `onPause`/`onStop`/`onDestroy`.
 * - Releases the flag after [idleTimeoutMs] (`2 minutes`) of untouched idle viewfinder whenever
 *   neither video recording nor capture/develop work is active, so an unattended phone sleeps
 *   cleanly without overheating.
 */
internal class ForegroundKeepScreenOnController(
    private val scheduleIdleCheck: (Long, Runnable) -> Unit,
    private val cancelIdleCheck: (Runnable) -> Unit,
    private val isBusyProvider: () -> Boolean,
    private val applyKeepScreenOnFlag: (Boolean) -> Unit,
    private val idleTimeoutMs: Long = IDLE_KEEP_SCREEN_ON_TIMEOUT_MS,
) {
    private var isResumed: Boolean = false
    private var isFlagApplied: Boolean = false

    internal val isKeepScreenOnActive: Boolean
        get() = isFlagApplied

    private val idleCheckRunnable = Runnable { onIdleTimeoutFired() }

    fun onResumed() {
        isResumed = true
        setKeepScreenOn(true)
        scheduleIdleCheck(idleTimeoutMs, idleCheckRunnable)
    }

    fun onUserInteraction() {
        if (!isResumed) {
            return
        }
        setKeepScreenOn(true)
        scheduleIdleCheck(idleTimeoutMs, idleCheckRunnable)
    }

    fun onIdleTimeoutFired() {
        if (!isResumed) {
            setKeepScreenOn(false)
            return
        }
        if (isBusyProvider()) {
            setKeepScreenOn(true)
            scheduleIdleCheck(idleTimeoutMs, idleCheckRunnable)
            return
        }
        setKeepScreenOn(false)
    }

    fun onPausedOrStopped() {
        isResumed = false
        cancelIdleCheck(idleCheckRunnable)
        setKeepScreenOn(false)
    }

    private fun setKeepScreenOn(enabled: Boolean) {
        if (isFlagApplied == enabled) {
            return
        }
        isFlagApplied = enabled
        applyKeepScreenOnFlag(enabled)
    }

    companion object {
        internal const val IDLE_KEEP_SCREEN_ON_TIMEOUT_MS = 120_000L
    }
}
