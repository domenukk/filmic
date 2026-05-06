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
package com.google.jetpackcamera.ui.components.capture

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ToggleSwitchTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun toggleSwitch_toggles() {
        var checked by mutableStateOf(false)
        composeTestRule.setContent {
            ToggleSwitch(
                checked = checked,
                onCheckedChange = { checked = it },
                leftIconDescription = "left",
                rightIconDescription = "right"
            )
        }

        composeTestRule.onNodeWithTag("TOGGLE_SWITCH").assertExists()
        composeTestRule.onNodeWithTag("TOGGLE_SWITCH").performClick()
        assertTrue(checked)
    }
}
