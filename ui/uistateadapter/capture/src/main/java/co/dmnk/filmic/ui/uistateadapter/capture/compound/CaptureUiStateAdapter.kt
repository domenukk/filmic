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
package co.dmnk.filmic.ui.uistateadapter.capture.compound

import co.dmnk.filmic.core.camera.CameraSystem
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.settings.ConstraintsRepository
import co.dmnk.filmic.ui.uistate.capture.AspectRatioUiState
import co.dmnk.filmic.ui.uistate.capture.AudioUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureButtonUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeUiState
import co.dmnk.filmic.ui.uistate.capture.ElapsedTimeUiState
import co.dmnk.filmic.ui.uistate.capture.FlashModeUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.FocusMeteringUiState
import co.dmnk.filmic.ui.uistate.capture.HdrUiState
import co.dmnk.filmic.ui.uistate.capture.ImageWellUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.StabilizationUiState
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import co.dmnk.filmic.ui.uistate.capture.ZoomControlUiState
import co.dmnk.filmic.ui.uistate.capture.ZoomUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import co.dmnk.filmic.ui.uistate.capture.compound.PreviewDisplayUiState
import co.dmnk.filmic.ui.uistate.capture.compound.QuickSettingsUiState
import co.dmnk.filmic.ui.uistateadapter.capture.from
import co.dmnk.filmic.ui.uistateadapter.capture.updateFrom
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull

/**
 * Creates a [Flow] of [CaptureUiState] by combining the latest values from various sources.
 *
 * This function acts as a central adapter to transform low-level camera and UI states into a
 * comprehensive [CaptureUiState] that the UI can directly observe and react to.
 *
 * @param cameraSystem The [CameraSystem] providing real-time camera state and settings.
 * @param constraintsRepository The [ConstraintsRepository] for accessing system-wide constraints.
 * @param trackedCaptureUiState A [MutableStateFlow] representing the user-interacted UI state that
 * needs to be tracked across recompositions (e.g., whether quick settings is open).
 * @param externalCaptureMode The [ExternalCaptureMode] influencing UI behavior based on how the
 * camera is launched (e.g., from an external intent).
 *
 * @return A [Flow] that emits a new [CaptureUiState] whenever any of its underlying
 * data sources change.
 */
fun captureUiState(
    cameraSystem: CameraSystem,
    constraintsRepository: ConstraintsRepository,
    trackedCaptureUiState: MutableStateFlow<TrackedCaptureUiState>,
    externalCaptureMode: ExternalCaptureMode
): Flow<CaptureUiState> {
    var flashModeUiState: FlashModeUiState? = null
    var focusMeteringUiState: FocusMeteringUiState? = null
    var flipLensUiState: FlipLensUiState? = null
    var aspectRatioUiState: AspectRatioUiState? = null
    var hdrUiState: HdrUiState? = null
    var captureModeUiState: CaptureModeUiState? = null
    var stabilizationUiState: StabilizationUiState? = null
    var audioUiState: AudioUiState? = null
    var elapsedTimeUiState: ElapsedTimeUiState? = null
    var captureButtonUiState: CaptureButtonUiState? = null
    var zoomUiState: ZoomUiState? = null
    var zoomControlUiState: ZoomControlUiState? = null
    var captureModeToggleUiState: CaptureModeToggleUiState? = null
    var imageWellUiState: ImageWellUiState? = null
    var screenFlashUiState: ScreenFlashUiState? = null
    var quickSettingsUiState: QuickSettingsUiState? = null

    return combine(
        cameraSystem.getCurrentSettings().filterNotNull(),
        constraintsRepository.systemConstraints.filterNotNull(),
        cameraSystem.getCurrentCameraState(),
        trackedCaptureUiState
    ) { cameraAppSettings, systemConstraints, cameraState, trackedUiState ->
        captureModeUiState = captureModeUiState?.updateFrom(
            systemConstraints,
            cameraAppSettings,
            externalCaptureMode
        ) ?: CaptureModeUiState.from(
            systemConstraints,
            cameraAppSettings,
            externalCaptureMode
        )
        flipLensUiState = flipLensUiState?.updateFrom(
            cameraAppSettings = cameraAppSettings,
            systemConstraints = systemConstraints
        ) ?: FlipLensUiState.from(cameraAppSettings, systemConstraints)

        aspectRatioUiState = aspectRatioUiState?.updateFrom(cameraAppSettings)
            ?: AspectRatioUiState.from(cameraAppSettings)

        hdrUiState = hdrUiState?.updateFrom(
            cameraAppSettings,
            systemConstraints,
            externalCaptureMode
        ) ?: HdrUiState.from(
            cameraAppSettings,
            systemConstraints,
            externalCaptureMode
        )

        flashModeUiState = flashModeUiState.let {
            it?.updateFrom(
                cameraAppSettings = cameraAppSettings,
                systemConstraints = systemConstraints,
                cameraState = cameraState
            )
                ?: FlashModeUiState.from(cameraAppSettings, systemConstraints)
        }
        focusMeteringUiState = focusMeteringUiState.let {
            it?.updateFrom(
                cameraState = cameraState
            )
                ?: FocusMeteringUiState.from(cameraState)
        }

        quickSettingsUiState = quickSettingsUiState?.updateFrom(
            captureModeUiState!!,
            flashModeUiState!!,
            flipLensUiState!!,
            cameraAppSettings,
            systemConstraints,
            aspectRatioUiState!!,
            hdrUiState!!,
            trackedUiState.isQuickSettingsOpen,
            trackedUiState.focusedQuickSetting,
            externalCaptureMode
        ) ?: QuickSettingsUiState.from(
            captureModeUiState!!,
            flashModeUiState!!,
            flipLensUiState!!,
            cameraAppSettings,
            systemConstraints,
            aspectRatioUiState!!,
            hdrUiState!!,
            trackedUiState.isQuickSettingsOpen,
            trackedUiState.focusedQuickSetting,
            externalCaptureMode
        )

        stabilizationUiState = stabilizationUiState?.updateFrom(
            cameraAppSettings,
            cameraState
        ) ?: StabilizationUiState.from(
            cameraAppSettings,
            cameraState
        )

        audioUiState = audioUiState?.updateFrom(
            cameraAppSettings,
            cameraState
        ) ?: AudioUiState.from(
            cameraAppSettings,
            cameraState
        )

        elapsedTimeUiState = elapsedTimeUiState?.updateFrom(
            cameraState
        ) ?: ElapsedTimeUiState.from(cameraState)

        captureButtonUiState = captureButtonUiState?.updateFrom(
            cameraAppSettings,
            cameraState,
            trackedUiState.isRecordingLocked
        ) ?: CaptureButtonUiState.from(
            cameraAppSettings,
            cameraState,
            trackedUiState.isRecordingLocked
        )

        zoomUiState = zoomUiState?.updateFrom(
            systemConstraints,
            cameraAppSettings.cameraLensFacing,
            cameraState
        ) ?: ZoomUiState.from(
            systemConstraints,
            cameraAppSettings.cameraLensFacing,
            cameraState
        )

        zoomControlUiState = zoomControlUiState?.updateFrom(
            trackedUiState.zoomAnimationTarget,
            systemConstraints,
            cameraAppSettings,
            cameraState
        ) ?: ZoomControlUiState.from(
            trackedUiState.zoomAnimationTarget,
            systemConstraints,
            cameraAppSettings,
            cameraState
        )

        captureModeToggleUiState = captureModeToggleUiState?.updateFrom(
            systemConstraints,
            cameraAppSettings,
            cameraState,
            externalCaptureMode
        ) ?: CaptureModeToggleUiState.from(
            systemConstraints,
            cameraAppSettings,
            cameraState,
            externalCaptureMode
        )

        imageWellUiState = imageWellUiState?.updateFrom(
            trackedUiState.recentCapturedMedia,
            cameraState.videoRecordingState
        ) ?: ImageWellUiState.from(
            trackedUiState.recentCapturedMedia,
            cameraState.videoRecordingState
        )

        screenFlashUiState = screenFlashUiState?.updateFrom(
            trackedUiState
        ) ?: ScreenFlashUiState.from(trackedUiState)

        CaptureUiState.Ready(
            externalCaptureMode = externalCaptureMode,
            videoRecordingState = cameraState.videoRecordingState,
            flipLensUiState = flipLensUiState,
            aspectRatioUiState = aspectRatioUiState,
            previewDisplayUiState = PreviewDisplayUiState(
                trackedUiState.lastBlinkTimeStamp,
                aspectRatioUiState
            ),
            quickSettingsUiState = quickSettingsUiState!!,
            sessionFirstFrameTimestamp = cameraState.sessionFirstFrameTimestamp,
            stabilizationUiState = stabilizationUiState!!,
            flashModeUiState = flashModeUiState,
            videoQuality = cameraState.videoQualityInfo.quality,
            audioUiState = audioUiState!!,
            elapsedTimeUiState = elapsedTimeUiState!!,
            captureButtonUiState = captureButtonUiState!!,
            zoomUiState = zoomUiState!!,
            zoomControlUiState = zoomControlUiState!!,
            captureModeToggleUiState = captureModeToggleUiState!!,
            hdrUiState = hdrUiState,
            focusMeteringUiState = focusMeteringUiState,
            imageWellUiState = imageWellUiState!!,
            showHistogram = cameraAppSettings.showHistogram,
            showLevel = cameraAppSettings.showLevel,
            zebraStripesEnabled = cameraAppSettings.zebraStripesEnabled,
            peakingSensitivity = cameraAppSettings.peakingSensitivity,
            peakingColor = cameraAppSettings.peakingColor,
            gridLinesEnabled = cameraAppSettings.gridLinesEnabled,
            zslEnabled = cameraAppSettings.zslEnabled,
            hiResEnabled = cameraAppSettings.hiResEnabled,
            burstCount = cameraAppSettings.burstCount,
            screenFlashUiState = screenFlashUiState!!,
            currentFocusDistance = cameraState.currentFocusDistance,
            filmRecipeUiState = trackedUiState.filmRecipeUiState,
            isCaptureInProgress = trackedUiState.isCaptureInProgress
        )
    }
}
