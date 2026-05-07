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
package com.google.jetpackcamera

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import com.google.jetpackcamera.settings.ui.BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG
import com.google.jetpackcamera.utils.TEST_REQUIRED_PERMISSIONS
import com.google.jetpackcamera.utils.runMainActivityScenarioTest
import com.google.jetpackcamera.utils.visitSettingsScreen
import com.google.jetpackcamera.utils.waitForCaptureButton
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ZebraStripesDeviceTest {

    @get:Rule
    val permissionsRule: GrantPermissionRule =
        GrantPermissionRule.grant(*(TEST_REQUIRED_PERMISSIONS).toTypedArray())

    @get:Rule
    val composeTestRule = createEmptyComposeRule()

    @Test
    fun enableZebraStripes_showsTagOnPreview() = runMainActivityScenarioTest {
        // Wait for preview to be ready
        composeTestRule.waitForCaptureButton()

        // Zebra stripes should NOT be visible by default
        composeTestRule.onNodeWithText("ZEBRA").assertDoesNotExist()

        // Go to settings and enable zebra stripes
        composeTestRule.visitSettingsScreen {
            // Find and enable Zebra Stripes setting
            composeTestRule.onNodeWithTag(BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG).apply {
                if (!isDisplayed()) {
                    performScrollTo()
                }
                assertExists()
                performClick()
            }
        }

        // Wait for preview to be ready again
        composeTestRule.waitForCaptureButton()

        // Zebra stripes tag SHOULD be visible now
        composeTestRule.onNodeWithText("ZEBRA").assertIsDisplayed()
    }
}
