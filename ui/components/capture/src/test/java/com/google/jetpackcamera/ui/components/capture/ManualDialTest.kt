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

import android.content.Context
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import com.google.common.truth.Truth.assertThat
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import androidx.compose.ui.test.ExperimentalTestApi
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(instrumentedPackages = ["androidx.loader.content"])
class ManualDialTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun manualDial_dragRight_decreasesValue() {
        var value = 50
        composeTestRule.setContent {
            val context = LocalContext.current
            val testView = remember { TestView(context) }
            
            CompositionLocalProvider(LocalView provides testView) {
                var stateValue by remember { mutableStateOf(50) }
                ManualDial(
                    modifier = Modifier.testTag("ManualDial"),
                    range = 0..100,
                    value = stateValue,
                    onValueChange = {
                        stateValue = it
                        value = it
                    },
                    label = "Test Dial"
                )
            }
        }

        // Dragging right by 100 pixels should decrease value by 5 (100 / 20)
        composeTestRule.onNodeWithTag("ManualDial").performTouchInput {
            swipe(
                start = center,
                end = center + Offset(100f, 0f),
                durationMillis = 200
            )
        }

        composeTestRule.waitForIdle()

        assertThat(value).isLessThan(50)
    }

    @Test
    fun manualDial_dragLeft_increasesValue() {
        var value = 50
        composeTestRule.setContent {
            val context = LocalContext.current
            val testView = remember { TestView(context) }
            
            CompositionLocalProvider(LocalView provides testView) {
                var stateValue by remember { mutableStateOf(50) }
                ManualDial(
                    modifier = Modifier.testTag("ManualDial"),
                    range = 0..100,
                    value = stateValue,
                    onValueChange = {
                        stateValue = it
                        value = it
                    },
                    label = "Test Dial"
                )
            }
        }

        // Dragging left by 100 pixels should increase value by 5 (100 / 20)
        composeTestRule.onNodeWithTag("ManualDial").performTouchInput {
            swipe(
                start = center,
                end = center - Offset(100f, 0f),
                durationMillis = 200
            )
        }

        composeTestRule.waitForIdle()

        assertThat(value).isGreaterThan(50)
    }

    class TestView(context: Context) : View(context) {
        var hapticCount = 0
        override fun performHapticFeedback(feedbackConstant: Int): Boolean {
            if (feedbackConstant == HapticFeedbackConstants.CLOCK_TICK) {
                hapticCount++
            }
            return super.performHapticFeedback(feedbackConstant)
        }
    }

    @Test
    fun manualDial_hapticFeedback_onTick() {
        var hapticCount = 0
        composeTestRule.setContent {
            val context = LocalContext.current
            val testView = remember {
                object : View(context) {
                    override fun performHapticFeedback(feedbackConstant: Int): Boolean {
                        if (feedbackConstant == HapticFeedbackConstants.CLOCK_TICK) {
                            hapticCount++
                        }
                        return true
                    }
                }
            }
            
            CompositionLocalProvider(LocalView provides testView) {
                var stateValue by remember { mutableStateOf(50) }
                ManualDial(
                    modifier = Modifier.testTag("ManualDial"),
                    range = 0..100,
                    value = stateValue,
                    onValueChange = {
                        stateValue = it
                    },
                    label = "Test Dial"
                )
            }
        }

        composeTestRule.onNodeWithTag("ManualDial").performTouchInput {
            swipe(
                start = center,
                end = center + Offset(100f, 0f),
                durationMillis = 200
            )
        }
        composeTestRule.waitForIdle()

        assertThat(hapticCount).isGreaterThan(0)
    }
}
