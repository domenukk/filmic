package co.dmnk.filmic

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Handler
import android.os.Looper
import android.util.Log
import io.flutter.plugin.common.EventChannel

/**
 * Streams the gravity vector and live OS display rotation (`displayRotationDegrees`,
 * `0`/`90`/`180`/`270` CCW matching `Surface.ROTATION_* * 90`) on
 * [CameraChannelContract.ORIENTATION_CHANNEL].
 *
 * Uses the fused `TYPE_GRAVITY` sensor, or the raw accelerometer (tagged
 * [GravitySource.ACCELEROMETER]) when the device has no gravity sensor.
 * Values are converted to the channel convention: units of g, pointing toward
 * the ground (Android reports the opposite sign in m/s²). A minimal `0.002 g`
 * (`~0.11°`) per-axis deadband suppresses stationary sensor jitter from waking
 * the EventChannel while preserving cumulative tilt and immediate display
 * rotation updates; orientation hysteresis remains authoritative in Rust.
 */
class GravityStreamHandler(
    context: Context,
    private val displayRotationDegreesProvider: () -> Int = { 0 },
) : EventChannel.StreamHandler, SensorEventListener {
    private val sensorManager = context.getSystemService(Context.SENSOR_SERVICE) as? SensorManager
    private val payloadLock = Any()
    private var sink: EventChannel.EventSink? = null
    private var source: GravitySource? = null
    private var activeSensor: Sensor? = null
    private var registered: Boolean = false
    private var hasLastSample: Boolean = false
    private var lastGx: Float = 0f
    private var lastGy: Float = -1f
    private var lastGz: Float = 0f
    private var lastDisplayRotationDegrees: Int =
        VideoFrameGeometry.snapToQuarterTurn(displayRotationDegreesProvider())

    /** Latest hysteresis-stabilized CW device orientation (`0`, `90`, `180`, `270`). */
    @Volatile
    var latestDeviceOrientationDegrees: Int = 0
        private set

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
        if (registered) {
            manager.unregisterListener(this)
            registered = false
        }
        synchronized(payloadLock) {
            sink = events
            source = sensorSource
            activeSensor = sensor
            hasLastSample = false
            lastDisplayRotationDegrees = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegreesProvider())
        }
        if (!manager.registerListener(this, sensor, SensorManager.SENSOR_DELAY_UI)) {
            synchronized(payloadLock) {
                sink = null
                source = null
                activeSensor = null
            }
            events.error(CameraErrorCode.GRAVITY_SENSOR_UNAVAILABLE, "registerListener failed for ${sensor.name}", null)
            return
        }
        registered = true
    }

    override fun onCancel(arguments: Any?) {
        dispose()
    }

    fun pause() {
        if (registered) {
            sensorManager?.unregisterListener(this)
            registered = false
        }
        synchronized(payloadLock) {
            hasLastSample = false
        }
    }

    fun resume() {
        val manager = sensorManager ?: return
        val sensor = activeSensor ?: return
        if (sink != null && !registered) {
            synchronized(payloadLock) {
                hasLastSample = false
                lastDisplayRotationDegrees = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegreesProvider())
            }
            registered = manager.registerListener(this, sensor, SensorManager.SENSOR_DELAY_UI)
        }
    }

    fun dispose() {
        pause()
        synchronized(payloadLock) {
            sink = null
            source = null
            activeSensor = null
            lastDisplayRotationDegrees = 0
        }
        latestDeviceOrientationDegrees = 0
    }

    internal fun attachSinkForTesting(
        events: EventChannel.EventSink,
        sensorSource: GravitySource = GravitySource.GRAVITY,
    ) {
        synchronized(payloadLock) {
            sink = events
            source = sensorSource
        }
    }

    /**
     * Immediately emits an updated orientation event when the OS display
     * rotation changes (`Surface.ROTATION_* * 90`), even while stationary.
     */
    fun notifyDisplayRotationChanged(displayRotationDegrees: Int) {
        val snapped = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegrees)
        val emitPair: Pair<EventChannel.EventSink, HashMap<String, Any>> = synchronized(payloadLock) {
            val events = sink
            if (events == null) {
                lastDisplayRotationDegrees = snapped
                return
            }
            if (hasLastSample && snapped == lastDisplayRotationDegrees) {
                return
            }
            lastDisplayRotationDegrees = snapped
            val sensorSource = source ?: GravitySource.GRAVITY
            val gx = if (hasLastSample) lastGx else 0f
            val gy = if (hasLastSample) lastGy else -1f
            val gz = if (hasLastSample) lastGz else 0f
            events to buildPayload(gx, gy, gz, sensorSource, snapped)
        }
        deliverOnMainThread(emitPair.first, emitPair.second)
    }

    override fun onSensorChanged(event: SensorEvent) {
        val (events, sensorSource) = synchronized(payloadLock) {
            (sink ?: return) to (source ?: return)
        }
        dispatchRawValues(event.values, events, sensorSource)
    }

    internal fun dispatchRawValues(
        values: FloatArray,
        events: EventChannel.EventSink,
        sensorSource: GravitySource,
    ) {
        if (values.size <= AXIS_Z) {
            return
        }
        val gx = -values[AXIS_X] / SensorManager.GRAVITY_EARTH
        val gy = -values[AXIS_Y] / SensorManager.GRAVITY_EARTH
        val gz = -values[AXIS_Z] / SensorManager.GRAVITY_EARTH
        if (!gx.isFinite() || !gy.isFinite() || !gz.isFinite()) {
            return
        }
        latestDeviceOrientationDegrees = resolveGravityDeviceOrientationDegrees(
            gx = gx,
            gy = gy,
            gz = gz,
            previousDegrees = latestDeviceOrientationDegrees,
        )
        val displayRotationDegrees = VideoFrameGeometry.snapToQuarterTurn(displayRotationDegreesProvider())
        val snapshot: HashMap<String, Any> = synchronized(payloadLock) {
            if (hasLastSample &&
                displayRotationDegrees == lastDisplayRotationDegrees &&
                kotlin.math.abs(gx - lastGx) < MIN_GRAVITY_DELTA_G &&
                kotlin.math.abs(gy - lastGy) < MIN_GRAVITY_DELTA_G &&
                kotlin.math.abs(gz - lastGz) < MIN_GRAVITY_DELTA_G
            ) {
                return
            }
            hasLastSample = true
            lastGx = gx
            lastGy = gy
            lastGz = gz
            lastDisplayRotationDegrees = displayRotationDegrees
            buildPayload(gx, gy, gz, sensorSource, displayRotationDegrees)
        }
        events.success(snapshot)
    }

    override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit

    private fun buildPayload(
        gx: Float,
        gy: Float,
        gz: Float,
        sensorSource: GravitySource,
        displayRotationDegrees: Int,
    ): HashMap<String, Any> = HashMap<String, Any>(PAYLOAD_CAPACITY).apply {
        put(CameraKey.GRAVITY_X, gx)
        put(CameraKey.GRAVITY_Y, gy)
        put(CameraKey.GRAVITY_Z, gz)
        put(CameraKey.GRAVITY_SOURCE, sensorSource.wire)
        put(CameraKey.DISPLAY_ROTATION_DEGREES, displayRotationDegrees)
    }

    private val mainLooper: Looper? by lazy(LazyThreadSafetyMode.PUBLICATION) {
        runCatching { Looper.getMainLooper() }
            .onFailure { err -> Log.d(TAG, "Main looper lookup unavailable: ${err.message}", err) }
            .getOrNull()
    }

    private val mainHandler: Handler? by lazy(LazyThreadSafetyMode.PUBLICATION) {
        mainLooper?.let(::Handler)
    }

    private fun deliverOnMainThread(events: EventChannel.EventSink, payload: HashMap<String, Any>) {
        val looper = mainLooper
        val handler = mainHandler
        if (looper == null || handler == null || Looper.myLooper() === looper) {
            events.success(payload)
        } else {
            handler.post {
                val stillAttached = synchronized(payloadLock) { sink === events }
                if (stillAttached) {
                    events.success(payload)
                }
            }
        }
    }

    internal companion object {
        private const val TAG = "GravityStreamHandler"
        const val AXIS_X = 0
        const val AXIS_Y = 1
        const val AXIS_Z = 2
        const val PAYLOAD_CAPACITY = 5

        /** ~0.11° tilt deadband avoiding stationary EventChannel IPC churn while keeping Rust hysteresis authoritative. */
        const val MIN_GRAVITY_DELTA_G = 0.002f

        private const val FULL_CIRCLE_DEGREES = 360.0
        private const val ORIENTATION_BOUNDARY_DEG = 45.0
        private const val ORIENTATION_HYSTERESIS_DEG = 7.5
        private const val FLAT_TILT_MAX_DEG = 25.0
        private const val MIN_GRAVITY_MAGNITUDE_G = 0.1
        private val FLAT_TILT_SIN_THRESHOLD = kotlin.math.sin(Math.toRadians(FLAT_TILT_MAX_DEG))

        private fun angularDistanceDegrees(a: Double, b: Double): Double {
            val diff = ((a - b) % FULL_CIRCLE_DEGREES + FULL_CIRCLE_DEGREES) % FULL_CIRCLE_DEGREES
            return minOf(diff, FULL_CIRCLE_DEGREES - diff)
        }

        /** Mirrors Rust `capture::orientation::resolve_capture_orientation` (25° flat hold, 7.5° hysteresis). */
        internal fun resolveGravityDeviceOrientationDegrees(
            gx: Float,
            gy: Float,
            gz: Float,
            previousDegrees: Int,
        ): Int {
            val dx = gx.toDouble()
            val dy = gy.toDouble()
            val dz = gz.toDouble()
            val magnitude = kotlin.math.sqrt(dx * dx + dy * dy + dz * dz)
            if (!magnitude.isFinite() || magnitude < MIN_GRAVITY_MAGNITUDE_G) {
                return previousDegrees
            }
            val planar = kotlin.math.hypot(dx, dy)
            if (planar / magnitude < FLAT_TILT_SIN_THRESHOLD) {
                return previousDegrees
            }
            val rawDeg = Math.toDegrees(kotlin.math.atan2(dx, -dy))
            val rotationDeg = ((rawDeg % FULL_CIRCLE_DEGREES) + FULL_CIRCLE_DEGREES) % FULL_CIRCLE_DEGREES
            val prevNorm = VideoFrameGeometry.snapToQuarterTurn(previousDegrees).toDouble()
            if (angularDistanceDegrees(rotationDeg, prevNorm) <= ORIENTATION_BOUNDARY_DEG + ORIENTATION_HYSTERESIS_DEG) {
                return previousDegrees
            }
            return VideoFrameGeometry.snapToQuarterTurn(kotlin.math.round(rotationDeg).toInt())
        }
    }
}
