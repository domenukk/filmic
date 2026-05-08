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
package co.dmnk.filmic.ui.components.capture

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class QuickDialStripTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun quickDialStrip_displaysItems() {
        composeTestRule.setContent {
            QuickDialStrip(
                iso = 0,
                onIsoChange = {},
                exposureCompensation = 0,
                onExposureCompensationChange = {},
                whiteBalance = 5000,
                onWhiteBalanceChange = {},
                onDialDrag = { _, _ -> }
            )
        }

        composeTestRule.onNodeWithText("ISO").assertExists()
        composeTestRule.onNodeWithText("EV").assertExists()
        composeTestRule.onNodeWithText("WB").assertExists()
        composeTestRule.onNodeWithText("MF").assertExists()
    }

    @Test
    fun quickDialStrip_swipeUpOnIso_resetsToAuto() {
        var isoValue = 1 // 100
        composeTestRule.setContent {
            QuickDialStrip(
                iso = isoValue,
                onIsoChange = { isoValue = it },
                exposureCompensation = 0,
                onExposureCompensationChange = {},
                whiteBalance = 5000,
                onWhiteBalanceChange = {},
                onDialDrag = { _, _ -> }
            )
        }

        composeTestRule.onNodeWithText("ISO:100").performTouchInput {
            down(center)
            moveTo(center - androidx.compose.ui.geometry.Offset(0f, 200f))
            up()
        }

        assert(isoValue == 0)
    }

    @Test
    fun quickDialStrip_swipeLeftOnIso_increasesValue() {
        var isoValue = 1 // 100
        composeTestRule.setContent {
            QuickDialStrip(
                iso = isoValue,
                onIsoChange = { isoValue = it },
                exposureCompensation = 0,
                onExposureCompensationChange = {},
                whiteBalance = 5000,
                onWhiteBalanceChange = {},
                onDialDrag = { _, _ -> }
            )
        }

        composeTestRule.onNodeWithText("ISO:100").performTouchInput {
            down(center)
            moveTo(center - androidx.compose.ui.geometry.Offset(200f, 0f))
            up()
        }

        assert(isoValue == 5) // 1 - (-200/50) = 1 + 4 = 5
    }
}
