package com.example.filmic_flutter_ui

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import io.flutter.plugin.common.EventChannel

/**
 * Streams the gravity vector on [CameraChannelContract.ORIENTATION_CHANNEL].
 *
 * Uses the fused `TYPE_GRAVITY` sensor, or the raw accelerometer (tagged
 * [GravitySource.ACCELEROMETER]) when the device has no gravity sensor.
 * Values are converted to the channel convention: units of g, pointing toward
 * the ground (Android reports the opposite sign in m/s²). No filtering here:
 * orientation hysteresis lives in Rust.
 */
class GravityStreamHandler(context: Context) : EventChannel.StreamHandler, SensorEventListener {
    private val sensorManager = context.getSystemService(Context.SENSOR_SERVICE) as? SensorManager
    private var sink: EventChannel.EventSink? = null
    private var source: GravitySource? = null

    override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
        val manager = sensorManager
        if (manager == null) {
            events.error(CameraErrorCode.GRAVITY_SENSOR_UNAVAILABLE, "SensorManager service unavailable", null)
            return
        }
        val gravity = manager.getDefaultSensor(Sensor.TYPE_GRAVITY)
        val (sensor, sensorSource) = if (gravity != null) {
            gravity to GravitySource.GRAVITY
        } else {
            manager.getDefaultSensor(Sensor.TYPE_ACCELEROMETER) to GravitySource.ACCELEROMETER
        }
        if (sensor == null) {
            events.error(
                CameraErrorCode.GRAVITY_SENSOR_UNAVAILABLE,
                "Device has neither TYPE_GRAVITY nor TYPE_ACCELEROMETER",
                null,
            )
            return
        }
        sink = events
        source = sensorSource
        if (!manager.registerListener(this, sensor, SensorManager.SENSOR_DELAY_UI)) {
            sink = null
            events.error(CameraErrorCode.GRAVITY_SENSOR_UNAVAILABLE, "registerListener failed for ${sensor.name}", null)
        }
    }

    override fun onCancel(arguments: Any?) {
        sensorManager?.unregisterListener(this)
        sink = null
        source = null
    }

    override fun onSensorChanged(event: SensorEvent) {
        val events = sink ?: return
        val sensorSource = source ?: return
        events.success(
            mapOf(
                CameraKey.GRAVITY_X to -event.values[AXIS_X] / SensorManager.GRAVITY_EARTH,
                CameraKey.GRAVITY_Y to -event.values[AXIS_Y] / SensorManager.GRAVITY_EARTH,
                CameraKey.GRAVITY_Z to -event.values[AXIS_Z] / SensorManager.GRAVITY_EARTH,
                CameraKey.GRAVITY_SOURCE to sensorSource.wire,
            ),
        )
    }

    override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit

    private companion object {
        const val AXIS_X = 0
        const val AXIS_Y = 1
        const val AXIS_Z = 2
    }
}
