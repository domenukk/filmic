package com.google.jetpackcamera.core.camera

import android.content.Context
import android.net.Uri
import androidx.exifinterface.media.ExifInterface
import com.google.jetpackcamera.core.camera.postprocess.ImagePostProcessor
import com.google.jetpackcamera.core.camera.postprocess.ImagePostProcessorFeatureKey
import com.google.jetpackcamera.settings.SettingsRepository
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject

object RecipeExifPostProcessorFeatureKey : ImagePostProcessorFeatureKey

class RecipeExifPostProcessor @Inject constructor(
    @ApplicationContext private val context: Context,
    private val settingsRepository: SettingsRepository
) : ImagePostProcessor {
    override suspend fun postProcessImage(uri: Uri) {
        val preset = settingsRepository.getCurrentDefaultCameraAppSettings().filmPreset
        val recipeJson = RecipeJsonSerializer.toJson(preset)
        
        context.contentResolver.openFileDescriptor(uri, "rw")?.use { pfd ->
            val exif = ExifInterface(pfd.fileDescriptor)
            exif.setAttribute(ExifInterface.TAG_USER_COMMENT, recipeJson)
            exif.saveAttributes()
        }
    }
}
