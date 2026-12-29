package co.dmnk.filmic

import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.params.DynamicRangeProfiles
import android.hardware.camera2.params.OutputConfiguration
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.util.Log
import android.util.Size
import android.view.Surface
import androidx.annotation.RequiresApi
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Session open, HLG10 hardware-Surface session reconfiguration, temporary max-resolution RAW
 * session swapping, and safe reader/device teardown helpers for [ActiveCameraSession].
 */
internal object ActiveCameraSessionLifecycle {
    private const val TAG = "FilmicCameraSession"
    private const val MIN_RAW_IMAGE_BUFFER_COUNT = 2
    private const val MAX_STANDARD_RAW_IMAGE_BUFFER_COUNT = 8
    private const val MAX_RAW_POOL_BYTES = 200L * 1024L * 1024L
    private const val RAW16_BYTES_PER_PIXEL = 2L
    private const val RAW10_BITS_PER_PIXEL = 10L
    private const val RAW12_BITS_PER_PIXEL = 12L
    private const val BITS_PER_BYTE = 8L
    const val MAX_RAW_IMAGE_BUFFER_COUNT = 2
    private const val JPEG_IMAGE_BUFFER_COUNT = 4
    const val P010_PREVIEW_IMAGE_BUFFER_COUNT = 8
    const val OPEN_TIMEOUT_SECONDS = 5L
    private const val PREFERRED_SENSOR_YUV_WIDTH = 1920
    private const val PREFERRED_SENSOR_YUV_HEIGHT = 1440

    internal fun computeRawImageBufferCount(width: Int, height: Int, format: Int): Int {
        if (width <= 0 || height <= 0) {
            return MIN_RAW_IMAGE_BUFFER_COUNT
        }
        val pixels = width.toLong() * height.toLong()
        val frameBytes = when (format) {
            ImageFormat.RAW10 -> (pixels * RAW10_BITS_PER_PIXEL + BITS_PER_BYTE - 1L) / BITS_PER_BYTE
            ImageFormat.RAW12 -> (pixels * RAW12_BITS_PER_PIXEL + BITS_PER_BYTE - 1L) / BITS_PER_BYTE
            else -> pixels * RAW16_BYTES_PER_PIXEL
        }.coerceAtLeast(1L)
        return (MAX_RAW_POOL_BYTES / frameBytes)
            .toInt()
            .coerceIn(MIN_RAW_IMAGE_BUFFER_COUNT, MAX_STANDARD_RAW_IMAGE_BUFFER_COUNT)
    }

    internal class OpenedSessionHandles(
        val device: CameraDevice,
        val session: CameraCaptureSession,
        val previewReader: ImageReader,
        val dedicatedRecordingPreviewReader: ImageReader? = null,
        val attachedJpeg: Boolean = true,
        val rawReader: ImageReader?,
        val maxRawReader: ImageReader?,
        val jpegReader: ImageReader,
        val deviceClosed: AtomicBoolean,
        val activeSessionRef: AtomicReference<ActiveCameraSession?>,
        val strippedPhysicalCameraId: Boolean,
        val rawReaderDropped: Boolean = false,
    )

    internal data class Hlg10ConfiguredSession(
        val session: CameraCaptureSession,
        val attachedJpeg: Boolean,
        val strippedPhysicalCameraId: Boolean,
        val dedicatedPreviewReader: ImageReader? = null,
    )

    fun openHandles(
        context: Context,
        manager: CameraManager,
        selection: CameraSelection,
        previewTarget: Size,
        handler: Handler,
        previewSurface: Surface?,
        initialHlg10Target: Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>? = null,
        onFatalDeviceError: ((String) -> Unit)?,
        previewListener: ImageReader.OnImageAvailableListener,
    ): OpenedSessionHandles {
        var readers: CameraSessionConfigurer.SessionImageReaders? = null
        var previewReader: ImageReader? = null
        var dedicatedPreviewReader: ImageReader? = null
        var rawReader: ImageReader? = null
        var maxRawReader: ImageReader? = null
        var device: CameraDevice? = null
        var session: CameraCaptureSession? = null
        val deviceClosed = AtomicBoolean(false)
        val activeSessionRef = AtomicReference<ActiveCameraSession?>(null)
        try {
            val rawBufferCount = selection.raw?.let { spec ->
                computeRawImageBufferCount(spec.size.width, spec.size.height, spec.format)
            } ?: MIN_RAW_IMAGE_BUFFER_COUNT
            val createdReaders = CameraSessionConfigurer.createSessionImageReaders(
                selection = selection,
                previewTarget = previewTarget,
                preferredYuvWidth = PREFERRED_SENSOR_YUV_WIDTH,
                preferredYuvHeight = PREFERRED_SENSOR_YUV_HEIGHT,
                rawBufferCount = rawBufferCount,
                maxRawBufferCount = MAX_RAW_IMAGE_BUFFER_COUNT,
                jpegBufferCount = JPEG_IMAGE_BUFFER_COUNT,
                handler = handler,
                previewListener = previewListener,
            )
            readers = createdReaders
            var activePreview = createdReaders.previewReader
            previewReader = activePreview
            rawReader = createdReaders.rawReader
            maxRawReader = createdReaders.maxRawReader
            device = CameraSessionConfigurer.openDevice(
                context = context,
                manager = manager,
                cameraId = selection.openableCameraId,
                handler = handler,
                timeoutSeconds = OPEN_TIMEOUT_SECONDS,
                deviceClosed = deviceClosed,
                onRuntimeDisconnect = { reason ->
                    activeSessionRef.getAndSet(null)?.close()
                    onFatalDeviceError?.invoke(reason)
                },
            )
            val attachedJpeg: Boolean
            val strippedPhysicalId: Boolean
            var rawDropped = false
            if (initialHlg10Target != null && (
                    !initialHlg10Target.second.is10BitLog ||
                        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                    )
            ) {
                val surfConfigured = configureSurfaceRecordingSession(
                    device = device,
                    selection = selection,
                    previewReader = activePreview,
                    jpegReader = createdReaders.jpegReader,
                    recordingSurface = initialHlg10Target.first,
                    plan = initialHlg10Target.second,
                    previewListener = previewListener,
                    handler = handler,
                )
                session = surfConfigured.session
                dedicatedPreviewReader = surfConfigured.dedicatedPreviewReader
                attachedJpeg = surfConfigured.attachedJpeg
                strippedPhysicalId = surfConfigured.strippedPhysicalCameraId
            } else {
                val configuredBase = CameraSessionConfigurer.configureBaseCaptureSession(
                    device = device,
                    selection = selection,
                    previewReader = activePreview,
                    previewSurface = previewSurface,
                    rawReader = rawReader,
                    initialMaxRawReader = maxRawReader,
                    jpegReader = createdReaders.jpegReader,
                    handler = handler,
                    timeoutSeconds = OPEN_TIMEOUT_SECONDS,
                    previewListener = previewListener,
                )
                val downgraded = configuredBase.previewReader
                if (downgraded != null && downgraded !== activePreview) {
                    CameraSessionConfigurer.closeReaders(activePreview)
                    activePreview = downgraded
                    previewReader = downgraded
                }
                if (configuredBase.rawReaderDropped) {
                    CameraSessionConfigurer.closeReaders(rawReader)
                    rawReader = null
                    rawDropped = true
                }
                maxRawReader = configuredBase.maxRawReader
                session = configuredBase.session
                attachedJpeg = true
                strippedPhysicalId = configuredBase.strippedPhysicalCameraId
            }
            Log.i(
                TAG,
                "Opened cameraId=${selection.cameraId}: YUV=${activePreview.width}x${activePreview.height}, " +
                    "RAW=${if (rawDropped) null else selection.raw?.size}, maxRAW=${selection.maxRaw?.size}, JPEG=${selection.jpeg.size}, " +
                    "strippedPhysicalId=$strippedPhysicalId, rawDropped=$rawDropped, directHlg10=${initialHlg10Target != null}",
            )
            return OpenedSessionHandles(
                device = device,
                session = session,
                previewReader = activePreview,
                dedicatedRecordingPreviewReader = dedicatedPreviewReader,
                attachedJpeg = attachedJpeg,
                rawReader = rawReader,
                maxRawReader = maxRawReader,
                jpegReader = createdReaders.jpegReader,
                deviceClosed = deviceClosed,
                activeSessionRef = activeSessionRef,
                strippedPhysicalCameraId = strippedPhysicalId,
                rawReaderDropped = rawDropped,
            )
        } catch (err: Throwable) {
            Log.e(TAG, "ActiveCameraSession.open failed: ${err.message}", err)
            previewReader?.setOnImageAvailableListener(null, null)
            dedicatedPreviewReader?.setOnImageAvailableListener(null, null)
            if (deviceClosed.compareAndSet(false, true)) {
                device?.let { d -> CameraSessionConfigurer.closeQuietly("camera device") { d.close() } }
            } else {
                session?.let { s -> CameraSessionConfigurer.closeQuietly("capture session") { s.close() } }
            }
            CameraSessionConfigurer.closeReaders(
                previewReader,
                dedicatedPreviewReader,
                rawReader,
                maxRawReader,
                readers?.jpegReader,
            )
            throw err
        }
    }

    /**
     * Resolves the `OutputConfiguration.setPhysicalCameraId` target for HLG10 Surface recording:
     * leaves `physicalCameraId` unset on multi-lens logical cameras so live mid-recording optical
     * lens transitions (`16mm` / `24mm` / `104mm`) operate seamlessly via `CONTROL_ZOOM_RATIO`.
     */
    internal fun resolveHlg10OutputPhysicalCameraId(
        physicalCameraId: String?,
        physicalCameraCount: Int,
    ): String? = if (physicalCameraCount > 1) null else physicalCameraId

    private const val STANDARD_DYNAMIC_RANGE_PROFILE = 1L

    /**
     * Configures a zero-copy Camera2 `COLOR_FormatSurface` recording session for either standard
     * 8-bit BT.709 SDR (`DynamicRangeProfiles.STANDARD` / standard `OutputConfiguration`) or
     * 10-bit BT.2020 `HLG10` (API 33+), attaching `jpegReader` for live mid-recording snapshots
     * when supported by the HAL and falling back cleanly to 2 streams otherwise.
     */
    fun configureSurfaceRecordingSession(
        device: CameraDevice,
        selection: CameraSelection,
        previewReader: ImageReader,
        jpegReader: ImageReader,
        recordingSurface: Surface,
        plan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        previewListener: ImageReader.OnImageAvailableListener,
        handler: Handler,
    ): Hlg10ConfiguredSession {
        if (plan.is10BitLog && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            return configureHlg10Session(
                device = device,
                selection = selection,
                previewReader = previewReader,
                jpegReader = jpegReader,
                recordingSurface = recordingSurface,
                plan = plan,
                previewListener = previewListener,
                handler = handler,
            )
        }
        val physId = resolveHlg10OutputPhysicalCameraId(
            physicalCameraId = selection.physicalCameraId,
            physicalCameraCount = selection.physicalCameras.size,
        )
        val routedLogically = physId == null && selection.physicalCameraId != null
        val unmirroredMode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            OutputConfiguration.MIRROR_MODE_NONE
        } else {
            null
        }
        val standardProfile = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            DynamicRangeProfiles.STANDARD
        } else {
            STANDARD_DYNAMIC_RANGE_PROFILE
        }
        val previewOut = SessionOutput(
            surface = previewReader.surface,
            readout = SensorReadout.STANDARD,
            physicalCameraId = physId,
            dynamicRangeProfile = standardProfile,
        )
        val recordOut = SessionOutput(
            surface = recordingSurface,
            readout = SensorReadout.STANDARD,
            physicalCameraId = physId,
            dynamicRangeProfile = standardProfile,
            mirrorMode = unmirroredMode,
        )
        val jpegOut = SessionOutput(
            surface = jpegReader.surface,
            readout = selection.jpeg.readout,
            physicalCameraId = physId,
            dynamicRangeProfile = standardProfile,
        )
        return try {
            val result = createSessionWithPhysicalFallback(
                device = device,
                outputs = listOf(previewOut, recordOut, jpegOut),
                physId = physId,
                handler = handler,
            )
            Hlg10ConfiguredSession(
                session = result.session,
                attachedJpeg = true,
                strippedPhysicalCameraId = routedLogically || result.strippedPhysicalCameraId,
            )
        } catch (withJpegErr: CameraPluginException.SessionConfigureFailed) {
            Log.i(
                TAG,
                "HAL rejected SDR Surface + JPEG session (${withJpegErr.message}); " +
                    "retrying SDR Surface without mid-rec JPEG",
            )
            val result = createSessionWithPhysicalFallback(
                device = device,
                outputs = listOf(previewOut, recordOut),
                physId = physId,
                handler = handler,
            )
            Hlg10ConfiguredSession(
                session = result.session,
                attachedJpeg = false,
                strippedPhysicalCameraId = routedLogically || result.strippedPhysicalCameraId,
            )
        }
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    fun configureHlg10Session(
        device: CameraDevice,
        selection: CameraSelection,
        previewReader: ImageReader,
        jpegReader: ImageReader,
        recordingSurface: Surface,
        plan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        previewListener: ImageReader.OnImageAvailableListener,
        handler: Handler,
    ): Hlg10ConfiguredSession {
        val physId = resolveHlg10OutputPhysicalCameraId(
            physicalCameraId = selection.physicalCameraId,
            physicalCameraCount = selection.physicalCameras.size,
        )
        val routedLogically = physId == null && selection.physicalCameraId != null
        val recordOut = SessionOutput(
            surface = recordingSurface,
            readout = SensorReadout.STANDARD,
            physicalCameraId = physId,
            dynamicRangeProfile = DynamicRangeProfiles.HLG10,
            mirrorMode = OutputConfiguration.MIRROR_MODE_NONE,
        )
        if (plan.previewMode == Hlg10SurfaceRecording.Hlg10PreviewMode.P010_HLG10) {
            val p010Size = plan.p010PreviewSize
                ?: throw CameraPluginException.SessionConfigureFailed("Missing YCBCR_P010 preview size for HLG10")
            val p010Reader = ImageReader.newInstance(
                p010Size.width,
                p010Size.height,
                ImageFormat.YCBCR_P010,
                P010_PREVIEW_IMAGE_BUFFER_COUNT,
            ).apply {
                setOnImageAvailableListener(previewListener, handler)
            }
            val p010PreviewOut = SessionOutput(
                surface = p010Reader.surface,
                readout = SensorReadout.STANDARD,
                physicalCameraId = physId,
                dynamicRangeProfile = DynamicRangeProfiles.HLG10,
            )
            return try {
                val result = createSessionWithPhysicalFallback(
                    device = device,
                    outputs = listOf(p010PreviewOut, recordOut),
                    physId = physId,
                    handler = handler,
                )
                Log.i(TAG, "Configured exclusive HLG10 session with YCBCR_P010 preview ${p010Size.width}x${p010Size.height}")
                Hlg10ConfiguredSession(
                    session = result.session,
                    attachedJpeg = false,
                    strippedPhysicalCameraId = routedLogically || result.strippedPhysicalCameraId,
                    dedicatedPreviewReader = p010Reader,
                )
            } catch (err: Throwable) {
                CameraSessionConfigurer.closeReaders(p010Reader)
                throw err
            }
        }
        val previewOut = SessionOutput(
            surface = previewReader.surface,
            readout = SensorReadout.STANDARD,
            physicalCameraId = physId,
            dynamicRangeProfile = DynamicRangeProfiles.STANDARD,
        )
        val jpegOut = SessionOutput(
            surface = jpegReader.surface,
            readout = selection.jpeg.readout,
            physicalCameraId = physId,
            dynamicRangeProfile = DynamicRangeProfiles.STANDARD,
        )
        return try {
            val result = createSessionWithPhysicalFallback(
                device = device,
                outputs = listOf(previewOut, recordOut, jpegOut),
                physId = physId,
                handler = handler,
            )
            Hlg10ConfiguredSession(
                session = result.session,
                attachedJpeg = true,
                strippedPhysicalCameraId = routedLogically || result.strippedPhysicalCameraId,
            )
        } catch (withJpegErr: CameraPluginException.SessionConfigureFailed) {
            Log.i(
                TAG,
                "HAL rejected HLG10 + JPEG session (${withJpegErr.message}); retrying HLG10 without mid-rec JPEG",
            )
            val result = createSessionWithPhysicalFallback(
                device = device,
                outputs = listOf(previewOut, recordOut),
                physId = physId,
                handler = handler,
            )
            Hlg10ConfiguredSession(
                session = result.session,
                attachedJpeg = false,
                strippedPhysicalCameraId = routedLogically || result.strippedPhysicalCameraId,
            )
        }
    }

    fun buildStandardSession(
        device: CameraDevice,
        selection: CameraSelection,
        previewReader: ImageReader,
        previewSurface: Surface?,
        rawReader: ImageReader?,
        jpegReader: ImageReader,
        handler: Handler,
    ): PhysicalFallbackSession {
        val physId = selection.physicalCameraId
        val rawOutput = selection.raw?.let { rSpec ->
            rawReader?.let { rReader -> SessionOutput(rReader.surface, rSpec.readout, physId) }
        }
        val textureOutput = previewSurface?.takeIf { it.isValid }?.let { surface ->
            SessionOutput(surface, SensorReadout.STANDARD, physId)
        }
        val baseOutputs = listOfNotNull(
            SessionOutput(previewReader.surface, SensorReadout.STANDARD, physId),
            textureOutput,
            rawOutput,
            SessionOutput(jpegReader.surface, selection.jpeg.readout, physId),
        )
        return try {
            createSessionWithPhysicalFallback(device, baseOutputs, physId, handler)
        } catch (err: CameraPluginException.SessionConfigureFailed) {
            if (rawOutput != null) {
                Log.w(TAG, "Standard session with RAW output rejected (${err.message}); retrying without RAW")
                val noRawOutputs = listOfNotNull(
                    SessionOutput(previewReader.surface, SensorReadout.STANDARD, null),
                    textureOutput?.copy(physicalCameraId = null),
                    SessionOutput(jpegReader.surface, selection.jpeg.readout, null),
                )
                PhysicalFallbackSession(
                    session = CameraSessionConfigurer.createSession(device, noRawOutputs, handler, OPEN_TIMEOUT_SECONDS),
                    strippedPhysicalCameraId = physId != null,
                    rawReaderDropped = true,
                )
            } else {
                throw err
            }
        }
    }

    fun createSessionWithPhysicalFallback(
        device: CameraDevice,
        outputs: List<SessionOutput>,
        physId: String?,
        handler: Handler,
    ): PhysicalFallbackSession = try {
        PhysicalFallbackSession(
            session = CameraSessionConfigurer.createSession(device, outputs, handler, OPEN_TIMEOUT_SECONDS),
            strippedPhysicalCameraId = false,
        )
    } catch (err: CameraPluginException.SessionConfigureFailed) {
        if (physId != null) {
            Log.w(TAG, "Session config with physicalCameraId=$physId rejected; retrying logical")
            PhysicalFallbackSession(
                session = CameraSessionConfigurer.createSession(
                    device,
                    outputs.map { it.copy(physicalCameraId = null) },
                    handler,
                    OPEN_TIMEOUT_SECONDS,
                ),
                strippedPhysicalCameraId = true,
            )
        } else {
            throw err
        }
    }

    fun <T> runWithTemporaryMaxRawSession(
        device: CameraDevice,
        selection: CameraSelection,
        previewReader: ImageReader,
        spec: StillStreamSpec,
        handler: Handler,
        assignActiveSession: (PhysicalFallbackSession) -> Unit,
        restoreStandardSession: () -> Unit,
        block: (CameraCaptureSession, ImageReader) -> T,
    ): T {
        val tempReader = ImageReader.newInstance(
            spec.size.width,
            spec.size.height,
            spec.format,
            MAX_RAW_IMAGE_BUFFER_COUNT,
        )
        try {
            val maxSession = CameraSessionConfigurer.createTemporaryMaxRawSession(
                device = device,
                previewSurface = previewReader.surface,
                tempMaxRawSurface = tempReader.surface,
                readout = spec.readout,
                physicalCameraId = selection.physicalCameraId,
                handler = handler,
                timeoutSeconds = OPEN_TIMEOUT_SECONDS,
            )
            assignActiveSession(maxSession)
            return block(maxSession.session, tempReader)
        } finally {
            try {
                restoreStandardSession()
            } finally {
                CameraSessionConfigurer.closeReaders(tempReader)
            }
        }
    }

    /**
     * Reconfigures an already-open logical [device] onto another physical sub-camera [selection]
     * without closing/reopening the `CameraDevice` (`CameraService::disconnect`/`connect`),
     * skipping ~100–200 ms of HAL teardown on multi-lens zoom switches (`16mm ↔ 24mm ↔ 104mm`).
     */
    fun openHandlesOnExistingDevice(
        device: CameraDevice,
        deviceClosed: AtomicBoolean,
        activeSessionRef: AtomicReference<ActiveCameraSession?>,
        selection: CameraSelection,
        previewTarget: Size,
        handler: Handler,
        previewSurface: Surface?,
        previewListener: ImageReader.OnImageAvailableListener,
    ): OpenedSessionHandles {
        if (deviceClosed.get()) {
            throw CameraPluginException.OpenFailed("Camera device ${selection.openableCameraId} already closed")
        }
        var readers: CameraSessionConfigurer.SessionImageReaders? = null
        var previewReader: ImageReader? = null
        var rawReader: ImageReader? = null
        var maxRawReader: ImageReader? = null
        var session: CameraCaptureSession? = null
        try {
            val rawBufferCount = selection.raw?.let { spec ->
                computeRawImageBufferCount(spec.size.width, spec.size.height, spec.format)
            } ?: MIN_RAW_IMAGE_BUFFER_COUNT
            val createdReaders = CameraSessionConfigurer.createSessionImageReaders(
                selection = selection,
                previewTarget = previewTarget,
                preferredYuvWidth = PREFERRED_SENSOR_YUV_WIDTH,
                preferredYuvHeight = PREFERRED_SENSOR_YUV_HEIGHT,
                rawBufferCount = rawBufferCount,
                maxRawBufferCount = MAX_RAW_IMAGE_BUFFER_COUNT,
                jpegBufferCount = JPEG_IMAGE_BUFFER_COUNT,
                handler = handler,
                previewListener = previewListener,
            )
            readers = createdReaders
            var activePreview = createdReaders.previewReader
            previewReader = activePreview
            rawReader = createdReaders.rawReader
            maxRawReader = createdReaders.maxRawReader
            val configuredBase = CameraSessionConfigurer.configureBaseCaptureSession(
                device = device,
                selection = selection,
                previewReader = activePreview,
                previewSurface = previewSurface,
                rawReader = rawReader,
                initialMaxRawReader = maxRawReader,
                jpegReader = createdReaders.jpegReader,
                handler = handler,
                timeoutSeconds = OPEN_TIMEOUT_SECONDS,
                previewListener = previewListener,
            )
            val downgraded = configuredBase.previewReader
            if (downgraded != null && downgraded !== activePreview) {
                CameraSessionConfigurer.closeReaders(activePreview)
                activePreview = downgraded
                previewReader = downgraded
            }
            if (configuredBase.rawReaderDropped) {
                CameraSessionConfigurer.closeReaders(rawReader)
                rawReader = null
            }
            maxRawReader = configuredBase.maxRawReader
            session = configuredBase.session
            Log.i(
                TAG,
                "Fast-switched cameraId=${selection.cameraId} on open device=${selection.openableCameraId}: " +
                    "YUV=${activePreview.width}x${activePreview.height}, " +
                    "RAW=${if (configuredBase.rawReaderDropped) null else selection.raw?.size}, JPEG=${selection.jpeg.size}, " +
                    "strippedPhysicalId=${configuredBase.strippedPhysicalCameraId}, rawDropped=${configuredBase.rawReaderDropped}",
            )
            return OpenedSessionHandles(
                device = device,
                session = session,
                previewReader = activePreview,
                attachedJpeg = true,
                rawReader = rawReader,
                maxRawReader = maxRawReader,
                jpegReader = createdReaders.jpegReader,
                deviceClosed = deviceClosed,
                activeSessionRef = activeSessionRef,
                strippedPhysicalCameraId = configuredBase.strippedPhysicalCameraId,
                rawReaderDropped = configuredBase.rawReaderDropped,
            )
        } catch (err: Throwable) {
            Log.w(TAG, "Fast same-device switch to ${selection.cameraId} failed: ${err.message}", err)
            previewReader?.setOnImageAvailableListener(null, null)
            session?.let { s -> CameraSessionConfigurer.closeQuietly("capture session") { s.close() } }
            CameraSessionConfigurer.closeReaders(
                previewReader,
                rawReader,
                maxRawReader,
                readers?.jpegReader,
            )
            throw err
        }
    }

    fun closeDeviceAndReaders(
        device: CameraDevice,
        deviceClosed: AtomicBoolean,
        previewReader: ImageReader,
        dedicatedRecordingPreviewReader: ImageReader? = null,
        rawReader: ImageReader?,
        maxRawReader: ImageReader?,
        jpegReader: ImageReader,
    ) {
        previewReader.setOnImageAvailableListener(null, null)
        dedicatedRecordingPreviewReader?.setOnImageAvailableListener(null, null)
        if (deviceClosed.compareAndSet(false, true)) {
            CameraSessionConfigurer.closeQuietly("camera device") { device.close() }
        }
        CameraSessionConfigurer.closeReaders(
            previewReader,
            dedicatedRecordingPreviewReader,
            rawReader,
            maxRawReader,
            jpegReader,
        )
    }
}
