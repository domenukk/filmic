package com.google.jetpackcamera.ui.components.capture

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class QuickDialStripTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun quickDialStrip_displaysItems() {
        composeTestRule.setContent {
            QuickDialStrip(
                iso = 100, 
                onIsoChange = {},
                exposureCompensation = 0, 
                onExposureCompensationChange = {},
                whiteBalance = 5000, 
                onWhiteBalanceChange = {},
                onDialDrag = { _, _ -> }
            )
        }
        
        composeTestRule.onNodeWithText("ISO").assertExists()
        composeTestRule.onNodeWithText("EV").assertExists()
        composeTestRule.onNodeWithText("WB").assertExists()
        composeTestRule.onNodeWithText("MF").assertExists()
    }
}
