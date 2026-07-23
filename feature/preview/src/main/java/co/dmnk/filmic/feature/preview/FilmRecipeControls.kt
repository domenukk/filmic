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
import co.dmnk.filmic.core.camera.RecipeJsonSerializer
import co.dmnk.filmic.settings.model.FilmPreset
import co.dmnk.filmic.ui.controller.recipe.FilmRecipeController
import co.dmnk.filmic.ui.uistate.capture.FilmRecipeUiState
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

                            // Per-channel tone curves
                            curvesToeR = state.curvesToeR,
                            curvesToeG = state.curvesToeG,
                            curvesToeB = state.curvesToeB,
                            curvesShoulderR = state.curvesShoulderR,
                            curvesShoulderG = state.curvesShoulderG,
                            curvesShoulderB = state.curvesShoulderB,

                            // HSL selective color – saturation
                            hslSatReds = state.hslSatReds,
                            hslSatOranges = state.hslSatOranges,
                            hslSatYellows = state.hslSatYellows,
                            hslSatGreens = state.hslSatGreens,
                            hslSatCyans = state.hslSatCyans,
                            hslSatBlues = state.hslSatBlues,
                            hslSatPurples = state.hslSatPurples,
                            hslSatMagentas = state.hslSatMagentas,

                            // HSL selective color – luminance
                            hslLumReds = state.hslLumReds,
                            hslLumOranges = state.hslLumOranges,
                            hslLumYellows = state.hslLumYellows,
                            hslLumGreens = state.hslLumGreens,
                            hslLumCyans = state.hslLumCyans,
                            hslLumBlues = state.hslLumBlues,
                            hslLumPurples = state.hslLumPurples,
                            hslLumMagentas = state.hslLumMagentas,

                            // Split toning
                            splitShadowHue = state.splitShadowHue,
                            splitShadowSaturation = state.splitShadowSaturation,
                            splitHighlightHue = state.splitHighlightHue,
                            splitHighlightSaturation = state.splitHighlightSaturation,
                            splitBalance = state.splitBalance,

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

                                // Per-channel tone curves
                                controller?.setCurvesToeR(preset.curvesToeR)
                                controller?.setCurvesToeG(preset.curvesToeG)
                                controller?.setCurvesToeB(preset.curvesToeB)
                                controller?.setCurvesShoulderR(preset.curvesShoulderR)
                                controller?.setCurvesShoulderG(preset.curvesShoulderG)
                                controller?.setCurvesShoulderB(preset.curvesShoulderB)

                                // HSL selective color – saturation
                                controller?.setHslSatReds(preset.hslSatReds)
                                controller?.setHslSatOranges(preset.hslSatOranges)
                                controller?.setHslSatYellows(preset.hslSatYellows)
                                controller?.setHslSatGreens(preset.hslSatGreens)
                                controller?.setHslSatCyans(preset.hslSatCyans)
                                controller?.setHslSatBlues(preset.hslSatBlues)
                                controller?.setHslSatPurples(preset.hslSatPurples)
                                controller?.setHslSatMagentas(preset.hslSatMagentas)

                                // HSL selective color – luminance
                                controller?.setHslLumReds(preset.hslLumReds)
                                controller?.setHslLumOranges(preset.hslLumOranges)
                                controller?.setHslLumYellows(preset.hslLumYellows)
                                controller?.setHslLumGreens(preset.hslLumGreens)
                                controller?.setHslLumCyans(preset.hslLumCyans)
                                controller?.setHslLumBlues(preset.hslLumBlues)
                                controller?.setHslLumPurples(preset.hslLumPurples)
                                controller?.setHslLumMagentas(preset.hslLumMagentas)

                                // Split toning
                                controller?.setSplitShadowHue(preset.splitShadowHue)
                                controller?.setSplitShadowSaturation(
                                    preset.splitShadowSaturation
                                )
                                controller?.setSplitHighlightHue(preset.splitHighlightHue)
                                controller?.setSplitHighlightSaturation(
                                    preset.splitHighlightSaturation
                                )
                                controller?.setSplitBalance(preset.splitBalance)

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
    onRawBytesLoaded: (ByteArray, Int, Int) -> Unit,
    context: Context = LocalContext.current
): ManagedActivityResultLauncher<Array<String>, android.net.Uri?> {
    val scope = rememberCoroutineScope()
    return rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri ->
            uri?.let {
                scope.launch(Dispatchers.IO) {
                    try {
                        val byteArray =
                            context.contentResolver.openInputStream(it)?.use { inputStream ->
                                inputStream.readBytes()
                            } ?: ByteArray(0)

                        if (byteArray.isNotEmpty()) {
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

                            scope.launch(Dispatchers.Main) {
                                onRawBytesLoaded(byteArray, width, height)
                            }
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to load external RAW", e)
                    }
                }
            }
        }
    )
}

/**
 * Composable that creates a managed activity-result launcher for picking
 * a video file from the system file picker.
 *
 * @param onVideoSelected called with the selected video [Uri].
 */
@Composable
fun videoPickerLauncher(
    onVideoSelected: (android.net.Uri) -> Unit
): ManagedActivityResultLauncher<Array<String>, android.net.Uri?> {
    return rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
        onResult = { uri -> uri?.let(onVideoSelected) }
    )
}
