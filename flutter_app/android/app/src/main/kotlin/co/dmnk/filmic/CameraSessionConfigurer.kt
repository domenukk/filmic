package co.dmnk.filmic

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.ImageFormat
import android.graphics.Rect
import android.hardware.HardwareBuffer
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.params.Face
import android.hardware.camera2.params.MeteringRectangle
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.util.Log
import android.util.Range
import android.util.Size
import android.view.Surface
import androidx.core.content.ContextCompat
import java.util.WeakHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.roundToInt

private const val DYNAMIC_RANGE_STANDARD = 1L

/** Output stream specification passed to [CameraSessionConfigurer.createSession]. */
internal data class SessionOutput(
    val surface: Surface,
    val readout: SensorReadout,
    val physicalCameraId: String? = null,
    val dynamicRangeProfile: Long = DYNAMIC_RANGE_STANDARD,
    val mirrorMode: Int? = null,
)

/** Pure sensor-space pixel rectangle independent of `android.graphics.Rect` JVM stubs. */
internal data class SensorPixelRect(
    val left: Int,
    val top: Int,
    val right: Int,
    val bottom: Int,
) {
    val width: Int get() = (right - left).coerceAtLeast(0)
    val height: Int get() = (bottom - top).coerceAtLeast(0)
    val centerX: Int get() = left + (right - left) / 2
    val centerY: Int get() = top + (bottom - top) / 2
    val exactCenterX: Double get() = (left.toDouble() + right.toDouble()) * HALF_FACTOR
    val exactCenterY: Double get() = (top.toDouble() + bottom.toDouble()) * HALF_FACTOR

    fun toAndroidRect(): Rect = Rect(left, top, right, bottom)

    companion object {
        private const val HALF_FACTOR = 0.5

        fun fromAndroidRect(rect: Rect): SensorPixelRect =
            SensorPixelRect(rect.left, rect.top, rect.right, rect.bottom)
    }
}

/** Pure weighted metering region (`[0..1000]`) convertible to [MeteringRectangle]. */
internal data class WeightedMeteringRegion(
    val rect: SensorPixelRect,
    val weight: Int,
) {
    fun toMeteringRectangle(): MeteringRectangle = MeteringRectangle(rect.toAndroidRect(), weight)
}

/** Pure face detection sample decoupled from `android.hardware.camera2.params.Face` stubs. */
internal data class DetectedFaceInput(
    val bounds: SensorPixelRect,
    val score: Int,
)

/** Result of configuring the base capture session, recording fallback degradations. */
internal data class ConfiguredBaseSession(
    val session: CameraCaptureSession,
    val maxRawReader: ImageReader?,
    val strippedPhysicalCameraId: Boolean,
    val previewReader: ImageReader? = null,
    val rawReaderDropped: Boolean = false,
)

/** Result of configuring a session with physical-to-logical and optional RAW fallback. */
internal data class PhysicalFallbackSession(
    val session: CameraCaptureSession,
    val strippedPhysicalCameraId: Boolean,
    val rawReaderDropped: Boolean = false,
)

/**
 * Configures Android Camera2 [SessionConfiguration] / [OutputConfiguration] instances and
 * safely tears down [ImageReader] / session handles for [ActiveCameraSession].
 */
internal object CameraSessionConfigurer {
    private const val TAG = "FilmicSessionConfig"
    private const val MIN_METERING_SPAN_PX = 16
    private const val MIN_METERING_HALF_SPAN_PX = MIN_METERING_SPAN_PX / 2
    private const val MIN_AF_REGION_SPAN_PX = 32
    private const val MIN_PIXEL_SPAN = 1
    private const val DEFAULT_METERING_HALF_FRACTION = 0.06
    const val AF_CORE_VISIBLE_FOV_FRACTION = 0.09
    const val AF_CORE_MIN_ACTIVE_FRACTION = 0.06
    const val AF_CORE_MAX_ACTIVE_FRACTION = 0.14
    const val AF_SURROUND_VISIBLE_FOV_FRACTION = 0.20
    private const val AF_SURROUND_MIN_CORE_MULTIPLIER = 1.5
    const val AF_CORE_WEIGHT = MeteringRectangle.METERING_WEIGHT_MAX
    const val AF_SURROUND_WEIGHT = 220
    private const val SINGLE_AF_REGION_CAP = 1
    private const val DUAL_AF_REGION_CAP = 2
    private const val NORMALIZED_FRAME_CENTER = 0.5
    private const val MIN_VALID_CROP_FACTOR = 1.0

    private fun clampSubRectInActiveBounds(
        activeRect: SensorPixelRect,
        rawLeft: Int,
        rawTop: Int,
        rawRight: Int,
        rawBottom: Int,
    ): SensorPixelRect {
        val maxLeft = (activeRect.right - MIN_METERING_SPAN_PX).coerceAtLeast(activeRect.left)
        val maxTop = (activeRect.bottom - MIN_METERING_SPAN_PX).coerceAtLeast(activeRect.top)
        val left = rawLeft.coerceIn(activeRect.left, maxLeft)
        val top = rawTop.coerceIn(activeRect.top, maxTop)
        val minRight = (left + MIN_PIXEL_SPAN).coerceAtMost(activeRect.right)
        val minBottom = (top + MIN_PIXEL_SPAN).coerceAtMost(activeRect.bottom)
        val right = rawRight.coerceIn(minRight, activeRect.right)
        val bottom = rawBottom.coerceIn(minBottom, activeRect.bottom)
        return SensorPixelRect(left, top, right, bottom)
    }

    private fun placeSpanCenteredInActiveBounds(
        activeRect: SensorPixelRect,
        centerX: Int,
        centerY: Int,
        spanX: Int,
        spanY: Int,
    ): SensorPixelRect {
        val safeSpanX = spanX.coerceIn(MIN_PIXEL_SPAN, activeRect.width.coerceAtLeast(MIN_PIXEL_SPAN))
        val safeSpanY = spanY.coerceIn(MIN_PIXEL_SPAN, activeRect.height.coerceAtLeast(MIN_PIXEL_SPAN))
        val maxLeft = (activeRect.right - safeSpanX).coerceAtLeast(activeRect.left)
        val maxTop = (activeRect.bottom - safeSpanY).coerceAtLeast(activeRect.top)
        val left = (centerX - safeSpanX / 2).coerceIn(activeRect.left, maxLeft)
        val top = (centerY - safeSpanY / 2).coerceAtLeast(activeRect.top).coerceAtMost(maxTop)
        val right = (left + safeSpanX).coerceAtMost(activeRect.right)
        val bottom = (top + safeSpanY).coerceAtMost(activeRect.bottom)
        return SensorPixelRect(left, top, right, bottom)
    }

    /**
     * Returns `true` when `[sensorLeft..sensorRight]` x `[sensorTop..sensorBottom]` covers
     * the full sensor negative `(negativeWidth, negativeHeight)` (used to reset Camera2
     * metering regions back to full-frame multi-zone matrix metering when `continuousTracking`
     * is `true`).
     */
    internal fun isFullFrameSensorRect(
        sensorLeft: Int,
        sensorTop: Int,
        sensorRight: Int,
        sensorBottom: Int,
        negativeWidth: Int,
        negativeHeight: Int,
    ): Boolean {
        val negW = negativeWidth.coerceAtLeast(MIN_PIXEL_SPAN)
        val negH = negativeHeight.coerceAtLeast(MIN_PIXEL_SPAN)
        return sensorLeft <= 0 && sensorTop <= 0 && sensorRight >= negW && sensorBottom >= negH
    }

    /**
     * Scales `[sensorLeft..sensorRight]` and `[sensorTop..sensorBottom]` from
     * `(negativeWidth, negativeHeight)` onto [activeRect] (`activeRect.left + (sensorLeft / negW) * activeRect.width`),
     * handling non-zero optical-black [activeRect] origins and quad-Bayer unbinned/binned ratios cleanly.
     */
    internal fun buildMeteringPixelRect(
        activeRect: SensorPixelRect,
        normX: Double,
        normY: Double,
        sensorLeft: Int,
        sensorTop: Int,
        sensorRight: Int,
        sensorBottom: Int,
        negativeWidth: Int = activeRect.width,
        negativeHeight: Int = activeRect.height,
    ): SensorPixelRect {
        val activeW = activeRect.width.coerceAtLeast(MIN_METERING_SPAN_PX)
        val activeH = activeRect.height.coerceAtLeast(MIN_METERING_SPAN_PX)
        val negW = negativeWidth.coerceAtLeast(MIN_PIXEL_SPAN)
        val negH = negativeHeight.coerceAtLeast(MIN_PIXEL_SPAN)
        val isExplicitSubRect = sensorRight > sensorLeft && sensorBottom > sensorTop &&
            !isFullFrameSensorRect(
                sensorLeft = sensorLeft,
                sensorTop = sensorTop,
                sensorRight = sensorRight,
                sensorBottom = sensorBottom,
                negativeWidth = negW,
                negativeHeight = negH,
            )
        if (isExplicitSubRect) {
            val scaledLeft = activeRect.left + ((sensorLeft.toDouble() / negW.toDouble()) * activeW.toDouble()).roundToInt()
            val scaledTop = activeRect.top + ((sensorTop.toDouble() / negH.toDouble()) * activeH.toDouble()).roundToInt()
            val scaledRight = activeRect.left + ((sensorRight.toDouble() / negW.toDouble()) * activeW.toDouble()).roundToInt()
            val scaledBottom = activeRect.top + ((sensorBottom.toDouble() / negH.toDouble()) * activeH.toDouble()).roundToInt()
            return clampSubRectInActiveBounds(activeRect, scaledLeft, scaledTop, scaledRight, scaledBottom)
        }
        val halfSpanX = (activeW * DEFAULT_METERING_HALF_FRACTION).roundToInt().coerceAtLeast(MIN_METERING_HALF_SPAN_PX)
        val halfSpanY = (activeH * DEFAULT_METERING_HALF_FRACTION).roundToInt().coerceAtLeast(MIN_METERING_HALF_SPAN_PX)
        val cx = (activeRect.left + (normX.coerceIn(0.0, 1.0) * activeW).roundToInt()).coerceIn(activeRect.left, activeRect.right)
        val cy = (activeRect.top + (normY.coerceIn(0.0, 1.0) * activeH).roundToInt()).coerceIn(activeRect.top, activeRect.bottom)
        return clampSubRectInActiveBounds(activeRect, cx - halfSpanX, cy - halfSpanY, cx + halfSpanX, cy + halfSpanY)
    }

    /**
     * Builds dual-weight PDAF metering regions centered on `([focusCenterX], [focusCenterY])`:
     * - When [maxAfRegions] >= 2: center-core (`9%` of visible FOV clamped to `[6%, 14%]` of
     *   [activeRect] at weight `1000`) + context-surround (`20%` of visible FOV at weight `220`).
     * - When [maxAfRegions] == 1: single center-core `[6%, 14%]` at weight `1000`.
     * - When [maxAfRegions] <= 0: empty list.
     */
    internal fun buildDualWeightAfRegions(
        activeRect: SensorPixelRect,
        focusCenterX: Int,
        focusCenterY: Int,
        maxAfRegions: Int,
        cropFactor: Double = MIN_VALID_CROP_FACTOR,
    ): List<WeightedMeteringRegion> {
        if (maxAfRegions < SINGLE_AF_REGION_CAP) {
            return emptyList()
        }
        val activeW = activeRect.width.coerceAtLeast(MIN_METERING_SPAN_PX)
        val activeH = activeRect.height.coerceAtLeast(MIN_METERING_SPAN_PX)
        val safeCrop = if (cropFactor.isFinite() && cropFactor >= MIN_VALID_CROP_FACTOR) {
            cropFactor
        } else {
            MIN_VALID_CROP_FACTOR
        }

        val minCoreSpanX = ceil(activeW * AF_CORE_MIN_ACTIVE_FRACTION).toInt()
            .coerceAtLeast(MIN_AF_REGION_SPAN_PX.coerceAtMost(activeW))
            .coerceAtMost(activeW)
        val maxCoreSpanX = floor(activeW * AF_CORE_MAX_ACTIVE_FRACTION).toInt()
            .coerceAtLeast(minCoreSpanX)
            .coerceAtMost(activeW)
        val minCoreSpanY = ceil(activeH * AF_CORE_MIN_ACTIVE_FRACTION).toInt()
            .coerceAtLeast(MIN_AF_REGION_SPAN_PX.coerceAtMost(activeH))
            .coerceAtMost(activeH)
        val maxCoreSpanY = floor(activeH * AF_CORE_MAX_ACTIVE_FRACTION).toInt()
            .coerceAtLeast(minCoreSpanY)
            .coerceAtMost(activeH)

        val coreSpanX = (activeW * (AF_CORE_VISIBLE_FOV_FRACTION / safeCrop))
            .roundToInt()
            .coerceIn(minCoreSpanX, maxCoreSpanX)
        val coreSpanY = (activeH * (AF_CORE_VISIBLE_FOV_FRACTION / safeCrop))
            .roundToInt()
            .coerceIn(minCoreSpanY, maxCoreSpanY)
        val coreRect = placeSpanCenteredInActiveBounds(activeRect, focusCenterX, focusCenterY, coreSpanX, coreSpanY)
        val coreRegion = WeightedMeteringRegion(coreRect, AF_CORE_WEIGHT)
        if (maxAfRegions < DUAL_AF_REGION_CAP) {
            return listOf(coreRegion)
        }

        val minSurroundSpanX = (coreSpanX * AF_SURROUND_MIN_CORE_MULTIPLIER).roundToInt().coerceAtMost(activeW)
        val minSurroundSpanY = (coreSpanY * AF_SURROUND_MIN_CORE_MULTIPLIER).roundToInt().coerceAtMost(activeH)
        val surroundSpanX = (activeW * (AF_SURROUND_VISIBLE_FOV_FRACTION / safeCrop))
            .roundToInt()
            .coerceIn(minSurroundSpanX, activeW)
        val surroundSpanY = (activeH * (AF_SURROUND_VISIBLE_FOV_FRACTION / safeCrop))
            .roundToInt()
            .coerceIn(minSurroundSpanY, activeH)
        val surroundRect = placeSpanCenteredInActiveBounds(
            activeRect,
            focusCenterX,
            focusCenterY,
            surroundSpanX,
            surroundSpanY,
        )
        return listOf(
            coreRegion,
            WeightedMeteringRegion(surroundRect, AF_SURROUND_WEIGHT),
        )
    }

    /**
     * Logical `CONTROL_ZOOM_RATIO` base when `physicalCameraId` is stripped during session fallback.
     */
    internal fun resolveBaseControlZoomRatio(
        unzoomedControlZoomRatio: Float,
        ispZoomBaseRatio: Float,
        strippedPhysicalCameraId: Boolean,
    ): Float = if (strippedPhysicalCameraId) ispZoomBaseRatio else unzoomedControlZoomRatio

    fun createSession(
        device: CameraDevice,
        outputs: List<SessionOutput>,
        handler: Handler,
        timeoutSeconds: Long,
    ): CameraCaptureSession {
        val latch = CountDownLatch(1)
        val created = AtomicReference<CameraCaptureSession?>(null)
        val isTimedOut = AtomicBoolean(false)
        val callback = object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                if (isTimedOut.get() || !created.compareAndSet(null, session)) {
                    Log.w(TAG, "Closing capture session configured after timeout or duplicate callback")
                    closeQuietly("timed out capture session") { session.close() }
                } else {
                    latch.countDown()
                }
            }

            override fun onConfigureFailed(session: CameraCaptureSession) {
                closeQuietly("unconfigured capture session") { session.close() }
                latch.countDown()
            }
        }
        val executor = Executor { command -> handler.post(command) }
        val configurations = outputs.map { output -> outputConfiguration(output) }
        device.createCaptureSession(
            SessionConfiguration(SessionConfiguration.SESSION_REGULAR, configurations, executor, callback),
        )
        if (!latch.await(timeoutSeconds, TimeUnit.SECONDS)) {
            isTimedOut.set(true)
            created.getAndSet(null)?.let { session ->
                closeQuietly("timed out capture session") { session.close() }
            }
            throw CameraPluginException.SessionConfigureFailed("Timed out configuring capture session")
        }
        return created.get() ?: throw CameraPluginException.SessionConfigureFailed(
            "Camera rejected outputs ${outputs.map { "${it.readout.wire}@${it.physicalCameraId}" }}",
        )
    }

    private fun outputConfiguration(output: SessionOutput): OutputConfiguration {
        val configuration = OutputConfiguration(output.surface)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && output.physicalCameraId != null) {
            configuration.setPhysicalCameraId(output.physicalCameraId)
        }
        if (output.readout == SensorReadout.MAXIMUM_RESOLUTION && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            configuration.addSensorPixelModeUsed(CameraMetadata.SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            configuration.dynamicRangeProfile = output.dynamicRangeProfile
            if (output.mirrorMode != null) {
                configuration.mirrorMode = output.mirrorMode
            }
        }
        return configuration
    }

    private val readerLocksGuard = Any()
    private val readerLocks = WeakHashMap<ImageReader, ReentrantReadWriteLock>()

    private fun lockForReader(reader: ImageReader): ReentrantReadWriteLock =
        synchronized(readerLocksGuard) {
            readerLocks.getOrPut(reader) { ReentrantReadWriteLock() }
        }

    /**
     * Executes [block] under the shared read lock for [reader] so `cameraThread` frame processing
     * and `FilmicVulkanPreview` async `Image.close()` never block one another while still barring
     * [closeReaders] from unmapping `AHardwareBuffer` planes mid-read.
     */
    internal inline fun <T> withReaderReadLock(reader: ImageReader, block: () -> T): T =
        lockForReader(reader).read(block)

    /**
     * Detaches listeners and closes each [ImageReader] under its exclusive write lock so all
     * in-flight preview JNI conversions and async `Image.close()` calls finish before
     * `reader.close()` unmaps `Image.Plane` `AHardwareBuffer` memory.
     */
    fun closeReaders(vararg readers: ImageReader?) {
        readers.forEach { reader ->
            if (reader == null) return@forEach
            try {
                reader.setOnImageAvailableListener(null, null)
            } catch (err: Exception) {
                Log.w(TAG, "Error detaching image reader listener", err)
            }
            lockForReader(reader).write {
                try {
                    reader.close()
                } catch (err: Exception) {
                    Log.w(TAG, "Error closing image reader", err)
                }
            }
        }
    }

    fun closeQuietly(what: String, block: () -> Unit) {
        try {
            block()
        } catch (err: Exception) {
            Log.w(TAG, "Closing $what failed", err)
        }
    }

    private const val PREVIEW_IMAGE_BUFFER_COUNT = 8
    internal const val FALLBACK_PREVIEW_MAX_LONG_SIDE = 1920
    internal const val FALLBACK_PREVIEW_MAX_SHORT_SIDE = 1080
    private const val ASPECT_RATIO_TOLERANCE = 0.05
    private const val MIN_FACE_NORM_SPAN = 0.05
    private const val MAX_FACE_SCORE = 100
    private const val ROTATION_90 = 90
    private const val ROTATION_180 = 180
    private const val ROTATION_270 = 270
    private const val MIN_VALID_ZOOM_RATIO_FLOAT = 1.0f

    /**
     * Maps a sensor-space [spotRect] within [activeRect] (accounting for ISP [zoomRatio] > `1.0f`)
     * into normalized `[0.0, 1.0]` preview Y-plane coordinates, or `null` if empty/out-of-frame.
     */
    internal fun computeSpotPreviewRoi(
        spotRect: SensorPixelRect,
        activeRect: SensorPixelRect,
        zoomRatio: Float = MIN_VALID_ZOOM_RATIO_FLOAT,
    ): NormalizedRoi? {
        val activeW = activeRect.width
        val activeH = activeRect.height
        if (activeW <= 0 || activeH <= 0 || spotRect.width <= 0 || spotRect.height <= 0) return null
        val safeZoom = if (zoomRatio.isFinite() && zoomRatio > MIN_VALID_ZOOM_RATIO_FLOAT) {
            zoomRatio.toDouble()
        } else {
            MIN_VALID_CROP_FACTOR
        }
        fun project(px: Int, origin: Int, span: Int): Double =
            (NORMALIZED_FRAME_CENTER + (((px - origin).toDouble() / span) - NORMALIZED_FRAME_CENTER) * safeZoom)
                .coerceIn(0.0, 1.0)
        return NormalizedRoi(
            left = project(spotRect.left, activeRect.left, activeW),
            top = project(spotRect.top, activeRect.top, activeH),
            right = project(spotRect.right, activeRect.left, activeW),
            bottom = project(spotRect.bottom, activeRect.top, activeH),
        ).takeIf { it.isValid }
    }

    fun samplePreviewLumaY(image: Image, spotNormRect: NormalizedRoi? = null): Double? =
        CameraExposureMath.samplePreviewLumaY(image, spotNormRect)

    internal fun sampleYPlaneLuma(
        buffer: java.nio.ByteBuffer,
        width: Int,
        height: Int,
        rowStride: Int,
        pixelStride: Int = MIN_PIXEL_SPAN,
        spotNormRect: NormalizedRoi? = null,
    ): Double? = CameraExposureMath.sampleYPlaneLuma(buffer, width, height, rowStride, pixelStride, spotNormRect)

    fun estimateSceneMeteredExposureFromLuma(
        appliedExposureTimeNs: Long,
        appliedIso: Int,
        measuredLumaY: Double,
        targetLumaY: Double,
        sensorMinExpNs: Long,
        sensorMaxExpNs: Long,
        sensorMinIso: Int,
        sensorMaxIso: Int,
    ): Pair<Long, Int> = CameraExposureMath.estimateSceneMeteredExposureFromLuma(
        appliedExposureTimeNs, appliedIso, measuredLumaY, targetLumaY,
        sensorMinExpNs, sensorMaxExpNs, sensorMinIso, sensorMaxIso,
    )

    fun resolveBoundedAutoExposure(
        meteredExposureTimeNs: Long,
        meteredIso: Int,
        expRange: Range<Long>?,
        isoRange: Range<Int>?,
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
        forceResolve: Boolean = false,
    ): Pair<Long, Int>? = CameraExposureMath.resolveBoundedAutoExposure(
        meteredExposureTimeNs, meteredIso, expRange, isoRange,
        minExposureTimeNs, maxExposureTimeNs, minIso, maxIso, forceResolve,
    )

    fun resolveBoundedAutoExposureBounds(
        meteredExposureTimeNs: Long,
        meteredIso: Int,
        sensorMinExpNs: Long,
        sensorMaxExpNs: Long,
        sensorMinIso: Int,
        sensorMaxIso: Int,
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
        forceResolve: Boolean = false,
    ): Pair<Long, Int>? = CameraExposureMath.resolveBoundedAutoExposureBounds(
        meteredExposureTimeNs, meteredIso, sensorMinExpNs, sensorMaxExpNs,
        sensorMinIso, sensorMaxIso, minExposureTimeNs, maxExposureTimeNs, minIso, maxIso, forceResolve,
    )

    fun evaluateClampedAeRelease(
        meteredExposureTimeNs: Long,
        meteredIso: Int,
        sensorMinExpNs: Long,
        sensorMaxExpNs: Long,
        sensorMinIso: Int,
        sensorMaxIso: Int,
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
    ): Boolean = CameraExposureMath.evaluateClampedAeRelease(
        meteredExposureTimeNs, meteredIso, sensorMinExpNs, sensorMaxExpNs,
        sensorMinIso, sensorMaxIso, minExposureTimeNs, maxExposureTimeNs, minIso, maxIso,
    )

    internal fun mapDetectedFaceInputs(
        faces: List<DetectedFaceInput>,
        activeRect: SensorPixelRect,
        sensorOrientation: Int,
        lensFacing: LensFacingWire = LensFacingWire.BACK,
        previewCropFactor: Double = MIN_VALID_CROP_FACTOR,
    ): List<Map<String, Double>> {
        val activeW = activeRect.width.coerceAtLeast(1).toDouble()
        val activeH = activeRect.height.coerceAtLeast(1).toDouble()
        val safeCrop = if (previewCropFactor.isFinite() && previewCropFactor >= MIN_VALID_CROP_FACTOR) {
            previewCropFactor
        } else {
            MIN_VALID_CROP_FACTOR
        }
        return faces.mapNotNull { face ->
            val bounds = face.bounds
            val rawCx = ((bounds.exactCenterX - activeRect.left) / activeW).coerceIn(0.0, 1.0)
            val rawCy = ((bounds.exactCenterY - activeRect.top) / activeH).coerceIn(0.0, 1.0)
            val rawW = (bounds.width.toDouble() / activeW).coerceIn(MIN_FACE_NORM_SPAN, 1.0)
            val rawH = (bounds.height.toDouble() / activeH).coerceIn(MIN_FACE_NORM_SPAN, 1.0)
            val (uprightCx, uprightCy, uprightW, uprightH) = when (sensorOrientation) {
                ROTATION_90 -> listOf((1.0 - rawCy).coerceIn(0.0, 1.0), rawCx, rawH, rawW)
                ROTATION_270 -> listOf(rawCy, (1.0 - rawCx).coerceIn(0.0, 1.0), rawH, rawW)
                ROTATION_180 -> listOf((1.0 - rawCx).coerceIn(0.0, 1.0), (1.0 - rawCy).coerceIn(0.0, 1.0), rawW, rawH)
                else -> listOf(rawCx, rawCy, rawW, rawH)
            }
            val mirroredCx = if (lensFacing == LensFacingWire.FRONT) {
                (1.0 - uprightCx).coerceIn(0.0, 1.0)
            } else {
                uprightCx
            }
            val zoomedCx = NORMALIZED_FRAME_CENTER + (mirroredCx - NORMALIZED_FRAME_CENTER) * safeCrop
            val zoomedCy = NORMALIZED_FRAME_CENTER + (uprightCy - NORMALIZED_FRAME_CENTER) * safeCrop
            if (zoomedCx < 0.0 || zoomedCx > 1.0 || zoomedCy < 0.0 || zoomedCy > 1.0) {
                return@mapNotNull null
            }
            val zoomedW = (uprightW * safeCrop).coerceIn(MIN_FACE_NORM_SPAN, 1.0)
            val zoomedH = (uprightH * safeCrop).coerceIn(MIN_FACE_NORM_SPAN, 1.0)
            val score = face.score.coerceIn(1, MAX_FACE_SCORE) / MAX_FACE_SCORE.toDouble()
            mapOf(
                CameraKey.CENTER_X_NORM to zoomedCx,
                CameraKey.CENTER_Y_NORM to zoomedCy,
                CameraKey.WIDTH_NORM to zoomedW,
                CameraKey.HEIGHT_NORM to zoomedH,
                CameraKey.CONFIDENCE to score,
            )
        }
    }

    fun mapDetectedFaces(
        faces: Array<Face>,
        activeRect: Rect,
        sensorOrientation: Int,
        lensFacing: LensFacingWire = LensFacingWire.BACK,
        previewCropFactor: Double = MIN_VALID_CROP_FACTOR,
    ): List<Map<String, Double>> {
        val inputs = faces.mapNotNull { face ->
            val bounds = face.bounds ?: return@mapNotNull null
            DetectedFaceInput(SensorPixelRect.fromAndroidRect(bounds), face.score)
        }
        return mapDetectedFaceInputs(
            faces = inputs,
            activeRect = SensorPixelRect.fromAndroidRect(activeRect),
            sensorOrientation = sensorOrientation,
            lensFacing = lensFacing,
            previewCropFactor = previewCropFactor,
        )
    }

    internal fun previewImageReaderUsageFlags(apiLevel: Int): Long? =
        if (apiLevel >= Build.VERSION_CODES.Q) {
            HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE or HardwareBuffer.USAGE_CPU_READ_OFTEN
        } else {
            null
        }

    internal fun isLegacyHardwareLevel(hardwareLevel: Int?): Boolean =
        hardwareLevel == CameraMetadata.INFO_SUPPORTED_HARDWARE_LEVEL_LEGACY

    internal fun filterSizesWithinBounds(
        sizes: List<EncodeSize>,
        maxLongSide: Int,
        maxShortSide: Int,
    ): List<EncodeSize> = sizes.filter { size ->
        maxOf(size.width, size.height) <= maxLongSide &&
            minOf(size.width, size.height) <= maxShortSide
    }

    fun newPreviewReader(
        chars: CameraCharacteristics,
        target: Size,
        negativeSize: Size,
        maxLongSide: Int? = null,
        maxShortSide: Int? = null,
    ): ImageReader {
        val sizes = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            ?.getOutputSizes(ImageFormat.YUV_420_888)
        val isLegacy = isLegacyHardwareLevel(chars.get(CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL))
        val capLong = if (isLegacy) {
            minOf(maxLongSide ?: FALLBACK_PREVIEW_MAX_LONG_SIDE, FALLBACK_PREVIEW_MAX_LONG_SIDE)
        } else {
            maxLongSide
        }
        val capShort = if (isLegacy) {
            minOf(maxShortSide ?: FALLBACK_PREVIEW_MAX_SHORT_SIDE, FALLBACK_PREVIEW_MAX_SHORT_SIDE)
        } else {
            maxShortSide
        }
        val chosen = sizes?.let { list ->
            val allEncoded = list.map { EncodeSize(it.width, it.height) }
            val candidates = if (capLong != null && capShort != null) {
                filterSizesWithinBounds(allEncoded, capLong, capShort).ifEmpty { allEncoded }
            } else {
                allEncoded
            }
            val rawLong = maxOf(target.width, target.height)
            val rawShort = minOf(target.width, target.height)
            val boundedLong = if (capLong != null) minOf(rawLong, capLong) else rawLong
            val boundedShort = if (capShort != null) minOf(rawShort, capShort) else rawShort
            val (effTargetW, effTargetH) = if (target.width >= target.height) {
                boundedLong to boundedShort
            } else {
                boundedShort to boundedLong
            }
            VideoFrameGeometry.selectPreviewYuvSize(
                availableSizes = candidates,
                targetWidth = effTargetW,
                targetHeight = effTargetH,
                negativeWidth = negativeSize.width,
                negativeHeight = negativeSize.height,
                aspectTolerance = ASPECT_RATIO_TOLERANCE,
            )
        } ?: throw CameraPluginException.NoCamera("Camera lists no YUV_420_888 preview size")
        val usageFlags = previewImageReaderUsageFlags(Build.VERSION.SDK_INT)
        if (usageFlags != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            try {
                return ImageReader.newInstance(
                    chosen.width,
                    chosen.height,
                    ImageFormat.YUV_420_888,
                    PREVIEW_IMAGE_BUFFER_COUNT,
                    usageFlags,
                )
            } catch (err: IllegalArgumentException) {
                Log.w(
                    TAG,
                    "Preview ImageReader GPU+CPU HardwareBuffer flags rejected (${err.message}); " +
                        "falling back to standard YUV_420_888 ImageReader",
                )
            }
        }
        return ImageReader.newInstance(chosen.width, chosen.height, ImageFormat.YUV_420_888, PREVIEW_IMAGE_BUFFER_COUNT)
    }

    fun configureBaseCaptureSession(
        device: CameraDevice,
        selection: CameraSelection,
        previewReader: ImageReader,
        previewSurface: Surface?,
        rawReader: ImageReader?,
        initialMaxRawReader: ImageReader?,
        jpegReader: ImageReader,
        handler: Handler,
        timeoutSeconds: Long,
        previewListener: ImageReader.OnImageAvailableListener? = null,
    ): ConfiguredBaseSession {
        var maxRawReader = initialMaxRawReader
        var strippedPhysicalCameraId = false
        var replacementPreviewReader: ImageReader? = null
        var activePreviewReader = previewReader
        var droppedRaw = false
        val physId = selection.physicalCameraId
        val rawOutput = selection.raw?.let { spec ->
            rawReader?.let { reader -> SessionOutput(reader.surface, spec.readout, physId) }
        }
        val maxRawOutput = selection.maxRaw?.let { spec ->
            maxRawReader?.let { reader -> SessionOutput(reader.surface, spec.readout, physId) }
        }
        val textureOutput = previewSurface?.takeIf { it.isValid }?.let { surface ->
            SessionOutput(surface, SensorReadout.STANDARD, physId)
        }
        fun buildOutputs(
            currentPreview: ImageReader,
            outputPhysId: String?,
            includeRaw: Boolean,
            includeMaxRaw: Boolean,
        ): List<SessionOutput> = listOfNotNull(
            SessionOutput(currentPreview.surface, SensorReadout.STANDARD, outputPhysId),
            textureOutput?.copy(physicalCameraId = outputPhysId),
            if (includeRaw) rawOutput?.copy(physicalCameraId = outputPhysId) else null,
            SessionOutput(jpegReader.surface, selection.jpeg.readout, outputPhysId),
            if (includeMaxRaw) maxRawOutput?.copy(physicalCameraId = outputPhysId) else null,
        )
        var lastError: CameraPluginException.SessionConfigureFailed? = null
        fun tryTier(outputs: List<SessionOutput>): CameraCaptureSession? =
            try {
                createSession(device, outputs, handler, timeoutSeconds)
            } catch (err: CameraPluginException.SessionConfigureFailed) {
                lastError = err
                null
            }
        try {
            // Tier 0: full configuration.
            var created = tryTier(buildOutputs(activePreviewReader, physId, includeRaw = true, includeMaxRaw = true))
            // Tier 1: drop simultaneous maxRaw.
            if (created == null && maxRawOutput != null) {
                Log.i(TAG, "HAL rejected simultaneous standard + maxRaw (${lastError?.message}); dropping maxRaw")
                closeReaders(maxRawReader)
                maxRawReader = null
                created = tryTier(buildOutputs(activePreviewReader, physId, includeRaw = true, includeMaxRaw = false))
            }
            // Tier 2: strip physicalCameraId (logical routing).
            var effectivePhysId = physId
            if (created == null && physId != null) {
                Log.w(TAG, "Session config with physicalCameraId=$physId rejected; retrying logical")
                strippedPhysicalCameraId = true
                effectivePhysId = null
                created = tryTier(buildOutputs(activePreviewReader, null, includeRaw = true, includeMaxRaw = false))
            }
            // Tier 3: downgrade YUV preview size to <= 1920x1080.
            val previewExceedsFallback =
                maxOf(activePreviewReader.width, activePreviewReader.height) > FALLBACK_PREVIEW_MAX_LONG_SIDE ||
                    minOf(activePreviewReader.width, activePreviewReader.height) > FALLBACK_PREVIEW_MAX_SHORT_SIDE
            if (created == null && previewExceedsFallback) {
                val downgraded = runCatching {
                    newPreviewReader(
                        chars = selection.characteristics,
                        target = Size(FALLBACK_PREVIEW_MAX_LONG_SIDE, FALLBACK_PREVIEW_MAX_SHORT_SIDE),
                        negativeSize = selection.negativeSize,
                        maxLongSide = FALLBACK_PREVIEW_MAX_LONG_SIDE,
                        maxShortSide = FALLBACK_PREVIEW_MAX_SHORT_SIDE,
                    )
                }.onFailure { err ->
                    Log.w(TAG, "Fallback 1080p preview reader creation failed: ${err.message}")
                }.getOrNull()
                if (downgraded != null) {
                    if (downgraded.width != activePreviewReader.width ||
                        downgraded.height != activePreviewReader.height
                    ) {
                        if (previewListener != null) {
                            downgraded.setOnImageAvailableListener(previewListener, handler)
                        }
                        replacementPreviewReader = downgraded
                        activePreviewReader = downgraded
                        Log.w(
                            TAG,
                            "Session config rejected; retrying with YUV preview ${downgraded.width}x${downgraded.height}",
                        )
                        created = tryTier(
                            buildOutputs(activePreviewReader, effectivePhysId, includeRaw = true, includeMaxRaw = false),
                        )
                    } else {
                        closeReaders(downgraded)
                    }
                }
            }
            // Tier 4: drop rawOutput so preview + JPEG still start cleanly.
            if (created == null && rawOutput != null) {
                Log.w(TAG, "Session config with RAW output rejected; dropping RAW stream for preview + JPEG")
                droppedRaw = true
                created = tryTier(
                    buildOutputs(activePreviewReader, effectivePhysId, includeRaw = false, includeMaxRaw = false),
                )
            }
            val finalSession = created ?: throw (lastError
                ?: CameraPluginException.SessionConfigureFailed("Unable to configure capture session"))
            val rawDropped = (rawReader != null && droppedRaw) ||
                (rawReader == null && initialMaxRawReader != null && maxRawReader == null)
            return ConfiguredBaseSession(
                session = finalSession,
                maxRawReader = maxRawReader,
                strippedPhysicalCameraId = strippedPhysicalCameraId,
                previewReader = replacementPreviewReader,
                rawReaderDropped = rawDropped,
            )
        } catch (err: Throwable) {
            closeReaders(replacementPreviewReader)
            throw err
        }
    }

    fun openDevice(
        context: Context,
        manager: CameraManager,
        cameraId: String,
        handler: Handler,
        timeoutSeconds: Long,
        deviceClosed: AtomicBoolean,
        onRuntimeDisconnect: ((String) -> Unit)? = null,
    ): CameraDevice {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            throw CameraPluginException.PermissionRequired()
        }
        val latch = CountDownLatch(1)
        val opened = AtomicReference<CameraDevice?>(null)
        val failure = AtomicReference<String?>(null)
        val isTimedOut = AtomicBoolean(false)
        manager.openCamera(
            cameraId,
            object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) {
                    if (isTimedOut.get() || !opened.compareAndSet(null, camera)) {
                        deviceClosed.set(true)
                        closeQuietly("duplicate or timed out camera $cameraId") { camera.close() }
                    } else {
                        latch.countDown()
                    }
                }

                override fun onClosed(camera: CameraDevice) {
                    deviceClosed.set(true)
                }

                private fun handleFatalCameraState(camera: CameraDevice, reason: String) {
                    val wasAlreadyOpen = opened.get() === camera && latch.count == 0L
                    failure.set(reason)
                    if (deviceClosed.compareAndSet(false, true)) {
                        closeQuietly(reason) { camera.close() }
                    }
                    latch.countDown()
                    if (wasAlreadyOpen) {
                        Log.w(TAG, "Runtime camera preemption/failure ($reason); closing readers")
                        onRuntimeDisconnect?.invoke(reason)
                    }
                }

                override fun onDisconnected(camera: CameraDevice) =
                    handleFatalCameraState(camera, "camera $cameraId disconnected")

                override fun onError(camera: CameraDevice, error: Int) =
                    handleFatalCameraState(camera, "camera $cameraId error $error")
            },
            handler,
        )
        if (!latch.await(timeoutSeconds, TimeUnit.SECONDS)) {
            isTimedOut.set(true)
            opened.getAndSet(null)?.let { device ->
                closeQuietly("timed out camera $cameraId") { device.close() }
            }
            throw CameraPluginException.OpenFailed("Timed out opening camera $cameraId")
        }
        return opened.get()
            ?: throw CameraPluginException.OpenFailed(failure.get() ?: "camera $cameraId did not open")
    }

    internal class SessionImageReaders(
        val previewReader: ImageReader,
        val rawReader: ImageReader?,
        val maxRawReader: ImageReader?,
        val jpegReader: ImageReader,
    )

    internal fun createSessionImageReaders(
        selection: CameraSelection,
        previewTarget: Size,
        preferredYuvWidth: Int,
        preferredYuvHeight: Int,
        rawBufferCount: Int,
        maxRawBufferCount: Int,
        jpegBufferCount: Int,
        handler: Handler,
        previewListener: ImageReader.OnImageAvailableListener,
    ): SessionImageReaders {
        val highResTarget = Size(
            maxOf(previewTarget.width, previewTarget.height, preferredYuvWidth),
            maxOf(minOf(previewTarget.width, previewTarget.height), preferredYuvHeight),
        )
        val previewReader = newPreviewReader(
            selection.characteristics,
            highResTarget,
            selection.negativeSize,
        ).apply { setOnImageAvailableListener(previewListener, handler) }
        val rawReader = selection.raw?.let { spec ->
            ImageReader.newInstance(spec.size.width, spec.size.height, spec.format, rawBufferCount)
        }
        val maxRawReader = if (selection.raw == null) {
            selection.maxRaw?.let { spec ->
                ImageReader.newInstance(spec.size.width, spec.size.height, spec.format, maxRawBufferCount)
            }
        } else {
            null
        }
        val jpegReader = ImageReader.newInstance(
            selection.jpeg.size.width,
            selection.jpeg.size.height,
            ImageFormat.JPEG,
            jpegBufferCount,
        )
        return SessionImageReaders(previewReader, rawReader, maxRawReader, jpegReader)
    }

    internal fun createTemporaryMaxRawSession(
        device: CameraDevice,
        previewSurface: Surface,
        tempMaxRawSurface: Surface,
        readout: SensorReadout,
        physicalCameraId: String?,
        handler: Handler,
        timeoutSeconds: Long,
    ): PhysicalFallbackSession {
        return try {
            PhysicalFallbackSession(
                session = createSession(
                    device,
                    listOf(
                        SessionOutput(previewSurface, SensorReadout.STANDARD, physicalCameraId),
                        SessionOutput(tempMaxRawSurface, readout, physicalCameraId),
                    ),
                    handler,
                    timeoutSeconds,
                ),
                strippedPhysicalCameraId = false,
            )
        } catch (err: CameraPluginException.SessionConfigureFailed) {
            Log.d(TAG, "Preview + maxRaw session rejected (${err.message}); retrying isolated maxRaw")
            try {
                PhysicalFallbackSession(
                    session = createSession(
                        device,
                        listOf(SessionOutput(tempMaxRawSurface, readout, physicalCameraId)),
                        handler,
                        timeoutSeconds,
                    ),
                    strippedPhysicalCameraId = false,
                )
            } catch (innerErr: CameraPluginException.SessionConfigureFailed) {
                if (physicalCameraId != null) {
                    Log.w(TAG, "Isolated maxRaw with physicalCameraId=$physicalCameraId rejected; retrying logical")
                    PhysicalFallbackSession(
                        session = createSession(
                            device,
                            listOf(SessionOutput(tempMaxRawSurface, readout, null)),
                            handler,
                            timeoutSeconds,
                        ),
                        strippedPhysicalCameraId = true,
                    )
                } else {
                    throw innerErr
                }
            }
        }
    }
}
