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
package co.dmnk.filmic.core.camera.effects.processors

import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import androidx.camera.core.SurfaceOutput
import androidx.camera.core.SurfaceProcessor
import androidx.camera.core.SurfaceRequest
import co.dmnk.filmic.core.camera.FilmicEngine
import kotlinx.coroutines.CoroutineScope

private const val TAG = "VulkanSurfaceProcessor"

class VulkanSurfaceProcessor(coroutineScope: CoroutineScope) : SurfaceProcessor {

    init {
        Log.d(TAG, "VulkanSurfaceProcessor init")
    }

    private var imageReader: ImageReader? = null
    private val handlerThread = HandlerThread("VulkanSurfaceProcessor").apply { start() }
    private val handler = Handler(handlerThread.looper)

    override fun onInputSurface(surfaceRequest: SurfaceRequest) {
        Log.d(TAG, "onInputSurface resolution: ${surfaceRequest.resolution}")

        // We request a lower resolution for the preview to ensure it's fast
        val width = surfaceRequest.resolution.width
        val height = surfaceRequest.resolution.height
        Log.e(TAG, "onInputSurface resolution: ${width}x$height")

        // Use PRIVATE or YUV_420_888 format
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
            try {
                imageReader = ImageReader.newInstance(
                    width,
                    height,
                    android.graphics.ImageFormat.YUV_420_888,
                    4,
                    android.hardware.HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE
                )
            } catch (e: Exception) {
                Log.e(TAG, "Failed to create ImageReader", e)
                surfaceRequest.willNotProvideSurface()
                return
            }
        } else {
            Log.e(TAG, "VulkanSurfaceProcessor requires API level 29+")
            surfaceRequest.willNotProvideSurface()
            return
        }
        imageReader?.setOnImageAvailableListener({ reader ->
            Log.d(TAG, "onImageAvailable")
            val image = reader.acquireLatestImage()
            if (image != null) {
                Log.e(TAG, "onImageAvailable format: ${image.format}")
                val hardwareBuffer = image.hardwareBuffer
                if (hardwareBuffer != null) {
                    val cropRect = image.cropRect
                    FilmicEngine.dispatchPreviewFrame(
                        hardwareBuffer,
                        cropRect.width(),
                        cropRect.height()
                    )
                    hardwareBuffer.close()
                }
                image.close()
            }
        }, handler)

        val surface = imageReader?.surface
        if (surface != null) {
            surfaceRequest.provideSurface(surface, { it.run() }) { result ->
                Log.d(TAG, "SurfaceRequest complete: $result")
                imageReader?.close()
                imageReader = null
            }
        } else {
            surfaceRequest.willNotProvideSurface()
        }
    }

    override fun onOutputSurface(surfaceOutput: SurfaceOutput) {
        Log.d(TAG, "onOutputSurface size: ${surfaceOutput.size}")
        val surface = surfaceOutput.getSurface(Runnable::run) { result ->
            Log.d(TAG, "SurfaceOutput complete: $result")
        }
        val matrix = FloatArray(16)
        val sourceMatrix = FloatArray(16).apply {
            this[0] = 1.0f
            this[5] = 1.0f
            this[10] = 1.0f
            this[15] = 1.0f
        }
        surfaceOutput.updateTransformMatrix(matrix, sourceMatrix)
        Log.d(TAG, "onOutputSurface: binding surface with matrix")
        FilmicEngine.bindSurface(surface, matrix)
    }
}
