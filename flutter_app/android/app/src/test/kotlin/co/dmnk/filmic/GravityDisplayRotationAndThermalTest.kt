package co.dmnk.filmic

import android.content.ContextWrapper
import android.hardware.SensorManager
import android.os.Build
import android.os.PowerManager
import io.flutter.plugin.common.EventChannel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

class GravityDisplayRotationAndThermalTest {
    private companion object {
        const val ROT_0 = 0
        const val ROT_90 = 90
        const val ROT_180 = 180
        const val ROT_270 = 270
        const val API_28 = Build.VERSION_CODES.P
        const val API_29 = Build.VERSION_CODES.Q
        const val GRAVITY_TOL = 1e-4f
    }

    private fun nullServiceContext(): ContextWrapper = object : ContextWrapper(null) {
        override fun getSystemService(name: String): Any? = null
    }

    private fun recordingSink(out: MutableList<Map<Any?, Any?>>): EventChannel.EventSink =
        object : EventChannel.EventSink {
            override fun success(event: Any?) {
                val raw = event as? Map<*, *> ?: error("Expected Map payload")
                out.add(HashMap(raw))
            }

            override fun error(errorCode: String?, errorMessage: String?, errorDetails: Any?) = Unit

            override fun endOfStream() = Unit
        }

    @Test
    fun gravityStreamEmitsDisplayRotationAndBypassesDeadbandOnRotationChange() {
        var displayRotation = ROT_0
        val handler = GravityStreamHandler(
            context = nullServiceContext(),
            displayRotationDegreesProvider = { displayRotation },
        )
        val emitted = ArrayList<Map<Any?, Any?>>()
        val sink = recordingSink(emitted)
        val g = SensorManager.GRAVITY_EARTH

        handler.dispatchRawValues(floatArrayOf(0f, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(1, emitted.size)
        assertEquals(ROT_0, emitted.last()[CameraKey.DISPLAY_ROTATION_DEGREES])

        // Stationary sample with unchanged display rotation is suppressed by deadband.
        handler.dispatchRawValues(floatArrayOf(0f, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(1, emitted.size)

        // Changing display rotation bypasses stationary gravity deadband and streams updated degrees.
        displayRotation = ROT_90
        handler.dispatchRawValues(floatArrayOf(0f, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(2, emitted.size)
        assertEquals(ROT_90, emitted.last()[CameraKey.DISPLAY_ROTATION_DEGREES])

        displayRotation = ROT_180
        handler.dispatchRawValues(floatArrayOf(0f, g, 0f), sink, GravitySource.GRAVITY)
        assertEquals(3, emitted.size)
        assertEquals(ROT_180, emitted.last()[CameraKey.DISPLAY_ROTATION_DEGREES])
    }

    @Test
    fun notifyDisplayRotationChangedEmitsImmediatelyWhileStationary() {
        var displayRotation = ROT_0
        val handler = GravityStreamHandler(
            context = nullServiceContext(),
            displayRotationDegreesProvider = { displayRotation },
        )
        val emitted = ArrayList<Map<Any?, Any?>>()
        val sink = recordingSink(emitted)
        handler.attachSinkForTesting(sink, GravitySource.GRAVITY)

        val g = SensorManager.GRAVITY_EARTH
        handler.dispatchRawValues(floatArrayOf(-g, 0f, 0f), sink, GravitySource.GRAVITY)
        assertEquals(1, emitted.size)
        assertEquals(ROT_0, emitted.last()[CameraKey.DISPLAY_ROTATION_DEGREES])

        // Stationary fold/rotate without any new accelerometer tick still emits immediately.
        displayRotation = ROT_270
        handler.notifyDisplayRotationChanged(ROT_270)
        assertEquals(2, emitted.size)
        assertEquals(ROT_270, emitted.last()[CameraKey.DISPLAY_ROTATION_DEGREES])
        assertEquals(1f, (emitted.last()[CameraKey.GRAVITY_X] as Number).toFloat(), GRAVITY_TOL)
        assertEquals(0f, (emitted.last()[CameraKey.GRAVITY_Y] as Number).toFloat(), GRAVITY_TOL)

        // Repeated notification for the same rotation does not spam duplicate events.
        handler.notifyDisplayRotationChanged(ROT_270)
        assertEquals(2, emitted.size)

        // Subsequent dispose clears sink so post-teardown notifications are no-ops.
        handler.dispose()
        handler.notifyDisplayRotationChanged(ROT_90)
        assertEquals(2, emitted.size)
    }

    @Test
    fun thermalMonitorSkipsPreApi29AndDeliversSevereCriticalPayloadsOnMainThread() {
        val registerCount = AtomicInteger(0)
        val closeCount = AtomicInteger(0)
        var callback: ((Int) -> Unit)? = null
        val fakeSource = object : ThermalStatusSource {
            override fun currentStatusOrNull(): Int = PowerManager.THERMAL_STATUS_NONE
            override fun register(onStatusChanged: (Int) -> Unit): AutoCloseable {
                registerCount.incrementAndGet()
                callback = onStatusChanged
                return AutoCloseable {
                    closeCount.incrementAndGet()
                    callback = null
                }
            }
        }

        // Pre-API 29 never attaches a listener.
        val legacyMonitor = FilmicThermalPressureMonitor(
            source = fakeSource,
            sdkInt = API_28,
            postOnUiThread = { it.run() },
            emitControlMethod = { _, _ -> error("Pre-API 29 must not emit thermal events") },
        )
        legacyMonitor.attach()
        assertEquals(0, registerCount.get())

        // API 29+ registers, maps SEVERE/CRITICAL, dispatches on main thread, and detaches cleanly.
        val throttled = AtomicBoolean(false)
        val mainTasks = ArrayDeque<Runnable>()
        val dispatched = ArrayList<Pair<String, Map<String, Any>>>()
        val monitor = FilmicThermalPressureMonitor(
            source = fakeSource,
            sdkInt = API_29,
            isThermalThrottled = throttled,
            postOnUiThread = { mainTasks.addLast(it) },
            emitControlMethod = { method, payload -> dispatched.add(method to payload) },
        )
        monitor.attach()
        assertEquals(1, registerCount.get())
        assertTrue(dispatched.isEmpty())

        callback?.invoke(PowerManager.THERMAL_STATUS_SEVERE)
        assertTrue(throttled.get())
        assertEquals(1, mainTasks.size)
        mainTasks.removeFirst().run()
        assertEquals(CameraMethod.ON_THERMAL_PRESSURE_CHANGED, dispatched.last().first)
        assertEquals(ThermalPressureWire.SERIOUS.wire, dispatched.last().second[CameraKey.THERMAL_STATE])
        assertEquals(
            ThermalPressureWire.SERIOUS.wire,
            dispatched.last().second[CameraKey.SYSTEM_PRESSURE_LEVEL],
        )

        callback?.invoke(PowerManager.THERMAL_STATUS_CRITICAL)
        assertTrue(throttled.get())
        mainTasks.removeFirst().run()
        assertEquals(ThermalPressureWire.CRITICAL.wire, dispatched.last().second[CameraKey.THERMAL_STATE])

        monitor.detach()
        assertEquals(1, closeCount.get())
        assertFalse(throttled.get())
    }
}
