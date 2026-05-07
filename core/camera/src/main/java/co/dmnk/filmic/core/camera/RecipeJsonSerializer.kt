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
package com.google.jetpackcamera.core.camera

import com.google.jetpackcamera.settings.model.FilmPreset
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
        json.put("grain", preset.grain)
        json.put("vignetteAmount", preset.vignetteAmount)
        json.put("hdrIntensity", preset.hdrIntensity)
        json.put("curvesMidpoint", preset.curvesMidpoint)
        json.put("lightLeakIntensity", preset.lightLeakIntensity)
        json.put("halationAmount", preset.halationAmount)
        json.put("filmStock", preset.filmStock)
        json.put("description", preset.description)
        return json.toString(2)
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
            grain = json.optDouble("grain", 0.0).toFloat(),
            vignetteAmount = json.optDouble("vignetteAmount", 0.0).toFloat(),
            hdrIntensity = json.optDouble("hdrIntensity", 0.0).toFloat(),
            curvesMidpoint = json.optDouble("curvesMidpoint", 0.5).toFloat(),
            lightLeakIntensity = json.optDouble("lightLeakIntensity", 0.0).toFloat(),
            halationAmount = json.optDouble("halationAmount", 0.0).toFloat(),
            filmStock = json.optString("filmStock", "Standard"),
            description = json.optString("description", "")
        )
    }
}
