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
package co.dmnk.filmic.ui.uistate.capture.compound

import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.ui.uistate.capture.AspectRatioUiState
import co.dmnk.filmic.ui.uistate.capture.AudioUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureButtonUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.ElapsedTimeUiState
import co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
import co.dmnk.filmic.ui.uistate.capture.FlashModeUiState
import co.dmnk.filmic.ui.uistate.capture.FlipLensUiState
import co.dmnk.filmic.ui.uistate.capture.FocusMeteringUiState
import co.dmnk.filmic.ui.uistate.capture.HdrUiState
import co.dmnk.filmic.ui.uistate.capture.ImageWellUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.StabilizationUiState
import co.dmnk.filmic.ui.uistate.capture.ZoomControlUiState
import co.dmnk.filmic.ui.uistate.capture.ZoomUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Test

class CaptureUiStateTest {

    @Test
    fun notReadyState_isSingleton() {
        val state1 = CaptureUiState.NotReady
        val state2 = CaptureUiState.NotReady
        assertEquals(state1, state2)
    }

    @Test
    fun readyState_hasCorrectDefaults() {
        val state = CaptureUiState.Ready()

        assertEquals(VideoRecordingState.Inactive(), state.videoRecordingState)
        assertEquals(QuickSettingsUiState.Unavailable, state.quickSettingsUiState)
        assertEquals(AspectRatioUiState.Unavailable, state.aspectRatioUiState)
        assertEquals(FlipLensUiState.Unavailable, state.flipLensUiState)
        assertEquals(
            PreviewDisplayUiState(aspectRatioUiState = AspectRatioUiState.Unavailable),
            state.previewDisplayUiState
        )
        assertEquals(0L, state.lastBlinkTimeStamp)
        assertEquals(ExternalCaptureMode.Standard, state.externalCaptureMode)
        assertEquals(CaptureModeToggleUiState.Unavailable, state.captureModeToggleUiState)
        assertEquals(0L, state.sessionFirstFrameTimestamp)
        assertEquals(StabilizationUiState.Disabled, state.stabilizationUiState)
        assertEquals(FlashModeUiState.Unavailable, state.flashModeUiState)
        assertEquals(VideoQuality.UNSPECIFIED, state.videoQuality)
        assertEquals(AudioUiState.Disabled, state.audioUiState)
        assertEquals(ElapsedTimeUiState.Unavailable, state.elapsedTimeUiState)
        assertEquals(CaptureButtonUiState.Unavailable, state.captureButtonUiState)
        assertEquals(ImageWellUiState.Unavailable, state.imageWellUiState)
        assertEquals(ZoomUiState.Unavailable, state.zoomUiState)
        assertEquals(ZoomControlUiState.Unavailable, state.zoomControlUiState)
        assertEquals(HdrUiState.Unavailable, state.hdrUiState)
        assertEquals(FocusMeteringUiState.Unspecified, state.focusMeteringUiState)
        assertFalse(state.showHistogram)
        assertFalse(state.showLevel)
        assertFalse(state.zebraStripesEnabled)
        assertEquals(0f, state.peakingSensitivity)
        assertEquals(0, state.peakingColor)
        assertFalse(state.gridLinesEnabled)
        assertFalse(state.zslEnabled)
        assertFalse(state.hiResEnabled)
        assertEquals(1, state.burstCount)
        assertEquals(ScreenFlashUiState(), state.screenFlashUiState)
        assertEquals(null, state.currentFocusDistance)
        assertEquals(FilmRecipeUiState(), state.filmRecipeUiState)
        assertFalse(state.isCaptureInProgress)
    }

    @Test
    fun readyState_equalityAndInequality() {
        val state1 = CaptureUiState.Ready(lastBlinkTimeStamp = 100L, isCaptureInProgress = true)
        val state2 = CaptureUiState.Ready(lastBlinkTimeStamp = 100L, isCaptureInProgress = true)
        val state3 = CaptureUiState.Ready(lastBlinkTimeStamp = 200L, isCaptureInProgress = true)

        assertEquals(state1, state2)
        assertEquals(state1.hashCode(), state2.hashCode())
        assertNotEquals(state1, state3)
        assertNotEquals(state1, CaptureUiState.NotReady)
    }
}
