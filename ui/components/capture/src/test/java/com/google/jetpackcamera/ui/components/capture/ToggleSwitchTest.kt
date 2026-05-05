package com.google.jetpackcamera.ui.components.capture

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ToggleSwitchTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun toggleSwitch_toggles() {
        var checked = false
        composeTestRule.setContent {
            ToggleSwitch(
                checked = checked,
                onCheckedChange = { checked = it },
                leftIconDescription = "left",
                rightIconDescription = "right"
            )
        }
        
        composeTestRule.onNodeWithContentDescription("left").assertExists()
        composeTestRule.onNodeWithContentDescription("left").performClick()
        assertTrue(checked)
    }
}
