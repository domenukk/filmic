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
import androidx.annotation.DrawableRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

private const val DISABLED_ICON_ALPHA = 0.38f
private val TechnicalGrey = Color(0xFF888888)
private val AnalogRed = Color(0xFFD32F2F)
private val AnalogDarkGrey = Color(0xFF222222)

@Composable
fun ToggleSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    onToggleWhenDisabled: () -> Unit = {},
    enabled: Boolean = true,
    trackColor: Color = Color.Black,
    thumbColor: Color = Color.White,
    disableColor: Color = Color.Gray,
    @DrawableRes leftIcon: Int? = null,
    @DrawableRes rightIcon: Int? = null,
    leftIconDescription: String = "leftIcon",
    rightIconDescription: String = "rightIcon",
    unselectedIconColor: Color = TechnicalGrey,
    selectedIconColor: Color = AnalogRed,
    switchWidth: Dp = 100.dp,
    switchHeight: Dp = 52.dp,
    thumbDiameter: Dp = 44.dp,
    iconSize: Dp = 20.dp
) {
    val view = LocalView.current

    // --- 1. Dimensions ---
    val dims = rememberSwitchDimensions(
        switchWidth = switchWidth,
        switchHeight = switchHeight,
        thumbDiameter = thumbDiameter,
        iconSize = iconSize
    )
    val thumbY = dims.switchHeightPx / 2
    val trackCornerRadius = CornerRadius(dims.switchHeightPx / 2, dims.switchHeightPx / 2)

    // --- 2. Drag and Animation State ---
    var dragOffset by remember { mutableFloatStateOf(0f) }
    val targetPosition = if (checked) 1f else 0f
    val disableAnimations = LocalDisableAnimations.current

    val animatedPosition by animateFloatAsState(
        targetValue = (targetPosition + (dragOffset / dims.dragRange)).coerceIn(0f, 1f),
        animationSpec = if (disableAnimations) {
            snap()
        } else {
            tween(
                durationMillis = if (dragOffset == 0f) 200 else 0
            )
        },
        label = "thumbPosition"
    )

    // --- 3. Color Animations ---
    val trackAnimatedColor by animateColorAsState(
        targetValue = trackColor,
        animationSpec = if (disableAnimations) snap() else tween(durationMillis = 200),
        label = "trackColor"
    )

    val thumbAnimatedColor by animateColorAsState(
        targetValue = if (!enabled) disableColor.copy(alpha = 0.5f) else thumbColor,
        animationSpec = if (disableAnimations) snap() else tween(durationMillis = 200),
        label = "thumbColor"
    )

    // --- 4. Icon Painters ---
    val offIconPainter = leftIcon?.let { painterResource(id = it) }
    val onIconPainter = rightIcon?.let { painterResource(id = it) }

    // --- 5. Gesture Handlers ---
    val draggableState = rememberDraggableState { delta ->
        val newOffset = dragOffset + delta
        val dragMin = if (checked) -dims.dragRange else 0f
        val dragMax = if (checked) 0f else dims.dragRange
        dragOffset = newOffset.coerceIn(dragMin, dragMax)
    }

    val gestureModifier = (
        if (enabled) {
            Modifier
                .pointerInput(checked) {
                    detectTapGestures(
                        onTap = {
                            onCheckedChange(!checked)
                            view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                            dragOffset = 0f
                        }
                    )
                }
                .draggable(
                    state = draggableState,
                    orientation = Orientation.Horizontal,
                    onDragStopped = {
                        val currentFraction = (targetPosition + (dragOffset / dims.dragRange))
                            .coerceIn(0f, 1f)
                        val newCheckedState = currentFraction > 0.5f
                        if (newCheckedState != checked) {
                            onCheckedChange(newCheckedState)
                            view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                        }
                        dragOffset = 0f
                    }
                )
        } else {
            Modifier.pointerInput(Unit) {
                detectTapGestures(onTap = { onToggleWhenDisabled() })
            }
        }
        )
        .testTag("TOGGLE_SWITCH")
        .semantics {
            this.contentDescription = if (checked) rightIconDescription else leftIconDescription
            onClick {
                if (enabled) {
                    onCheckedChange(!checked)
                    view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                    dragOffset = 0f
                } else {
                    onToggleWhenDisabled()
                }
                true
            }
        }

    // --- 6. Canvas Drawing ---
    Canvas(
        modifier = modifier
            .size(dims.switchWidthDp, dims.switchHeightDp)
            .then(gestureModifier)
    ) {
        val currentThumbX = dims.startX + dims.dragRange * animatedPosition

        // 1. Draw the Track
        drawSwitchTrack(
            color = trackAnimatedColor,
            cornerRadius = trackCornerRadius
        )

        // 2. Calculate Thumb Rect and Icon Padding
        val thumbRect = Rect(
            left = currentThumbX - dims.thumbRadiusPx,
            top = thumbY - dims.thumbRadiusPx,
            right = currentThumbX + dims.thumbRadiusPx,
            bottom = thumbY + dims.thumbRadiusPx
        )
        val iconPadding = (dims.switchHeightPx - dims.iconSizePx) / 2

        // 4. Draw the Thumb (under Icons)
        drawSwitchThumb(
            center = Offset(currentThumbX, thumbY),
            radius = dims.thumbRadiusPx,
            color = thumbAnimatedColor
        )

        // 3. Draw the Clipped Icons
        if (offIconPainter != null || onIconPainter != null) {
            drawClippedSwitchIcons(
                thumbRect = thumbRect,
                iconSizePx = dims.iconSizePx,
                iconPadding = iconPadding,
                leftIconPainter = offIconPainter,
                rightIconPainter = onIconPainter,
                offIconColor = if (enabled) {
                    unselectedIconColor
                } else {
                    disableColor.copy(
                        alpha = DISABLED_ICON_ALPHA
                    )
                },
                onIconColor = if (enabled) {
                    selectedIconColor
                } else {
                    disableColor.copy(
                        alpha = DISABLED_ICON_ALPHA
                    )
                }
            )
        }
    }
}

// --- Helper class and functions ---

/**
 * A holder for switch dimensions in both Dp and Px.
 */
private class SwitchDimensions(
    val switchWidthDp: Dp,
    val switchHeightDp: Dp,
    val switchWidthPx: Float,
    val switchHeightPx: Float,
    val thumbRadiusPx: Float,
    val iconSizePx: Float,
    val startX: Float,
    val dragRange: Float
)

/**
 * Calculates and remembers all necessary pixel dimensions for the switch.
 */
@Composable
private fun rememberSwitchDimensions(
    switchWidth: Dp,
    switchHeight: Dp,
    thumbDiameter: Dp,
    iconSize: Dp
): SwitchDimensions {
    val density = LocalDensity.current
    return remember(density, switchWidth, switchHeight, thumbDiameter, iconSize) {
        val switchWidthPx = with(density) { switchWidth.toPx() }
        val switchHeightPx = with(density) { switchHeight.toPx() }
        val thumbRadiusPx = with(density) { thumbDiameter.toPx() / 2 }
        val paddingPx = with(density) { (switchHeight - thumbDiameter).toPx() / 2 }
        val iconSizePx = with(density) { iconSize.toPx() }

        val startX = paddingPx + thumbRadiusPx
        val endX = switchWidthPx - paddingPx - thumbRadiusPx
        val dragRange = endX - startX

        SwitchDimensions(
            switchWidthDp = switchWidth,
            switchHeightDp = switchHeight,
            switchWidthPx = switchWidthPx,
            switchHeightPx = switchHeightPx,
            thumbRadiusPx = thumbRadiusPx,
            iconSizePx = iconSizePx,
            startX = startX,
            dragRange = dragRange
        )
    }
}

/**
 * Draws the switch track (the background) with inner shadow for depth.
 */
private fun DrawScope.drawSwitchTrack(color: Color, cornerRadius: CornerRadius) {
    // Base track
    drawRoundRect(
        color = AnalogDarkGrey,
        topLeft = Offset.Zero,
        size = size,
        cornerRadius = cornerRadius
    )

    // Inner shadow simulation
    drawRoundRect(
        color = Color.Black.copy(alpha = 0.4f),
        topLeft = Offset(2f, 2f),
        size = Size(size.width - 4f, size.height - 4f),
        cornerRadius = cornerRadius,
        style = androidx.compose.ui.graphics.drawscope.Stroke(width = 2f)
    )
}

/**
 * Draws the thumb (the metallic handle).
 */
private fun DrawScope.drawSwitchThumb(center: Offset, radius: Float, color: Color) {
    val gradient = Brush.linearGradient(
        colors = listOf(Color.White, Color.LightGray, Color.Gray),
        start = Offset(center.x - radius, center.y - radius),
        end = Offset(center.x + radius, center.y + radius)
    )

    // Shadow
    drawCircle(
        color = Color.Black.copy(alpha = 0.5f),
        radius = radius + 2f,
        center = Offset(center.x, center.y + 2f)
    )

    // Metallic base
    drawCircle(
        brush = gradient,
        radius = radius,
        center = center
    )

    // Highlight ring
    drawCircle(
        color = Color.White.copy(alpha = 0.3f),
        radius = radius,
        center = center,
        style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1f)
    )
}

/**
 * Draws the 'Off' and 'On' icons, clipping them based on the thumb's position.
 */
private fun DrawScope.drawClippedSwitchIcons(
    thumbRect: Rect,
    iconSizePx: Float,
    iconPadding: Float,
    leftIconPainter: Painter?,
    rightIconPainter: Painter?,
    offIconColor: Color,
    onIconColor: Color
) {
    val iconY = iconPadding
    val iconDrawSize = Size(iconSizePx, iconSizePx)

    // --- Draw the OFF Icon (Left Side) ---
    if (leftIconPainter != null) {
        val offIconX = iconPadding
        val offIconRect = Rect(offIconX, iconY, offIconX + iconSizePx, iconY + iconSizePx)

        // Draw the base (unselected) icon first
        translate(left = offIconX, top = iconY) {
            with(leftIconPainter) {
                draw(size = iconDrawSize, colorFilter = ColorFilter.tint(offIconColor))
            }
        }

        // Then, clip to the thumb's area and draw the selected part on top
        clipRect(
            left = thumbRect.left.coerceIn(offIconRect.left, offIconRect.right),
            top = offIconRect.top,
            right = thumbRect.right.coerceIn(offIconRect.left, offIconRect.right),
            bottom = offIconRect.bottom
        ) {
            translate(left = offIconX, top = iconY) {
                with(leftIconPainter) {
                    draw(size = iconDrawSize, colorFilter = ColorFilter.tint(onIconColor))
                }
            }
        }
    }
    // --- Draw the ON Icon (Right Side) ---
    if (rightIconPainter != null) {
        val onIconX = size.width - iconPadding - iconSizePx
        val onIconRect = Rect(onIconX, iconY, onIconX + iconSizePx, iconY + iconSizePx)

        // Draw the base (unselected) icon first
        translate(left = onIconX, top = iconY) {
            with(rightIconPainter) {
                draw(size = iconDrawSize, colorFilter = ColorFilter.tint(offIconColor))
            }
        }

        // Then, clip to the thumb's area and draw the selected part on top
        clipRect(
            left = thumbRect.left.coerceIn(onIconRect.left, onIconRect.right),
            top = onIconRect.top,
            right = thumbRect.right.coerceIn(onIconRect.left, onIconRect.right),
            bottom = onIconRect.bottom
        ) {
            translate(left = onIconX, top = iconY) {
                with(rightIconPainter) {
                    draw(size = iconDrawSize, colorFilter = ColorFilter.tint(onIconColor))
                }
            }
        }
    }
}
