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

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class PreviewOverlaysTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun statusTag_displaysCorrectText() {
        composeTestRule.setContent {
            StatusTag(text = "TEST_TAG", color = Color.Red)
        }
        composeTestRule.onNodeWithText("TEST_TAG").assertIsDisplayed()
    }

    @Test
    fun numericalOverlay_whenLabelNotNull_displaysLabelAndValue() {
        composeTestRule.setContent {
            NumericalOverlay(draggedLabel = "ISO", draggedValue = "800")
        }
        composeTestRule.onNodeWithText("ISO").assertIsDisplayed()
        composeTestRule.onNodeWithText("800").assertIsDisplayed()
    }

    @Test
    fun numericalOverlay_whenLabelNull_isNotDisplayed() {
        composeTestRule.setContent {
            NumericalOverlay(draggedLabel = null, draggedValue = "800")
        }
        composeTestRule.onNodeWithText("800").assertDoesNotExist()
    }

    @Test
    fun monitoringToolStatusIndicators_displaysActiveIndicators() {
        composeTestRule.setContent {
            MonitoringToolStatusIndicators(
                peakingSensitivity = 1f,
                zebraStripesEnabled = true,
                zslEnabled = true,
                hiResEnabled = true
            )
        }
        composeTestRule.onNodeWithText("PEAK").assertIsDisplayed()
        composeTestRule.onNodeWithText("ZEBRA").assertIsDisplayed()
        composeTestRule.onNodeWithText("ZSL").assertIsDisplayed()
        composeTestRule.onNodeWithText("HI-RES").assertIsDisplayed()
    }

    @Test
    fun monitoringToolStatusIndicators_hidesInactiveIndicators() {
        composeTestRule.setContent {
            MonitoringToolStatusIndicators(
                peakingSensitivity = 0f,
                zebraStripesEnabled = false,
                zslEnabled = false,
                hiResEnabled = false
            )
        }
        composeTestRule.onNodeWithText("PEAK").assertDoesNotExist()
        composeTestRule.onNodeWithText("ZEBRA").assertDoesNotExist()
        composeTestRule.onNodeWithText("ZSL").assertDoesNotExist()
        composeTestRule.onNodeWithText("HI-RES").assertDoesNotExist()
    }
}
