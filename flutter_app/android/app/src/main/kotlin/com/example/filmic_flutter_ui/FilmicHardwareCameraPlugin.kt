package com.example.filmic_flutter_ui

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraManager
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.util.Size
import android.view.Surface
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.view.TextureRegistry
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicReference

/**
 * Android Camera2 bridge for the Flutter Filmic studio.
 *
 * - Preview (`S1`): allocates a [TextureRegistry.SurfaceProducer] and attaches its
 *   [Surface] to the Camera2 preview session, returning `previewTextureId` and
 *   `previewRenderMode = "flutterTexture"`.
 * - Full-resolution capture (`S2`, `S6`): largest `RAW_SENSOR` stream (unbinned
 *   `SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION` on API 31+ quad-Bayer sensors) via
 *   [DngCreator][android.hardware.camera2.DngCreator], else the largest `JPEG`
 *   stream. Supports half-press AF lock + ZSL release (`S6`).
 * - System library (`S6`): writes JPEG + DNG with identical basename into
 *   `DCIM/Filmic` via [SystemMediaStoreWriter] on `com.filmic.camera/control`.
 * - Gravity on [CameraChannelContract.ORIENTATION_CHANNEL] ([GravityStreamHandler]).
 */
class FilmicHardwareCameraPlugin(
    private val activity: Activity,
    messenger: BinaryMessenger,
    private val textureRegistry: TextureRegistry? = null,
) : MethodChannel.MethodCallHandler {

    constructor(
        activity: Activity,
        flutterPluginBinding: FlutterPlugin.FlutterPluginBinding,
    ) : this(
        activity = activity,
        messenger = flutterPluginBinding.binaryMessenger,
        textureRegistry = flutterPluginBinding.textureRegistry,
    )

    private val channel = MethodChannel(messenger, CameraChannelContract.METHOD_CHANNEL).also {
        it.setMethodCallHandler(this)
    }
    private val controlChannel = MethodChannel(messenger, CameraChannelContract.CONTROL_CHANNEL).also {
        it.setMethodCallHandler(this)
    }
    private val orientationChannel = EventChannel(messenger, CameraChannelContract.ORIENTATION_CHANNEL).also {
        it.setStreamHandler(GravityStreamHandler(activity))
    }

    private val cameraManager: CameraManager? =
        activity.getSystemService(Context.CAMERA_SERVICE) as? CameraManager

    private val cameraThread = HandlerThread(CAMERA_THREAD_NAME).apply { start() }
    private val cameraHandler = Handler(cameraThread.looper)
    private val controlExecutor: ExecutorService = Executors.newSingleThreadExecutor()
    private val captureCache = CaptureCache(activity.cacheDir)
    private val stillCapture = StillCapture(cameraHandler, captureCache)
    private val videoRecordingSession = VideoRecordingSession(activity.cacheDir)
    private val mediaStoreWriter = SystemMediaStoreWriter(activity)

    /** Only touched on [controlExecutor]. */
    private var activeSession: ActiveCameraSession? = null
    private var selectedCameraIdOverride: String? = null
    private var previewSurfaceProducer: TextureRegistry.SurfaceProducer? = null
    private val latestPreviewRgb = AtomicReference<PreviewRgbSnapshot?>(null)

    private class PreviewRgbSnapshot(val width: Int, val height: Int, val rgbBytes: ByteArray)

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            CameraMethod.PROBE_CAPABILITIES -> runOnControl(result) {
                probeCapabilities(LensFacingWire.fromWire(call.requireArg(CameraArg.LENS_FACING)))
            }
            CameraMethod.START_LIVE_STREAM -> runOnControl(result) {
                startLiveStream(
                    Size(call.requireArg(CameraArg.WIDTH), call.requireArg(CameraArg.HEIGHT)),
                    LensFacingWire.fromWire(call.requireArg(CameraArg.LENS_FACING)),
                )
            }
            CameraMethod.POLL_PREVIEW_FRAME -> result.success(latestPreviewRgb.get()?.let { snapshot ->
                mapOf(
                    CameraKey.WIDTH to snapshot.width,
                    CameraKey.HEIGHT to snapshot.height,
                    CameraKey.RGB_BYTES to snapshot.rgbBytes,
                )
            })
            CameraMethod.CAPTURE_STILL_PHOTO -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                stillCapture.capture(active, parseStillRequest(call)).toChannelMap()
            }
            CameraMethod.PREPARE_SHUTTER_HALF_PRESS -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                active.prepareShutterHalfPress()
            }
            CameraMethod.RELEASE_SHUTTER_FROM_ZSL_RING -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                stillCapture.releaseFromZslRing(active, parseStillRequest(call)).toChannelMap()
            }
            CameraMethod.SAVE_TO_SYSTEM_LIBRARY -> runOnControl(result) {
                mediaStoreWriter.saveToSystemLibrary(
                    jpegPath = call.requireArg(CameraArg.JPEG_PATH),
                    basename = call.requireArg(CameraArg.BASENAME),
                    dngPath = call.argument<String>(CameraArg.DNG_PATH),
                    relativePath = call.argument<String>(CameraArg.RELATIVE_PATH)
                        ?: SystemMediaStoreWriter.DEFAULT_RELATIVE_PATH,
                )
            }
            CameraMethod.START_VIDEO_RECORDING -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                val exposureNs = call.argument<Number>(CameraArg.EXPOSURE_TIME_NS)?.toLong()
                if (exposureNs != null && exposureNs > 0L) {
                    active.setManualExposure(exposureTimeNs = exposureNs, iso = 400)
                }
                videoRecordingSession.startRecording(
                    selection = active.selection,
                    width = call.requireIntArg(CameraArg.WIDTH),
                    height = call.requireIntArg(CameraArg.HEIGHT),
                    fps = call.requireIntArg(CameraArg.FPS),
                    orientationDegrees = call.argument<Number>(CameraArg.ORIENTATION_DEGREES)?.toInt() ?: 0,
                    record10BitLog = call.argument<Boolean>(CameraArg.RECORD_10_BIT_LOG) ?: false,
                    logSource = call.argument<String>(CameraArg.LOG_SOURCE) ?: "none",
                    recipeJson = call.argument<String>(CameraArg.RECIPE_JSON),
                    enableAudio = call.argument<Boolean>(CameraArg.ENABLE_AUDIO) ?: true,
                )
            }
            CameraMethod.STOP_VIDEO_RECORDING -> runOnControl(result) {
                videoRecordingSession.stopRecording()
            }
            CameraMethod.BENCHMARK_VIDEO_MODES -> runOnControl(result) {
                videoRecordingSession.benchmarkVideoModes()
            }
            CameraMethod.DEVELOP_LOG_VIDEO_CLIP -> runOnControl(result) {
                videoRecordingSession.developLogVideoClip(
                    sourceClipPath = call.requireArg(CameraArg.SOURCE_CLIP_PATH),
                    outputClipPath = call.requireArg(CameraArg.OUTPUT_CLIP_PATH),
                    recipeJson = call.argument<String>(CameraArg.RECIPE_JSON) ?: "{}",
                    logSource = call.requireArg(CameraArg.LOG_SOURCE),
                )
            }
            CameraMethod.SELECT_PHYSICAL_CAMERA -> runOnControl(result) {
                selectPhysicalCamera(call.requireArg(CameraArg.CAMERA_ID))
            }
            CameraMethod.SET_FOCUS_METERING_POINT -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                active.setFocusMeteringPoint(
                    normX = call.requireDoubleArg(CameraArg.NORM_X),
                    normY = call.requireDoubleArg(CameraArg.NORM_Y),
                    sensorLeft = call.requireIntArg(CameraArg.SENSOR_LEFT),
                    sensorTop = call.requireIntArg(CameraArg.SENSOR_TOP),
                    sensorRight = call.requireIntArg(CameraArg.SENSOR_RIGHT),
                    sensorBottom = call.requireIntArg(CameraArg.SENSOR_BOTTOM),
                )
            }
            CameraMethod.SET_EXPOSURE_BIAS -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                active.setExposureBias(call.requireDoubleArg(CameraArg.EV_STOPS))
            }
            CameraMethod.SET_AE_AF_LOCK -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                active.setAeAfLock(call.requireArg(CameraArg.LOCKED))
            }
            CameraMethod.SET_MANUAL_FOCUS -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                active.setManualFocus(call.requireDoubleArg(CameraArg.FOCUS_DIOPTERS_OR_NORM))
            }
            CameraMethod.SET_MANUAL_EXPOSURE -> runOnControl(result) {
                val active = activeSession ?: throw CameraPluginException.NotActive()
                active.setManualExposure(
                    exposureTimeNs = call.requireLongArg(CameraArg.EXPOSURE_TIME_NS),
                    iso = call.requireIntArg(CameraArg.ISO),
                )
            }
            CameraMethod.STOP_LIVE_STREAM -> runOnControl(result) {
                videoRecordingSession.stopActiveSilently()
                closeActiveSession()
                true
            }
            else -> result.notImplemented()
        }
    }

    private fun parseStillRequest(call: MethodCall) = StillRequest(
        mode = CaptureModeWire.fromWire(call.requireArg(CameraArg.CAPTURE_MODE)),
        iso = call.requireIntArg(CameraArg.ISO),
        shutterSpeedS = call.requireDoubleArg(CameraArg.SHUTTER_SPEED_S),
        orientation = TiffOrientation.fromCode(call.requireIntArg(CameraArg.TIFF_ORIENTATION)),
    )

    private fun probeCapabilities(facing: LensFacingWire): Map<String, Any?> {
        val manager = cameraManager
            ?: return CameraSelector.noHardwareMap("CameraManager service unavailable")
        return try {
            val selection = resolveSelection(manager, facing)
            selection.toCapabilitiesMap()
        } catch (err: CameraPluginException.NoCamera) {
            CameraSelector.noHardwareMap(err.message ?: err.code)
        }
    }

    private fun selectPhysicalCamera(cameraId: String): Boolean {
        val manager = cameraManager ?: throw CameraPluginException.NoCamera("CameraManager service unavailable")
        val selection = CameraSelector.selectById(manager, cameraId)
        selectedCameraIdOverride = selection.cameraId
        val previous = activeSession
        if (previous != null) {
            val previewSize = previous.previewTarget
            val previewSurface = previous.previewSurface
            closeActiveSession()
            openSessionWithSelection(manager, selection, previewSize, previewSurface)
        }
        return true
    }

    private fun resolveSelection(manager: CameraManager, facing: LensFacingWire): CameraSelection {
        val overrideId = selectedCameraIdOverride
        if (overrideId != null) {
            try {
                val candidate = CameraSelector.selectById(manager, overrideId)
                if (candidate.lensFacing == facing) {
                    return candidate
                }
            } catch (err: CameraPluginException.NoCamera) {
                selectedCameraIdOverride = null
            }
        }
        return CameraSelector.select(manager, facing)
    }

    private fun startLiveStream(previewSize: Size, facing: LensFacingWire): Map<String, Any?> {
        val manager = cameraManager ?: throw CameraPluginException.NoCamera("CameraManager service unavailable")
        if (ContextCompat.checkSelfPermission(activity, Manifest.permission.CAMERA) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            activity.runOnUiThread {
                ActivityCompat.requestPermissions(
                    activity,
                    arrayOf(Manifest.permission.CAMERA),
                    CAMERA_PERMISSION_REQUEST_CODE,
                )
            }
            throw CameraPluginException.PermissionRequired()
        }
        closeActiveSession()
        val producer = previewSurfaceProducer ?: textureRegistry?.createSurfaceProducer()?.also {
            previewSurfaceProducer = it
        }
        producer?.setSize(previewSize.width, previewSize.height)
        val previewSurface = producer?.surface
        val textureId: Long? = producer?.id()
        val selection = resolveSelection(manager, facing)
        openSessionWithSelection(manager, selection, previewSize, previewSurface)
        val renderMode = if (textureId != null) {
            PREVIEW_RENDER_MODE_FLUTTER_TEXTURE
        } else {
            PREVIEW_RENDER_MODE_ENGINE_FRAME_STREAM
        }
        return mapOf(
            CameraKey.STARTED to true,
            CameraKey.PREVIEW_TEXTURE_ID to textureId,
            CameraKey.PREVIEW_RENDER_MODE to renderMode,
        )
    }

    private fun openSessionWithSelection(
        manager: CameraManager,
        selection: CameraSelection,
        previewSize: Size,
        previewSurface: Surface?,
    ) {
        activeSession = ActiveCameraSession.open(
            context = activity,
            manager = manager,
            selection = selection,
            previewTarget = previewSize,
            handler = cameraHandler,
            previewSurface = previewSurface,
        ) { reader ->
            val image = reader.acquireLatestImage() ?: return@open
            image.use { frame ->
                latestPreviewRgb.set(
                    PreviewRgbSnapshot(
                        previewSize.width,
                        previewSize.height,
                        YuvPreviewConverter.toRgb(frame, previewSize.width, previewSize.height),
                    ),
                )
            }
        }
    }

    private fun closeActiveSession() {
        activeSession?.close()
        activeSession = null
        latestPreviewRgb.set(null)
    }

    /** Runs [block] on [controlExecutor] and reports its value or typed error on the UI thread. */
    private fun runOnControl(result: MethodChannel.Result, block: () -> Any?) {
        controlExecutor.execute {
            try {
                val value = block()
                activity.runOnUiThread { result.success(value) }
            } catch (err: CameraPluginException) {
                Log.e(TAG, "Camera call failed (${err.code})", err)
                activity.runOnUiThread { result.error(err.code, err.message, null) }
            } catch (err: CameraAccessException) {
                Log.e(TAG, "Camera access failed", err)
                activity.runOnUiThread { result.error(CameraErrorCode.CAPTURE_FAILED, err.message, err.reason) }
            } catch (err: IllegalStateException) {
                Log.e(TAG, "Camera in illegal state", err)
                activity.runOnUiThread { result.error(CameraErrorCode.CAPTURE_FAILED, err.message, null) }
            }
        }
    }

    fun dispose() {
        channel.setMethodCallHandler(null)
        controlChannel.setMethodCallHandler(null)
        orientationChannel.setStreamHandler(null)
        controlExecutor.execute {
            closeActiveSession()
            previewSurfaceProducer?.release()
            previewSurfaceProducer = null
        }
        controlExecutor.shutdown()
        cameraThread.quitSafely()
    }

    private companion object {
        const val TAG = "FilmicHwCameraPlugin"
        const val CAMERA_THREAD_NAME = "FilmicCamera2Callbacks"
        const val CAMERA_PERMISSION_REQUEST_CODE = 4201
        const val PREVIEW_RENDER_MODE_FLUTTER_TEXTURE = "flutterTexture"
        const val PREVIEW_RENDER_MODE_ENGINE_FRAME_STREAM = "engineFrameStream"
    }
}

/** Typed required argument; missing or mistyped values are [CameraPluginException.InvalidArgument]. */
private inline fun <reified T> MethodCall.requireArg(key: String): T {
    val value: Any? = argument(key)
    return value as? T
        ?: throw CameraPluginException.InvalidArgument("Argument '$key' must be ${T::class.java.simpleName}, got $value")
}

private fun MethodCall.requireIntArg(key: String): Int {
    val value: Any? = argument(key)
    return (value as? Number)?.toInt()
        ?: throw CameraPluginException.InvalidArgument("Argument '$key' must be Int, got $value")
}

private fun MethodCall.requireLongArg(key: String): Long {
    val value: Any? = argument(key)
    return (value as? Number)?.toLong()
        ?: throw CameraPluginException.InvalidArgument("Argument '$key' must be Long, got $value")
}

private fun MethodCall.requireDoubleArg(key: String): Double {
    val value: Any? = argument(key)
    return (value as? Number)?.toDouble()
        ?: throw CameraPluginException.InvalidArgument("Argument '$key' must be Double, got $value")
}
