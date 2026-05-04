package com.google.jetpackcamera.feature.preview

import android.view.KeyEvent as AndroidKeyEvent
import android.view.View
import androidx.compose.ui.input.key.NativeKeyEvent
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.printToLog
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.requestFocus
import com.google.jetpackcamera.model.CaptureMode
import com.google.jetpackcamera.ui.controller.CaptureController
import com.google.jetpackcamera.ui.uistate.capture.compound.CaptureUiState
import com.google.jetpackcamera.ui.uistate.capture.ScreenFlashUiState
import com.google.jetpackcamera.core.camera.VideoRecordingState
import com.google.jetpackcamera.model.ExternalCaptureMode
import com.google.jetpackcamera.ui.uistate.capture.CaptureModeToggleUiState
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import androidx.compose.ui.test.junit4.createComposeRule

import com.google.jetpackcamera.model.CaptureEvent
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel

import androidx.compose.ui.test.ExperimentalTestApi

import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.activity.ComponentActivity
import com.google.common.truth.Truth.assertThat

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(instrumentedPackages = ["androidx.loader.content"])
class PreviewScreenTest {

    @get:Rule
    val composeTestRule = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun volumeDown_triggersImageCapture() {
        var captureCalled = false

        val dummyCaptureController = object : CaptureController {
            override val captureEvents: ReceiveChannel<CaptureEvent> = Channel()
            override fun captureImage(contentResolver: android.content.ContentResolver) {
                captureCalled = true
            }
            override fun startVideoRecording() {}
            override fun stopVideoRecording() {}
            override fun setPaused(isPaused: Boolean) {}
            override fun setAudioEnabled(isAudioEnabled: Boolean) {}
            override fun setLockedRecording(isLocked: Boolean) {}
        }

        val uiState = CaptureUiState.Ready(
            videoRecordingState = VideoRecordingState.Inactive(),
            externalCaptureMode = ExternalCaptureMode.Standard,
            captureModeToggleUiState = CaptureModeToggleUiState.Unavailable,
            captureButtonUiState = com.google.jetpackcamera.ui.uistate.capture
                .CaptureButtonUiState.Enabled.Idle(CaptureMode.STANDARD)
        )

        composeTestRule.setContent {
            ContentScreen(
                captureUiState = uiState,
                screenFlashUiState = ScreenFlashUiState(),
                surfaceRequest = null,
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
            AndroidKeyEvent.ACTION_DOWN, AndroidKeyEvent.KEYCODE_VOLUME_DOWN
        )
        val upEvent = AndroidKeyEvent(
            AndroidKeyEvent.ACTION_UP, AndroidKeyEvent.KEYCODE_VOLUME_DOWN
        )
        
        view.dispatchKeyEvent(downEvent)
        view.dispatchKeyEvent(upEvent)
        
        composeTestRule.waitForIdle()
        
        // In Robolectric, UnhandledKeyEventListener might require explicit reflection
        // if dispatchKeyEvent doesn't reach it
        if (!captureCalled) {
            try {
                val method = View::class.java.getDeclaredMethod(
                    "dispatchUnhandledKeyEvent", AndroidKeyEvent::class.java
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
