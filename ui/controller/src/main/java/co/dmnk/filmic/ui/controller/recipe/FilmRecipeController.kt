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
package co.dmnk.filmic.ui.controller.recipe

/**
 * Interface for controlling film recipe settings.
 */
interface FilmRecipeController {
    fun setTemperature(temperature: Float)
    fun setTint(tint: Float)
    fun setShadowLift(shadowLift: Float)
    fun setHighlightRolloff(highlightRolloff: Float)
    fun setClarity(clarity: Float)
    fun setGrain(grain: Float)
    fun setVignetteAmount(vignetteAmount: Float)
    fun setSaturation(saturation: Float)
    fun setContrast(contrast: Float)
    fun setFilmStock(filmStock: String)
    fun setHdrIntensity(hdrIntensity: Float)
    fun setCurvesMidpoint(curvesMidpoint: Float)
    fun setLightLeakIntensity(lightLeakIntensity: Float)
    fun setHalationAmount(halationAmount: Float)
    fun setDenoiseChroma(denoiseChroma: Float)
    fun setSharpening(sharpening: Float)
    fun setDenoiseLuma(denoiseLuma: Float)
    fun setFacePriorityWeight(facePriorityWeight: Float)
    fun setGrainRoughness(grainRoughness: Float)
    fun setGrainColorCorrelation(grainColorCorrelation: Float)
    fun setChromaticAberrationAmount(chromaticAberrationAmount: Float)
    fun setLensDistortionAmount(lensDistortionAmount: Float)
    fun setLogMode(logMode: Boolean)
    fun setTonemapMode(tonemapMode: Int)
    fun setSmartAwb(smartAwb: Boolean)
    fun setAutoSmartMode(autoSmartMode: Boolean)
    fun setFalseColorEnabled(enabled: Boolean)
    fun setWaveformEnabled(enabled: Boolean)
    fun setIso(iso: Int)
    fun setExposureBias(exposureBias: Int)
    fun setManualFocusDistance(distance: Int)
    fun setShowAnalogConfig(show: Boolean)
    fun setProcessedBitmap(bitmap: android.graphics.Bitmap?)
    fun resetToDefault()
    fun getRecipeState(): co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
    fun getTemperature(): Float
    fun getTint(): Float
    fun getTonemapMode(): Int
    fun getSmartAwb(): Boolean
    fun getGrain(): Float
    fun applyPreset(preset: co.dmnk.filmic.settings.model.FilmPreset)
}
