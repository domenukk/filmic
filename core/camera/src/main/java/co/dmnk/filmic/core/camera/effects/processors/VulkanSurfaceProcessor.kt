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

import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.Surface
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.core.CameraInfo
import androidx.camera.core.SurfaceOutput
import androidx.camera.core.SurfaceProcessor
import androidx.camera.core.SurfaceRequest
import co.dmnk.filmic.core.camera.FilmicEngine
import kotlinx.coroutines.CoroutineScope

private const val TAG = "VulkanSurfaceProcessor"

@androidx.annotation.RequiresApi(android.os.Build.VERSION_CODES.Q)
@androidx.annotation.OptIn(androidx.camera.camera2.interop.ExperimentalCamera2Interop::class)
class VulkanSurfaceProcessor(
    coroutineScope: CoroutineScope,
    private val cameraInfo: CameraInfo? = null
) : SurfaceProcessor {

    init {
        Log.d(TAG, "VulkanSurfaceProcessor init")
    }

    private var imageReader: ImageReader? = null
    private var rawImageReader: ImageReader? = null
    var rawSurface: Surface? = null
        private set

    private val handlerThread = HandlerThread("VulkanSurfaceProcessor").apply { start() }
    private val handler = Handler(handlerThread.looper)

    init {
        // Check for RAW capability and create RAW ImageReader if supported
        cameraInfo?.let { info ->
            val camera2Info = Camera2CameraInfo.from(info)
            val capabilities = camera2Info.getCameraCharacteristic(
                CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES
            )
            val supportsRaw = capabilities?.contains(
                CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_RAW
            ) == true

            if (supportsRaw) {
                val map = camera2Info.getCameraCharacteristic(
                    CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP
                )
                val sizes = map?.getOutputSizes(ImageFormat.RAW_SENSOR)
                val largestSize = sizes?.maxByOrNull { it.width * it.height }

                if (largestSize != null) {
                    Log.d(TAG, "Creating RAW ImageReader with size $largestSize")
                    try {
                        rawImageReader = ImageReader.newInstance(
                            largestSize.width,
                            largestSize.height,
                            ImageFormat.RAW_SENSOR,
                            10 // Ring buffer size
                        ).apply {
                            setOnImageAvailableListener({ reader ->
                                val image = reader.acquireLatestImage()
                                if (image != null) {
                                    val hardwareBuffer = image.hardwareBuffer
                                    if (hardwareBuffer != null) {
                                        try {
                                            FilmicEngine.dispatchRawFrame(hardwareBuffer)
                                        } catch (e: Exception) {
                                            Log.e(
                                                TAG,
                                                "Failed to dispatch RAW frame to FilmicEngine",
                                                e
                                            )
                                        } finally {
                                            hardwareBuffer.close()
                                        }
                                    }
                                    image.close()
                                }
                            }, handler)
                        }
                        rawSurface = rawImageReader?.surface
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to create RAW ImageReader", e)
                    }
                }
            } else {
                Log.d(TAG, "RAW capability not supported on this device")
            }
        }
    }

    override fun onInputSurface(surfaceRequest: SurfaceRequest) {
        Log.d(TAG, "onInputSurface resolution: ${surfaceRequest.resolution}")

        // We request a lower resolution for the preview to ensure it's fast
        val width = surfaceRequest.resolution.width
        val height = surfaceRequest.resolution.height
        Log.e(TAG, "onInputSurface resolution: ${width}x$height")

        // Use PRIVATE or YUV_420_888 format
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
        imageReader?.setOnImageAvailableListener({ reader ->
            val image = reader.acquireLatestImage()
            if (image != null) {
                val hardwareBuffer = image.hardwareBuffer
                if (hardwareBuffer != null) {
                    try {
                        FilmicEngine.dispatchPreviewFrame(
                            hardwareBuffer,
                            image.width,
                            image.height
                        )
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to dispatch preview frame to FilmicEngine", e)
                    } finally {
                        hardwareBuffer.close()
                    }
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
                rawImageReader?.close()
                rawImageReader = null
                rawSurface = null
            }
        } else {
            surfaceRequest.willNotProvideSurface()
        }
    }

    override fun onOutputSurface(surfaceOutput: SurfaceOutput) {
        Log.d(TAG, "onOutputSurface size: ${surfaceOutput.size}")
        val surface = surfaceOutput.getSurface(Runnable::run) { result ->
            Log.d(TAG, "SurfaceOutput complete: $result")
            FilmicEngine.unbindSurface()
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
