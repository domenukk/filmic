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

import uniffi.filmic_engine.FilmRecipe

/**
 * Static library of pre-bundled film simulations.
 */
object RecipeLibrary {
    val FADED_NEWSPRINT = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Faded Newsprint",
        description = "Cool documentary tones with desaturated highlights " +
            "and lifted shadows. Subtle blue emphasis for a newsprint feel.",
        temperature = 5200f,
        tint = -0.05f,
        shadowLift = -0.1f,
        highlightRolloff = 0.2f,
        saturation = 0.95f,
        contrast = 1.05f,
        clarity = 0.2f,
        sharpening = 0.15f,
        denoiseChroma = 0.8f,
        denoiseLuma = 0.05f,
        vignetteAmount = 0.3f,
        curvesMidpoint = 0.45f,
        halationAmount = 0.05f,
        grainAmount = 0.08f,
        lightLeakIntensity = 0.01f,
        curvesToeB = 0.15f,
        curvesShoulderR = -0.05f,
        hslSatBlues = 0.15f,
        hslSatCyans = 0.1f,
        splitShadowHue = 220.0f,
        splitShadowSaturation = 0.08f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val SUNDAY_MORNING = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Sunday Morning",
        description = "Warm portrait tones with soft highlights and " +
            "flattering skin rendition. A gentle, inviting warmth throughout.",
        temperature = 5800f,
        tint = 0.1f,
        shadowLift = 0.15f,
        highlightRolloff = 0.4f,
        saturation = 1.1f,
        contrast = 0.95f,
        clarity = -0.15f,
        sharpening = 0.05f,
        denoiseChroma = 1.0f,
        denoiseLuma = 0.2f,
        vignetteAmount = 0.1f,
        curvesMidpoint = 0.55f,
        halationAmount = 0.25f,
        grainAmount = 0.15f,
        lightLeakIntensity = 0.05f,
        curvesToeR = 0.08f,
        hslSatOranges = 0.12f,
        hslLumOranges = 0.08f,
        hslSatYellows = 0.08f,
        splitHighlightHue = 40.0f,
        splitHighlightSaturation = 0.06f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val IRON_AND_SILVER = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Iron & Silver",
        description = "High-contrast black and white with deep blacks, " +
            "bright highlights, and sharp clarity. Bold and timeless.",
        temperature = 5500f,
        tint = 0f,
        shadowLift = 0.05f,
        highlightRolloff = 0.3f,
        saturation = 0.0f,
        contrast = 1.1f,
        clarity = 0.4f,
        sharpening = 0.25f,
        denoiseChroma = 1.0f,
        denoiseLuma = 0.0f,
        vignetteAmount = 0.2f,
        curvesMidpoint = 0.5f,
        halationAmount = 0.05f,
        grainAmount = 0.3f,
        lightLeakIntensity = 0.0f,
        curvesToeR = -0.08f,
        curvesToeG = -0.08f,
        curvesToeB = -0.08f,
        curvesShoulderR = 0.05f,
        curvesShoulderG = 0.05f,
        curvesShoulderB = 0.05f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val STANDARD = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Standard",
        description = "Close to zero post processing. Neutral colors and standard digital curve.",
        denoiseChroma = 1.0f,
        facePriorityWeight = 1.0f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val NOSTALGIC_SUN = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Nostalgic Sun",
        description = "Super filmic vibey look with heavy light leaks, " +
            "strong halation, and orange color shift.",
        temperature = 8000f,
        tint = -0.2f,
        shadowLift = 0.5f,
        highlightRolloff = -0.6f,
        clarity = -0.5f,
        grainAmount = 1.2f,
        vignetteAmount = 0.6f,
        hdrIntensity = 0.4f,
        curvesMidpoint = 0.4f,
        lightLeakIntensity = 1.5f,
        halationAmount = 1.5f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val VIVID_400 = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Vivid 400",
        description = "Highly digital, punchy colors and deep shadows. " +
            "Inspired by popular consumer color negative films.",
        temperature = 5300f,
        tint = -0.1f,
        shadowLift = -0.2f,
        highlightRolloff = 0.1f,
        saturation = 1.0f,
        contrast = 1.0f,
        clarity = 0.3f,
        sharpening = 0.4f,
        denoiseChroma = 0.8f,
        denoiseLuma = 0.2f,
        vignetteAmount = 0.2f,
        curvesMidpoint = 0.4f,
        halationAmount = 0.0f,
        grainAmount = 0.1f,
        lightLeakIntensity = 0.0f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val GOLDEN_200 = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Golden 200",
        description = "Warm, vintage daylight colors with a slight green/yellow shift " +
            "in the shadows. Perfect for sunny days.",
        temperature = 6500f,
        tint = 0.15f,
        shadowLift = 0.2f,
        highlightRolloff = 0.3f,
        saturation = 1.05f,
        contrast = 1.0f,
        clarity = 0.1f,
        sharpening = 0.1f,
        denoiseChroma = 0.9f,
        denoiseLuma = 0.1f,
        vignetteAmount = 0.15f,
        curvesMidpoint = 0.5f,
        halationAmount = 0.1f,
        grainAmount = 0.2f,
        lightLeakIntensity = 0.02f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val CLASSIC_BW = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Classic B&W",
        description = "Gritty, high-ISO black and white film look. " +
            "Pronounced grain and strong contrast for street photography.",
        temperature = 5000f,
        tint = 0f,
        shadowLift = 0.1f,
        highlightRolloff = 0.2f,
        saturation = 0.0f,
        contrast = 1.3f,
        clarity = 0.5f,
        sharpening = 0.3f,
        denoiseChroma = 1.0f,
        denoiseLuma = 0.0f,
        vignetteAmount = 0.4f,
        curvesMidpoint = 0.45f,
        halationAmount = 0.05f,
        grainAmount = 0.8f,
        lightLeakIntensity = 0.0f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )
    val CHROME_64 = uniffi.filmic_engine.FilmRecipe(
        name = "Chrome 64",
        filmStock = "Chrome 64",
        description = "Reversal slide emulsion with deep blacks, crisp contrast, " +
            "and warm red-amber saturation.",
        iso = 64u,
        temperature = 5500f,
        tint = 2.0f,
        shadowLift = -0.06f,
        highlightRolloff = 0.25f,
        saturation = 1.16f,
        contrast = 1.22f,
        clarity = 0.24f,
        sharpening = 0.28f,
        denoiseChroma = 0.90f,
        denoiseLuma = 0.08f,
        vignetteAmount = 0.18f,
        curvesMidpoint = 0.48f,
        halationAmount = 0.08f,
        grainAmount = 0.09f,
        grainRoughness = 0.35f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val TUNGSTEN_800T = uniffi.filmic_engine.FilmRecipe(
        name = "Tungsten 800T",
        filmStock = "Tungsten 800T",
        description = "High-speed tungsten motion-picture negative with remjet-free " +
            "crimson halation and cool cyan shadows.",
        iso = 800u,
        temperature = 3800f,
        tint = -6.0f,
        shadowLift = 0.08f,
        highlightRolloff = 0.48f,
        saturation = 1.12f,
        contrast = 1.14f,
        clarity = 0.12f,
        sharpening = 0.18f,
        denoiseChroma = 0.72f,
        denoiseLuma = 0.10f,
        vignetteAmount = 0.28f,
        curvesMidpoint = 0.46f,
        halationAmount = 0.72f,
        grainAmount = 0.42f,
        grainRoughness = 0.65f,
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val ALL_RECIPES = listOf(
        STANDARD,
        CHROME_64,
        SUNDAY_MORNING,
        GOLDEN_200,
        VIVID_400,
        NOSTALGIC_SUN,
        TUNGSTEN_800T,
        FADED_NEWSPRINT,
        CLASSIC_BW,
        IRON_AND_SILVER
    )

    fun getRecipeByName(name: String): FilmRecipe {
        return ALL_RECIPES.firstOrNull {
            it.filmStock.equals(name, ignoreCase = true) ||
                it.name.equals(name, ignoreCase = true)
        } ?: STANDARD
    }

    fun getLutAssetPath(filmStock: String): String {
        return when (filmStock) {
            "Chrome 64", "Kodachrome 64" -> "luts/chrome_64.cube"
            "Sunday Morning" -> "luts/sunday_morning.cube"
            "Faded Newsprint" -> "luts/m_monochrome.cube"
            "Iron & Silver" -> "luts/classic_bw.cube"
            "Vivid 400" -> "luts/vivid_color.cube"
            "Golden 200" -> "luts/golden_200.cube"
            "Classic B&W" -> "luts/classic_bw.cube"
            "Nostalgic Sun", "Tungsten 800T", "CineStill 800T" -> "luts/nostalgic_sun.cube"
            "Standard" -> ""
            else -> ""
        }
    }
}
