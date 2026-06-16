/*
 * Copyright (C) 2025 The Android Open Source Project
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
package co.dmnk.filmic.ui.components.capture

import android.app.Activity
import android.util.Log
import android.view.Window
import android.view.WindowManager
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import co.dmnk.filmic.ui.uistate.capture.ScreenFlashUiState
import kotlinx.coroutines.yield

private const val TAG = "ScreenFlashComponents"

@Composable
fun ScreenFlashScreen(
    screenFlashUiState: ScreenFlashUiState,
    onInitialBrightnessCalculated: (Float) -> Unit
) {
    ScreenFlashOverlay(screenFlashUiState)

    if (screenFlashUiState.enabled) {
        BrightnessMaximization(onInitialBrightnessCalculated = onInitialBrightnessCalculated)
    } else {
        screenFlashUiState.screenBrightnessToRestore?.let {
            BrightnessRestoration(brightness = it)
        }
    }
}

@Composable
private fun ScreenFlashOverlay(
    screenFlashUiState: ScreenFlashUiState,
    modifier: Modifier = Modifier
) {
    val disableAnimations = LocalDisableAnimations.current
    val targetAlpha = if (screenFlashUiState.enabled) 1f else 0f
    val alpha by animateFloatAsState(
        targetValue = targetAlpha,
        label = "screenFlashAlphaAnimation",
        animationSpec = if (disableAnimations) snap() else tween(),
        finishedListener = if (disableAnimations) {
            null
        } else {
            { _ -> screenFlashUiState.onChangeComplete() }
        }
    )

    if (disableAnimations) {
        LaunchedEffect(targetAlpha) {
            yield()
            screenFlashUiState.onChangeComplete()
        }
    }
    Box(
        modifier = modifier
            .run {
                if (screenFlashUiState.enabled) {
                    this.testTag(SCREEN_FLASH_OVERLAY)
                } else {
                    this
                }
            }
            .fillMaxSize()
            .background(color = Color.White.copy(alpha = alpha))
    )
}

@Composable
private fun BrightnessMaximization(onInitialBrightnessCalculated: (Float) -> Unit) {
    val activity = androidx.activity.compose.LocalActivity.current ?: run {
        Log.e(TAG, "ScreenBrightness: could not find Activity context")
        return
    }

    val initialScreenBrightness = remember {
        getScreenBrightness(activity.window)
    }
    LaunchedEffect(initialScreenBrightness) {
        onInitialBrightnessCalculated(initialScreenBrightness)
    }

    LaunchedEffect(Unit) {
        setBrightness(activity, WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL)
    }
}

@Composable
private fun BrightnessRestoration(brightness: Float) {
    val activity = androidx.activity.compose.LocalActivity.current ?: run {
        Log.e(TAG, "ScreenBrightness: could not find Activity context")
        return
    }

    LaunchedEffect(brightness) {
        setBrightness(activity, brightness)
    }
}

private fun getScreenBrightness(window: Window): Float = window.attributes.screenBrightness

private fun setBrightness(activity: Activity, value: Float) {
    Log.d(TAG, "setBrightness: value = $value")
    val layoutParams: WindowManager.LayoutParams = activity.window.attributes
    layoutParams.screenBrightness = value
    activity.window.attributes = layoutParams
}
