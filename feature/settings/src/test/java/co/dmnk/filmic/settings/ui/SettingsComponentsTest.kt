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
package co.dmnk.filmic.settings.ui

import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@OptIn(ExperimentalMaterial3Api::class)
@RunWith(RobolectricTestRunner::class)
class SettingsComponentsTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun settingsPageHeader_backButton_clicks() {
        var backClicked = false
        composeTestRule.setContent {
            SettingsPageHeader(
                title = "Test Title",
                navBack = { backClicked = true }
            )
        }

        composeTestRule.onNodeWithTag(BACK_BUTTON).performClick()
        assertTrue(backClicked)
    }

    @Test
    fun sectionHeader_displaysTitle() {
        composeTestRule.setContent {
            SectionHeader(title = "Test Section")
        }

        composeTestRule.onNodeWithText("Test Section").assertIsDisplayed()
    }
}
