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
import android.os.Build
import android.util.Log
import android.util.Range
import androidx.camera.core.SurfaceRequest
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.filled.Nightlight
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.foundation.focusable
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.tracing.Trace
import com.google.accompanist.permissions.ExperimentalPermissionsApi
import com.google.accompanist.permissions.PermissionState
import com.google.accompanist.permissions.isGranted
import com.google.accompanist.permissions.rememberPermissionState
import com.google.jetpackcamera.core.camera.InitialRecordingSettings
import com.google.jetpackcamera.core.camera.VideoRecordingState
import com.google.jetpackcamera.model.CaptureEvent
import com.google.jetpackcamera.model.CaptureMode
import com.google.jetpackcamera.model.ExternalCaptureMode
import com.google.jetpackcamera.model.ImageCaptureEvent
import com.google.jetpackcamera.model.LensToZoom
import com.google.jetpackcamera.model.VideoCaptureEvent
import com.google.jetpackcamera.ui.components.capture.AmplitudeToggleButton
import com.google.jetpackcamera.ui.components.capture.CAPTURE_MODE_TOGGLE_BUTTON
import com.google.jetpackcamera.ui.components.capture.CaptureButton
import com.google.jetpackcamera.ui.components.capture.CaptureModeToggleButton
import com.google.jetpackcamera.ui.components.capture.ELAPSED_TIME_TAG
import com.google.jetpackcamera.ui.components.capture.ElapsedTimeText
import com.google.jetpackcamera.ui.components.capture.FLIP_CAMERA_BUTTON
import com.google.jetpackcamera.ui.components.capture.FlipCameraButton
import com.google.jetpackcamera.ui.components.capture.ImageWell
import com.google.jetpackcamera.ui.components.capture.ManualDial
import com.google.jetpackcamera.ui.components.capture.PauseResumeToggleButton
import com.google.jetpackcamera.ui.components.capture.PreviewDisplay
import com.google.jetpackcamera.ui.components.capture.PreviewLayout
import com.google.jetpackcamera.ui.components.capture.AnalogDialConfigurationBottomSheet
import androidx.compose.material3.Button
import com.google.jetpackcamera.settings.model.FilmPreset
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
import kotlinx.coroutines.flow.transformWhile
import kotlinx.coroutines.launch
import com.google.jetpackcamera.core.camera.FilmicEngine
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import android.graphics.ImageDecoder
import android.graphics.BitmapFactory
import android.graphics.Bitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.foundation.Image
import androidx.compose.material3.AlertDialog
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height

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
                cameraController = viewModel.cameraController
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
internal fun ContentScreen(
    captureUiState: CaptureUiState.Ready,
    screenFlashUiState: ScreenFlashUiState,
    surfaceRequest: SurfaceRequest?,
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
    cameraController: CameraController? = null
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
    var hdrIntensity by remember { mutableStateOf(0f) }
    var curvesMidpoint by remember { mutableStateOf(0.5f) }
    var lightLeakIntensity by remember { mutableStateOf(0f) }
    var halationAmount by remember { mutableStateOf(0f) }
    var showAnalogConfig by remember { mutableStateOf(false) }
    var gridEnabled by remember { mutableStateOf(true) }
    var peakingSensitivity by remember { mutableStateOf(0f) }
    var zebraStripesEnabled by remember { mutableStateOf(false) }
    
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
                            byteArray, 0, byteArray.size, options
                        )
                        val width = if (options.outWidth > 0) options.outWidth else 4000
                        val height = if (options.outHeight > 0) options.outHeight else 3000
                        
                        val byteBuffer = java.nio.ByteBuffer.allocateDirect(byteArray.size)
                        byteBuffer.put(byteArray)
                        
                        val resultBytes = com.google.jetpackcamera.core.camera.FilmicEngine
                            .processExternalRawBytesNative(byteBuffer, width, height)
                        
                        if (resultBytes != null && resultBytes.isNotEmpty() == true) {
                            val resultBitmap = BitmapFactory.decodeByteArray(
                                resultBytes, 0, resultBytes.size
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

    // Pipe directly down to Vulkan Global context asynchronously
    LaunchedEffect(temperature, tint, shadowLift, highlightRolloff, clarity, grain, vignetteAmount, hdrIntensity, curvesMidpoint, lightLeakIntensity, halationAmount) {
        try {
            com.google.jetpackcamera.core.camera.FilmicEngine.updateRecipe(
                com.google.jetpackcamera.core.camera.FilmRecipe(
                    temperature = temperature,
                    tint = tint,
                    shadowLift = shadowLift,
                    highlightRolloff = highlightRolloff,
                    clarity = clarity,
                    denoiseChroma = 1.0f,
                    vignetteAmount = vignetteAmount,
                    hdrIntensity = hdrIntensity,
                    curvesMidpoint = curvesMidpoint,
                    lightLeakIntensity = lightLeakIntensity,
                    halationAmount = halationAmount,
                    grainAmount = grain,
                    peakingSensitivity = peakingSensitivity,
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
        gridOverlay = { if (gridEnabled) com.google.jetpackcamera.ui.components.capture.GridOverlay(it) },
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
            PreviewDisplay(
                previewDisplayUiState = captureUiState.previewDisplayUiState,
                onFlipCamera = onFlipCamera,
                onTapToFocus = cameraController?.let { it::tapToFocus } ?: { _, _ -> },
                onScaleZoom = { onScaleZoom(it, LensToZoom.PRIMARY) },
                surfaceRequest = surfaceRequest,
                onRequestWindowColorMode = onRequestWindowColorMode,
                focusMeteringUiState = captureUiState.focusMeteringUiState
            )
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
            AnimatedVisibility(
                visible = (captureUiState.videoRecordingState !is VideoRecordingState.Active),
                enter = fadeIn(),
                exit = fadeOut(animationSpec = tween(delayMillis = 1_500))
            ) {
                androidx.compose.material3.IconButton(
                    onClick = { showAnalogConfig = !showAnalogConfig },
                    modifier = Modifier.testTag("CONFIGURE_ANALOG_PRESETS_BUTTON")
                ) {
                    androidx.compose.material3.Icon(
                        imageVector = androidx.compose.material.icons.Icons.Filled.Nightlight,
                        contentDescription = "Film Simulations",
                        tint = Color.White
                    )
                }
            }
        },
        audioToggleButton = {
            AmplitudeToggleButton(
                modifier = it,
                onToggleAudio = onToggleAudio,
                audioUiState = captureUiState.audioUiState
            )
        },
        captureModeToggle = {
            if (captureUiState.captureModeToggleUiState is CaptureModeToggleUiState.Available) {
                CaptureModeToggleButton(
                    uiState = captureUiState.captureModeToggleUiState
                        as CaptureModeToggleUiState.Available,

                    quickSettingsController = quickSettingsController,
                    snackBarController = snackBarController,
                    modifier = it.testTag(CAPTURE_MODE_TOGGLE_BUTTON)
                )
            }
        },
        quickSettingsOverlay = {
            quickSettingsController?.let { quickSettingsController ->
                QuickSettingsBottomSheet(
                    modifier = it,
                    quickSettingsUiState = captureUiState.quickSettingsUiState,
                    onNavigateToSettings = {
                        quickSettingsController.toggleQuickSettings()
                        onNavigateToSettings()
                    },
                    quickSettingsController = quickSettingsController
                )
            }
        },
        debugOverlay = { modifier, extraControls ->
            (debugUiState as? DebugUiState.Enabled)?.let { debugUiState ->
                debugController?.let { debugController ->
                    DebugOverlay(
                        modifier = modifier,
                        debugUiState = debugUiState,
                        onChangeZoomRatio = { f: Float -> onAbsoluteZoom(f, LensToZoom.PRIMARY) },
                        extraControls = extraControls.orEmpty(),
                        debugController = debugController
                    )
                }
            }
        },
        debugVisibilityWrapper = { content ->
            val uiState = debugUiState
            if (uiState !is DebugUiState.Enabled || !uiState.debugHidingComponents) {
                content()
            }
        },
        screenFlashOverlay = {
            // Screen flash overlay that stays on top of everything but invisible normally. This should
            // not be enabled based on whether screen flash is enabled because a previous image capture
            // may still be running after flash mode change and clear actions (e.g. brightness restore)
            // may need to be handled later. Compose smart recomposition should be able to optimize this
            // if the relevant states are no longer changing.
            ScreenFlashScreen(
                screenFlashUiState = screenFlashUiState,
                onInitialBrightnessCalculated = onClearUiScreenBrightness
            )
        },
        snackBar = { modifier, snackbarHostState ->
            if (snackBarUiState is SnackBarUiState.Enabled) {
                val snackBarData = snackBarUiState.snackBarQueue.peek()
                if (snackBarData != null) {
                    snackBarController?.let { snackBarController ->
                        TestableSnackbar(
                            modifier = modifier.testTag(snackBarData.testTag),
                            snackbarToShow = snackBarData,
                            snackbarHostState = snackbarHostState,
                            snackBarController = snackBarController
                        )
                    }
                }
            }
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
            highlightRolloff = highlightRolloff, onHighlightRolloffChange = { highlightRolloff = it },
            clarity = clarity, onClarityChange = { clarity = it },
            grain = grain, onGrainChange = { grain = it },
            vignetteAmount = vignetteAmount, onVignetteAmountChange = { vignetteAmount = it },
            hdrIntensity = hdrIntensity, onHdrIntensityChange = { hdrIntensity = it },
            curvesMidpoint = curvesMidpoint, onCurvesMidpointChange = { curvesMidpoint = it },
            lightLeakIntensity = lightLeakIntensity, onLightLeakIntensityChange = { lightLeakIntensity = it },
            halationAmount = halationAmount, onHalationAmountChange = { halationAmount = it },
            onSavePreset = { name: String ->
                onSaveFilmPreset(
                    FilmPreset(
                        name = name,
                        temperature = temperature,
                        tint = tint,
                        shadowLift = shadowLift,
                        highlightRolloff = highlightRolloff,
                        clarity = clarity,
                        grain = grain,
                        vignetteAmount = vignetteAmount,
                        hdrIntensity = hdrIntensity,
                        curvesMidpoint = curvesMidpoint,
                        lightLeakIntensity = lightLeakIntensity,
                        halationAmount = halationAmount
                    )
                )
            },
            onLaunchRawPicker = {
                 launcher.launch(arrayOf("image/*", "application/octet-stream", "application/dng"))
                 showAnalogConfig = false
            },
            peakingSensitivity = peakingSensitivity,
            onPeakingSensitivityChange = { peakingSensitivity = it },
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
        quickDialStrip = {},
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
            surfaceRequest = null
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
            surfaceRequest = null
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
            surfaceRequest = null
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
            surfaceRequest = null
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
            surfaceRequest = null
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
            surfaceRequest = null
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
