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

import co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
import co.dmnk.filmic.ui.uistate.capture.TrackedCaptureUiState
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update

/**
 * Implementation of [FilmRecipeController] that updates [TrackedCaptureUiState].
 */
class FilmRecipeControllerImpl(
    private val trackedCaptureUiState: MutableStateFlow<TrackedCaptureUiState>
) : FilmRecipeController {

    private fun updateRecipe(action: (FilmRecipeUiState) -> FilmRecipeUiState) {
        trackedCaptureUiState.update { old ->
            old.copy(filmRecipeUiState = action(old.filmRecipeUiState))
        }
    }

    override fun setTemperature(temperature: Float) =
        updateRecipe { it.copy(temperature = temperature) }
    override fun setTint(tint: Float) = updateRecipe { it.copy(tint = tint) }
    override fun setShadowLift(shadowLift: Float) =
        updateRecipe { it.copy(shadowLift = shadowLift) }
    override fun setHighlightRolloff(highlightRolloff: Float) =
        updateRecipe { it.copy(highlightRolloff = highlightRolloff) }
    override fun setClarity(clarity: Float) = updateRecipe { it.copy(clarity = clarity) }
    override fun setGrain(grain: Float) = updateRecipe { it.copy(grain = grain) }
    override fun setVignetteAmount(vignetteAmount: Float) =
        updateRecipe { it.copy(vignetteAmount = vignetteAmount) }
    override fun setSaturation(saturation: Float) =
        updateRecipe { it.copy(saturation = saturation) }
    override fun setContrast(contrast: Float) = updateRecipe { it.copy(contrast = contrast) }
    override fun setFilmStock(filmStock: String) = updateRecipe { it.copy(filmStock = filmStock) }
    override fun setHdrIntensity(hdrIntensity: Float) =
        updateRecipe { it.copy(hdrIntensity = hdrIntensity) }
    override fun setCurvesMidpoint(curvesMidpoint: Float) =
        updateRecipe { it.copy(curvesMidpoint = curvesMidpoint) }
    override fun setLightLeakIntensity(lightLeakIntensity: Float) =
        updateRecipe { it.copy(lightLeakIntensity = lightLeakIntensity) }
    override fun setHalationAmount(halationAmount: Float) =
        updateRecipe { it.copy(halationAmount = halationAmount) }
    override fun setDenoiseChroma(denoiseChroma: Float) =
        updateRecipe { it.copy(denoiseChroma = denoiseChroma) }
    override fun setSharpening(sharpening: Float) =
        updateRecipe { it.copy(sharpening = sharpening) }
    override fun setDenoiseLuma(denoiseLuma: Float) =
        updateRecipe { it.copy(denoiseLuma = denoiseLuma) }
    override fun setFacePriorityWeight(facePriorityWeight: Float) =
        updateRecipe { it.copy(facePriorityWeight = facePriorityWeight) }
    override fun setGrainRoughness(grainRoughness: Float) =
        updateRecipe { it.copy(grainRoughness = grainRoughness) }
    override fun setGrainColorCorrelation(grainColorCorrelation: Float) =
        updateRecipe { it.copy(grainColorCorrelation = grainColorCorrelation) }
    override fun setChromaticAberrationAmount(chromaticAberrationAmount: Float) =
        updateRecipe { it.copy(chromaticAberrationAmount = chromaticAberrationAmount) }
    override fun setLensDistortionAmount(lensDistortionAmount: Float) =
        updateRecipe { it.copy(lensDistortionAmount = lensDistortionAmount) }
    override fun setLogMode(logMode: Boolean) = updateRecipe { it.copy(logMode = logMode) }
    override fun setTonemapMode(tonemapMode: Int) =
        updateRecipe { it.copy(tonemapMode = tonemapMode) }
    override fun setSmartAwb(smartAwb: Boolean) = updateRecipe { it.copy(smartAwb = smartAwb) }
    override fun setAutoSmartMode(autoSmartMode: Boolean) =
        updateRecipe { it.copy(autoSmartMode = autoSmartMode) }
    override fun setFalseColorEnabled(enabled: Boolean) =
        updateRecipe { it.copy(falseColorEnabled = enabled) }
    override fun setWaveformEnabled(enabled: Boolean) =
        updateRecipe { it.copy(waveformEnabled = enabled) }
    override fun setIso(iso: Int) = updateRecipe { it.copy(iso = iso) }
    override fun setExposureBias(exposureBias: Int) =
        updateRecipe { it.copy(exposureBias = exposureBias) }
    override fun setManualFocusDistance(distance: Int) =
        updateRecipe { it.copy(manualFocusDistance = distance) }
    override fun setShowAnalogConfig(show: Boolean) =
        updateRecipe { it.copy(showAnalogConfig = show) }
    override fun setProcessedBitmap(bitmap: android.graphics.Bitmap?) =
        updateRecipe { it.copy(processedBitmap = bitmap) }

    override fun resetToDefault() {
        trackedCaptureUiState.update { old ->
            old.copy(filmRecipeUiState = co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState())
        }
    }

    override fun applyPreset(preset: co.dmnk.filmic.settings.model.FilmPreset) {
        updateRecipe {
            it.copy(
                temperature = preset.temperature,
                tint = preset.tint,
                shadowLift = preset.shadowLift,
                highlightRolloff = preset.highlightRolloff,
                clarity = preset.clarity,
                grain = preset.grain,
                vignetteAmount = preset.vignetteAmount,
                saturation = preset.saturation,
                contrast = preset.contrast,
                filmStock = preset.filmStock,
                hdrIntensity = preset.hdrIntensity,
                curvesMidpoint = preset.curvesMidpoint,
                lightLeakIntensity = preset.lightLeakIntensity,
                halationAmount = preset.halationAmount,
                denoiseChroma = preset.denoiseChroma,
                sharpening = preset.sharpening,
                denoiseLuma = preset.denoiseLuma,
                facePriorityWeight = preset.facePriorityWeight,
                grainRoughness = preset.grainRoughness,
                grainColorCorrelation = preset.grainColorCorrelation,
                chromaticAberrationAmount = preset.chromaticAberrationAmount,
                lensDistortionAmount = preset.lensDistortionAmount
            )
        }
    }

    override fun getRecipeState(): FilmRecipeUiState = trackedCaptureUiState.value.filmRecipeUiState
    override fun getTemperature(): Float = trackedCaptureUiState.value.filmRecipeUiState.temperature
    override fun getTint(): Float = trackedCaptureUiState.value.filmRecipeUiState.tint
    override fun getTonemapMode(): Int = trackedCaptureUiState.value.filmRecipeUiState.tonemapMode
    override fun getSmartAwb(): Boolean = trackedCaptureUiState.value.filmRecipeUiState.smartAwb
    override fun getGrain(): Float = trackedCaptureUiState.value.filmRecipeUiState.grain
}
