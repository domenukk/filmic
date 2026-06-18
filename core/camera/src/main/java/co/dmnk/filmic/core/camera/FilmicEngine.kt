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

    fun loadLutFromAsset(context: Context, assetPath: String) {
        if (System.getProperty("skip_native_lib_load") == "true") return
        if (assetPath.isEmpty()) return
        try {
            val afd = context.assets.openFd(assetPath)
            val channel = java.io.FileInputStream(afd.fileDescriptor).channel
            val byteBuffer = channel.map(
                java.nio.channels.FileChannel.MapMode.READ_ONLY,
                afd.startOffset,
                afd.length
            )
            try {
                loadLutDirectNative(byteBuffer)
            } catch (e: UnsatisfiedLinkError) {
                Log.w(
                    "FilmicEngine",
                    "loadLutDirectNative not linked, falling back to loadLutNative"
                )
                // Fallback to legacy byte array copy
                val inputStream = context.assets.open(assetPath)
                val bytes = inputStream.readBytes()
                inputStream.close()
                loadLutNative(bytes)
            } catch (e: Exception) {
                Log.e("FilmicEngine", "loadLut failed", e)
            } finally {
                afd.close()
            }
        } catch (e: Exception) {
            Log.e("FilmicEngine", "Failed to memory map LUT asset: $assetPath", e)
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

    /**
     * Color transformation matrices per film stock.
     * Column-major 4×4 (matches Vulkan/WGSL convention): multiply vec4(r,g,b,1).
     * Fourth column encodes additive offset, fourth row is always [0,0,0,1].
     */
    private val filmStockColorMatrices = mapOf(
        "Faded Newsprint" to floatArrayOf(
            1.05f, 0.02f, -0.02f, 0f,
            -0.05f, 1.02f, 0.02f, 0f,
            -0.03f, -0.04f, 1.08f, 0f,
            0.01f, 0.005f, -0.01f, 1f
        ),
        "Sunday Morning" to floatArrayOf(
            1.10f, 0.05f, 0.00f, 0f,
            0.02f, 1.00f, 0.01f, 0f,
            -0.04f, -0.02f, 0.95f, 0f,
            0.02f, 0.01f, -0.005f, 1f
        ),
        "Iron & Silver" to floatArrayOf(
            0.299f, 0.299f, 0.299f, 0f,
            0.587f, 0.587f, 0.587f, 0f,
            0.114f, 0.114f, 0.114f, 0f,
            0f, 0f, 0f, 1f
        ),
        "Vivid 400" to floatArrayOf(
            1.20f, -0.05f, -0.03f, 0f,
            -0.02f, 1.15f, -0.02f, 0f,
            -0.01f, -0.03f, 1.18f, 0f,
            0f, 0f, 0f, 1f
        ),
        "Golden 200" to floatArrayOf(
            1.08f, 0.06f, 0.00f, 0f,
            0.03f, 1.05f, 0.02f, 0f,
            -0.05f, -0.03f, 0.92f, 0f,
            0.02f, 0.015f, -0.01f, 1f
        ),
        "Classic B&W" to floatArrayOf(
            0.33f, 0.33f, 0.33f, 0f,
            0.50f, 0.50f, 0.50f, 0f,
            0.17f, 0.17f, 0.17f, 0f,
            0f, 0f, 0f, 1f
        ),
        "Nostalgic Sun" to floatArrayOf(
            1.15f, 0.10f, 0.02f, 0f,
            0.05f, 0.98f, 0.00f, 0f,
            -0.08f, -0.06f, 0.85f, 0f,
            0.03f, 0.02f, -0.02f, 1f
        )
    )

    /** Identity matrix — no color transformation. */
    private val IDENTITY_MATRIX = floatArrayOf(
        1f, 0f, 0f, 0f,
        0f, 1f, 0f, 0f,
        0f, 0f, 1f, 0f,
        0f, 0f, 0f, 1f
    )

    fun updateRecipe(recipe: FilmRecipe, colorMatrix: FloatArray, blackLevel: Float) {
        try {
            updateRecipeNative(
                smartAwb = recipe.smartAwb,
                temperature = recipe.temperature,
                tint = recipe.tint,
                shadowLift = recipe.shadowLift,
                highlightRolloff = recipe.highlightRolloff,
                saturation = recipe.saturation,
                contrast = recipe.contrast,
                clarity = recipe.clarity,
                sharpening = recipe.sharpening,
                denoiseChroma = recipe.denoiseChroma,
                denoiseLuma = recipe.denoiseLuma,
                facePriorityWeight = recipe.facePriorityWeight,
                vignetteAmount = recipe.vignetteAmount,
                hdrIntensity = recipe.hdrIntensity,
                curvesMidpoint = recipe.curvesMidpoint,
                lightLeakIntensity = recipe.lightLeakIntensity,
                halationAmount = recipe.halationAmount,
                grainAmount = recipe.grainAmount,
                grainRoughness = recipe.grainRoughness,
                grainColorCorrelation = recipe.grainColorCorrelation,
                iso = recipe.iso.toInt(),
                exposureCompensation = recipe.exposureCompensation,
                peakingSensitivity = recipe.peakingSensitivity,
                peakingColor = recipe.peakingColor,
                zebraStripesEnabled = recipe.zebraStripesEnabled,
                falseColorEnabled = recipe.falseColorEnabled,
                waveformEnabled = recipe.waveformEnabled,
                logMode = recipe.logMode.toInt(),
                tonemapMode = recipe.tonemapMode,
                blackLevel = blackLevel,
                // Per-channel tone curves
                curvesToeR = recipe.curvesToeR,
                curvesToeG = recipe.curvesToeG,
                curvesToeB = recipe.curvesToeB,
                curvesShoulderR = recipe.curvesShoulderR,
                curvesShoulderG = recipe.curvesShoulderG,
                curvesShoulderB = recipe.curvesShoulderB,
                // HSL selective color — saturation
                hslSatReds = recipe.hslSatReds,
                hslSatOranges = recipe.hslSatOranges,
                hslSatYellows = recipe.hslSatYellows,
                hslSatGreens = recipe.hslSatGreens,
                hslSatCyans = recipe.hslSatCyans,
                hslSatBlues = recipe.hslSatBlues,
                hslSatPurples = recipe.hslSatPurples,
                hslSatMagentas = recipe.hslSatMagentas,
                // HSL selective color — luminance
                hslLumReds = recipe.hslLumReds,
                hslLumOranges = recipe.hslLumOranges,
                hslLumYellows = recipe.hslLumYellows,
                hslLumGreens = recipe.hslLumGreens,
                hslLumCyans = recipe.hslLumCyans,
                hslLumBlues = recipe.hslLumBlues,
                hslLumPurples = recipe.hslLumPurples,
                hslLumMagentas = recipe.hslLumMagentas,
                // Split toning
                splitShadowHue = recipe.splitShadowHue,
                splitShadowSaturation = recipe.splitShadowSaturation,
                splitHighlightHue = recipe.splitHighlightHue,
                splitHighlightSaturation = recipe.splitHighlightSaturation,
                splitBalance = recipe.splitBalance,
                colorMatrix = colorMatrix
            )
        } catch (e: UnsatisfiedLinkError) {
            Log.w("FilmicEngine", "updateRecipeNative not linked")
        }
    }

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
    private external fun loadLutNative(bytes: ByteArray)
    private external fun loadLutDirectNative(bytes: java.nio.ByteBuffer)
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

    fun processExternalRawBytes(rawBytes: ByteArray, width: Int, height: Int): ByteArray? {
        try {
            val identityMatrix = listOf(
                1f, 0f, 0f, 0f,
                0f, 1f, 0f, 0f,
                0f, 0f, 1f, 0f,
                0f, 0f, 0f, 1f
            )
            return uniffi.filmic_engine.processExternalRawBytes(
                rawBytes,
                uniffi.filmic_engine.FilmRecipe(colorMatrix = identityMatrix),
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

    external fun updateRecipeNative(
        smartAwb: Boolean,
        temperature: Float,
        tint: Float,
        shadowLift: Float,
        highlightRolloff: Float,
        saturation: Float,
        contrast: Float,
        clarity: Float,
        sharpening: Float,
        denoiseChroma: Float,
        denoiseLuma: Float,
        facePriorityWeight: Float,
        vignetteAmount: Float,
        hdrIntensity: Float,
        curvesMidpoint: Float,
        lightLeakIntensity: Float,
        halationAmount: Float,
        grainAmount: Float,
        grainRoughness: Float,
        grainColorCorrelation: Float,
        iso: Int,
        exposureCompensation: Float,
        peakingSensitivity: Float,
        peakingColor: Int,
        zebraStripesEnabled: Boolean,
        falseColorEnabled: Boolean,
        waveformEnabled: Boolean,
        logMode: Int,
        tonemapMode: Int,
        blackLevel: Float,
        // Per-channel tone curves
        curvesToeR: Float,
        curvesToeG: Float,
        curvesToeB: Float,
        curvesShoulderR: Float,
        curvesShoulderG: Float,
        curvesShoulderB: Float,
        // HSL selective color — saturation
        hslSatReds: Float,
        hslSatOranges: Float,
        hslSatYellows: Float,
        hslSatGreens: Float,
        hslSatCyans: Float,
        hslSatBlues: Float,
        hslSatPurples: Float,
        hslSatMagentas: Float,
        // HSL selective color — luminance
        hslLumReds: Float,
        hslLumOranges: Float,
        hslLumYellows: Float,
        hslLumGreens: Float,
        hslLumCyans: Float,
        hslLumBlues: Float,
        hslLumPurples: Float,
        hslLumMagentas: Float,
        // Split toning
        splitShadowHue: Float,
        splitShadowSaturation: Float,
        splitHighlightHue: Float,
        splitHighlightSaturation: Float,
        splitBalance: Float,
        colorMatrix: FloatArray
    )
}
