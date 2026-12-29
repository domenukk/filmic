package co.dmnk.filmic

import android.Manifest
import android.content.pm.PackageManager
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import io.flutter.plugin.common.MethodChannel
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * JVM unit tests for [FilmicGpsLocationTracker]:
 * - `isBetterFreshLocation` freshness & horizontal accuracy guards,
 * - `startLocationUpdates`/`stopLocationUpdates` as sole owners of `wantsLocationUpdates`,
 * - `queryGpsLocation` and `requestLocationPermissionOnce` never arming or re-registering listeners,
 * - pause/resume foreground gating (regression test for post-HOME background re-registration),
 * - API 31+ `FUSED_PROVIDER` preference with `GPS_PROVIDER` + `NETWORK_PROVIDER` fallback.
 */
class FilmicGpsLocationTrackerTest {

    private class FakeGpsLocationHost(
        var permissionGranted: Boolean = true,
        var finePermissionGranted: Boolean? = null,
        var mediaLocationPermissionGranted: Boolean = true,
        var sdkIntValue: Int = Build.VERSION_CODES.Q,
        var deferUiThread: Boolean = false,
        var nowElapsedNsValue: Long = BASE_ELAPSED_NS,
        var lastKnownFixes: List<LocationFixSample> = emptyList(),
    ) : GpsLocationHost {
        var promptedOnce: Boolean = false
        var mediaLocationPromptedOnce: Boolean = false
        var dialogRequests: Int = 0
        var mediaLocationDialogRequests: Int = 0
        var registerCalls: Int = 0
        var unregisterCalls: Int = 0
        var activeListener: LocationListener? = null
        val uiQueue = ArrayDeque<Runnable>()

        override fun sdkInt(): Int = sdkIntValue
        override fun isPermissionGranted(): Boolean = permissionGranted
        override fun isFinePermissionGranted(): Boolean = finePermissionGranted ?: permissionGranted
        override fun isMediaLocationPermissionGranted(): Boolean = mediaLocationPermissionGranted
        override fun hasPromptedLocationPermissionOnce(): Boolean = promptedOnce
        override fun markLocationPermissionPrompted() {
            promptedOnce = true
        }

        override fun hasPromptedMediaLocationPermissionOnce(): Boolean = mediaLocationPromptedOnce
        override fun markMediaLocationPermissionPrompted() {
            mediaLocationPromptedOnce = true
        }

        override fun runOnUiThread(action: Runnable) {
            if (deferUiThread) {
                uiQueue.addLast(action)
            } else {
                action.run()
            }
        }

        fun drainUiQueue() {
            while (uiQueue.isNotEmpty()) {
                uiQueue.removeFirst().run()
            }
        }

        override fun launchLocationPermissionDialog(onFailure: () -> Unit) {
            dialogRequests += 1
        }

        override fun launchMediaLocationPermissionDialog(onFailure: () -> Unit) {
            mediaLocationDialogRequests += 1
        }

        override fun registerLocationListener(listener: LocationListener): Boolean {
            registerCalls += 1
            activeListener = listener
            return true
        }

        override fun unregisterLocationListener(listener: LocationListener) {
            unregisterCalls += 1
            if (activeListener === listener) {
                activeListener = null
            }
        }

        override fun queryLastKnownFixes(): List<LocationFixSample> = lastKnownFixes

        override fun elapsedRealtimeNanos(): Long = nowElapsedNsValue
    }

    private fun recordingResult(onSuccess: (Any?) -> Unit): MethodChannel.Result =
        object : MethodChannel.Result {
            override fun success(result: Any?) = onSuccess(result)
            override fun error(code: String, message: String?, details: Any?) {
                throw AssertionError("unexpected error: $code $message")
            }

            override fun notImplemented() {
                throw AssertionError("unexpected notImplemented")
            }
        }

    @Test
    fun isBetterFreshLocationRejectsStaleAndCoarseFixesAndProtectsAccurateGpsFix() {
        val nowNs = BASE_ELAPSED_NS
        val freshGps4m = LocationFixMetrics(
            elapsedRealtimeNanos = nowNs - FIVE_SECONDS_NS,
            hasAccuracy = true,
            accuracyMeters = GPS_FIX_ACCURACY_M,
        )
        val staleGps = LocationFixMetrics(
            elapsedRealtimeNanos = nowNs - STALE_FIX_AGE_NS,
            hasAccuracy = true,
            accuracyMeters = GPS_FIX_ACCURACY_M,
        )
        val coarseNetwork2000m = LocationFixMetrics(
            elapsedRealtimeNanos = nowNs - ONE_SECOND_NS,
            hasAccuracy = true,
            accuracyMeters = COARSE_NETWORK_ACCURACY_M,
        )
        val moderateNetwork80m = LocationFixMetrics(
            elapsedRealtimeNanos = nowNs - ONE_SECOND_NS,
            hasAccuracy = true,
            accuracyMeters = MODERATE_NETWORK_ACCURACY_M,
        )
        val significantlyNewerNetwork60m = LocationFixMetrics(
            elapsedRealtimeNanos = nowNs + FORTY_SECONDS_NS,
            hasAccuracy = true,
            accuracyMeters = NEWER_VALID_ACCURACY_M,
        )
        val noAccuracyFix = LocationFixMetrics(
            elapsedRealtimeNanos = nowNs - ONE_SECOND_NS,
            hasAccuracy = false,
            accuracyMeters = 0.0f,
        )

        // Fresh accurate GPS fix accepted over null.
        assertTrue(FilmicGpsLocationTracker.isBetterFreshLocation(freshGps4m, null, nowNs))
        // Stale (>120s), coarse (>250m), and missing-accuracy fixes rejected even against null.
        assertFalse(FilmicGpsLocationTracker.isBetterFreshLocation(staleGps, null, nowNs))
        assertFalse(FilmicGpsLocationTracker.isBetterFreshLocation(coarseNetwork2000m, null, nowNs))
        assertFalse(FilmicGpsLocationTracker.isBetterFreshLocation(noAccuracyFix, null, nowNs))

        // 2000m and 80m network fixes slightly newer MUST NOT overwrite a fresh 4m GPS fix.
        assertFalse(FilmicGpsLocationTracker.isBetterFreshLocation(coarseNetwork2000m, freshGps4m, nowNs))
        assertFalse(FilmicGpsLocationTracker.isBetterFreshLocation(moderateNetwork80m, freshGps4m, nowNs))

        // More accurate fix within the freshness window replaces a coarser fix.
        assertTrue(FilmicGpsLocationTracker.isBetterFreshLocation(freshGps4m, moderateNetwork80m, nowNs))

        // Significantly newer (>30s) valid fix replaces an older GPS fix as the user moves.
        assertTrue(
            FilmicGpsLocationTracker.isBetterFreshLocation(
                candidate = significantlyNewerNetwork60m,
                current = freshGps4m,
                nowElapsedNs = nowNs + FORTY_FIVE_SECONDS_NS,
            ),
        )
    }

    @Test
    fun queryGpsLocationAndPermissionCheckNeverArmWantsLocationUpdatesOrRegisterWhilePaused() {
        val freshSample = LocationFixSample(
            latitude = ZURICH_LAT,
            longitude = ZURICH_LON,
            altitude = ZURICH_ALT_M,
            timeMs = SAMPLE_EPOCH_MS,
            metrics = LocationFixMetrics(
                elapsedRealtimeNanos = BASE_ELAPSED_NS - TWO_SECONDS_NS,
                hasAccuracy = true,
                accuracyMeters = GPS_FIX_ACCURACY_M,
            ),
        )
        val host = FakeGpsLocationHost(
            permissionGranted = true,
            lastKnownFixes = listOf(freshSample),
        )
        val tracker = FilmicGpsLocationTracker(host)

        // 1. One-shot permission check when granted does NOT arm wantsLocationUpdates.
        var permResult: Any? = null
        tracker.requestLocationPermissionOnce(recordingResult { permResult = it })
        assertEquals(true, permResult)
        assertFalse(tracker.wantsLocationUpdates)
        assertEquals(0, host.registerCalls)

        // 2. Passive queryGpsLocation returns fresh locked fix without arming updates.
        val queried = tracker.queryGpsLocation()
        assertEquals(CameraGpsStatus.LOCKED, queried[CameraKey.STATUS])
        assertEquals(ZURICH_LAT, queried[CameraKey.LATITUDE])
        assertFalse(tracker.wantsLocationUpdates)
        assertEquals(0, host.registerCalls)

        // 3. Start tracking -> pause -> query while backgrounded MUST NOT re-register listeners!
        tracker.startLocationUpdates()
        assertTrue(tracker.wantsLocationUpdates)
        assertEquals(1, host.registerCalls)
        assertTrue(tracker.isLocationListenerRegistered)

        tracker.onActivityPaused()
        assertFalse(tracker.isActivityForeground)
        assertFalse(tracker.isLocationListenerRegistered)
        assertEquals(1, host.unregisterCalls)

        // Simulate Dart polling timer firing 1.9s after KEYCODE_HOME.
        tracker.queryGpsLocation()
        assertEquals(1, host.registerCalls)
        assertFalse(tracker.isLocationListenerRegistered)

        // Resume restores listener cleanly because wantsLocationUpdates is still true.
        tracker.onActivityResumed()
        assertTrue(tracker.isActivityForeground)
        assertTrue(tracker.isLocationListenerRegistered)
        assertEquals(2, host.registerCalls)

        // Stop updates disarms wantsLocationUpdates; subsequent resume does NOT re-register.
        tracker.stopLocationUpdates()
        assertFalse(tracker.wantsLocationUpdates)
        assertFalse(tracker.isLocationListenerRegistered)
        tracker.onActivityPaused()
        tracker.onActivityResumed()
        assertEquals(2, host.registerCalls)
    }

    @Test
    fun onRequestPermissionsResultOnlyRegistersWhenTrackingWantedAndForeground() {
        val host = FakeGpsLocationHost(permissionGranted = false)
        val tracker = FilmicGpsLocationTracker(host)

        var grantedResult: Any? = null
        tracker.requestLocationPermissionOnce(recordingResult { grantedResult = it })
        assertEquals(1, host.dialogRequests)
        assertFalse(tracker.wantsLocationUpdates)

        // User grants permission during one-shot prompt while wantsLocationUpdates == false.
        host.permissionGranted = true
        tracker.onRequestPermissionsResult(
            FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
            intArrayOf(PackageManager.PERMISSION_GRANTED),
        )
        assertEquals(true, grantedResult)
        assertFalse(tracker.wantsLocationUpdates)
        assertEquals(0, host.registerCalls)

        // When wantsLocationUpdates is true while paused, permission grant defers registration until resume.
        host.permissionGranted = false
        tracker.startLocationUpdates()
        tracker.onActivityPaused()
        host.permissionGranted = true
        tracker.onRequestPermissionsResult(
            FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
            intArrayOf(PackageManager.PERMISSION_GRANTED),
        )
        assertEquals(0, host.registerCalls)

        tracker.onActivityResumed()
        assertEquals(1, host.registerCalls)
    }

    @Test
    fun unregisterClearsStaleLatestFixAndSelectsFusedProviderOnApi31Plus() {
        val host = FakeGpsLocationHost(permissionGranted = true)
        val tracker = FilmicGpsLocationTracker(host)

        tracker.startLocationUpdates()
        tracker.onLocationFixReceived(
            LocationFixSample(
                latitude = ZURICH_LAT,
                longitude = ZURICH_LON,
                altitude = ZURICH_ALT_M,
                timeMs = SAMPLE_EPOCH_MS,
                metrics = LocationFixMetrics(
                    elapsedRealtimeNanos = BASE_ELAPSED_NS - ONE_SECOND_NS,
                    hasAccuracy = true,
                    accuracyMeters = GPS_FIX_ACCURACY_M,
                ),
            ),
        )
        assertEquals(CameraGpsStatus.LOCKED, tracker.queryGpsLocation()[CameraKey.STATUS])

        // Pausing unregisters listener and clears stale latestFix.
        tracker.onActivityPaused()
        assertEquals(CameraGpsStatus.UNAVAILABLE, tracker.queryGpsLocation()[CameraKey.STATUS])

        // Provider selection prefers FUSED_PROVIDER on API 31+ when enabled, else GPS + NETWORK.
        assertEquals(
            listOf(LocationManager.FUSED_PROVIDER),
            FilmicGpsLocationTracker.selectTrackingProviders(Build.VERSION_CODES.S) { true },
        )
        assertEquals(
            listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER),
            FilmicGpsLocationTracker.selectTrackingProviders(Build.VERSION_CODES.S) {
                it != LocationManager.FUSED_PROVIDER
            },
        )
        assertEquals(
            listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER),
            FilmicGpsLocationTracker.selectTrackingProviders(Build.VERSION_CODES.R) { true },
        )
    }

    @Test
    fun registrationGenerationCancelsQueuedUiRegisterWhenPausedOrStoppedBeforeExecution() {
        val host = FakeGpsLocationHost(
            permissionGranted = true,
            deferUiThread = true,
        )
        val tracker = FilmicGpsLocationTracker(host)

        // 1. startLocationUpdates queues UI register, then onActivityPaused fires before UI runs.
        tracker.startLocationUpdates()
        assertEquals(1, host.uiQueue.size)
        assertEquals(0, host.registerCalls)

        tracker.onActivityPaused()
        assertEquals(2, host.uiQueue.size)

        host.drainUiQueue()
        assertEquals(0, host.registerCalls)
        assertEquals(1, host.unregisterCalls)
        assertNull(host.activeListener)
        assertFalse(tracker.isLocationListenerRegistered)

        // 2. Resume queues register, then stopLocationUpdates fires before UI runs.
        tracker.onActivityResumed()
        assertEquals(1, host.uiQueue.size)
        tracker.stopLocationUpdates()
        assertEquals(2, host.uiQueue.size)

        host.drainUiQueue()
        assertEquals(0, host.registerCalls)
        assertEquals(2, host.unregisterCalls)
        assertNull(host.activeListener)
        assertFalse(tracker.isLocationListenerRegistered)
        assertFalse(tracker.wantsLocationUpdates)

        // 3. start -> pause -> resume before UI drains skips stale gen-1 register and activates gen-3.
        tracker.startLocationUpdates()
        tracker.onActivityPaused()
        tracker.onActivityResumed()
        host.drainUiQueue()
        assertEquals(1, host.registerCalls)
        assertNotNull(host.activeListener)
        assertTrue(tracker.isLocationListenerRegistered)
    }

    @Test
    fun locationPermissionsOmitMediaLocationAndDenyingMediaLocationKeepsGpsWorking() {
        assertArrayEquals(
            arrayOf(
                Manifest.permission.ACCESS_FINE_LOCATION,
                Manifest.permission.ACCESS_COARSE_LOCATION,
            ),
            FilmicGpsLocationTracker.locationPermissionsForSdk(Build.VERSION_CODES.P),
        )
        assertArrayEquals(
            arrayOf(
                Manifest.permission.ACCESS_FINE_LOCATION,
                Manifest.permission.ACCESS_COARSE_LOCATION,
            ),
            FilmicGpsLocationTracker.locationPermissionsForSdk(Build.VERSION_CODES.Q),
        )

        val api29PermsWithMedia = arrayOf(
            Manifest.permission.ACCESS_FINE_LOCATION,
            Manifest.permission.ACCESS_COARSE_LOCATION,
            Manifest.permission.ACCESS_MEDIA_LOCATION,
        )
        assertTrue(
            FilmicGpsLocationTracker.isLocationGrantInResult(
                permissions = api29PermsWithMedia,
                grantResults = intArrayOf(
                    PackageManager.PERMISSION_GRANTED,
                    PackageManager.PERMISSION_DENIED,
                    PackageManager.PERMISSION_DENIED,
                ),
            ),
        )
        assertFalse(
            FilmicGpsLocationTracker.isLocationGrantInResult(
                permissions = api29PermsWithMedia,
                grantResults = intArrayOf(
                    PackageManager.PERMISSION_DENIED,
                    PackageManager.PERMISSION_DENIED,
                    PackageManager.PERMISSION_GRANTED,
                ),
            ),
        )

        // Denying ACCESS_MEDIA_LOCATION never breaks GPS geotagging when FINE/COARSE is granted.
        val api28Host = FakeGpsLocationHost(
            permissionGranted = true,
            mediaLocationPermissionGranted = false,
            sdkIntValue = Build.VERSION_CODES.P,
        )
        val api28Tracker = FilmicGpsLocationTracker(api28Host)
        assertTrue(api28Tracker.isLocationPermissionGranted())
        assertFalse(api28Tracker.requestMediaLocationPermissionIfNeeded())
        assertEquals(0, api28Host.mediaLocationDialogRequests)

        // On API 29+, active camera/audio dialog blocks media-location prompt without burning the once-flag.
        var otherDialogActive = true
        val api29Host = FakeGpsLocationHost(
            permissionGranted = true,
            mediaLocationPermissionGranted = false,
            sdkIntValue = Build.VERSION_CODES.Q,
        )
        val api29Tracker = FilmicGpsLocationTracker(
            host = api29Host,
            isOtherPermissionDialogActive = { otherDialogActive },
        )
        assertTrue(api29Tracker.isLocationPermissionGranted())
        assertFalse(api29Tracker.requestMediaLocationPermissionIfNeeded())
        assertEquals(0, api29Host.mediaLocationDialogRequests)
        assertFalse(api29Host.mediaLocationPromptedOnce)

        // Once other dialog clears, upgraded install with FINE/COARSE already granted returns true immediately
        // and triggers the idempotent at-most-once ACCESS_MEDIA_LOCATION request.
        otherDialogActive = false
        var permResult: Any? = null
        api29Tracker.requestLocationPermissionOnce(recordingResult { permResult = it })
        assertEquals(true, permResult)
        assertEquals(1, api29Host.mediaLocationDialogRequests)
        assertTrue(api29Host.mediaLocationPromptedOnce)

        // Subsequent calls never re-prompt.
        api29Tracker.onRequestPermissionsResult(
            FilmicGpsLocationTracker.MEDIA_LOCATION_PERMISSION_REQUEST_CODE,
            intArrayOf(PackageManager.PERMISSION_DENIED),
            arrayOf(Manifest.permission.ACCESS_MEDIA_LOCATION),
        )
        assertFalse(api29Tracker.requestMediaLocationPermissionIfNeeded())
        assertEquals(1, api29Host.mediaLocationDialogRequests)
        assertTrue(api29Tracker.isLocationPermissionGranted())
    }

    @Test
    fun requestLocationPermissionOnceDefersWhenOtherDialogActiveAndCoarseRaisesAccuracyCap() {
        val blockedHost = FakeGpsLocationHost(permissionGranted = false)
        var otherActive = true
        val blockedTracker = FilmicGpsLocationTracker(
            host = blockedHost,
            isOtherPermissionDialogActive = { otherActive },
        )
        var blockedOutcome: Any? = null
        blockedTracker.requestLocationPermissionOnce(recordingResult { blockedOutcome = it })
        assertEquals(false, blockedOutcome)
        assertEquals(0, blockedHost.dialogRequests)
        assertFalse(blockedHost.promptedOnce)

        otherActive = false
        blockedTracker.requestLocationPermissionOnce(recordingResult {})
        assertEquals(1, blockedHost.dialogRequests)

        // Coarse-only grant accepts a 2000m fix (within 5000m cap), unlike fine grant (250m cap).
        val coarseFix = LocationFixSample(
            latitude = ZURICH_LAT,
            longitude = ZURICH_LON,
            altitude = null,
            timeMs = SAMPLE_EPOCH_MS,
            metrics = LocationFixMetrics(
                elapsedRealtimeNanos = BASE_ELAPSED_NS - ONE_SECOND_NS,
                hasAccuracy = true,
                accuracyMeters = COARSE_NETWORK_ACCURACY_M,
            ),
        )
        val coarseHost = FakeGpsLocationHost(
            permissionGranted = true,
            finePermissionGranted = false,
            lastKnownFixes = listOf(coarseFix),
        )
        val coarseTracker = FilmicGpsLocationTracker(coarseHost)
        assertEquals(CameraGpsStatus.LOCKED, coarseTracker.queryGpsLocation()[CameraKey.STATUS])
    }

    private companion object {
        const val NANOS_PER_SECOND = 1_000_000_000L
        const val BASE_ELAPSED_NS = 500L * NANOS_PER_SECOND
        const val ONE_SECOND_NS = 1L * NANOS_PER_SECOND
        const val TWO_SECONDS_NS = 2L * NANOS_PER_SECOND
        const val FIVE_SECONDS_NS = 5L * NANOS_PER_SECOND
        const val FORTY_SECONDS_NS = 40L * NANOS_PER_SECOND
        const val FORTY_FIVE_SECONDS_NS = 45L * NANOS_PER_SECOND
        const val STALE_FIX_AGE_NS = 125L * NANOS_PER_SECOND
        const val GPS_FIX_ACCURACY_M = 4.0f
        const val NEWER_VALID_ACCURACY_M = 60.0f
        const val MODERATE_NETWORK_ACCURACY_M = 80.0f
        const val COARSE_NETWORK_ACCURACY_M = 2000.0f
        const val ZURICH_LAT = 47.3769
        const val ZURICH_LON = 8.5417
        const val ZURICH_ALT_M = 408.0
        const val SAMPLE_EPOCH_MS = 1_728_100_000_000L
    }
}
