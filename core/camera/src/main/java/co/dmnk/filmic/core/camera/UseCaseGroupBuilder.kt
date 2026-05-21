/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
package co.dmnk.filmic.core.camera

import android.graphics.Rect
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.util.Range
import android.util.Rational
import android.util.Size
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.Camera2Interop
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.CameraEffect
import androidx.camera.core.CameraInfo
import androidx.camera.core.ImageCapture
import androidx.camera.core.Preview
import androidx.camera.core.UseCaseGroup
import androidx.camera.core.ViewPort
import androidx.camera.core.resolutionselector.AspectRatioStrategy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.video.FallbackStrategy
import androidx.camera.video.QualitySelector
import androidx.camera.video.Recorder
import androidx.camera.video.VideoCapture
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LowLightBoostState
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.TARGET_FPS_AUTO
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.model.VideoQuality.FHD
import co.dmnk.filmic.model.VideoQuality.HD
import co.dmnk.filmic.model.VideoQuality.SD
import co.dmnk.filmic.model.VideoQuality.UHD
import kotlin.math.abs
import kotlinx.atomicfu.atomic
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update

private const val TAG = "UseCaseGroupBuilder"

private val QUALITY_RANGE_MAP = mapOf(
    UHD to Range.create(2160, 4319),
    FHD to Range.create(1080, 1439),
    HD to Range.create(720, 1079),
    SD to Range.create(241, 719)
)

internal fun applyDeviceRotation(deviceRotation: DeviceRotation, useCaseGroup: UseCaseGroup) {
    val targetRotation = deviceRotation.toUiSurfaceRotation()
    useCaseGroup.useCases.forEach {
        when (it) {
            is Preview -> {
                // Preview's target rotation should not be updated with device rotation.
            }
            is ImageCapture -> {
                it.targetRotation = targetRotation
            }
            is VideoCapture<*> -> {
                it.targetRotation = targetRotation
            }
        }
    }
}

@androidx.annotation.OptIn(androidx.camera.camera2.interop.ExperimentalCamera2Interop::class)
internal fun createUseCaseGroup(
    ctx: CameraSessionContext,
    cameraInfo: CameraInfo,
    initialTransientSettings: TransientSessionSettings,
    stabilizationMode: StabilizationMode,
    aspectRatio: AspectRatio,
    videoCaptureUseCase: VideoCapture<Recorder>?,
    dynamicRange: DynamicRange,
    imageFormat: ImageOutputFormat,
    captureMode: CaptureMode,
    effect: CameraEffect? = null,
    captureResults: MutableStateFlow<TotalCaptureResult?>? = null
): UseCaseGroup {
    val shouldDisablePreviewStabilization =
        videoCaptureUseCase != null && captureMode != CaptureMode.VIDEO_ONLY

    val previewUseCase =
        createPreviewUseCase(
            ctx,
            cameraInfo,
            aspectRatio,
            stabilizationMode,
            captureResults,
            shouldDisablePreviewStabilization
        )

    val imageCaptureUseCase = if (captureMode != CaptureMode.VIDEO_ONLY) {
        createImageUseCase(cameraInfo, aspectRatio, dynamicRange, imageFormat)
    } else {
        null
    }

    imageCaptureUseCase?.let {
        setFlashModeInternal(
            ctx,
            imageCapture = imageCaptureUseCase,
            flashMode = initialTransientSettings.flashMode,
            isFrontFacing = cameraInfo.lensFacing ==
                androidx.camera.core.CameraSelector.LENS_FACING_FRONT
        )
    }

    val faceDetector = try {
        com.google.mlkit.vision.face.FaceDetection.getClient(
            com.google.mlkit.vision.face.FaceDetectorOptions.Builder()
                .setPerformanceMode(
                    com.google.mlkit.vision.face.FaceDetectorOptions.PERFORMANCE_MODE_FAST
                )
                .build()
        )
    } catch (e: Exception) {
        null
    }

    val analyzer = androidx.camera.core.ImageAnalysis.Analyzer { imageProxy ->
        if (faceDetector != null) {
            @androidx.annotation.OptIn(androidx.camera.core.ExperimentalGetImage::class)
            val mediaImage = imageProxy.image
            if (mediaImage != null) {
                try {
                    val inputImage = com.google.mlkit.vision.common.InputImage.fromMediaImage(
                        mediaImage,
                        imageProxy.imageInfo.rotationDegrees
                    )
                    faceDetector.process(inputImage)
                        .addOnSuccessListener { faces ->
                            ctx.currentCameraState.update { old ->
                                if (old.debugInfo.activeFacesCount != faces.size) {
                                    old.copy(
                                        debugInfo = old.debugInfo.copy(
                                            activeFacesCount = faces.size
                                        )
                                    )
                                } else {
                                    old
                                }
                            }
                        }
                } catch (e: Exception) {
                    Log.e(TAG, "MLKit face detection error", e)
                }
            }
        }
        val buffer = imageProxy.planes[0].buffer
        val data = ByteArray(buffer.remaining())
        buffer.get(data)

        val histogram = FloatArray(256)
        var max = 0f
        for (i in data.indices step 4) { // Sample every 4th pixel for perf
            val luma = data[i].toInt() and 0xFF
            histogram[luma]++
            if (histogram[luma] > max) max = histogram[luma]
        }

        if (max > 0) {
            for (i in 0..255) {
                histogram[i] /= max // normalize
            }
        }

        ctx.histogramData.value = histogram
        imageProxy.close()
    }
    val resolutionSelector = androidx.camera.core.resolutionselector.ResolutionSelector.Builder()
        .setResolutionStrategy(
            androidx.camera.core.resolutionselector.ResolutionStrategy(
                android.util.Size(640, 480),
                androidx.camera.core.resolutionselector.ResolutionStrategy
                    .FALLBACK_RULE_CLOSEST_HIGHER
            )
        )
        .build()

    val imageAnalysisUseCase = androidx.camera.core.ImageAnalysis.Builder()
        .setBackpressureStrategy(androidx.camera.core.ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
        .setResolutionSelector(resolutionSelector)
        .build().apply {
            setAnalyzer(ctx.backgroundDispatcher.asExecutor(), analyzer)
        }

    return UseCaseGroup.Builder().apply {
        Log.d(
            TAG,
            "Setting initial device rotation to ${initialTransientSettings.deviceRotation}"
        )
        setViewPort(
            ViewPort.Builder(
                Rational(aspectRatio.numerator, aspectRatio.denominator),
                previewUseCase.targetRotation
            ).build()
        )
        addUseCase(previewUseCase)

        imageCaptureUseCase?.let { addUseCase(imageCaptureUseCase) }
        videoCaptureUseCase?.let { addUseCase(videoCaptureUseCase) }
        if (effect == null || Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            addUseCase(imageAnalysisUseCase)
        }

        val hasRawCapability = try {
            val camera2Info = androidx.camera.camera2.interop.Camera2CameraInfo.from(cameraInfo)
            val caps = camera2Info.getCameraCharacteristic(
                android.hardware.camera2.CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES
            )
            caps?.contains(
                android.hardware.camera2.CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW
            ) == true
        } catch (e: Exception) {
            false
        }

        if (hasRawCapability) {
            Log.d(TAG, "Adding bespoke RAW Preview UseCase")
            val camera2Info = androidx.camera.camera2.interop.Camera2CameraInfo.from(cameraInfo)
            val rawSize = try {
                val map = camera2Info.getCameraCharacteristic(
                    android.hardware.camera2.CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP
                )
                map?.getOutputSizes(
                    android.graphics.ImageFormat.RAW_SENSOR
                )?.maxByOrNull { it.width * it.height }
            } catch (e: Exception) {
                null
            } ?: android.util.Size(4000, 3000)

            val rawImageReader = android.media.ImageReader.newInstance(
                rawSize.width,
                rawSize.height,
                android.graphics.ImageFormat.RAW_SENSOR,
                10
            )
            rawImageReader.setOnImageAvailableListener({ reader ->
                try {
                    val image = reader.acquireLatestImage()
                    if (image != null) {
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                            val hwBuffer = image.hardwareBuffer
                            if (hwBuffer != null) {
                                co.dmnk.filmic.core.camera.FilmicEngine.dispatchRawFrame(hwBuffer)
                                hwBuffer.close()
                            }
                        }
                        image.close()
                    }
                } catch (e: Exception) {
                    Log.e(TAG, "Failed reading raw frame", e)
                }
            }, null)

            val rawPreview = Preview.Builder()
                .setTargetName("RawPreview")
                .apply {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                        androidx.camera.camera2.interop.Camera2Interop.Extender(
                            this
                        ).setPhysicalCameraId(
                            camera2Info.cameraId
                        )
                    }
                }
                .build()
            rawPreview.setSurfaceProvider { request ->
                request.provideSurface(
                    rawImageReader.surface,
                    ctx.backgroundDispatcher.asExecutor()
                ) {
                    rawImageReader.close()
                }
            }
            addUseCase(rawPreview)
        }

        effect?.let { addEffect(it) }
    }.build()
}

fun getVideoQualityFromResolution(resolution: Size?): VideoQuality = resolution?.let { res ->
    QUALITY_RANGE_MAP.firstNotNullOfOrNull {
        if (it.value.contains(res.height)) it.key else null
    }
} ?: VideoQuality.UNSPECIFIED

fun getWidthFromCropRect(cropRect: Rect?): Int {
    if (cropRect == null) {
        return 0
    }
    return abs(cropRect.top - cropRect.bottom)
}

fun getHeightFromCropRect(cropRect: Rect?): Int {
    if (cropRect == null) {
        return 0
    }
    return abs(cropRect.left - cropRect.right)
}

internal fun createImageUseCase(
    cameraInfo: CameraInfo,
    aspectRatio: AspectRatio,
    dynamicRange: DynamicRange,
    imageFormat: ImageOutputFormat
): ImageCapture {
    val builder = ImageCapture.Builder()
    builder.setCaptureMode(ImageCapture.CAPTURE_MODE_MAXIMIZE_QUALITY)
    builder.setResolutionSelector(
        getResolutionSelector(cameraInfo.sensorLandscapeRatio, aspectRatio)
    )
    // Removed JPEG hack: let the framework use whatever configuration is provided via builder bounds
    return builder.build()
}

internal fun createVideoUseCase(
    cameraInfo: CameraInfo,
    aspectRatio: AspectRatio,
    targetFrameRate: Int,
    stabilizationMode: StabilizationMode,
    dynamicRange: DynamicRange,
    videoQuality: VideoQuality,
    backgroundDispatcher: CoroutineDispatcher
): VideoCapture<Recorder> {
    val sensorLandscapeRatio = cameraInfo.sensorLandscapeRatio
    val recorder = Recorder.Builder()
        .setAspectRatio(
            getAspectRatioForUseCase(sensorLandscapeRatio, aspectRatio)
        )
        .setExecutor(backgroundDispatcher.asExecutor())
        .apply {
            videoQuality.toQuality()?.let { quality ->
                setQualitySelector(
                    QualitySelector.from(
                        quality,
                        FallbackStrategy.lowerQualityOrHigherThan(quality)
                    )
                )
            }
        }.build()

    return VideoCapture.Builder(recorder).apply {
        if (stabilizationMode == StabilizationMode.HIGH_QUALITY) {
            setVideoStabilizationEnabled(true)
        }
        if (targetFrameRate != TARGET_FPS_AUTO) {
            setTargetFrameRate(Range(targetFrameRate, targetFrameRate))
        }

        setDynamicRange(dynamicRange.toCXDynamicRange())
    }.build()
}

private fun getAspectRatioForUseCase(sensorLandscapeRatio: Float, aspectRatio: AspectRatio): Int =
    when (aspectRatio) {
        AspectRatio.THREE_FOUR -> androidx.camera.core.AspectRatio.RATIO_4_3
        AspectRatio.NINE_SIXTEEN -> androidx.camera.core.AspectRatio.RATIO_16_9
        else -> {
            if (
                abs(sensorLandscapeRatio - AspectRatio.NINE_SIXTEEN.toLandscapeFloat()) <
                abs(sensorLandscapeRatio - AspectRatio.THREE_FOUR.toLandscapeFloat())
            ) {
                androidx.camera.core.AspectRatio.RATIO_16_9
            } else {
                androidx.camera.core.AspectRatio.RATIO_4_3
            }
        }
    }

private fun createPreviewUseCase(
    ctx: CameraSessionContext,
    cameraInfo: CameraInfo,
    aspectRatio: AspectRatio,
    stabilizationMode: StabilizationMode,
    captureResults: MutableStateFlow<TotalCaptureResult?>? = null,
    shouldDisableStabilization: Boolean = false
): Preview = Preview.Builder().apply {
    updateCameraStateWithCaptureResults(
        ctx,
        targetCameraInfo = cameraInfo,
        captureResults = captureResults
    )

    when (stabilizationMode) {
        StabilizationMode.ON -> setPreviewStabilizationEnabled(!shouldDisableStabilization)
        StabilizationMode.OPTICAL -> setOpticalStabilizationModeEnabled(true)
        StabilizationMode.OFF -> {
            setOpticalStabilizationModeEnabled(false)
            setPreviewStabilizationEnabled(false)
        }
        StabilizationMode.HIGH_QUALITY -> {} // No-op. Handled by VideoCapture use case.
        else -> throw UnsupportedOperationException(
            "Unexpected stabilization mode: $stabilizationMode. Stabilization mode should always " +
                "an explicit mode, such as ON, OPTICAL, OFF or HIGH_QUALITY"
        )
    }

    setResolutionSelector(
        getResolutionSelector(cameraInfo.sensorLandscapeRatio, aspectRatio)
    )
}.build()
    .apply {
        setSurfaceProvider { surfaceRequest ->
            ctx.surfaceRequests.update { surfaceRequest }
        }
    }

@androidx.annotation.OptIn(androidx.camera.camera2.interop.ExperimentalCamera2Interop::class)
private fun Preview.Builder.setOpticalStabilizationModeEnabled(enabled: Boolean): Preview.Builder {
    Camera2Interop.Extender(this)
        .setCaptureRequestOption(
            CaptureRequest.LENS_OPTICAL_STABILIZATION_MODE,
            if (enabled) {
                CaptureRequest.LENS_OPTICAL_STABILIZATION_MODE_ON
            } else {
                CaptureRequest.LENS_OPTICAL_STABILIZATION_MODE_OFF
            }
        )
    return this
}

private fun getResolutionSelector(
    sensorLandscapeRatio: Float,
    aspectRatio: AspectRatio
): ResolutionSelector {
    val aspectRatioStrategy = when (aspectRatio) {
        AspectRatio.THREE_FOUR -> AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY
        AspectRatio.NINE_SIXTEEN -> AspectRatioStrategy.RATIO_16_9_FALLBACK_AUTO_STRATEGY
        else -> {
            if (
                abs(sensorLandscapeRatio - AspectRatio.NINE_SIXTEEN.toLandscapeFloat()) <
                abs(sensorLandscapeRatio - AspectRatio.THREE_FOUR.toLandscapeFloat())
            ) {
                AspectRatioStrategy.RATIO_16_9_FALLBACK_AUTO_STRATEGY
            } else {
                AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY
            }
        }
    }
    return ResolutionSelector.Builder().setAspectRatioStrategy(aspectRatioStrategy).build()
}

internal fun setFlashModeInternal(
    ctx: CameraSessionContext,
    imageCapture: ImageCapture,
    flashMode: FlashMode,
    isFrontFacing: Boolean
) {
    val isScreenFlashRequired =
        isFrontFacing && (flashMode == FlashMode.ON || flashMode == FlashMode.AUTO)

    if (isScreenFlashRequired) {
        imageCapture.screenFlash = object : ImageCapture.ScreenFlash {
            override fun apply(
                expirationTimeMillis: Long,
                listener: ImageCapture.ScreenFlashListener
            ) {
                Log.d(TAG, "ImageCapture.ScreenFlash: apply")
                ctx.screenFlashEvents.trySend(
                    CameraSystem.ScreenFlashEvent(CameraSystem.ScreenFlashEvent.Type.APPLY_UI) {
                        listener.onCompleted()
                    }
                )
            }

            override fun clear() {
                Log.d(TAG, "ImageCapture.ScreenFlash: clear")
                ctx.screenFlashEvents.trySend(
                    CameraSystem.ScreenFlashEvent(CameraSystem.ScreenFlashEvent.Type.CLEAR_UI) {}
                )
            }
        }
    }

    imageCapture.flashMode = when (flashMode) {
        FlashMode.OFF -> ImageCapture.FLASH_MODE_OFF
        FlashMode.ON -> if (isScreenFlashRequired) {
            ImageCapture.FLASH_MODE_SCREEN
        } else {
            ImageCapture.FLASH_MODE_ON
        }
        FlashMode.AUTO -> if (isScreenFlashRequired) {
            ImageCapture.FLASH_MODE_SCREEN
        } else {
            ImageCapture.FLASH_MODE_AUTO
        }
        FlashMode.LOW_LIGHT_BOOST -> ImageCapture.FLASH_MODE_OFF
    }
    Log.d(TAG, "Set flash mode to: ${imageCapture.flashMode}")
}

@androidx.annotation.OptIn(androidx.camera.camera2.interop.ExperimentalCamera2Interop::class)
private fun Preview.Builder.updateCameraStateWithCaptureResults(
    ctx: CameraSessionContext,
    targetCameraInfo: CameraInfo,
    captureResults: MutableStateFlow<TotalCaptureResult?>? = null
): Preview.Builder {
    val isFirstFrameTimestampUpdated = atomic(false)
    val targetCameraLogicalId = Camera2CameraInfo.from(targetCameraInfo).cameraId
    Camera2Interop.Extender(this).setSessionCaptureCallback(
        object : CameraCaptureSession.CaptureCallback() {
            override fun onCaptureCompleted(
                session: CameraCaptureSession,
                request: CaptureRequest,
                result: TotalCaptureResult
            ) {
                super.onCaptureCompleted(session, request, result)

                captureResults?.update { result }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM &&
                    result.get(CaptureResult.CONTROL_AE_MODE) ==
                    CameraMetadata.CONTROL_AE_MODE_ON_LOW_LIGHT_BOOST_BRIGHTNESS_PRIORITY
                ) {
                    val nativeBoostState = result.get(CaptureResult.CONTROL_LOW_LIGHT_BOOST_STATE)
                    val boostStrength = when (nativeBoostState) {
                        CameraMetadata.CONTROL_LOW_LIGHT_BOOST_STATE_ACTIVE ->
                            LowLightBoostState.Active(LowLightBoostState.MAXIMUM_STRENGTH)

                        else -> LowLightBoostState.Inactive
                    }
                    ctx.currentCameraState.update { old ->
                        if (old.lowLightBoostState != boostStrength) {
                            old.copy(lowLightBoostState = boostStrength)
                        } else {
                            old
                        }
                    }
                }
                val logicalCameraId = session.device.id

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
                    logicalCameraId == targetCameraLogicalId
                ) {
                    val newZoomRatio = result.get(CaptureResult.CONTROL_ZOOM_RATIO)
                    ctx.currentCameraState.update { old ->
                        if (newZoomRatio != null &&
                            old.zoomRatios[targetCameraInfo.appLensFacing] != newZoomRatio
                        ) {
                            old.copy(
                                zoomRatios = old.zoomRatios
                                    .toMutableMap()
                                    .apply {
                                        put(targetCameraInfo.appLensFacing, newZoomRatio)
                                    }.toMap()
                            )
                        } else {
                            old
                        }
                    }
                }

                val focusDistance = result.get(CaptureResult.LENS_FOCUS_DISTANCE)
                if (focusDistance != null) {
                    ctx.currentCameraState.update { old ->
                        if (old.currentFocusDistance != focusDistance) {
                            old.copy(currentFocusDistance = focusDistance)
                        } else {
                            old
                        }
                    }
                }

                if (logicalCameraId != targetCameraLogicalId) return
                try {
                    val physicalCameraId = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        result.get(CaptureResult.LOGICAL_MULTI_CAMERA_ACTIVE_PHYSICAL_ID)
                    } else {
                        null
                    }
                    ctx.currentCameraState.update { old ->
                        if (old.debugInfo.logicalCameraId != logicalCameraId ||
                            old.debugInfo.physicalCameraId != physicalCameraId
                        ) {
                            old.copy(
                                debugInfo = old.debugInfo.copy(
                                    logicalCameraId = logicalCameraId,
                                    physicalCameraId = physicalCameraId,
                                    depthMapAvailable = true,
                                    dualDisparityAvailable = physicalCameraId != null
                                )
                            )
                        } else {
                            old
                        }
                    }
                    if (!isFirstFrameTimestampUpdated.value) {
                        ctx.currentCameraState.update { old ->
                            old.copy(
                                sessionFirstFrameTimestamp = SystemClock.elapsedRealtimeNanos()
                            )
                        }
                        isFirstFrameTimestampUpdated.value = true
                    }
                    publishStabilizationMode(ctx, result)
                } catch (e: Exception) {
                    Log.e(TAG, "Error processing capture result", e)
                }
            }
        }
    )
    return this
}

private fun publishStabilizationMode(ctx: CameraSessionContext, result: TotalCaptureResult) {
    val nativeVideoStabilizationMode = result.get(CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE)
    val stabilizationMode = when (nativeVideoStabilizationMode) {
        CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE_PREVIEW_STABILIZATION ->
            StabilizationMode.ON

        CaptureResult.CONTROL_VIDEO_STABILIZATION_MODE_ON -> StabilizationMode.HIGH_QUALITY
        else -> {
            result.get(CaptureResult.LENS_OPTICAL_STABILIZATION_MODE)?.let {
                if (it == CaptureResult.LENS_OPTICAL_STABILIZATION_MODE_ON) {
                    StabilizationMode.OPTICAL
                } else {
                    StabilizationMode.OFF
                }
            } ?: StabilizationMode.OFF
        }
    }

    ctx.currentCameraState.update { old ->
        if (old.stabilizationMode != stabilizationMode) {
            old.copy(stabilizationMode = stabilizationMode)
        } else {
            old
        }
    }
}
