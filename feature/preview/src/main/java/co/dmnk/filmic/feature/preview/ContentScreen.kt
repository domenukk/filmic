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
package co.dmnk.filmic.feature.preview

import android.graphics.BitmapFactory
import android.util.Log
import androidx.camera.core.SurfaceRequest
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import co.dmnk.filmic.core.camera.FilmicEngine
import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.LensToZoom
import co.dmnk.filmic.settings.model.FilmPreset
import co.dmnk.filmic.ui.components.capture.AmplitudeToggleButton
import co.dmnk.filmic.ui.components.capture.AnalogDialConfigurationBottomSheet
import co.dmnk.filmic.ui.components.capture.CAPTURE_MODE_TOGGLE_BUTTON
import co.dmnk.filmic.ui.components.capture.CaptureButton
import co.dmnk.filmic.ui.components.capture.CaptureModeToggleButton
import co.dmnk.filmic.ui.components.capture.ELAPSED_TIME_TAG
import co.dmnk.filmic.ui.components.capture.ElapsedTimeText
import co.dmnk.filmic.ui.components.capture.FLIP_CAMERA_BUTTON
import co.dmnk.filmic.ui.components.capture.FlipCameraButton
import co.dmnk.filmic.ui.components.capture.HistogramOverlay
import co.dmnk.filmic.ui.components.capture.ImageWell
import co.dmnk.filmic.ui.components.capture.LevelOverlay
import co.dmnk.filmic.ui.components.capture.PauseResumeToggleButton
import co.dmnk.filmic.ui.components.capture.PreviewDisplay
import co.dmnk.filmic.ui.components.capture.PreviewLayout
import co.dmnk.filmic.ui.components.capture.R
import co.dmnk.filmic.ui.components.capture.ScreenFlashScreen
import co.dmnk.filmic.ui.components.capture.StabilizationIcon
import co.dmnk.filmic.ui.components.capture.TestableSnackbar
import co.dmnk.filmic.ui.components.capture.VIDEO_QUALITY_TAG
import co.dmnk.filmic.ui.components.capture.VideoQualityIcon
import co.dmnk.filmic.ui.components.capture.ZoomButtonRow
import co.dmnk.filmic.ui.components.capture.quicksettings.QuickSettingsBottomSheet
import co.dmnk.filmic.ui.components.capture.quicksettings.ui.FlashModeIndicator
import co.dmnk.filmic.ui.components.capture.quicksettings.ui.HdrIndicator
import co.dmnk.filmic.ui.components.capture.quicksettings.ui.ToggleQuickSettingsButton
import co.dmnk.filmic.ui.controller.CameraController
import co.dmnk.filmic.ui.controller.CaptureController
import co.dmnk.filmic.ui.controller.ImageWellController
import co.dmnk.filmic.ui.controller.ScreenFlashController
import co.dmnk.filmic.ui.controller.SnackBarController
import co.dmnk.filmic.ui.controller.debug.DebugController
import co.dmnk.filmic.ui.controller.quicksettings.QuickSettingsController
import co.dmnk.filmic.ui.controller.recipe.FilmRecipeController
import co.dmnk.filmic.ui.debug.DebugOverlay
import co.dmnk.filmic.ui.debug.DebugUiState
import co.dmnk.filmic.ui.uistate.SnackBarUiState
import co.dmnk.filmic.ui.uistate.capture.AudioUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureButtonUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.ImageWellUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.QuickSettingsUiState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

private const val TAG = "ContentScreen"
private const val HISTOGRAM_SIZE = 256
private const val FADE_OUT_DELAY_MS = 1_500
private const val DEFAULT_RAW_WIDTH = 4000
private const val DEFAULT_RAW_HEIGHT = 3000
private const val JPEG_QUALITY = 95
private const val DEBOUNCE_DELAY_MS = 100L
private val ANALOG_RED = Color(0xFFE53935)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ContentScreen(
    captureUiState: CaptureUiState.Ready,
    screenFlashUiState: ScreenFlashUiState,
    surfaceRequest: SurfaceRequest?,
    histogramData: FloatArray?,
    modifier: Modifier = Modifier,
    onNavigateToSettings: () -> Unit = {},
    screenFlashController: ScreenFlashController? = null,
    onAbsoluteZoom: (Float, LensToZoom) -> Unit = { _, _ -> },
    onScaleZoom: (Float, LensToZoom) -> Unit = { _, _ -> },
    onIncrementZoom: (Float, LensToZoom) -> Unit = { _, _ -> },
    onAnimateZoom: (Float, LensToZoom) -> Unit = { _, _ -> },
    onRequestWindowColorMode: (Int) -> Unit = {},
    onNavigatePostCapture: () -> Unit = {},
    onSaveFilmPreset: (FilmPreset) -> Unit = {},
    debugUiState: DebugUiState = DebugUiState.Disabled,
    snackBarUiState: SnackBarUiState = SnackBarUiState.Disabled,
    debugController: DebugController? = null,
    quickSettingsController: QuickSettingsController? = null,
    snackBarController: SnackBarController? = null,
    captureController: CaptureController? = null,
    imageWellController: ImageWellController? = null,
    cameraController: CameraController? = null,
    filmRecipeController: FilmRecipeController? = null,
    externalUris: List<android.net.Uri> = emptyList()
) {
    // Include Auto for Smart Exposure
    val isoValues = listOf("Auto", "100", "200", "400", "800", "1600", "3200")

    var draggedLabel by remember { mutableStateOf<String?>(null) }
    var draggedValue by remember { mutableStateOf<String?>(null) }

    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    val exportLauncher = filmRecipeExportLauncher(captureUiState.filmRecipeUiState, context)
    val importLauncher = filmRecipeImportLauncher(filmRecipeController, context)
    var cachedRawBytes by remember { mutableStateOf<ByteArray?>(null) }
    var cachedRawWidth by remember { mutableStateOf(DEFAULT_RAW_WIDTH) }
    var cachedRawHeight by remember { mutableStateOf(DEFAULT_RAW_HEIGHT) }

    val launcher = rawPickerLauncher(
        controller = filmRecipeController,
        onRawBytesLoaded = { bytes, width, height ->
            cachedRawBytes = bytes
            cachedRawWidth = width
            cachedRawHeight = height
        },
        context = context
    )

    val videoLauncher = videoPickerLauncher { videoUri ->
        val descriptor = co.dmnk.filmic.data.media.MediaDescriptor.Content.Video(
            uri = videoUri,
            thumbnail = null
        )
        imageWellController?.imageWellToRepository(descriptor)
        onNavigatePostCapture()
    }

    // Handle external intent EditMedia raw loading
    val editUri = externalUris.firstOrNull()
    LaunchedEffect(captureUiState.externalCaptureMode, editUri) {
        if (
            captureUiState.externalCaptureMode == ExternalCaptureMode.EditMedia &&
            editUri != null
        ) {
            kotlinx.coroutines.withContext(Dispatchers.IO) {
                try {
                    val byteArray = context.contentResolver.openInputStream(
                        editUri
                    )?.use { inputStream ->
                        inputStream.readBytes()
                    } ?: ByteArray(0)

                    if (byteArray.isNotEmpty()) {
                        val options = BitmapFactory.Options()
                        options.inJustDecodeBounds = true
                        BitmapFactory.decodeByteArray(byteArray, 0, byteArray.size, options)
                        cachedRawWidth = if (options.outWidth > 0) options.outWidth else DEFAULT_RAW_WIDTH
                        cachedRawHeight = if (options.outHeight > 0) options.outHeight else DEFAULT_RAW_HEIGHT
                        cachedRawBytes = byteArray
                    }
                } catch (e: Exception) {
                    Log.e(TAG, "Failed to load external RAW", e)
                }
            }
        }
    }

    LaunchedEffect(
        cachedRawBytes,
        captureUiState.filmRecipeUiState.copy(processedBitmap = null, showAnalogConfig = false)
    ) {
        val bytes = cachedRawBytes
        if (bytes != null) {
            kotlinx.coroutines.delay(DEBOUNCE_DELAY_MS) // debounce
            kotlinx.coroutines.withContext(Dispatchers.IO) {
                try {
                    val resultBytes = FilmicEngine
                        .processExternalRawBytes(bytes, cachedRawWidth, cachedRawHeight)

                    if (resultBytes != null && resultBytes.isNotEmpty()) {
                        val resultBitmap = BitmapFactory.decodeByteArray(
                            resultBytes,
                            0,
                            resultBytes.size
                        )
                        filmRecipeController?.setProcessedBitmap(resultBitmap)
                    }
                } catch (e: Exception) {
                    Log.e(TAG, "Failed to process external RAW", e)
                }
            }
        }
    }

    val onFlipCamera = {
        if (captureUiState.flipLensUiState is FlipLensUiState.Available) {
            quickSettingsController?.setLensFacing(
                (
                    captureUiState.flipLensUiState as FlipLensUiState.Available
                    )
                    .selectedLensFacing.flip()
            )
        }
    }

    val isAudioEnabled = remember(captureUiState) {
        captureUiState.audioUiState is AudioUiState.Enabled.On
    }
    val onToggleAudio: () -> Unit = remember(isAudioEnabled) {
        {
            captureController?.setAudioEnabled(!isAudioEnabled)
        }
    }

    val focusRequester = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        focusRequester.requestFocus()
    }

    LayoutWrapper(
        modifier = modifier
            .testTag("ContentScreen")
            .focusRequester(focusRequester)
            .focusable(),
        isCaptureInProgress = captureUiState.isCaptureInProgress,
        gridOverlay = {
            if (captureUiState.gridLinesEnabled) {
                co.dmnk.filmic.ui.components.capture.GridOverlay(it)
            }
        },
        hdrIndicator = { HdrIndicator(modifier = it, hdrUiState = captureUiState.hdrUiState) },
        flashModeIndicator = {
            FlashModeIndicator(
                modifier = it,
                flashModeUiStateProvider = { captureUiState.flashModeUiState }
            )
        },
        videoQualityIndicator = {
            VideoQualityIcon(
                captureUiState.videoQuality,
                Modifier.testTag(VIDEO_QUALITY_TAG)
            )
        },
        stabilizationIndicator = {
            StabilizationIcon(
                modifier = it,
                stabilizationUiState = captureUiState.stabilizationUiState
            )
        },

        viewfinder = {
            Box(contentAlignment = Alignment.Center) {
                val editBitmap = captureUiState.filmRecipeUiState.processedBitmap
                if (captureUiState.externalCaptureMode == ExternalCaptureMode.EditMedia &&
                    editBitmap != null
                ) {
                    Image(
                        bitmap = editBitmap.asImageBitmap(),
                        contentDescription = "Processed Image",
                        modifier = Modifier.fillMaxSize().testTag("EDIT_MEDIA_PREVIEW")
                    )
                } else {
                    PreviewDisplay(
                        previewDisplayUiState = captureUiState.previewDisplayUiState,
                        onFlipCamera = onFlipCamera,
                        onTapToFocus = cameraController?.let { it::tapToFocus } ?: { _, _ -> },
                        onScaleZoom = { onScaleZoom(it, LensToZoom.PRIMARY) },
                        surfaceRequest = surfaceRequest,
                        onRequestWindowColorMode = onRequestWindowColorMode,
                        focusMeteringUiState = captureUiState.focusMeteringUiState
                    )

                    NumericalOverlay(draggedLabel, draggedValue)
                }

                MonitoringToolStatusIndicators(
                    peakingSensitivity = captureUiState.peakingSensitivity,
                    zebraStripesEnabled = captureUiState.zebraStripesEnabled,
                    zslEnabled = captureUiState.zslEnabled,
                    hiResEnabled = captureUiState.hiResEnabled,
                    modifier = Modifier
                )

                val qsState = captureUiState.quickSettingsUiState as? QuickSettingsUiState.Available
                if (qsState?.showLevel == true) {
                    LevelOverlay()
                }

                if (qsState?.showHistogram == true) {
                    HistogramOverlay(
                        histogramData = histogramData,
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .padding(start = 16.dp, bottom = 32.dp)
                    )
                }
            }
        },
        captureButton = {
            if (captureUiState.externalCaptureMode == ExternalCaptureMode.EditMedia) {
                Button(
                    onClick = {
                        val bitmap = captureUiState.filmRecipeUiState.processedBitmap
                        if (bitmap != null) {
                            val values = android.content.ContentValues().apply {
                                put(
                                    android.provider.MediaStore.Images.Media.DISPLAY_NAME,
                                    "Edited_${System.currentTimeMillis()}.jpg"
                                )
                                put(
                                    android.provider.MediaStore.Images.Media.MIME_TYPE,
                                    "image/jpeg"
                                )
                            }
                            val uri = context.contentResolver.insert(
                                android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                                values
                            )
                            if (uri != null) {
                                context.contentResolver.openOutputStream(uri)?.use { stream ->
                                    bitmap.compress(
                                        android.graphics.Bitmap.CompressFormat.JPEG,
                                        JPEG_QUALITY,
                                        stream
                                    )
                                }
                                Log.d(TAG, "Saved edited image to $uri")
                                snackBarController?.addSnackBarData(
                                    co.dmnk.filmic.ui.uistate.SnackbarData(
                                        cookie = "SavedEdit",
                                        stringResource = R.string.photo_saved,
                                        withDismissAction = true
                                    )
                                )
                            }
                        }
                    },
                    modifier = Modifier.testTag("SAVE_EDIT_BUTTON")
                ) {
                    Text("Save")
                }
            } else {
                CaptureButtonContainer(
                    captureUiState = captureUiState,
                    quickSettingsController = quickSettingsController,
                    captureController = captureController,
                    onIncrementZoom = onIncrementZoom,
                    zslEnabled = captureUiState.zslEnabled,
                    hiResEnabled = captureUiState.hiResEnabled,
                    burstCount = captureUiState.burstCount
                )
            }
        },
        flipCameraButton = {
            FlipCameraContainer(onFlipCamera = onFlipCamera, captureUiState = captureUiState)
        },
        zoomLevelDisplay = {
            ZoomLevelContainer(captureUiState = captureUiState, onAnimateZoom = onAnimateZoom)
        },
        elapsedTimeDisplay = {
            ElapsedTimeContainer(captureUiState = captureUiState)
        },
        quickSettingsButton = {
            QuickSettingsButtonContainer(
                captureUiState = captureUiState,
                quickSettingsController = quickSettingsController
            )
        },
        filmSimulationButton = {
            FilmSimulationButtonContainer(
                showAnalogConfig = captureUiState.filmRecipeUiState.showAnalogConfig,
                onShowAnalogConfigChange = { filmRecipeController?.setShowAnalogConfig(it) },
                captureUiState = captureUiState
            )
        },
        audioToggleButton = {
            AmplitudeToggleButton(
                modifier = it,
                onToggleAudio = onToggleAudio,
                audioUiState = captureUiState.audioUiState
            )
        },
        captureModeToggle = {
            CaptureModeToggleContainer(
                captureUiState = captureUiState,
                quickSettingsController = quickSettingsController,
                snackBarController = snackBarController,
                modifier = it
            )
        },
        quickSettingsOverlay = {
            QuickSettingsOverlayContainer(
                captureUiState = captureUiState,
                quickSettingsController = quickSettingsController,
                onNavigateToSettings = onNavigateToSettings,
                modifier = it
            )
        },
        quickDialStrip = { modifier ->
            AnimatedVisibility(
                visible = (captureUiState.videoRecordingState !is VideoRecordingState.Active),
                enter = fadeIn(),
                exit = fadeOut()
            ) {
                co.dmnk.filmic.ui.components.capture.QuickDialStrip(
                    modifier = modifier,
                    iso = captureUiState.filmRecipeUiState.iso,
                    onIsoChange = { filmRecipeController?.setIso(it) },
                    exposureCompensation = captureUiState.filmRecipeUiState.exposureBias,
                    onExposureCompensationChange = { filmRecipeController?.setExposureBias(it) },
                    whiteBalance = captureUiState.filmRecipeUiState.temperature.toInt(),
                    onWhiteBalanceChange = { filmRecipeController?.setTemperature(it.toFloat()) },
                    focus = captureUiState.filmRecipeUiState.manualFocusDistance,
                    onFocusChange = {
                        filmRecipeController?.setManualFocusDistance(it)
                        cameraController?.setManualFocus(it.toFloat())
                    },
                    onMfToggled = { isMf ->
                        if (isMf) {
                            val currentFocus = captureUiState.currentFocusDistance
                            val defaultFocus = currentFocus?.let { diopters ->
                                (100f - (diopters * 10f)).toInt().coerceIn(0, 100)
                            } ?: captureUiState.filmRecipeUiState.manualFocusDistance
                            filmRecipeController?.setManualFocusDistance(defaultFocus)
                            cameraController?.setManualFocus(defaultFocus.toFloat())
                        } else {
                            cameraController?.setManualFocus(null)
                        }
                    },
                    onDialDrag = { label, value ->
                        draggedLabel = label
                        draggedValue = value
                    }
                )
            }
        },
        debugOverlay = { modifier, extraControls ->
            DebugOverlayContainer(
                modifier = modifier,
                debugUiState = debugUiState,
                debugController = debugController,
                onAbsoluteZoom = { f -> onAbsoluteZoom(f, LensToZoom.PRIMARY) },
                extraControls = extraControls
            )
        },
        debugVisibilityWrapper = { content ->
            val uiState = debugUiState
            if (uiState !is DebugUiState.Enabled || !uiState.debugHidingComponents) {
                content()
            }
        },
        screenFlashOverlay = {
            ScreenFlashOverlayContainer(
                screenFlashUiState = screenFlashUiState,
                onClearUiScreenBrightness = {
                    screenFlashController?.setClearUiScreenBrightness(
                        it
                    )
                }
            )
        },
        snackBar = { modifier, snackbarHostState ->
            SnackBarContainer(
                modifier = modifier,
                snackBarUiState = snackBarUiState,
                snackbarHostState = snackbarHostState,
                snackBarController = snackBarController
            )
        },
        pauseToggleButton = {
            PauseResumeToggleButton(
                onSetPause = captureController?.let { it::setPaused } ?: { _ -> },
                currentRecordingStateProvider = { captureUiState.videoRecordingState }
            )
        },
        imageWell = { modifier ->
            ImageWellContainer(
                modifier = modifier,
                captureUiState = captureUiState,
                imageWellController = imageWellController,
                onNavigatePostCapture = onNavigatePostCapture
            )
        }
    )

    val recipeUiState = captureUiState.filmRecipeUiState
    if (recipeUiState.showAnalogConfig) {
        AnalogDialConfigurationBottomSheet(
            onDismiss = { filmRecipeController?.setShowAnalogConfig(false) },
            temperature = recipeUiState.temperature,
            onTemperatureChange = { filmRecipeController?.setTemperature(it) },
            tint = recipeUiState.tint,
            onTintChange = { filmRecipeController?.setTint(it) },
            shadowLift = recipeUiState.shadowLift,
            onShadowLiftChange = { filmRecipeController?.setShadowLift(it) },
            highlightRolloff = recipeUiState.highlightRolloff,
            onHighlightRolloffChange = { filmRecipeController?.setHighlightRolloff(it) },
            saturation = recipeUiState.saturation,
            onSaturationChange = { filmRecipeController?.setSaturation(it) },
            contrast = recipeUiState.contrast,
            onContrastChange = { filmRecipeController?.setContrast(it) },
            clarity = recipeUiState.clarity,
            onClarityChange = { filmRecipeController?.setClarity(it) },
            grain = recipeUiState.grain,
            onGrainChange = { filmRecipeController?.setGrain(it) },
            vignetteAmount = recipeUiState.vignetteAmount,
            onVignetteAmountChange = { filmRecipeController?.setVignetteAmount(it) },
            hdrIntensity = recipeUiState.hdrIntensity,
            onHdrIntensityChange = { filmRecipeController?.setHdrIntensity(it) },
            curvesMidpoint = recipeUiState.curvesMidpoint,
            onCurvesMidpointChange = { filmRecipeController?.setCurvesMidpoint(it) },
            lightLeakIntensity = recipeUiState.lightLeakIntensity,
            onLightLeakIntensityChange = { filmRecipeController?.setLightLeakIntensity(it) },
            halationAmount = recipeUiState.halationAmount,
            onHalationAmountChange = { filmRecipeController?.setHalationAmount(it) },
            denoiseChroma = recipeUiState.denoiseChroma,
            onDenoiseChromaChange = { filmRecipeController?.setDenoiseChroma(it) },
            sharpening = recipeUiState.sharpening,
            onSharpeningChange = { filmRecipeController?.setSharpening(it) },
            denoiseLuma = recipeUiState.denoiseLuma,
            onDenoiseLumaChange = { filmRecipeController?.setDenoiseLuma(it) },
            facePriorityWeight = recipeUiState.facePriorityWeight,
            onFacePriorityWeightChange = { filmRecipeController?.setFacePriorityWeight(it) },
            grainRoughness = recipeUiState.grainRoughness,
            onGrainRoughnessChange = { filmRecipeController?.setGrainRoughness(it) },
            grainColorCorrelation = recipeUiState.grainColorCorrelation,
            onGrainColorCorrelationChange = { filmRecipeController?.setGrainColorCorrelation(it) },
            chromaticAberrationAmount = recipeUiState.chromaticAberrationAmount,
            onChromaticAberrationAmountChange = {
                filmRecipeController?.setChromaticAberrationAmount(it)
            },
            lensDistortionAmount = recipeUiState.lensDistortionAmount,
            onLensDistortionAmountChange = { filmRecipeController?.setLensDistortionAmount(it) },
            logMode = recipeUiState.logMode,
            onLogModeChange = { filmRecipeController?.setLogMode(it) },
            tonemapMode = recipeUiState.tonemapMode,
            onTonemapModeChange = { filmRecipeController?.setTonemapMode(it) },
            smartAwb = recipeUiState.smartAwb,
            onSmartAwbChange = { filmRecipeController?.setSmartAwb(it) },
            autoSmartMode = recipeUiState.autoSmartMode,
            onAutoSmartModeChange = { filmRecipeController?.setAutoSmartMode(it) },
            falseColorEnabled = recipeUiState.falseColorEnabled,
            onFalseColorEnabledChange = { filmRecipeController?.setFalseColorEnabled(it) },
            waveformEnabled = recipeUiState.waveformEnabled,
            onWaveformEnabledChange = { filmRecipeController?.setWaveformEnabled(it) },
            filmStock = recipeUiState.filmStock,
            onFilmStockChange = { filmRecipeController?.setFilmStock(it) },
            onSavePreset = { name: String ->
                onSaveFilmPreset(
                    FilmPreset(
                        name = name,
                        temperature = recipeUiState.temperature,
                        tint = recipeUiState.tint,
                        shadowLift = recipeUiState.shadowLift,
                        highlightRolloff = recipeUiState.highlightRolloff,
                        saturation = recipeUiState.saturation,
                        contrast = recipeUiState.contrast,
                        clarity = recipeUiState.clarity,
                        denoiseChroma = recipeUiState.denoiseChroma,
                        sharpening = recipeUiState.sharpening,
                        denoiseLuma = recipeUiState.denoiseLuma,
                        facePriorityWeight = recipeUiState.facePriorityWeight,
                        grainRoughness = recipeUiState.grainRoughness,
                        grainColorCorrelation = recipeUiState.grainColorCorrelation,
                        chromaticAberrationAmount = recipeUiState.chromaticAberrationAmount,
                        lensDistortionAmount = recipeUiState.lensDistortionAmount,
                        grain = recipeUiState.grain,
                        vignetteAmount = recipeUiState.vignetteAmount,
                        hdrIntensity = recipeUiState.hdrIntensity,
                        curvesMidpoint = recipeUiState.curvesMidpoint,
                        lightLeakIntensity = recipeUiState.lightLeakIntensity,
                        halationAmount = recipeUiState.halationAmount,
                        filmStock = recipeUiState.filmStock
                    )
                )
            },
            onLaunchRawPicker = {
                launcher.launch(arrayOf("image/*", "application/octet-stream", "application/dng"))
                filmRecipeController?.setShowAnalogConfig(false)
            },
            onLaunchVideoPicker = {
                videoLauncher.launch(arrayOf("video/*"))
                filmRecipeController?.setShowAnalogConfig(false)
            },
            onExportRecipe = { exportLauncher.launch("my_recipe.json") },
            onImportRecipe = { importLauncher.launch(arrayOf("application/json")) }

        )
    }

    val dialogBitmap = captureUiState.filmRecipeUiState.processedBitmap
    if (captureUiState.externalCaptureMode != ExternalCaptureMode.EditMedia &&
        dialogBitmap != null
    ) {
        AlertDialog(
            onDismissRequest = { filmRecipeController?.setProcessedBitmap(null) },
            confirmButton = {
                Button(onClick = { filmRecipeController?.setProcessedBitmap(null) }) {
                    Text("Close")
                }
            },
            title = { Text("Processed Image") },
            text = {
                Image(
                    bitmap = dialogBitmap.asImageBitmap(),
                    contentDescription = "Processed Image",
                    modifier = Modifier.fillMaxWidth()
                )
            }
        )
    }
}

@Composable
fun LoadingScreen(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .background(Color.Black),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        CircularProgressIndicator(modifier = Modifier.size(50.dp))
        Text(text = stringResource(R.string.camera_not_ready), color = Color.White)
    }
}

@Composable
fun LayoutWrapper(
    modifier: Modifier = Modifier,
    isCaptureInProgress: Boolean = false,
    gridOverlay: @Composable (modifier: Modifier) -> Unit,
    viewfinder: @Composable (modifier: Modifier) -> Unit,
    captureButton: @Composable (modifier: Modifier) -> Unit,
    flipCameraButton: @Composable (modifier: Modifier) -> Unit,
    zoomLevelDisplay: @Composable (modifier: Modifier) -> Unit,
    elapsedTimeDisplay: @Composable (modifier: Modifier) -> Unit,
    quickSettingsButton: @Composable (modifier: Modifier) -> Unit,
    filmSimulationButton: @Composable (modifier: Modifier) -> Unit,
    flashModeIndicator: @Composable (modifier: Modifier) -> Unit,
    hdrIndicator: @Composable (modifier: Modifier) -> Unit,
    videoQualityIndicator: @Composable (modifier: Modifier) -> Unit,
    stabilizationIndicator: @Composable (modifier: Modifier) -> Unit,
    pauseToggleButton: @Composable (modifier: Modifier) -> Unit,
    audioToggleButton: @Composable (modifier: Modifier) -> Unit,
    captureModeToggle: @Composable (modifier: Modifier) -> Unit,
    imageWell: @Composable (modifier: Modifier) -> Unit,
    quickSettingsOverlay: @Composable (modifier: Modifier) -> Unit,
    quickDialStrip: @Composable (modifier: Modifier) -> Unit,
    debugOverlay: @Composable (
        modifier: Modifier,
        extraButtons: Array<@Composable () -> Unit>?
    ) -> Unit,
    debugVisibilityWrapper: (@Composable (@Composable () -> Unit) -> Unit),
    screenFlashOverlay: @Composable (modifier: Modifier) -> Unit,
    snackBar: @Composable (modifier: Modifier, snackbarHostState: SnackbarHostState) -> Unit
) {
    PreviewLayout(
        modifier = modifier,
        gridOverlay = gridOverlay,
        viewfinder = viewfinder,
        captureButton = captureButton,
        imageWell = imageWell,
        flipCameraButton = flipCameraButton,
        zoomLevelDisplay = zoomLevelDisplay,
        elapsedTimeDisplay = elapsedTimeDisplay,
        quickSettingsButton = quickSettingsButton,
        filmSimulationButton = filmSimulationButton,
        captureModeToggle = captureModeToggle,
        quickSettingsOverlay = quickSettingsOverlay,
        quickDialStrip = quickDialStrip,
        indicatorRow = { modifier ->
            Row(
                modifier = modifier
                    .fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                flashModeIndicator(Modifier)
                hdrIndicator(Modifier)
                videoQualityIndicator(Modifier)
                stabilizationIndicator(Modifier)
            }
        },
        debugOverlay = { modifier ->
            debugOverlay(
                modifier,
                arrayOf(
                    { audioToggleButton(Modifier) },
                    { pauseToggleButton(Modifier) }
                )
            )
        },
        debugVisibilityWrapper = debugVisibilityWrapper,
        screenFlashOverlay = screenFlashOverlay,
        snackBar = snackBar
    )
    if (isCaptureInProgress) {
        Box(Modifier.testTag("CAPTURE_IN_PROGRESS").size(0.dp))
    }
}

@Preview
@Composable
private fun ContentScreenPreview() {
    MaterialTheme {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_READY,
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(HISTOGRAM_SIZE) { 0f }
        )
    }
}

@Preview
@Composable
private fun ContentScreen_Standard_Idle() {
    MaterialTheme(colorScheme = darkColorScheme()) {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_READY.copy(),
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(HISTOGRAM_SIZE) { 0f }
        )
    }
}

@Preview
@Composable
private fun ContentScreen_ImageOnly_Idle() {
    MaterialTheme(colorScheme = darkColorScheme()) {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_READY.copy(
                captureButtonUiState = CaptureButtonUiState.Enabled.Idle(CaptureMode.IMAGE_ONLY)
            ),
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(HISTOGRAM_SIZE) { 0f }
        )
    }
}

@Preview
@Composable
private fun ContentScreen_VideoOnly_Idle() {
    MaterialTheme(colorScheme = darkColorScheme()) {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_READY.copy(
                captureButtonUiState = CaptureButtonUiState.Enabled.Idle(CaptureMode.VIDEO_ONLY)
            ),
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(HISTOGRAM_SIZE) { 0f }
        )
    }
}

@Preview
@Composable
private fun ContentScreen_Standard_Recording() {
    MaterialTheme(colorScheme = darkColorScheme()) {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_PRESSED_RECORDING,
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(HISTOGRAM_SIZE) { 0f }
        )
    }
}

@Preview
@Composable
private fun ContentScreen_Locked_Recording() {
    MaterialTheme(colorScheme = darkColorScheme()) {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_LOCKED_RECORDING,
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(HISTOGRAM_SIZE) { 0f }
        )
    }
}

private val FAKE_PREVIEW_UI_STATE_READY = CaptureUiState.Ready(
    videoRecordingState = VideoRecordingState.Inactive(),
    externalCaptureMode = ExternalCaptureMode.Standard,
    captureModeToggleUiState = CaptureModeToggleUiState.Unavailable
)

private val FAKE_PREVIEW_UI_STATE_PRESSED_RECORDING = FAKE_PREVIEW_UI_STATE_READY.copy(
    videoRecordingState = VideoRecordingState.Active.Recording(0, 0.0, 0),
    captureButtonUiState = CaptureButtonUiState.Enabled.Recording.PressedRecording,
    audioUiState = AudioUiState.Enabled.On(1.0)
)

private val FAKE_PREVIEW_UI_STATE_LOCKED_RECORDING = FAKE_PREVIEW_UI_STATE_READY.copy(
    videoRecordingState = VideoRecordingState.Active.Recording(0, 0.0, 0),
    captureButtonUiState = CaptureButtonUiState.Enabled.Recording.LockedRecording,
    audioUiState = AudioUiState.Enabled.On(1.0)
)

@Composable
fun CaptureButtonContainer(
    captureUiState: CaptureUiState.Ready,
    quickSettingsController: QuickSettingsController?,
    captureController: CaptureController?,
    onIncrementZoom: (Float, LensToZoom) -> Unit,
    zslEnabled: Boolean,
    hiResEnabled: Boolean,
    burstCount: Int
) {
    fun runCaptureAction(action: () -> Unit) {
        if ((captureUiState.quickSettingsUiState as? QuickSettingsUiState.Available)
                ?.quickSettingsIsOpen == true
        ) {
            quickSettingsController?.toggleQuickSettings()
        }
        action()
    }
    CaptureButton(
        captureButtonUiState = captureUiState.captureButtonUiState,
        isQuickSettingsOpen = (
            captureUiState.quickSettingsUiState as?
                QuickSettingsUiState.Available
            )?.quickSettingsIsOpen ?: false,
        onCaptureImage = { contentResolver, timestampNs ->
            runCaptureAction {
                if (hiResEnabled) {
                    captureController?.captureHiResBurst(burstCount, contentResolver)
                } else if (zslEnabled) {
                    captureController?.captureZslImage(contentResolver, timestampNs)
                } else {
                    captureController?.captureImage(contentResolver)
                }
            }
        },
        onIncrementZoom = { targetZoom ->
            onIncrementZoom(targetZoom, LensToZoom.PRIMARY)
        },
        onStartVideoRecording = {
            runCaptureAction {
                captureController?.startVideoRecording()
            }
        },
        onStopVideoRecording = { captureController?.stopVideoRecording() },
        onLockVideoRecording = { isLocked ->
            captureController?.setLockedRecording(isLocked)
        }
    )
}

@Composable
fun FlipCameraContainer(onFlipCamera: () -> Unit, captureUiState: CaptureUiState.Ready) {
    FlipCameraButton(
        modifier = Modifier.testTag(FLIP_CAMERA_BUTTON),
        onClick = onFlipCamera,
        flipLensUiState = captureUiState.flipLensUiState,
        enabledCondition = when (val flipLensUiState = captureUiState.flipLensUiState) {
            is FlipLensUiState.Available -> flipLensUiState.availableLensFacings.size > 1
            FlipLensUiState.Unavailable -> false
        }
    )
}

@Composable
fun ZoomLevelContainer(
    captureUiState: CaptureUiState.Ready,
    onAnimateZoom: (Float, LensToZoom) -> Unit
) {
    Column(modifier = Modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        ZoomButtonRow(
            zoomControlUiState = captureUiState.zoomControlUiState,
            onChangeZoom = { targetZoom ->
                onAnimateZoom(targetZoom, LensToZoom.PRIMARY)
            }
        )
    }
}

@Composable
fun ElapsedTimeContainer(captureUiState: CaptureUiState.Ready) {
    AnimatedVisibility(
        visible = (captureUiState.videoRecordingState is VideoRecordingState.Active),
        enter = fadeIn(),
        exit = fadeOut(animationSpec = tween(delayMillis = FADE_OUT_DELAY_MS))
    ) {
        ElapsedTimeText(
            modifier = Modifier.testTag(ELAPSED_TIME_TAG),
            elapsedTimeUiStateProvider = { captureUiState.elapsedTimeUiState }
        )
    }
}

@Composable
fun QuickSettingsButtonContainer(
    captureUiState: CaptureUiState.Ready,
    quickSettingsController: QuickSettingsController?
) {
    AnimatedVisibility(
        visible = (captureUiState.videoRecordingState !is VideoRecordingState.Active),
        enter = fadeIn(),
        exit = fadeOut(animationSpec = tween(delayMillis = FADE_OUT_DELAY_MS))
    ) {
        quickSettingsController?.let { controller ->
            ToggleQuickSettingsButton(
                modifier = Modifier,
                isOpen = (
                    captureUiState.quickSettingsUiState
                        as? QuickSettingsUiState.Available
                    )?.quickSettingsIsOpen == true,
                quickSettingsController = controller
            )
        }
    }
}

@Composable
fun FilmSimulationButtonContainer(
    showAnalogConfig: Boolean,
    onShowAnalogConfigChange: (Boolean) -> Unit,
    captureUiState: CaptureUiState.Ready
) {
    AnimatedVisibility(
        visible = (captureUiState.videoRecordingState !is VideoRecordingState.Active),
        enter = fadeIn(),
        exit = fadeOut(animationSpec = tween(delayMillis = FADE_OUT_DELAY_MS))
    ) {
        androidx.compose.material3.IconButton(
            onClick = { onShowAnalogConfigChange(!showAnalogConfig) },
            modifier = Modifier.testTag("CONFIGURE_ANALOG_PRESETS_BUTTON")
        ) {
            androidx.compose.material3.Icon(
                painter = androidx.compose.ui.res.painterResource(
                    co.dmnk.filmic.ui.components.capture.R.drawable.ic_film_strip
                ),
                contentDescription = "Film Simulations",
                tint = if (showAnalogConfig) ANALOG_RED else Color.White
            )
        }
    }
}

@Composable
fun CaptureModeToggleContainer(
    captureUiState: CaptureUiState.Ready,
    quickSettingsController: QuickSettingsController?,
    snackBarController: SnackBarController?,
    modifier: Modifier = Modifier
) {
    if (captureUiState.captureModeToggleUiState is CaptureModeToggleUiState.Available) {
        CaptureModeToggleButton(
            uiState = captureUiState.captureModeToggleUiState
                as CaptureModeToggleUiState.Available,
            quickSettingsController = quickSettingsController,
            snackBarController = snackBarController,
            modifier = modifier.testTag(CAPTURE_MODE_TOGGLE_BUTTON)
        )
    }
}

@Composable
fun QuickSettingsOverlayContainer(
    captureUiState: CaptureUiState.Ready,
    quickSettingsController: QuickSettingsController?,
    onNavigateToSettings: () -> Unit,
    modifier: Modifier = Modifier
) {
    quickSettingsController?.let { controller ->
        QuickSettingsBottomSheet(
            modifier = modifier,
            quickSettingsUiState = captureUiState.quickSettingsUiState,
            onNavigateToSettings = {
                controller.toggleQuickSettings()
                onNavigateToSettings()
            },
            quickSettingsController = controller
        )
    }
}

@Composable
fun DebugOverlayContainer(
    modifier: Modifier,
    debugUiState: DebugUiState,
    debugController: DebugController?,
    onAbsoluteZoom: (Float) -> Unit,
    extraControls: Array<@Composable () -> Unit>?
) {
    (debugUiState as? DebugUiState.Enabled)?.let { state ->
        debugController?.let { controller ->
            DebugOverlay(
                modifier = modifier,
                debugUiState = state,
                onChangeZoomRatio = onAbsoluteZoom,
                extraControls = extraControls.orEmpty(),
                debugController = controller
            )
        }
    }
}

@Composable
fun ScreenFlashOverlayContainer(
    screenFlashUiState: ScreenFlashUiState,
    onClearUiScreenBrightness: (Float) -> Unit
) {
    ScreenFlashScreen(
        screenFlashUiState = screenFlashUiState,
        onInitialBrightnessCalculated = onClearUiScreenBrightness
    )
}

@Composable
fun SnackBarContainer(
    modifier: Modifier,
    snackBarUiState: SnackBarUiState,
    snackbarHostState: androidx.compose.material3.SnackbarHostState,
    snackBarController: SnackBarController?
) {
    if (snackBarUiState is SnackBarUiState.Enabled) {
        val snackBarData = snackBarUiState.snackBarQueue.peek()
        if (snackBarData != null) {
            snackBarController?.let { controller ->
                TestableSnackbar(
                    modifier = modifier.testTag(snackBarData.testTag),
                    snackbarToShow = snackBarData,
                    snackbarHostState = snackbarHostState,
                    snackBarController = controller
                )
            }
        }
    }
}

@Composable
fun ImageWellContainer(
    modifier: Modifier,
    captureUiState: CaptureUiState.Ready,
    imageWellController: ImageWellController?,
    onNavigatePostCapture: () -> Unit
) {
    val context = LocalContext.current
    if (captureUiState.externalCaptureMode == ExternalCaptureMode.Standard ||
        captureUiState.externalCaptureMode == ExternalCaptureMode.EditMedia
    ) {
        (captureUiState.imageWellUiState as? ImageWellUiState.Content)?.let { contentState ->
            ImageWell(
                modifier = modifier,
                imageWellUiState = contentState,
                onClick = {
                    val intent = android.content.Intent(
                        android.content.Intent.ACTION_VIEW
                    ).apply {
                        setDataAndType(contentState.mediaDescriptor.uri, "image/*")
                        addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    try {
                        context.startActivity(intent)
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to open gallery", e)
                        imageWellController?.imageWellToRepository(contentState.mediaDescriptor)
                        onNavigatePostCapture()
                    }
                }
            )
        }
    }
}
