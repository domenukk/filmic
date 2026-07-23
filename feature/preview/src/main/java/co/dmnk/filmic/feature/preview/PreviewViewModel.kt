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
package co.dmnk.filmic.feature.preview

import android.net.Uri
import android.util.Log
import androidx.camera.core.SurfaceRequest
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import co.dmnk.filmic.core.camera.CameraSystem.Companion.applyDiffs
import co.dmnk.filmic.core.common.DefaultSaveMode
import co.dmnk.filmic.data.camera.CameraSystemRepository
import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.feature.preview.navigation.getCaptureUris
import co.dmnk.filmic.feature.preview.navigation.getDebugSettings
import co.dmnk.filmic.feature.preview.navigation.getExternalCaptureMode
import co.dmnk.filmic.feature.preview.navigation.getRequestedSaveMode
import co.dmnk.filmic.model.CaptureEvent
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.ImageCaptureEvent
import co.dmnk.filmic.model.IntProgress
import co.dmnk.filmic.model.LowLightBoostState
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.SaveMode
import co.dmnk.filmic.model.VideoCaptureEvent
import co.dmnk.filmic.settings.SettableConstraintsRepository
import co.dmnk.filmic.settings.SettingsRepository
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.FilmPreset
import co.dmnk.filmic.settings.model.applyExternalCaptureMode
import co.dmnk.filmic.ui.components.capture.R
import co.dmnk.filmic.ui.controller.CameraController
import co.dmnk.filmic.ui.controller.CaptureController
import co.dmnk.filmic.ui.controller.ImageWellController
import co.dmnk.filmic.ui.controller.ScreenFlashController
import co.dmnk.filmic.ui.controller.SnackBarController
import co.dmnk.filmic.ui.controller.ZoomController
import co.dmnk.filmic.ui.controller.impl.CameraControllerImpl
import co.dmnk.filmic.ui.controller.impl.CaptureControllerImpl
import co.dmnk.filmic.ui.controller.impl.ImageWellControllerImpl
import co.dmnk.filmic.ui.controller.impl.QuickSettingsControllerImpl
import co.dmnk.filmic.ui.controller.impl.ScreenFlashControllerImpl
import co.dmnk.filmic.ui.controller.impl.SnackBarControllerImpl
import co.dmnk.filmic.ui.controller.impl.ZoomControllerImpl
import co.dmnk.filmic.ui.controller.quicksettings.QuickSettingsController
import co.dmnk.filmic.ui.controller.recipe.FilmRecipeController
import co.dmnk.filmic.ui.controller.recipe.FilmRecipeControllerImpl
import co.dmnk.filmic.ui.controller.debug.DebugController
import co.dmnk.filmic.ui.controller.impl.DebugControllerImpl
import co.dmnk.filmic.ui.debug.DebugUiState
import co.dmnk.filmic.ui.debug.debugUiState
import co.dmnk.filmic.ui.uistate.SnackBarUiState
import co.dmnk.filmic.ui.uistate.SnackbarData
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import co.dmnk.filmic.ui.uistateadapter.capture.R as StateAdapterR
import co.dmnk.filmic.ui.uistateadapter.capture.compound.captureUiState
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

private const val TAG = "PreviewViewModel"

/**
 * [ViewModel] for [PreviewScreen].
 */
@HiltViewModel
class PreviewViewModel @Inject constructor(
    private val cameraSystemRepository: CameraSystemRepository,
    private val savedStateHandle: SavedStateHandle,
    @DefaultSaveMode private val defaultSaveMode: SaveMode,
    private val settingsRepository: SettingsRepository,
    private val constraintsRepository: SettableConstraintsRepository,
    private val mediaRepository: MediaRepository
) : ViewModel() {
    private val saveMode: SaveMode = savedStateHandle.getRequestedSaveMode() ?: defaultSaveMode
    private val trackedCaptureUiState: MutableStateFlow<TrackedCaptureUiState> =
        MutableStateFlow(TrackedCaptureUiState())
    private val _snackBarUiState: MutableStateFlow<SnackBarUiState.Enabled> =
        MutableStateFlow(SnackBarUiState.Enabled())
    val snackBarUiState: StateFlow<SnackBarUiState.Enabled> =
        _snackBarUiState.asStateFlow()

    val surfaceRequest: StateFlow<SurfaceRequest?> =
        cameraSystemRepository.cameraSystem.getSurfaceRequest()
    // TODO: Re-implement histogram data pipeline. The histogram overlay toggle
    // remains wired through the UI; this stub keeps it inert until the engine
    // exposes histogram data again.
    val histogramData: StateFlow<FloatArray?> =
        MutableStateFlow<FloatArray?>(null).asStateFlow()

    private val _captureEvents = Channel<CaptureEvent>()
    val captureEvents: ReceiveChannel<CaptureEvent> = _captureEvents

    private val externalCaptureMode: ExternalCaptureMode = savedStateHandle.getExternalCaptureMode()
    val externalUris: List<Uri> = savedStateHandle.getCaptureUris()
    private lateinit var externalUriProgress: IntProgress

    private val debugSettings: DebugSettings = savedStateHandle.getDebugSettings()

    private var cameraPropertiesJSON = ""

    val screenFlashController: ScreenFlashController = ScreenFlashControllerImpl(
        cameraSystem = cameraSystemRepository.cameraSystem,
        trackedCaptureUiState = trackedCaptureUiState,
        coroutineContext = viewModelScope.coroutineContext
    )

    // Eagerly initialize the CameraSystem and encapsulate in a Deferred that can be
    // used to ensure we don't start the camera before initialization is complete.
    private var initializationDeferred: Deferred<Unit> = viewModelScope.async {
        cameraSystemRepository.cameraSystem.initialize(
            cameraAppSettings = settingsRepository.defaultCameraAppSettings.first()
                .applyExternalCaptureMode(externalCaptureMode)
                .copy(debugSettings = debugSettings)
        ) { cameraPropertiesJSON = it }
    }

    val captureUiState: StateFlow<CaptureUiState> = captureUiState(
        cameraSystemRepository.cameraSystem,
        constraintsRepository,
        trackedCaptureUiState,
        externalCaptureMode
    )
        .stateIn(
            scope = viewModelScope,
            started = SharingStarted.WhileSubscribed(5_000),
            initialValue = CaptureUiState.NotReady
        )
    val debugUiState: StateFlow<DebugUiState> = debugUiState(
        cameraSystemRepository.cameraSystem,
        constraintsRepository,
        debugSettings,
        cameraPropertiesJSON,
        trackedCaptureUiState
    )
        .stateIn(
            scope = viewModelScope,
            started = SharingStarted.WhileSubscribed(5_000),
            initialValue = DebugUiState.Disabled
        )

    val quickSettingsController: QuickSettingsController = QuickSettingsControllerImpl(
        trackedCaptureUiState = trackedCaptureUiState,
        cameraSystem = cameraSystemRepository.cameraSystem,
        externalCaptureMode = externalCaptureMode,
        coroutineContext = viewModelScope.coroutineContext
    )

    val filmRecipeController: FilmRecipeController = FilmRecipeControllerImpl(
        trackedCaptureUiState = trackedCaptureUiState
    )

    val debugController: DebugController = DebugControllerImpl(
        cameraSystem = cameraSystemRepository.cameraSystem,
        trackedCaptureUiState = trackedCaptureUiState
    )

    val snackBarController: SnackBarController = SnackBarControllerImpl(
        snackBarUiState = _snackBarUiState,
        coroutineContext = viewModelScope.coroutineContext
    )

    val zoomController: ZoomController = ZoomControllerImpl(
        cameraSystem = cameraSystemRepository.cameraSystem,
        trackedCaptureUiState = trackedCaptureUiState
    )

    val imageWellController: ImageWellController = ImageWellControllerImpl(
        mediaRepository = mediaRepository,
        updateLastCapturedMediaCallback = { mediaDescriptor ->
            trackedCaptureUiState.update { old ->
                old.copy(recentCapturedMedia = mediaDescriptor ?: MediaDescriptor.None)
            }
        },
        coroutineContext = viewModelScope.coroutineContext
    )

    val cameraController: CameraController = CameraControllerImpl(
        initializationDeferred = initializationDeferred,
        captureUiState = captureUiState,
        coroutineContext = viewModelScope.coroutineContext,
        cameraSystem = cameraSystemRepository.cameraSystem,
        onFatalError = { error ->
            Log.e(TAG, "Camera failed to run", error)
            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = "CameraError",
                    stringResource = R.string.camera_error_message,
                    withDismissAction = true
                )
            )
        }
    )

    val captureController: CaptureController = CaptureControllerImpl(
        trackedCaptureUiState = trackedCaptureUiState,
        cameraSystem = cameraSystemRepository.cameraSystem,
        mediaRepository = mediaRepository,
        saveMode = saveMode,
        externalCaptureMode = externalCaptureMode,
        externalCapturesCallback = {
            if (externalUris.isNotEmpty()) {
                if (!this::externalUriProgress.isInitialized) {
                    externalUriProgress = IntProgress(1, 1..externalUris.size)
                }
                val progress = externalUriProgress
                if (progress.currentValue < progress.range.endInclusive) externalUriProgress++
                Pair(
                    SaveLocation.Explicit(externalUris[progress.currentValue - 1]),
                    progress
                )
            } else {
                Pair(SaveLocation.Cache(), null)
            }
        },
        captureEvents = _captureEvents,
        imageWellController = imageWellController,
        coroutineContext = viewModelScope.coroutineContext
    )

    fun saveFilmPreset(preset: FilmPreset) {
        viewModelScope.launch {
            settingsRepository.saveFilmPreset(preset)
        }
    }

    init {
        val deepLinkRecipeJson = savedStateHandle.get<String>(
            co.dmnk.filmic.feature.preview.navigation.PreviewRoute.ARG_RECIPE_PRESET_JSON
        )
        if (!deepLinkRecipeJson.isNullOrEmpty()) {
            try {
                val preset = co.dmnk.filmic.core.camera.RecipeJsonSerializer.fromJson(
                    deepLinkRecipeJson
                )
                filmRecipeController.applyPreset(preset)
                Log.d(TAG, "Successfully applied deep-linked film recipe: ${preset.name}")
            } catch (e: Exception) {
                Log.e(TAG, "Failed to parse deep-linked recipe JSON", e)
            }
        }

        viewModelScope.launch {
            launch {
                cameraSystemRepository.cameraSystem.getSystemConstraints()
                    .filterNotNull()
                    .collect { constraints ->
                        constraintsRepository.updateSystemConstraints(constraints)
                    }
            }

            launch {
                var oldCameraAppSettings: CameraAppSettings? = null
                settingsRepository.defaultCameraAppSettings
                    .collect { new ->
                        oldCameraAppSettings?.apply {
                            applyDiffs(new, cameraSystemRepository.cameraSystem)
                        }
                        oldCameraAppSettings = new
                    }
            }

            launch {
                cameraSystemRepository.cameraSystem.getCurrentCameraState()
                    .map { it.lowLightBoostState }
                    .distinctUntilChanged()
                    .collect { state ->
                        if (state is LowLightBoostState.Error) {
                            val cookieInt = snackBarController.incrementAndGetSnackBarCount()
                            Log.d(TAG, "LowLightBoostState changed to Error #$cookieInt")
                            snackBarController.addSnackBarData(
                                SnackbarData(
                                    cookie = "LowLightBoost-$cookieInt",
                                    stringResource = R.string.low_light_boost_error_toast_message,
                                    withDismissAction = true
                                )
                            )
                        }
                    }
            }

            launch {
                combine(
                    trackedCaptureUiState.map { it.filmRecipeUiState }.distinctUntilChanged(),
                    cameraSystemRepository.cameraSystem.getCurrentSettings().filterNotNull()
                ) { recipeUiState, settings ->
                    val isoValues = listOf("Auto", "100", "200", "400", "800", "1600", "3200")
                    val isoStr = isoValues.getOrNull(recipeUiState.iso) ?: "Auto"

                    co.dmnk.filmic.core.camera.RecipeLibrary.STANDARD.copy(
                        temperature = recipeUiState.temperature,
                        tint = recipeUiState.tint,
                        shadowLift = recipeUiState.shadowLift,
                        highlightRolloff = recipeUiState.highlightRolloff,
                        clarity = recipeUiState.clarity,
                        grainRoughness = recipeUiState.grainRoughness,
                        grainColorCorrelation = recipeUiState.grainColorCorrelation,
                        chromaticAberrationAmount = recipeUiState.chromaticAberrationAmount,
                        lensDistortionAmount = recipeUiState.lensDistortionAmount,
                        vignetteAmount = recipeUiState.vignetteAmount,
                        hdrIntensity = recipeUiState.hdrIntensity,
                        curvesMidpoint = recipeUiState.curvesMidpoint,
                        lightLeakIntensity = recipeUiState.lightLeakIntensity,
                        halationAmount = recipeUiState.halationAmount,
                        grainAmount = recipeUiState.grain,
                        saturation = recipeUiState.saturation,
                        contrast = recipeUiState.contrast,
                        denoiseChroma = recipeUiState.denoiseChroma,
                        sharpening = recipeUiState.sharpening,
                        denoiseLuma = recipeUiState.denoiseLuma,
                        facePriorityWeight = recipeUiState.facePriorityWeight,

                        // Per-channel tone curves
                        curvesToeR = recipeUiState.curvesToeR,
                        curvesToeG = recipeUiState.curvesToeG,
                        curvesToeB = recipeUiState.curvesToeB,
                        curvesShoulderR = recipeUiState.curvesShoulderR,
                        curvesShoulderG = recipeUiState.curvesShoulderG,
                        curvesShoulderB = recipeUiState.curvesShoulderB,

                        // HSL selective color – saturation
                        hslSatReds = recipeUiState.hslSatReds,
                        hslSatOranges = recipeUiState.hslSatOranges,
                        hslSatYellows = recipeUiState.hslSatYellows,
                        hslSatGreens = recipeUiState.hslSatGreens,
                        hslSatCyans = recipeUiState.hslSatCyans,
                        hslSatBlues = recipeUiState.hslSatBlues,
                        hslSatPurples = recipeUiState.hslSatPurples,
                        hslSatMagentas = recipeUiState.hslSatMagentas,

                        // HSL selective color – luminance
                        hslLumReds = recipeUiState.hslLumReds,
                        hslLumOranges = recipeUiState.hslLumOranges,
                        hslLumYellows = recipeUiState.hslLumYellows,
                        hslLumGreens = recipeUiState.hslLumGreens,
                        hslLumCyans = recipeUiState.hslLumCyans,
                        hslLumBlues = recipeUiState.hslLumBlues,
                        hslLumPurples = recipeUiState.hslLumPurples,
                        hslLumMagentas = recipeUiState.hslLumMagentas,

                        // Split toning
                        splitShadowHue = recipeUiState.splitShadowHue,
                        splitShadowSaturation = recipeUiState.splitShadowSaturation,
                        splitHighlightHue = recipeUiState.splitHighlightHue,
                        splitHighlightSaturation = recipeUiState.splitHighlightSaturation,
                        splitBalance = recipeUiState.splitBalance,

                        smartExposure = isoStr == "Auto",
                        iso = (isoStr.toIntOrNull() ?: 400).toUInt(),
                        exposureCompensation = recipeUiState.exposureBias / 3f,
                        filmStock = recipeUiState.filmStock,

                        peakingSensitivity = settings.peakingSensitivity,
                        peakingColor = settings.peakingColor,
                        zebraStripesEnabled = settings.zebraStripesEnabled,
                        logMode = if (recipeUiState.logMode) 1 else 0,
                        tonemapMode = recipeUiState.tonemapMode,
                        smartAwb = recipeUiState.smartAwb,
                        falseColorEnabled = recipeUiState.falseColorEnabled,
                        waveformEnabled = recipeUiState.waveformEnabled,
                        colorMatrix = listOf(
                            1f, 0f, 0f, 0f,
                            0f, 1f, 0f, 0f,
                            0f, 0f, 1f, 0f,
                            0f, 0f, 0f, 1f
                        )
                    )
                }.collect { recipe ->
                    cameraSystemRepository.cameraSystem.setFilmRecipe(recipe)
                }
            }

            launch {
                for (event in captureController.captureEvents) {
                    showSnackbarForCaptureEvent(event)
                    _captureEvents.send(event)
                }
            }
        }
    }

    private fun showSnackbarForCaptureEvent(event: CaptureEvent) {
        val stringRes = when (event) {
            is ImageCaptureEvent.ImageCaptureExternalUnsupported ->
                StateAdapterR.string.toast_image_capture_external_unsupported

            is VideoCaptureEvent.VideoCaptureExternalUnsupported ->
                StateAdapterR.string.toast_video_capture_external_unsupported

            is ImageCaptureEvent.SingleImageSaved,
            is ImageCaptureEvent.SequentialImageSaved ->
                StateAdapterR.string.toast_image_capture_success

            is ImageCaptureEvent.SingleImageCaptureError,
            is ImageCaptureEvent.SequentialImageCaptureError ->
                StateAdapterR.string.toast_capture_failure

            is VideoCaptureEvent.VideoSaved ->
                StateAdapterR.string.toast_video_capture_success

            is VideoCaptureEvent.VideoCaptureError ->
                StateAdapterR.string.toast_video_capture_failure

            else -> null
        }

        stringRes?.let { res ->
            val cookieInt = snackBarController.incrementAndGetSnackBarCount()
            val prefix = when (event) {
                is ImageCaptureEvent -> "Image"
                is VideoCaptureEvent -> "Video"
                else -> "Capture"
            }
            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = "$prefix-$cookieInt",
                    stringResource = res,
                    withDismissAction = true
                )
            )
        }
    }
}
