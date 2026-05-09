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
    val CHROME_64 = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Chrome 64",
        description = "Inspired by classic Japanese rangefinder cameras. " +
            "Soft highlights, slightly lifted shadows, and muted tones for " +
            "a nostalgic documentary look.",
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
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val PORTRA_SOFT = uniffi.filmic_engine.FilmRecipe(
        filmStock = "Portra Soft",
        description = "Warm, inviting tones reminiscent of popular versatile " +
            "color negative films. Enhances yellows and reds with a moderate amount of grain.",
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
        colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f)
    )

    val M_MONOCHROME = uniffi.filmic_engine.FilmRecipe(
        filmStock = "M-Monochrome",
        description = "A high-contrast monochrome look inspired by legendary " +
            "German engineering. Punchy shadows, sharp clarity, and smooth highlight rolloff.",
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
    val ALL_RECIPES = listOf(
        STANDARD,
        CHROME_64,
        PORTRA_SOFT,
        M_MONOCHROME,
        NOSTALGIC_SUN,
        VIVID_400,
        GOLDEN_200,
        CLASSIC_BW
    )

    fun getLutAssetPath(filmStock: String): String {
        return when (filmStock) {
            "Chrome 64" -> "luts/classic chrome_sRGB.cube"
            "Portra Soft" -> "luts/pro neg std_sRGB.cube"
            "M-Monochrome" -> "luts/pro neg std_sRGB.cube"
            "Vivid 400" -> "luts/velvia_sRGB.cube"
            "Golden 200" -> "luts/nostalgic neg_sRGB.cube"
            "Classic B&W" -> "luts/provia_sRGB.cube"
            "Nostalgic Sun" -> "luts/nostalgic neg_sRGB.cube"
            "Standard" -> "luts/provia_sRGB.cube"
            else -> ""
        }
    }
}
