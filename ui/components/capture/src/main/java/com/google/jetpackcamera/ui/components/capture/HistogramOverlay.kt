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
package com.google.jetpackcamera.ui.components.capture

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

@Composable
fun HistogramOverlay(histogramData: FloatArray?, modifier: Modifier = Modifier) {
    if (histogramData == null) return

    Box(
        modifier = modifier
            .width(100.dp)
            .height(60.dp)
            .background(Color.Black.copy(alpha = 0.4f), RoundedCornerShape(4.dp))
            .padding(4.dp)
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val width = size.width
            val height = size.height
            val binWidth = width / 256f

            for (i in 0..255) {
                val value = histogramData[i]
                if (value > 0) {
                    val barHeight = value * height
                    drawLine(
                        color = Color.White.copy(alpha = 0.8f),
                        start = Offset(i * binWidth, height),
                        end = Offset(i * binWidth, height - barHeight),
                        strokeWidth = binWidth * 1.5f
                    )
                }
            }
        }
    }
}
