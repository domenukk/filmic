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
package com.google.jetpackcamera.feature.preview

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
import com.google.jetpackcamera.core.camera.FilmRecipe
import com.google.jetpackcamera.core.camera.FilmicEngine
import com.google.jetpackcamera.core.camera.RecipeJsonSerializer
import com.google.jetpackcamera.core.camera.RecipeLibrary
import com.google.jetpackcamera.settings.model.FilmPreset
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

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

    var showAnalogConfig by mutableStateOf(false)
    var gridEnabled by mutableStateOf(true)
    var peakingSensitivity by mutableStateOf(0f)
    var peakingColor by mutableStateOf(0)
    var zebraStripesEnabled by mutableStateOf(false)
    var zslEnabled by mutableStateOf(true)
    var hiResEnabled by mutableStateOf(false)
    var burstCount by mutableStateOf(8)

    var processedBitmap by mutableStateOf<android.graphics.Bitmap?>(null)
}

@Composable
fun rememberFilmRecipeState(): FilmRecipeState {
    return remember { FilmRecipeState() }
}

@Composable
fun FilmRecipeEffect(
    state: FilmRecipeState,
    iso: Int,
    exposureBias: Int,
    isoValues: List<String>,
    context: Context = LocalContext.current
) {
    // Handle Film Stock change (load corresponding LUT asset)
    LaunchedEffect(state.filmStock) {
        val assetPath = RecipeLibrary.getLutAssetPath(state.filmStock)
        Log.d(TAG, "Loading LUT for stock: \${state.filmStock} from \$assetPath")
        try {
            FilmicEngine.loadLutFromAsset(context, assetPath)
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "Native loadLutFromAsset failed: not linked")
        }
    }

    // Pipe directly down to Vulkan Global context asynchronously
    LaunchedEffect(
        state.temperature, state.tint, state.shadowLift, state.highlightRolloff,
        state.saturation, state.contrast, state.clarity, state.grain,
        state.vignetteAmount, state.hdrIntensity, state.curvesMidpoint,
        state.lightLeakIntensity, state.halationAmount,
        iso, exposureBias, state.filmStock, state.peakingSensitivity,
        state.peakingColor, state.zebraStripesEnabled
    ) {
        try {
            FilmicEngine.updateRecipe(
                FilmRecipe(
                    temperature = state.temperature,
                    tint = state.tint,
                    shadowLift = state.shadowLift,
                    highlightRolloff = state.highlightRolloff,
                    saturation = state.saturation,
                    contrast = state.contrast,
                    clarity = state.clarity,
                    denoiseChroma = 1.0f,
                    vignetteAmount = state.vignetteAmount,
                    hdrIntensity = state.hdrIntensity,
                    curvesMidpoint = state.curvesMidpoint,
                    lightLeakIntensity = state.lightLeakIntensity,
                    halationAmount = state.halationAmount,
                    grainAmount = state.grain,
                    iso = isoValues.getOrNull(iso)?.toIntOrNull() ?: 400,
                    exposureCompensation = exposureBias / 3f,
                    filmStock = state.filmStock,
                    peakingSensitivity = state.peakingSensitivity,
                    peakingColor = state.peakingColor,
                    zebraStripesEnabled = state.zebraStripesEnabled
                )
            )
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "Native updateRecipe failed: not linked")
        }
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
