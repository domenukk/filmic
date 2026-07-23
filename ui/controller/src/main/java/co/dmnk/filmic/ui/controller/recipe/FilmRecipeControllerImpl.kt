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

    // Per-channel tone curves
    override fun setCurvesToeR(curvesToeR: Float) =
        updateRecipe { it.copy(curvesToeR = curvesToeR) }
    override fun setCurvesToeG(curvesToeG: Float) =
        updateRecipe { it.copy(curvesToeG = curvesToeG) }
    override fun setCurvesToeB(curvesToeB: Float) =
        updateRecipe { it.copy(curvesToeB = curvesToeB) }
    override fun setCurvesShoulderR(curvesShoulderR: Float) =
        updateRecipe { it.copy(curvesShoulderR = curvesShoulderR) }
    override fun setCurvesShoulderG(curvesShoulderG: Float) =
        updateRecipe { it.copy(curvesShoulderG = curvesShoulderG) }
    override fun setCurvesShoulderB(curvesShoulderB: Float) =
        updateRecipe { it.copy(curvesShoulderB = curvesShoulderB) }

    // HSL selective color – saturation
    override fun setHslSatReds(hslSatReds: Float) =
        updateRecipe { it.copy(hslSatReds = hslSatReds) }
    override fun setHslSatOranges(hslSatOranges: Float) =
        updateRecipe { it.copy(hslSatOranges = hslSatOranges) }
    override fun setHslSatYellows(hslSatYellows: Float) =
        updateRecipe { it.copy(hslSatYellows = hslSatYellows) }
    override fun setHslSatGreens(hslSatGreens: Float) =
        updateRecipe { it.copy(hslSatGreens = hslSatGreens) }
    override fun setHslSatCyans(hslSatCyans: Float) =
        updateRecipe { it.copy(hslSatCyans = hslSatCyans) }
    override fun setHslSatBlues(hslSatBlues: Float) =
        updateRecipe { it.copy(hslSatBlues = hslSatBlues) }
    override fun setHslSatPurples(hslSatPurples: Float) =
        updateRecipe { it.copy(hslSatPurples = hslSatPurples) }
    override fun setHslSatMagentas(hslSatMagentas: Float) =
        updateRecipe { it.copy(hslSatMagentas = hslSatMagentas) }

    // HSL selective color – luminance
    override fun setHslLumReds(hslLumReds: Float) =
        updateRecipe { it.copy(hslLumReds = hslLumReds) }
    override fun setHslLumOranges(hslLumOranges: Float) =
        updateRecipe { it.copy(hslLumOranges = hslLumOranges) }
    override fun setHslLumYellows(hslLumYellows: Float) =
        updateRecipe { it.copy(hslLumYellows = hslLumYellows) }
    override fun setHslLumGreens(hslLumGreens: Float) =
        updateRecipe { it.copy(hslLumGreens = hslLumGreens) }
    override fun setHslLumCyans(hslLumCyans: Float) =
        updateRecipe { it.copy(hslLumCyans = hslLumCyans) }
    override fun setHslLumBlues(hslLumBlues: Float) =
        updateRecipe { it.copy(hslLumBlues = hslLumBlues) }
    override fun setHslLumPurples(hslLumPurples: Float) =
        updateRecipe { it.copy(hslLumPurples = hslLumPurples) }
    override fun setHslLumMagentas(hslLumMagentas: Float) =
        updateRecipe { it.copy(hslLumMagentas = hslLumMagentas) }

    // Split toning
    override fun setSplitShadowHue(splitShadowHue: Float) =
        updateRecipe { it.copy(splitShadowHue = splitShadowHue) }
    override fun setSplitShadowSaturation(splitShadowSaturation: Float) =
        updateRecipe { it.copy(splitShadowSaturation = splitShadowSaturation) }
    override fun setSplitHighlightHue(splitHighlightHue: Float) =
        updateRecipe { it.copy(splitHighlightHue = splitHighlightHue) }
    override fun setSplitHighlightSaturation(splitHighlightSaturation: Float) =
        updateRecipe { it.copy(splitHighlightSaturation = splitHighlightSaturation) }
    override fun setSplitBalance(splitBalance: Float) =
        updateRecipe { it.copy(splitBalance = splitBalance) }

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
                lensDistortionAmount = preset.lensDistortionAmount,

                // Per-channel tone curves
                curvesToeR = preset.curvesToeR,
                curvesToeG = preset.curvesToeG,
                curvesToeB = preset.curvesToeB,
                curvesShoulderR = preset.curvesShoulderR,
                curvesShoulderG = preset.curvesShoulderG,
                curvesShoulderB = preset.curvesShoulderB,

                // HSL selective color – saturation
                hslSatReds = preset.hslSatReds,
                hslSatOranges = preset.hslSatOranges,
                hslSatYellows = preset.hslSatYellows,
                hslSatGreens = preset.hslSatGreens,
                hslSatCyans = preset.hslSatCyans,
                hslSatBlues = preset.hslSatBlues,
                hslSatPurples = preset.hslSatPurples,
                hslSatMagentas = preset.hslSatMagentas,

                // HSL selective color – luminance
                hslLumReds = preset.hslLumReds,
                hslLumOranges = preset.hslLumOranges,
                hslLumYellows = preset.hslLumYellows,
                hslLumGreens = preset.hslLumGreens,
                hslLumCyans = preset.hslLumCyans,
                hslLumBlues = preset.hslLumBlues,
                hslLumPurples = preset.hslLumPurples,
                hslLumMagentas = preset.hslLumMagentas,

                // Split toning
                splitShadowHue = preset.splitShadowHue,
                splitShadowSaturation = preset.splitShadowSaturation,
                splitHighlightHue = preset.splitHighlightHue,
                splitHighlightSaturation = preset.splitHighlightSaturation,
                splitBalance = preset.splitBalance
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
