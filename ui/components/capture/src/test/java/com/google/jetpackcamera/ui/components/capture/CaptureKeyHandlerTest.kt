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

import android.view.KeyEvent
import android.view.View
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.google.common.truth.Truth.assertThat
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(instrumentedPackages = ["androidx.loader.content"])
class CaptureKeyHandlerTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun volumeDown_triggersOnPressAndOnRelease() {
        var pressedSource: CaptureSource? = null
        var releasedSource: CaptureSource? = null
        var composeView: View? = null

        composeTestRule.setContent {
            composeView = LocalView.current
            CaptureKeyHandler(
                onPress = { pressedSource = it },
                onRelease = { releasedSource = it }
            )
        }

        composeTestRule.waitForIdle()

        val downEvent = KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN)
        val upEvent = KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_VOLUME_DOWN)

        // Try standard dispatch first
        composeView?.dispatchKeyEvent(downEvent)
        composeView?.dispatchKeyEvent(upEvent)
        composeTestRule.waitForIdle()

        // In Robolectric, UnhandledKeyEventListener might require explicit reflection if
        // dispatchKeyEvent doesn't reach it
        if (pressedSource == null) {
            try {
                val method = View::class.java.getDeclaredMethod(
                    "dispatchUnhandledKeyEvent",
                    KeyEvent::class.java
                )
                method.isAccessible = true
                method.invoke(composeView, downEvent)
                method.invoke(composeView, upEvent)
            } catch (e: Exception) {
                // Ignore reflection errors
            }
        }

        composeTestRule.waitForIdle()

        assertThat(pressedSource).isEqualTo(CaptureSource.VOLUME_DOWN)
        assertThat(releasedSource).isEqualTo(CaptureSource.VOLUME_DOWN)
    }
}
