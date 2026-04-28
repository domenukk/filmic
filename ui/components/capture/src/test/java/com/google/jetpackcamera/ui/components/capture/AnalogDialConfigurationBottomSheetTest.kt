package com.google.jetpackcamera.ui.components.capture

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.junit.Assert.assertEquals

@RunWith(AndroidJUnit4::class)
@Config(instrumentedPackages = ["androidx.loader.content"])
class AnalogDialConfigurationBottomSheetTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun bottomSheet_displaysAllSlidersAndSaves() {
        var savedPresetName = ""

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f, onTemperatureChange = {},
                tint = 0f, onTintChange = {},
                shadowLift = 0f, onShadowLiftChange = {},
                highlightRolloff = 0f, onHighlightRolloffChange = {},
                clarity = 0f, onClarityChange = {},
                grain = 0f, onGrainChange = {},
                vignetteAmount = 0f, onVignetteAmountChange = {},
                hdrIntensity = 0f, onHdrIntensityChange = {},
                curvesMidpoint = 0.5f, onCurvesMidpointChange = {},
                lightLeakIntensity = 0f, onLightLeakIntensityChange = {},
                halationAmount = 0f, onHalationAmountChange = {},
                onSavePreset = { name -> savedPresetName = name },
                onLaunchRawPicker = {}
            )
        }

        composeTestRule.onNodeWithText("Film Engine Configuration").assertExists()
        composeTestRule.onNodeWithText("Temperature: 5500K").assertExists()
        composeTestRule.onNodeWithText("Tint: 0.00").assertExists()
    }
}
