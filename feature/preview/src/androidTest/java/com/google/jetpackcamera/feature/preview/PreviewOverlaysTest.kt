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
package com.google.jetpackcamera.feature.preview

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Rule
import org.junit.Test

class PreviewOverlaysTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun statusTag_displaysText() {
        composeTestRule.setContent {
            StatusTag(text = "PEAK", color = Color.Red)
        }

        composeTestRule.onNodeWithText("PEAK").assertIsDisplayed()
    }

    @Test
    fun numericalOverlay_displaysLabelAndValue() {
        composeTestRule.setContent {
            NumericalOverlay(draggedLabel = "ISO", draggedValue = "400")
        }

        composeTestRule.onNodeWithText("ISO").assertIsDisplayed()
        composeTestRule.onNodeWithText("400").assertIsDisplayed()
    }

    @Test
    fun monitoringToolStatusIndicators_displaysTagsBasedOnState() {
        composeTestRule.setContent {
            MonitoringToolStatusIndicators(
                peakingSensitivity = 1.0f,
                zebraStripesEnabled = true,
                zslEnabled = false,
                hiResEnabled = true
            )
        }

        composeTestRule.onNodeWithText("PEAK").assertIsDisplayed()
        composeTestRule.onNodeWithText("ZEBRA").assertIsDisplayed()
        composeTestRule.onNodeWithText("HI-RES").assertIsDisplayed()
    }
}
