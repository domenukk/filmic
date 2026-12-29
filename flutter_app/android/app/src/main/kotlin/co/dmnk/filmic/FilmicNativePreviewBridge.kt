package co.dmnk.filmic

import android.graphics.ImageFormat
import android.hardware.HardwareBuffer
import android.os.Build
import android.util.Log
import android.view.Surface
import androidx.annotation.RequiresApi
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Zero-copy native preview & video pixel bridge (`S20.12`).
 *
 * Hands Camera2 `YUV_420_888` plane buffers, video `RGB8` frames, `MediaCodec` `Image` planes,
 * and `Bitmap` `ARGB` buffers straight to `libfilmic_engine.so` (Rust). All per-pixel compute
 * happens in Rust.
 */
object FilmicNativePreviewBridge {
    private const val TAG = "FilmicNativePreview"
    internal const val NATIVE_STAGE_LOG_TAG = "filmic_engine"
    private const val YUV_PLANE_COUNT = 3
    private const val YUV_STRIDE_COUNT = 6
    private const val P010_BYTES_PER_SAMPLE = 2
    private val P010_MSB_BYTE_OFFSET: Int =
        if (ByteOrder.nativeOrder() == ByteOrder.LITTLE_ENDIAN) 1 else 0

    /**
     * Returns a zero-copy byte-offset slice exposing the top 8 bits (`sample10 >> 2`) of each
     * 16-bit `ImageFormat.YCBCR_P010` sample at the plane's native `rowStride` and `pixelStride`.
     */
    internal fun sliceP010MsbPlane(buffer: ByteBuffer): ByteBuffer? {
        val dup = buffer.duplicate()
        if (dup.remaining() < P010_BYTES_PER_SAMPLE) {
            return null
        }
        dup.position(dup.position() + P010_MSB_BYTE_OFFSET)
        return dup.slice()
    }

    /** Returned by [materializeStagedVideoFrame] when no new camera frame was staged. */
    const val NO_STAGED_VIDEO_FRAME = Long.MIN_VALUE

    /** Sentinel handle returned by [initVulkanPreviewSurface] when Vulkan preview is unavailable. */
    const val NO_VULKAN_SURFACE_HANDLE = 0L
    const val VULKAN_RENDER_OUTCOME_NEEDS_REBIND: Int = -2
    const val VULKAN_RENDER_OUTCOME_FAILED = -1
    const val VULKAN_RENDER_OUTCOME_SKIPPED = 0
    const val VULKAN_RENDER_OUTCOME_SLOT_BASE = 1
    private const val DEFAULT_SENSOR_ORIENTATION_DEGREES = 0
    private const val MIN_PREVIEW_CROP_FACTOR = 1.0
    private const val MAX_PREVIEW_CROP_FACTOR = 16.0
    private const val ERROR_NATIVE_LIB_UNAVAILABLE_DNG =
        "libfilmic_engine.so is not loaded; cannot encode sensor DNG"
    private const val ERROR_NATIVE_LIB_UNAVAILABLE_SSOT =
        "libfilmic_engine.so is not loaded; Rust SSoT JNI call cannot execute"
    private const val ERROR_NATIVE_DNG_V3_FAILED_PREFIX = "Native Rust V3 sensor DNG writer failed for "

    internal fun requireNativeAvailable() {
        check(isAvailable) { ERROR_NATIVE_LIB_UNAVAILABLE_SSOT }
    }

    val isAvailable: Boolean = runCatching {
        System.loadLibrary("filmic_engine")
        if (isNativeStageLoggingLoggable()) {
            runCatching { setNativeStageLoggingEnabledNative(true) }
                .onFailure { err -> Log.d(TAG, "Stage logcat init skipped: ${err.message}") }
        }
        true
    }.getOrElse { error ->
        Log.w(TAG, "libfilmic_engine.so not loaded for direct JNI preview bridge: ${error.message}")
        false
    }

    internal fun isNativeStageLoggingLoggable(): Boolean =
        runCatching { Log.isLoggable(NATIVE_STAGE_LOG_TAG, Log.DEBUG) }
            .onFailure { err -> Log.d(TAG, "isLoggable check failed: ${err.message}") }
            .getOrDefault(false)

    /**
     * Enables or disables Rust `filmic_engine` `Debug` stage logging (`capture stage ...`) to
     * Android `logcat` at runtime (including in Release APKs via
     * `adb shell setprop log.tag.filmic_engine DEBUG`).
     */
    fun setNativeStageLoggingEnabled(enabled: Boolean) {
        if (!isAvailable) {
            return
        }
        runCatching { setNativeStageLoggingEnabledNative(enabled) }
            .onFailure { err -> Log.w(TAG, "setNativeStageLoggingEnabled failed: ${err.message}") }
    }

    /** Enables Rust stage logging when `adb shell setprop log.tag.filmic_engine DEBUG` is active. */
    fun syncNativeStageLoggingFromLogcat() {
        if (isNativeStageLoggingLoggable()) {
            setNativeStageLoggingEnabled(true)
        }
    }

    private inline fun <T> callNativeOrNull(block: () -> T?): T? =
        if (isAvailable) {
            runCatching(block)
                .onFailure { err -> Log.w(TAG, "JNI bridge call failed: ${err.message}", err) }
                .getOrNull()
        } else {
            null
        }

    private inline fun callNativeBool(block: () -> Boolean): Boolean =
        if (isAvailable) {
            runCatching(block)
                .onFailure { err -> Log.w(TAG, "JNI bridge call failed: ${err.message}", err) }
                .getOrDefault(false)
        } else {
            false
        }

    private inline fun callNativeBytes(block: () -> ByteArray?): ByteArray =
        callNativeOrNull(block) ?: ByteArray(0)

    private inline fun withDirectYuvPlanes(
        image: android.media.Image,
        methodName: String,
        invoke: (
            android.media.Image.Plane,
            android.media.Image.Plane,
            android.media.Image.Plane,
        ) -> Boolean,
    ): Boolean {
        if (!isAvailable) {
            return false
        }
        val planes = image.planes
        if (planes.size < YUV_PLANE_COUNT) {
            return false
        }
        val (y, u, v) = Triple(planes[0], planes[1], planes[2])
        if (!y.buffer.isDirect || !u.buffer.isDirect || !v.buffer.isDirect) {
            return false
        }
        return try {
            invoke(y, u, v)
        } catch (error: UnsatisfiedLinkError) {
            Log.w(TAG, "$methodName link error: ${error.message}")
            false
        }
    }

    /**
     * Converts a `YUV_420_888` [image] to RGB8 in Rust (reading the plane buffers in place) and
     * publishes it into the native preview pool. Returns `false` if the native library is
     * unavailable or the frame is invalid (the frame is then dropped).
     */
    fun publishYuvFrame(
        image: android.media.Image,
        targetWidth: Int,
        targetHeight: Int,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
    ): Boolean = withDirectYuvPlanes(image, "convertYuvAndPublish") { y, u, v ->
        val isP010 = image.format == ImageFormat.YCBCR_P010
        val yBuf = if (isP010) sliceP010MsbPlane(y.buffer) ?: return@withDirectYuvPlanes false else y.buffer
        val uBuf = if (isP010) sliceP010MsbPlane(u.buffer) ?: return@withDirectYuvPlanes false else u.buffer
        val vBuf = if (isP010) sliceP010MsbPlane(v.buffer) ?: return@withDirectYuvPlanes false else v.buffer
        convertYuvAndPublish(
            yBuf, uBuf, vBuf,
            y.rowStride, y.pixelStride,
            u.rowStride, u.pixelStride,
            v.rowStride, v.pixelStride,
            image.width, image.height,
            targetWidth, targetHeight,
            sensorOrientationDegrees, mirrorHorizontal, cropFactor,
        )
    }

    /** Copies the latest Rust-converted RGB8 preview frame into [dst]; `false` if unavailable. */
    fun copyLatestPreviewRgb(dst: ByteArray, width: Int, height: Int): Boolean =
        callNativeBool { copyLatestPreviewRgbNative(dst, width, height) }

    fun buildStructuredTestPatternRgb(width: Int, height: Int): ByteArray =
        callNativeBytes { buildStructuredTestPatternRgbNative(width, height) }

    fun gradeRgbFrameInPlace(
        rgbBytes: ByteArray, width: Int, height: Int, isHlg: Boolean,
        exposureEv: Float, contrast: Float, warmth: Float, tint: Float, saturation: Float,
        highlightRolloff: Float, shadowLift: Float, grainAmount: Float, frameSeed: Int,
        isAlreadyLogEncoded: Boolean,
    ): Boolean = callNativeBool {
        gradeRgbFrameInPlaceNative(
            rgbBytes, width, height, isHlg, exposureEv, contrast, warmth, tint, saturation,
            highlightRolloff, shadowLift, grainAmount, frameSeed, isAlreadyLogEncoded,
        )
    }

    fun unpackArgbToRgb(argbPixels: IntArray): ByteArray =
        callNativeBytes { unpackArgbToRgbNative(argbPixels) }

    fun encodeRgbToBmpBottomUp(rgbBytes: ByteArray, width: Int, height: Int): ByteArray =
        callNativeBytes { encodeRgbToBmpBottomUpNative(rgbBytes, width, height) }

    fun encodeRgbToYuvPlanes(
        rgbBytes: ByteArray, srcWidth: Int, srcHeight: Int, dstWidth: Int, dstHeight: Int,
        is10BitLog: Boolean,
        yBuf: ByteBuffer, yRowStride: Int, yPixelStride: Int,
        uBuf: ByteBuffer, uRowStride: Int, uPixelStride: Int,
        vBuf: ByteBuffer?, vRowStride: Int, vPixelStride: Int,
    ): Boolean = callNativeBool {
        encodeRgbToYuvPlanesNative(
            rgbBytes, srcWidth, srcHeight, dstWidth, dstHeight, is10BitLog,
            yBuf, yRowStride, yPixelStride, uBuf, uRowStride, uPixelStride, vBuf, vRowStride, vPixelStride,
        )
    }

    fun encodeRgbToYuvByteArray(
        rgbBytes: ByteArray, srcWidth: Int, srcHeight: Int, dstWidth: Int, dstHeight: Int,
        expectedBytes: Int, is10BitLog: Boolean,
    ): ByteArray = callNativeBytes {
        encodeRgbToYuvByteArrayNative(
            rgbBytes, srcWidth, srcHeight, dstWidth, dstHeight, expectedBytes, is10BitLog,
        )
    }

    fun parseRecipeGradeParams(recipeJson: String): FloatArray? =
        callNativeOrNull { parseRecipeGradeParamsNative(recipeJson) }

    fun buildXmpSidecarXml(
        recipeJson: String,
        logSource: String,
        width: Int,
        height: Int,
        fps: Int,
    ): String? = callNativeOrNull {
        buildXmpSidecarXmlNative(recipeJson, logSource, width, height, fps)
    }

    fun xmpSidecarMatchesRecipe(xmpXml: String, targetRecipeJson: String): Boolean =
        callNativeBool { xmpSidecarMatchesRecipeNative(xmpXml, targetRecipeJson) }

    fun buildMp4ColrBox10Bit(logSource: String): ByteArray =
        callNativeBytes { buildMp4ColrBox10BitNative(logSource) }

    fun parseSyntheticMp4Header(headerBytes: ByteArray): IntArray? =
        callNativeOrNull { parseSyntheticMp4HeaderNative(headerBytes) }

    fun planAndBenchmarkVideoModes(
        hardwareFormats: IntArray,
        canExport4k: Boolean,
        canExport1080p: Boolean,
        canExport720p: Boolean,
    ): DoubleArray = callNativeOrNull {
        planAndBenchmarkVideoModesNative(hardwareFormats, canExport4k, canExport1080p, canExport720p)
    } ?: DoubleArray(0)

    fun fitDimensionsWithin(
        srcWidth: Int,
        srcHeight: Int,
        maxWidth: Int,
        maxHeight: Int,
        sensorOrientationDegrees: Int = 0,
    ): Pair<Int, Int>? = callNativeOrNull {
        fitDimensionsWithinNative(srcWidth, srcHeight, maxWidth, maxHeight, sensorOrientationDegrees)
    }?.takeIf { it.size >= 2 }?.let { Pair(it[0], it[1]) }

    fun equivalentFocalFromSensorMm(
        focalLengthMm: Double,
        sensorWidthMm: Double,
        sensorHeightMm: Double,
    ): Double? = callNativeOrNull {
        equivalentFocalFromSensorMmNative(focalLengthMm, sensorWidthMm, sensorHeightMm)
    }

    fun resetVideoRecordingScratch() {
        if (isAvailable) {
            runCatching { resetVideoRecordingScratchNative() }
                .onFailure { Log.w(TAG, "resetVideoRecordingScratchNative failed: ${it.message}") }
        }
    }

    fun setVideoRecordingActive(active: Boolean) {
        if (isAvailable) {
            runCatching { setVideoRecordingActiveNative(active) }
                .onFailure { Log.w(TAG, "setVideoRecordingActiveNative failed: ${it.message}") }
        }
    }

    fun setStillCaptureActive(active: Boolean) {
        if (isAvailable) {
            runCatching { setStillCaptureActiveNative(active) }
                .onFailure { Log.w(TAG, "setStillCaptureActiveNative failed: ${it.message}") }
        }
    }

    fun shouldPauseVideoDevelopment(): Boolean =
        callNativeBool { shouldPauseVideoDevelopmentNative() }

    fun waitForVideoDevelopmentSlot(timeoutMs: Int): Boolean =
        if (isAvailable) {
            runCatching { waitForVideoDevelopmentSlotNative(timeoutMs) }
                .onFailure { Log.w(TAG, "waitForVideoDevelopmentSlotNative failed: ${it.message}") }
                .getOrDefault(true)
        } else {
            true
        }

    fun setVideoDevelopScratchRetentionActive(active: Boolean) {
        if (isAvailable) {
            runCatching { setVideoDevelopScratchRetentionActiveNative(active) }
                .onFailure { Log.w(TAG, "setVideoDevelopScratchRetentionActiveNative failed: ${it.message}") }
        }
    }

    fun encodeScratchToYuvPlanes(
        dstWidth: Int, dstHeight: Int, is10BitLog: Boolean,
        yBuf: ByteBuffer, yRowStride: Int, yPixelStride: Int,
        uBuf: ByteBuffer, uRowStride: Int, uPixelStride: Int,
        vBuf: ByteBuffer?, vRowStride: Int, vPixelStride: Int,
    ): Boolean = callNativeBool {
        encodeScratchToYuvPlanesNative(
            dstWidth, dstHeight, is10BitLog,
            yBuf, yRowStride, yPixelStride, uBuf, uRowStride, uPixelStride, vBuf, vRowStride, vPixelStride,
        )
    }

    fun encodeScratchToYuvByteArray(
        dstWidth: Int,
        dstHeight: Int,
        expectedBytes: Int,
        is10BitLog: Boolean,
    ): ByteArray = callNativeBytes {
        encodeScratchToYuvByteArrayNative(dstWidth, dstHeight, expectedBytes, is10BitLog)
    }

    fun encodeScratchPosterBmp(): ByteArray? =
        callNativeOrNull { encodeScratchPosterBmpNative() }

    /**
     * Converts a `YUV_420_888` [image] to RGB8 in Rust directly into the video recording scratch
     * buffer without modifying the live viewfinder preview pool (`S22.1`).
     */
    fun stageYuvFrameForVideo(
        image: android.media.Image,
        targetWidth: Int,
        targetHeight: Int,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        captureNanos: Long,
    ): Boolean = withDirectYuvPlanes(image, "stageYuvForVideoNative") { y, u, v ->
        stageYuvForVideoNative(
            y.buffer, u.buffer, v.buffer,
            y.rowStride, y.pixelStride,
            u.rowStride, u.pixelStride,
            v.rowStride, v.pixelStride,
            image.width, image.height,
            targetWidth, targetHeight,
            sensorOrientationDegrees, mirrorHorizontal, cropFactor, captureNanos,
        )
    }

    /**
     * Converts the newest frame staged by [stageYuvFrameForVideo] into the encode source and
     * returns the `captureNanos` it was staged with, or [NO_STAGED_VIDEO_FRAME] when nothing new
     * was staged since the last call. Pairs each encoded frame with its own timestamp.
     */
    fun materializeStagedVideoFrame(): Long =
        if (isAvailable) {
            runCatching { materializeStagedVideoFrameNative() }
                .onFailure { err -> Log.w(TAG, "materializeStagedVideoFrameNative failed: ${err.message}", err) }
                .getOrDefault(NO_STAGED_VIDEO_FRAME)
        } else {
            NO_STAGED_VIDEO_FRAME
        }

    /**
     * Develops one `MediaCodec`-decoded frame ([decoded]: `YUV_420_888` or `P010`) straight into
     * the encoder input image [encoderInput]: applies non-zero [decodedCropLeft]/[decodedCropTop]
     * byte-offset slicing across Y, U, and V planes, colour conversion (per [decodedColorStandard],
     * [decodedColorTransfer], [decodedFullRange], and [decodedRotationDegrees]), film-stock
     * grading of [recipeJson] / [stockName], and encoding, all in Rust without any Java pixel
     * arrays (`S7`, `S7b`).
     */
    fun developDecodedFrameIntoImage(
        decoded: android.media.Image,
        decodedWidth: Int,
        decodedHeight: Int,
        decodedTenBit: Boolean,
        decodedColorStandard: Int,
        decodedColorTransfer: Int,
        decodedFullRange: Boolean,
        decodedRotationDegrees: Int,
        recipeJson: String?,
        stockName: String?,
        frameIndex: Long,
        encoderInput: android.media.Image,
        encoderWidth: Int,
        encoderHeight: Int,
        encoderTenBit: Boolean,
        decodedCropLeft: Int = 0,
        decodedCropTop: Int = 0,
    ): Boolean {
        if (!isAvailable || decoded.planes.size < YUV_PLANE_COUNT || encoderInput.planes.size < 2) {
            return false
        }
        val src = decoded.planes
        val dst = encoderInput.planes
        val dstV = if (dst.size >= YUV_PLANE_COUNT) dst[2] else null
        return developDecodedPlanesIntoBuffers(
            srcY = src[0].buffer,
            srcU = src[1].buffer,
            srcV = src[2].buffer,
            srcStrides = intArrayOf(
                src[0].rowStride, src[0].pixelStride,
                src[1].rowStride, src[1].pixelStride,
                src[2].rowStride, src[2].pixelStride,
            ),
            decodedCropLeft = decodedCropLeft,
            decodedCropTop = decodedCropTop,
            decodedWidth = decodedWidth,
            decodedHeight = decodedHeight,
            decodedTenBit = decodedTenBit,
            decodedColorStandard = decodedColorStandard,
            decodedColorTransfer = decodedColorTransfer,
            decodedFullRange = decodedFullRange,
            decodedRotationDegrees = decodedRotationDegrees,
            recipeJson = recipeJson,
            stockName = stockName,
            frameIndex = frameIndex,
            encoderWidth = encoderWidth,
            encoderHeight = encoderHeight,
            encoderTenBit = encoderTenBit,
            dstY = dst[0].buffer,
            dstU = dst[1].buffer,
            dstV = dstV?.buffer,
            dstStrides = intArrayOf(
                dst[0].rowStride, dst[0].pixelStride,
                dst[1].rowStride, dst[1].pixelStride,
                dstV?.rowStride ?: dst[1].rowStride, dstV?.pixelStride ?: dst[1].pixelStride,
            ),
        )
    }

    /**
     * Slices direct source Y/U/V [ByteBuffer]s by `[decodedCropLeft, decodedCropTop]` (4:2:0
     * chroma halving on U/V) and invokes [developDecodedFrameIntoPlanesNative].
     */
    internal fun developDecodedPlanesIntoBuffers(
        srcY: ByteBuffer,
        srcU: ByteBuffer,
        srcV: ByteBuffer,
        srcStrides: IntArray,
        decodedCropLeft: Int,
        decodedCropTop: Int,
        decodedWidth: Int,
        decodedHeight: Int,
        decodedTenBit: Boolean,
        decodedColorStandard: Int,
        decodedColorTransfer: Int,
        decodedFullRange: Boolean,
        decodedRotationDegrees: Int,
        recipeJson: String?,
        stockName: String?,
        frameIndex: Long,
        encoderWidth: Int,
        encoderHeight: Int,
        encoderTenBit: Boolean,
        dstY: ByteBuffer,
        dstU: ByteBuffer,
        dstV: ByteBuffer?,
        dstStrides: IntArray,
        invokeNative: (ByteBuffer, ByteBuffer, ByteBuffer) -> Boolean = { y, u, v ->
            developDecodedFrameIntoPlanesNative(
                y, u, v,
                srcStrides,
                decodedWidth, decodedHeight,
                decodedTenBit,
                decodedColorStandard, decodedColorTransfer, decodedFullRange,
                decodedRotationDegrees,
                recipeJson, stockName, frameIndex,
                encoderWidth, encoderHeight, encoderTenBit,
                dstY, dstU, dstV,
                dstStrides,
            )
        },
    ): Boolean {
        if (!isAvailable ||
            !srcY.isDirect || !srcU.isDirect || !srcV.isDirect ||
            !dstY.isDirect || !dstU.isDirect || (dstV != null && !dstV.isDirect) ||
            srcStrides.size < YUV_STRIDE_COUNT || dstStrides.size < YUV_STRIDE_COUNT
        ) {
            return false
        }
        val sliceOffsets = VideoClipDeveloper.computeCropPlaneByteOffsets(
            cropLeft = decodedCropLeft,
            cropTop = decodedCropTop,
            cropWidth = decodedWidth,
            cropHeight = decodedHeight,
            yRowStride = srcStrides[0],
            yPixelStride = srcStrides[1],
            uRowStride = srcStrides[2],
            uPixelStride = srcStrides[3],
            vRowStride = srcStrides[4],
            vPixelStride = srcStrides[5],
            yLimitBytes = srcY.limit(),
            uLimitBytes = srcU.limit(),
            vLimitBytes = srcV.limit(),
        ) ?: return false
        val slicedY = VideoClipDeveloper.sliceDirectPlaneBuffer(srcY, sliceOffsets.yOffsetBytes)
        val slicedU = VideoClipDeveloper.sliceDirectPlaneBuffer(srcU, sliceOffsets.uOffsetBytes)
        val slicedV = VideoClipDeveloper.sliceDirectPlaneBuffer(srcV, sliceOffsets.vOffsetBytes)
        return runCatching {
            invokeNative(slicedY, slicedU, slicedV)
        }.onFailure { err ->
            Log.w(TAG, "developDecodedFrameIntoPlanesNative failed: ${err.message}", err)
        }.getOrDefault(false)
    }

    /**
     * Grades an RGB8 buffer in place using the full `DevelopmentRecipe` still-image pipeline (`S22.2`).
     */
    fun gradeRgbWithRecipeInPlace(
        rgbBytes: ByteArray,
        width: Int,
        height: Int,
        recipeJson: String?,
        stockName: String?,
        frameSeed: Long,
    ): Boolean = callNativeBool {
        gradeRgbWithRecipeInPlaceNative(rgbBytes, width, height, recipeJson, stockName, frameSeed)
    }

    /**
     * Canonical V3 zero-copy JNI bridge into Rust `writeSensorRawDngV3Native`, forwarding DNG 1.4/1.7
     * `CameraCalibration1/2`, `AnalogBalance`, and `DefaultCrop` `[x, y, width, height]` alongside
     * local civil timestamp `(capturedAtEpochMs, utcOffsetMinutes)` and Camera2 optical calibration.
     */
    fun writeSensorRawDngV3(
        rawPlaneBuffer: ByteBuffer,
        width: Int, height: Int, rowStride: Int, imageFormat: Int,
        outputPath: String, make: String, model: String, uniqueCameraModel: String,
        capturedAtEpochMs: Long, orientationExif: Int, cfaArrangement: Int,
        blackLevels: FloatArray, blackLevelsAreRggb: Boolean, cameraWhiteLevel: Int,
        cm1Srational: IntArray?, cm2Srational: IntArray?,
        calibMat1Srational: IntArray? = null, calibMat2Srational: IntArray? = null,
        analogBalanceRational: IntArray? = null, defaultCropXywh: IntArray? = null,
        fm1Srational: IntArray?, fm2Srational: IntArray?, asShotNeutralRational: IntArray?,
        calibIllum1: Int, calibIllum2: Int,
        lsmCols: Int, lsmRows: Int, lsmRggbGains: FloatArray?,
        compressionMode: Int, utcOffsetMinutes: Int,
        exposureTimeNs: Long, sensitivityIso: Int,
        postRawSensitivityBoost: Int = HardwareCameraPluginRules.NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
        fNumber: Float, focalLengthMm: Float, sensorDiagonalMm: Float,
        noiseProfilePairs: DoubleArray? = null,
        lensDistortion: FloatArray? = null,
        lensIntrinsics: FloatArray? = null,
        hotPixelXyPairs: IntArray? = null,
    ) {
        check(isAvailable) { ERROR_NATIVE_LIB_UNAVAILABLE_DNG }
        val ok = writeSensorRawDngV3Native(
            rawPlaneBuffer, width, height, rowStride, imageFormat, outputPath,
            make, model, uniqueCameraModel, capturedAtEpochMs, orientationExif,
            cfaArrangement, blackLevels, blackLevelsAreRggb, cameraWhiteLevel,
            cm1Srational, cm2Srational, calibMat1Srational, calibMat2Srational,
            analogBalanceRational, defaultCropXywh,
            fm1Srational, fm2Srational, asShotNeutralRational,
            calibIllum1, calibIllum2, lsmCols, lsmRows, lsmRggbGains,
            compressionMode, utcOffsetMinutes, exposureTimeNs, sensitivityIso,
            postRawSensitivityBoost, fNumber, focalLengthMm, sensorDiagonalMm,
            noiseProfilePairs, lensDistortion, lensIntrinsics, hotPixelXyPairs,
        )
        if (!ok) {
            throw IllegalArgumentException("$ERROR_NATIVE_DNG_V3_FAILED_PREFIX$outputPath")
        }
    }

    /** Binds a Flutter `SurfaceProducer` [surface] to a native Vulkan preview swapchain context. */
    fun initVulkanPreviewSurface(surface: Surface): Long =
        if (isAvailable) {
            runCatching { initVulkanPreviewSurfaceNative(surface) }
                .onFailure { err -> Log.w(TAG, "initVulkanPreviewSurfaceNative failed: ${err.message}") }
                .getOrDefault(NO_VULKAN_SURFACE_HANDLE)
        } else {
            NO_VULKAN_SURFACE_HANDLE
        }

    /**
     * Grades and presents a Camera2 `HardwareBuffer` onto [handle], returning `1 + slot` when
     * submitted to GPU in-flight `slot` (`in_flight_fences[slot]` for the previous frame on `slot`
     * having signaled), [VULKAN_RENDER_OUTCOME_SKIPPED] (`0`) when skipped without GPU submit, or
     * [VULKAN_RENDER_OUTCOME_FAILED] (`-1`) on failure.
     */
    @RequiresApi(Build.VERSION_CODES.Q)
    fun renderVulkanPreviewHardwareBufferSlot(
        handle: Long,
        buffer: HardwareBuffer,
        sensorOrientationDegrees: Int = DEFAULT_SENSOR_ORIENTATION_DEGREES,
        mirrorHorizontal: Boolean = false,
        cropFactor: Double = MIN_PREVIEW_CROP_FACTOR,
        thermalThrottled: Boolean = false,
    ): Int {
        if (handle == NO_VULKAN_SURFACE_HANDLE || !isAvailable) {
            return VULKAN_RENDER_OUTCOME_FAILED
        }
        val safeCrop = if (cropFactor.isFinite()) {
            cropFactor.coerceIn(MIN_PREVIEW_CROP_FACTOR, MAX_PREVIEW_CROP_FACTOR).toFloat()
        } else {
            MIN_PREVIEW_CROP_FACTOR.toFloat()
        }
        return runCatching {
            renderVulkanPreviewHardwareBufferSlotNative(
                handle,
                buffer,
                sensorOrientationDegrees,
                mirrorHorizontal,
                safeCrop,
                thermalThrottled,
            )
        }.onFailure { err ->
            Log.w(TAG, "renderVulkanPreviewHardwareBufferSlotNative failed: ${err.message}")
        }.getOrDefault(VULKAN_RENDER_OUTCOME_FAILED)
    }

    /**
     * Waits for all in-flight preview submissions on [handle] to complete and clears cached
     * `AHardwareBuffer` imports before a Camera2 `ImageReader` closes.
     */
    fun flushVulkanPreviewInputs(handle: Long) {
        if (handle != NO_VULKAN_SURFACE_HANDLE && isAvailable) {
            runCatching { flushVulkanPreviewInputsNative(handle) }
                .onFailure { err -> Log.w(TAG, "flushVulkanPreviewInputsNative failed: ${err.message}") }
        }
    }

    /** Detaches only the swapchain/VkSurfaceKHR before resizing `SurfaceProducer`. Returns `false` on failure. */
    fun suspendVulkanPreviewSurface(handle: Long): Boolean =
        if (handle != NO_VULKAN_SURFACE_HANDLE && isAvailable) {
            runCatching { suspendVulkanPreviewSurfaceNative(handle) }
                .onFailure { err -> Log.w(TAG, "suspendVulkanPreviewSurfaceNative failed: ${err.message}") }
                .getOrDefault(false)
        } else {
            false
        }

    /** Rebinds an existing Vulkan preview context to a resized `Surface` without destroying `VkDevice`. */
    fun rebindVulkanPreviewSurface(handle: Long, surface: Surface): Boolean =
        if (handle != NO_VULKAN_SURFACE_HANDLE && isAvailable) {
            runCatching { rebindVulkanPreviewSurfaceNative(handle, surface) }
                .onFailure { err -> Log.w(TAG, "rebindVulkanPreviewSurfaceNative failed: ${err.message}") }
                .getOrDefault(false)
        } else {
            false
        }

    /** Destroys a native Vulkan preview context previously created by [initVulkanPreviewSurface]. */
    fun destroyVulkanPreviewSurface(handle: Long) {
        if (handle != NO_VULKAN_SURFACE_HANDLE && isAvailable) {
            runCatching { destroyVulkanPreviewSurfaceNative(handle) }
                .onFailure { err -> Log.w(TAG, "destroyVulkanPreviewSurfaceNative failed: ${err.message}") }
        }
    }

    @JvmStatic
    private external fun initVulkanPreviewSurfaceNative(surface: Surface): Long

    @JvmStatic
    private external fun renderVulkanPreviewHardwareBufferSlotNative(
        handle: Long,
        hardwareBuffer: HardwareBuffer,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Float,
        thermalThrottled: Boolean,
    ): Int

    @JvmStatic
    private external fun flushVulkanPreviewInputsNative(handle: Long)

    @JvmStatic
    private external fun suspendVulkanPreviewSurfaceNative(handle: Long): Boolean

    @JvmStatic
    private external fun rebindVulkanPreviewSurfaceNative(handle: Long, surface: Surface): Boolean

    @JvmStatic
    private external fun destroyVulkanPreviewSurfaceNative(handle: Long)

    @JvmStatic
    private external fun copyLatestPreviewRgbNative(dst: ByteArray, width: Int, height: Int): Boolean

    @JvmStatic
    private external fun developDecodedFrameIntoPlanesNative(
        srcY: ByteBuffer,
        srcU: ByteBuffer,
        srcV: ByteBuffer,
        srcStrides: IntArray,
        srcWidth: Int,
        srcHeight: Int,
        srcTenBit: Boolean,
        srcColorStandard: Int,
        srcColorTransfer: Int,
        srcFullRange: Boolean,
        srcRotationDegrees: Int,
        recipeJson: String?,
        stockName: String?,
        frameIndex: Long,
        dstWidth: Int,
        dstHeight: Int,
        dstTenBit: Boolean,
        dstY: ByteBuffer,
        dstU: ByteBuffer,
        dstV: ByteBuffer?,
        dstStrides: IntArray,
    ): Boolean

    @JvmStatic
    private external fun convertYuvAndPublish(
        yBuffer: ByteBuffer,
        uBuffer: ByteBuffer,
        vBuffer: ByteBuffer,
        yRowStride: Int,
        yPixelStride: Int,
        uRowStride: Int,
        uPixelStride: Int,
        vRowStride: Int,
        vPixelStride: Int,
        srcWidth: Int,
        srcHeight: Int,
        targetWidth: Int,
        targetHeight: Int,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
    ): Boolean

    @JvmStatic
    private external fun buildStructuredTestPatternRgbNative(width: Int, height: Int): ByteArray?

    @JvmStatic
    private external fun gradeRgbFrameInPlaceNative(
        rgbBytes: ByteArray,
        width: Int,
        height: Int,
        isHlg: Boolean,
        exposureEv: Float,
        contrast: Float,
        warmth: Float,
        tint: Float,
        saturation: Float,
        highlightRolloff: Float,
        shadowLift: Float,
        grainAmount: Float,
        frameSeed: Int,
        isAlreadyLogEncoded: Boolean,
    ): Boolean

    @JvmStatic
    private external fun unpackArgbToRgbNative(argbPixels: IntArray): ByteArray?

    @JvmStatic
    private external fun encodeRgbToBmpBottomUpNative(
        rgbBytes: ByteArray,
        width: Int,
        height: Int,
    ): ByteArray?

    @JvmStatic
    private external fun encodeRgbToYuvPlanesNative(
        rgbBytes: ByteArray,
        srcWidth: Int,
        srcHeight: Int,
        dstWidth: Int,
        dstHeight: Int,
        is10BitLog: Boolean,
        yBuf: ByteBuffer,
        yRowStride: Int,
        yPixelStride: Int,
        uBuf: ByteBuffer,
        uRowStride: Int,
        uPixelStride: Int,
        vBuf: ByteBuffer?,
        vRowStride: Int,
        vPixelStride: Int,
    ): Boolean

    @JvmStatic
    private external fun encodeRgbToYuvByteArrayNative(
        rgbBytes: ByteArray,
        srcWidth: Int,
        srcHeight: Int,
        dstWidth: Int,
        dstHeight: Int,
        expectedBytes: Int,
        is10BitLog: Boolean,
    ): ByteArray?

    @JvmStatic
    private external fun parseRecipeGradeParamsNative(recipeJson: String): FloatArray?

    @JvmStatic
    private external fun buildXmpSidecarXmlNative(
        recipeJson: String,
        logSource: String,
        width: Int,
        height: Int,
        fps: Int,
    ): String?

    @JvmStatic
    private external fun xmpSidecarMatchesRecipeNative(
        xmpXml: String,
        targetRecipeJson: String,
    ): Boolean

    @JvmStatic
    private external fun buildMp4ColrBox10BitNative(logSource: String): ByteArray?

    @JvmStatic
    private external fun parseSyntheticMp4HeaderNative(headerBytes: ByteArray): IntArray?

    @JvmStatic
    private external fun planAndBenchmarkVideoModesNative(
        hardwareFormats: IntArray,
        canExport4k: Boolean,
        canExport1080p: Boolean,
        canExport720p: Boolean,
    ): DoubleArray?

    @JvmStatic
    private external fun fitDimensionsWithinNative(
        srcWidth: Int,
        srcHeight: Int,
        maxWidth: Int,
        maxHeight: Int,
        sensorOrientationDegrees: Int,
    ): IntArray?

    @JvmStatic
    private external fun equivalentFocalFromSensorMmNative(
        focalLengthMm: Double,
        sensorWidthMm: Double,
        sensorHeightMm: Double,
    ): Double

    @JvmStatic
    private external fun resetVideoRecordingScratchNative()

    @JvmStatic
    private external fun encodeScratchToYuvPlanesNative(
        dstWidth: Int,
        dstHeight: Int,
        is10BitLog: Boolean,
        yBuf: ByteBuffer,
        yRowStride: Int,
        yPixelStride: Int,
        uBuf: ByteBuffer,
        uRowStride: Int,
        uPixelStride: Int,
        vBuf: ByteBuffer?,
        vRowStride: Int,
        vPixelStride: Int,
    ): Boolean

    @JvmStatic
    private external fun encodeScratchToYuvByteArrayNative(
        dstWidth: Int,
        dstHeight: Int,
        expectedBytes: Int,
        is10BitLog: Boolean,
    ): ByteArray?

    @JvmStatic
    private external fun encodeScratchPosterBmpNative(): ByteArray?

    @JvmStatic
    private external fun stageYuvForVideoNative(
        yBuffer: ByteBuffer,
        uBuffer: ByteBuffer,
        vBuffer: ByteBuffer,
        yRowStride: Int,
        yPixelStride: Int,
        uRowStride: Int,
        uPixelStride: Int,
        vRowStride: Int,
        vPixelStride: Int,
        srcWidth: Int,
        srcHeight: Int,
        targetWidth: Int,
        targetHeight: Int,
        sensorOrientationDegrees: Int,
        mirrorHorizontal: Boolean,
        cropFactor: Double,
        captureNanos: Long,
    ): Boolean

    @JvmStatic
    private external fun materializeStagedVideoFrameNative(): Long

    @JvmStatic
    private external fun gradeRgbWithRecipeInPlaceNative(
        rgbBytes: ByteArray,
        width: Int,
        height: Int,
        recipeJson: String?,
        stockName: String?,
        frameSeed: Long,
    ): Boolean

    @JvmStatic
    private external fun setVideoRecordingActiveNative(active: Boolean)

    @JvmStatic
    private external fun setStillCaptureActiveNative(active: Boolean)

    @JvmStatic
    private external fun shouldPauseVideoDevelopmentNative(): Boolean

    @JvmStatic
    private external fun waitForVideoDevelopmentSlotNative(timeoutMs: Int): Boolean

    @JvmStatic
    private external fun setVideoDevelopScratchRetentionActiveNative(active: Boolean)

    @JvmStatic
    private external fun setNativeStageLoggingEnabledNative(enabled: Boolean)

    /** Purely parses 8-float recipe grading parameters without mutating thread-local video state. */
    internal fun parseRecipeGradeParamsPure(recipeJson: String): FloatArray? =
        callNativeOrNull { parseRecipeGradeParamsPureNative(recipeJson) }

    /**
     * Locks an Android `RGBA_8888` [android.graphics.Bitmap] via `libjnigraphics.so`, downscales
     * to fit `maxEdge`, optionally rejects black frames (returning empty `ByteArray(0)`), and
     * encodes bottom-up BMP directly in Rust without JVM `IntArray` copies (`null` if unsupported).
     */
    internal fun extractBitmapPosterBmp(
        bitmap: android.graphics.Bitmap,
        maxEdge: Int,
        rejectIfBlack: Boolean = false,
    ): ByteArray? = callNativeOrNull {
        extractBitmapPosterBmpNative(bitmap, maxEdge, rejectIfBlack)
    }

    @JvmStatic
    private external fun parseRecipeGradeParamsPureNative(recipeJson: String): FloatArray?

    @JvmStatic
    private external fun extractBitmapPosterBmpNative(
        bitmap: android.graphics.Bitmap,
        maxEdge: Int,
        rejectIfBlack: Boolean,
    ): ByteArray?

    @JvmStatic
    external fun sampleYPlaneLumaDirectNative(
        buffer: ByteBuffer, byteLimit: Int, width: Int, height: Int, rowStride: Int, pixelStride: Int,
        hasSpot: Boolean, spotLeft: Double, spotTop: Double, spotRight: Double, spotBottom: Double,
    ): Double

    @JvmStatic
    external fun sampleYPlaneLumaBytesNative(
        bytes: ByteArray, offset: Int, limit: Int, width: Int, height: Int, rowStride: Int, pixelStride: Int,
        hasSpot: Boolean, spotLeft: Double, spotTop: Double, spotRight: Double, spotBottom: Double,
    ): Double

    @JvmStatic
    external fun estimateSceneMeteredExposureFromLumaNative(
        appliedExpNs: Long, appliedIso: Int, measuredLumaY: Double, targetLumaY: Double,
        sensorMinExpNs: Long, sensorMaxExpNs: Long, sensorMinIso: Int, sensorMaxIso: Int,
    ): LongArray

    @JvmStatic
    external fun resolveBoundedAutoExposureNative(
        meteredExpNs: Long, meteredIso: Int,
        sensorMinExpNs: Long, sensorMaxExpNs: Long, sensorMinIso: Int, sensorMaxIso: Int,
        minExpNs: Long, maxExpNs: Long, minIso: Int, maxIso: Int, forceResolve: Boolean,
    ): LongArray?

    @JvmStatic
    external fun evaluateClampedAeReleaseNative(
        meteredExpNs: Long, meteredIso: Int,
        sensorMinExpNs: Long, sensorMaxExpNs: Long, sensorMinIso: Int, sensorMaxIso: Int,
        minExpNs: Long, maxExpNs: Long, minIso: Int, maxIso: Int,
    ): Boolean

    @JvmStatic
    external fun resolveAutoExposureLimitExposureNanosNative(
        minExpNs: Long, maxExpNs: Long, slowestShutterS: Double, fastestShutterS: Double,
        enforceReciprocal: Boolean, reciprocalSafetyFactor: Double, effectiveFocalLengthMm: Double,
    ): LongArray

    fun scanQrFromYPlaneDirect(
        yBuffer: ByteBuffer,
        byteLimit: Int,
        width: Int,
        height: Int,
        rowStride: Int,
        pixelStride: Int,
        rotationDegrees: Int,
        cropFactor: Double,
    ): String? {
        if (!isAvailable ||
            !yBuffer.isDirect ||
            byteLimit <= 0 ||
            width <= 0 ||
            height <= 0 ||
            rowStride <= 0 ||
            pixelStride <= 0
        ) {
            return null
        }
        return runCatching {
            scanQrFromYPlaneDirectNative(
                yBuffer = yBuffer,
                byteLimit = byteLimit,
                width = width,
                height = height,
                rowStride = rowStride,
                pixelStride = pixelStride,
                rotationDegrees = rotationDegrees,
                cropFactor = cropFactor,
            )
        }.onFailure { err ->
            Log.d(TAG, "scanQrFromYPlaneDirectNative failed: ${err.message}")
        }.getOrNull()
    }

    @JvmStatic
    external fun scanQrFromYPlaneDirectNative(
        yBuffer: ByteBuffer,
        byteLimit: Int,
        width: Int,
        height: Int,
        rowStride: Int,
        pixelStride: Int,
        rotationDegrees: Int,
        cropFactor: Double,
    ): String?

    @JvmStatic
    external fun effectivePreviewIsoNative(baseIso: Int, postRawSensitivityBoost: Int): Int

    @JvmStatic
    external fun resolveSensorLensGeometryNative(
        rawWidth: Int, rawHeight: Int, isMaxResolution: Boolean,
        pPre: IntArray?, pActive: IntArray?, pPxW: Int, pPxH: Int,
        pIntr: FloatArray?, pDist: FloatArray?, pLegacy: FloatArray?,
        hasLogical: Boolean,
        lPre: IntArray?, lActive: IntArray?, lPxW: Int, lPxH: Int,
        lIntr: FloatArray?, lDist: FloatArray?, lLegacy: FloatArray?,
    ): DoubleArray

    @JvmStatic
    external fun resolveSensorBlackLevelsNative(
        pDyn: FloatArray?, fDyn: FloatArray?, pStat: FloatArray?, lStat: FloatArray?,
    ): FloatArray

    @JvmStatic
    external fun mapHotPixelsToRawBufferNative(
        sensorXy: IntArray?, rawWidth: Int, rawHeight: Int, originX: Int, originY: Int,
    ): IntArray?

    @JvmStatic
    external fun packAnalogBalanceRationalNative(gains: FloatArray?): IntArray?

    @JvmStatic
    external fun validateSrational3x3Native(
        packed: IntArray?, requireNonSingular: Boolean,
    ): IntArray?

    @JvmStatic
    external fun composeCalibrationAndColorMatrixSrationalNative(
        calibration: IntArray?, colorMatrix: IntArray?,
    ): IntArray?

    @JvmStatic
    external fun computePcm16AmplitudeNative(pcm: ByteArray, length: Int): FloatArray

    @JvmStatic
    external fun isRgb8FrameEffectivelyBlackNative(
        rgb: ByteArray?, width: Int, height: Int,
    ): Boolean

    @JvmStatic
    external fun rebaseDisplaySampleTimesUsNative(sampleTimesUs: LongArray): LongArray

    @JvmStatic
    external fun resolveClipTimingNative(
        sampleTimesUs: LongArray, trackFrameRate: Double, captureFrameRate: Double,
        retrieverFrameCount: Int, trackDurationUs: Long, retrieverDurationMs: Int,
        fallbackFps: Int, fallbackDurationMs: Int,
    ): IntArray

    @JvmStatic
    external fun computeVideoStageTransformNative(
        sensorOrientation: Int, isFront: Boolean, deviceOrientation: Int,
    ): IntArray

    @JvmStatic
    external fun computeRelativePreviewRotationDegreesNative(
        sensorOrientation: Int, displayRotation: Int, isFront: Boolean,
    ): Int

    @JvmStatic
    external fun fitEvenEncodeDimensionsNative(
        width: Int, height: Int, maxLongSide: Int, maxShortSide: Int, minDimension: Int,
    ): IntArray

    @JvmStatic
    external fun computeUprightTextureDimensionsNative(
        negativeWidth: Int, negativeHeight: Int, sensorOrientation: Int,
        previewWidth: Int, previewHeight: Int,
    ): IntArray

    @JvmStatic
    external fun selectPreviewYuvSizeNative(
        flatWh: IntArray, targetWidth: Int, targetHeight: Int,
        negativeWidth: Int, negativeHeight: Int, aspectTolerance: Double,
    ): IntArray?

    @JvmStatic
    external fun mergeRecipeJsonWithOverridesNative(
        baseJson: String, overrideJson: String?, fallbackStock: String?,
    ): String

    @JvmStatic
    external fun parseVideoTrimRangeUsNative(recipeJson: String): LongArray

    @JvmStatic
    external fun timeStretchPcm16Native(
        pcmSamples: ShortArray,
        sampleRateHz: Int,
        channels: Int,
        speed: Double,
    ): ShortArray?

    @JvmStatic
    external fun createAudioStretchSessionNative(
        sampleRateHz: Int,
        channels: Int,
        speed: Double,
    ): Long

    @JvmStatic
    external fun pushAudioStretchSessionPcm16Native(
        handle: Long,
        pcmSamples: ShortArray,
    ): ShortArray?

    @JvmStatic
    external fun flushAudioStretchSessionPcm16Native(handle: Long): ShortArray?

    @JvmStatic
    external fun destroyAudioStretchSessionNative(handle: Long)

    @JvmStatic
    private external fun writeSensorRawDngV3Native(
        rawPlaneBuffer: ByteBuffer,
        width: Int, height: Int, rowStride: Int, imageFormat: Int,
        outputPath: String, make: String, model: String, uniqueCameraModel: String,
        capturedAtEpochMs: Long, orientationExif: Int, cfaArrangement: Int,
        blackLevels: FloatArray, blackLevelsAreRggb: Boolean, cameraWhiteLevel: Int,
        cm1Srational: IntArray?, cm2Srational: IntArray?,
        calibMat1Srational: IntArray?, calibMat2Srational: IntArray?,
        analogBalanceRational: IntArray?, defaultCropXywh: IntArray?,
        fm1Srational: IntArray?, fm2Srational: IntArray?, asShotNeutralRational: IntArray?,
        calibIllum1: Int, calibIllum2: Int,
        lsmCols: Int, lsmRows: Int, lsmRggbGains: FloatArray?,
        compressionMode: Int, utcOffsetMinutes: Int,
        exposureTimeNs: Long, sensitivityIso: Int, postRawSensitivityBoost: Int,
        fNumber: Float, focalLengthMm: Float, sensorDiagonalMm: Float,
        noiseProfilePairs: DoubleArray?, lensDistortion: FloatArray?,
        lensIntrinsics: FloatArray?, hotPixelXyPairs: IntArray?,
    ): Boolean
}
