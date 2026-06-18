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
import android.view.KeyEvent
import androidx.annotation.StringRes
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.isNotDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import androidx.test.uiautomator.UiDevice
import co.dmnk.filmic.feature.postcapture.ui.VIEWER_POST_CAPTURE_IMAGE
import co.dmnk.filmic.ui.components.capture.CAPTURE_BUTTON
import co.dmnk.filmic.ui.uistateadapter.capture.R as StateR
import co.dmnk.filmic.utils.CacheParam
import co.dmnk.filmic.utils.FILE_PREFIX
import co.dmnk.filmic.utils.IMAGE_CAPTURE_TIMEOUT_MILLIS
import co.dmnk.filmic.utils.IMAGE_PREFIX
import co.dmnk.filmic.utils.MESSAGE_DISAPPEAR_TIMEOUT_MILLIS
import co.dmnk.filmic.utils.PICTURES_DIR_PATH
import co.dmnk.filmic.utils.TEST_REQUIRED_PERMISSIONS
import co.dmnk.filmic.utils.VIDEO_CAPTURE_TIMEOUT_MILLIS
import co.dmnk.filmic.utils.VIDEO_PREFIX
import co.dmnk.filmic.utils.deleteFilesInDirAfterTimestamp
import co.dmnk.filmic.utils.doesFileExist
import co.dmnk.filmic.utils.doesMediaExist
import co.dmnk.filmic.utils.expectedNumFiles
import co.dmnk.filmic.utils.getMultipleImageCaptureIntent
import co.dmnk.filmic.utils.getSingleImageCaptureIntent
import co.dmnk.filmic.utils.getSingleImageCaptureIntentWithoutUri
import co.dmnk.filmic.utils.getTestUri
import co.dmnk.filmic.utils.longClickForVideoRecording
import co.dmnk.filmic.utils.onNodeWithText
import co.dmnk.filmic.utils.runMainActivityMediaStoreAutoDeleteScenarioTest
import co.dmnk.filmic.utils.runMainActivityScenarioTestForResult
import co.dmnk.filmic.utils.waitForCaptureButton
import co.dmnk.filmic.utils.waitForNodeWithTag
import co.dmnk.filmic.utils.waitForSnackbarWithText
import com.google.common.truth.Truth
import com.google.testing.junit.testparameterinjector.TestParameter
import com.google.testing.junit.testparameterinjector.TestParameterInjector
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(TestParameterInjector::class)
internal class ImageCaptureDeviceTest {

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
    fun image_capture_button() = runMainActivityMediaStoreAutoDeleteScenarioTest(
        mediaUri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
        filePrefix = FILE_PREFIX,
        expectedNumFiles = cacheParam.expectedNumFiles(),
        extras = cacheParam.extras
    ) {
        // Wait for the capture button to be displayed
        composeTestRule.waitForCaptureButton()

        composeTestRule.onNodeWithTag(CAPTURE_BUTTON)
            .assertExists()
            .performClick()

        verifyImageCaptureSuccess()
    }

    @Test
    fun image_capture_volumeUp() = runMainActivityMediaStoreAutoDeleteScenarioTest(
        mediaUri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
        filePrefix = FILE_PREFIX,
        expectedNumFiles = cacheParam.expectedNumFiles(),
        extras = cacheParam.extras

    ) {
        // Wait for the capture button to be displayed
        composeTestRule.waitForCaptureButton()

        uiDevice.pressKeyCode(KeyEvent.KEYCODE_VOLUME_UP)

        verifyImageCaptureSuccess()
    }

    @Test
    fun image_capture_volumeDown() = runMainActivityMediaStoreAutoDeleteScenarioTest(
        mediaUri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
        filePrefix = FILE_PREFIX,
        expectedNumFiles = cacheParam.expectedNumFiles(),
        extras = cacheParam.extras

    ) {
        // Wait for the capture button to be displayed
        composeTestRule.waitForCaptureButton()
        uiDevice.pressKeyCode(KeyEvent.KEYCODE_VOLUME_DOWN)

        verifyImageCaptureSuccess()
    }

    @Test
    fun image_capture_external() {
        val timeStamp = System.currentTimeMillis()
        val uri = getTestUri(PICTURES_DIR_PATH, timeStamp, "jpg")
        val result =
            runMainActivityScenarioTestForResult(
                getSingleImageCaptureIntent(uri, MediaStore.ACTION_IMAGE_CAPTURE),
                extras = cacheParam.extras
            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()

                composeTestRule.onNodeWithTag(CAPTURE_BUTTON)
                    .assertExists()
                    .performClick()
            }

        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)

        Truth.assertThat(
            doesMediaExist(uri, IMAGE_PREFIX)
        ).isTrue()
        deleteFilesInDirAfterTimestamp(PICTURES_DIR_PATH, instrumentation, timeStamp)
    }

    @Test
    fun image_capture_external_no_uri() {
        val result =
            runMainActivityScenarioTestForResult(
                getSingleImageCaptureIntentWithoutUri(MediaStore.ACTION_IMAGE_CAPTURE),
                extras = cacheParam.extras
            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()

                composeTestRule.onNodeWithTag(CAPTURE_BUTTON)
                    .assertExists()
                    .performClick()
            }

        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)

        val extras = requireNotNull(result.resultData.extras) {
            "Expected non-null extras in image capture result"
        }
        Truth.assertThat(extras.containsKey("data")).isTrue()
        Truth.assertThat(extras.get("data")).isInstanceOf(android.graphics.Bitmap::class.java)
    }

    @Test
    fun image_capture_external_illegal_uri() {
        val uri = Uri.parse("asdfasdf")
        val result =
            runMainActivityScenarioTestForResult(
                getSingleImageCaptureIntent(uri, MediaStore.ACTION_IMAGE_CAPTURE),
                extras = cacheParam.extras

            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()

                composeTestRule.onNodeWithTag(CAPTURE_BUTTON)
                    .assertExists()
                    .performClick()

                composeTestRule.waitForSnackbarWithText(
                    StateR.string.toast_capture_failure,
                    IMAGE_CAPTURE_TIMEOUT_MILLIS
                )
                uiDevice.pressBack()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_CANCELED)
        Truth.assertThat(doesFileExist(uri)).isFalse()
    }

    @Test
    fun video_capture_during_image_capture_external() {
        val timeStamp = System.currentTimeMillis()
        val uri = getTestUri(PICTURES_DIR_PATH, timeStamp, "mp4")
        val result =
            runMainActivityScenarioTestForResult(
                getSingleImageCaptureIntent(uri, MediaStore.ACTION_IMAGE_CAPTURE),
                extras = cacheParam.extras

            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()

                composeTestRule.longClickForVideoRecording()

                ensureTextNotAppears(
                    StateR.string.toast_video_capture_external_unsupported,
                    VIDEO_CAPTURE_TIMEOUT_MILLIS
                )

                uiDevice.pressBack()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_CANCELED)
        Truth.assertThat(doesMediaExist(uri, VIDEO_PREFIX)).isFalse()
    }

    @Test
    fun multipleImageCaptureExternal_returnsResultOk() {
        val timeStamp = System.currentTimeMillis()
        val uriStrings = arrayListOf<String>()
        for (i in 1..3) {
            val uri = getTestUri(PICTURES_DIR_PATH, timeStamp + i.toLong(), "jpg")
            uriStrings.add(uri.toString())
        }
        val result =
            runMainActivityScenarioTestForResult(
                getMultipleImageCaptureIntent(
                    uriStrings,
                    MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA
                ),
                extras = cacheParam.extras
            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                repeat(2) {
                    clickCaptureAndWaitUntilMessageDisappears(
                        IMAGE_CAPTURE_TIMEOUT_MILLIS,
                        StateR.string.toast_image_capture_success
                    )
                }
                clickCapture()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)
        for (string in uriStrings) {
            Truth.assertThat(
                doesMediaExist(Uri.parse(string), IMAGE_PREFIX)
            ).isTrue()
        }
        deleteFilesInDirAfterTimestamp(PICTURES_DIR_PATH, instrumentation, timeStamp)
    }

    @Test
    fun multipleImageCaptureExternal_withNullUriList_returnsResultOk() {
        val timeStamp = System.currentTimeMillis()
        val result =
            runMainActivityScenarioTestForResult(
                getMultipleImageCaptureIntent(null, MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA),
                extras = cacheParam.extras

            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                repeat(2) {
                    clickCaptureAndWaitUntilMessageDisappears(
                        IMAGE_CAPTURE_TIMEOUT_MILLIS,
                        StateR.string.toast_image_capture_success
                    )
                }
                uiDevice.pressBack()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)
        Truth.assertThat(result.resultData.getStringArrayListExtra(MediaStore.EXTRA_OUTPUT)?.size)
            .isEqualTo(2)
        deleteFilesInDirAfterTimestamp(PICTURES_DIR_PATH, instrumentation, timeStamp)
    }

    @Test
    fun multipleImageCaptureExternal_withNullUriList_returnsResultCancel() {
        val result =
            runMainActivityScenarioTestForResult(
                getMultipleImageCaptureIntent(null, MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA),
                extras = cacheParam.extras

            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                uiDevice.pressBack()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_CANCELED)
    }

    @Test
    fun multipleImageCaptureExternal_withIllegalUri_returnsResultOk() {
        val timeStamp = System.currentTimeMillis()
        val uriStrings = arrayListOf<String>()
        uriStrings.add("illegal_uri")
        uriStrings.add(getTestUri(PICTURES_DIR_PATH, timeStamp, "jpg").toString())
        val result =
            runMainActivityScenarioTestForResult(
                getMultipleImageCaptureIntent(
                    uriStrings,
                    MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA
                ),
                extras = cacheParam.extras

            ) {
                // Wait for the capture button to be displayed
                composeTestRule.waitForCaptureButton()
                clickCaptureAndWaitUntilMessageDisappears(
                    IMAGE_CAPTURE_TIMEOUT_MILLIS,
                    StateR.string.toast_capture_failure
                )
                clickCapture()
            }
        Truth.assertThat(result.resultCode).isEqualTo(Activity.RESULT_OK)
        Truth.assertThat(
            doesMediaExist(Uri.parse(uriStrings[1]), IMAGE_PREFIX)
        ).isTrue()
        deleteFilesInDirAfterTimestamp(PICTURES_DIR_PATH, instrumentation, timeStamp)
    }

    private fun clickCaptureAndWaitUntilMessageDisappears(
        msgTimeOut: Long,
        @StringRes msgResId: Int
    ) {
        clickCapture()
        composeTestRule.waitUntil(timeoutMillis = msgTimeOut) {
            composeTestRule.onNodeWithText(msgResId).isDisplayed()
        }
        val dismissButtonMatcher =
            hasContentDescription(value = "dismiss", substring = true, ignoreCase = true)
        composeTestRule.waitUntil(timeoutMillis = msgTimeOut) {
            composeTestRule.onNode(dismissButtonMatcher, useUnmergedTree = true).isDisplayed()
        }
        composeTestRule.onNode(dismissButtonMatcher, useUnmergedTree = true)
            .performClick()
        composeTestRule.waitUntil(timeoutMillis = MESSAGE_DISAPPEAR_TIMEOUT_MILLIS) {
            composeTestRule.onNodeWithText(msgResId).isNotDisplayed()
        }
    }

    private fun ensureTextNotAppears(@StringRes textResId: Int, timeoutMillis: Long) {
        try {
            composeTestRule.waitUntil(timeoutMillis = timeoutMillis) {
                composeTestRule.onNodeWithText(textResId).isDisplayed()
            }
            throw AssertionError(
                "${co.dmnk.filmic.utils.getResString(textResId)} should not be present"
            )
        } catch (e: ComposeTimeoutException) {
            /* Do nothing. we want to time out here. */
        }
    }

    private fun clickCapture() {
        composeTestRule.onNodeWithTag(CAPTURE_BUTTON)
            .assertExists()
            .performClick()
    }

    private fun verifyImageCaptureSuccess() {
        when (cacheParam) {
            CacheParam.NO_CACHE -> {
                composeTestRule.waitForSnackbarWithText(
                    StateR.string.toast_image_capture_success,
                    IMAGE_CAPTURE_TIMEOUT_MILLIS
                )
            }

            CacheParam.WITH_CACHE -> {
                // navigate to postcapture screen
                composeTestRule.waitForNodeWithTag(
                    VIEWER_POST_CAPTURE_IMAGE,
                    timeoutMillis = VIDEO_CAPTURE_TIMEOUT_MILLIS
                )
            }
        }
    }
}
