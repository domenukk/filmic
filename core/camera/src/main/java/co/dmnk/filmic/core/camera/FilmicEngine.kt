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

import android.util.Log
import android.view.Surface
import uniffi.filmic_engine.FilmRecipe

object FilmicEngine {

    init {
        System.setProperty("uniffi.component.filmic_engine.libraryOverride", "filmic_engine")
        if (System.getProperty("skip_native_lib_load") != "true") {
            try {
                System.loadLibrary("filmic_engine")
            } catch (e: UnsatisfiedLinkError) {
                Log.e("FilmicEngine", "Failed to load filmic_engine library", e)
            }
        }
    }

    fun bindSurface(surface: Surface, matrix: FloatArray) {
        try {
            bindSurfaceNative(surface, matrix)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "bindSurfaceNative not linked (likely host test)")
        }
    }

    fun unbindSurface() {
        try {
            unbindSurfaceNative()
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "unbindSurfaceNative not linked")
        }
    }

    fun bindEncoderSurface(surface: Surface) {
        try {
            bindEncoderSurfaceNative(surface)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "bindEncoderSurfaceNative not linked")
        }
    }

    fun unbindEncoderSurface() {
        try {
            unbindEncoderSurfaceNative()
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "unbindEncoderSurfaceNative not linked")
        }
    }

    fun dispatchRawFrame(buffer: android.hardware.HardwareBuffer) {
        try {
            dispatchRawFrameNative(buffer)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "dispatchRawFrameNative not linked")
        }
    }

    fun dispatchPreviewFrame(buffer: android.hardware.HardwareBuffer, width: Int, height: Int) {
        try {
            dispatchPreviewFrameNative(buffer, width, height)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "dispatchPreviewFrameNative not linked")
        }
    }

    fun setThermalThrottling(throttled: Boolean) {
        try {
            setThermalThrottlingNative(throttled)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "setThermalThrottlingNative not linked")
        }
    }

    @Volatile
    private var activeRecipe: FilmRecipe = RecipeLibrary.STANDARD

    /**
     * Pushes [recipe] to the native engine as the active grading recipe.
     *
     * The live preview and still/video capture pipeline read the active recipe
     * every frame via UniFFI, so changes take effect immediately. The recipe's
     * `colorMatrix` is carried as a field, so no separate matrix plumbing is
     * required.
     */
    fun setFilmRecipe(recipe: FilmRecipe) {
        activeRecipe = recipe
        try {
            uniffi.filmic_engine.setFilmRecipe(recipe)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "setFilmRecipe native not linked", e)
        }
    }

    fun getActiveFilmRecipe(): FilmRecipe = activeRecipe

    fun captureRetroactiveFrame(timestampNs: Long): ByteArray? {
        try {
            return captureRetroactiveFrameNative(timestampNs)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "captureRetroactiveFrameNative not linked")
        }
        return null
    }

    fun captureHiResBurst(count: Int): ByteArray? {
        try {
            return captureHiResBurstNative(count)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "captureHiResBurstNative not linked")
        }
        return null
    }

    private external fun bindSurfaceNative(surface: Surface, matrix: FloatArray)
    private external fun unbindSurfaceNative()
    private external fun bindEncoderSurfaceNative(surface: Surface)
    private external fun unbindEncoderSurfaceNative()
    private external fun dispatchRawFrameNative(buffer: android.hardware.HardwareBuffer)
    private external fun dispatchPreviewFrameNative(
        buffer: android.hardware.HardwareBuffer,
        width: Int,
        height: Int
    )
    private external fun setThermalThrottlingNative(throttled: Boolean)
    private external fun captureRetroactiveFrameNative(timestampNs: Long): ByteArray?
    private external fun captureHiResBurstNative(count: Int): ByteArray?

    fun processHardwareBuffer(
        buffer: android.hardware.HardwareBuffer,
        width: Int,
        height: Int
    ): ByteArray? {
        try {
            return processHardwareBufferNative(buffer, width, height)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "processHardwareBufferNative not linked")
            return null
        }
    }

    fun processExternalRawBytes(buffer: java.nio.ByteBuffer, width: Int, height: Int): ByteArray? {
        try {
            return processExternalRawBytesNative(buffer, width, height)
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "processExternalRawBytesNative not linked")
            return null
        }
    }

    fun processExternalRawBytes(
        rawBytes: ByteArray,
        width: Int,
        height: Int,
        recipe: FilmRecipe = activeRecipe
    ): ByteArray? {
        try {
            return uniffi.filmic_engine.processExternalRawBytes(
                rawBytes,
                recipe,
                width.toUInt(),
                height.toUInt()
            )
        } catch (e: Throwable) {
            Log.w("FilmicEngine", "processExternalRawBytes (byte array) failed: ${e.message}")
            return null
        }
    }

    fun exportDng(bytes: ByteArray, width: Int, height: Int): ByteArray? {
        try {
            return uniffi.filmic_engine.exportDng(bytes, width.toUInt(), height.toUInt())
        } catch (e: Throwable) {
            Log.e("FilmicEngine", "exportDng failed", e)
            return null
        }
    }

    external fun processHardwareBufferNative(
        buffer: android.hardware.HardwareBuffer,
        width: Int,
        height: Int
    ): ByteArray?

    external fun processExternalRawBytesNative(
        buffer: java.nio.ByteBuffer,
        width: Int,
        height: Int
    ): ByteArray?

}
