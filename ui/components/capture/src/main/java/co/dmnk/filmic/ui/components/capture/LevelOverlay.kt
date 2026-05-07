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

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.atan2

@Composable
fun LevelOverlay(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    var roll by remember { mutableStateOf(0f) }

    DisposableEffect(Unit) {
        val sensorManager = context.getSystemService(Context.SENSOR_SERVICE) as SensorManager
        val gravitySensor = sensorManager.getDefaultSensor(Sensor.TYPE_GRAVITY)

        val listener = object : SensorEventListener {
            override fun onSensorChanged(event: SensorEvent) {
                val x = event.values[0]
                val y = event.values[1]

                // Calculate roll in degrees. Use -x and -y so 0 degrees is upright.
                val newRoll = atan2(-x.toDouble(), -y.toDouble()) * 180 / Math.PI
                roll = newRoll.toFloat()
            }

            override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
        }

        sensorManager.registerListener(listener, gravitySensor, SensorManager.SENSOR_DELAY_UI)

        onDispose {
            sensorManager.unregisterListener(listener)
        }
    }

    val animatedRoll by animateFloatAsState(targetValue = roll, label = "rollAnimation")

    Canvas(modifier = modifier.fillMaxSize()) {
        val center = Offset(size.width / 2, size.height / 2)
        val lineLength = size.width * 0.35f
        val strokeWidth = 1.5.dp.toPx()

        // Define tolerance for being "level" (e.g. within 1.5 degrees of 0, 90, 180)
        val r = abs(animatedRoll)
        val isLevel = r < 1.5f || abs(r - 90f) < 1.5f || abs(r - 180f) < 1.5f

        val color = if (isLevel) Color.Green else Color.White.copy(alpha = 0.8f)

        // Draw static crosshair reference points
        drawLine(
            color = Color.White.copy(alpha = 0.4f),
            start = center.copy(x = center.x - lineLength / 2),
            end = center.copy(x = center.x + lineLength / 2),
            strokeWidth = strokeWidth
        )

        // Draw the rotating level line
        val rotationAngle = if (size.width < size.height) {
            animatedRoll
        } else {
            if (animatedRoll > 0) animatedRoll - 90 else animatedRoll + 90
        }

        with(drawContext.canvas) {
            save()
            translate(center.x, center.y)
            rotate(rotationAngle)

            // Draw center tick
            drawLine(
                color = color,
                start = Offset(-lineLength / 2, 0f),
                end = Offset(lineLength / 2, 0f),
                strokeWidth = strokeWidth * 2f
            )

            restore()
        }
    }
}
