/*
 * Copyright (C) 2024 The Android Open Source Project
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

import android.net.Uri
import android.provider.MediaStore
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.isNotEnabled
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import com.google.common.truth.Truth.assertThat
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.ui.components.capture.BTN_QUICK_SETTINGS_FOCUS_CAPTURE_MODE
import co.dmnk.filmic.ui.components.capture.FLIP_CAMERA_BUTTON
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_DROP_DOWN
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_FLIP_CAMERA_BUTTON
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_HDR_BUTTON
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_RATIO_1_1_BUTTON
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_RATIO_BUTTON
import co.dmnk.filmic.ui.components.capture.QUICK_SETTINGS_STREAM_CONFIG_BUTTON
import co.dmnk.filmic.ui.components.capture.R
import co.dmnk.filmic.ui.components.capture.VIDEO_CAPTURE_SUCCESS_TAG
import co.dmnk.filmic.utils.TEST_REQUIRED_PERMISSIONS
import co.dmnk.filmic.utils.VIDEO_CAPTURE_TIMEOUT_MILLIS
import co.dmnk.filmic.utils.assume
import co.dmnk.filmic.utils.getResString
import co.dmnk.filmic.utils.longClickForVideoRecordingCheckingElapsedTime
import co.dmnk.filmic.utils.runMainActivityMediaStoreAutoDeleteScenarioTest
import co.dmnk.filmic.utils.runMainActivityScenarioTest
import co.dmnk.filmic.utils.stateDescriptionMatches
import co.dmnk.filmic.utils.waitForCaptureButton
import co.dmnk.filmic.utils.waitForNodeWithTag
import kotlinx.coroutines.runBlocking
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ConcurrentCameraTest {
    @get:Rule
    val permissionsRule: GrantPermissionRule =
        GrantPermissionRule.grant(*(TEST_REQUIRED_PERMISSIONS).toTypedArray())

    @get:Rule
    val composeTestRule = createEmptyComposeRule()

    @Test
    fun concurrentCameraMode_canBeEnabled() = runConcurrentCameraScenarioTest {
        val concurrentCameraModes = mutableListOf<ConcurrentCameraMode>()
        with(composeTestRule) {
            onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists().apply {
                    // Check the original mode
                    fetchSemanticsNode().let { node ->
                        concurrentCameraModes.add(node.fetchConcurrentCameraMode())
                    }
                }
                // Enable concurrent camera
                .performClick().apply {
                    // Check the mode has changed
                    fetchSemanticsNode().let { node ->
                        concurrentCameraModes.add(node.fetchConcurrentCameraMode())
                    }
                }

            // Exit quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            // Assert that the flip camera button is visible
            onNodeWithTag(FLIP_CAMERA_BUTTON)
                .assertIsDisplayed()
        }

        assertThat(concurrentCameraModes).containsExactly(
            ConcurrentCameraMode.OFF,
            ConcurrentCameraMode.DUAL
        ).inOrder()
    }

    @Test
    fun concurrentCameraMode_whenEnabled_canBeDisabled() = runConcurrentCameraScenarioTest {
        val concurrentCameraModes = mutableListOf<ConcurrentCameraMode>()
        with(composeTestRule) {
            onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists().apply {
                    // Check the original mode
                    fetchSemanticsNode().let { node ->
                        concurrentCameraModes.add(node.fetchConcurrentCameraMode())
                    }
                }
                // Enable concurrent camera
                .performClick().apply {
                    // Check the mode has changed
                    fetchSemanticsNode().let { node ->
                        concurrentCameraModes.add(node.fetchConcurrentCameraMode())
                    }
                }

            // Exit quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            // Assert that the flip camera button is visible
            onNodeWithTag(FLIP_CAMERA_BUTTON)
                .assertIsDisplayed()

            // Enter quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists()
                // Disable concurrent camera
                .performClick().apply {
                    // Check the mode is back to OFF
                    fetchSemanticsNode().let { node ->
                        concurrentCameraModes.add(node.fetchConcurrentCameraMode())
                    }
                }

            // Exit quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            // Assert that the flip camera button is visible
            onNodeWithTag(FLIP_CAMERA_BUTTON)
                .assertIsDisplayed()
        }

        assertThat(concurrentCameraModes).containsExactly(
            ConcurrentCameraMode.OFF,
            ConcurrentCameraMode.DUAL,
            ConcurrentCameraMode.OFF
        ).inOrder()
    }

    @Test
    fun concurrentCameraMode_whenEnabled_canFlipCamera() = runConcurrentCameraScenarioTest {
        with(composeTestRule) {
            // Check device has multiple cameras
            onNodeWithTag(QUICK_SETTINGS_FLIP_CAMERA_BUTTON)
                .assertExists()
                .assume(isEnabled()) {
                    "Device does not have multiple cameras."
                }

            onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists()
                .assertConcurrentCameraMode(ConcurrentCameraMode.OFF)
                // Enable concurrent camera
                .performClick()
                .assertConcurrentCameraMode(ConcurrentCameraMode.DUAL)

            onNodeWithTag(QUICK_SETTINGS_FLIP_CAMERA_BUTTON)
                .assertExists()
                .performClick()

            // Exit quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            // Assert that the flip camera button is visible
            onNodeWithTag(FLIP_CAMERA_BUTTON)
                .assertIsDisplayed()
        }
    }

    @Test
    fun concurrentCameraMode_whenEnabled_canSwitchAspectRatio() = runConcurrentCameraScenarioTest {
        with(composeTestRule) {
            onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists()
                .assertConcurrentCameraMode(ConcurrentCameraMode.OFF)
                // Enable concurrent camera
                .performClick()
                .assertConcurrentCameraMode(ConcurrentCameraMode.DUAL)

            // Click the ratio button
            composeTestRule.onNodeWithTag(QUICK_SETTINGS_RATIO_BUTTON)
                .assertExists()
                .performClick()

            // Click the 1:1 ratio button
            composeTestRule.onNodeWithTag(QUICK_SETTINGS_RATIO_1_1_BUTTON)
                .assertExists()
                .performClick()

            // Exit quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            // Assert that the flip camera button is visible
            onNodeWithTag(FLIP_CAMERA_BUTTON)
                .assertIsDisplayed()
        }
    }

    @Test
    fun concurrentCameraMode_whenEnabled_disablesOtherSettings() = runConcurrentCameraScenarioTest {
        runBlocking {
            with(composeTestRule) {
                onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                    .assertExists()
                    .assertConcurrentCameraMode(ConcurrentCameraMode.OFF)
                    // Enable concurrent camera
                    .performClick()
                    .assertConcurrentCameraMode(ConcurrentCameraMode.DUAL)

                // Assert the capture mode button is disabled
                onNodeWithTag(QUICK_SETTINGS_STREAM_CONFIG_BUTTON)
                    .assertExists()
                    .assert(isNotEnabled())

                // Assert the HDR button is disabled
                onNodeWithTag(QUICK_SETTINGS_HDR_BUTTON)
                    .assertExists()
                    .assert(isNotEnabled())

                // Assert the capture mode is disabled and set to video-only
                onNodeWithTag(BTN_QUICK_SETTINGS_FOCUS_CAPTURE_MODE)
                    .assertExists()
                    .assert(isNotEnabled())
                    .assert(
                        stateDescriptionMatches(
                            getResString(
                                R.string.quick_settings_description_capture_mode_video_only
                            )
                        )
                    )
            }
        }
    }

    @Test
    fun concurrentCameraMode_canRecordVideo() = runConcurrentCameraScenarioTest(
        mediaUriForSavedFiles = MediaStore.Video.Media.EXTERNAL_CONTENT_URI
    ) {
        with(composeTestRule) {
            onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists()
                .assertConcurrentCameraMode(ConcurrentCameraMode.OFF)
                // Enable concurrent camera
                .performClick()
                .assertConcurrentCameraMode(ConcurrentCameraMode.DUAL)

            // Exit quick settings
            onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            longClickForVideoRecordingCheckingElapsedTime()

            waitForNodeWithTag(VIDEO_CAPTURE_SUCCESS_TAG, VIDEO_CAPTURE_TIMEOUT_MILLIS)
        }
    }

    // Ensures the app has launched and checks that the device supports concurrent camera before
    // running the test.
    // This test will start with quick settings visible
    private inline fun runConcurrentCameraScenarioTest(
        mediaUriForSavedFiles: Uri? = null,
        expectedMediaFiles: Int = 1,
        crossinline block: ActivityScenario<MainActivity>.() -> Unit
    ) {
        val wrappedBlock: ActivityScenario<MainActivity>.() -> Unit = {
            // Wait for the capture button to be displayed
            composeTestRule.waitForCaptureButton()

            // ///////////////////////////////////////////////////
            // Check that the device supports concurrent camera //
            // ///////////////////////////////////////////////////
            // Navigate to quick settings
            composeTestRule.onNodeWithTag(QUICK_SETTINGS_DROP_DOWN)
                .assertExists()
                .performClick()

            // Check that the concurrent camera button is enabled
            composeTestRule.onNodeWithTag(QUICK_SETTINGS_CONCURRENT_CAMERA_MODE_BUTTON)
                .assertExists()
                .assume(isEnabled()) {
                    "Device does not support concurrent camera."
                }

            // ///////////////////////////////////////////////////
            //               Run the actual test                //
            // ///////////////////////////////////////////////////
            block()
        }

        if (mediaUriForSavedFiles != null) {
            runMainActivityMediaStoreAutoDeleteScenarioTest(
                mediaUri = mediaUriForSavedFiles,
                expectedNumFiles = expectedMediaFiles,
                block = wrappedBlock
            )
        } else {
            runMainActivityScenarioTest(block = wrappedBlock)
        }
    }

    private fun SemanticsNode.fetchConcurrentCameraMode(): ConcurrentCameraMode {
        return config[SemanticsProperties.ContentDescription]
            .firstNotNullOfOrNull { description ->
                when (description) {
                    getResString(
                        R.string.quick_settings_description_concurrent_camera_off
                    ) -> ConcurrentCameraMode.OFF
                    getResString(
                        R.string.quick_settings_description_concurrent_camera_dual
                    ) -> ConcurrentCameraMode.DUAL
                    else -> null
                }
            } ?: throw AssertionError(
            "Unable to determine concurrent camera mode from quick settings"
        )
    }

    private fun SemanticsNodeInteraction.assertConcurrentCameraMode(
        mode: ConcurrentCameraMode
    ): SemanticsNodeInteraction {
        assertThat(fetchSemanticsNode().fetchConcurrentCameraMode())
            .isEqualTo(mode)
        return this
    }
}
