package com.google.jetpackcamera.core.camera.effects.processors

import android.media.ImageReader
import android.graphics.PixelFormat
import android.util.Log
import android.os.Handler
import android.os.HandlerThread
import androidx.camera.core.SurfaceOutput
import androidx.camera.core.SurfaceProcessor
import androidx.camera.core.SurfaceRequest
import com.google.jetpackcamera.core.camera.FilmicEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update

private const val TAG = "VulkanSurfaceProcessor"

class VulkanSurfaceProcessor(coroutineScope: CoroutineScope) : SurfaceProcessor {

    private var imageReader: ImageReader? = null
    private val handlerThread = HandlerThread("VulkanSurfaceProcessor").apply { start() }
    private val handler = Handler(handlerThread.looper)

    override fun onInputSurface(surfaceRequest: SurfaceRequest) {
        Log.d(TAG, "onInputSurface: ${surfaceRequest.resolution}")
        
        // We request a lower resolution for the preview to ensure it's fast
        val width = surfaceRequest.resolution.width
        val height = surfaceRequest.resolution.height
        
        // Use PRIVATE or YUV_420_888 format
        imageReader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 2, android.hardware.HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE)
        imageReader?.setOnImageAvailableListener({ reader ->
            val image = reader.acquireLatestImage()
            if (image != null) {
                val hardwareBuffer = image.hardwareBuffer
                if (hardwareBuffer != null) {
                    FilmicEngine.dispatchPreviewFrame(hardwareBuffer)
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
        Log.d(TAG, "onOutputSurface: ${surfaceOutput.size}")
        val surface = surfaceOutput.getSurface(Runnable::run) { result ->
            Log.d(TAG, "SurfaceOutput complete: $result")
        }
        FilmicEngine.bindSurface(surface)
    }
}
