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
package co.dmnk.filmic.ui.uistate.capture

/**
 * Data class to hold the UI state for a film recipe.
 */
data class FilmRecipeUiState(
    val temperature: Float = 5500f,
    val tint: Float = 0f,
    val shadowLift: Float = 0f,
    val highlightRolloff: Float = 0f,
    val clarity: Float = 0f,
    val grain: Float = 0f,
    val vignetteAmount: Float = 0f,
    val saturation: Float = 1.0f,
    val contrast: Float = 1.0f,
    val filmStock: String = "Standard",
    val hdrIntensity: Float = 0f,
    val curvesMidpoint: Float = 0.5f,
    val lightLeakIntensity: Float = 0f,
    val halationAmount: Float = 0f,
    val denoiseChroma: Float = 1.0f,
    val sharpening: Float = 0f,
    val denoiseLuma: Float = 1.0f,
    val facePriorityWeight: Float = 0f,
    val grainRoughness: Float = 0.5f,
    val grainColorCorrelation: Float = 0f,
    val chromaticAberrationAmount: Float = 0f,
    val lensDistortionAmount: Float = 0f,

    // Per-channel tone curves
    val curvesToeR: Float = 0f,
    val curvesToeG: Float = 0f,
    val curvesToeB: Float = 0f,
    val curvesShoulderR: Float = 0f,
    val curvesShoulderG: Float = 0f,
    val curvesShoulderB: Float = 0f,

    // HSL selective color – saturation
    val hslSatReds: Float = 0f,
    val hslSatOranges: Float = 0f,
    val hslSatYellows: Float = 0f,
    val hslSatGreens: Float = 0f,
    val hslSatCyans: Float = 0f,
    val hslSatBlues: Float = 0f,
    val hslSatPurples: Float = 0f,
    val hslSatMagentas: Float = 0f,

    // HSL selective color – luminance
    val hslLumReds: Float = 0f,
    val hslLumOranges: Float = 0f,
    val hslLumYellows: Float = 0f,
    val hslLumGreens: Float = 0f,
    val hslLumCyans: Float = 0f,
    val hslLumBlues: Float = 0f,
    val hslLumPurples: Float = 0f,
    val hslLumMagentas: Float = 0f,

    // Split toning
    val splitShadowHue: Float = 0f,
    val splitShadowSaturation: Float = 0f,
    val splitHighlightHue: Float = 0f,
    val splitHighlightSaturation: Float = 0f,
    val splitBalance: Float = 0f,

    val logMode: Boolean = false,
    val tonemapMode: Int = 0,
    val smartAwb: Boolean = true,
    val autoSmartMode: Boolean = false,
    val falseColorEnabled: Boolean = false,
    val waveformEnabled: Boolean = false,
    val manualFocusDistance: Int = 50,
    val iso: Int = 0,
    val exposureBias: Int = 0,
    val showAnalogConfig: Boolean = false,
    val processedBitmap: android.graphics.Bitmap? = null
)
