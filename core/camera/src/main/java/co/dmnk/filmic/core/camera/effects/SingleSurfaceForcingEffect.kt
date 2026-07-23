/*
 * Copyright (C) 2024 The Android Open Source Project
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
package co.dmnk.filmic.core.camera.effects

import androidx.camera.core.CameraEffect
import androidx.camera.core.CameraInfo
import co.dmnk.filmic.core.camera.effects.processors.VulkanSurfaceProcessor
import kotlinx.coroutines.CoroutineScope
import uniffi.filmic_engine.FilmRecipe

private const val TARGETS =
    CameraEffect.PREVIEW or CameraEffect.VIDEO_CAPTURE

/**
 * [CameraEffect] that applies a no-op effect.
 *
 * Essentially copying the camera input to the targets,
 * Preview, VideoCapture and ImageCapture.
 *
 * Used as a workaround to force the above 3 use cases to use a single camera stream.
 */
@androidx.annotation.RequiresApi(android.os.Build.VERSION_CODES.Q)
class SingleSurfaceForcingEffect(
    coroutineScope: CoroutineScope,
    targets: Int = TARGETS,
    cameraInfo: CameraInfo? = null,
    val processor: VulkanSurfaceProcessor = VulkanSurfaceProcessor(coroutineScope, cameraInfo)
) : CameraEffect(
    targets,
    Runnable::run,
    processor,
    {}
) {
    /**
     * Intentional no-op: the recipe is applied globally via [co.dmnk.filmic.core.camera.FilmicEngine]
     * rather than per-effect, because the Vulkan pipeline reads the active recipe directly from
     * Rust's global state. This method exists to satisfy the [CameraSystem] contract.
     */
    @Suppress("UNUSED_PARAMETER")
    fun setFilmRecipe(recipe: FilmRecipe) = Unit
}
