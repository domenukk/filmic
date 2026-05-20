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
package co.dmnk.filmic.ui.components.capture

import android.view.HapticFeedbackConstants
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.absoluteValue
import kotlin.math.roundToInt

private val AnalogRed = Color(0xFFE53935)
private val ManualAmber = Color(0xFFFFB300)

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
    val view = LocalView.current
    var persistentDial by remember { mutableStateOf(DialMode.NONE) }
    var dragDial by remember { mutableStateOf(DialMode.NONE) }

    val visibleDial = if (dragDial != DialMode.NONE) dragDial else persistentDial

    val isoValues = listOf("Auto", "100", "200", "400", "800", "1600", "3200")
    var dragFloatValue by remember { mutableStateOf(0f) }

    Column(
        modifier = modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        // Expanded Dial
        AnimatedVisibility(
            visible = visibleDial != DialMode.NONE,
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
                when (visibleDial) {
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
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceEvenly,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            isoValues.forEachIndexed { index, label ->
                                val isSelected = index == iso
                                Box(
                                    modifier = Modifier
                                        .background(
                                            if (isSelected) ManualAmber else Color.Transparent,
                                            RoundedCornerShape(4.dp)
                                        )
                                        .clickable {
                                            onIsoChange(index)
                                            onDialDrag("ISO", label)
                                        }
                                        .padding(horizontal = 12.dp, vertical = 6.dp)
                                ) {
                                    Text(
                                        text = label,
                                        color = if (isSelected) Color.Black else Color.White,
                                        fontSize = 14.sp,
                                        fontFamily = FontFamily.Monospace,
                                        fontWeight = if (isSelected) {
                                            FontWeight.Bold
                                        } else {
                                            FontWeight.Normal
                                        }
                                    )
                                }
                            }
                        }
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
            // MF: red when active, swipe up/down resets to AF
            DialButton(
                label = "MF",
                isDialOpen = visibleDial == DialMode.FOCUS,
                hasManualValue = persistentDial == DialMode.FOCUS,
                onClick = {
                    val isMf = persistentDial != DialMode.FOCUS
                    persistentDial = if (isMf) DialMode.FOCUS else DialMode.NONE
                    onMfToggled(isMf)
                    onDialDrag(null, null)
                },
                onSwipeUp = {
                    persistentDial = DialMode.NONE
                    onMfToggled(false)
                    onDialDrag(null, null)
                },
                onSwipeDown = {
                    persistentDial = DialMode.NONE
                    onMfToggled(false)
                    onDialDrag(null, null)
                },
                onHorizontalDrag = { deltaX ->
                    val sensitivity = 2f
                    dragFloatValue = (dragFloatValue - deltaX / sensitivity).coerceIn(0f, 100f)
                    val newFocus = dragFloatValue.roundToInt()
                    if (newFocus != focus) {
                        onFocusChange(newFocus)
                        view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    }
                },
                onDragStart = {
                    dragDial = DialMode.FOCUS
                    dragFloatValue = focus.toFloat()
                },
                onDragEnd = { dragDial = DialMode.NONE }
            )
            DialButton(
                label = "WB",
                isDialOpen = visibleDial == DialMode.WB,
                hasManualValue = false, // WB is always "manual"
                onClick = {
                    persistentDial = if (persistentDial == DialMode.WB) {
                        DialMode.NONE
                    } else {
                        DialMode.WB
                    }
                    onDialDrag(null, null)
                },
                onHorizontalDrag = { deltaX ->
                    val sensitivity = 0.1f
                    dragFloatValue = (dragFloatValue - deltaX / sensitivity).coerceIn(2000f, 10000f)
                    val newWb = (dragFloatValue / 100f).roundToInt() * 100
                    if (newWb != whiteBalance) {
                        onWhiteBalanceChange(newWb)
                        view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    }
                },
                onDragStart = {
                    dragDial = DialMode.WB
                    dragFloatValue = whiteBalance.toFloat()
                },
                onDragEnd = { dragDial = DialMode.NONE }
            )
            // ISO: stays amber when manual, swipe up/down resets to Auto
            DialButton(
                label = if (iso == 0) "ISO" else "ISO:${isoValues[iso]}",
                isDialOpen = visibleDial == DialMode.ISO,
                hasManualValue = iso != 0,
                onClick = {
                    persistentDial = if (persistentDial == DialMode.ISO) {
                        DialMode.NONE
                    } else {
                        DialMode.ISO
                    }
                    onDialDrag(null, null)
                },
                onSwipeUp = {
                    onIsoChange(0)
                    persistentDial = DialMode.NONE
                    onDialDrag(null, null)
                },
                onSwipeDown = {
                    onIsoChange(0)
                    persistentDial = DialMode.NONE
                    onDialDrag(null, null)
                },
                onHorizontalDrag = { deltaX ->
                    val sensitivity = 50f
                    dragFloatValue = (dragFloatValue - deltaX / sensitivity)
                        .coerceIn(0f, (isoValues.size - 1).toFloat())
                    val newIso = dragFloatValue.roundToInt()
                    if (newIso != iso) {
                        onIsoChange(newIso)
                        view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    }
                },
                onDragStart = {
                    dragDial = DialMode.ISO
                    dragFloatValue = iso.toFloat()
                },
                onDragEnd = { dragDial = DialMode.NONE }
            )
            // EV: stays amber when non-zero, swipe up/down resets to 0
            DialButton(
                label = if (exposureCompensation == 0) {
                    "EV"
                } else {
                    "EV:${String.format("%.1f", exposureCompensation / 3f)}"
                },
                isDialOpen = visibleDial == DialMode.EV,
                hasManualValue = exposureCompensation != 0,
                onClick = {
                    persistentDial = if (persistentDial == DialMode.EV) {
                        DialMode.NONE
                    } else {
                        DialMode.EV
                    }
                    onDialDrag(null, null)
                },
                onSwipeUp = {
                    onExposureCompensationChange(0)
                    persistentDial = DialMode.NONE
                    onDialDrag(null, null)
                },
                onSwipeDown = {
                    onExposureCompensationChange(0)
                    persistentDial = DialMode.NONE
                    onDialDrag(null, null)
                },
                onHorizontalDrag = { deltaX ->
                    val sensitivity = 10f
                    dragFloatValue = (dragFloatValue - deltaX / sensitivity).coerceIn(-9f, 9f)
                    val newEv = dragFloatValue.roundToInt()
                    if (newEv != exposureCompensation) {
                        onExposureCompensationChange(newEv)
                        view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    }
                },
                onDragStart = {
                    dragDial = DialMode.EV
                    dragFloatValue = exposureCompensation.toFloat()
                },
                onDragEnd = { dragDial = DialMode.NONE }
            )
        }
    }
}

@Composable
private fun DialButton(
    label: String,
    isDialOpen: Boolean,
    hasManualValue: Boolean,
    onClick: () -> Unit,
    onSwipeUp: (() -> Unit)? = null,
    onSwipeDown: (() -> Unit)? = null,
    onHorizontalDrag: ((Float) -> Unit)? = null,
    onDragStart: (() -> Unit)? = null,
    onDragEnd: (() -> Unit)? = null
) {
    val color = when {
        isDialOpen -> AnalogRed // Dial is open: bright red
        hasManualValue -> ManualAmber // Manual value set, dial closed: amber
        else -> Color.White // Auto/default: white
    }
    val currentOnClick by rememberUpdatedState(onClick)
    val currentOnSwipeUp by rememberUpdatedState(onSwipeUp)
    val currentOnSwipeDown by rememberUpdatedState(onSwipeDown)
    val currentOnHorizontalDrag by rememberUpdatedState(onHorizontalDrag)
    val currentOnDragStart by rememberUpdatedState(onDragStart)
    val currentOnDragEnd by rememberUpdatedState(onDragEnd)

    var showAutoIndicator by remember { mutableStateOf(false) }

    val view = LocalView.current
    Box(
        modifier = Modifier
            .dialGestures(
                onClick = currentOnClick,
                onSwipeUp = currentOnSwipeUp,
                onSwipeDown = currentOnSwipeDown,
                onHorizontalDrag = currentOnHorizontalDrag,
                onDragStart = currentOnDragStart,
                onDragEnd = currentOnDragEnd,
                onShowAutoIndicatorChange = { showAutoIndicator = it },
                view = view
            )
            .padding(horizontal = 8.dp, vertical = 4.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = label,
            color = color,
            fontSize = 14.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = if (isDialOpen || hasManualValue) FontWeight.Bold else FontWeight.Normal,
            letterSpacing = 1.sp
        )

        if (showAutoIndicator) {
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .background(Color.Black.copy(alpha = 0.8f), RoundedCornerShape(4.dp)),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = "A",
                    color = AnalogRed,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold
                )
            }
        }
    }
}

internal fun Modifier.dialGestures(
    onClick: () -> Unit,
    onSwipeUp: (() -> Unit)?,
    onSwipeDown: (() -> Unit)?,
    onHorizontalDrag: ((Float) -> Unit)?,
    onDragStart: (() -> Unit)?,
    onDragEnd: (() -> Unit)?,
    onShowAutoIndicatorChange: (Boolean) -> Unit,
    view: android.view.View? = null
): Modifier = this.pointerInput(Unit) {
    awaitEachGesture {
        this.detectDialGestures(
            onClick,
            onSwipeUp,
            onSwipeDown,
            onHorizontalDrag,
            onDragStart,
            onDragEnd,
            onShowAutoIndicatorChange,
            view
        )
    }
}

private suspend fun AwaitPointerEventScope.detectDialGestures(
    onClick: () -> Unit,
    onSwipeUp: (() -> Unit)?,
    onSwipeDown: (() -> Unit)?,
    onHorizontalDrag: ((Float) -> Unit)?,
    onDragStart: (() -> Unit)?,
    onDragEnd: (() -> Unit)?,
    onShowAutoIndicatorChange: (Boolean) -> Unit,
    view: android.view.View?
) {
    val down = awaitFirstDown()
    var totalOffset = androidx.compose.ui.geometry.Offset.Zero
    var isDrag = false
    var isHorizontalDrag = false
    var dragStartedCalled = false
    do {
        val event = awaitPointerEvent()
        event.changes.forEach { change ->
            if (change.id == down.id) {
                val positionChange = change.positionChange()
                totalOffset += positionChange

                if (!isDrag && positionChange.getDistance() > 10f) {
                    isDrag = true
                    isHorizontalDrag = totalOffset.x.absoluteValue > totalOffset.y.absoluteValue
                }

                if (isDrag) {
                    if (!dragStartedCalled) {
                        onDragStart?.invoke()
                        dragStartedCalled = true
                    }

                    if (isHorizontalDrag) {
                        onHorizontalDrag?.invoke(positionChange.x)
                    }
                }
                change.consume()
            }
        }

        // Show indicator if swiping up/down past a threshold
        if (isDrag && !isHorizontalDrag) {
            if (totalOffset.y < -30f || totalOffset.y > 30f) {
                onShowAutoIndicatorChange(true)
            }
        }
    } while (event.changes.any { it.pressed })

    onShowAutoIndicatorChange(false)
    if (dragStartedCalled) {
        onDragEnd?.invoke()
    }

    if (!isDrag) {
        onClick()
        view?.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    } else if (!isHorizontalDrag) {
        // Determine direction and trigger action for vertical swipe
        if (totalOffset.y < -50f) { // Swipe up
            if (onSwipeUp != null) {
                onSwipeUp.invoke()
                view?.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            }
        } else if (totalOffset.y > 50f) { // Swipe down
            if (onSwipeDown != null) {
                onSwipeDown.invoke()
                view?.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            }
        }
    }
}
