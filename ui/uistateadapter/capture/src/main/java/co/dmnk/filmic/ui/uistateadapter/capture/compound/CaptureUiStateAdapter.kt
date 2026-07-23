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
import co.dmnk.filmic.core.camera.VideoRecordingState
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
import java.util.concurrent.TimeUnit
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
 * @param timePrecision The precision to use for rounding the elapsed time of video recording.
 *
 * @return A [Flow] that emits a new [CaptureUiState] whenever any of its underlying
 * data sources change.
 */
fun captureUiState(
    cameraSystem: CameraSystem,
    constraintsRepository: ConstraintsRepository,
    trackedCaptureUiState: MutableStateFlow<TrackedCaptureUiState>,
    externalCaptureMode: ExternalCaptureMode,
    timePrecision: TimeUnit = TimeUnit.SECONDS
): Flow<CaptureUiState> {
    var flashModeUiState: FlashModeUiState? = null
    var focusMeteringUiState: FocusMeteringUiState? = null

    // Caches of the previously emitted sub-states, used to preserve referential identity when the
    // recomputed value is unchanged (see [memoize]).
    var captureModeUiStateCache: CaptureModeUiState? = null
    var flipLensUiStateCache: FlipLensUiState? = null
    var aspectRatioUiStateCache: AspectRatioUiState? = null
    var hdrUiStateCache: HdrUiState? = null
    var quickSettingsUiStateCache: QuickSettingsUiState? = null
    var stabilizationUiStateCache: StabilizationUiState? = null
    var audioUiStateCache: AudioUiState? = null
    var elapsedTimeUiStateCache: ElapsedTimeUiState? = null
    var captureButtonUiStateCache: CaptureButtonUiState? = null
    var zoomUiStateCache: ZoomUiState? = null
    var zoomControlUiStateCache: ZoomControlUiState? = null
    var captureModeToggleUiStateCache: CaptureModeToggleUiState? = null
    var imageWellUiStateCache: ImageWellUiState? = null
    var screenFlashUiStateCache: ScreenFlashUiState? = null

    return combine(
        cameraSystem.getCurrentSettings().filterNotNull(),
        constraintsRepository.systemConstraints.filterNotNull(),
        cameraSystem.getCurrentCameraState(),
        trackedCaptureUiState
    ) { cameraAppSettings, systemConstraints, cameraState, trackedUiState ->
        val videoRecordingState = cameraState.videoRecordingState
        val roundedVideoRecordingState =
            roundVideoRecordingState(videoRecordingState, timePrecision)
        val roundedCameraState = cameraState.copy(videoRecordingState = roundedVideoRecordingState)

        val captureModeUiState = memoize(
            captureModeUiStateCache,
            CaptureModeUiState.from(
                systemConstraints,
                cameraAppSettings,
                externalCaptureMode
            )
        ).also { captureModeUiStateCache = it }
        val flipLensUiState = memoize(
            flipLensUiStateCache,
            FlipLensUiState.from(
                cameraAppSettings,
                systemConstraints
            )
        ).also { flipLensUiStateCache = it }
        val aspectRatioUiState = memoize(
            aspectRatioUiStateCache,
            AspectRatioUiState.from(cameraAppSettings)
        ).also { aspectRatioUiStateCache = it }
        val hdrUiState = memoize(
            hdrUiStateCache,
            HdrUiState.from(
                cameraAppSettings,
                systemConstraints
            )
        ).also { hdrUiStateCache = it }

        flashModeUiState = flashModeUiState.let {
            it?.updateFrom(
                cameraAppSettings = cameraAppSettings,
                systemConstraints = systemConstraints,
                cameraState = roundedCameraState
            )
                ?: FlashModeUiState.from(cameraAppSettings, systemConstraints)
        }
        focusMeteringUiState = focusMeteringUiState.let {
            it?.updateFrom(
                cameraState = roundedCameraState
            )
                ?: FocusMeteringUiState.from(roundedCameraState)
        }

        val quickSettingsUiState = memoize(
            quickSettingsUiStateCache,
            QuickSettingsUiState.from(
                captureModeUiState,
                flashModeUiState,
                flipLensUiState,
                aspectRatioUiState,
                hdrUiState,
                trackedUiState.isQuickSettingsOpen,
                trackedUiState.focusedQuickSetting,
                cameraAppSettings.showHistogram,
                cameraAppSettings.showLevel
            )
        ).also { quickSettingsUiStateCache = it }
        val stabilizationUiState = memoize(
            stabilizationUiStateCache,
            StabilizationUiState.from(
                cameraAppSettings,
                roundedCameraState
            )
        ).also { stabilizationUiStateCache = it }
        val audioUiState = memoize(
            audioUiStateCache,
            AudioUiState.from(
                cameraAppSettings,
                roundedCameraState
            )
        ).also { audioUiStateCache = it }
        val elapsedTimeUiState = memoize(
            elapsedTimeUiStateCache,
            ElapsedTimeUiState.from(roundedCameraState)
        ).also { elapsedTimeUiStateCache = it }
        val captureButtonUiState = memoize(
            captureButtonUiStateCache,
            CaptureButtonUiState.from(
                cameraAppSettings,
                roundedCameraState,
                trackedUiState.isRecordingLocked
            )
        ).also { captureButtonUiStateCache = it }
        val zoomUiState = memoize(
            zoomUiStateCache,
            ZoomUiState.from(
                systemConstraints,
                cameraAppSettings.cameraLensFacing,
                roundedCameraState
            )
        ).also { zoomUiStateCache = it }
        val zoomControlUiState = memoize(
            zoomControlUiStateCache,
            ZoomControlUiState.from(
                trackedUiState.zoomAnimationTarget,
                systemConstraints,
                cameraAppSettings,
                roundedCameraState
            )
        ).also { zoomControlUiStateCache = it }
        val captureModeToggleUiState = memoize(
            captureModeToggleUiStateCache,
            CaptureModeToggleUiState.from(
                systemConstraints,
                cameraAppSettings,
                roundedCameraState,
                externalCaptureMode
            )
        ).also { captureModeToggleUiStateCache = it }
        val imageWellUiState = memoize(
            imageWellUiStateCache,
            ImageWellUiState.from(
                trackedUiState.recentCapturedMedia,
                roundedVideoRecordingState
            )
        ).also { imageWellUiStateCache = it }
        val screenFlashUiState = memoize(
            screenFlashUiStateCache,
            ScreenFlashUiState.from(trackedUiState)
        ).also { screenFlashUiStateCache = it }

        CaptureUiState.Ready(
            externalCaptureMode = externalCaptureMode,
            videoRecordingState = roundedVideoRecordingState,
            flipLensUiState = flipLensUiState,
            aspectRatioUiState = aspectRatioUiState,
            previewDisplayUiState = PreviewDisplayUiState(
                trackedUiState.lastBlinkTimeStamp,
                aspectRatioUiState
            ),
            quickSettingsUiState = quickSettingsUiState,
            sessionFirstFrameTimestamp = roundedCameraState.sessionFirstFrameTimestamp,
            stabilizationUiState = stabilizationUiState,
            flashModeUiState = flashModeUiState,
            videoQuality = roundedCameraState.videoQualityInfo.quality,
            audioUiState = audioUiState,
            elapsedTimeUiState = elapsedTimeUiState,
            captureButtonUiState = captureButtonUiState,
            zoomUiState = zoomUiState,
            zoomControlUiState = zoomControlUiState,
            captureModeToggleUiState = captureModeToggleUiState,
            hdrUiState = hdrUiState,
            focusMeteringUiState = focusMeteringUiState,
            imageWellUiState = imageWellUiState,
            screenFlashUiState = screenFlashUiState,
            showHistogram = cameraAppSettings.showHistogram,
            showLevel = cameraAppSettings.showLevel,
            filmRecipeUiState = trackedUiState.filmRecipeUiState
        )
    }
}

/**
 * Returns [previous] if it is structurally equal to [computed], otherwise returns [computed].
 *
 * Preserving referential identity for unchanged UI sub-states across emissions lets downstream
 * consumers (e.g. Compose) skip redundant work when only unrelated inputs have changed.
 */
private fun <T : Any> memoize(previous: T?, computed: T): T =
    previous?.takeIf { it == computed } ?: computed

/**
 * Rounds down the elapsed time of a [VideoRecordingState] to the given [timePrecision] to reduce UI recomposition frequency.
 */
internal fun roundVideoRecordingState(
    videoRecordingState: VideoRecordingState,
    timePrecision: TimeUnit
): VideoRecordingState {
    if (videoRecordingState !is VideoRecordingState.Active) return videoRecordingState

    val stepNanos = timePrecision.toNanos(1)
    val roundedNanos = (videoRecordingState.elapsedTimeNanos / stepNanos) * stepNanos

    return when (videoRecordingState) {
        is VideoRecordingState.Active.Recording -> videoRecordingState.copy(
            elapsedTimeNanos = roundedNanos
        )
        is VideoRecordingState.Active.Paused -> videoRecordingState.copy(
            elapsedTimeNanos = roundedNanos
        )
    }
}
