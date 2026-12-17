package co.dmnk.filmic

import android.os.Build
import android.os.PowerManager
import android.util.Log
import androidx.annotation.RequiresApi
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Injectable registration backend for [FilmicThermalPressureMonitor] so API 29+ listener
 * registration, status mapping, main-thread emission, and detach cleanup are JVM-unit-testable.
 */
internal interface ThermalStatusSource {
    fun currentStatusOrNull(): Int?
    fun register(onStatusChanged: (Int) -> Unit): AutoCloseable?
}

@RequiresApi(Build.VERSION_CODES.Q)
internal class PowerManagerThermalStatusSource(
    private val powerManager: PowerManager,
) : ThermalStatusSource {
    override fun currentStatusOrNull(): Int? =
        runCatching { powerManager.currentThermalStatus }
            .onFailure { err ->
                Log.w(TAG, "PowerManager.currentThermalStatus query failed: ${err.message}")
            }
            .getOrNull()

    override fun register(onStatusChanged: (Int) -> Unit): AutoCloseable? {
        val listener = PowerManager.OnThermalStatusChangedListener { status ->
            onStatusChanged(status)
        }
        val added = runCatching {
            powerManager.addThermalStatusListener(listener)
            true
        }.onFailure { err ->
            Log.w(TAG, "PowerManager.addThermalStatusListener failed: ${err.message}")
        }.getOrDefault(false)
        if (!added) {
            return null
        }
        return AutoCloseable {
            runCatching { powerManager.removeThermalStatusListener(listener) }
                .onFailure { err ->
                    Log.w(TAG, "PowerManager.removeThermalStatusListener failed: ${err.message}")
                }
        }
    }

    private companion object {
        const val TAG = "FilmicThermalMonitor"
    }
}

/**
 * Monitors Android API 29+ (`Build.VERSION_CODES.Q`) [PowerManager] thermal status changes,
 * maintains a lock-free [isThermalThrottled] flag (`>= THERMAL_STATUS_SEVERE`) shared with
 * [FilmicVulkanPreviewSink], and dispatches [CameraMethod.ON_THERMAL_PRESSURE_CHANGED] payloads
 * on the main thread matching `hardware_camera_channel.dart`.
 */
internal class FilmicThermalPressureMonitor(
    private val source: ThermalStatusSource?,
    private val sdkInt: Int = Build.VERSION.SDK_INT,
    val isThermalThrottled: AtomicBoolean = AtomicBoolean(false),
    private val postOnUiThread: (Runnable) -> Unit,
    private val isDisposedProvider: () -> Boolean = { false },
    private val emitControlMethod: (String, Map<String, Any>) -> Unit,
    private val onThermalThrottledChanged: ((Boolean) -> Unit)? = null,
) {
    private val attached = AtomicBoolean(false)
    private val registrationRef = AtomicReference<AutoCloseable?>(null)
    private val lastEmittedLevel = AtomicReference<ThermalPressureWire?>(null)

    fun attach() {
        if (sdkInt < MIN_SUPPORTED_API_LEVEL) {
            return
        }
        val backend = source ?: return
        if (!attached.compareAndSet(false, true)) {
            return
        }
        val handle = backend.register(::onThermalStatusChanged)
        if (handle == null) {
            attached.set(false)
            return
        }
        registrationRef.set(handle)
        if (!attached.get() || isDisposedProvider()) {
            detach()
            return
        }
        val initialStatus = backend.currentStatusOrNull()
        if (initialStatus != null) {
            val initialLevel = mapThermalStatus(initialStatus)
            isThermalThrottled.set(isStatusThrottled(initialStatus))
            if (initialLevel != ThermalPressureWire.NOMINAL) {
                emitLevelIfChanged(initialLevel)
            }
        }
    }

    fun detach() {
        attached.set(false)
        val handle = registrationRef.getAndSet(null)
        isThermalThrottled.set(false)
        lastEmittedLevel.set(null)
        if (handle != null) {
            runCatching { handle.close() }
                .onFailure { err ->
                    Log.w(TAG, "Thermal listener cleanup failed: ${err.message}")
                }
        }
    }

    internal fun onThermalStatusChanged(status: Int) {
        if (!attached.get() || isDisposedProvider()) {
            return
        }
        val throttled = isStatusThrottled(status)
        val previous = isThermalThrottled.getAndSet(throttled)
        if (previous != throttled) {
            onThermalThrottledChanged?.invoke(throttled)
        }
        emitLevelIfChanged(mapThermalStatus(status))
    }

    private fun emitLevelIfChanged(level: ThermalPressureWire) {
        val prev = lastEmittedLevel.getAndSet(level)
        if (prev == level) {
            return
        }
        val payload = buildPayload(level)
        HardwareCameraPluginRules.dispatchToUiThreadIfActive(
            postOnUiThread = postOnUiThread,
            isDisposedProvider = { !attached.get() || isDisposedProvider() },
        ) {
            runCatching {
                emitControlMethod(CameraMethod.ON_THERMAL_PRESSURE_CHANGED, payload)
            }.onFailure { err ->
                Log.w(TAG, "Failed emitting onThermalPressureChanged($level): ${err.message}")
            }
        }
    }

    companion object {
        private const val TAG = "FilmicThermalMonitor"
        const val MIN_SUPPORTED_API_LEVEL: Int = Build.VERSION_CODES.Q

        /**
         * Maps Android [PowerManager] `THERMAL_STATUS_*` constants onto [ThermalPressureWire]:
         * - `NONE` -> [ThermalPressureWire.NOMINAL]
         * - `LIGHT` / `MODERATE` -> [ThermalPressureWire.FAIR]
         * - `SEVERE` -> [ThermalPressureWire.SERIOUS]
         * - `CRITICAL` / `EMERGENCY` / `SHUTDOWN` (and higher) -> [ThermalPressureWire.CRITICAL]
         */
        fun mapThermalStatus(status: Int): ThermalPressureWire = when {
            status <= PowerManager.THERMAL_STATUS_NONE -> ThermalPressureWire.NOMINAL
            status == PowerManager.THERMAL_STATUS_LIGHT ||
                status == PowerManager.THERMAL_STATUS_MODERATE -> ThermalPressureWire.FAIR
            status == PowerManager.THERMAL_STATUS_SEVERE -> ThermalPressureWire.SERIOUS
            else -> ThermalPressureWire.CRITICAL
        }

        /** True when [status] is at or above [PowerManager.THERMAL_STATUS_SEVERE]. */
        fun isStatusThrottled(status: Int): Boolean =
            status >= PowerManager.THERMAL_STATUS_SEVERE

        /** Builds the exact map contract consumed by Dart `decodeThermalPressure`. */
        fun buildPayload(level: ThermalPressureWire): Map<String, Any> {
            val factors: List<String> = if (level.shouldThrottlePreview) {
                listOf(ThermalPressureWire.FACTOR_SYSTEM_TEMPERATURE)
            } else {
                emptyList()
            }
            return mapOf(
                CameraKey.THERMAL_STATE to level.wire,
                CameraKey.SYSTEM_PRESSURE_LEVEL to level.wire,
                CameraKey.SYSTEM_PRESSURE_FACTORS to factors,
            )
        }

        fun createForPowerManager(
            powerManager: PowerManager?,
            sdkInt: Int = Build.VERSION.SDK_INT,
            isThermalThrottled: AtomicBoolean = AtomicBoolean(false),
            postOnUiThread: (Runnable) -> Unit,
            isDisposedProvider: () -> Boolean,
            emitControlMethod: (String, Map<String, Any>) -> Unit,
            onThermalThrottledChanged: ((Boolean) -> Unit)? = null,
        ): FilmicThermalPressureMonitor {
            val source = if (powerManager != null && sdkInt >= Build.VERSION_CODES.Q) {
                PowerManagerThermalStatusSource(powerManager)
            } else {
                null
            }
            return FilmicThermalPressureMonitor(
                source = source,
                sdkInt = sdkInt,
                isThermalThrottled = isThermalThrottled,
                postOnUiThread = postOnUiThread,
                isDisposedProvider = isDisposedProvider,
                emitControlMethod = emitControlMethod,
                onThermalThrottledChanged = onThermalThrottledChanged,
            )
        }
    }
}
