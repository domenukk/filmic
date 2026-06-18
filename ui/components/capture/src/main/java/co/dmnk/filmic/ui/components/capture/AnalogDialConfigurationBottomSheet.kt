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

private const val ALPHA_HIDDEN = 0.0f
private const val ALPHA_VISIBLE = 1f
private const val RANGEFINDER_ICON_SCALE = 0.8f
private const val SHEET_ALPHA_DRAGGING = 0.2f
private const val SHEET_ALPHA_DEFAULT = 0.8f
private const val PERCENTAGE_SCALE = 100
private val SECTION_SPACING = 16.dp
private val ITEM_SPACING = 8.dp
private val SECTION_LARGE_SPACING = 24.dp
private val PAGER_CONTENT_PADDING = 64.dp
private val STOCK_ICON_SIZE = 64.dp
private val PAGE_SPACING = 12.dp
private val BUTTON_FONT_SIZE = 12.sp
private val STOCK_LABEL_FONT_SIZE = 10.sp
private val ROW_VERTICAL_PADDING = 4.dp

// Recipe reset defaults
private const val DEFAULT_DENOISE_CHROMA = 1.0f
private const val DEFAULT_SHARPENING = 0.0f
private const val DEFAULT_DENOISE_LUMA = 1.0f
private const val DEFAULT_FACE_PRIORITY = 0.0f
private const val DEFAULT_GRAIN_ROUGHNESS = 0.5f
private const val DEFAULT_GRAIN_COLOR_CORRELATION = 0.0f

private fun sliderAlpha(draggedSliderLabel: String?, currentLabel: String): Float =
    if (draggedSliderLabel != null && draggedSliderLabel != currentLabel) {
        ALPHA_HIDDEN
    } else {
        ALPHA_VISIBLE
    }

private fun hiddenWhenDragging(draggedSliderLabel: String?): Float =
    if (draggedSliderLabel != null) ALPHA_HIDDEN else ALPHA_VISIBLE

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
            modifier = Modifier.size(size * RANGEFINDER_ICON_SCALE)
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
    Column(modifier = modifier.fillMaxWidth().padding(vertical = ROW_VERTICAL_PADDING)) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = SECTION_SPACING),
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
        containerColor = Color.Black.copy(alpha = if (draggedSliderLabel != null) SHEET_ALPHA_DRAGGING else SHEET_ALPHA_DEFAULT)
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
                modifier = Modifier.alpha(hiddenWhenDragging(draggedSliderLabel))
            )
            Spacer(modifier = Modifier.height(SECTION_SPACING))

            // --- Stock Selection Group ---
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(hiddenWhenDragging(draggedSliderLabel)),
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
                        onDenoiseChromaChange(DEFAULT_DENOISE_CHROMA)
                        onSharpeningChange(DEFAULT_SHARPENING)
                        onDenoiseLumaChange(DEFAULT_DENOISE_LUMA)
                        onFacePriorityWeightChange(DEFAULT_FACE_PRIORITY)
                        onGrainRoughnessChange(DEFAULT_GRAIN_ROUGHNESS)
                        onGrainColorCorrelationChange(DEFAULT_GRAIN_COLOR_CORRELATION)
                    }
                ) {
                    Text("Reset Stock Defaults", color = AnalogRed, fontSize = BUTTON_FONT_SIZE)
                }
            }
            Spacer(modifier = Modifier.height(ITEM_SPACING))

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
                    onDenoiseChromaChange(DEFAULT_DENOISE_CHROMA)
                    onSharpeningChange(DEFAULT_SHARPENING)
                    onDenoiseLumaChange(DEFAULT_DENOISE_LUMA)
                    onFacePriorityWeightChange(DEFAULT_FACE_PRIORITY)
                    onGrainRoughnessChange(DEFAULT_GRAIN_ROUGHNESS)
                    onGrainColorCorrelationChange(DEFAULT_GRAIN_COLOR_CORRELATION)
                    onFilmStockChange(recipe.filmStock)
                    presetName = "${recipe.filmStock} Variant"
                }
            }

            androidx.compose.foundation.pager.HorizontalPager(
                state = pagerState,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(
                    horizontal = PAGER_CONTENT_PADDING
                ),
                pageSpacing = PAGE_SPACING,
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(hiddenWhenDragging(draggedSliderLabel))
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
                        size = STOCK_ICON_SIZE,
                        modifier = Modifier.testTag("STOCK_BTN_${recipe.filmStock}")
                    )
                    Spacer(modifier = Modifier.height(6.dp))
                    Text(
                        text = recipe.filmStock.uppercase(),
                        fontSize = STOCK_LABEL_FONT_SIZE,
                        color = if (isSelected) AnalogRed else TechnicalGrey,
                        fontFamily = FontFamily.Monospace,
                        letterSpacing = 1.sp
                    )
                }
            }
            Spacer(modifier = Modifier.height(SECTION_SPACING))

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

            Spacer(modifier = Modifier.height(SECTION_LARGE_SPACING))

            // External image import pipeline trigger
            Button(
                onClick = onLaunchRawPicker,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 8.dp)
                    .alpha(hiddenWhenDragging(draggedSliderLabel))
            ) {
                Text(text = "Process External Storage RAW/DNG")
            }

            Button(
                onClick = onLaunchVideoPicker,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = SECTION_SPACING)
                    .alpha(hiddenWhenDragging(draggedSliderLabel))
                    .testTag("BTN_GRADE_VIDEO")
            ) {
                Text(text = "Grade External Video")
            }

            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = ROW_VERTICAL_PADDING),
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
            Spacer(modifier = Modifier.height(ITEM_SPACING))

            // Tone Mapping Mode
            Text(text = "Tone Mapping", style = MaterialTheme.typography.labelLarge)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(ITEM_SPACING)
            ) {
                listOf("AgX", "ACES", "Reinhard").forEachIndexed { index, name ->
                    Button(
                        onClick = { onTonemapModeChange(index) },
                        modifier = Modifier.weight(1f),
                        colors = androidx.compose.material3.ButtonDefaults.buttonColors(
                            containerColor = if (tonemapMode == index) AnalogRed else TechnicalGrey
                        )
                    ) {
                        Text(name, fontSize = BUTTON_FONT_SIZE)
                    }
                }
            }
            Spacer(modifier = Modifier.height(ITEM_SPACING))

            // AWB Method
            Text(text = "AWB Method", style = MaterialTheme.typography.labelLarge)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(ITEM_SPACING)
            ) {
                Button(
                    onClick = { onSmartAwbChange(false) },
                    modifier = Modifier.weight(1f),
                    colors = androidx.compose.material3.ButtonDefaults.buttonColors(
                        containerColor = if (!smartAwb) AnalogRed else TechnicalGrey
                    )
                ) {
                    Text("Gray World", fontSize = BUTTON_FONT_SIZE)
                }
                Button(
                    onClick = { onSmartAwbChange(true) },
                    modifier = Modifier.weight(1f),
                    colors = androidx.compose.material3.ButtonDefaults.buttonColors(
                        containerColor = if (smartAwb) AnalogRed else TechnicalGrey
                    )
                ) {
                    Text("Weighted", fontSize = BUTTON_FONT_SIZE)
                }
            }
            Spacer(modifier = Modifier.height(ITEM_SPACING))

            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = ROW_VERTICAL_PADDING),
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
                modifier = Modifier.fillMaxWidth().padding(vertical = ROW_VERTICAL_PADDING),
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
                modifier = Modifier.fillMaxWidth().padding(vertical = ROW_VERTICAL_PADDING),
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
            Spacer(modifier = Modifier.height(SECTION_SPACING))

            OutlinedTextField(
                value = presetName,
                onValueChange = { presetName = it },
                label = { Text("Preset Name") },
                modifier = Modifier
                    .fillMaxWidth()
                    .testTag("PRESET_NAME_FIELD")
                    .alpha(hiddenWhenDragging(draggedSliderLabel))
            )
            Spacer(modifier = Modifier.height(ITEM_SPACING))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(hiddenWhenDragging(draggedSliderLabel)),
                horizontalArrangement = Arrangement.spacedBy(ITEM_SPACING)
            ) {
                Button(onClick = onExportRecipe, modifier = Modifier.weight(1f)) {
                    Text("Export JSON")
                }
                Button(onClick = onImportRecipe, modifier = Modifier.weight(1f)) {
                    Text("Import JSON")
                }
            }
            Spacer(modifier = Modifier.height(SECTION_SPACING))

            // --- Color Group ---
            Text(
                text = "Color Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(hiddenWhenDragging(draggedSliderLabel))
            )
            Spacer(modifier = Modifier.height(ITEM_SPACING))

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
                    sliderAlpha(draggedSliderLabel, "Temperature")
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
                    sliderAlpha(draggedSliderLabel, "Tint")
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
                    sliderAlpha(draggedSliderLabel, "Saturation")
                )
            )
            Spacer(modifier = Modifier.height(SECTION_SPACING))

            // --- Tone Group ---
            Text(
                text = "Tone Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(hiddenWhenDragging(draggedSliderLabel))
            )
            Spacer(modifier = Modifier.height(ITEM_SPACING))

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
                    sliderAlpha(draggedSliderLabel, "Shadows")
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
                    sliderAlpha(draggedSliderLabel, "Highlights")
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
                    sliderAlpha(draggedSliderLabel, "Contrast")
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
                    sliderAlpha(draggedSliderLabel, "Curves Midpoint")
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
                    sliderAlpha(draggedSliderLabel, "HDR Intensity")
                )
            )
            Spacer(modifier = Modifier.height(SECTION_SPACING))

            // --- Effects Group ---
            Text(
                text = "Effects Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(hiddenWhenDragging(draggedSliderLabel))
            )
            Spacer(modifier = Modifier.height(ITEM_SPACING))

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
                    sliderAlpha(draggedSliderLabel, "Clarity")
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
                    sliderAlpha(draggedSliderLabel, "Grain")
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
                    sliderAlpha(draggedSliderLabel, "Grain Roughness")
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
                    sliderAlpha(draggedSliderLabel, "Grain Color")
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
                    sliderAlpha(draggedSliderLabel, "Vignette")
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
                    sliderAlpha(draggedSliderLabel, "Light Leak")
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
                    sliderAlpha(draggedSliderLabel, "Halation")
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
                    sliderAlpha(draggedSliderLabel, "Chromatic Aberration")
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
                    sliderAlpha(draggedSliderLabel, "Lens Distortion")
                )
            )

            Spacer(modifier = Modifier.height(SECTION_SPACING))

            // --- Details Group ---
            Text(
                text = "Details Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.alpha(hiddenWhenDragging(draggedSliderLabel))
            )
            Spacer(modifier = Modifier.height(ITEM_SPACING))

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
                    sliderAlpha(draggedSliderLabel, "Sharpening")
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
                    sliderAlpha(draggedSliderLabel, "Denoise Chroma")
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
                    sliderAlpha(draggedSliderLabel, "Denoise Luma")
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
                    sliderAlpha(draggedSliderLabel, "Face Priority")
                )
            )

            Spacer(modifier = Modifier.height(SECTION_LARGE_SPACING))

            Button(
                onClick = {
                    onSavePreset(presetName)
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth().alpha(
                    hiddenWhenDragging(draggedSliderLabel)
                )
            ) {
                Text(text = "Save Selected Preset")
            }
            Spacer(modifier = Modifier.height(30.dp))
        }
    }
}
