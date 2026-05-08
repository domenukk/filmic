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
package co.dmnk.filmic.ui.components.capture

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class DialButtonGestureTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun dialGestures_click_triggersOnClick() {
        var clicked = false
        composeTestRule.setContent {
            Box(
                modifier = Modifier
                    .size(100.dp)
                    .dialGestures(
                        onClick = { clicked = true },
                        onSwipeUp = null,
                        onSwipeDown = null,
                        onHorizontalDrag = null,
                        onDragStart = null,
                        onDragEnd = null,
                        onShowAutoIndicatorChange = {}
                    )
                    .testTag("test_box")
            )
        }

        composeTestRule.onNodeWithTag("test_box").performClick()

        assert(clicked)
    }

    @Test
    fun dialGestures_swipeUp_triggersOnSwipeUp() {
        var swipedUp = false
        composeTestRule.setContent {
            Box(
                modifier = Modifier
                    .size(100.dp)
                    .dialGestures(
                        onClick = {},
                        onSwipeUp = { swipedUp = true },
                        onSwipeDown = null,
                        onHorizontalDrag = null,
                        onDragStart = null,
                        onDragEnd = null,
                        onShowAutoIndicatorChange = {}
                    )
                    .testTag("test_box")
            )
        }

        composeTestRule.onNodeWithTag("test_box").performTouchInput {
            down(center)
            moveTo(center - Offset(0f, 100f))
            up()
        }

        assert(swipedUp)
    }

    @Test
    fun dialGestures_swipeDown_triggersOnSwipeDown() {
        var swipedDown = false
        composeTestRule.setContent {
            Box(
                modifier = Modifier
                    .size(100.dp)
                    .dialGestures(
                        onClick = {},
                        onSwipeUp = null,
                        onSwipeDown = { swipedDown = true },
                        onHorizontalDrag = null,
                        onDragStart = null,
                        onDragEnd = null,
                        onShowAutoIndicatorChange = {}
                    )
                    .testTag("test_box")
            )
        }

        composeTestRule.onNodeWithTag("test_box").performTouchInput {
            down(center)
            moveTo(center + Offset(0f, 100f))
            up()
        }

        assert(swipedDown)
    }

    @Test
    fun dialGestures_horizontalDrag_triggersOnHorizontalDrag() {
        var dragDelta = 0f
        composeTestRule.setContent {
            Box(
                modifier = Modifier
                    .size(100.dp)
                    .dialGestures(
                        onClick = {},
                        onSwipeUp = null,
                        onSwipeDown = null,
                        onHorizontalDrag = { dragDelta += it },
                        onDragStart = null,
                        onDragEnd = null,
                        onShowAutoIndicatorChange = {}
                    )
                    .testTag("test_box")
            )
        }

        composeTestRule.onNodeWithTag("test_box").performTouchInput {
            down(center)
            moveTo(center - Offset(50f, 0f))
            up()
        }

        assert(dragDelta < 0f)
    }
}
