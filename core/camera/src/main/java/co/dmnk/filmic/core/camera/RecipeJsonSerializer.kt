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
package co.dmnk.filmic.core.camera

import co.dmnk.filmic.settings.model.FilmPreset
import org.json.JSONObject

/**
 * Utility for serializing and deserializing [FilmPreset] to JSON.
 */
object RecipeJsonSerializer {
    fun toJson(preset: FilmPreset): String {
        val json = JSONObject()
        json.put("name", preset.name)
        json.put("temperature", preset.temperature)
        json.put("tint", preset.tint)
        json.put("shadowLift", preset.shadowLift)
        json.put("highlightRolloff", preset.highlightRolloff)
        json.put("saturation", preset.saturation)
        json.put("contrast", preset.contrast)
        json.put("clarity", preset.clarity)
        json.put("denoiseChroma", preset.denoiseChroma)
        json.put("sharpening", preset.sharpening)
        json.put("denoiseLuma", preset.denoiseLuma)
        json.put("facePriorityWeight", preset.facePriorityWeight)
        json.put("grainRoughness", preset.grainRoughness)
        json.put("grainColorCorrelation", preset.grainColorCorrelation)
        json.put("chromaticAberrationAmount", preset.chromaticAberrationAmount)
        json.put("lensDistortionAmount", preset.lensDistortionAmount)
        json.put("grain", preset.grain)
        json.put("vignetteAmount", preset.vignetteAmount)
        json.put("hdrIntensity", preset.hdrIntensity)
        json.put("curvesMidpoint", preset.curvesMidpoint)
        json.put("lightLeakIntensity", preset.lightLeakIntensity)
        json.put("halationAmount", preset.halationAmount)
        // Per-channel tone curves
        json.put("curvesToeR", preset.curvesToeR)
        json.put("curvesToeG", preset.curvesToeG)
        json.put("curvesToeB", preset.curvesToeB)
        json.put("curvesShoulderR", preset.curvesShoulderR)
        json.put("curvesShoulderG", preset.curvesShoulderG)
        json.put("curvesShoulderB", preset.curvesShoulderB)
        // HSL selective color — saturation
        json.put("hslSatReds", preset.hslSatReds)
        json.put("hslSatOranges", preset.hslSatOranges)
        json.put("hslSatYellows", preset.hslSatYellows)
        json.put("hslSatGreens", preset.hslSatGreens)
        json.put("hslSatCyans", preset.hslSatCyans)
        json.put("hslSatBlues", preset.hslSatBlues)
        json.put("hslSatPurples", preset.hslSatPurples)
        json.put("hslSatMagentas", preset.hslSatMagentas)
        // HSL selective color — luminance
        json.put("hslLumReds", preset.hslLumReds)
        json.put("hslLumOranges", preset.hslLumOranges)
        json.put("hslLumYellows", preset.hslLumYellows)
        json.put("hslLumGreens", preset.hslLumGreens)
        json.put("hslLumCyans", preset.hslLumCyans)
        json.put("hslLumBlues", preset.hslLumBlues)
        json.put("hslLumPurples", preset.hslLumPurples)
        json.put("hslLumMagentas", preset.hslLumMagentas)
        // Split toning
        json.put("splitShadowHue", preset.splitShadowHue)
        json.put("splitShadowSaturation", preset.splitShadowSaturation)
        json.put("splitHighlightHue", preset.splitHighlightHue)
        json.put("splitHighlightSaturation", preset.splitHighlightSaturation)
        json.put("splitBalance", preset.splitBalance)
        json.put("filmStock", preset.filmStock)
        json.put("description", preset.description)
        return json.toString()
    }

    fun fromJson(jsonString: String): FilmPreset {
        val json = JSONObject(jsonString)
        return FilmPreset(
            name = json.optString("name", "Imported Recipe"),
            temperature = json.optDouble("temperature", 5500.0).toFloat(),
            tint = json.optDouble("tint", 0.0).toFloat(),
            shadowLift = json.optDouble("shadowLift", 0.0).toFloat(),
            highlightRolloff = json.optDouble("highlightRolloff", 0.0).toFloat(),
            saturation = json.optDouble("saturation", 1.0).toFloat(),
            contrast = json.optDouble("contrast", 1.0).toFloat(),
            clarity = json.optDouble("clarity", 0.0).toFloat(),
            denoiseChroma = json.optDouble("denoiseChroma", 1.0).toFloat(),
            sharpening = json.optDouble("sharpening", 0.0).toFloat(),
            denoiseLuma = json.optDouble("denoiseLuma", 1.0).toFloat(),
            facePriorityWeight = json.optDouble("facePriorityWeight", 0.0).toFloat(),
            grainRoughness = json.optDouble("grainRoughness", 0.5).toFloat(),
            grainColorCorrelation = json.optDouble("grainColorCorrelation", 0.0).toFloat(),
            chromaticAberrationAmount = json.optDouble("chromaticAberrationAmount", 0.0).toFloat(),
            lensDistortionAmount = json.optDouble("lensDistortionAmount", 0.0).toFloat(),
            grain = json.optDouble("grain", 0.0).toFloat(),
            vignetteAmount = json.optDouble("vignetteAmount", 0.0).toFloat(),
            hdrIntensity = json.optDouble("hdrIntensity", 0.0).toFloat(),
            curvesMidpoint = json.optDouble("curvesMidpoint", 0.5).toFloat(),
            lightLeakIntensity = json.optDouble("lightLeakIntensity", 0.0).toFloat(),
            halationAmount = json.optDouble("halationAmount", 0.0).toFloat(),
            // Per-channel tone curves
            curvesToeR = json.optDouble("curvesToeR", 0.0).toFloat(),
            curvesToeG = json.optDouble("curvesToeG", 0.0).toFloat(),
            curvesToeB = json.optDouble("curvesToeB", 0.0).toFloat(),
            curvesShoulderR = json.optDouble("curvesShoulderR", 0.0).toFloat(),
            curvesShoulderG = json.optDouble("curvesShoulderG", 0.0).toFloat(),
            curvesShoulderB = json.optDouble("curvesShoulderB", 0.0).toFloat(),
            // HSL selective color — saturation
            hslSatReds = json.optDouble("hslSatReds", 0.0).toFloat(),
            hslSatOranges = json.optDouble("hslSatOranges", 0.0).toFloat(),
            hslSatYellows = json.optDouble("hslSatYellows", 0.0).toFloat(),
            hslSatGreens = json.optDouble("hslSatGreens", 0.0).toFloat(),
            hslSatCyans = json.optDouble("hslSatCyans", 0.0).toFloat(),
            hslSatBlues = json.optDouble("hslSatBlues", 0.0).toFloat(),
            hslSatPurples = json.optDouble("hslSatPurples", 0.0).toFloat(),
            hslSatMagentas = json.optDouble("hslSatMagentas", 0.0).toFloat(),
            // HSL selective color — luminance
            hslLumReds = json.optDouble("hslLumReds", 0.0).toFloat(),
            hslLumOranges = json.optDouble("hslLumOranges", 0.0).toFloat(),
            hslLumYellows = json.optDouble("hslLumYellows", 0.0).toFloat(),
            hslLumGreens = json.optDouble("hslLumGreens", 0.0).toFloat(),
            hslLumCyans = json.optDouble("hslLumCyans", 0.0).toFloat(),
            hslLumBlues = json.optDouble("hslLumBlues", 0.0).toFloat(),
            hslLumPurples = json.optDouble("hslLumPurples", 0.0).toFloat(),
            hslLumMagentas = json.optDouble("hslLumMagentas", 0.0).toFloat(),
            // Split toning
            splitShadowHue = json.optDouble("splitShadowHue", 0.0).toFloat(),
            splitShadowSaturation = json.optDouble("splitShadowSaturation", 0.0).toFloat(),
            splitHighlightHue = json.optDouble("splitHighlightHue", 0.0).toFloat(),
            splitHighlightSaturation = json.optDouble("splitHighlightSaturation", 0.0).toFloat(),
            splitBalance = json.optDouble("splitBalance", 0.0).toFloat(),
            filmStock = json.optString("filmStock", "Standard"),
            description = json.optString("description", "")
        )
    }
}
