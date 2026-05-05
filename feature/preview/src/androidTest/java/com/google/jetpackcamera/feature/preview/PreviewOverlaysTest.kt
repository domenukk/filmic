package com.google.jetpackcamera.feature.preview

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.assertIsDisplayed
import org.junit.Rule
import org.junit.Test

class PreviewOverlaysTest {
    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun statusTag_displaysText() {
        composeTestRule.setContent {
            StatusTag(text = "PEAK", color = Color.Red)
        }
        
        composeTestRule.onNodeWithText("PEAK").assertIsDisplayed()
    }

    @Test
    fun numericalOverlay_displaysLabelAndValue() {
        composeTestRule.setContent {
            NumericalOverlay(draggedLabel = "ISO", draggedValue = "400")
        }
        
        composeTestRule.onNodeWithText("ISO").assertIsDisplayed()
        composeTestRule.onNodeWithText("400").assertIsDisplayed()
    }

    @Test
    fun monitoringToolStatusIndicators_displaysTagsBasedOnState() {
        composeTestRule.setContent {
            MonitoringToolStatusIndicators(
                peakingSensitivity = 1.0f,
                zebraStripesEnabled = true,
                zslEnabled = false,
                hiResEnabled = true
            )
        }
        
        composeTestRule.onNodeWithText("PEAK").assertIsDisplayed()
        composeTestRule.onNodeWithText("ZEBRA").assertIsDisplayed()
        composeTestRule.onNodeWithText("HI-RES").assertIsDisplayed()
    }
}
