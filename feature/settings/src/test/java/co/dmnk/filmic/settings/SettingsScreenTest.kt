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

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import co.dmnk.filmic.settings.ui.BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG
import co.dmnk.filmic.settings.ui.SETTINGS_TITLE
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class SettingsScreenTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun settingsScreen_displaysTitle() {
        composeTestRule.setContent {
            SettingsScreen(
                uiState = TYPICAL_SETTINGS_UISTATE,
                versionInfo = VersionInfoHolder("1.0.0", "debug")
            )
        }

        composeTestRule.onNodeWithTag(SETTINGS_TITLE).assertIsDisplayed()
    }

    @Test
    fun settingsScreen_displaysZebraStripesSwitch() {
        composeTestRule.setContent {
            SettingsScreen(
                uiState = TYPICAL_SETTINGS_UISTATE,
                versionInfo = VersionInfoHolder("1.0.0", "debug")
            )
        }

        composeTestRule.onNodeWithTag(BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG)
            .performScrollTo()
            .assertIsDisplayed()
    }

    @Test
    fun settingsScreen_zebraStripesSwitch_toggles() {
        var zebraStripesEnabled = false
        composeTestRule.setContent {
            SettingsScreen(
                uiState = TYPICAL_SETTINGS_UISTATE.copy(
                    zebraStripesUiState = ZebraStripesUiState.Enabled(false)
                ),
                versionInfo = VersionInfoHolder("1.0.0", "debug"),
                setZebraStripesEnabled = { zebraStripesEnabled = it }
            )
        }

        composeTestRule.onNodeWithTag(BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG)
            .performScrollTo()
            .performClick()
        assertTrue(zebraStripesEnabled)
    }
}
