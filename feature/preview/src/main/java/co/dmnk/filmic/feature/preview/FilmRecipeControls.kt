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
package co.dmnk.filmic.feature.preview

import android.content.Context
import android.graphics.BitmapFactory
import android.util.Log
import androidx.activity.compose.ManagedActivityResultLauncher
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import co.dmnk.filmic.core.camera.FilmicEngine
import co.dmnk.filmic.core.camera.RecipeJsonSerializer
import co.dmnk.filmic.core.camera.RecipeLibrary
import co.dmnk.filmic.settings.model.FilmPreset
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.filmic_engine.FilmRecipe

private const val TAG = "FilmRecipeControls"

class FilmRecipeState {
    var temperature by mutableStateOf(5500f)
    var tint by mutableStateOf(0f)
    var shadowLift by mutableStateOf(0f)
    var highlightRolloff by mutableStateOf(0f)
    var clarity by mutableStateOf(0f)
    var grain by mutableStateOf(0f)
    var vignetteAmount by mutableStateOf(0f)
    var saturation by mutableStateOf(1.0f)
    var contrast by mutableStateOf(1.0f)
    var filmStock by mutableStateOf("Standard")
    var hdrIntensity by mutableStateOf(0f)
    var curvesMidpoint by mutableStateOf(0.5f)
    var lightLeakIntensity by mutableStateOf(0f)
    var halationAmount by mutableStateOf(0f)
    var denoiseChroma by mutableStateOf(1.0f)
    var sharpening by mutableStateOf(0f)
    var denoiseLuma by mutableStateOf(1.0f)
    var facePriorityWeight by mutableStateOf(0f)
    var grainRoughness by mutableStateOf(0.5f)
    var grainColorCorrelation by mutableStateOf(0f)
    var chromaticAberrationAmount by mutableStateOf(0f)
    var lensDistortionAmount by mutableStateOf(0f)
    var logMode by mutableStateOf(false)

    var showAnalogConfig by mutableStateOf(false)
    var processedBitmap by mutableStateOf<android.graphics.Bitmap?>(null)

    // Viewfinder overlays
}

@Composable
fun rememberFilmRecipeState(): FilmRecipeState {
    return remember { FilmRecipeState() }
}

@Composable
fun FilmRecipeEffect(
    temperature: Float,
    tint: Float,
    shadowLift: Float,
    highlightRolloff: Float,
    clarity: Float,
    grain: Float,
    vignetteAmount: Float,
    saturation: Float,
    contrast: Float,
    filmStock: String,
    hdrIntensity: Float,
    curvesMidpoint: Float,
    lightLeakIntensity: Float,
    halationAmount: Float,
    denoiseChroma: Float,
    sharpening: Float,
    denoiseLuma: Float,
    facePriorityWeight: Float,
    grainRoughness: Float,
    grainColorCorrelation: Float,
    chromaticAberrationAmount: Float,
    lensDistortionAmount: Float,
    iso: Int,
    exposureBias: Int,
    isoValues: List<String>,
    cameraController: co.dmnk.filmic.ui.controller.CameraController?,
    peakingSensitivity: Float,
    peakingColor: Int,
    zebraStripesEnabled: Boolean,
    logMode: Boolean,
    context: Context = LocalContext.current
) {
    // Handle Film Stock change (load corresponding LUT asset)
    LaunchedEffect(filmStock) {
        val assetPath = RecipeLibrary.getLutAssetPath(filmStock)
        Log.d(TAG, "Loading LUT for stock: $filmStock from $assetPath")
        try {
            FilmicEngine.loadLutFromAsset(context, assetPath)
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "Native loadLutFromAsset failed: not linked")
        }
    }

    // Pipe directly down to Vulkan Global context asynchronously
    LaunchedEffect(
        temperature, tint, shadowLift, highlightRolloff,
        saturation, contrast, clarity, grain,
        vignetteAmount, hdrIntensity, curvesMidpoint,
        lightLeakIntensity, halationAmount, denoiseChroma,
        sharpening, denoiseLuma, facePriorityWeight,
        grainRoughness, grainColorCorrelation,
        chromaticAberrationAmount, lensDistortionAmount,
        iso, exposureBias, filmStock, peakingSensitivity,
        peakingColor, zebraStripesEnabled
    ) {
        val recipe = FilmRecipe(
            temperature = temperature,
            tint = tint,
            shadowLift = shadowLift,
            highlightRolloff = highlightRolloff,
            saturation = saturation,
            contrast = contrast,
            clarity = clarity,
            denoiseChroma = denoiseChroma,
            sharpening = sharpening,
            denoiseLuma = denoiseLuma,
            facePriorityWeight = facePriorityWeight,
            grainRoughness = grainRoughness,
            grainColorCorrelation = grainColorCorrelation,
            chromaticAberrationAmount = chromaticAberrationAmount,
            lensDistortionAmount = lensDistortionAmount,
            vignetteAmount = vignetteAmount,
            hdrIntensity = hdrIntensity,
            curvesMidpoint = curvesMidpoint,
            lightLeakIntensity = lightLeakIntensity,
            halationAmount = halationAmount,
            grainAmount = grain,
            smartExposure = isoValues.getOrNull(iso) == "Auto",
            iso = (isoValues.getOrNull(iso)?.toIntOrNull() ?: 400).toUInt(),
            exposureCompensation = exposureBias / 3f,
            filmStock = filmStock,
            peakingSensitivity = peakingSensitivity,
            peakingColor = peakingColor,
            zebraStripesEnabled = zebraStripesEnabled,
            logMode = logMode
        )
        try {
            FilmicEngine.updateRecipe(recipe)
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "Native updateRecipe failed: not linked")
        }
        cameraController?.setFilmRecipe(recipe)
    }
}

@Composable
fun filmRecipeExportLauncher(
    state: FilmRecipeState,
    context: Context = LocalContext.current
): ManagedActivityResultLauncher<String, android.net.Uri?> {
    val scope = rememberCoroutineScope()
    return rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/json"),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val preset = FilmPreset(
                            name = "Exported Recipe",
                            temperature = state.temperature,
                            tint = state.tint,
                            shadowLift = state.shadowLift,
                            highlightRolloff = state.highlightRolloff,
                            saturation = state.saturation,
                            contrast = state.contrast,
                            clarity = state.clarity,
                            denoiseChroma = state.denoiseChroma,
                            sharpening = state.sharpening,
                            denoiseLuma = state.denoiseLuma,
                            facePriorityWeight = state.facePriorityWeight,
                            grainRoughness = state.grainRoughness,
                            grainColorCorrelation = state.grainColorCorrelation,
                            chromaticAberrationAmount = state.chromaticAberrationAmount,
                            lensDistortionAmount = state.lensDistortionAmount,
                            grain = state.grain,
                            vignetteAmount = state.vignetteAmount,
                            hdrIntensity = state.hdrIntensity,
                            curvesMidpoint = state.curvesMidpoint,
                            lightLeakIntensity = state.lightLeakIntensity,
                            halationAmount = state.halationAmount,
                            filmStock = state.filmStock
                        )
                        val json = RecipeJsonSerializer.toJson(preset)
                        context.contentResolver.openOutputStream(it)?.use { os ->
                            os.write(json.toByteArray())
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to export recipe", e)
                    }
                }
            }
        }
    )
}

@Composable
fun filmRecipeImportLauncher(
    state: FilmRecipeState,
    context: Context = LocalContext.current
): ManagedActivityResultLauncher<Array<String>, android.net.Uri?> {
    val scope = rememberCoroutineScope()
    return rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val json = context.contentResolver.openInputStream(it)
                            ?.bufferedReader()?.use { reader -> reader.readText() }
                        if (json != null) {
                            val preset = RecipeJsonSerializer.fromJson(json)
                            scope.launch(Dispatchers.Main) {
                                state.temperature = preset.temperature
                                state.tint = preset.tint
                                state.shadowLift = preset.shadowLift
                                state.highlightRolloff = preset.highlightRolloff
                                state.saturation = preset.saturation
                                state.contrast = preset.contrast
                                state.clarity = preset.clarity
                                state.denoiseChroma = preset.denoiseChroma
                                state.sharpening = preset.sharpening
                                state.denoiseLuma = preset.denoiseLuma
                                state.facePriorityWeight = preset.facePriorityWeight
                                state.grainRoughness = preset.grainRoughness
                                state.grainColorCorrelation = preset.grainColorCorrelation
                                state.chromaticAberrationAmount = preset.chromaticAberrationAmount
                                state.lensDistortionAmount = preset.lensDistortionAmount
                                state.grain = preset.grain
                                state.vignetteAmount = preset.vignetteAmount
                                state.hdrIntensity = preset.hdrIntensity
                                state.curvesMidpoint = preset.curvesMidpoint
                                state.lightLeakIntensity = preset.lightLeakIntensity
                                state.halationAmount = preset.halationAmount
                                state.filmStock = preset.filmStock
                            }
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to import recipe", e)
                    }
                }
            }
        }
    )
}

@Composable
fun rawPickerLauncher(
    state: FilmRecipeState,
    context: Context = LocalContext.current
): ManagedActivityResultLauncher<Array<String>, android.net.Uri?> {
    val scope = rememberCoroutineScope()
    return rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val inputStream = context.contentResolver.openInputStream(it)
                        val byteArray = inputStream?.readBytes() ?: ByteArray(0)
                        inputStream?.close()

                        val options = BitmapFactory.Options()
                        options.inJustDecodeBounds = true
                        BitmapFactory.decodeByteArray(
                            byteArray,
                            0,
                            byteArray.size,
                            options
                        )
                        val width = if (options.outWidth > 0) options.outWidth else 4000
                        val height = if (options.outHeight > 0) options.outHeight else 3000

                        val byteBuffer = ByteBuffer.allocateDirect(byteArray.size)
                        byteBuffer.put(byteArray)

                        val resultBytes = FilmicEngine.processExternalRawBytesNative(
                            byteBuffer,
                            width,
                            height
                        )

                        if (resultBytes != null && resultBytes.isNotEmpty()) {
                            val resultBitmap = BitmapFactory.decodeByteArray(
                                resultBytes,
                                0,
                                resultBytes.size
                            )
                            state.processedBitmap = resultBitmap
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to process external RAW", e)
                    }
                }
            }
        }
    )
}
