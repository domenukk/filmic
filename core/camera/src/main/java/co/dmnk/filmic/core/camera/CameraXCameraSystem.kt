/*
 * Copyright (C) 2023 The Android Open Source Project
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

import android.app.Application
import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.PowerManager
import android.provider.MediaStore
import android.util.Log
import android.util.Range
import androidx.annotation.OptIn
import androidx.camera.camera2.Camera2Config
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.CameraInfo
import androidx.camera.core.CameraXConfig
import androidx.camera.core.DynamicRange as CXDynamicRange
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCapture.OutputFileOptions
import androidx.camera.core.ImageProxy
import androidx.camera.core.SurfaceRequest
import androidx.camera.lifecycle.ExperimentalCameraProviderConfiguration
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.video.Recorder
import androidx.core.net.toFile
import co.dmnk.filmic.core.camera.CameraCoreUtil.getAllCamerasPropertiesJSONArray
import co.dmnk.filmic.core.camera.CameraCoreUtil.writeFileExternalStorage
import co.dmnk.filmic.core.camera.lowlight.LowLightBoostAvailabilityChecker
import co.dmnk.filmic.core.camera.lowlight.LowLightBoostEffectProvider
import co.dmnk.filmic.core.camera.lowlight.LowLightBoostFeatureKey
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessor
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessorFeatureKey
import co.dmnk.filmic.core.camera.service.RawFrame
import co.dmnk.filmic.core.camera.service.RawProcessingService
import co.dmnk.filmic.core.common.DefaultDispatcher
import co.dmnk.filmic.core.common.DefaultFilePathGenerator
import co.dmnk.filmic.core.common.FilePathGenerator
import co.dmnk.filmic.core.common.IODispatcher
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraZoomRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.DeviceRotation
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.Illuminant
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LensToZoom
import co.dmnk.filmic.model.LowLightBoostAvailability
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.LowLightBoostState
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TARGET_FPS_15
import co.dmnk.filmic.model.TARGET_FPS_30
import co.dmnk.filmic.model.TARGET_FPS_60
import co.dmnk.filmic.model.TARGET_FPS_AUTO
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.model.UNLIMITED_VIDEO_DURATION
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.model.ZoomStrategy
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.settings.model.forCurrentLens
import java.io.File
import java.io.FileNotFoundException
import javax.inject.Provider
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.filmic_engine.FilmRecipe

private const val TAG = "CameraXCameraSystem"

/**
 * CameraX based implementation for [CameraSystem]
 */
class CameraXCameraSystem(
    private val application: Application,
    @param:DefaultDispatcher private val defaultDispatcher: CoroutineDispatcher,
    @param:IODispatcher private val iODispatcher: CoroutineDispatcher,
    @DefaultFilePathGenerator private val filePathGenerator: FilePathGenerator,
    availabilityCheckers:
    Map<LowLightBoostFeatureKey, @JvmSuppressWildcards Provider<LowLightBoostAvailabilityChecker>>,
    effectProviders:
    Map<LowLightBoostFeatureKey, @JvmSuppressWildcards Provider<LowLightBoostEffectProvider>>,
    val imagePostProcessors:
    Map<ImagePostProcessorFeatureKey, @JvmSuppressWildcards Provider<ImagePostProcessor>>
) : CameraSystem {
    private lateinit var cameraProvider: ProcessCameraProvider

    private var imageCaptureUseCase: ImageCapture? = null

    private lateinit var systemConstraints: CameraSystemConstraints

    private val screenFlashEvents: Channel<CameraSystem.ScreenFlashEvent> =
        Channel(capacity = Channel.UNLIMITED)
    private val focusMeteringEvents =
        Channel<CameraEvent.FocusMeteringEvent>(capacity = Channel.CONFLATED)
    private val videoCaptureControlEvents =
        Channel<VideoCaptureControlEvent>(capacity = Channel.UNLIMITED)
    private val imageCaptureEvents = Channel<ImageCaptureControlEvent>(capacity = Channel.UNLIMITED)

    private val currentSettings = MutableStateFlow<CameraAppSettings?>(null)
    private val currentFilmRecipe = MutableStateFlow(RecipeLibrary.STANDARD)

    // Could be improved by setting initial value only when camera is initialized
    private var currentCameraState = MutableStateFlow(CameraState())
    override fun getCurrentCameraState(): StateFlow<CameraState> = currentCameraState.asStateFlow()

    private val _systemConstraints = MutableStateFlow<CameraSystemConstraints?>(null)
    override fun getSystemConstraints(): StateFlow<CameraSystemConstraints?> =
        _systemConstraints.asStateFlow()

    private val _surfaceRequest = MutableStateFlow<SurfaceRequest?>(null)

    override fun getSurfaceRequest(): StateFlow<SurfaceRequest?> = _surfaceRequest.asStateFlow()

    private val _histogramData = MutableStateFlow<FloatArray?>(null)
    override fun getHistogramData(): StateFlow<FloatArray?> = _histogramData.asStateFlow()

    private val lowLightBoostAvailabilityChecker: LowLightBoostAvailabilityChecker?
    private val lowLightBoostEffectProvider: LowLightBoostEffectProvider?

    init {
        val entry = availabilityCheckers.entries.firstOrNull()
        if (entry == null) {
            Log.d(TAG, "No LowLightBoost implementation found.")
            lowLightBoostAvailabilityChecker = null
            lowLightBoostEffectProvider = null
        } else {
            Log.d(TAG, "Using LowLightBoost implementation with key: ${entry.key}")
            lowLightBoostAvailabilityChecker = entry.value.get()
            val effectProviderForKey = requireNotNull(effectProviders[entry.key]) {
                "LowLightBoostEffectProvider missing for feature key ${entry.key}"
            }
            lowLightBoostEffectProvider = effectProviderForKey.get()
        }
    }

    override suspend fun initialize(
        cameraAppSettings: CameraAppSettings,
        cameraPropertiesJSONCallback: (result: String) -> Unit
    ) {
        val debugSettings = cameraAppSettings.debugSettings
        cameraProvider = configureAndGetCameraProvider(
            context = application,
            singleLensMode = debugSettings.singleLensMode
        )

        // updates values for available cameras
        val availableCameraLenses =
            listOf(
                LensFacing.FRONT,
                LensFacing.BACK
            ).filter {
                cameraProvider.hasCamera(it.toCameraSelector())
            }

        // verify the initial camera exists
        val settingsWithVerifiedLens =
            if (cameraAppSettings.cameraLensFacing !in availableCameraLenses &&
                availableCameraLenses.isNotEmpty()
            ) {
                cameraAppSettings.copy(cameraLensFacing = availableCameraLenses.first())
            } else {
                cameraAppSettings
            }

        // Build and update the system constraints
        systemConstraints = CameraSystemConstraints(
            availableLenses = availableCameraLenses,
            concurrentCamerasSupported = cameraProvider.availableConcurrentCameraInfos.any {
                it.map { cameraInfo -> cameraInfo.appLensFacing }
                    .toSet() == setOf(LensFacing.FRONT, LensFacing.BACK)
            },
            perLensConstraints = buildPerLensConstraints(
                availableCameraLenses,
                settingsWithVerifiedLens,
                debugSettings
            )
        )

        _systemConstraints.value = systemConstraints

        currentSettings.value =
            settingsWithVerifiedLens
                .tryApplyDynamicRangeConstraints()
                .tryApplyAspectRatioForExternalCapture(settingsWithVerifiedLens.captureMode)
                .tryApplyImageFormatConstraints()
                .tryApplyFrameRateConstraints()
                .tryApplyStabilizationConstraints()
                .tryApplyConcurrentCameraModeConstraints()
                .tryApplyFlashModeConstraints()
                .tryApplyCaptureModeConstraints()
                .tryApplyVideoQualityConstraints()
                .tryApplyTestPatternConstraints()
        if (debugSettings.isDebugModeEnabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            withContext(iODispatcher) {
                val cameraPropertiesJSON =
                    getAllCamerasPropertiesJSONArray(cameraProvider.availableCameraInfos).toString()
                val fileDir = File(application.getExternalFilesDir(null), "Debug")
                fileDir.mkdirs()
                val file = File(
                    fileDir,
                    "JCACameraProperties.json"
                )
                writeFileExternalStorage(file, cameraPropertiesJSON)
                cameraPropertiesJSONCallback.invoke(cameraPropertiesJSON)
                Log.d(
                    TAG,
                    "JCACameraProperties written to ${file.path}. \n" +
                        cameraPropertiesJSON
                )
            }
        }
    }

    private suspend fun buildPerLensConstraints(
        availableCameraLenses: List<LensFacing>,
        settingsWithVerifiedLens: CameraAppSettings,
        debugSettings: DebugSettings
    ): Map<LensFacing, CameraConstraints> = buildMap {
        val availableCameraInfos = cameraProvider.availableCameraInfos
        for (lensFacing in availableCameraLenses) {
            val selector = lensFacing.toCameraSelector()
            selector.filter(availableCameraInfos).firstOrNull()?.let { camInfo ->
                val videoCapabilities = Recorder.getVideoCapabilities(camInfo)
                val supportedDynamicRanges =
                    videoCapabilities.supportedDynamicRanges
                        .mapNotNull(CXDynamicRange::toSupportedAppDynamicRange)
                        .toSet()
                val supportedVideoQualitiesMap =
                    buildMap {
                        for (dynamicRange in supportedDynamicRanges) {
                            val supportedVideoQualities =
                                videoCapabilities.getSupportedQualities(
                                    dynamicRange.toCXDynamicRange()
                                ).map { it.toVideoQuality() }
                            put(dynamicRange, supportedVideoQualities)
                        }
                    }
                val zoomState = camInfo.zoomState.value
                val supportedZoomRange: Range<Float>? =
                    zoomState?.let { Range(it.minZoomRatio, it.maxZoomRatio) }

                val supportedStabilizationModes = buildSet {
                    if (camInfo.isPreviewStabilizationSupported) {
                        add(StabilizationMode.ON)
                        add(StabilizationMode.AUTO)
                    }

                    if (camInfo.isVideoStabilizationSupported) {
                        add(StabilizationMode.HIGH_QUALITY)
                    }

                    if (camInfo.isOpticalStabilizationSupported) {
                        add(StabilizationMode.OPTICAL)
                        add(StabilizationMode.AUTO)
                    }

                    add(StabilizationMode.OFF)
                }

                val unsupportedStabilizationFpsMap = buildMap {
                    for (stabilizationMode in supportedStabilizationModes) {
                        when (stabilizationMode) {
                            StabilizationMode.ON -> setOf(TARGET_FPS_15, TARGET_FPS_60)
                            StabilizationMode.HIGH_QUALITY -> setOf(TARGET_FPS_60)
                            StabilizationMode.OPTICAL -> emptySet()
                            else -> null
                        }?.let { put(stabilizationMode, it) }
                    }
                }

                val supportedFixedFrameRates =
                    camInfo.filterSupportedFixedFrameRates(FIXED_FRAME_RATES)
                val supportedImageFormats = camInfo.supportedImageFormats
                val supportedIlluminants = generateSupportedIlluminants(
                    camInfo,
                    lensFacing,
                    settingsWithVerifiedLens
                )
                val supportedFlashModes = generateSupportedFlashModes(supportedIlluminants)

                val supportedTestPatterns = if (debugSettings.isDebugModeEnabled) {
                    camInfo.availableTestPatterns
                } else {
                    setOf(TestPattern.Off)
                }

                put(
                    lensFacing,
                    CameraConstraints(
                        supportedStabilizationModes = supportedStabilizationModes,
                        supportedFixedFrameRates = supportedFixedFrameRates,
                        supportedDynamicRanges = supportedDynamicRanges,
                        supportedImageFormatsMap = mapOf(
                            // Only JPEG is supported in single-stream mode, since
                            // single-stream mode uses CameraEffect, which does not support
                            // Ultra HDR now.
                            Pair(StreamConfig.SINGLE_STREAM, setOf(ImageOutputFormat.JPEG)),
                            Pair(StreamConfig.MULTI_STREAM, supportedImageFormats)
                        ),
                        supportedVideoQualitiesMap = supportedVideoQualitiesMap,
                        supportedIlluminants = supportedIlluminants,
                        supportedFlashModes = supportedFlashModes,
                        supportedZoomRange = supportedZoomRange,
                        unsupportedStabilizationFpsMap = unsupportedStabilizationFpsMap,
                        supportedTestPatterns = supportedTestPatterns
                    )
                )
            }
        }
    }

    private fun resolveSessionSettings(
        currentCameraSettings: CameraAppSettings
    ): PerpetualSessionSettings = when (currentCameraSettings.concurrentCameraMode) {
        ConcurrentCameraMode.OFF -> {
            val cameraConstraints = systemConstraints.forCurrentLens(currentCameraSettings)
                ?: co.dmnk.filmic.settings.model.TYPICAL_SYSTEM_CONSTRAINTS.perLensConstraints
                    .getValue(currentCameraSettings.cameraLensFacing)

            val resolvedStabilizationMode = resolveStabilizationMode(
                requestedStabilizationMode = currentCameraSettings.stabilizationMode,
                targetFrameRate = currentCameraSettings.targetFrameRate,
                cameraConstraints = cameraConstraints,
                concurrentCameraMode = currentCameraSettings.concurrentCameraMode
            )

            PerpetualSessionSettings.SingleCamera(
                aspectRatio = currentCameraSettings.aspectRatio,
                captureMode = currentCameraSettings.captureMode,
                streamConfig = currentCameraSettings.streamConfig,
                targetFrameRate = currentCameraSettings.targetFrameRate,
                stabilizationMode = resolvedStabilizationMode,
                dynamicRange = currentCameraSettings.dynamicRange,
                videoQuality = currentCameraSettings.videoQuality,
                imageFormat = currentCameraSettings.imageFormat,
                lowLightBoostPriority = currentCameraSettings.lowLightBoostPriority
            )
        }

        ConcurrentCameraMode.DUAL -> {
            val primaryFacing = currentCameraSettings.cameraLensFacing
            val secondaryFacing = primaryFacing.flip()
            cameraProvider.availableConcurrentCameraInfos.firstNotNullOf {
                var primaryCameraInfo: CameraInfo? = null
                var secondaryCameraInfo: CameraInfo? = null
                it.forEach { cameraInfo ->
                    if (cameraInfo.appLensFacing == primaryFacing) {
                        primaryCameraInfo = cameraInfo
                    } else if (cameraInfo.appLensFacing == secondaryFacing) {
                        secondaryCameraInfo = cameraInfo
                    }
                }

                primaryCameraInfo?.let { nonNullPrimary ->
                    secondaryCameraInfo?.let { nonNullSecondary ->
                        PerpetualSessionSettings.ConcurrentCamera(
                            primaryCameraInfo = nonNullPrimary,
                            secondaryCameraInfo = nonNullSecondary,
                            aspectRatio = currentCameraSettings.aspectRatio
                        )
                    }
                }
            }
        }
    }

    private suspend fun generateSupportedIlluminants(
        camInfo: CameraInfo,
        lensFacing: LensFacing,
        cameraAppSettings: CameraAppSettings
    ): Set<Illuminant> {
        return buildSet {
            if (camInfo.hasFlashUnit()) {
                add(Illuminant.FLASH_UNIT)
            }

            if (lensFacing == LensFacing.FRONT) {
                add(Illuminant.SCREEN)
            }

            val llbAvailability =
                camInfo.getLowLightBoostAvailability(application, lowLightBoostAvailabilityChecker)
            if (llbAvailability == LowLightBoostAvailability.AE_MODE_ONLY ||
                (
                    llbAvailability ==
                        LowLightBoostAvailability.AE_MODE_AND_CAMERA_EFFECT &&
                        cameraAppSettings.lowLightBoostPriority ==
                        LowLightBoostPriority.PRIORITIZE_AE_MODE
                    )
            ) {
                add(Illuminant.LOW_LIGHT_BOOST_AE_MODE)
            }
            if (llbAvailability ==
                LowLightBoostAvailability.CAMERA_EFFECT_ONLY ||
                (
                    llbAvailability ==
                        LowLightBoostAvailability.AE_MODE_AND_CAMERA_EFFECT &&
                        cameraAppSettings.lowLightBoostPriority ==
                        LowLightBoostPriority.PRIORITIZE_GOOGLE_PLAY_SERVICES
                    )
            ) {
                add(Illuminant.LOW_LIGHT_BOOST_CAMERA_EFFECT)
            }
        }
    }

    private suspend fun generateSupportedFlashModes(
        supportedIlluminants: Set<Illuminant>
    ): Set<FlashMode> {
        return buildSet {
            add(FlashMode.OFF)
            if ((
                    setOf(
                        Illuminant.FLASH_UNIT,
                        Illuminant.SCREEN
                    ) intersect supportedIlluminants
                    ).isNotEmpty()
            ) {
                add(FlashMode.ON)
                add(FlashMode.AUTO)
            }

            if (Illuminant.LOW_LIGHT_BOOST_AE_MODE in supportedIlluminants ||
                Illuminant.LOW_LIGHT_BOOST_CAMERA_EFFECT in supportedIlluminants
            ) {
                add(FlashMode.LOW_LIGHT_BOOST)
            }
        }
    }

    @OptIn(ExperimentalCamera2Interop::class)
    override suspend fun runCamera() = coroutineScope {
        Log.d(TAG, "runCamera")

        val initialLutPath = RecipeLibrary.getLutAssetPath(currentFilmRecipe.value.filmStock)
        if (initialLutPath.isNotEmpty()) {
            FilmicEngine.loadLutFromAsset(application, initialLutPath)
        }

        launch {
            handleLowLightBoostErrors()
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val powerManager = application.getSystemService(
                Context.POWER_SERVICE
            ) as PowerManager
            val scope = this
            val listener = PowerManager.OnThermalStatusChangedListener { status ->
                val throttled = status >= PowerManager.THERMAL_STATUS_SEVERE
                Log.d(TAG, "Thermal status changed: $status, throttled=$throttled")
                scope.launch(defaultDispatcher) {
                    FilmicEngine.setThermalThrottling(throttled)
                }
            }
            powerManager.addThermalStatusListener(listener)
            coroutineContext[kotlinx.coroutines.Job]?.invokeOnCompletion {
                powerManager.removeThermalStatusListener(listener)
            }
        }

        val transientSettings = MutableStateFlow<TransientSessionSettings?>(null)
        kotlinx.coroutines.flow.combine(
            currentSettings.filterNotNull(),
            currentFilmRecipe
        ) { currentCameraSettings: CameraAppSettings, recipe: FilmRecipe ->
            transientSettings.value = TransientSessionSettings(
                isAudioEnabled = currentCameraSettings.audioEnabled,
                deviceRotation = currentCameraSettings.deviceRotation,
                flashMode = currentCameraSettings.flashMode,
                primaryLensFacing = currentCameraSettings.cameraLensFacing,
                zoomRatios = currentCameraSettings.defaultZoomRatios,
                testPattern = currentCameraSettings.debugSettings.testPattern,
                filmRecipe = recipe,
                manualFocusDistance = currentCameraSettings.manualFocusDistance
            )
            currentCameraSettings
        }.map { currentCameraSettings: CameraAppSettings ->

            resolveSessionSettings(currentCameraSettings)
        }.distinctUntilChanged()
            .collectLatest { sessionSettings ->
                coroutineScope {
                    with(
                        CameraSessionContext(
                            context = application,
                            cameraProvider = cameraProvider,
                            backgroundDispatcher = defaultDispatcher,
                            screenFlashEvents = screenFlashEvents,
                            filePathGenerator = filePathGenerator,
                            focusMeteringEvents = focusMeteringEvents,
                            videoCaptureControlEvents = videoCaptureControlEvents,
                            imageCaptureEvents = imageCaptureEvents,
                            currentCameraState = currentCameraState,
                            surfaceRequests = _surfaceRequest,
                            transientSettings = transientSettings,
                            histogramData = _histogramData,
                            lowLightBoostEffectProvider = lowLightBoostEffectProvider
                        )
                    ) {
                        try {
                            when (sessionSettings) {
                                is PerpetualSessionSettings.SingleCamera -> runSingleCameraSession(
                                    sessionSettings,
                                    systemConstraints.forCurrentLens(
                                        checkNotNull(currentSettings.value) {
                                            "Camera settings must be initialized before session"
                                        }
                                    ),
                                    onImageCaptureCreated = { imageCapture ->
                                        imageCaptureUseCase = imageCapture
                                    }
                                )

                                is PerpetualSessionSettings.ConcurrentCamera ->
                                    runConcurrentCameraSession(
                                        this,
                                        sessionSettings,
                                        systemConstraints.forCurrentLens(
                                            checkNotNull(currentSettings.value) {
                                                "Camera settings must be initialized before session"
                                            }
                                        )
                                    )
                            }
                        } finally {
                            // TODO(tm): This shouldn't be necessary. Cancellation of the
                            //  coroutineScope by collectLatest should cause this to
                            //  occur naturally.
                            cameraProvider.unbindAll()
                        }
                    }
                }
            }
    }

    private fun resolveStabilizationMode(
        requestedStabilizationMode: StabilizationMode,
        targetFrameRate: Int,
        cameraConstraints: CameraConstraints,
        concurrentCameraMode: ConcurrentCameraMode
    ): StabilizationMode = if (concurrentCameraMode == ConcurrentCameraMode.DUAL) {
        StabilizationMode.OFF
    } else {
        with(cameraConstraints) {
            // Convert AUTO stabilization mode to the first supported stabilization mode
            val stabilizationMode = if (requestedStabilizationMode == StabilizationMode.AUTO) {
                // Choose between ON, OPTICAL, or OFF, depending on support, in that order
                sequenceOf(StabilizationMode.ON, StabilizationMode.OPTICAL, StabilizationMode.OFF)
                    .first {
                        it in supportedStabilizationModes &&
                            targetFrameRate !in it.unsupportedFpsSet
                    }
            } else {
                requestedStabilizationMode
            }

            // Check that the stabilization mode can be supported, otherwise return OFF
            if (stabilizationMode in supportedStabilizationModes &&
                targetFrameRate !in stabilizationMode.unsupportedFpsSet
            ) {
                stabilizationMode
            } else {
                StabilizationMode.OFF
            }
        }
    }

    override suspend fun takePicture(onCaptureStarted: (() -> Unit)) {
        // Basic out of space check
        val stat = android.os.StatFs(android.os.Environment.getDataDirectory().path)
        val bytesAvailable = stat.availableBlocksLong * stat.blockSizeLong
        if (bytesAvailable < 50_000_000) { // 50MB
            throw RuntimeException("Out of storage space")
        }

        try {
            val response = CompletableDeferred<ImageProxy>()
            imageCaptureEvents.send(
                ImageCaptureControlEvent.TakePicture(onCaptureStarted, response)
            )
            val imageProxy = response.await()
            Log.d(TAG, "onCaptureSuccess")
            Log.d(TAG, "imageProxy format: ${imageProxy.format}")

            val width = imageProxy.width
            val height = imageProxy.height

            // Extract HardwareBuffer for the pure RAM pipeline
            @androidx.annotation.OptIn(androidx.camera.core.ExperimentalGetImage::class)
            val hwBuffer = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                // Must ensure image is not null
                imageProxy.image?.hardwareBuffer
                    ?: throw IllegalStateException("Image proxy missing hardware buffer")
            } else {
                throw IllegalStateException("Requires API 28+ for HardwareBuffer")
            }

            val frame = RawFrame(
                hwBuffer,
                width,
                height,
                rotationDegrees = imageProxy.imageInfo.rotationDegrees
            )
            val result = RawProcessingService.memoryQueue.trySend(frame)
            if (result.isFailure) {
                android.util.Log.e(TAG, "Failed to send raw frame to processing pipeline")
                if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.KITKAT) {
                    try {
                        frame.close()
                    } catch (e: Exception) {
                        Log.w(TAG, "Failed to close RawFrame after pipeline send failure", e)
                    }
                }
            }

            val intent = android.content.Intent(application, RawProcessingService::class.java)
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.O) {
                application.startForegroundService(intent)
            } else {
                application.startService(intent)
            }

            imageProxy.close()
        } catch (exception: Exception) {
            Log.d(TAG, "takePicture onError: $exception")
            throw exception
        }
    }

    override suspend fun takeZslPicture(timestampNs: Long, onCaptureStarted: (() -> Unit)) {
        kotlinx.coroutines.withContext(iODispatcher) {
            onCaptureStarted()
            val jpegBytes = FilmicEngine.captureRetroactiveFrame(timestampNs)
            if (jpegBytes != null && jpegBytes.isNotEmpty()) {
                val filename = "FilmicCapture_ZSL_${System.currentTimeMillis()}.jpg"
                val outFile = java.io.File(application.cacheDir, filename)
                java.io.FileOutputStream(outFile).use { it.write(jpegBytes) }

                // Write EXIF orientation to correct the rotation
                try {
                    val rotation = currentSettings.value?.deviceRotation
                        ?: DeviceRotation.Natural
                    val degrees = rotation.toClockwiseRotationDegrees()
                    // CameraX sensor orientation (typically 90°) + device rotation
                    val exifDegrees = (degrees + 90) % 360
                    val exif = androidx.exifinterface.media.ExifInterface(
                        outFile.absolutePath
                    )
                    exif.setAttribute(
                        androidx.exifinterface.media.ExifInterface.TAG_ORIENTATION,
                        co.dmnk.filmic.core.camera.service.rotationDegreesToExifOrientation(
                            exifDegrees
                        ).toString()
                    )
                    exif.saveAttributes()
                } catch (e: Exception) {
                    Log.e(TAG, "Failed to write EXIF orientation", e)
                }

                Log.d(TAG, "Successfully finalized processed ZSL jpeg at: ${outFile.absolutePath}")
            } else {
                Log.w(TAG, "Failed to capture retroactive frame (null or empty)")
            }
        }
    }

    override suspend fun takePicture(
        contentResolver: ContentResolver,
        saveLocation: SaveLocation,
        onCaptureStarted: (() -> Unit)
    ): ImageCapture.OutputFileResults {
        var cacheFile: File? = null
        val (outputFileOptions, closeable) = when (saveLocation) {
            is SaveLocation.Default -> {
                val filename = filePathGenerator.generateImageFilename()
                val contentValues = ContentValues()
                contentValues.put(MediaStore.MediaColumns.DISPLAY_NAME, filename)
                contentValues.put(MediaStore.MediaColumns.MIME_TYPE, "image/jpeg")
                val relativePath = filePathGenerator.relativeImageOutputPath
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) { // Android 10+
                    contentValues.put(
                        MediaStore.Images.Media.RELATIVE_PATH,
                        relativePath
                    )
                }
                val options = OutputFileOptions.Builder(
                    contentResolver,
                    MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                    contentValues
                ).build()
                options to null
            }

            is SaveLocation.Explicit -> {
                try {
                    val imageCaptureUri = saveLocation.locationUri
                    val outputStream = contentResolver.openOutputStream(imageCaptureUri)
                        ?: throw RuntimeException("Provider recently crashed.")
                    val options = OutputFileOptions.Builder(outputStream).build()
                    options to outputStream
                } catch (e: FileNotFoundException) {
                    Log.d(TAG, "takePicture onError: $e")
                    throw e
                }
            }

            is SaveLocation.Cache -> {
                // 1. Get the app's cache directory
                val cacheDir = saveLocation.cacheDir?.toFile() ?: application.cacheDir

                // 2. Create a unique temporary file
                val tempFile = File.createTempFile(
                    "JCA_IMG_CAPTURE_TEMP_",
                    ".jpg", // Use .jpg to support Ultra HDR
                    cacheDir
                )
                cacheFile = tempFile
                Log.d(TAG, "cached image location: ${tempFile.absolutePath}")

                // 3. Build OutputFileOptions directly with the File object
                val options = OutputFileOptions.Builder(tempFile).build()

                // 4. Return options. Since CameraX manages the stream,
                // we return null for the 'closeable'.
                options to null
            }
        }

        val outputFileResults = try {
            val response = CompletableDeferred<ImageCapture.OutputFileResults>()
            imageCaptureEvents.send(
                ImageCaptureControlEvent.TakePictureToFile(
                    outputFileOptions,
                    onCaptureStarted,
                    response
                )
            )
            response.await()
        } finally {
            closeable?.close()
        }

        val finalOutputFileResults = outputFileResults

        return finalOutputFileResults.also { results ->
            results.savedUri?.let { uri ->
                for ((key, value) in imagePostProcessors) {
                    value.get().postProcessImage(uri)
                    Log.d(TAG, "Post processed image with $key")
                }
                Log.d(TAG, "Saved image to $uri")
            }
        }
    }

    override suspend fun startVideoRecording(
        saveLocation: SaveLocation,
        onVideoRecord: (OnVideoRecordEvent) -> Unit
    ) {
        videoCaptureControlEvents.send(
            VideoCaptureControlEvent.StartRecordingEvent(
                saveLocation,
                currentSettings.value?.maxVideoDurationMillis
                    ?: UNLIMITED_VIDEO_DURATION,
                onVideoRecord = onVideoRecord
            )
        )
    }

    override suspend fun pauseVideoRecording() {
        videoCaptureControlEvents.send(VideoCaptureControlEvent.PauseRecordingEvent)
    }

    override suspend fun resumeVideoRecording() {
        videoCaptureControlEvents.send(VideoCaptureControlEvent.ResumeRecordingEvent)
    }

    override suspend fun stopVideoRecording() {
        videoCaptureControlEvents.send(VideoCaptureControlEvent.StopRecordingEvent)
    }

    override fun changeZoomRatio(newZoomState: CameraZoomRatio) {
        currentSettings.update { old ->
            old?.tryApplyNewZoomRatio(newZoomState) ?: old
        }
    }

    override fun setTestPattern(newTestPattern: TestPattern) {
        currentSettings.update { old ->
            old?.copy(debugSettings = old.debugSettings.copy(testPattern = newTestPattern)) ?: old
        }
    }

    override fun setShowHistogram(showHistogram: Boolean) {
        currentSettings.update { old ->
            old?.copy(showHistogram = showHistogram) ?: old
        }
    }

    override fun setShowLevel(showLevel: Boolean) {
        currentSettings.update { old ->
            old?.copy(showLevel = showLevel) ?: old
        }
    }

    // Sets the camera to the designated lensFacing direction
    override suspend fun setLensFacing(lensFacing: LensFacing) {
        currentSettings.update { old ->
            if (systemConstraints.availableLenses.contains(lensFacing)) {
                old?.copy(cameraLensFacing = lensFacing)
                    ?.tryApplyDynamicRangeConstraints()
                    ?.tryApplyImageFormatConstraints()
                    ?.tryApplyFlashModeConstraints()
                    ?.tryApplyCaptureModeConstraints()
                    ?.tryApplyTestPatternConstraints()
            } else {
                old
            }
        }
    }

    override suspend fun setManualFocus(focusDistance: Float?) {
        currentSettings.update { old ->
            old?.copy(manualFocusDistance = focusDistance)
        }
    }

    /**
     * Applies an appropriate Capture Mode for given settings, if necessary
     *
     * Should be applied whenever
     * [tryApplyImageFormatConstraints],
     * [tryApplyDynamicRangeConstraints],
     * or [tryApplyConcurrentCameraModeConstraints] would be called
     *
     * @param defaultCaptureMode if multiple capture modes are supported by the device, this capture
     * mode will be applied. If left null, it will not change the current capture mode.
     */
    private fun CameraAppSettings.tryApplyCaptureModeConstraints(
        defaultCaptureMode: CaptureMode? = null
    ): CameraAppSettings {
        Log.d(TAG, "applying capture mode constraints")
        return systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            val newCaptureMode =
                // concurrent currently only supports VIDEO_ONLY
                if (concurrentCameraMode == ConcurrentCameraMode.DUAL) {
                    CaptureMode.VIDEO_ONLY
                }

                // if hdr is enabled...
                else if (imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR ||
                    dynamicRange == DynamicRange.HLG10
                ) {
                    // if both hdr video and image capture are supported, default to VIDEO_ONLY
                    if (constraints.supportedDynamicRanges.contains(DynamicRange.HLG10) &&
                        constraints.supportedImageFormatsMap[streamConfig]
                            ?.contains(ImageOutputFormat.JPEG_ULTRA_HDR) == true
                    ) {
                        if (captureMode == CaptureMode.STANDARD) {
                            CaptureMode.VIDEO_ONLY
                        } else {
                            return this
                        }
                    }
                    // return appropriate capture mode if only one is supported
                    else if (imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR) {
                        CaptureMode.IMAGE_ONLY
                    } else {
                        CaptureMode.VIDEO_ONLY
                    }
                } else {
                    defaultCaptureMode ?: return this
                }

            Log.d(TAG, "new capture mode $newCaptureMode")
            this@tryApplyCaptureModeConstraints.copy(
                captureMode = newCaptureMode
            )
        } ?: this
    }

    private fun CameraAppSettings.tryApplyNewZoomRatio(
        newZoomState: CameraZoomRatio
    ): CameraAppSettings {
        val lensFacing = when (newZoomState.changeType.lensToZoom) {
            LensToZoom.PRIMARY -> cameraLensFacing

            LensToZoom.SECONDARY -> {
                cameraLensFacing.flip()
            }
        }
        // no-op if lens doesn't exist
        if (systemConstraints.perLensConstraints[lensFacing] == null) {
            return this
        }

        return systemConstraints.perLensConstraints[lensFacing]?.let { constraints ->
            val newZoomRatio = constraints.supportedZoomRange?.let { zoomRatioRange ->
                when (val change = newZoomState.changeType) {
                    is ZoomStrategy.Absolute -> change.value
                    is ZoomStrategy.Scale -> (
                        this.defaultZoomRatios
                            [lensFacing]
                            ?: 1.0f
                        ) *
                        change.value

                    is ZoomStrategy.Increment -> {
                        (this.defaultZoomRatios[lensFacing] ?: 1.0f) + change.value
                    }
                }.coerceIn(zoomRatioRange.lower, zoomRatioRange.upper)
            } ?: 1f
            this@tryApplyNewZoomRatio
                .copy(
                    defaultZoomRatios = this.defaultZoomRatios.toMutableMap().apply {
                        put(lensFacing, newZoomRatio)
                    }
                )
        } ?: this
    }

    private fun CameraAppSettings.tryApplyDynamicRangeConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            with(constraints.supportedDynamicRanges) {
                val newDynamicRange = if (contains(dynamicRange) &&
                    flashMode != FlashMode.LOW_LIGHT_BOOST
                ) {
                    dynamicRange
                } else {
                    DynamicRange.SDR
                }

                this@tryApplyDynamicRangeConstraints.copy(
                    dynamicRange = newDynamicRange
                )
            }
        } ?: this

    private fun CameraAppSettings.tryApplyAspectRatioForExternalCapture(
        captureMode: CaptureMode
    ): CameraAppSettings = when (captureMode) {
        CaptureMode.STANDARD -> this
        CaptureMode.IMAGE_ONLY ->
            this.copy(aspectRatio = AspectRatio.THREE_FOUR)

        CaptureMode.VIDEO_ONLY ->
            this.copy(aspectRatio = AspectRatio.NINE_SIXTEEN)
    }

    private fun CameraAppSettings.tryApplyImageFormatConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            with(constraints.supportedImageFormatsMap[streamConfig]) {
                val newImageFormat = if (this != null && contains(imageFormat)) {
                    imageFormat
                } else {
                    ImageOutputFormat.JPEG
                }

                this@tryApplyImageFormatConstraints.copy(
                    imageFormat = newImageFormat
                )
            }
        } ?: this

    private fun CameraAppSettings.tryApplyFrameRateConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            with(constraints.supportedFixedFrameRates) {
                val newTargetFrameRate = if (contains(targetFrameRate)) {
                    targetFrameRate
                } else {
                    TARGET_FPS_AUTO
                }

                this@tryApplyFrameRateConstraints.copy(
                    targetFrameRate = newTargetFrameRate
                )
            }
        } ?: this

    private fun CameraAppSettings.tryApplyStabilizationConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            with(constraints) {
                val newStabilizationMode = if (stabilizationMode != StabilizationMode.AUTO &&
                    stabilizationMode in constraints.supportedStabilizationModes &&
                    targetFrameRate !in stabilizationMode.unsupportedFpsSet
                ) {
                    stabilizationMode
                } else {
                    StabilizationMode.AUTO
                }

                this@tryApplyStabilizationConstraints.copy(
                    stabilizationMode = newStabilizationMode
                )
            }
        } ?: this

    private fun CameraAppSettings.tryApplyConcurrentCameraModeConstraints(): CameraAppSettings =
        when (concurrentCameraMode) {
            ConcurrentCameraMode.OFF -> this
            else ->
                if (systemConstraints.concurrentCamerasSupported &&
                    dynamicRange == DynamicRange.SDR &&
                    streamConfig == StreamConfig.MULTI_STREAM &&
                    flashMode != FlashMode.LOW_LIGHT_BOOST
                ) {
                    copy(
                        targetFrameRate = TARGET_FPS_AUTO
                    )
                } else {
                    copy(concurrentCameraMode = ConcurrentCameraMode.OFF)
                }
        }

    private fun CameraAppSettings.tryApplyVideoQualityConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            with(constraints.supportedVideoQualitiesMap) {
                val newVideoQuality = get(dynamicRange).let {
                    if (it == null) {
                        VideoQuality.UNSPECIFIED
                    } else if (it.contains(videoQuality)) {
                        videoQuality
                    } else {
                        VideoQuality.UNSPECIFIED
                    }
                }

                this@tryApplyVideoQualityConstraints.copy(
                    videoQuality = newVideoQuality
                )
            }
        } ?: this

    private fun CameraAppSettings.tryApplyFlashModeConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            with(constraints.supportedFlashModes) {
                val newFlashMode = if (contains(flashMode)) {
                    flashMode
                } else {
                    FlashMode.OFF
                }

                this@tryApplyFlashModeConstraints.copy(
                    flashMode = newFlashMode
                )
            }
        } ?: this

    private fun CameraAppSettings.tryApplyTestPatternConstraints(): CameraAppSettings =
        systemConstraints.perLensConstraints[cameraLensFacing]?.let { constraints ->
            if (debugSettings.testPattern in constraints.supportedTestPatterns) {
                this
            } else {
                copy(debugSettings = debugSettings.copy(testPattern = TestPattern.Off))
            }
        } ?: this

    override suspend fun tapToFocus(x: Float, y: Float) {
        focusMeteringEvents.send(CameraEvent.FocusMeteringEvent(x, y))
    }

    override fun getScreenFlashEvents() = screenFlashEvents
    override fun getCurrentSettings() = currentSettings.asStateFlow()

    override fun setFlashMode(flashMode: FlashMode) {
        currentSettings.update { old ->
            old?.copy(flashMode = flashMode)
                ?.tryApplyDynamicRangeConstraints()
                ?.tryApplyConcurrentCameraModeConstraints()
        }
    }

    override fun setFilmRecipe(recipe: FilmRecipe) {
        currentFilmRecipe.value = recipe
        kotlinx.coroutines.CoroutineScope(defaultDispatcher).launch {
            val lutPath = RecipeLibrary.getLutAssetPath(recipe.filmStock)
            if (lutPath.isNotEmpty()) {
                FilmicEngine.loadLutFromAsset(application, lutPath)
            }
            FilmicEngine.updateRecipe(
                recipe,
                currentCameraState.value.colorMatrix,
                currentCameraState.value.blackLevel
            )
        }
    }

    override fun isScreenFlashEnabled() =
        imageCaptureUseCase?.flashMode == ImageCapture.FLASH_MODE_SCREEN &&
            imageCaptureUseCase?.screenFlash != null

    override suspend fun setAspectRatio(aspectRatio: AspectRatio) {
        currentSettings.update { old ->
            old?.copy(aspectRatio = aspectRatio)
        }
    }

    override suspend fun setVideoQuality(videoQuality: VideoQuality) {
        currentSettings.update { old ->
            old?.copy(videoQuality = videoQuality)
                ?.tryApplyVideoQualityConstraints()
        }
    }

    override suspend fun setLowLightBoostPriority(lowLightBoostPriority: LowLightBoostPriority) {
        currentSettings.update { old ->
            old?.copy(lowLightBoostPriority = lowLightBoostPriority)
        }
    }

    override suspend fun setStreamConfig(streamConfig: StreamConfig) {
        currentSettings.update { old ->
            old?.copy(streamConfig = streamConfig)
                ?.tryApplyImageFormatConstraints()
                ?.tryApplyConcurrentCameraModeConstraints()
                ?.tryApplyCaptureModeConstraints()
                ?.tryApplyVideoQualityConstraints()
        }
    }

    override suspend fun setDynamicRange(dynamicRange: DynamicRange) {
        currentSettings.update { old ->
            old?.copy(dynamicRange = dynamicRange)
                ?.tryApplyDynamicRangeConstraints()
                ?.tryApplyConcurrentCameraModeConstraints()
                ?.tryApplyCaptureModeConstraints(CaptureMode.STANDARD)
        }
    }

    override fun setDeviceRotation(deviceRotation: DeviceRotation) {
        currentSettings.update { old ->
            old?.copy(deviceRotation = deviceRotation)
        }
    }

    override suspend fun setConcurrentCameraMode(concurrentCameraMode: ConcurrentCameraMode) {
        currentSettings.update { old ->
            old?.copy(concurrentCameraMode = concurrentCameraMode)
                ?.tryApplyConcurrentCameraModeConstraints()
                ?.tryApplyCaptureModeConstraints(CaptureMode.STANDARD)
        }
    }

    override suspend fun setImageFormat(imageFormat: ImageOutputFormat) {
        currentSettings.update { old ->
            old?.copy(imageFormat = imageFormat)
                ?.tryApplyImageFormatConstraints()
                ?.tryApplyCaptureModeConstraints(CaptureMode.STANDARD)
        }
    }

    override suspend fun setMaxVideoDuration(durationInMillis: Long) {
        currentSettings.update { old ->
            old?.copy(
                maxVideoDurationMillis = durationInMillis
            )
        }
    }

    override suspend fun setStabilizationMode(stabilizationMode: StabilizationMode) {
        currentSettings.update { old ->
            old?.copy(stabilizationMode = stabilizationMode)
        }
    }

    override suspend fun setTargetFrameRate(targetFrameRate: Int) {
        currentSettings.update { old ->
            old?.copy(targetFrameRate = targetFrameRate)?.tryApplyFrameRateConstraints()
                ?.tryApplyConcurrentCameraModeConstraints()
        }
    }

    override suspend fun setAudioEnabled(isAudioEnabled: Boolean) {
        currentSettings.update { old ->
            old?.copy(audioEnabled = isAudioEnabled)
        }
    }

    override suspend fun setCaptureMode(captureMode: CaptureMode) {
        currentSettings.update { old ->
            old?.copy(captureMode = captureMode)
        }
    }

    private suspend fun handleLowLightBoostErrors() {
        currentCameraState.map { it.lowLightBoostState }.distinctUntilChanged().collect { state ->
            if (state is LowLightBoostState.Error) {
                if (currentSettings.value?.flashMode == FlashMode.LOW_LIGHT_BOOST) {
                    setFlashMode(FlashMode.OFF)
                }
            }
        }
    }

    companion object {
        @OptIn(markerClass = [ExperimentalCameraProviderConfiguration::class])
        private suspend fun configureAndGetCameraProvider(
            context: Context,
            singleLensMode: LensFacing? = null
        ): ProcessCameraProvider {
            singleLensMode?.let {
                try {
                    Log.d(TAG, "Configuring camera provider for single lens mode: $it")
                    ProcessCameraProvider.configureInstance(
                        CameraXConfig.Builder.fromConfig(
                            Camera2Config.defaultConfig()
                        ).setAvailableCamerasLimiter(it.toCameraSelector()).build()
                    )
                } catch (_: IllegalStateException) {
                    // No-op. CameraX is already configured.
                    Log.d(TAG, "CameraX camera provider already configured")
                }
            }
            return ProcessCameraProvider.awaitInstance(context)
        }

        private val FIXED_FRAME_RATES = setOf(TARGET_FPS_15, TARGET_FPS_30, TARGET_FPS_60)
    }
}
