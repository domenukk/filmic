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

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import co.dmnk.filmic.core.camera.RecipeLibrary
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

private val AnalogRed = Color(0xFFE53935)
private val TechnicalGrey = Color(0xFF9E9E9E)

@Composable
private fun RangefinderButton(
    onClick: () -> Unit,
    painter: androidx.compose.ui.graphics.painter.Painter,
    contentDescription: String?,
    isActive: Boolean,
    size: androidx.compose.ui.unit.Dp,
    modifier: Modifier = Modifier
) {
    androidx.compose.material3.IconButton(
        onClick = onClick,
        modifier = modifier.size(size)
    ) {
        androidx.compose.material3.Icon(
            painter = painter,
            contentDescription = contentDescription,
            tint = if (isActive) AnalogRed else TechnicalGrey,
            modifier = Modifier.size(size * 0.8f)
        )
    }
}

@Composable
private fun LabeledManualDial(
    label: String,
    value: Int,
    onValueChange: (Int) -> Unit,
    range: IntRange,
    testTag: String,
    onDraggingChanged: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    formatValue: (Int) -> String = { String.format("%.2f", it / 100f) }
) {
    Column(modifier = modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(
                text = "$label: ${formatValue(value)}",
                style = MaterialTheme.typography.labelLarge
            )
        }
        ManualDial(
            value = value,
            onValueChange = onValueChange,
            range = range,
            label = label,
            modifier = Modifier.testTag(testTag),
            onDraggingChanged = onDraggingChanged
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
    denoiseChroma: Float,
    onDenoiseChromaChange: (Float) -> Unit,
    sharpening: Float,
    onSharpeningChange: (Float) -> Unit,
    denoiseLuma: Float,
    onDenoiseLumaChange: (Float) -> Unit,
    facePriorityWeight: Float,
    onFacePriorityWeightChange: (Float) -> Unit,
    grainRoughness: Float,
    onGrainRoughnessChange: (Float) -> Unit,
    grainColorCorrelation: Float,
    onGrainColorCorrelationChange: (Float) -> Unit,
    chromaticAberrationAmount: Float,
    onChromaticAberrationAmountChange: (Float) -> Unit,
    lensDistortionAmount: Float,
    onLensDistortionAmountChange: (Float) -> Unit,
    logMode: Boolean,
    onLogModeChange: (Boolean) -> Unit,
    tonemapMode: Int,
    onTonemapModeChange: (Int) -> Unit,
    smartAwb: Boolean,
    onSmartAwbChange: (Boolean) -> Unit,
    autoSmartMode: Boolean = false,
    onAutoSmartModeChange: (Boolean) -> Unit = {},
    falseColorEnabled: Boolean = false,
    onFalseColorEnabledChange: (Boolean) -> Unit = {},
    waveformEnabled: Boolean = false,
    onWaveformEnabledChange: (Boolean) -> Unit = {},
    filmStock: String,
    onFilmStockChange: (String) -> Unit,
    onSavePreset: (String) -> Unit,
    onLaunchRawPicker: () -> Unit,
    onLaunchVideoPicker: () -> Unit,
    onExportRecipe: () -> Unit,
    onImportRecipe: () -> Unit
) {
    val view = LocalView.current
    var presetName by remember { mutableStateOf("Custom Preset") }
    var draggedSliderLabel by remember { mutableStateOf<String?>(null) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = Color.Black.copy(alpha = if (draggedSliderLabel != null) 0.2f else 0.8f)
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
                modifier = Modifier.alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            )
            Spacer(modifier = Modifier.height(16.dp))

            // --- Stock Selection Group ---
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(if (draggedSliderLabel != null) 0.0f else 1f),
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
                        onDenoiseChromaChange(1.0f)
                        onSharpeningChange(0.0f)
                        onDenoiseLumaChange(1.0f)
                        onFacePriorityWeightChange(0.0f)
                        onGrainRoughnessChange(0.5f)
                        onGrainColorCorrelationChange(0.0f)
                    }
                ) {
                    Text("Reset Stock Defaults", color = AnalogRed, fontSize = 12.sp)
                }
            }
            Spacer(modifier = Modifier.height(8.dp))

            val coroutineScope = androidx.compose.runtime.rememberCoroutineScope()
            val initialPage = remember {
                RecipeLibrary.ALL_RECIPES
                    .indexOfFirst { it.filmStock == filmStock }
                    .coerceAtLeast(0)
            }
            val pagerState = androidx.compose.foundation.pager.rememberPagerState(
                initialPage = initialPage,
                pageCount = { RecipeLibrary.ALL_RECIPES.size }
            )

            var isInitialLaunch by remember { mutableStateOf(true) }
            val activePage = androidx.compose.runtime.remember {
                androidx.compose.runtime.derivedStateOf {
                    (pagerState.currentPage + pagerState.currentPageOffsetFraction.roundToInt())
                        .coerceIn(0, RecipeLibrary.ALL_RECIPES.size - 1)
                }
            }.value

            androidx.compose.runtime.LaunchedEffect(activePage) {
                if (isInitialLaunch) {
                    isInitialLaunch = false
                    return@LaunchedEffect
                }
                view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                val recipe = RecipeLibrary.ALL_RECIPES[activePage]
                if (recipe.filmStock != filmStock) {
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
                    onDenoiseChromaChange(1.0f)
                    onSharpeningChange(0.0f)
                    onDenoiseLumaChange(1.0f)
                    onFacePriorityWeightChange(0.0f)
                    onGrainRoughnessChange(0.5f)
                    onGrainColorCorrelationChange(0.0f)
                    onFilmStockChange(recipe.filmStock)
                    presetName = "${recipe.filmStock} Variant"
                }
            }

            androidx.compose.foundation.pager.HorizontalPager(
                state = pagerState,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(
                    horizontal = 64.dp
                ),
                pageSpacing = 12.dp,
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            ) { page ->
                val recipe = RecipeLibrary.ALL_RECIPES[page]
                val isSelected = page == pagerState.currentPage

                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    RangefinderButton(
                        onClick = {
                            coroutineScope.launch {
                                pagerState.scrollToPage(page)
                            }
                        },
                        painter = painterResource(
                            if (recipe.saturation == 0.0f) {
                                R.drawable.ic_film_strip
                            } else {
                                R.drawable.ic_filter_hdr_filled
                            }
                        ),
                        contentDescription = recipe.filmStock,
                        isActive = isSelected,
                        size = 64.dp,
                        modifier = Modifier.testTag("STOCK_BTN_${recipe.filmStock}")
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
            Spacer(modifier = Modifier.height(16.dp))

            val currentRecipe = RecipeLibrary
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

            // External image import pipeline trigger
            Button(
                onClick = onLaunchRawPicker,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 8.dp)
                    .alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            ) {
                Text(text = "Process External Storage RAW/DNG")
            }

            Button(
                onClick = onLaunchVideoPicker,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 16.dp)
                    .alpha(if (draggedSliderLabel != null) 0.0f else 1f)
                    .testTag("BTN_GRADE_VIDEO")
            ) {
                Text(text = "Grade External Video")
            }

            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(text = "Log Mode", style = MaterialTheme.typography.labelLarge)
                androidx.compose.material3.Switch(
                    checked = logMode,
                    onCheckedChange = onLogModeChange,
                    modifier = Modifier.testTag("SWITCH_LOG_MODE")
                )
            }
            Spacer(modifier = Modifier.height(8.dp))

            // Tone Mapping Mode
            Text(text = "Tone Mapping", style = MaterialTheme.typography.labelLarge)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                listOf("AgX", "ACES", "Reinhard").forEachIndexed { index, name ->
                    Button(
                        onClick = { onTonemapModeChange(index) },
                        modifier = Modifier.weight(1f),
                        colors = androidx.compose.material3.ButtonDefaults.buttonColors(
                            containerColor = if (tonemapMode == index) AnalogRed else TechnicalGrey
                        )
                    ) {
                        Text(name, fontSize = 12.sp)
                    }
                }
            }
            Spacer(modifier = Modifier.height(8.dp))

            // AWB Method
            Text(text = "AWB Method", style = MaterialTheme.typography.labelLarge)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Button(
                    onClick = { onSmartAwbChange(false) },
                    modifier = Modifier.weight(1f),
                    colors = androidx.compose.material3.ButtonDefaults.buttonColors(
                        containerColor = if (!smartAwb) AnalogRed else TechnicalGrey
                    )
                ) {
                    Text("Gray World", fontSize = 12.sp)
                }
                Button(
                    onClick = { onSmartAwbChange(true) },
                    modifier = Modifier.weight(1f),
                    colors = androidx.compose.material3.ButtonDefaults.buttonColors(
                        containerColor = if (smartAwb) AnalogRed else TechnicalGrey
                    )
                ) {
                    Text("Weighted", fontSize = 12.sp)
                }
            }
            Spacer(modifier = Modifier.height(8.dp))

            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(text = "Auto Smart Mode", style = MaterialTheme.typography.labelLarge)
                androidx.compose.material3.Switch(
                    checked = autoSmartMode,
                    onCheckedChange = onAutoSmartModeChange,
                    modifier = Modifier.testTag("SWITCH_AUTO_SMART_MODE")
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(text = "False Color Monitor", style = MaterialTheme.typography.labelLarge)
                androidx.compose.material3.Switch(
                    checked = falseColorEnabled,
                    onCheckedChange = onFalseColorEnabledChange,
                    modifier = Modifier.testTag("SWITCH_FALSE_COLOR")
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(text = "Waveform Monitor", style = MaterialTheme.typography.labelLarge)
                androidx.compose.material3.Switch(
                    checked = waveformEnabled,
                    onCheckedChange = onWaveformEnabledChange,
                    modifier = Modifier.testTag("SWITCH_WAVEFORM")
                )
            }
            Spacer(modifier = Modifier.height(16.dp))

            OutlinedTextField(
                value = presetName,
                onValueChange = { presetName = it },
                label = { Text("Preset Name") },
                modifier = Modifier
                    .fillMaxWidth()
                    .testTag("PRESET_NAME_FIELD")
                    .alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            )
            Spacer(modifier = Modifier.height(8.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(if (draggedSliderLabel != null) 0.0f else 1f),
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
            Text(
                text = "Color Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            )
            Spacer(modifier = Modifier.height(8.dp))

            LabeledManualDial(
                value = temperature.toInt(),
                onValueChange = { onTemperatureChange(it.toFloat()) },
                range = 2000..10000,
                label = "Temperature",
                testTag = "SLIDER_TEMPERATURE",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Temperature" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Temperature"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                ),
                formatValue = { "${it}K" }
            )

            LabeledManualDial(
                value = (tint * 100).toInt(),
                onValueChange = { onTintChange(it.toFloat() / 100f) },
                range = -100..100,
                label = "Tint",
                testTag = "SLIDER_TINT",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Tint" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Tint") 0.0f else 1f
                )
            )

            LabeledManualDial(
                value = (saturation * 100).toInt(),
                onValueChange = { onSaturationChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Saturation",
                testTag = "SLIDER_SATURATION",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Saturation" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Saturation"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )
            Spacer(modifier = Modifier.height(16.dp))

            // --- Tone Group ---
            Text(
                text = "Tone Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            )
            Spacer(modifier = Modifier.height(8.dp))

            LabeledManualDial(
                value = (shadowLift * 100).toInt(),
                onValueChange = { onShadowLiftChange(it.toFloat() / 100f) },
                range = -100..300,
                label = "Shadows",
                testTag = "SLIDER_SHADOWS",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Shadows" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Shadows"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (highlightRolloff * 100).toInt(),
                onValueChange = { onHighlightRolloffChange(it.toFloat() / 100f) },
                range = -100..200,
                label = "Highlights",
                testTag = "SLIDER_HIGHLIGHTS",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Highlights" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Highlights"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (contrast * 100).toInt(),
                onValueChange = { onContrastChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Contrast",
                testTag = "SLIDER_CONTRAST",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Contrast" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Contrast"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (curvesMidpoint * 100).toInt(),
                onValueChange = { onCurvesMidpointChange(it.toFloat() / 100f) },
                range = 10..90,
                label = "Curves Midpoint",
                testTag = "SLIDER_CURVES",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Curves Midpoint" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Curves Midpoint"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (hdrIntensity * 100).toInt(),
                onValueChange = { onHdrIntensityChange(it.toFloat() / 100f) },
                range = 0..300,
                label = "HDR Intensity",
                testTag = "SLIDER_HDR",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "HDR Intensity" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "HDR Intensity"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )
            Spacer(modifier = Modifier.height(16.dp))

            // --- Effects Group ---
            Text(
                text = "Effects Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            )
            Spacer(modifier = Modifier.height(8.dp))

            LabeledManualDial(
                value = (clarity * 100).toInt(),
                onValueChange = { onClarityChange(it.toFloat() / 100f) },
                range = -100..300,
                label = "Clarity",
                testTag = "SLIDER_CLARITY",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Clarity" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Clarity"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (grain * 100).toInt(),
                onValueChange = { onGrainChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Grain",
                testTag = "SLIDER_GRAIN",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Grain" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Grain") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (grainRoughness * 100).toInt(),
                onValueChange = { onGrainRoughnessChange(it.toFloat() / 100f) },
                range = 0..100,
                label = "Grain Roughness",
                testTag = "SLIDER_GRAIN_ROUGHNESS",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Grain Roughness" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Grain Roughness") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (grainColorCorrelation * 100).toInt(),
                onValueChange = { onGrainColorCorrelationChange(it.toFloat() / 100f) },
                range = 0..100,
                label = "Grain Color",
                testTag = "SLIDER_GRAIN_COLOR",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Grain Color" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Grain Color") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (vignetteAmount * 100).toInt(),
                onValueChange = { onVignetteAmountChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Vignette",
                testTag = "SLIDER_VIGNETTE",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Vignette" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Vignette"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (lightLeakIntensity * 100).toInt(),
                onValueChange = { onLightLeakIntensityChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Light Leak",
                testTag = "SLIDER_LIGHT_LEAK",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Light Leak" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Light Leak"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (halationAmount * 100).toInt(),
                onValueChange = { onHalationAmountChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Halation",
                testTag = "SLIDER_HALATION",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Halation" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Halation"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (chromaticAberrationAmount * 100).toInt(),
                onValueChange = { onChromaticAberrationAmountChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Chromatic Aberration",
                testTag = "SLIDER_CHROMATIC_ABERRATION",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Chromatic Aberration" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null &&
                        draggedSliderLabel != "Chromatic Aberration"
                    ) {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (lensDistortionAmount * 100).toInt(),
                onValueChange = { onLensDistortionAmountChange(it.toFloat() / 100f) },
                range = -200..200,
                label = "Lens Distortion",
                testTag = "SLIDER_LENS_DISTORTION",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Lens Distortion" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Lens Distortion") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            Spacer(modifier = Modifier.height(16.dp))

            // --- Details Group ---
            Text(
                text = "Details Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(if (draggedSliderLabel != null) 0.0f else 1f)
            )
            Spacer(modifier = Modifier.height(8.dp))

            LabeledManualDial(
                value = (sharpening * 100).toInt(),
                onValueChange = { onSharpeningChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Sharpening",
                testTag = "SLIDER_SHARPENING",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Sharpening" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Sharpening") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (denoiseChroma * 100).toInt(),
                onValueChange = { onDenoiseChromaChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Denoise Chroma",
                testTag = "SLIDER_DENOISE_CHROMA",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Denoise Chroma" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Denoise Chroma") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (denoiseLuma * 100).toInt(),
                onValueChange = { onDenoiseLumaChange(it.toFloat() / 100f) },
                range = 0..200,
                label = "Denoise Luma",
                testTag = "SLIDER_DENOISE_LUMA",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Denoise Luma" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Denoise Luma") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            LabeledManualDial(
                value = (facePriorityWeight * 100).toInt(),
                onValueChange = { onFacePriorityWeightChange(it.toFloat() / 100f) },
                range = 0..100,
                label = "Face Priority",
                testTag = "SLIDER_FACE_PRIORITY",
                onDraggingChanged = { dragging ->
                    draggedSliderLabel = if (dragging) "Face Priority" else null
                },
                modifier = Modifier.alpha(
                    if (draggedSliderLabel != null && draggedSliderLabel != "Face Priority") {
                        0.0f
                    } else {
                        1f
                    }
                )
            )

            Spacer(modifier = Modifier.height(24.dp))

            Button(
                onClick = {
                    onSavePreset(presetName)
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth().alpha(
                    if (draggedSliderLabel != null) 0.0f else 1f
                )
            ) {
                Text(text = "Save Selected Preset")
            }
            Spacer(modifier = Modifier.height(30.dp))
        }
    }
}
