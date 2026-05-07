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
package co.dmnk.filmic

import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import androidx.test.uiautomator.UiDevice
import co.dmnk.filmic.utils.TEST_REQUIRED_PERMISSIONS
import co.dmnk.filmic.utils.runMainActivityScenarioTest
import co.dmnk.filmic.utils.waitForCaptureButton
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FilmSimulationScreenshotTest {

    @get:Rule
    val permissionsRule: GrantPermissionRule =
        GrantPermissionRule.grant(*(TEST_REQUIRED_PERMISSIONS).toTypedArray())

    @get:Rule
    val composeTestRule = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val uiDevice = UiDevice.getInstance(instrumentation)

    @Test
    fun captureFilmSimulationScreenshots() = runMainActivityScenarioTest {
        // Wait for the capture button to be displayed
        composeTestRule.waitForCaptureButton()

        // Give the camera preview a moment to stabilize
        Thread.sleep(2000)

        // Ensure the external directory for pictures exists
        val context = instrumentation.targetContext
        val picturesDir = context.getExternalFilesDir(android.os.Environment.DIRECTORY_PICTURES)
        picturesDir?.mkdirs()

        val filmStocks = listOf(
            "Standard",
            "Fuji Classic Chrome",
            "Fujifilm Velvia",
            "Kodak Portra",
            "Leica M-Monochrome",
            "CineStill 800T"
        )

        for (stock in filmStocks) {
            // Open the analog configuration bottom sheet
            composeTestRule.onNodeWithTag("CONFIGURE_ANALOG_PRESETS_BUTTON")
                .assertExists()
                .performClick()

            // Wait for bottom sheet to be ready
            composeTestRule.onNodeWithTag("ANALOG_DIAL_CONFIG_BOTTOM_SHEET")
                .assertExists()

            // Wait for UI to settle
            composeTestRule.waitForIdle()

            // Find the button for the stock and click it
            try {
                composeTestRule.onNodeWithContentDescription(stock, useUnmergedTree = true)
                    .assertExists()
                    .performClick()
            } catch (e: AssertionError) {
                // Ignore if we can't find it
            }

            // Close the bottom sheet by clicking outside, or clicking system back
            uiDevice.pressBack()

            // Wait for UI to settle and camera preview to update with new pipeline
            composeTestRule.waitForIdle()
            Thread.sleep(2000)

            val safeName = stock.replace(" ", "_").replace("-", "_")
            val file = File(picturesDir, "screenshot_$safeName.png")

            val success = uiDevice.takeScreenshot(file)
            if (success) {
                android.util.Log.i(
                    "FilmScreenshotTest",
                    "Saved screenshot to: ${file.absolutePath}"
                )
            } else {
                android.util.Log.e("FilmScreenshotTest", "Failed to save screenshot for $stock")
            }
        }
    }
}
