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

import android.content.Context
import android.net.Uri
import androidx.exifinterface.media.ExifInterface
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessor
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessorFeatureKey
import co.dmnk.filmic.settings.SettingsRepository
import co.dmnk.filmic.settings.model.FilmPreset
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject

object RecipeExifPostProcessorFeatureKey : ImagePostProcessorFeatureKey

class RecipeExifPostProcessor @Inject constructor(
    @param:ApplicationContext private val context: Context,
    private val settingsRepository: SettingsRepository
) : ImagePostProcessor {
    override suspend fun postProcessImage(uri: Uri) {
        val settings = settingsRepository.getCurrentDefaultCameraAppSettings()
        val preset = settings.currentFilmPreset ?: FilmPreset(
            name = "Default Pro",
            temperature = 5500.0f,
            tint = 0.0f,
            shadowLift = 0.0f,
            highlightRolloff = 0.0f,
            saturation = 1.0f,
            contrast = 1.0f,
            clarity = 0.0f,
            denoiseChroma = 1.0f,
            sharpening = 0f,
            denoiseLuma = 1.0f,
            facePriorityWeight = 0f,
            grainRoughness = 0.5f,
            grainColorCorrelation = 0f,
            grain = 0.0f,
            vignetteAmount = 0.0f,
            hdrIntensity = 0.0f,
            curvesMidpoint = 0.5f,
            lightLeakIntensity = 0.0f,
            halationAmount = 0.0f,
            filmStock = "Standard",
            description = ""
        )
        val recipeJson = RecipeJsonSerializer.toJson(preset)

        if (uri.scheme == "file") {
            val file = java.io.File(uri.path ?: throw java.io.IOException("File URI path is null"))
            val exif = ExifInterface(file.absolutePath)
            exif.setAttribute(ExifInterface.TAG_USER_COMMENT, recipeJson)
            exif.saveAttributes()
        } else {
            val pfd = context.contentResolver.openFileDescriptor(uri, "rw")
                ?: throw java.io.IOException("Failed to open file descriptor for URI: $uri")
            pfd.use {
                val exif = ExifInterface(it.fileDescriptor)
                exif.setAttribute(ExifInterface.TAG_USER_COMMENT, recipeJson)
                exif.saveAttributes()
            }
        }
    }
}
