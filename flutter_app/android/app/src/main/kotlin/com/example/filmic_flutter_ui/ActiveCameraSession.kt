package com.example.filmic_flutter_ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.ImageFormat
import android.graphics.Rect
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.MeteringRectangle
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.SystemClock
import android.util.Log
import android.util.Size
import android.view.Surface
import androidx.core.content.ContextCompat
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * An open Camera2 device with a running preview and full-resolution RAW /
 * JPEG readers attached.
 *
 * [open] blocks while Camera2 calls back on [Handler]; it must therefore be
 * called from a thread other than the handler's looper.
 */
class ActiveCameraSession private constructor(
    val selection: CameraSelection,
    val device: CameraDevice,
    val session: CameraCaptureSession,
    private val previewReader: ImageReader,
    val previewSurface: Surface?,
    val rawReader: ImageReader?,
    val jpegReader: ImageReader,
    val previewTarget: Size,
    private val handler: Handler,
) {
    private var meteringRegions: Array<MeteringRectangle>? = null
    private var exposureCompensationIndex: Int = 0
    private var aeLocked: Boolean = false
    private var afLocked: Boolean = false
    private var manualFocusDiopters: Float? = null
    private var manualExposureTimeNs: Long? = null
    private var manualIso: Int? = null
    @Volatile
    var halfPressArmedAtMs: Long = 0L
        private set

    fun setFocusMeteringPoint(
        normX: Double,
        normY: Double,
        sensorLeft: Int,
        sensorTop: Int,
        sensorRight: Int,
        sensorBottom: Int,
    ): Boolean {
        val activeRect: Rect = selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE)
            ?: Rect(0, 0, selection.negativeSize.width, selection.negativeSize.height)
        val regionRect = buildMeteringRect(activeRect, normX, normY, sensorLeft, sensorTop, sensorRight, sensorBottom)
        val region = MeteringRectangle(regionRect, MeteringRectangle.METERING_WEIGHT_MAX)
        meteringRegions = arrayOf(region)
        manualFocusDiopters = null
        afLocked = false
        updateRepeatingPreview(triggerAf = true)
        return true
    }

    fun setExposureBias(evStops: Double): Boolean {
        val step = selection.stepEv
        val range = selection.characteristics.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
        if (step > 0.0 && range != null) {
            exposureCompensationIndex = (evStops / step).roundToInt().coerceIn(range.lower, range.upper)
        }
        manualExposureTimeNs = null
        manualIso = null
        updateRepeatingPreview(triggerAf = false)
        return true
    }

    fun setAeAfLock(locked: Boolean): Boolean {
        aeLocked = locked
        afLocked = locked
        updateRepeatingPreview(triggerAf = false)
        return true
    }

    fun setManualFocus(focusDioptersOrNorm: Double): Boolean {
        val maxDiopters = selection.minFocusDistanceDiopters.toFloat().coerceAtLeast(0.0f)
        val clamped = focusDioptersOrNorm.toFloat().coerceIn(0.0f, maxDiopters)
        manualFocusDiopters = clamped
        meteringRegions = null
        updateRepeatingPreview(triggerAf = false)
        return true
    }

    fun setManualExposure(exposureTimeNs: Long, iso: Int): Boolean {
        val expRange = selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
        val isoRange = selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
        manualExposureTimeNs = if (expRange != null) {
            exposureTimeNs.coerceIn(expRange.lower, expRange.upper)
        } else {
            exposureTimeNs.coerceAtLeast(1L)
        }
        manualIso = if (isoRange != null) {
            iso.coerceIn(isoRange.lower, isoRange.upper)
        } else {
            iso.coerceAtLeast(MIN_ISO_FALLBACK)
        }
        aeLocked = false
        updateRepeatingPreview(triggerAf = false)
        return true
    }

    private fun buildMeteringRect(
        activeRect: Rect,
        normX: Double,
        normY: Double,
        sensorLeft: Int,
        sensorTop: Int,
        sensorRight: Int,
        sensorBottom: Int,
    ): Rect {
        val width = activeRect.width().coerceAtLeast(MIN_METERING_SPAN_PX)
        val height = activeRect.height().coerceAtLeast(MIN_METERING_SPAN_PX)
        if (sensorRight > sensorLeft && sensorBottom > sensorTop) {
            val left = sensorLeft.coerceIn(activeRect.left, (activeRect.right - MIN_METERING_SPAN_PX).coerceAtLeast(activeRect.left))
            val top = sensorTop.coerceIn(activeRect.top, (activeRect.bottom - MIN_METERING_SPAN_PX).coerceAtLeast(activeRect.top))
            val right = sensorRight.coerceIn(left + 1, activeRect.right)
            val bottom = sensorBottom.coerceIn(top + 1, activeRect.bottom)
            return Rect(left, top, right, bottom)
        }
        val halfSpanX = (width * DEFAULT_METERING_HALF_FRACTION).roundToInt().coerceAtLeast(MIN_METERING_SPAN_PX / 2)
        val halfSpanY = (height * DEFAULT_METERING_HALF_FRACTION).roundToInt().coerceAtLeast(MIN_METERING_SPAN_PX / 2)
        val cx = (activeRect.left + (normX.coerceIn(0.0, 1.0) * width).roundToInt()).coerceIn(activeRect.left, activeRect.right)
        val cy = (activeRect.top + (normY.coerceIn(0.0, 1.0) * height).roundToInt()).coerceIn(activeRect.top, activeRect.bottom)
        val left = (cx - halfSpanX).coerceIn(activeRect.left, (activeRect.right - MIN_METERING_SPAN_PX).coerceAtLeast(activeRect.left))
        val top = (cy - halfSpanY).coerceIn(activeRect.top, (activeRect.bottom - MIN_METERING_SPAN_PX).coerceAtLeast(activeRect.top))
        val right = (cx + halfSpanX).coerceIn(left + 1, activeRect.right)
        val bottom = (cy + halfSpanY).coerceIn(top + 1, activeRect.bottom)
        return Rect(left, top, right, bottom)
    }

    /**
     * Half-presses the shutter (`S6`): triggers `CONTROL_AF_TRIGGER_START` and
     * `CONTROL_AE_PRECAPTURE_TRIGGER_START` on the active session so ZSL release
     * fires with locked focus and exposure.
     */
    fun prepareShutterHalfPress(): Boolean {
        halfPressArmedAtMs = SystemClock.elapsedRealtime()
        val triggerBuilder = buildPreviewBuilder().apply {
            set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_START)
            set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, CameraMetadata.CONTROL_AE_PRECAPTURE_TRIGGER_START)
        }
        session.capture(triggerBuilder.build(), null, handler)
        return true
    }

    private fun buildPreviewBuilder(): CaptureRequest.Builder =
        device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
            addTarget(previewReader.surface)
            previewSurface?.let { surface -> addTarget(surface) }
            StillRequests.applyRawPurity(this)
            val regions = meteringRegions
            if (regions != null) {
                if (selection.supportsFocusRegions) {
                    set(CaptureRequest.CONTROL_AF_REGIONS, regions)
                }
                if (selection.supportsExposureRegions) {
                    set(CaptureRequest.CONTROL_AE_REGIONS, regions)
                }
            }
            val focusDiopters = manualFocusDiopters
            if (focusDiopters != null) {
                set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_OFF)
                set(CaptureRequest.LENS_FOCUS_DISTANCE, focusDiopters)
            } else if (afLocked || regions != null) {
                set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_AUTO)
            } else {
                set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
            }

            val expNs = manualExposureTimeNs
            val isoVal = manualIso
            if (expNs != null && isoVal != null) {
                set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_OFF)
                set(CaptureRequest.SENSOR_EXPOSURE_TIME, expNs)
                set(CaptureRequest.SENSOR_SENSITIVITY, isoVal)
            } else {
                set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_ON)
                set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, exposureCompensationIndex)
                set(CaptureRequest.CONTROL_AE_LOCK, aeLocked)
            }
        }

    private fun updateRepeatingPreview(triggerAf: Boolean) {
        val builder = buildPreviewBuilder()
        session.setRepeatingRequest(builder.build(), null, handler)
        if (triggerAf) {
            val triggerBuilder = buildPreviewBuilder().apply {
                set(CaptureRequest.CONTROL_AF_TRIGGER, CameraMetadata.CONTROL_AF_TRIGGER_START)
            }
            session.capture(triggerBuilder.build(), null, handler)
        }
    }

    fun close() {
        closeQuietly("capture session") { session.close() }
        closeQuietly("camera device") { device.close() }
        closeReaders(previewReader, rawReader, jpegReader)
    }

    companion object {
        private const val TAG = "FilmicCameraSession"
        private const val PREVIEW_IMAGE_BUFFER_COUNT = 3
        private const val RAW_IMAGE_BUFFER_COUNT = 6
        private const val JPEG_IMAGE_BUFFER_COUNT = 2
        private const val OPEN_TIMEOUT_SECONDS = 5L
        private const val MIN_METERING_SPAN_PX = 16
        private const val DEFAULT_METERING_HALF_FRACTION = 0.06
        private const val MIN_ISO_FALLBACK = 50

        /** Opens [selection], starts the preview and returns the live session. */
        fun open(
            context: Context,
            manager: CameraManager,
            selection: CameraSelection,
            previewTarget: Size,
            handler: Handler,
            previewSurface: Surface? = null,
            previewListener: ImageReader.OnImageAvailableListener,
        ): ActiveCameraSession {
            val previewReader = newPreviewReader(selection.characteristics, previewTarget).apply {
                setOnImageAvailableListener(previewListener, handler)
            }
            val rawReader = selection.raw?.let { spec ->
                ImageReader.newInstance(spec.size.width, spec.size.height, ImageFormat.RAW_SENSOR, RAW_IMAGE_BUFFER_COUNT)
            }
            val jpegReader = ImageReader.newInstance(
                selection.jpeg.size.width,
                selection.jpeg.size.height,
                ImageFormat.JPEG,
                JPEG_IMAGE_BUFFER_COUNT,
            )
            var device: CameraDevice? = null
            try {
                val opened = openDevice(context, manager, selection.cameraId, handler)
                device = opened
                val rawOutput = selection.raw?.let { spec ->
                    rawReader?.let { reader -> SessionOutput(reader.surface, spec.readout) }
                }
                val textureOutput = previewSurface?.let { surface ->
                    SessionOutput(surface, SensorReadout.STANDARD)
                }
                val outputs = listOfNotNull(
                    SessionOutput(previewReader.surface, SensorReadout.STANDARD),
                    textureOutput,
                    rawOutput,
                    SessionOutput(jpegReader.surface, selection.jpeg.readout),
                )
                val session = createSession(opened, outputs, handler)
                val previewRequest = opened.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                    addTarget(previewReader.surface)
                    previewSurface?.let { surface -> addTarget(surface) }
                    StillRequests.applyRawPurity(this)
                }.build()
                session.setRepeatingRequest(previewRequest, null, handler)
                return ActiveCameraSession(
                    selection = selection,
                    device = opened,
                    session = session,
                    previewReader = previewReader,
                    previewSurface = previewSurface,
                    rawReader = rawReader,
                    jpegReader = jpegReader,
                    previewTarget = previewTarget,
                    handler = handler,
                )
            } catch (err: Exception) {
                device?.let { d -> closeQuietly("camera device") { d.close() } }
                closeReaders(previewReader, rawReader, jpegReader)
                throw err
            }
        }

        private fun newPreviewReader(chars: CameraCharacteristics, target: Size): ImageReader {
            val sizes = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
                ?.getOutputSizes(ImageFormat.YUV_420_888)
            val size = sizes?.minByOrNull { abs(it.width - target.width) + abs(it.height - target.height) }
                ?: throw CameraPluginException.NoCamera("Camera lists no YUV_420_888 preview size")
            return ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, PREVIEW_IMAGE_BUFFER_COUNT)
        }

        private fun openDevice(
            context: Context,
            manager: CameraManager,
            cameraId: String,
            handler: Handler,
        ): CameraDevice {
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) !=
                PackageManager.PERMISSION_GRANTED
            ) {
                throw CameraPluginException.PermissionRequired()
            }
            val latch = CountDownLatch(1)
            val opened = AtomicReference<CameraDevice?>(null)
            val failure = AtomicReference<String?>(null)
            manager.openCamera(
                cameraId,
                object : CameraDevice.StateCallback() {
                    override fun onOpened(camera: CameraDevice) {
                        opened.set(camera)
                        latch.countDown()
                    }

                    override fun onDisconnected(camera: CameraDevice) {
                        failure.set("camera $cameraId disconnected")
                        camera.close()
                        latch.countDown()
                    }

                    override fun onError(camera: CameraDevice, error: Int) {
                        failure.set("camera $cameraId error $error")
                        camera.close()
                        latch.countDown()
                    }
                },
                handler,
            )
            if (!latch.await(OPEN_TIMEOUT_SECONDS, TimeUnit.SECONDS)) {
                throw CameraPluginException.OpenFailed("Timed out opening camera $cameraId")
            }
            return opened.get()
                ?: throw CameraPluginException.OpenFailed(failure.get() ?: "camera $cameraId did not open")
        }

        private data class SessionOutput(val surface: Surface, val readout: SensorReadout)

        private fun createSession(
            device: CameraDevice,
            outputs: List<SessionOutput>,
            handler: Handler,
        ): CameraCaptureSession {
            val latch = CountDownLatch(1)
            val created = AtomicReference<CameraCaptureSession?>(null)
            val callback = object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(session: CameraCaptureSession) {
                    created.set(session)
                    latch.countDown()
                }

                override fun onConfigureFailed(session: CameraCaptureSession) {
                    latch.countDown()
                }
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                val executor = Executor { command -> handler.post(command) }
                val configurations = outputs.map { output -> outputConfiguration(output) }
                device.createCaptureSession(
                    SessionConfiguration(SessionConfiguration.SESSION_REGULAR, configurations, executor, callback),
                )
            } else {
                // Android 5-8 only offer the (API 30-deprecated) surface-list overload.
                device.createCaptureSession(outputs.map { it.surface }, callback, handler)
            }
            if (!latch.await(OPEN_TIMEOUT_SECONDS, TimeUnit.SECONDS)) {
                throw CameraPluginException.SessionConfigureFailed("Timed out configuring capture session")
            }
            return created.get() ?: throw CameraPluginException.SessionConfigureFailed(
                "Camera rejected outputs ${outputs.map { it.readout.wire }}",
            )
        }

        private fun outputConfiguration(output: SessionOutput): OutputConfiguration {
            val configuration = OutputConfiguration(output.surface)
            if (output.readout == SensorReadout.MAXIMUM_RESOLUTION && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                configuration.addSensorPixelModeUsed(CameraMetadata.SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION)
            }
            return configuration
        }

        private fun closeReaders(vararg readers: ImageReader?) {
            readers.forEach { reader -> reader?.close() }
        }

        private fun closeQuietly(what: String, block: () -> Unit) {
            try {
                block()
            } catch (err: IllegalStateException) {
                Log.w(TAG, "Closing $what failed", err)
            }
        }
    }
}
