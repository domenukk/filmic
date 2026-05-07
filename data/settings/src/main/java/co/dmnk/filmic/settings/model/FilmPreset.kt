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
package co.dmnk.filmic.settings.model

data class FilmPreset(
    val name: String = "Default Pro",
    val temperature: Float = 5500.0f,
    val tint: Float = 0.0f,
    val shadowLift: Float = 0.0f,
    val highlightRolloff: Float = 0.0f,
    val saturation: Float = 1.0f,
    val contrast: Float = 1.0f,
    val clarity: Float = 0.0f,
    val denoiseChroma: Float = 1.0f,
    val sharpening: Float = 0f,
    val denoiseLuma: Float = 1.0f,
    val facePriorityWeight: Float = 0f,
    val grainRoughness: Float = 0.5f,
    val grainColorCorrelation: Float = 0f,
    val chromaticAberrationAmount: Float = 0.0f,
    val lensDistortionAmount: Float = 0.0f,
    val grain: Float = 0.0f,
    val vignetteAmount: Float = 0.0f,
    val hdrIntensity: Float = 0.0f,
    val curvesMidpoint: Float = 0.5f,
    val lightLeakIntensity: Float = 0.0f,
    val halationAmount: Float = 0.0f,
    val filmStock: String = "Standard",
    val description: String = ""
)
