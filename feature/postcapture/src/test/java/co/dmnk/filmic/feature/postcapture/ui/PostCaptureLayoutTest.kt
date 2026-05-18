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
package co.dmnk.filmic.feature.postcapture.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PostCaptureLayoutTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun postCaptureLayout_rendersAllProvidedSlots() {
        composeTestRule.setContent {
            PostCaptureLayout(
                mediaSurface = { Box(modifier = it.testTag("surface")) },
                exitButton = { Box(modifier = it.size(10.dp).testTag("exit")) },
                saveButton = { Box(modifier = it.size(10.dp).testTag("save")) },
                shareButton = { Box(modifier = it.size(10.dp).testTag("share")) },
                editButton = { Box(modifier = it.size(10.dp).testTag("edit")) },
                audioToMidiButton = { Box(modifier = it.size(10.dp).testTag("audioToMidi")) },
                deleteButton = { Box(modifier = it.size(10.dp).testTag("delete")) },
                snackBar = { modifier, _ -> Box(modifier = modifier.testTag("snackbar")) }
            )
        }

        composeTestRule.onNodeWithTag("surface").assertIsDisplayed()
        composeTestRule.onNodeWithTag("exit").assertIsDisplayed()
        composeTestRule.onNodeWithTag("save").assertIsDisplayed()
        composeTestRule.onNodeWithTag("share").assertIsDisplayed()
        composeTestRule.onNodeWithTag("edit").assertIsDisplayed()
        composeTestRule.onNodeWithTag("audioToMidi").assertIsDisplayed()
        composeTestRule.onNodeWithTag("delete").assertIsDisplayed()
        composeTestRule.onNodeWithTag("snackbar").assertExists()
    }
}
