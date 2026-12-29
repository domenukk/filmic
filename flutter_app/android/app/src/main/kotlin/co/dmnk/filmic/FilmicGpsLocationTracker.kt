package co.dmnk.filmic

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import io.flutter.plugin.common.MethodChannel

/** Pure JVM-testable freshness and accuracy metrics extracted from an Android [Location]. */
internal data class LocationFixMetrics(
    val elapsedRealtimeNanos: Long,
    val hasAccuracy: Boolean,
    val accuracyMeters: Float,
)

/** Snapshot of a location fix decoupled from stubbed `android.location.Location` getters. */
internal data class LocationFixSample(
    val latitude: Double,
    val longitude: Double,
    val altitude: Double?,
    val timeMs: Long,
    val metrics: LocationFixMetrics,
) {
    companion object {
        fun fromLocation(loc: Location): LocationFixSample = LocationFixSample(
            latitude = loc.latitude,
            longitude = loc.longitude,
            altitude = if (loc.hasAltitude()) loc.altitude else null,
            timeMs = loc.time,
            metrics = LocationFixMetrics(
                elapsedRealtimeNanos = loc.elapsedRealtimeNanos,
                hasAccuracy = loc.hasAccuracy(),
                accuracyMeters = loc.accuracy,
            ),
        )
    }
}

internal interface GpsLocationHost {
    fun sdkInt(): Int
    fun isPermissionGranted(): Boolean
    fun isFinePermissionGranted(): Boolean = isPermissionGranted()
    fun isMediaLocationPermissionGranted(): Boolean
    fun hasPromptedLocationPermissionOnce(): Boolean
    fun markLocationPermissionPrompted()
    fun hasPromptedMediaLocationPermissionOnce(): Boolean
    fun markMediaLocationPermissionPrompted()
    fun runOnUiThread(action: Runnable)
    fun launchLocationPermissionDialog(onFailure: () -> Unit)
    fun launchMediaLocationPermissionDialog(onFailure: () -> Unit)
    fun registerLocationListener(listener: LocationListener): Boolean
    fun unregisterLocationListener(listener: LocationListener)
    fun queryLastKnownFixes(): List<LocationFixSample>
    fun elapsedRealtimeNanos(): Long
}

private class AndroidGpsLocationHost(
    private val activity: Activity,
) : GpsLocationHost {
    override fun sdkInt(): Int = Build.VERSION.SDK_INT

    override fun isPermissionGranted(): Boolean {
        val fineGranted = ContextCompat.checkSelfPermission(
            activity,
            Manifest.permission.ACCESS_FINE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
        val coarseGranted = ContextCompat.checkSelfPermission(
            activity,
            Manifest.permission.ACCESS_COARSE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
        return fineGranted || coarseGranted
    }

    override fun isFinePermissionGranted(): Boolean =
        ContextCompat.checkSelfPermission(
            activity,
            Manifest.permission.ACCESS_FINE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED

    override fun isMediaLocationPermissionGranted(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return true
        }
        return ContextCompat.checkSelfPermission(
            activity,
            Manifest.permission.ACCESS_MEDIA_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
    }

    override fun hasPromptedLocationPermissionOnce(): Boolean {
        val prefs = activity.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return prefs.getBoolean(KEY_LOCATION_PERMISSION_PROMPTED_ONCE, false)
    }

    override fun markLocationPermissionPrompted() {
        activity.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean(KEY_LOCATION_PERMISSION_PROMPTED_ONCE, true)
            .apply()
    }

    override fun hasPromptedMediaLocationPermissionOnce(): Boolean {
        val prefs = activity.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return prefs.getBoolean(KEY_MEDIA_LOCATION_PERMISSION_PROMPTED_ONCE, false)
    }

    override fun markMediaLocationPermissionPrompted() {
        activity.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean(KEY_MEDIA_LOCATION_PERMISSION_PROMPTED_ONCE, true)
            .apply()
    }

    override fun runOnUiThread(action: Runnable) {
        activity.runOnUiThread(action)
    }

    override fun launchLocationPermissionDialog(onFailure: () -> Unit) {
        activity.runOnUiThread {
            try {
                ActivityCompat.requestPermissions(
                    activity,
                    FilmicGpsLocationTracker.locationPermissionsForSdk(Build.VERSION.SDK_INT),
                    FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
                )
            } catch (e: Exception) {
                Log.w(TAG, "Failed to request location permissions", e)
                onFailure()
            }
        }
    }

    override fun launchMediaLocationPermissionDialog(onFailure: () -> Unit) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return
        }
        activity.runOnUiThread {
            try {
                ActivityCompat.requestPermissions(
                    activity,
                    arrayOf(Manifest.permission.ACCESS_MEDIA_LOCATION),
                    FilmicGpsLocationTracker.MEDIA_LOCATION_PERMISSION_REQUEST_CODE,
                )
            } catch (e: Exception) {
                Log.w(TAG, "Failed to request media location permission", e)
                onFailure()
            }
        }
    }

    override fun registerLocationListener(listener: LocationListener): Boolean {
        val locationManager = activity.getSystemService(Context.LOCATION_SERVICE) as? LocationManager
            ?: return false
        val providers = try {
            FilmicGpsLocationTracker.selectTrackingProviders(
                sdkInt = Build.VERSION.SDK_INT,
                isProviderEnabled = { provider ->
                    runCatching { locationManager.isProviderEnabled(provider) }
                        .onFailure { err ->
                            Log.d(TAG, "Provider check failed for $provider: ${err.message}")
                        }
                        .getOrDefault(false)
                },
            )
        } catch (e: Exception) {
            Log.w(TAG, "Failed to enumerate location providers", e)
            return false
        }
        if (providers.isEmpty()) {
            return false
        }
        var registeredCount = 0
        for (provider in providers) {
            try {
                locationManager.requestLocationUpdates(
                    provider,
                    LOCATION_UPDATE_INTERVAL_MS,
                    LOCATION_UPDATE_MIN_DISTANCE_M,
                    listener,
                    Looper.getMainLooper(),
                )
                registeredCount += 1
            } catch (e: SecurityException) {
                Log.w(TAG, "Location updates denied for provider $provider: ${e.message}")
            } catch (e: Exception) {
                Log.w(TAG, "Failed to register location updates for provider $provider: ${e.message}")
            }
        }
        if (registeredCount == 0) {
            runCatching { locationManager.removeUpdates(listener) }
                .onFailure { err -> Log.d(TAG, "Location removeUpdates cleanup ignored: ${err.message}") }
            return false
        }
        return true
    }

    override fun unregisterLocationListener(listener: LocationListener) {
        val locationManager = activity.getSystemService(Context.LOCATION_SERVICE) as? LocationManager
            ?: return
        try {
            locationManager.removeUpdates(listener)
        } catch (e: Exception) {
            Log.w(TAG, "Failed to remove location updates", e)
        }
    }

    override fun queryLastKnownFixes(): List<LocationFixSample> {
        val locationManager = activity.getSystemService(Context.LOCATION_SERVICE) as? LocationManager
            ?: return emptyList()
        val providers = FilmicGpsLocationTracker.selectQueryProviders(Build.VERSION.SDK_INT)
        val samples = ArrayList<LocationFixSample>(providers.size)
        for (provider in providers) {
            try {
                if (locationManager.isProviderEnabled(provider)) {
                    val loc = locationManager.getLastKnownLocation(provider)
                    if (loc != null) {
                        samples.add(LocationFixSample.fromLocation(loc))
                    }
                }
            } catch (e: SecurityException) {
                Log.w(TAG, "Location permission check passed but provider threw SecurityException", e)
            } catch (e: Exception) {
                Log.w(TAG, "Failed to query location provider $provider", e)
            }
        }
        return samples
    }

    override fun elapsedRealtimeNanos(): Long = SystemClock.elapsedRealtimeNanos()

    private companion object {
        const val TAG = "FilmicGpsTracker"
        const val PREFS_NAME = "co.dmnk.filmic.permissions"
        const val KEY_LOCATION_PERMISSION_PROMPTED_ONCE = "location_permission_prompted_once"
        const val KEY_MEDIA_LOCATION_PERMISSION_PROMPTED_ONCE = "media_location_permission_prompted_once"
        const val LOCATION_UPDATE_INTERVAL_MS = 2000L
        const val LOCATION_UPDATE_MIN_DISTANCE_M = 5.0f
    }
}

/**
 * Manages GPS location permission prompting (`S20.7`), optional API 29+ `ACCESS_MEDIA_LOCATION`
 * prompting for unredacted `MediaStore` imports, and `LocationManager` listener lifecycle
 * for [FilmicHardwareCameraPlugin].
 *
 * [startLocationUpdates] and [stopLocationUpdates] are the sole owners of [wantsLocationUpdates].
 * Passive queries ([queryGpsLocation]) and permission checks ([requestLocationPermissionOnce])
 * never arm continuous updates or re-register listeners while the activity is paused.
 */
internal class FilmicGpsLocationTracker internal constructor(
    private val host: GpsLocationHost,
    private val isOtherPermissionDialogActive: () -> Boolean = { false },
) {
    constructor(
        activity: Activity,
        isOtherPermissionDialogActive: () -> Boolean = { false },
    ) : this(AndroidGpsLocationHost(activity), isOtherPermissionDialogActive)

    private val listenerLock = Any()
    private val permissionPromptLock = Any()
    private var registrationGeneration: Long = 0L
    private var pendingRegistration: Boolean = false
    private var isLocationPermissionDialogInFlight: Boolean = false
    private var isMediaLocationPermissionDialogInFlight: Boolean = false

    @Volatile
    private var latestFix: LocationFixSample? = null

    @Volatile
    var wantsLocationUpdates: Boolean = false
        private set

    @Volatile
    var isActivityForeground: Boolean = true
        private set

    @Volatile
    var isLocationListenerRegistered: Boolean = false
        private set

    @Volatile
    private var hasRequestedLocationPermissionOnce: Boolean = false

    @Volatile
    private var hasRequestedMediaLocationPermissionOnce: Boolean = false

    private val pendingLocationPermissionResults = mutableListOf<MethodChannel.Result>()

    private val locationListener = object : LocationListener {
        override fun onLocationChanged(loc: Location) {
            onLocationFixReceived(LocationFixSample.fromLocation(loc))
        }

        override fun onProviderEnabled(provider: String) = Unit
        override fun onProviderDisabled(provider: String) = Unit
    }

    private fun effectiveMaxAccuracyMeters(): Float =
        if (host.isFinePermissionGranted()) MAX_LOCATION_ACCURACY_M else MAX_COARSE_LOCATION_ACCURACY_M

    internal fun onLocationFixReceived(candidate: LocationFixSample) {
        val nowElapsedNs = host.elapsedRealtimeNanos()
        val maxAccuracyM = effectiveMaxAccuracyMeters()
        synchronized(listenerLock) {
            if (isBetterFreshLocation(candidate.metrics, latestFix?.metrics, nowElapsedNs, maxAccuracyM = maxAccuracyM)) {
                latestFix = candidate
            }
        }
    }

    fun isLocationPermissionGranted(): Boolean = host.isPermissionGranted()

    private fun hasPromptedLocationPermissionOnce(): Boolean =
        hasRequestedLocationPermissionOnce || host.hasPromptedLocationPermissionOnce()

    private fun markLocationPermissionPrompted() {
        hasRequestedLocationPermissionOnce = true
        host.markLocationPermissionPrompted()
    }

    private fun hasPromptedMediaLocationPermissionOnce(): Boolean =
        hasRequestedMediaLocationPermissionOnce || host.hasPromptedMediaLocationPermissionOnce()

    private fun markMediaLocationPermissionPrompted() {
        hasRequestedMediaLocationPermissionOnce = true
        host.markMediaLocationPermissionPrompted()
    }

    /**
     * Prompts for API 29+ `ACCESS_MEDIA_LOCATION` at most once per install so `MediaStore`
     * imports can read original EXIF GPS coordinates via `MediaStore.setRequireOriginal`.
     *
     * Never collides with an active Camera, Audio, or Location permission dialog, never prompts
     * while the activity is paused, and never blocks or gates GPS geotagging.
     */
    fun requestMediaLocationPermissionIfNeeded(): Boolean {
        if (host.sdkInt() < Build.VERSION_CODES.Q || host.isMediaLocationPermissionGranted()) {
            return false
        }
        val shouldPrompt = synchronized(permissionPromptLock) {
            if (hasPromptedMediaLocationPermissionOnce() ||
                !isActivityForeground ||
                isLocationPermissionDialogInFlight ||
                isMediaLocationPermissionDialogInFlight ||
                pendingLocationPermissionResults.isNotEmpty() ||
                isOtherPermissionDialogActive()
            ) {
                false
            } else {
                isMediaLocationPermissionDialogInFlight = true
                markMediaLocationPermissionPrompted()
                true
            }
        }
        if (!shouldPrompt) {
            return false
        }
        host.launchMediaLocationPermissionDialog {
            synchronized(permissionPromptLock) {
                isMediaLocationPermissionDialogInFlight = false
            }
        }
        return true
    }

    fun requestLocationPermissionOnce(result: MethodChannel.Result) {
        if (isLocationPermissionGranted()) {
            result.success(true)
            requestMediaLocationPermissionIfNeeded()
            return
        }
        val shouldRequestDialog: Boolean
        synchronized(permissionPromptLock) {
            if (!shouldPromptForLocation(
                    hasPromptedOnce = hasPromptedLocationPermissionOnce(),
                    isExplicitUserRequest = true,
                ) &&
                pendingLocationPermissionResults.isEmpty()
            ) {
                result.success(false)
                return
            }
            if (isOtherPermissionDialogActive() &&
                !isLocationPermissionDialogInFlight &&
                pendingLocationPermissionResults.isEmpty()
            ) {
                result.success(false)
                return
            }
            shouldRequestDialog = pendingLocationPermissionResults.isEmpty() && !isLocationPermissionDialogInFlight
            pendingLocationPermissionResults.add(result)
            markLocationPermissionPrompted()
            if (shouldRequestDialog) {
                isLocationPermissionDialogInFlight = true
            }
        }
        if (shouldRequestDialog) {
            host.launchLocationPermissionDialog {
                completePendingLocationPermissionResults(false)
            }
        }
    }

    fun completePendingLocationPermissionResults(granted: Boolean) {
        val toComplete: List<MethodChannel.Result>
        synchronized(permissionPromptLock) {
            isLocationPermissionDialogInFlight = false
            if (pendingLocationPermissionResults.isEmpty()) {
                return
            }
            toComplete = pendingLocationPermissionResults.toList()
            pendingLocationPermissionResults.clear()
        }
        host.runOnUiThread(
            Runnable {
                for (pending in toComplete) {
                    pending.success(granted)
                }
            },
        )
    }

    fun onActivityResumed() {
        val shouldRegister = synchronized(listenerLock) {
            isActivityForeground = true
            wantsLocationUpdates
        }
        if (shouldRegister) {
            registerLocationListenerIfPermitted(requestPermissionIfMissing = false)
        }
    }

    fun onActivityPaused() {
        synchronized(listenerLock) {
            isActivityForeground = false
        }
        unregisterLocationListener()
    }

    fun startLocationUpdates() {
        val shouldRegister = synchronized(listenerLock) {
            wantsLocationUpdates = true
            isActivityForeground
        }
        if (!shouldRegister) {
            return
        }
        registerLocationListenerIfPermitted(requestPermissionIfMissing = true)
    }

    fun registerLocationListenerIfPermitted(requestPermissionIfMissing: Boolean) {
        val canAttemptRegister = synchronized(listenerLock) {
            wantsLocationUpdates &&
                isActivityForeground &&
                !isLocationListenerRegistered &&
                !pendingRegistration
        }
        if (!canAttemptRegister) {
            return
        }
        if (!isLocationPermissionGranted()) {
            if (requestPermissionIfMissing) {
                val shouldPrompt = synchronized(permissionPromptLock) {
                    if (shouldPromptForLocation(
                            hasPromptedOnce = hasPromptedLocationPermissionOnce(),
                            isExplicitUserRequest = false,
                        ) &&
                        !isLocationPermissionDialogInFlight &&
                        pendingLocationPermissionResults.isEmpty() &&
                        !isOtherPermissionDialogActive()
                    ) {
                        isLocationPermissionDialogInFlight = true
                        markLocationPermissionPrompted()
                        true
                    } else {
                        false
                    }
                }
                if (shouldPrompt) {
                    host.launchLocationPermissionDialog {
                        synchronized(permissionPromptLock) {
                            isLocationPermissionDialogInFlight = false
                        }
                    }
                }
            }
            return
        }

        val gen = synchronized(listenerLock) {
            if (!wantsLocationUpdates ||
                !isActivityForeground ||
                isLocationListenerRegistered ||
                pendingRegistration
            ) {
                return
            }
            registrationGeneration += 1L
            pendingRegistration = true
            registrationGeneration
        }
        host.runOnUiThread(
            Runnable {
                val shouldRegisterNow = synchronized(listenerLock) {
                    if (gen != registrationGeneration || !isActivityForeground || !wantsLocationUpdates) {
                        if (gen == registrationGeneration) {
                            pendingRegistration = false
                        }
                        false
                    } else {
                        true
                    }
                }
                if (!shouldRegisterNow) {
                    return@Runnable
                }
                val registered = host.registerLocationListener(locationListener)
                var needsImmediateUnregister = false
                synchronized(listenerLock) {
                    if (gen == registrationGeneration) {
                        pendingRegistration = false
                        if (registered && isActivityForeground && wantsLocationUpdates) {
                            isLocationListenerRegistered = true
                        } else if (registered) {
                            isLocationListenerRegistered = false
                            needsImmediateUnregister = true
                        } else {
                            isLocationListenerRegistered = false
                        }
                    } else if (registered) {
                        needsImmediateUnregister = true
                    }
                }
                if (needsImmediateUnregister) {
                    host.unregisterLocationListener(locationListener)
                }
            },
        )
    }

    fun unregisterLocationListener() {
        val (shouldPostUnregister, unregisterGen) = synchronized(listenerLock) {
            latestFix = null
            val hadActiveOrPending = isLocationListenerRegistered || pendingRegistration
            registrationGeneration += 1L
            isLocationListenerRegistered = false
            pendingRegistration = false
            hadActiveOrPending to registrationGeneration
        }
        if (!shouldPostUnregister) {
            return
        }
        host.runOnUiThread(
            Runnable {
                val shouldUnregisterNow = synchronized(listenerLock) {
                    unregisterGen == registrationGeneration || !isLocationListenerRegistered
                }
                if (shouldUnregisterNow) {
                    host.unregisterLocationListener(locationListener)
                }
            },
        )
    }

    fun stopLocationUpdates() {
        synchronized(listenerLock) {
            wantsLocationUpdates = false
        }
        unregisterLocationListener()
    }

    fun queryGpsLocation(): Map<String, Any?> {
        if (!isLocationPermissionGranted()) {
            return mapOf(CameraKey.STATUS to CameraGpsStatus.DENIED)
        }

        val nowElapsedNs = host.elapsedRealtimeNanos()
        val maxAccuracyM = effectiveMaxAccuracyMeters()
        var bestFix: LocationFixSample? = null
        val cached = synchronized(listenerLock) { latestFix }
        if (cached != null && isBetterFreshLocation(cached.metrics, null, nowElapsedNs, maxAccuracyM = maxAccuracyM)) {
            bestFix = cached
        }
        for (candidate in host.queryLastKnownFixes()) {
            if (isBetterFreshLocation(candidate.metrics, bestFix?.metrics, nowElapsedNs, maxAccuracyM = maxAccuracyM)) {
                bestFix = candidate
            }
        }

        val fix = bestFix ?: return mapOf(CameraKey.STATUS to CameraGpsStatus.UNAVAILABLE)
        return mapOf(
            CameraKey.STATUS to CameraGpsStatus.LOCKED,
            CameraKey.LATITUDE to fix.latitude,
            CameraKey.LONGITUDE to fix.longitude,
            CameraKey.ALTITUDE to fix.altitude,
            CameraKey.TIMESTAMP_UTC_S to (fix.timeMs / MILLIS_PER_SECOND),
        )
    }

    fun onRequestPermissionsResult(
        requestCode: Int,
        grantResults: IntArray,
        permissions: Array<out String> = emptyArray(),
    ) {
        when (requestCode) {
            LOCATION_PERMISSION_REQUEST_CODE -> {
                val granted = isLocationGrantInResult(permissions, grantResults) || isLocationPermissionGranted()
                val shouldRegister = synchronized(listenerLock) {
                    granted && wantsLocationUpdates && isActivityForeground
                }
                if (shouldRegister) {
                    registerLocationListenerIfPermitted(requestPermissionIfMissing = false)
                }
                completePendingLocationPermissionResults(granted)
            }
            MEDIA_LOCATION_PERMISSION_REQUEST_CODE -> {
                synchronized(permissionPromptLock) {
                    isMediaLocationPermissionDialogInFlight = false
                }
            }
        }
    }

    companion object {
        const val LOCATION_PERMISSION_REQUEST_CODE = 4203
        const val MEDIA_LOCATION_PERMISSION_REQUEST_CODE = 4204
        private const val CORE_LOCATION_PERMISSION_COUNT = 2
        internal const val MAX_LOCATION_AGE_MS = 120_000L
        internal const val MAX_LOCATION_ACCURACY_M = 250.0f
        internal const val MAX_COARSE_LOCATION_ACCURACY_M = 5000.0f
        internal const val SIGNIFICANTLY_NEWER_THRESHOLD_MS = 30_000L
        private const val MILLIS_PER_SECOND = 1000L
        private const val NANOS_PER_MILLISECOND = 1_000_000L

        internal fun locationPermissionsForSdk(sdkInt: Int): Array<String> = arrayOf(
            Manifest.permission.ACCESS_FINE_LOCATION,
            Manifest.permission.ACCESS_COARSE_LOCATION,
        )

        internal fun isLocationGrantInResult(
            permissions: Array<out String>,
            grantResults: IntArray,
        ): Boolean {
            if (permissions.isNotEmpty() && permissions.size == grantResults.size) {
                for (i in permissions.indices) {
                    val perm = permissions[i]
                    if ((perm == Manifest.permission.ACCESS_FINE_LOCATION ||
                            perm == Manifest.permission.ACCESS_COARSE_LOCATION) &&
                        grantResults[i] == PackageManager.PERMISSION_GRANTED
                    ) {
                        return true
                    }
                }
                return false
            }
            val locationSlotCount = minOf(grantResults.size, CORE_LOCATION_PERMISSION_COUNT)
            for (i in 0 until locationSlotCount) {
                if (grantResults[i] == PackageManager.PERMISSION_GRANTED) {
                    return true
                }
            }
            return false
        }

        internal fun selectTrackingProviders(
            sdkInt: Int,
            isProviderEnabled: (String) -> Boolean,
        ): List<String> {
            if (sdkInt >= Build.VERSION_CODES.S && isProviderEnabled(LocationManager.FUSED_PROVIDER)) {
                return listOf(LocationManager.FUSED_PROVIDER)
            }
            return listOf(
                LocationManager.GPS_PROVIDER,
                LocationManager.NETWORK_PROVIDER,
            ).filter(isProviderEnabled)
        }

        internal fun selectQueryProviders(sdkInt: Int): List<String> =
            if (sdkInt >= Build.VERSION_CODES.S) {
                listOf(
                    LocationManager.FUSED_PROVIDER,
                    LocationManager.GPS_PROVIDER,
                    LocationManager.NETWORK_PROVIDER,
                    LocationManager.PASSIVE_PROVIDER,
                )
            } else {
                listOf(
                    LocationManager.GPS_PROVIDER,
                    LocationManager.NETWORK_PROVIDER,
                    LocationManager.PASSIVE_PROVIDER,
                )
            }

        private fun isValidFreshMetrics(
            metrics: LocationFixMetrics,
            nowElapsedNs: Long,
            maxAgeMs: Long,
            maxAccuracyM: Float,
        ): Boolean {
            if (metrics.elapsedRealtimeNanos <= 0L) {
                return false
            }
            val ageNs = nowElapsedNs - metrics.elapsedRealtimeNanos
            if (ageNs > maxAgeMs * NANOS_PER_MILLISECOND) {
                return false
            }
            if (!metrics.hasAccuracy ||
                !metrics.accuracyMeters.isFinite() ||
                metrics.accuracyMeters < 0.0f ||
                metrics.accuracyMeters > maxAccuracyM
            ) {
                return false
            }
            return true
        }

        internal fun isBetterFreshLocation(
            candidate: LocationFixMetrics,
            current: LocationFixMetrics?,
            nowElapsedNs: Long,
            maxAgeMs: Long = MAX_LOCATION_AGE_MS,
            maxAccuracyM: Float = MAX_LOCATION_ACCURACY_M,
        ): Boolean {
            if (!isValidFreshMetrics(candidate, nowElapsedNs, maxAgeMs, maxAccuracyM)) {
                return false
            }
            if (current == null || !isValidFreshMetrics(current, nowElapsedNs, maxAgeMs, maxAccuracyM)) {
                return true
            }
            val timeDeltaMs = (candidate.elapsedRealtimeNanos - current.elapsedRealtimeNanos) / NANOS_PER_MILLISECOND
            if (timeDeltaMs > SIGNIFICANTLY_NEWER_THRESHOLD_MS) {
                return true
            }
            if (timeDeltaMs < -SIGNIFICANTLY_NEWER_THRESHOLD_MS) {
                return false
            }
            val accuracyDelta = candidate.accuracyMeters - current.accuracyMeters
            if (accuracyDelta < 0.0f) {
                return true
            }
            return accuracyDelta == 0.0f && timeDeltaMs > 0L
        }

        internal fun isBetterFreshLocation(
            candidate: Location,
            current: Location?,
            nowElapsedNs: Long,
            maxAgeMs: Long = MAX_LOCATION_AGE_MS,
            maxAccuracyM: Float = MAX_LOCATION_ACCURACY_M,
        ): Boolean = isBetterFreshLocation(
            candidate = LocationFixMetrics(
                elapsedRealtimeNanos = candidate.elapsedRealtimeNanos,
                hasAccuracy = candidate.hasAccuracy(),
                accuracyMeters = candidate.accuracy,
            ),
            current = current?.let {
                LocationFixMetrics(
                    elapsedRealtimeNanos = it.elapsedRealtimeNanos,
                    hasAccuracy = it.hasAccuracy(),
                    accuracyMeters = it.accuracy,
                )
            },
            nowElapsedNs = nowElapsedNs,
            maxAgeMs = maxAgeMs,
            maxAccuracyM = maxAccuracyM,
        )

        /**
         * Explicit user taps (toggling GPS tagging or "Use current location") may always ask
         * Android to show the permission dialog (recovering cleanly from a single denial or an
         * expired "Only this time" grant), whereas passive startup/resume listeners ask at most
         * once so the user is never nagged automatically.
         */
        internal fun shouldPromptForLocation(
            hasPromptedOnce: Boolean,
            isExplicitUserRequest: Boolean,
        ): Boolean = isExplicitUserRequest || !hasPromptedOnce
    }
}
