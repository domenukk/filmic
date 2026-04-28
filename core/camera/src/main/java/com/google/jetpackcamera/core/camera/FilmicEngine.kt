package com.google.jetpackcamera.core.camera

import android.content.Context
import android.view.Surface
import android.util.Log

object FilmicEngine {

    init {
        try {
            System.loadLibrary("filmic_engine")
        } catch (e: UnsatisfiedLinkError) {
            Log.e("FilmicEngine", "Failed to load filmic_engine library", e)
        }
    }

    fun loadLutFromAsset(context: Context, assetPath: String) {
        try {
            val inputStream = context.assets.open(assetPath)
            val bytes = inputStream.readBytes()
            inputStream.close()
            try {
                uniffi.filmic_engine.loadLut(bytes)
            } catch (e: Exception) {
                Log.w("FilmicEngine", "loadLut failed", e)
            }
        } catch (e: Exception) {
            Log.e("FilmicEngine", "Failed to load LUT from asset: $assetPath", e)
        }
    }

    fun bindSurface(surface: Surface) {
        try {
            bindSurfaceNative(surface)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "bindSurfaceNative not linked (likely host test)")
        }
    }

    fun dispatchRawFrame(buffer: android.hardware.HardwareBuffer) {
        try {
            dispatchRawFrameNative(buffer)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "dispatchRawFrameNative not linked")
        }
    }

    fun setThermalThrottling(throttled: Boolean) {
        try {
            setThermalThrottlingNative(throttled)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "setThermalThrottlingNative not linked")
        }
    }

    private external fun bindSurfaceNative(surface: Surface)
    private external fun dispatchRawFrameNative(buffer: android.hardware.HardwareBuffer)
    private external fun setThermalThrottlingNative(throttled: Boolean)
    
    external fun processExternalRawBytesNative(bytes: ByteArray): ByteArray?
    
    external fun updateRecipeNative(
        temperature: Float,
        tint: Float,
        shadowLift: Float,
        highlightRolloff: Float,
        clarity: Float,
        denoiseChroma: Float,
        vignetteAmount: Float,
        hdrIntensity: Float,
        curvesMidpoint: Float,
        lightLeakIntensity: Float,
        halationAmount: Float,
        grainAmount: Float
    )
}
