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

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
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
                temperature = 5500f,
                onTemperatureChange = {},
                tint = 0.5f,
                onTintChange = {},
                shadowLift = 1.0f,
                onShadowLiftChange = {},
                highlightRolloff = 0.5f,
                onHighlightRolloffChange = {},
                saturation = 1.0f,
                onSaturationChange = {},
                contrast = 1.0f,
                onContrastChange = {},
                clarity = 1.5f,
                onClarityChange = {},
                grain = 1.0f,
                onGrainChange = {},
                vignetteAmount = 0f,
                onVignetteAmountChange = {},
                hdrIntensity = 0f,
                onHdrIntensityChange = {},
                curvesMidpoint = 0.5f,
                onCurvesMidpointChange = {},
                lightLeakIntensity = 0f,
                onLightLeakIntensityChange = {},
                halationAmount = 0f,
                onHalationAmountChange = {},
                denoiseChroma = 1.0f,
                onDenoiseChromaChange = {},
                sharpening = 0.0f,
                onSharpeningChange = {},
                denoiseLuma = 1.0f,
                onDenoiseLumaChange = {},
                facePriorityWeight = 0.0f,
                onFacePriorityWeightChange = {},
                grainRoughness = 0.5f,
                onGrainRoughnessChange = {},
                grainColorCorrelation = 0.0f,
                onGrainColorCorrelationChange = {},
                chromaticAberrationAmount = 0.0f,
                onChromaticAberrationAmountChange = {},
                lensDistortionAmount = 0.0f,
                onLensDistortionAmountChange = {},
                filmStock = "",
                onFilmStockChange = {},
                onSavePreset = { name -> savedPresetName = name },
                onLaunchRawPicker = {},
                onLaunchVideoPicker = {},
                onExportRecipe = {},
                onImportRecipe = {},
                logMode = false,
                onLogModeChange = {},
                tonemapMode = 0,
                onTonemapModeChange = {},
                smartAwb = false,
                onSmartAwbChange = {}

            )
        }

        composeTestRule.onNodeWithText("Temperature: 5500K").assertExists()
        composeTestRule.onNodeWithText("Tint: 0.50").assertExists()
        composeTestRule.onNodeWithText("Shadows: 1.00").assertExists()
        composeTestRule.onNodeWithText("Highlights: 0.50").assertExists()
        composeTestRule.onNodeWithText("Clarity: 1.50").assertExists()
        composeTestRule.onNodeWithText("Grain: 1.00").assertExists()

        // Test saving
        composeTestRule.onNodeWithText(
            "Save Selected Preset"
        ).performSemanticsAction(
            SemanticsActions.OnClick
        )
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
                temperature = 5500f,
                onTemperatureChange = {},
                tint = 0f,
                onTintChange = {},
                shadowLift = 0f,
                onShadowLiftChange = {},
                highlightRolloff = 0f,
                onHighlightRolloffChange = {},
                saturation = 1.0f,
                onSaturationChange = {},
                contrast = 1.0f,
                onContrastChange = {},
                clarity = 0f,
                onClarityChange = {},
                grain = 0f,
                onGrainChange = {},
                vignetteAmount = 0f,
                onVignetteAmountChange = {},
                hdrIntensity = 0f,
                onHdrIntensityChange = {},
                curvesMidpoint = 0.5f,
                onCurvesMidpointChange = {},
                lightLeakIntensity = 0f,
                onLightLeakIntensityChange = {},
                halationAmount = 0f,
                onHalationAmountChange = {},
                denoiseChroma = 1.0f,
                onDenoiseChromaChange = {},
                sharpening = 0.0f,
                onSharpeningChange = {},
                denoiseLuma = 1.0f,
                onDenoiseLumaChange = {},
                facePriorityWeight = 0.0f,
                onFacePriorityWeightChange = {},
                grainRoughness = 0.5f,
                onGrainRoughnessChange = {},
                grainColorCorrelation = 0.0f,
                onGrainColorCorrelationChange = {},
                chromaticAberrationAmount = 0.0f,
                onChromaticAberrationAmountChange = {},
                lensDistortionAmount = 0.0f,
                onLensDistortionAmountChange = {},
                filmStock = "",
                onFilmStockChange = {},
                onSavePreset = { name -> savedPresetName = name },
                onLaunchRawPicker = {},
                onLaunchVideoPicker = {},
                onExportRecipe = {},
                onImportRecipe = {},
                logMode = false,
                onLogModeChange = {},
                tonemapMode = 0,
                onTonemapModeChange = {},
                smartAwb = false,
                onSmartAwbChange = {}

            )
        }

        composeTestRule.onNodeWithTag("PRESET_NAME_FIELD").performTextClearance()
        composeTestRule.onNodeWithTag("PRESET_NAME_FIELD").performTextInput("My Cool Preset")
        composeTestRule.onNodeWithText(
            "Save Selected Preset"
        ).performSemanticsAction(
            SemanticsActions.OnClick
        )
        composeTestRule.waitForIdle()
        assertEquals("My Cool Preset", savedPresetName)
    }

//    @Test
//    fun bottomSheet_changingControlsUpdatesState() {
//        var finalTemperature = 5500f
//        var finalTint = 0.5f
//
//        composeTestRule.setContent {
//            val temperatureState = remember { mutableStateOf(5500f) }
//            val tintState = remember { mutableStateOf(0.5f) }
//
//            AnalogDialConfigurationBottomSheet(
//                onDismiss = {},
//                temperature = temperatureState.value,
//                onTemperatureChange = {
//                    temperatureState.value = it
//                    finalTemperature = it
//                },
//                tint = tintState.value,
//                onTintChange = {
//                    tintState.value = it
//                    finalTint = it
//                },
//                shadowLift = 0f,
//                onShadowLiftChange = {},
//                highlightRolloff = 0f,
//                onHighlightRolloffChange = {},
//                saturation = 1.0f,
//                onSaturationChange = {},
//                contrast = 1.0f,
//                onContrastChange = {},
//                clarity = 0f,
//                onClarityChange = {},
//                grain = 0f,
//                onGrainChange = {},
//                vignetteAmount = 0f,
//                onVignetteAmountChange = {},
//                hdrIntensity = 0f,
//                onHdrIntensityChange = {},
//                curvesMidpoint = 0.5f,
//                onCurvesMidpointChange = {},
//                lightLeakIntensity = 0f,
//                onLightLeakIntensityChange = {},
//                halationAmount = 0f,
//                onHalationAmountChange = {},
//                denoiseChroma = 1.0f,
//                onDenoiseChromaChange = {},
//                sharpening = 0.0f,
//                onSharpeningChange = {},
//                denoiseLuma = 1.0f,
//                onDenoiseLumaChange = {},
//                facePriorityWeight = 0.0f,
//                onFacePriorityWeightChange = {},
//                grainRoughness = 0.5f,
//                onGrainRoughnessChange = {},
//                grainColorCorrelation = 0.0f,
//                onGrainColorCorrelationChange = {},
//                chromaticAberrationAmount = 0.0f,
//                onChromaticAberrationAmountChange = {},
//                lensDistortionAmount = 0.0f,
//                onLensDistortionAmountChange = {},
//                logMode = false,
//                onLogModeChange = {},
//                filmStock = "",
//                onFilmStockChange = {},
//                onSavePreset = {},
//                onLaunchRawPicker = {},
//                onLaunchVideoPicker = {},
//                onExportRecipe = {},
//                onImportRecipe = {}
//            )
//        }
//
//        // Set progress on temperature to increase
//        composeTestRule.onNodeWithTag(
//            "SLIDER_TEMPERATURE"
//        ).performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.SetProgress) {
//            it(6000f)
//        }
//
//        composeTestRule.waitForIdle()
//        assertThat(finalTemperature).isEqualTo(6000f)
//
//        // Set progress on tint to decrease
//        composeTestRule.onNodeWithTag(
//            "SLIDER_TINT"
//        ).performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.SetProgress) {
//            it(20f)
//        }
//
//        composeTestRule.waitForIdle()
//        assertThat(finalTint).isEqualTo(0.2f)
//    }

    @Test
    fun bottomSheet_canToggleLogMode() {
        var logMode = false

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f,
                onTemperatureChange = {},
                tint = 0f,
                onTintChange = {},
                shadowLift = 0f,
                onShadowLiftChange = {},
                highlightRolloff = 0f,
                onHighlightRolloffChange = {},
                saturation = 1.0f,
                onSaturationChange = {},
                contrast = 1.0f,
                onContrastChange = {},
                clarity = 0f,
                onClarityChange = {},
                grain = 0f,
                onGrainChange = {},
                vignetteAmount = 0f,
                onVignetteAmountChange = {},
                hdrIntensity = 0f,
                onHdrIntensityChange = {},
                curvesMidpoint = 0.5f,
                onCurvesMidpointChange = {},
                lightLeakIntensity = 0f,
                onLightLeakIntensityChange = {},
                halationAmount = 0f,
                onHalationAmountChange = {},
                denoiseChroma = 1.0f,
                onDenoiseChromaChange = {},
                sharpening = 0.0f,
                onSharpeningChange = {},
                denoiseLuma = 1.0f,
                onDenoiseLumaChange = {},
                facePriorityWeight = 0.0f,
                onFacePriorityWeightChange = {},
                grainRoughness = 0.5f,
                onGrainRoughnessChange = {},
                grainColorCorrelation = 0.0f,
                onGrainColorCorrelationChange = {},
                chromaticAberrationAmount = 0.0f,
                onChromaticAberrationAmountChange = {},
                lensDistortionAmount = 0.0f,
                onLensDistortionAmountChange = {},
                logMode = logMode,
                onLogModeChange = { logMode = it },
                tonemapMode = 0,
                onTonemapModeChange = {},
                smartAwb = false,
                onSmartAwbChange = {},
                filmStock = "",
                onFilmStockChange = {},
                onSavePreset = {},
                onLaunchRawPicker = {},
                onLaunchVideoPicker = {},
                onExportRecipe = {},
                onImportRecipe = {}
            )
        }

        composeTestRule.onNodeWithTag("SWITCH_LOG_MODE").assertExists()

        composeTestRule.onNodeWithTag("SWITCH_LOG_MODE").performSemanticsAction(
            SemanticsActions.OnClick
        )
        composeTestRule.waitForIdle()
        assertEquals(true, logMode)
    }

    @Test
    fun bottomSheet_canChangeToneMappingMode() {
        var selectedMode = 0

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f,
                onTemperatureChange = {},
                tint = 0f,
                onTintChange = {},
                shadowLift = 0f,
                onShadowLiftChange = {},
                highlightRolloff = 0f,
                onHighlightRolloffChange = {},
                saturation = 1.0f,
                onSaturationChange = {},
                contrast = 1.0f,
                onContrastChange = {},
                clarity = 0f,
                onClarityChange = {},
                grain = 0f,
                onGrainChange = {},
                vignetteAmount = 0f,
                onVignetteAmountChange = {},
                hdrIntensity = 0f,
                onHdrIntensityChange = {},
                curvesMidpoint = 0.5f,
                onCurvesMidpointChange = {},
                lightLeakIntensity = 0f,
                onLightLeakIntensityChange = {},
                halationAmount = 0f,
                onHalationAmountChange = {},
                denoiseChroma = 1.0f,
                onDenoiseChromaChange = {},
                sharpening = 0.0f,
                onSharpeningChange = {},
                denoiseLuma = 1.0f,
                onDenoiseLumaChange = {},
                facePriorityWeight = 0.0f,
                onFacePriorityWeightChange = {},
                grainRoughness = 0.5f,
                onGrainRoughnessChange = {},
                grainColorCorrelation = 0.0f,
                onGrainColorCorrelationChange = {},
                chromaticAberrationAmount = 0.0f,
                onChromaticAberrationAmountChange = {},
                lensDistortionAmount = 0.0f,
                onLensDistortionAmountChange = {},
                logMode = false,
                onLogModeChange = {},
                tonemapMode = selectedMode,
                onTonemapModeChange = { selectedMode = it },
                smartAwb = false,
                onSmartAwbChange = {},
                filmStock = "",
                onFilmStockChange = {},
                onSavePreset = {},
                onLaunchRawPicker = {},
                onLaunchVideoPicker = {},
                onExportRecipe = {},
                onImportRecipe = {}
            )
        }

        composeTestRule.onNodeWithText("ACES").performSemanticsAction(
            SemanticsActions.OnClick
        )
        composeTestRule.waitForIdle()
        assertEquals(1, selectedMode)

        composeTestRule.onNodeWithText("Reinhard").performSemanticsAction(
            SemanticsActions.OnClick
        )
        composeTestRule.waitForIdle()
        assertEquals(2, selectedMode)
    }

    @Test
    fun bottomSheet_canChangeAwbMethod() {
        var selectedAwb = false

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f,
                onTemperatureChange = {},
                tint = 0f,
                onTintChange = {},
                shadowLift = 0f,
                onShadowLiftChange = {},
                highlightRolloff = 0f,
                onHighlightRolloffChange = {},
                saturation = 1.0f,
                onSaturationChange = {},
                contrast = 1.0f,
                onContrastChange = {},
                clarity = 0f,
                onClarityChange = {},
                grain = 0f,
                onGrainChange = {},
                vignetteAmount = 0f,
                onVignetteAmountChange = {},
                hdrIntensity = 0f,
                onHdrIntensityChange = {},
                curvesMidpoint = 0.5f,
                onCurvesMidpointChange = {},
                lightLeakIntensity = 0f,
                onLightLeakIntensityChange = {},
                halationAmount = 0f,
                onHalationAmountChange = {},
                denoiseChroma = 1.0f,
                onDenoiseChromaChange = {},
                sharpening = 0.0f,
                onSharpeningChange = {},
                denoiseLuma = 1.0f,
                onDenoiseLumaChange = {},
                facePriorityWeight = 0.0f,
                onFacePriorityWeightChange = {},
                grainRoughness = 0.5f,
                onGrainRoughnessChange = {},
                grainColorCorrelation = 0.0f,
                onGrainColorCorrelationChange = {},
                chromaticAberrationAmount = 0.0f,
                onChromaticAberrationAmountChange = {},
                lensDistortionAmount = 0.0f,
                onLensDistortionAmountChange = {},
                logMode = false,
                onLogModeChange = {},
                tonemapMode = 0,
                onTonemapModeChange = {},
                smartAwb = selectedAwb,
                onSmartAwbChange = { selectedAwb = it },
                filmStock = "",
                onFilmStockChange = {},
                onSavePreset = {},
                onLaunchRawPicker = {},
                onLaunchVideoPicker = {},
                onExportRecipe = {},
                onImportRecipe = {}
            )
        }

        composeTestRule.onNodeWithText("Weighted").performSemanticsAction(
            SemanticsActions.OnClick
        )
        composeTestRule.waitForIdle()
        assertEquals(true, selectedAwb)

        composeTestRule.onNodeWithText("Gray World").performSemanticsAction(
            SemanticsActions.OnClick
        )
        composeTestRule.waitForIdle()
        assertEquals(false, selectedAwb)
    }

    @Test
    fun bottomSheet_carouselSelectionUpdatesFilmStock() {
        var selectedFilmStock = "Standard"

        composeTestRule.setContent {
            AnalogDialConfigurationBottomSheet(
                onDismiss = {},
                temperature = 5500f,
                onTemperatureChange = {},
                tint = 0f,
                onTintChange = {},
                shadowLift = 0f,
                onShadowLiftChange = {},
                highlightRolloff = 0f,
                onHighlightRolloffChange = {},
                saturation = 1.0f,
                onSaturationChange = {},
                contrast = 1.0f,
                onContrastChange = {},
                clarity = 0f,
                onClarityChange = {},
                grain = 0f,
                onGrainChange = {},
                vignetteAmount = 0f,
                onVignetteAmountChange = {},
                hdrIntensity = 0f,
                onHdrIntensityChange = {},
                curvesMidpoint = 0.5f,
                onCurvesMidpointChange = {},
                lightLeakIntensity = 0f,
                onLightLeakIntensityChange = {},
                halationAmount = 0f,
                onHalationAmountChange = {},
                denoiseChroma = 1.0f,
                onDenoiseChromaChange = {},
                sharpening = 0.0f,
                onSharpeningChange = {},
                denoiseLuma = 1.0f,
                onDenoiseLumaChange = {},
                facePriorityWeight = 0.0f,
                onFacePriorityWeightChange = {},
                grainRoughness = 0.5f,
                onGrainRoughnessChange = {},
                grainColorCorrelation = 0.0f,
                onGrainColorCorrelationChange = {},
                chromaticAberrationAmount = 0.0f,
                onChromaticAberrationAmountChange = {},
                lensDistortionAmount = 0.0f,
                onLensDistortionAmountChange = {},
                logMode = false,
                onLogModeChange = {},
                tonemapMode = 0,
                onTonemapModeChange = {},
                smartAwb = false,
                onSmartAwbChange = {},
                filmStock = selectedFilmStock,
                onFilmStockChange = { selectedFilmStock = it },
                onSavePreset = {},
                onLaunchRawPicker = {},
                onLaunchVideoPicker = {},
                onExportRecipe = {},
                onImportRecipe = {}
            )
        }

        composeTestRule.onNodeWithTag("STOCK_BTN_Faded Newsprint").performClick()
        composeTestRule.waitForIdle()
        assertEquals("Faded Newsprint", selectedFilmStock)
    }
}
