/*
 * Copyright (C) 2025 The Android Open Source Project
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
package com.google.jetpackcamera.feature.preview

import android.Manifest
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import android.util.Log
import android.util.Range
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.tracing.Trace
import com.google.accompanist.permissions.ExperimentalPermissionsApi
import com.google.accompanist.permissions.PermissionState
import com.google.accompanist.permissions.isGranted
import com.google.accompanist.permissions.rememberPermissionState
import com.google.jetpackcamera.core.camera.FilmicEngine
import com.google.jetpackcamera.core.camera.InitialRecordingSettings
import com.google.jetpackcamera.core.camera.VideoRecordingState
import com.google.jetpackcamera.model.CaptureEvent
import com.google.jetpackcamera.model.CaptureMode
import com.google.jetpackcamera.model.ExternalCaptureMode
import com.google.jetpackcamera.model.ImageCaptureEvent
import com.google.jetpackcamera.model.LensToZoom
import com.google.jetpackcamera.model.VideoCaptureEvent
import com.google.jetpackcamera.settings.model.FilmPreset
import com.google.jetpackcamera.ui.components.capture.AmplitudeToggleButton
import com.google.jetpackcamera.ui.components.capture.AnalogDialConfigurationBottomSheet
import com.google.jetpackcamera.ui.components.capture.CAPTURE_MODE_TOGGLE_BUTTON
import com.google.jetpackcamera.ui.components.capture.CaptureButton
import com.google.jetpackcamera.ui.components.capture.CaptureModeToggleButton
import com.google.jetpackcamera.ui.components.capture.ELAPSED_TIME_TAG
import com.google.jetpackcamera.ui.components.capture.ElapsedTimeText
import com.google.jetpackcamera.ui.components.capture.FLIP_CAMERA_BUTTON
import com.google.jetpackcamera.ui.components.capture.FlipCameraButton
import com.google.jetpackcamera.ui.components.capture.HistogramOverlay
import com.google.jetpackcamera.ui.components.capture.ImageWell
import com.google.jetpackcamera.ui.components.capture.LevelOverlay
import com.google.jetpackcamera.ui.components.capture.PauseResumeToggleButton
import com.google.jetpackcamera.ui.components.capture.PreviewDisplay
import com.google.jetpackcamera.ui.components.capture.PreviewLayout
import com.google.jetpackcamera.ui.components.capture.R
import com.google.jetpackcamera.ui.components.capture.ScreenFlashScreen
import com.google.jetpackcamera.ui.components.capture.StabilizationIcon
import com.google.jetpackcamera.ui.components.capture.TestableSnackbar
import com.google.jetpackcamera.ui.components.capture.VIDEO_QUALITY_TAG
import com.google.jetpackcamera.ui.components.capture.VideoQualityIcon
import com.google.jetpackcamera.ui.components.capture.ZoomButtonRow
import com.google.jetpackcamera.ui.components.capture.ZoomStateManager
import com.google.jetpackcamera.ui.components.capture.debouncedOrientationFlow
import com.google.jetpackcamera.ui.components.capture.debug.DebugOverlay
import com.google.jetpackcamera.ui.components.capture.quicksettings.QuickSettingsBottomSheet
import com.google.jetpackcamera.ui.components.capture.quicksettings.ui.FlashModeIndicator
import com.google.jetpackcamera.ui.components.capture.quicksettings.ui.HdrIndicator
import com.google.jetpackcamera.ui.components.capture.quicksettings.ui.ToggleQuickSettingsButton
import com.google.jetpackcamera.ui.controller.CameraController
import com.google.jetpackcamera.ui.controller.CaptureController
import com.google.jetpackcamera.ui.controller.ImageWellController
import com.google.jetpackcamera.ui.controller.SnackBarController
import com.google.jetpackcamera.ui.controller.debug.DebugController
import com.google.jetpackcamera.ui.controller.quicksettings.QuickSettingsController
import com.google.jetpackcamera.ui.uistate.SnackBarUiState
import com.google.jetpackcamera.ui.uistate.capture.AudioUiState
import com.google.jetpackcamera.ui.uistate.capture.CaptureButtonUiState
import com.google.jetpackcamera.ui.uistate.capture.CaptureModeToggleUiState
import com.google.jetpackcamera.ui.uistate.capture.DebugUiState
import com.google.jetpackcamera.ui.uistate.capture.FlipLensUiState
import com.google.jetpackcamera.ui.uistate.capture.ImageWellUiState
import com.google.jetpackcamera.ui.uistate.capture.ScreenFlashUiState
import com.google.jetpackcamera.ui.uistate.capture.ZoomControlUiState
import com.google.jetpackcamera.ui.uistate.capture.ZoomUiState
import com.google.jetpackcamera.ui.uistate.capture.compound.CaptureUiState
import com.google.jetpackcamera.ui.uistate.capture.compound.QuickSettingsUiState
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.transformWhile
import kotlinx.coroutines.launch

private const val TAG = "PreviewScreen"

/**
 * Screen used for the Preview feature.
 */
@OptIn(ExperimentalPermissionsApi::class)
@Composable
fun PreviewScreen(
    onNavigateToSettings: () -> Unit,
    onNavigateToPostCapture: () -> Unit,
    onCaptureEvent: (CaptureEvent) -> Unit,
    modifier: Modifier = Modifier,
    onRequestWindowColorMode: (Int) -> Unit = {},
    onFirstFrameCaptureCompleted: () -> Unit = {},
    viewModel: PreviewViewModel = hiltViewModel()
) {
    Log.d(TAG, "PreviewScreen")

    val captureUiState: CaptureUiState by viewModel.captureUiState.collectAsState()
    val debugUiState: DebugUiState by viewModel.debugUiState.collectAsState()
    val snackBarUiState: SnackBarUiState by viewModel.snackBarUiState.collectAsState()

    val screenFlashUiState: ScreenFlashUiState
        by viewModel.screenFlash.screenFlashUiState.collectAsState()

    val surfaceRequest: SurfaceRequest?
        by viewModel.surfaceRequest.collectAsState()

    val histogramData: FloatArray?
        by viewModel.histogramData.collectAsState()

    LifecycleStartEffect(Unit) {
        viewModel.cameraController.startCamera()
        onStopOrDispose {
            viewModel.cameraController.stopCamera()
        }
    }

    val currentOnCaptureEvent by rememberUpdatedState(onCaptureEvent)
    LaunchedEffect(Unit) {
        for (event in viewModel.captureEvents) {
            currentOnCaptureEvent(event)
            if (event is ImageCaptureEvent.SingleImageCached ||
                event is VideoCaptureEvent.VideoCached
            ) {
                onNavigateToPostCapture()
            }
        }
    }

    val context = LocalContext.current

    if (Trace.isEnabled()) {
        LaunchedEffect(onFirstFrameCaptureCompleted) {
            snapshotFlow { captureUiState }
                .transformWhile {
                    var continueCollecting = true
                    (it as? CaptureUiState.Ready)?.let { ready ->
                        if (ready.sessionFirstFrameTimestamp > 0) {
                            emit(Unit)
                            continueCollecting = false
                        }
                    }
                    continueCollecting
                }.collect {
                    onFirstFrameCaptureCompleted()
                }
        }
    }

    when (val currentUiState = captureUiState) {
        is CaptureUiState.NotReady -> LoadingScreen()
        is CaptureUiState.Ready -> {
            var initialRecordingSettings by remember {
                mutableStateOf<InitialRecordingSettings?>(
                    null
                )
            }

            val context = LocalContext.current
            LaunchedEffect(Unit) {
                debouncedOrientationFlow(context).collect(
                    viewModel.cameraController::setDisplayRotation
                )
            }
            val scope = rememberCoroutineScope()
            val zoomStateManager = remember {
                // the initialZoomLevel must be fetched from the settings, not the cameraState.
                // since we want to reset the ZoomState on flip, the zoomstate of the cameraState
                // may not yet be congruent with the settings

                ZoomStateManager(
                    initialZoomLevel = (
                        currentUiState.zoomControlUiState as?
                            ZoomControlUiState.Enabled
                        )
                        ?.initialZoomRatio
                        ?: 1f,
                    zoomRange = (currentUiState.zoomUiState as? ZoomUiState.Enabled)
                        ?.primaryZoomRange
                        ?: Range(1f, 1f),
                    zoomController = viewModel.zoomController
                )
            }

            LaunchedEffect(
                (currentUiState.flipLensUiState as? FlipLensUiState.Available)
                    ?.selectedLensFacing
            ) {
                zoomStateManager.onChangeLens(
                    newInitialZoomLevel = (
                        currentUiState.zoomControlUiState as?
                            ZoomControlUiState.Enabled
                        )
                        ?.initialZoomRatio
                        ?: 1f,
                    newZoomRange = (currentUiState.zoomUiState as? ZoomUiState.Enabled)
                        ?.primaryZoomRange
                        ?: Range(1f, 1f)
                )
            }
            // todo(kc) handle reset certain values after video recording is complete
            LaunchedEffect(currentUiState.videoRecordingState) {
                with(currentUiState.videoRecordingState) {
                    when (this) {
                        is VideoRecordingState.Starting -> {
                            initialRecordingSettings = this.initialRecordingSettings
                        }

                        is VideoRecordingState.Inactive -> {
                            initialRecordingSettings?.let {
                                val oldPrimaryLensFacing = it.lensFacing
                                val oldZoomRatios = it.zoomRatios
                                val oldAudioEnabled = it.isAudioEnabled
                                Log.d(TAG, "reset pre recording settings")
                                viewModel.captureController.setAudioEnabled(oldAudioEnabled)
                                viewModel.quickSettingsController.setLensFacing(
                                    oldPrimaryLensFacing
                                )
                                zoomStateManager.apply {
                                    absoluteZoom(
                                        targetZoomLevel = oldZoomRatios[oldPrimaryLensFacing] ?: 1f,
                                        lensToZoom = LensToZoom.PRIMARY
                                    )
                                    absoluteZoom(
                                        targetZoomLevel = oldZoomRatios[oldPrimaryLensFacing.flip()]
                                            ?: 1f,
                                        lensToZoom = LensToZoom.SECONDARY
                                    )
                                }
                            }
                            initialRecordingSettings = null
                        }

                        is VideoRecordingState.Active -> {}
                    }
                }
            }

            ContentScreen(
                modifier = modifier,
                captureUiState = currentUiState,
                screenFlashUiState = screenFlashUiState,
                surfaceRequest = surfaceRequest,
                histogramData = histogramData,
                onNavigateToSettings = onNavigateToSettings,
                onClearUiScreenBrightness = viewModel.screenFlash::setClearUiScreenBrightness,
                onSaveFilmPreset = viewModel::saveFilmPreset,
                onAbsoluteZoom = { zoomRatio: Float, lensToZoom: LensToZoom ->
                    scope.launch {
                        zoomStateManager.absoluteZoom(
                            zoomRatio,
                            lensToZoom
                        )
                    }
                },
                onScaleZoom = { zoomRatio: Float, lensToZoom: LensToZoom ->
                    scope.launch {
                        zoomStateManager.scaleZoom(
                            zoomRatio,
                            lensToZoom
                        )
                    }
                },
                onAnimateZoom = { zoomRatio: Float, lensToZoom: LensToZoom ->
                    scope.launch {
                        zoomStateManager.animatedZoom(
                            targetZoomLevel = zoomRatio,
                            lensToZoom = lensToZoom
                        )
                    }
                },
                onIncrementZoom = { zoomRatio: Float, lensToZoom: LensToZoom ->
                    scope.launch {
                        zoomStateManager.incrementZoom(
                            zoomRatio,
                            lensToZoom
                        )
                    }
                },
                onRequestWindowColorMode = onRequestWindowColorMode,
                onNavigatePostCapture = onNavigateToPostCapture,
                debugUiState = debugUiState,
                snackBarUiState = snackBarUiState,
                debugController = viewModel.debugController,
                snackBarController = viewModel.snackBarController,
                quickSettingsController = viewModel.quickSettingsController,
                captureController = viewModel.captureController,
                imageWellController = viewModel.imageWellController,
                cameraController = viewModel.cameraController,
                externalUris = viewModel.externalUris
            )
            val readStoragePermission: PermissionState = rememberPermissionState(
                Manifest.permission.READ_EXTERNAL_STORAGE
            )

            LaunchedEffect(readStoragePermission.status) {
                if (Build.VERSION.SDK_INT > Build.VERSION_CODES.P ||
                    readStoragePermission.status.isGranted
                ) {
                    viewModel.imageWellController.updateLastCapturedMedia()
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ContentScreen(
    captureUiState: CaptureUiState.Ready,
    screenFlashUiState: ScreenFlashUiState,
    surfaceRequest: SurfaceRequest?,
    histogramData: FloatArray?,
    modifier: Modifier = Modifier,
    onNavigateToSettings: () -> Unit = {},
    onClearUiScreenBrightness: (Float) -> Unit = {},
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
    val isoValues = listOf("100", "200", "400", "800", "1600", "3200")

    // FilmRecipe Control States
    var temperature by remember { mutableStateOf(5500f) }
    var tint by remember { mutableStateOf(0f) }
    var shadowLift by remember { mutableStateOf(0f) }
    var highlightRolloff by remember { mutableStateOf(0f) }
    var clarity by remember { mutableStateOf(0f) }
    var grain by remember { mutableStateOf(0f) }
    var vignetteAmount by remember { mutableStateOf(0f) }
    var saturation by remember { mutableStateOf(1.0f) }
    var contrast by remember { mutableStateOf(1.0f) }
    var filmStock by remember { mutableStateOf("Standard") }
    var hdrIntensity by remember { mutableStateOf(0f) }
    var curvesMidpoint by remember { mutableStateOf(0.5f) }
    var lightLeakIntensity by remember { mutableStateOf(0f) }
    var halationAmount by remember { mutableStateOf(0f) }
    var showAnalogConfig by remember { mutableStateOf(false) }
    var gridEnabled by remember { mutableStateOf(true) }
    var peakingSensitivity by remember { mutableStateOf(0f) }
    var peakingColor by remember { mutableStateOf(0) }
    var zebraStripesEnabled by remember { mutableStateOf(false) }
    var zslEnabled by remember { mutableStateOf(true) }
    var hiResEnabled by remember { mutableStateOf(false) }
    var burstCount by remember { mutableStateOf(8) }

    var draggedLabel by remember { mutableStateOf<String?>(null) }
    var draggedValue by remember { mutableStateOf<String?>(null) }
    var processedBitmap by remember { mutableStateOf<Bitmap?>(null) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    val launcher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val inputStream = context.contentResolver.openInputStream(it)
                        val byteArray = inputStream?.readBytes() ?: ByteArray(0)
                        inputStream?.close()

                        val options = android.graphics.BitmapFactory.Options()
                        options.inJustDecodeBounds = true
                        android.graphics.BitmapFactory.decodeByteArray(
                            byteArray,
                            0,
                            byteArray.size,
                            options
                        )
                        val width = if (options.outWidth > 0) options.outWidth else 4000
                        val height = if (options.outHeight > 0) options.outHeight else 3000

                        val byteBuffer = java.nio.ByteBuffer.allocateDirect(byteArray.size)
                        byteBuffer.put(byteArray)

                        val resultBytes = com.google.jetpackcamera.core.camera.FilmicEngine
                            .processExternalRawBytesNative(byteBuffer, width, height)

                        if (resultBytes != null && resultBytes.isNotEmpty() == true) {
                            val resultBitmap = BitmapFactory.decodeByteArray(
                                resultBytes,
                                0,
                                resultBytes.size
                            )
                            processedBitmap = resultBitmap
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to process external RAW", e)
                    }
                }
            }
        }
    )

    val exportLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/json"),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val preset = FilmPreset(
                            name = "Exported Recipe",
                            temperature = temperature,
                            tint = tint,
                            shadowLift = shadowLift,
                            highlightRolloff = highlightRolloff,
                            saturation = saturation,
                            contrast = contrast,
                            clarity = clarity,
                            grain = grain,
                            vignetteAmount = vignetteAmount,
                            hdrIntensity = hdrIntensity,
                            curvesMidpoint = curvesMidpoint,
                            lightLeakIntensity = lightLeakIntensity,
                            halationAmount = halationAmount,
                            filmStock = filmStock
                        )
                        val json = com.google.jetpackcamera.core.camera.RecipeJsonSerializer
                            .toJson(preset)
                        context.contentResolver.openOutputStream(it)?.use { os ->
                            os.write(json.toByteArray())
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to export recipe", e)
                    }
                }
            }
        }
    )

    val importLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val json = context.contentResolver.openInputStream(it)
                            ?.bufferedReader()?.use { reader -> reader.readText() }
                        if (json != null) {
                            val preset = com.google.jetpackcamera.core.camera.RecipeJsonSerializer
                                .fromJson(json)
                            scope.launch(Dispatchers.Main) {
                                temperature = preset.temperature
                                tint = preset.tint
                                shadowLift = preset.shadowLift
                                highlightRolloff = preset.highlightRolloff
                                saturation = preset.saturation
                                contrast = preset.contrast
                                clarity = preset.clarity
                                grain = preset.grain
                                vignetteAmount = preset.vignetteAmount
                                hdrIntensity = preset.hdrIntensity
                                curvesMidpoint = preset.curvesMidpoint
                                lightLeakIntensity = preset.lightLeakIntensity
                                halationAmount = preset.halationAmount
                                filmStock = preset.filmStock
                            }
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to import recipe", e)
                    }
                }
            }
        }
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

                        val options = android.graphics.BitmapFactory.Options()
                        options.inJustDecodeBounds = true
                        android.graphics.BitmapFactory.decodeByteArray(
                            byteArray,
                            0,
                            byteArray.size,
                            options
                        )
                        val width = if (options.outWidth > 0) options.outWidth else 4000
                        val height = if (options.outHeight > 0) options.outHeight else 3000

                        val byteBuffer = java.nio.ByteBuffer.allocateDirect(byteArray.size)
                        byteBuffer.put(byteArray)

                        val resultBytes = com.google.jetpackcamera.core.camera.FilmicEngine
                            .processExternalRawBytesNative(byteBuffer, width, height)

                        if (resultBytes != null && resultBytes.isNotEmpty() == true) {
                            val resultBitmap = BitmapFactory.decodeByteArray(
                                resultBytes,
                                0,
                                resultBytes.size
                            )
                            processedBitmap = resultBitmap
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to process external RAW", e)
                    }
                }
            }
        }
    }

    // Handle Film Stock change (load corresponding LUT asset)
    LaunchedEffect(filmStock) {
        val assetPath = com.google.jetpackcamera.core.camera.RecipeLibrary
            .getLutAssetPath(filmStock)
        Log.d(TAG, "Loading LUT for stock: $filmStock from $assetPath")
        com.google.jetpackcamera.core.camera.FilmicEngine.loadLutFromAsset(context, assetPath)
    }

    // Pipe directly down to Vulkan Global context asynchronously
    LaunchedEffect(
        temperature, tint, shadowLift, highlightRolloff, saturation, contrast, clarity, grain,
        vignetteAmount, hdrIntensity, curvesMidpoint, lightLeakIntensity, halationAmount,
        iso, exposureBias, filmStock, peakingSensitivity, peakingColor, zebraStripesEnabled
    ) {
        try {
            com.google.jetpackcamera.core.camera.FilmicEngine.updateRecipe(
                com.google.jetpackcamera.core.camera.FilmRecipe(
                    temperature = temperature,
                    tint = tint,
                    shadowLift = shadowLift,
                    highlightRolloff = highlightRolloff,
                    saturation = saturation,
                    contrast = contrast,
                    clarity = clarity,
                    denoiseChroma = 1.0f,
                    vignetteAmount = vignetteAmount,
                    hdrIntensity = hdrIntensity,
                    curvesMidpoint = curvesMidpoint,
                    lightLeakIntensity = lightLeakIntensity,
                    halationAmount = halationAmount,
                    grainAmount = grain,
                    iso = isoValues[iso].toIntOrNull() ?: 400,
                    exposureCompensation = exposureBias / 3f,
                    filmStock = filmStock,
                    peakingSensitivity = peakingSensitivity,
                    peakingColor = peakingColor,
                    zebraStripesEnabled = zebraStripesEnabled
                )
            )
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "Native updateRecipe failed: not linked")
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
            if (gridEnabled) com.google.jetpackcamera.ui.components.capture.GridOverlay(it)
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

                // Numerical Overlay for Manual Adjustments
                AnimatedVisibility(
                    visible = draggedLabel != null,
                    enter = fadeIn(),
                    exit = fadeOut()
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .background(Color.Black.copy(alpha = 0.4f), RoundedCornerShape(8.dp))
                            .padding(horizontal = 24.dp, vertical = 12.dp)
                    ) {
                        Text(
                            text = draggedLabel?.uppercase() ?: "",
                            color = Color.White.copy(alpha = 0.7f),
                            fontSize = 12.sp,
                            fontFamily = FontFamily.Monospace,
                            letterSpacing = 2.sp
                        )
                        Text(
                            text = draggedValue ?: "",
                            color = Color.White,
                            fontSize = 48.sp,
                            fontFamily = FontFamily.Monospace,
                            fontWeight = androidx.compose.ui.text.font.FontWeight.Bold
                        )
                    }
                }

                // Monitoring Tool Status Indicators
                Box(
                    modifier = Modifier.fillMaxSize().padding(16.dp),
                    contentAlignment = Alignment.TopEnd
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (peakingSensitivity > 0) {
                            StatusTag(
                                text = "PEAK",
                                color = Color(0xFFE53935)
                            )
                        }
                        if (zebraStripesEnabled) {
                            StatusTag(text = "ZEBRA", color = Color.White)
                        }
                        if (zslEnabled) {
                            StatusTag(text = "ZSL", color = Color.Green)
                        }
                        if (hiResEnabled) {
                            StatusTag(text = "HI-RES", color = Color.Cyan)
                        }
                    }
                }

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
                        captureController?.captureImage(it)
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
                    captureController?.setLockedRecording(
                        isLocked
                    )
                }
            )
        },
        flipCameraButton = {
            FlipCameraButton(
                modifier = Modifier.testTag(FLIP_CAMERA_BUTTON),
                onClick = onFlipCamera,
                flipLensUiState = captureUiState.flipLensUiState,
                // enable only when phone has front and rear camera
                enabledCondition = when (val flipLensUiState = captureUiState.flipLensUiState) {
                    is FlipLensUiState.Available -> flipLensUiState.availableLensFacings.size > 1
                    FlipLensUiState.Unavailable -> false
                }
            )
        },
        zoomLevelDisplay = {
            ZoomButtonRow(
                zoomControlUiState = captureUiState.zoomControlUiState,
                onChangeZoom = { targetZoom ->
                    onAnimateZoom(targetZoom, LensToZoom.PRIMARY)
                }
            )
        },
        elapsedTimeDisplay = {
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
        },
        quickSettingsButton = {
            AnimatedVisibility(
                visible = (captureUiState.videoRecordingState !is VideoRecordingState.Active),
                enter = fadeIn(),
                exit = fadeOut(animationSpec = tween(delayMillis = 1_500))
            ) {
                quickSettingsController?.let { quickSettingsController ->
                    ToggleQuickSettingsButton(
                        modifier = it,
                        isOpen = (
                            captureUiState.quickSettingsUiState
                                as? QuickSettingsUiState.Available
                            )?.quickSettingsIsOpen == true,
                        quickSettingsController = quickSettingsController

                    )
                }
            }
        },
        filmSimulationButton = {
            FilmSimulationButtonContainer(
                showAnalogConfig = showAnalogConfig,
                onShowAnalogConfigChange = { showAnalogConfig = it },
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
                com.google.jetpackcamera.ui.components.capture.QuickDialStrip(
                    modifier = modifier,
                    iso = iso,
                    onIsoChange = { iso = it },
                    exposureCompensation = exposureBias,
                    onExposureCompensationChange = { exposureBias = it },
                    whiteBalance = temperature.toInt(),
                    onWhiteBalanceChange = { temperature = it.toFloat() },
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
                onClearUiScreenBrightness = onClearUiScreenBrightness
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
            if (captureUiState.externalCaptureMode == ExternalCaptureMode.Standard) {
                (captureUiState.imageWellUiState as? ImageWellUiState.Content)?.let {
                    ImageWell(
                        modifier = modifier,
                        imageWellUiState = it,
                        onClick = {
                            imageWellController?.imageWellToRepository(it.mediaDescriptor)
                            onNavigatePostCapture()
                        }
                    )
                }
            }
        }
    )

    if (showAnalogConfig) {
        AnalogDialConfigurationBottomSheet(
            onDismiss = { showAnalogConfig = false },
            temperature = temperature, onTemperatureChange = { temperature = it },
            tint = tint, onTintChange = { tint = it },
            shadowLift = shadowLift, onShadowLiftChange = { shadowLift = it },
            highlightRolloff = highlightRolloff,
            onHighlightRolloffChange = { highlightRolloff = it },
            saturation = saturation, onSaturationChange = { saturation = it },
            contrast = contrast, onContrastChange = { contrast = it },
            clarity = clarity, onClarityChange = { clarity = it },
            grain = grain, onGrainChange = { grain = it },
            vignetteAmount = vignetteAmount, onVignetteAmountChange = { vignetteAmount = it },
            hdrIntensity = hdrIntensity, onHdrIntensityChange = { hdrIntensity = it },
            curvesMidpoint = curvesMidpoint, onCurvesMidpointChange = { curvesMidpoint = it },
            lightLeakIntensity = lightLeakIntensity,
            onLightLeakIntensityChange = { lightLeakIntensity = it },
            halationAmount = halationAmount, onHalationAmountChange = { halationAmount = it },
            filmStock = filmStock, onFilmStockChange = { filmStock = it },
            onSavePreset = { name: String ->
                onSaveFilmPreset(
                    FilmPreset(
                        name = name,
                        temperature = temperature,
                        tint = tint,
                        shadowLift = shadowLift,
                        highlightRolloff = highlightRolloff,
                        saturation = saturation,
                        contrast = contrast,
                        clarity = clarity,
                        grain = grain,
                        vignetteAmount = vignetteAmount,
                        hdrIntensity = hdrIntensity,
                        curvesMidpoint = curvesMidpoint,
                        lightLeakIntensity = lightLeakIntensity,
                        halationAmount = halationAmount,
                        filmStock = filmStock
                    )
                )
            },
            onLaunchRawPicker = {
                launcher.launch(arrayOf("image/*", "application/octet-stream", "application/dng"))
                showAnalogConfig = false
            },
            onExportRecipe = { exportLauncher.launch("my_recipe.json") },
            onImportRecipe = { importLauncher.launch(arrayOf("application/json")) },
            gridEnabled = gridEnabled,
            onGridEnabledChange = { gridEnabled = it },
            zslEnabled = zslEnabled,
            onZslEnabledChange = { zslEnabled = it },
            hiResEnabled = hiResEnabled,
            onHiResEnabledChange = { hiResEnabled = it },
            burstCount = burstCount,
            onBurstCountChange = { burstCount = it },
            peakingSensitivity = peakingSensitivity,
            onPeakingSensitivityChange = { peakingSensitivity = it },
            peakingColor = peakingColor,
            onPeakingColorChange = { peakingColor = it },
            zebraStripesEnabled = zebraStripesEnabled,
            onZebraStripesEnabledChange = { zebraStripesEnabled = it }
        )
    }

    if (processedBitmap != null) {
        AlertDialog(
            onDismissRequest = { processedBitmap = null },
            confirmButton = {
                Button(onClick = { processedBitmap = null }) {
                    Text("Close")
                }
            },
            title = { Text("Processed Image") },
            text = {
                Image(
                    bitmap = processedBitmap!!.asImageBitmap(),
                    contentDescription = "Processed Image",
                    modifier = Modifier.fillMaxWidth()
                )
            }
        )
    }
}

@Composable
private fun LoadingScreen(modifier: Modifier = Modifier) {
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
private fun LayoutWrapper(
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
private fun CaptureButtonContainer(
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
private fun FlipCameraContainer(onFlipCamera: () -> Unit, captureUiState: CaptureUiState.Ready) {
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
private fun ZoomLevelContainer(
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
private fun ElapsedTimeContainer(captureUiState: CaptureUiState.Ready) {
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
private fun QuickSettingsButtonContainer(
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
private fun FilmSimulationButtonContainer(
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
                    com.google.jetpackcamera.ui.components.capture.R.drawable.ic_nightlight_filled
                ),
                contentDescription = "Film Simulations",
                tint = if (showAnalogConfig) Color(0xFFE53935) else Color.White
            )
        }
    }
}

@Composable
private fun CaptureModeToggleContainer(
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
private fun QuickSettingsOverlayContainer(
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
private fun DebugOverlayContainer(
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
private fun ScreenFlashOverlayContainer(
    screenFlashUiState: ScreenFlashUiState,
    onClearUiScreenBrightness: (Float) -> Unit
) {
    ScreenFlashScreen(
        screenFlashUiState = screenFlashUiState,
        onInitialBrightnessCalculated = onClearUiScreenBrightness
    )
}

@Composable
private fun SnackBarContainer(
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
private fun ImageWellContainer(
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

@Composable
private fun StatusTag(text: String, color: Color) {
    androidx.compose.foundation.layout.Box(
        modifier = Modifier
            .background(
                Color.Black.copy(alpha = 0.4f),
                androidx.compose.foundation.shape.RoundedCornerShape(4.dp)
            )
            .padding(horizontal = 6.dp, vertical = 2.dp)
    ) {
        Text(
            text = text,
            color = color,
            fontSize = androidx.compose.ui.unit.TextUnit(
                10f,
                androidx.compose.ui.unit.TextUnitType.Sp
            ),
            fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace,
            fontWeight = androidx.compose.ui.text.font.FontWeight.Bold
        )
    }
}
