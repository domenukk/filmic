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
package co.dmnk.filmic.permissions.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.painter.ColorPainter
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
@RunWith(RobolectricTestRunner::class)
class PermissionsScreenComponentsTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun permissionTemplate_displaysTitleAndBodyText() {
        composeTestRule.setContent {
            PermissionTemplate(
                testTag = "CustomTag",
                onRequestPermission = {},
                painter = ColorPainter(Color.Red),
                iconAccessibilityText = "IconDesc",
                title = "Test Title",
                bodyText = "Test Body",
                requestButtonText = "Request"
            )
        }

        composeTestRule.onNodeWithText("Test Title").assertIsDisplayed()
        composeTestRule.onNodeWithText("Test Body").assertIsDisplayed()
        composeTestRule.onNodeWithText("Request").assertIsDisplayed()
        composeTestRule.onNodeWithTag("CustomTag").assertIsDisplayed()
    }

    @Test
    fun permissionTemplate_requestPermissionButton_clicks() {
        var clicked = false
        composeTestRule.setContent {
            PermissionTemplate(
                testTag = "CustomTag",
                onRequestPermission = { clicked = true },
                painter = ColorPainter(Color.Red),
                iconAccessibilityText = "IconDesc",
                title = "Test Title",
                bodyText = "Test Body",
                requestButtonText = "Request"
            )
        }

        composeTestRule.onNodeWithTag(REQUEST_PERMISSION_BUTTON).performClick()
        assertTrue(clicked)
    }
}
