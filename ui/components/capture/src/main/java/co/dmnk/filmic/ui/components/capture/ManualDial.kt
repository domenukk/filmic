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

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

@Composable
fun ManualDial(
    modifier: Modifier = Modifier,
    range: IntRange = 0..100,
    value: Int,
    onValueChange: (Int) -> Unit,
    label: String,
    onDraggingChanged: (Boolean) -> Unit = {},
    indicatorColor: Color = MaterialTheme.colorScheme.primary,
    trackColor: Color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
    tickColorMajor: Color = MaterialTheme.colorScheme.onSurface,
    tickColorMinor: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    pixelsPerUnit: Float = 20f
) {
    val view = LocalView.current
    var floatValue by remember { mutableStateOf(value.toFloat()) }
    var isDragging by remember { mutableStateOf(false) }
    val updatedOnValueChange by androidx.compose.runtime.rememberUpdatedState(onValueChange)

    LaunchedEffect(value) {
        if (floatValue.roundToInt() != value) {
            floatValue = value.toFloat()
        }
    }

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(60.dp)
            .semantics {
                setProgress {
                    updatedOnValueChange(it.toInt())
                    true
                }
                progressBarRangeInfo = ProgressBarRangeInfo(
                    current = value.toFloat(),
                    range = range.first.toFloat()..range.last.toFloat()
                )
            }
            .pointerInput(Unit) {
                var lastThumpTime = 0L
                detectHorizontalDragGestures(
                    onDragStart = {
                        isDragging = true
                        onDraggingChanged(true)
                    },
                    onHorizontalDrag = { change, dragAmount ->
                        change.consume()
                        val previousFloatValue = floatValue
                        val attemptedFloatValue = previousFloatValue - dragAmount / pixelsPerUnit
                        floatValue = attemptedFloatValue.coerceIn(
                            range.first.toFloat(),
                            range.last.toFloat()
                        )
                        val newIntValue = floatValue.roundToInt()

                        if (newIntValue != value) {
                            updatedOnValueChange(newIntValue)

                            // Vary haptic intensity based on dial rotation delta
                            val haptic = if (kotlin.math.abs(dragAmount) > 15f) {
                                HapticFeedbackConstants.KEYBOARD_TAP
                            } else {
                                HapticFeedbackConstants.CLOCK_TICK
                            }
                            view.performHapticFeedback(haptic)
                        } else if (
                            (
                                attemptedFloatValue < range.first &&
                                    previousFloatValue == range.first.toFloat()
                                ) ||
                            (
                                attemptedFloatValue > range.last &&
                                    previousFloatValue == range.last.toFloat()
                                )
                        ) {
                            // Implement "End-of-Range" haptic thumps at limits
                            val now = System.currentTimeMillis()
                            if (kotlin.math.abs(dragAmount) > 2f && now - lastThumpTime > 200) {
                                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                lastThumpTime = now
                            }
                        }
                    },
                    onDragEnd = {
                        isDragging = false
                        onDraggingChanged(false)
                        // Snap to nearest integer value
                        floatValue = value.toFloat()
                    },
                    onDragCancel = {
                        isDragging = false
                        onDraggingChanged(false)
                        floatValue = value.toFloat()
                    }
                )
            }
    ) {
        val width = size.width
        val height = size.height
        val center = width / 2

        // Draw background line
        drawLine(
            color = trackColor,
            start = Offset(0f, height / 2),
            end = Offset(width, height / 2),
            strokeWidth = 1f
        )

        // Draw center indicator
        drawLine(
            color = indicatorColor,
            start = Offset(center, 0f),
            end = Offset(center, height),
            strokeWidth = 3f
        )

        // Draw ticks
        val step = pixelsPerUnit // Pixels per unit
        val visibleRange = (width / 2 / step).toInt() + 1

        for (i in -visibleRange..visibleRange) {
            val tickValue = value + i
            if (tickValue in range) {
                val x = center + (tickValue - floatValue) * step
                val isMajor = tickValue % 5 == 0
                val tickHeight = if (isMajor) height * 0.6f else height * 0.3f
                val startY = (height - tickHeight) / 2
                val endY = startY + tickHeight

                drawLine(
                    color = if (isMajor) tickColorMajor else tickColorMinor,
                    start = Offset(x, startY),
                    end = Offset(x, endY),
                    strokeWidth = if (isMajor) 2f else 1f
                )
            }
        }
    }
}
