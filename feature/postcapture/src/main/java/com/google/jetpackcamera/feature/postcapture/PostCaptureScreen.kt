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
package com.google.jetpackcamera.feature.postcapture

import android.util.Log
import androidx.annotation.OptIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.media3.common.util.UnstableApi
import com.google.jetpackcamera.feature.postcapture.PostCaptureViewModel.PostCaptureEvent
import com.google.jetpackcamera.feature.postcapture.ui.DeleteCurrentMediaButton
import com.google.jetpackcamera.feature.postcapture.ui.ExitPostCaptureButton
import com.google.jetpackcamera.feature.postcapture.ui.MediaViewer
import com.google.jetpackcamera.feature.postcapture.ui.PostCaptureLayout
import com.google.jetpackcamera.feature.postcapture.ui.SaveCurrentMediaButton
import com.google.jetpackcamera.feature.postcapture.ui.ShareCurrentMediaButton
import com.google.jetpackcamera.feature.postcapture.utils.MediaSharing
import com.google.jetpackcamera.ui.components.capture.TestableSnackbar
import com.google.jetpackcamera.ui.controller.SnackBarController
import com.google.jetpackcamera.ui.uistate.SnackBarUiState
import com.google.jetpackcamera.ui.uistate.postcapture.DeleteButtonUiState
import com.google.jetpackcamera.ui.uistate.postcapture.MediaViewerUiState
import com.google.jetpackcamera.ui.uistate.postcapture.PostCaptureUiState
import com.google.jetpackcamera.ui.uistate.postcapture.ShareButtonUiState

private const val TAG = "PostCaptureScreen"

@OptIn(UnstableApi::class)
@Composable
fun PostCaptureScreen(
    onNavigateBack: () -> Unit,
    viewModel: PostCaptureViewModel = hiltViewModel()
) {
    Log.d(TAG, "PostCaptureScreen")

    val context = LocalContext.current

    LaunchedEffect(Unit) {
        for (event in viewModel.uiEvents) {
            when (event) {
                is PostCaptureEvent.ShareMedia -> {
                    MediaSharing.shareMedia(context, listOf(event.media))
                }
            }
        }
    }

    val uiState: PostCaptureUiState by viewModel.postCaptureUiState.collectAsState()
    val snackBarUiState: SnackBarUiState by viewModel.snackBarUiState.collectAsState()
    val filmRecipe by viewModel.filmRecipe.collectAsState()

    PostCaptureComponent(
        uiState = uiState,
        onNavigateBack = onNavigateBack,
        onDeleteMedia = viewModel::deleteCurrentMedia,
        onSaveMedia = viewModel::saveCurrentMedia,
        onShareCurrentMedia = viewModel::onShareCurrentMedia,
        onAudioToMidi = { viewModel.convertAudioToMidi() },
        onLoadVideo = viewModel::loadCurrentVideo,
        snackBarUiState = snackBarUiState,
        snackBarController = viewModel.snackBarController,
        filmRecipe = filmRecipe,
        onFilmRecipeChange = { newRecipe -> viewModel.updateFilmRecipe { newRecipe } }
    )
}

@OptIn(UnstableApi::class)
@Composable
fun PostCaptureComponent(
    uiState: PostCaptureUiState,
    onNavigateBack: () -> Unit,
    onSaveMedia: () -> Unit,
    onShareCurrentMedia: () -> Unit,
    onAudioToMidi: () -> Unit = {},
    onDeleteMedia: (onSuccessCallback: () -> Unit) -> Unit,
    onLoadVideo: () -> Unit,
    snackBarUiState: SnackBarUiState = SnackBarUiState.Disabled,
    snackBarController: SnackBarController? = null,
    filmRecipe: com.google.jetpackcamera.core.camera.FilmRecipe = com.google.jetpackcamera.core.camera.FilmRecipe(),
    onFilmRecipeChange: (com.google.jetpackcamera.core.camera.FilmRecipe) -> Unit = {}
) {
    when (uiState) {
        PostCaptureUiState.Loading -> {
            MediaViewer(
                modifier = Modifier,
                onLoadVideo = {},
                uiState = MediaViewerUiState.Loading
            )
        }

        is PostCaptureUiState.Ready -> {
            var showEditor by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }

            PostCaptureLayout(
                mediaSurface = {
                    MediaViewer(
                        modifier = it,
                        onLoadVideo = onLoadVideo,
                        uiState = uiState.viewerUiState
                    )
                },
                exitButton = {
                    ExitPostCaptureButton(
                        modifier = it,
                        onExitPostCapture = onNavigateBack
                    )
                },
                audioToMidiButton = {
                    com.google.jetpackcamera.feature.postcapture.ui.AudioToMidiButton(
                        onClick = onAudioToMidi,
                        modifier = it
                    )
                },
                saveButton = {
                    SaveCurrentMediaButton(modifier = it, onClick = onSaveMedia)
                },
                shareButton = {
                    if (uiState.shareButtonUiState is ShareButtonUiState.Ready) {
                        ShareCurrentMediaButton(
                            modifier = it,
                            onClick = onShareCurrentMedia
                        )
                    }
                },
                editButton = {
                    com.google.jetpackcamera.feature.postcapture.ui.EditCurrentMediaButton(
                        modifier = it,
                        onClick = { showEditor = true }
                    )
                },
                deleteButton = {
                    if (uiState.deleteButtonUiState is DeleteButtonUiState.Ready) {
                        DeleteCurrentMediaButton(
                            modifier = it,
                            onClick = { onDeleteMedia(onNavigateBack) }
                        )
                    }
                },
                snackBar = { modifier, snackbarHostState ->
                    if (snackBarUiState is SnackBarUiState.Enabled) {
                        val snackBarData = snackBarUiState.snackBarQueue.peek()
                        if (snackBarData != null) {
                            snackBarController?.let {
                                TestableSnackbar(
                                    modifier = modifier.testTag(snackBarData.testTag),
                                    snackbarToShow = snackBarData,
                                    snackbarHostState = snackbarHostState,
                                    snackBarController = snackBarController
                                )
                            }
                        }
                    }
                }
            )

            if (showEditor) {
                com.google.jetpackcamera.ui.components.capture.AnalogDialConfigurationBottomSheet(
                    onDismiss = { showEditor = false },
                    temperature = filmRecipe.temperature,
                    onTemperatureChange = { v -> onFilmRecipeChange(filmRecipe.copy(temperature = v)) },
                    tint = filmRecipe.tint,
                    onTintChange = { v -> onFilmRecipeChange(filmRecipe.copy(tint = v)) },
                    shadowLift = filmRecipe.shadowLift,
                    onShadowLiftChange = { v -> onFilmRecipeChange(filmRecipe.copy(shadowLift = v)) },
                    highlightRolloff = filmRecipe.highlightRolloff,
                    onHighlightRolloffChange = { v -> onFilmRecipeChange(filmRecipe.copy(highlightRolloff = v)) },
                    clarity = filmRecipe.clarity,
                    onClarityChange = { v -> onFilmRecipeChange(filmRecipe.copy(clarity = v)) },
                    grain = filmRecipe.grainAmount,
                    onGrainChange = { v -> onFilmRecipeChange(filmRecipe.copy(grainAmount = v)) },
                    vignetteAmount = filmRecipe.vignetteAmount,
                    onVignetteAmountChange = { v -> onFilmRecipeChange(filmRecipe.copy(vignetteAmount = v)) },
                    hdrIntensity = filmRecipe.hdrIntensity,
                    onHdrIntensityChange = { v -> onFilmRecipeChange(filmRecipe.copy(hdrIntensity = v)) },
                    curvesMidpoint = filmRecipe.curvesMidpoint,
                    onCurvesMidpointChange = { v -> onFilmRecipeChange(filmRecipe.copy(curvesMidpoint = v)) },
                    lightLeakIntensity = filmRecipe.lightLeakIntensity,
                    onLightLeakIntensityChange = { v -> onFilmRecipeChange(filmRecipe.copy(lightLeakIntensity = v)) },
                    halationAmount = filmRecipe.halationAmount,
                    onHalationAmountChange = { v -> onFilmRecipeChange(filmRecipe.copy(halationAmount = v)) },
                    onSavePreset = {},
                    onLaunchRawPicker = {}
                )
            }
        }
    }
}
