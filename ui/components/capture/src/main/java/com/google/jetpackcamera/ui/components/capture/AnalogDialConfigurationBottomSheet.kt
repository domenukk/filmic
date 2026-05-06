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

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.jetpackcamera.core.camera.RecipeLibrary

private val AnalogRed = Color(0xFFE53935)
private val TechnicalGrey = Color(0xFF9E9E9E)

@Composable
private fun RangefinderButton(
    onClick: () -> Unit,
    painter: androidx.compose.ui.graphics.painter.Painter,
    contentDescription: String?,
    isActive: Boolean,
    size: androidx.compose.ui.unit.Dp
) {
    androidx.compose.material3.IconButton(
        onClick = onClick,
        modifier = Modifier.size(size)
    ) {
        androidx.compose.material3.Icon(
            painter = painter,
            contentDescription = contentDescription,
            tint = if (isActive) AnalogRed else TechnicalGrey,
            modifier = Modifier.size(size * 0.8f)
        )
    }
}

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
    saturation: Float,
    onSaturationChange: (Float) -> Unit,
    contrast: Float,
    onContrastChange: (Float) -> Unit,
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
    filmStock: String,
    onFilmStockChange: (String) -> Unit,
    onSavePreset: (String) -> Unit,
    onLaunchRawPicker: () -> Unit,
    onExportRecipe: () -> Unit,
    onImportRecipe: () -> Unit,
    gridEnabled: Boolean,
    onGridEnabledChange: (Boolean) -> Unit,
    zslEnabled: Boolean,
    onZslEnabledChange: (Boolean) -> Unit,
    hiResEnabled: Boolean,
    onHiResEnabledChange: (Boolean) -> Unit,
    burstCount: Int,
    onBurstCountChange: (Int) -> Unit,
    peakingSensitivity: Float,
    onPeakingSensitivityChange: (Float) -> Unit,
    peakingColor: Int,
    onPeakingColorChange: (Int) -> Unit,
    zebraStripesEnabled: Boolean,
    onZebraStripesEnabledChange: (Boolean) -> Unit
) {
    var presetName by remember { mutableStateOf("Custom Preset") }
    var isDraggingSlider by remember { mutableStateOf(false) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = Color.Black.copy(alpha = if (isDraggingSlider) 0.2f else 0.8f)
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp)
                .verticalScroll(rememberScrollState())
                .testTag("ANALOG_DIAL_CONFIG_BOTTOM_SHEET")
        ) {
            Text(
                text = "Film Engine Configuration",
                style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier.alpha(if (isDraggingSlider) 0.1f else 1f)
            )
            Spacer(modifier = Modifier.height(16.dp))

            // --- Stock Selection Group ---
            Row(
                modifier = Modifier.fillMaxWidth().alpha(if (isDraggingSlider) 0.1f else 1f),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(text = "Film Stock", style = MaterialTheme.typography.titleMedium)
                TextButton(
                    onClick = {
                        val defaultRecipe = RecipeLibrary
                            .ALL_RECIPES.find { it.filmStock == filmStock }
                            ?: RecipeLibrary.STANDARD
                        onTemperatureChange(defaultRecipe.temperature)
                        onTintChange(defaultRecipe.tint)
                        onShadowLiftChange(defaultRecipe.shadowLift)
                        onHighlightRolloffChange(defaultRecipe.highlightRolloff)
                        onSaturationChange(defaultRecipe.saturation)
                        onContrastChange(defaultRecipe.contrast)
                        onClarityChange(defaultRecipe.clarity)
                        onGrainChange(defaultRecipe.grainAmount)
                        onVignetteAmountChange(defaultRecipe.vignetteAmount)
                        onHdrIntensityChange(defaultRecipe.hdrIntensity)
                        onCurvesMidpointChange(defaultRecipe.curvesMidpoint)
                        onHalationAmountChange(defaultRecipe.halationAmount)
                        onLightLeakIntensityChange(defaultRecipe.lightLeakIntensity)
                    }
                ) {
                    Text("Reset Stock Defaults", color = AnalogRed, fontSize = 12.sp)
                }
            }
            Spacer(modifier = Modifier.height(8.dp))

            androidx.compose.foundation.lazy.LazyRow(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.fillMaxWidth().alpha(if (isDraggingSlider) 0.1f else 1f)
            ) {
                items(
                    RecipeLibrary.ALL_RECIPES.size
                ) { index ->
                    val recipe = RecipeLibrary
                        .ALL_RECIPES[index]
                    val isSelected = recipe.filmStock == filmStock

                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        RangefinderButton(
                            onClick = {
                                onTemperatureChange(recipe.temperature)
                                onTintChange(recipe.tint)
                                onShadowLiftChange(recipe.shadowLift)
                                onHighlightRolloffChange(recipe.highlightRolloff)
                                onSaturationChange(recipe.saturation)
                                onContrastChange(recipe.contrast)
                                onClarityChange(recipe.clarity)
                                onGrainChange(recipe.grainAmount)
                                onVignetteAmountChange(recipe.vignetteAmount)
                                onHdrIntensityChange(recipe.hdrIntensity)
                                onCurvesMidpointChange(recipe.curvesMidpoint)
                                onHalationAmountChange(recipe.halationAmount)
                                onLightLeakIntensityChange(recipe.lightLeakIntensity)
                                onFilmStockChange(recipe.filmStock)
                                presetName = "${recipe.filmStock} Variant"
                            },
                            painter = painterResource(
                                if (recipe.filmStock.contains("Monochrome")) {
                                    R.drawable.ic_tonality_filled
                                } else {
                                    R.drawable.ic_filter_hdr_filled
                                }
                            ),
                            contentDescription = recipe.filmStock,
                            isActive = isSelected,
                            size = 64.dp
                        )
                        Spacer(modifier = Modifier.height(6.dp))
                        Text(
                            text = recipe.filmStock.uppercase(),
                            fontSize = 10.sp,
                            color = if (isSelected) AnalogRed else TechnicalGrey,
                            fontFamily = FontFamily.Monospace,
                            letterSpacing = 1.sp
                        )
                    }
                }
            }
            Spacer(modifier = Modifier.height(16.dp))

            val currentRecipe = com.google.jetpackcamera.core.camera.RecipeLibrary
                .ALL_RECIPES.find { it.filmStock == filmStock }
            if (currentRecipe?.description?.isNotEmpty() == true) {
                Text(
                    text = currentRecipe.description,
                    style = MaterialTheme.typography.bodyMedium,
                    color = TechnicalGrey,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp)
                )
            }

            Spacer(modifier = Modifier.height(24.dp))

            // Professional Monitor Tools
            Text(text = "Monitoring Aids", style = MaterialTheme.typography.titleMedium)
            Spacer(modifier = Modifier.height(8.dp))
            ManualDial(
                value = peakingSensitivity.toInt(),
                onValueChange = { onPeakingSensitivityChange(it.toFloat()) },
                range = 0..100,
                label = "Peaking Sensitivity",
                modifier = Modifier.testTag("SLIDER_PEAKING"),
                onDraggingChanged = { isDraggingSlider = it }
            )
            Spacer(modifier = Modifier.height(8.dp))

            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "Peaking Color", style = MaterialTheme.typography.bodyLarge)
                Spacer(modifier = Modifier.weight(1f))
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    val colors = listOf(AnalogRed, Color.Green, Color.White)
                    val labels = listOf("Red", "Green", "White")

                    colors.forEachIndexed { index, color ->
                        val isSelected = peakingColor == index
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .border(
                                    width = if (isSelected) 3.dp else 1.dp,
                                    color = if (isSelected) Color.White else Color.Gray,
                                    shape = CircleShape
                                )
                                .padding(4.dp)
                                .background(color, CircleShape)
                                .clickable { onPeakingColorChange(index) }
                                .testTag("PEAKING_COLOR_$index"),
                            contentAlignment = Alignment.Center
                        ) {
                            if (isSelected) {
                                Text(
                                    text = "✓",
                                    color = if (color == Color.White) Color.Black else Color.White,
                                    fontSize = 16.sp
                                )
                            }
                        }
                    }
                }
            }
            Spacer(modifier = Modifier.height(16.dp))

            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "Zebra Stripes", style = MaterialTheme.typography.bodyLarge)
                Spacer(modifier = Modifier.weight(1f))
                androidx.compose.material3.Switch(
                    checked = zebraStripesEnabled,
                    onCheckedChange = onZebraStripesEnabledChange
                )
            }
            Spacer(modifier = Modifier.height(16.dp))

            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "Composition Grid", style = MaterialTheme.typography.bodyLarge)
                Spacer(modifier = Modifier.weight(1f))
                androidx.compose.material3.Switch(
                    checked = gridEnabled,
                    onCheckedChange = onGridEnabledChange
                )
            }
            Spacer(modifier = Modifier.height(16.dp))

            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "Zero Shutter Lag (ZSL)", style = MaterialTheme.typography.bodyLarge)
                Spacer(modifier = Modifier.weight(1f))
                androidx.compose.material3.Switch(
                    checked = zslEnabled,
                    onCheckedChange = onZslEnabledChange
                )
            }
            Spacer(modifier = Modifier.height(16.dp))

            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "High-Resolution Mode", style = MaterialTheme.typography.bodyLarge)
                Spacer(modifier = Modifier.weight(1f))
                androidx.compose.material3.Switch(
                    checked = hiResEnabled,
                    onCheckedChange = onHiResEnabledChange
                )
            }
            Spacer(modifier = Modifier.height(8.dp))

            ManualDial(
                value = burstCount,
                onValueChange = { onBurstCountChange(it) },
                range = 1..12,
                label = "Burst Frame Count",
                modifier = Modifier.testTag("SLIDER_BURST_COUNT"),
                onDraggingChanged = { isDraggingSlider = it }
            )
            Spacer(modifier = Modifier.height(24.dp))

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

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Button(onClick = onExportRecipe, modifier = Modifier.weight(1f)) {
                    Text("Export JSON")
                }
                Button(onClick = onImportRecipe, modifier = Modifier.weight(1f)) {
                    Text("Import JSON")
                }
            }
            Spacer(modifier = Modifier.height(16.dp))

            // --- Color Group ---
            Text(text = "Color Settings", style = MaterialTheme.typography.titleMedium)
            Spacer(modifier = Modifier.height(8.dp))

            ManualDial(
                value = temperature.toInt(),
                onValueChange = { onTemperatureChange(it.toFloat()) },
                range = 2000..10000,
                label = "Temperature",
                modifier = Modifier.testTag("SLIDER_TEMPERATURE"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (tint * 100).toInt(),
                onValueChange = { onTintChange(it.toFloat() / 100f) },
                range = -100..100,
                label = "Tint",
                modifier = Modifier.testTag("SLIDER_TINT"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (saturation * 100).toInt(),
                onValueChange = { onSaturationChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Saturation",
                modifier = Modifier.testTag("SLIDER_SATURATION"),
                onDraggingChanged = { isDraggingSlider = it }
            )
            Spacer(modifier = Modifier.height(16.dp))

            // --- Tone Group ---
            Text(text = "Tone Settings", style = MaterialTheme.typography.titleMedium)
            Spacer(modifier = Modifier.height(8.dp))

            ManualDial(
                value = (shadowLift * 100).toInt(),
                onValueChange = { onShadowLiftChange(it.toFloat() / 100f) },
                range = -100..300,
                label = "Shadows",
                modifier = Modifier.testTag("SLIDER_SHADOWS"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (highlightRolloff * 100).toInt(),
                onValueChange = { onHighlightRolloffChange(it.toFloat() / 100f) },
                range = -100..200,
                label = "Highlights",
                modifier = Modifier.testTag("SLIDER_HIGHLIGHTS"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (contrast * 100).toInt(),
                onValueChange = { onContrastChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Contrast",
                modifier = Modifier.testTag("SLIDER_CONTRAST"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (curvesMidpoint * 100).toInt(),
                onValueChange = { onCurvesMidpointChange(it.toFloat() / 100f) },
                range = 10..90,
                label = "Curves Midpoint",
                modifier = Modifier.testTag("SLIDER_CURVES"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (hdrIntensity * 100).toInt(),
                onValueChange = { onHdrIntensityChange(it.toFloat() / 100f) },
                range = 0..300,
                label = "HDR Intensity",
                modifier = Modifier.testTag("SLIDER_HDR"),
                onDraggingChanged = { isDraggingSlider = it }
            )
            Spacer(modifier = Modifier.height(16.dp))

            // --- Effects Group ---
            Text(text = "Effects Settings", style = MaterialTheme.typography.titleMedium)
            Spacer(modifier = Modifier.height(8.dp))

            ManualDial(
                value = (clarity * 100).toInt(),
                onValueChange = { onClarityChange(it.toFloat() / 100f) },
                range = -100..300,
                label = "Clarity",
                modifier = Modifier.testTag("SLIDER_CLARITY"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (grain * 100).toInt(),
                onValueChange = { onGrainChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Grain",
                modifier = Modifier.testTag("SLIDER_GRAIN"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (vignetteAmount * 100).toInt(),
                onValueChange = { onVignetteAmountChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Vignette",
                modifier = Modifier.testTag("SLIDER_VIGNETTE"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (lightLeakIntensity * 100).toInt(),
                onValueChange = { onLightLeakIntensityChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Light Leak",
                modifier = Modifier.testTag("SLIDER_LIGHT_LEAK"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            ManualDial(
                value = (halationAmount * 100).toInt(),
                onValueChange = { onHalationAmountChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Halation",
                modifier = Modifier.testTag("SLIDER_HALATION"),
                onDraggingChanged = { isDraggingSlider = it }
            )

            Spacer(modifier = Modifier.height(24.dp))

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
