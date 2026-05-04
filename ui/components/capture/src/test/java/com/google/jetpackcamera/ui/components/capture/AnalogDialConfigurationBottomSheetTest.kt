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

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(instrumentedPackages = ["androidx.loader.content"])
class AnalogDialConfigurationBottomSheetTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun bottomSheet_displaysAllSlidersAndSaves() {
        var savedPresetName = ""
        var dismissed = false

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = { dismissed = true },
                temperature = 5500f, onTemperatureChange = {},
                tint = 0.5f, onTintChange = {},
                shadowLift = 1.0f, onShadowLiftChange = {},
                highlightRolloff = 0.5f, onHighlightRolloffChange = {},
                saturation = 1.0f, onSaturationChange = {},
                contrast = 1.0f, onContrastChange = {},
                clarity = 1.5f, onClarityChange = {},
                grain = 1.0f, onGrainChange = {},
                vignetteAmount = 0f, onVignetteAmountChange = {},
                hdrIntensity = 0f, onHdrIntensityChange = {},
                curvesMidpoint = 0.5f, onCurvesMidpointChange = {},
                lightLeakIntensity = 0f, onLightLeakIntensityChange = {},
                halationAmount = 0f, onHalationAmountChange = {},
                filmStock = "", onFilmStockChange = {},
                onSavePreset = { name -> savedPresetName = name },
                onLaunchRawPicker = {},
                onExportRecipe = {},
                onImportRecipe = {},
                peakingSensitivity = 0f, onPeakingSensitivityChange = {},
                peakingColor = 0, onPeakingColorChange = {},
                gridEnabled = false, onGridEnabledChange = {},
                zslEnabled = false, onZslEnabledChange = {},
                hiResEnabled = false, onHiResEnabledChange = {},
                burstCount = 8, onBurstCountChange = {},
                zebraStripesEnabled = false, onZebraStripesEnabledChange = {}
            )
        }

        composeTestRule.onNodeWithText("Film Engine Configuration").assertExists()
        composeTestRule.onNodeWithText("Temperature: 5500K").assertExists()
        composeTestRule.onNodeWithText("Tint: 0.50").assertExists()
        composeTestRule.onNodeWithText("Shadows: 1.00").assertExists()
        composeTestRule.onNodeWithText("Highlights: 0.50").assertExists()
        composeTestRule.onNodeWithText("Clarity: 1.50").assertExists()
        composeTestRule.onNodeWithText("Grain: 1.00").assertExists()

        // Test saving
        composeTestRule.onNodeWithText(
            "Save Selected Preset"
        ).performSemanticsAction(SemanticsActions.OnClick)
        composeTestRule.waitForIdle()
        assertEquals("Custom Preset", savedPresetName)
        assertEquals(true, dismissed)
    }

    @Test
    fun bottomSheet_canChangePresetNameAndSave() {
        var savedPresetName = ""

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f, onTemperatureChange = {},
                tint = 0f, onTintChange = {},
                shadowLift = 0f, onShadowLiftChange = {},
                highlightRolloff = 0f, onHighlightRolloffChange = {},
                saturation = 1.0f, onSaturationChange = {},
                contrast = 1.0f, onContrastChange = {},
                clarity = 0f, onClarityChange = {},
                grain = 0f, onGrainChange = {},
                vignetteAmount = 0f, onVignetteAmountChange = {},
                hdrIntensity = 0f, onHdrIntensityChange = {},
                curvesMidpoint = 0.5f, onCurvesMidpointChange = {},
                lightLeakIntensity = 0f, onLightLeakIntensityChange = {},
                halationAmount = 0f, onHalationAmountChange = {},
                filmStock = "", onFilmStockChange = {},
                onSavePreset = { name -> savedPresetName = name },
                onLaunchRawPicker = {},
                onExportRecipe = {},
                onImportRecipe = {},
                peakingSensitivity = 0f, onPeakingSensitivityChange = {},
                peakingColor = 0, onPeakingColorChange = {},
                gridEnabled = false, onGridEnabledChange = {},
                zslEnabled = false, onZslEnabledChange = {},
                hiResEnabled = false, onHiResEnabledChange = {},
                burstCount = 8, onBurstCountChange = {},
                zebraStripesEnabled = false, onZebraStripesEnabledChange = {}
            )
        }

        composeTestRule.onNodeWithTag("PRESET_NAME_FIELD").performTextClearance()
        composeTestRule.onNodeWithTag("PRESET_NAME_FIELD").performTextInput("My Cool Preset")
        composeTestRule.onNodeWithText(
            "Save Selected Preset"
        ).performSemanticsAction(SemanticsActions.OnClick)
        composeTestRule.waitForIdle()
        assertEquals("My Cool Preset", savedPresetName)
    }

    @Test
    fun bottomSheet_slidersCallCallbacks() {
        var temperatureChanged = 5500f
        var tintChanged = 0f

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f, onTemperatureChange = { temperatureChanged = it },
                tint = 0f, onTintChange = { tintChanged = it },
                shadowLift = 0f, onShadowLiftChange = {},
                highlightRolloff = 0f, onHighlightRolloffChange = {},
                saturation = 1.0f, onSaturationChange = {},
                contrast = 1.0f, onContrastChange = {},
                clarity = 0f, onClarityChange = {},
                grain = 0f, onGrainChange = {},
                vignetteAmount = 0f, onVignetteAmountChange = {},
                hdrIntensity = 0f, onHdrIntensityChange = {},
                curvesMidpoint = 0.5f, onCurvesMidpointChange = {},
                lightLeakIntensity = 0f, onLightLeakIntensityChange = {},
                halationAmount = 0f, onHalationAmountChange = {},
                filmStock = "", onFilmStockChange = {},
                onSavePreset = {},
                onLaunchRawPicker = {},
                onExportRecipe = {},
                onImportRecipe = {},
                peakingSensitivity = 0f, onPeakingSensitivityChange = {},
                peakingColor = 0, onPeakingColorChange = {},
                gridEnabled = false, onGridEnabledChange = {},
                zslEnabled = false, onZslEnabledChange = {},
                hiResEnabled = false, onHiResEnabledChange = {},
                burstCount = 8, onBurstCountChange = {},
                zebraStripesEnabled = false, onZebraStripesEnabledChange = {}
            )
        }

        composeTestRule.onNodeWithTag("SLIDER_TEMPERATURE").performTouchInput {
            swipe(
                start = center,
                end = center + Offset(100f, 0f),
                durationMillis = 200
            )
        }
        composeTestRule.waitForIdle()
        assertEquals(true, temperatureChanged > 5500f)

        composeTestRule.onNodeWithTag("SLIDER_TINT").performTouchInput {
            swipe(
                start = center,
                end = center + Offset(100f, 0f),
                durationMillis = 200
            )
        }
        composeTestRule.waitForIdle()
        assertEquals(true, tintChanged > 0f)
    }
}
