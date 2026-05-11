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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import co.dmnk.filmic.core.camera.FilmicEngine
import co.dmnk.filmic.core.camera.RecipeJsonSerializer
import co.dmnk.filmic.settings.model.FilmPreset
import co.dmnk.filmic.ui.controller.recipe.FilmRecipeController
import co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

private const val TAG = "FilmRecipeControls"

@Composable
fun filmRecipeExportLauncher(
    state: FilmRecipeUiState,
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
    controller: FilmRecipeController?,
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
                                controller?.setTemperature(preset.temperature)
                                controller?.setTint(preset.tint)
                                controller?.setShadowLift(preset.shadowLift)
                                controller?.setHighlightRolloff(preset.highlightRolloff)
                                controller?.setSaturation(preset.saturation)
                                controller?.setContrast(preset.contrast)
                                controller?.setClarity(preset.clarity)
                                controller?.setDenoiseChroma(preset.denoiseChroma)
                                controller?.setSharpening(preset.sharpening)
                                controller?.setDenoiseLuma(preset.denoiseLuma)
                                controller?.setFacePriorityWeight(preset.facePriorityWeight)
                                controller?.setGrainRoughness(preset.grainRoughness)
                                controller?.setGrainColorCorrelation(preset.grainColorCorrelation)
                                controller?.setChromaticAberrationAmount(
                                    preset.chromaticAberrationAmount
                                )
                                controller?.setLensDistortionAmount(preset.lensDistortionAmount)
                                controller?.setGrain(preset.grain)
                                controller?.setVignetteAmount(preset.vignetteAmount)
                                controller?.setHdrIntensity(preset.hdrIntensity)
                                controller?.setCurvesMidpoint(preset.curvesMidpoint)
                                controller?.setLightLeakIntensity(preset.lightLeakIntensity)
                                controller?.setHalationAmount(preset.halationAmount)
                                controller?.setFilmStock(preset.filmStock)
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
    controller: FilmRecipeController?,
    context: Context = LocalContext.current
): ManagedActivityResultLauncher<Array<String>, android.net.Uri?> {
    val scope = rememberCoroutineScope()
    return rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.Default) {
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
                            scope.launch(Dispatchers.Main) {
                                controller?.setProcessedBitmap(resultBitmap)
                            }
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to process external RAW", e)
                    }
                }
            }
        }
    )
}
