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
package co.dmnk.filmic.settings

import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.VideoQuality
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsUiStateTest {

    @Test
    fun getLensUnsupportedRationale_returnsRearForBackLens() {
        val rationale = getLensUnsupportedRationale(LensFacing.BACK, 123)
        assertTrue(
            rationale is DisabledRationale.LensUnsupportedRationale.RearLensUnsupportedRationale
        )
        assertEquals(123, rationale.affectedSettingNameResId)
    }

    @Test
    fun getLensUnsupportedRationale_returnsFrontForFrontLens() {
        val rationale = getLensUnsupportedRationale(LensFacing.FRONT, 456)
        assertTrue(
            rationale is DisabledRationale.LensUnsupportedRationale.FrontLensUnsupportedRationale
        )
        assertEquals(456, rationale.affectedSettingNameResId)
    }

    @Test
    fun videoQualityUiState_getSelectableState_returnsCorrectState() {
        val state = VideoQualityUiState.Enabled(
            currentVideoQuality = VideoQuality.UNSPECIFIED,
            videoQualityAutoState = SingleSelectableState.Selectable,
            videoQualitySDState = SingleSelectableState.Disabled(
                DisabledRationale.DeviceUnsupportedRationale(1)
            ),
            videoQualityHDState = SingleSelectableState.Selectable,
            videoQualityFHDState = SingleSelectableState.Selectable,
            videoQualityUHDState = SingleSelectableState.Selectable
        )

        assertEquals(
            SingleSelectableState.Selectable,
            state.getSelectableState(VideoQuality.UNSPECIFIED)
        )
        assertTrue(state.getSelectableState(VideoQuality.SD) is SingleSelectableState.Disabled)
    }
}
