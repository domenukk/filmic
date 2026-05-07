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
import co.dmnk.filmic.ui.components.capture.debug.DebugOverlay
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
import co.dmnk.filmic.ui.uistate.SnackBarUiState
import co.dmnk.filmic.ui.uistate.capture.AudioUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureButtonUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.DebugUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.ImageWellUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.QuickSettingsUiState
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

private const val TAG = "ContentScreen"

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
    externalUris: List<android.net.Uri> = emptyList()
) {
    var exposureBias by remember { mutableStateOf(0) }
    var iso by remember { mutableStateOf(0) } // Index in list
    var focus by remember { mutableStateOf(0) }
    // Include Auto for Smart Exposure
    val isoValues = listOf("Auto", "100", "200", "400", "800", "1600", "3200")

    val filmRecipeState = rememberFilmRecipeState()

    var draggedLabel by remember { mutableStateOf<String?>(null) }
    var draggedValue by remember { mutableStateOf<String?>(null) }

    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    val exportLauncher = filmRecipeExportLauncher(filmRecipeState, context)
    val importLauncher = filmRecipeImportLauncher(filmRecipeState, context)
    val launcher = rawPickerLauncher(filmRecipeState, context)

    FilmRecipeEffect(
        temperature = filmRecipeState.temperature,
        tint = filmRecipeState.tint,
        shadowLift = filmRecipeState.shadowLift,
        highlightRolloff = filmRecipeState.highlightRolloff,
        clarity = filmRecipeState.clarity,
        grain = filmRecipeState.grain,
        vignetteAmount = filmRecipeState.vignetteAmount,
        saturation = filmRecipeState.saturation,
        contrast = filmRecipeState.contrast,
        filmStock = filmRecipeState.filmStock,
        hdrIntensity = filmRecipeState.hdrIntensity,
        curvesMidpoint = filmRecipeState.curvesMidpoint,
        lightLeakIntensity = filmRecipeState.lightLeakIntensity,
        halationAmount = filmRecipeState.halationAmount,
        denoiseChroma = filmRecipeState.denoiseChroma,
        sharpening = filmRecipeState.sharpening,
        denoiseLuma = filmRecipeState.denoiseLuma,
        facePriorityWeight = filmRecipeState.facePriorityWeight,
        grainRoughness = filmRecipeState.grainRoughness,
        grainColorCorrelation = filmRecipeState.grainColorCorrelation,
        chromaticAberrationAmount = filmRecipeState.chromaticAberrationAmount,
        lensDistortionAmount = filmRecipeState.lensDistortionAmount,
        logMode = filmRecipeState.logMode,

        iso = iso,
        exposureBias = exposureBias,
        isoValues = isoValues,
        cameraController = cameraController,
        peakingSensitivity = captureUiState.peakingSensitivity,
        peakingColor = captureUiState.peakingColor,
        zebraStripesEnabled = captureUiState.zebraStripesEnabled,
        context = context
    )

    // Handle external intent EditMedia raw loading
    LaunchedEffect(captureUiState.externalCaptureMode) {
        if (captureUiState.externalCaptureMode == ExternalCaptureMode.Standard ||
            captureUiState.externalCaptureMode == ExternalCaptureMode.EditMedia
        ) {
            val uri = externalUris.firstOrNull()
            if (uri != null) {
                scope.launch(Dispatchers.IO) {
                    try {
                        val inputStream = context.contentResolver.openInputStream(uri)
                        val byteArray = inputStream?.readBytes() ?: ByteArray(0)
                        inputStream?.close()

                        val options = BitmapFactory.Options()
                        options.inJustDecodeBounds = true
                        BitmapFactory.decodeByteArray(
                            byteArray,
                            0,
                            byteArray.size,
                            options
                        )
                        val width = if (options.outWidth > 0) options.outWidth else 4000
                        val height = if (options.outHeight > 0) options.outHeight else 3000

                        val byteBuffer = ByteBuffer.allocateDirect(byteArray.size)
                        byteBuffer.put(byteArray)

                        val resultBytes = FilmicEngine
                            .processExternalRawBytesNative(byteBuffer, width, height)

                        if (resultBytes != null && resultBytes.isNotEmpty()) {
                            val resultBitmap = BitmapFactory.decodeByteArray(
                                resultBytes,
                                0,
                                resultBytes.size
                            )
                            filmRecipeState.processedBitmap = resultBitmap
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to process external RAW", e)
                    }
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
        gridOverlay = {
            if (captureUiState.gridLinesEnabled) {
                co.dmnk.filmic.ui.components.capture.GridOverlay(it)
            }
        },
        hdrIndicator = { HdrIndicator(modifier = it, hdrUiState = captureUiState.hdrUiState) },
        flashModeIndicator = {
            FlashModeIndicator(
                modifier = it,
                flashModeUiState = captureUiState.flashModeUiState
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
            CaptureButtonContainer(
                captureUiState = captureUiState,
                quickSettingsController = quickSettingsController,
                captureController = captureController,
                onIncrementZoom = onIncrementZoom,
                zslEnabled = captureUiState.zslEnabled,
                hiResEnabled = captureUiState.hiResEnabled,
                burstCount = captureUiState.burstCount
            )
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
                showAnalogConfig = filmRecipeState.showAnalogConfig,
                onShowAnalogConfigChange = { filmRecipeState.showAnalogConfig = it },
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
                    iso = iso,
                    onIsoChange = { iso = it },
                    exposureCompensation = exposureBias,
                    onExposureCompensationChange = { exposureBias = it },
                    whiteBalance = filmRecipeState.temperature.toInt(),
                    onWhiteBalanceChange = { filmRecipeState.temperature = it.toFloat() },
                    focus = focus,
                    onFocusChange = {
                        focus = it
                        cameraController?.setManualFocus(focus.toFloat())
                    },
                    onMfToggled = { isMf ->
                        if (isMf) {
                            cameraController?.setManualFocus(focus.toFloat())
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
                currentRecordingState = captureUiState.videoRecordingState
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

    if (filmRecipeState.showAnalogConfig) {
        AnalogDialConfigurationBottomSheet(
            onDismiss = { filmRecipeState.showAnalogConfig = false },
            temperature = filmRecipeState.temperature,
            onTemperatureChange = { filmRecipeState.temperature = it },
            tint = filmRecipeState.tint,
            onTintChange = { filmRecipeState.tint = it },
            shadowLift = filmRecipeState.shadowLift,
            onShadowLiftChange = { filmRecipeState.shadowLift = it },
            highlightRolloff = filmRecipeState.highlightRolloff,
            onHighlightRolloffChange = { filmRecipeState.highlightRolloff = it },
            saturation = filmRecipeState.saturation,
            onSaturationChange = { filmRecipeState.saturation = it },
            contrast = filmRecipeState.contrast,
            onContrastChange = { filmRecipeState.contrast = it },
            clarity = filmRecipeState.clarity,
            onClarityChange = { filmRecipeState.clarity = it },
            grain = filmRecipeState.grain,
            onGrainChange = { filmRecipeState.grain = it },
            vignetteAmount = filmRecipeState.vignetteAmount,
            onVignetteAmountChange = { filmRecipeState.vignetteAmount = it },
            hdrIntensity = filmRecipeState.hdrIntensity,
            onHdrIntensityChange = { filmRecipeState.hdrIntensity = it },
            curvesMidpoint = filmRecipeState.curvesMidpoint,
            onCurvesMidpointChange = { filmRecipeState.curvesMidpoint = it },
            lightLeakIntensity = filmRecipeState.lightLeakIntensity,
            onLightLeakIntensityChange = { filmRecipeState.lightLeakIntensity = it },
            halationAmount = filmRecipeState.halationAmount,
            onHalationAmountChange = { filmRecipeState.halationAmount = it },
            denoiseChroma = filmRecipeState.denoiseChroma,
            onDenoiseChromaChange = { filmRecipeState.denoiseChroma = it },
            sharpening = filmRecipeState.sharpening,
            onSharpeningChange = { filmRecipeState.sharpening = it },
            denoiseLuma = filmRecipeState.denoiseLuma,
            onDenoiseLumaChange = { filmRecipeState.denoiseLuma = it },
            facePriorityWeight = filmRecipeState.facePriorityWeight,
            onFacePriorityWeightChange = { filmRecipeState.facePriorityWeight = it },
            grainRoughness = filmRecipeState.grainRoughness,
            onGrainRoughnessChange = { filmRecipeState.grainRoughness = it },
            grainColorCorrelation = filmRecipeState.grainColorCorrelation,
            onGrainColorCorrelationChange = { filmRecipeState.grainColorCorrelation = it },
            chromaticAberrationAmount = filmRecipeState.chromaticAberrationAmount,
            onChromaticAberrationAmountChange = { filmRecipeState.chromaticAberrationAmount = it },
            lensDistortionAmount = filmRecipeState.lensDistortionAmount,
            onLensDistortionAmountChange = { filmRecipeState.lensDistortionAmount = it },
            logMode = filmRecipeState.logMode,
            onLogModeChange = { filmRecipeState.logMode = it },
            filmStock = filmRecipeState.filmStock,
            onFilmStockChange = { filmRecipeState.filmStock = it },
            onSavePreset = { name: String ->
                onSaveFilmPreset(
                    FilmPreset(
                        name = name,
                        temperature = filmRecipeState.temperature,
                        tint = filmRecipeState.tint,
                        shadowLift = filmRecipeState.shadowLift,
                        highlightRolloff = filmRecipeState.highlightRolloff,
                        saturation = filmRecipeState.saturation,
                        contrast = filmRecipeState.contrast,
                        clarity = filmRecipeState.clarity,
                        denoiseChroma = filmRecipeState.denoiseChroma,
                        sharpening = filmRecipeState.sharpening,
                        denoiseLuma = filmRecipeState.denoiseLuma,
                        facePriorityWeight = filmRecipeState.facePriorityWeight,
                        grainRoughness = filmRecipeState.grainRoughness,
                        grainColorCorrelation = filmRecipeState.grainColorCorrelation,
                        chromaticAberrationAmount = filmRecipeState.chromaticAberrationAmount,
                        lensDistortionAmount = filmRecipeState.lensDistortionAmount,
                        grain = filmRecipeState.grain,
                        vignetteAmount = filmRecipeState.vignetteAmount,
                        hdrIntensity = filmRecipeState.hdrIntensity,
                        curvesMidpoint = filmRecipeState.curvesMidpoint,
                        lightLeakIntensity = filmRecipeState.lightLeakIntensity,
                        halationAmount = filmRecipeState.halationAmount,
                        filmStock = filmRecipeState.filmStock
                    )
                )
            },
            onLaunchRawPicker = {
                launcher.launch(arrayOf("image/*", "application/octet-stream", "application/dng"))
                filmRecipeState.showAnalogConfig = false
            },
            onExportRecipe = { exportLauncher.launch("my_recipe.json") },
            onImportRecipe = { importLauncher.launch(arrayOf("application/json")) }

        )
    }

    if (filmRecipeState.processedBitmap != null) {
        AlertDialog(
            onDismissRequest = { filmRecipeState.processedBitmap = null },
            confirmButton = {
                Button(onClick = { filmRecipeState.processedBitmap = null }) {
                    Text("Close")
                }
            },
            title = { Text("Processed Image") },
            text = {
                Image(
                    bitmap = filmRecipeState.processedBitmap!!.asImageBitmap(),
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
}

@Preview
@Composable
private fun ContentScreenPreview() {
    MaterialTheme {
        ContentScreen(
            captureUiState = FAKE_PREVIEW_UI_STATE_READY,
            screenFlashUiState = ScreenFlashUiState(),
            surfaceRequest = null,
            histogramData = FloatArray(256) { 0f }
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
            histogramData = FloatArray(256) { 0f }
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
            histogramData = FloatArray(256) { 0f }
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
            histogramData = FloatArray(256) { 0f }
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
            histogramData = FloatArray(256) { 0f }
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
            histogramData = FloatArray(256) { 0f }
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
        onCaptureImage = {
            runCaptureAction {
                if (hiResEnabled) {
                    captureController?.captureHiResBurst(burstCount, it)
                } else if (zslEnabled) {
                    captureController?.captureZslImage(it)
                } else {
                    captureController?.captureImage(it)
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
        exit = fadeOut(animationSpec = tween(delayMillis = 1_500))
    ) {
        ElapsedTimeText(
            modifier = Modifier.testTag(ELAPSED_TIME_TAG),
            elapsedTimeUiState = captureUiState.elapsedTimeUiState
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
        exit = fadeOut(animationSpec = tween(delayMillis = 1_500))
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
        exit = fadeOut(animationSpec = tween(delayMillis = 1_500))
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
                tint = if (showAnalogConfig) Color(0xFFE53935) else Color.White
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
