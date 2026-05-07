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

import android.app.Activity
import android.net.Uri
import android.provider.MediaStore
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import androidx.test.uiautomator.UiDevice
import com.google.common.truth.Truth
import co.dmnk.filmic.feature.postcapture.ui.VIEWER_POST_CAPTURE_VIDEO
import co.dmnk.filmic.ui.components.capture.CAPTURE_BUTTON
import co.dmnk.filmic.ui.components.capture.VIDEO_CAPTURE_FAILURE_TAG
import co.dmnk.filmic.ui.components.capture.VIDEO_CAPTURE_SUCCESS_TAG
import co.dmnk.filmic.utils.CacheParam
import co.dmnk.filmic.utils.IMAGE_PREFIX
import co.dmnk.filmic.utils.MOVIES_DIR_PATH
import co.dmnk.filmic.utils.TEST_REQUIRED_PERMISSIONS
import co.dmnk.filmic.utils.VIDEO_CAPTURE_TIMEOUT_MILLIS
import co.dmnk.filmic.utils.VIDEO_PREFIX
import co.dmnk.filmic.utils.deleteFilesInDirAfterTimestamp
import co.dmnk.filmic.utils.doesMediaExist
import co.dmnk.filmic.utils.expectedNumFiles
import co.dmnk.filmic.utils.getSingleImageCaptureIntent
import co.dmnk.filmic.utils.getTestUri
import co.dmnk.filmic.utils.longClickForVideoRecording
import co.dmnk.filmic.utils.longClickForVideoRecordingCheckingElapsedTime
import co.dmnk.filmic.utils.pressAndDragToLockVideoRecording
import co.dmnk.filmic.utils.runMainActivityMediaStoreAutoDeleteScenarioTest
import co.dmnk.filmic.utils.runScenarioTestForResult
import co.dmnk.filmic.utils.tapStartLockedVideoRecording
import co.dmnk.filmic.utils.waitForCaptureButton
import co.dmnk.filmic.utils.waitForNodeWithTag
import com.google.testing.junit.testparameterinjector.TestParameter
import com.google.testing.junit.testparameterinjector.TestParameterInjector
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(TestParameterInjector::class)
internal class VideoRecordingDeviceTest {
    @get:Rule
    val permissionsRule: GrantPermissionRule =
        GrantPermissionRule.grant(*(TEST_REQUIRED_PERMISSIONS).toTypedArray())

    @get:Rule
    val composeTestRule = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val uiDevice = UiDevice.getInstance(instrumentation)

    @TestParameter
    lateinit var cacheParam: CacheParam

    @Test
    fun pressed_video_capture(): Unit = runMainActivityMediaStoreAutoDeleteScenarioTest(
        mediaUri = MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
        expectedNumFiles = cacheParam.expectedNumFiles(),
        extras = cacheParam.extras
    ) {
        val timeStamp = System.currentTimeMillis()
        // Wait for the capture button to be displayed
        composeTestRule.waitForCaptureButton()
        composeTestRule.longClickForVideoRecordingCheckingElapsedTime()

        verifyVideoCaptureSuccess()
        deleteFilesInDirAfterTimestamp(MOVIES_DIR_PATH, instrumentation, timeStamp)
    }

    @Test
    fun drag_to_lock_pressed_video_capture(): Unit =
        runMainActivityMediaStoreAutoDeleteScenarioTest(
            mediaUri = MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
            expectedNumFiles = cacheParam.expectedNumFiles(),
            extras = cacheParam.extras
        ) {
            val timeStamp = System.currentTimeMillis()
            // Wait for the capture button to be displayed
            composeTestRule.waitForCaptureButton()
            composeTestRule.pressAndDragToLockVideoRecording()

            // stop recording
            // fixme: this shouldn't need two clicks
            composeTestRule.onNodeWithTag(CAPTURE_BUTTON).assertExists().performClick()
            composeTestRule.onNodeWithTag(CAPTURE_BUTTON).assertExists().performClick()

            verifyVideoCaptureSuccess()

            deleteFilesInDirAfterTimestamp(MOVIES_DIR_PATH, instrumentation, timeStamp)
        }

    @Test
    fun pressed_video_capture_external_intent() {
        val timeStamp = System.currentTimeMillis()
        val uri = getTestUri(MOVIES_DIR_PATH, timeStamp, "mp4")
        val result =
            runScenarioTestForResult<MainActivity>(
                getSingleImageCaptureIntent(uri, MediaStore.ACTION_VIDEO_CAPTURE),
                activityExtras = cacheParam.extras
            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                composeTestRule.longClickForVideoRecordingCheckingElapsedTime()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)
        Truth.assertThat(doesMediaExist(uri, VIDEO_PREFIX)).isTrue()
        deleteFilesInDirAfterTimestamp(MOVIES_DIR_PATH, instrumentation, timeStamp)
    }

    @Test
    fun tap_video_capture_external_intent() {
        val timeStamp = System.currentTimeMillis()
        val uri = getTestUri(MOVIES_DIR_PATH, timeStamp, "mp4")
        val result =
            runScenarioTestForResult<MainActivity>(
                getSingleImageCaptureIntent(uri, MediaStore.ACTION_VIDEO_CAPTURE),
                activityExtras = cacheParam.extras
            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                // start recording
                composeTestRule.tapStartLockedVideoRecording()

                // stop recording
                composeTestRule.onNodeWithTag(CAPTURE_BUTTON).assertExists().performClick()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)
        Truth.assertThat(doesMediaExist(uri, IMAGE_PREFIX)).isFalse()
        Truth.assertThat(doesMediaExist(uri, VIDEO_PREFIX)).isTrue()
        deleteFilesInDirAfterTimestamp(MOVIES_DIR_PATH, instrumentation, timeStamp)
    }

    @Test
    fun video_capture_external_illegal_uri() {
        val uri = Uri.parse("asdfasdf")
        val result =
            runScenarioTestForResult<MainActivity>(
                getSingleImageCaptureIntent(uri, MediaStore.ACTION_VIDEO_CAPTURE),
                activityExtras = cacheParam.extras
            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                composeTestRule.longClickForVideoRecording()
                composeTestRule.waitForNodeWithTag(
                    VIDEO_CAPTURE_FAILURE_TAG,
                    VIDEO_CAPTURE_TIMEOUT_MILLIS
                )
                uiDevice.pressBack()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_CANCELED)
        Truth.assertThat(doesMediaExist(uri, VIDEO_PREFIX)).isFalse()
    }

    private fun verifyVideoCaptureSuccess() {
        when (cacheParam) {
            CacheParam.NO_CACHE -> {
                composeTestRule.waitForNodeWithTag(
                    VIDEO_CAPTURE_SUCCESS_TAG,
                    VIDEO_CAPTURE_TIMEOUT_MILLIS
                )
            }

            CacheParam.WITH_CACHE -> {
                // navigate to postcapture screen
                composeTestRule.waitForNodeWithTag(
                    VIEWER_POST_CAPTURE_VIDEO,
                    VIDEO_CAPTURE_TIMEOUT_MILLIS
                )
            }
        }
    }
}
