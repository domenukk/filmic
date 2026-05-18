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
package co.dmnk.filmic.feature.preview

import android.view.KeyEvent as AndroidKeyEvent
import android.view.View
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.model.CaptureEvent
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.ui.controller.CaptureController
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import co.dmnk.filmic.ui.uistate.capture.compound.CaptureUiState
import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(instrumentedPackages = ["androidx.loader.content"])
class PreviewScreenTest {

    @get:Rule
    val composeTestRule = createAndroidComposeRule<ComponentActivity>()

    @org.junit.Before
    fun setup() {
        System.setProperty("skip_native_lib_load", "true")
    }

    @Test
    fun volumeDown_triggersImageCapture() {
        var captureCalled = false

        val dummyCaptureController = object : CaptureController {
            override val captureEvents: ReceiveChannel<CaptureEvent> = Channel()
            override val isCapturing: Boolean = false
            override fun captureImage(contentResolver: android.content.ContentResolver) {
                captureCalled = true
            }
            override fun captureZslImage(
                contentResolver: android.content.ContentResolver,
                timestampNs: Long
            ) {
                captureCalled = true
            }
            override fun captureHiResBurst(
                count: Int,
                contentResolver: android.content.ContentResolver
            ) {
                captureCalled = true
            }
            override fun startVideoRecording() {}
            override fun stopVideoRecording() {}
            override fun setPaused(shouldBePaused: Boolean) {}
            override fun setAudioEnabled(shouldEnableAudio: Boolean) {}
            override fun setLockedRecording(isLocked: Boolean) {}
        }

        val uiState = CaptureUiState.Ready(
            videoRecordingState = VideoRecordingState.Inactive(),
            externalCaptureMode = ExternalCaptureMode.Standard,
            captureModeToggleUiState = CaptureModeToggleUiState.Unavailable,
            captureButtonUiState = co.dmnk.filmic.ui.uistate.capture
                .CaptureButtonUiState.Enabled.Idle(CaptureMode.STANDARD)
        )

        composeTestRule.setContent {
            ContentScreen(
                captureUiState = uiState,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
                histogramData = null,
                captureController = dummyCaptureController
            )
        }

        composeTestRule.waitForIdle()

        // Find the Android View that hosts the compose content
        val view = composeTestRule.activity.findViewById<android.view.ViewGroup>(
            android.R.id.content
        ).getChildAt(0)

        // Dispatch real Android key events to trigger CaptureKeyHandler
        val downEvent = AndroidKeyEvent(
            AndroidKeyEvent.ACTION_DOWN,
            AndroidKeyEvent.KEYCODE_VOLUME_DOWN
        )
        val upEvent = AndroidKeyEvent(
            AndroidKeyEvent.ACTION_UP,
            AndroidKeyEvent.KEYCODE_VOLUME_DOWN
        )

        view.dispatchKeyEvent(downEvent)
        view.dispatchKeyEvent(upEvent)

        composeTestRule.waitForIdle()

        // In Robolectric, UnhandledKeyEventListener might require explicit reflection
        // if dispatchKeyEvent doesn't reach it
        if (!captureCalled) {
            try {
                val method = View::class.java.getDeclaredMethod(
                    "dispatchUnhandledKeyEvent",
                    AndroidKeyEvent::class.java
                )
                method.isAccessible = true
                method.invoke(view, downEvent)
                method.invoke(view, upEvent)
            } catch (e: Exception) {
                // Ignore reflection errors
            }
            composeTestRule.waitForIdle()
        }

        assertThat(captureCalled).isTrue()
    }
}
