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

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

enum class DialMode {
    NONE,
    FOCUS,
    ISO,
    EV,
    WB
}

@Composable
fun QuickDialStrip(
    modifier: Modifier = Modifier,
    iso: Int,
    onIsoChange: (Int) -> Unit,
    exposureCompensation: Int,
    onExposureCompensationChange: (Int) -> Unit,
    whiteBalance: Int,
    onWhiteBalanceChange: (Int) -> Unit,
    focus: Int = 50,
    onFocusChange: (Int) -> Unit = {},
    onMfToggled: (Boolean) -> Unit = {},
    onDialDrag: (String?, String?) -> Unit
) {
    var activeDial by remember { mutableStateOf(DialMode.NONE) }
    val isoValues = listOf(100, 200, 400, 800, 1600, 3200)

    Column(
        modifier = modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        // Expanded Dial
        AnimatedVisibility(
            visible = activeDial != DialMode.NONE,
            enter = fadeIn() + expandVertically(expandFrom = Alignment.Bottom),
            exit = fadeOut() + shrinkVertically(shrinkTowards = Alignment.Bottom)
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 8.dp)
                    .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(12.dp))
                    .padding(16.dp)
            ) {
                when (activeDial) {
                    DialMode.FOCUS -> {
                        ManualDial(
                            value = focus,
                            onValueChange = {
                                onFocusChange(it)
                                onDialDrag("FOCUS", it.toString())
                            },
                            range = 0..100,
                            label = "Focus"
                        )
                    }
                    DialMode.ISO -> {
                        ManualDial(
                            value = iso,
                            onValueChange = {
                                onIsoChange(it)
                                onDialDrag(
                                    "ISO",
                                    isoValues.getOrNull(it)?.toString() ?: it.toString()
                                )
                            },
                            range = 0 until isoValues.size,
                            label = "ISO"
                        )
                    }
                    DialMode.EV -> {
                        ManualDial(
                            value = exposureCompensation,
                            onValueChange = {
                                onExposureCompensationChange(it)
                                onDialDrag("EV", String.format("%.1f", it / 3f))
                            },
                            range = -9..9,
                            label = "EV"
                        )
                    }
                    DialMode.WB -> {
                        ManualDial(
                            value = whiteBalance,
                            onValueChange = {
                                onWhiteBalanceChange(it)
                                onDialDrag("WB", "${it}K")
                            },
                            range = 2000..10000,
                            label = "WB"
                        )
                    }
                    DialMode.NONE -> {}
                }
            }
        }

        Spacer(modifier = Modifier.height(8.dp))

        // Strip of buttons
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 32.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically
        ) {
            DialButton(
                label = "MF",
                isActive = activeDial == DialMode.FOCUS,
                onClick = {
                    val isMf = activeDial != DialMode.FOCUS
                    activeDial = if (isMf) DialMode.FOCUS else DialMode.NONE
                    onMfToggled(isMf)
                    onDialDrag(null, null)
                }
            )
            DialButton(
                label = "WB",
                isActive = activeDial == DialMode.WB,
                onClick = {
                    activeDial = if (activeDial == DialMode.WB) DialMode.NONE else DialMode.WB
                    onDialDrag(null, null)
                }
            )
            DialButton(
                label = "ISO",
                isActive = activeDial == DialMode.ISO,
                onClick = {
                    activeDial = if (activeDial == DialMode.ISO) DialMode.NONE else DialMode.ISO
                    onDialDrag(null, null)
                }
            )
            DialButton(
                label = "EV",
                isActive = activeDial == DialMode.EV,
                onClick = {
                    activeDial = if (activeDial == DialMode.EV) DialMode.NONE else DialMode.EV
                    onDialDrag(null, null)
                }
            )
        }
    }
}

@Composable
private fun DialButton(label: String, isActive: Boolean, onClick: () -> Unit) {
    TextButton(onClick = onClick) {
        Text(
            text = label,
            color = if (isActive) Color(0xFFE53935) else Color.White,
            fontSize = 14.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = if (isActive) FontWeight.Bold else FontWeight.Normal,
            letterSpacing = 1.sp
        )
    }
}
