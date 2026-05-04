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

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AnalogDialConfigurationBottomSheet(
    onDismiss: () -> Unit,
    temperature: Float,
    onTemperatureChange: (Float) -> Unit,
    tint: Float,
    onTintChange: (Float) -> Unit,
    shadowLift: Float,
    onShadowLiftChange: (Float) -> Unit,
    highlightRolloff: Float,
    onHighlightRolloffChange: (Float) -> Unit,
    clarity: Float,
    onClarityChange: (Float) -> Unit,
    grain: Float,
    onGrainChange: (Float) -> Unit,
    vignetteAmount: Float,
    onVignetteAmountChange: (Float) -> Unit,
    hdrIntensity: Float,
    onHdrIntensityChange: (Float) -> Unit,
    curvesMidpoint: Float,
    onCurvesMidpointChange: (Float) -> Unit,
    lightLeakIntensity: Float,
    onLightLeakIntensityChange: (Float) -> Unit,
    halationAmount: Float,
    onHalationAmountChange: (Float) -> Unit,
    onSavePreset: (String) -> Unit,
    onLaunchRawPicker: () -> Unit,
    peakingSensitivity: Float,
    onPeakingSensitivityChange: (Float) -> Unit,
    zebraStripesEnabled: Boolean,
    onZebraStripesEnabledChange: (Boolean) -> Unit
) {
    var presetName by remember { mutableStateOf("Custom Preset") }

    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp)
                .testTag("ANALOG_DIAL_CONFIG_BOTTOM_SHEET")
        ) {
            Text(text = "Film Engine Configuration")
            Spacer(modifier = Modifier.height(16.dp))
            
            Text(text = "Presets:")
            androidx.compose.foundation.lazy.LazyRow(modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                androidx.compose.foundation.lazy.items(com.google.jetpackcamera.core.camera.RecipeLibrary.ALL_RECIPES) { recipe ->
                    Button(
                        onClick = {
                            onTemperatureChange(recipe.temperature ?: 5500f)
                            onTintChange(recipe.tint ?: 0f)
                            onShadowLiftChange(recipe.shadowLift ?: 0f)
                            onHighlightRolloffChange(recipe.highlightRolloff ?: 0f)
                            onClarityChange(recipe.clarity ?: 0f)
                            onGrainChange(recipe.grainAmount ?: 0f)
                            onVignetteAmountChange(recipe.vignetteAmount ?: 0f)
                            onHdrIntensityChange(recipe.hdrIntensity ?: 0f)
                            onCurvesMidpointChange(recipe.curvesMidpoint ?: 0.5f)
                            onLightLeakIntensityChange(recipe.lightLeakIntensity ?: 0f)
                            onHalationAmountChange(recipe.halationAmount ?: 0f)
                        },
                        modifier = Modifier.padding(end = 8.dp)
                    ) {
                        Text(recipe.filmStock ?: "Unknown")
                    }
                }
            }
            Spacer(modifier = Modifier.height(16.dp))

            // Professional Monitor Tools
            Text(text = "Focus Peaking Sensitivity: ${"%.2f".format(peakingSensitivity)}")
            Slider(
                value = peakingSensitivity,
                onValueChange = onPeakingSensitivityChange,
                valueRange = 0f..100f
            )
            Spacer(modifier = Modifier.height(8.dp))

            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "Zebra Stripes (Overexposure Warning)")
                Spacer(modifier = Modifier.weight(1f))
                ToggleSwitch(
                    checked = zebraStripesEnabled,
                    onCheckedChange = onZebraStripesEnabledChange
                )
            }
            Spacer(modifier = Modifier.height(16.dp))

            // External image import pipeline trigger
            Button(
                onClick = onLaunchRawPicker,
                modifier = Modifier.fillMaxWidth().padding(bottom = 16.dp)
            ) {
                Text(text = "Process External Storage RAW/DNG")
            }

            OutlinedTextField(
                value = presetName,
                onValueChange = { presetName = it },
                label = { Text("Preset Name") },
                modifier = Modifier.fillMaxWidth().testTag("PRESET_NAME_FIELD")
            )
            Spacer(modifier = Modifier.height(8.dp))

            Text(text = "Temperature: ${temperature.toInt()}K")
            Slider(
                value = temperature,
                onValueChange = onTemperatureChange,
                valueRange = 2000f..10000f,
                modifier = Modifier.testTag("SLIDER_TEMPERATURE")
            )

            Text(text = "Tint: ${"%.2f".format(tint)}")
            Slider(
                value = tint,
                onValueChange = onTintChange,
                valueRange = -1f..1f,
                modifier = Modifier.testTag("SLIDER_TINT")
            )

            Text(text = "Shadows: ${"%.2f".format(shadowLift)}")
            Slider(
                value = shadowLift,
                onValueChange = onShadowLiftChange,
                valueRange = -1f..3f,
                modifier = Modifier.testTag("SLIDER_SHADOWS")
            )

            Text(text = "Highlights: ${"%.2f".format(highlightRolloff)}")
            Slider(
                value = highlightRolloff,
                onValueChange = onHighlightRolloffChange,
                valueRange = -1f..2f,
                modifier = Modifier.testTag("SLIDER_HIGHLIGHTS")
            )

            Text(text = "Clarity: ${"%.2f".format(clarity)}")
            Slider(
                value = clarity,
                onValueChange = onClarityChange,
                valueRange = -1f..3f,
                modifier = Modifier.testTag("SLIDER_CLARITY")
            )

            Text(text = "Grain: ${"%.2f".format(grain)}")
            Slider(
                value = grain,
                onValueChange = onGrainChange,
                valueRange = 0f..2f,
                modifier = Modifier.testTag("SLIDER_GRAIN")
            )

            Text(text = "Vignetting: ${"%.2f".format(vignetteAmount)}")
            Slider(
                value = vignetteAmount,
                onValueChange = onVignetteAmountChange,
                valueRange = 0f..2f,
                modifier = Modifier.testTag("SLIDER_VIGNETTE")
            )

            Text(text = "HDR Intensity: ${"%.2f".format(hdrIntensity)}")
            Slider(
                value = hdrIntensity,
                onValueChange = onHdrIntensityChange,
                valueRange = 0f..3f,
                modifier = Modifier.testTag("SLIDER_HDR")
            )

            Text(text = "Curves Midpoint Pivot: ${"%.2f".format(curvesMidpoint)}")
            Slider(
                value = curvesMidpoint,
                onValueChange = onCurvesMidpointChange,
                valueRange = 0.1f..0.9f,
                modifier = Modifier.testTag("SLIDER_CURVES")
            )

            Text(text = "Nostalgic Light Leaks: ${"%.2f".format(lightLeakIntensity)}")
            Slider(
                value = lightLeakIntensity,
                onValueChange = onLightLeakIntensityChange,
                valueRange = 0f..2f,
                modifier = Modifier.testTag("SLIDER_LIGHT_LEAK")
            )

            Text(text = "Halation Bloom: ${"%.2f".format(halationAmount)}")
            Slider(
                value = halationAmount,
                onValueChange = onHalationAmountChange,
                valueRange = 0f..2f,
                modifier = Modifier.testTag("SLIDER_HALATION")
            )

            Spacer(modifier = Modifier.height(16.dp))

            Button(
                onClick = {
                    onSavePreset(presetName)
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth()
            ) {
                Text(text = "Save Selected Preset")
            }
            Spacer(modifier = Modifier.height(30.dp))
        }
    }
}
