package co.dmnk.filmic

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Coordinates Android runtime permission prompts for [FilmicHardwareCameraPlugin]:
 * - `CAMERA` is requested on initial viewfinder open (`startLiveStream`) and resumes the pending
 *   open immediately when granted (rather than stranding first-launch users on a Retry screen).
 * - `RECORD_AUDIO` is deferred until the user starts video recording with audio (`startVideoRecording`),
 *   matching iOS `FilmicCameraPermission.whenMicrophoneDecided` and gracefully falling back to
 *   silent video when denied.
 */
internal class FilmicPermissionCoordinator(
    private val checkGranted: (String) -> Boolean,
    private val requestOnUiThread: (String, Int) -> Unit,
) {
    constructor(activity: Activity) : this(
        checkGranted = { permission ->
            ContextCompat.checkSelfPermission(activity, permission) == PackageManager.PERMISSION_GRANTED
        },
        requestOnUiThread = { permission, requestCode ->
            activity.runOnUiThread {
                ActivityCompat.requestPermissions(activity, arrayOf(permission), requestCode)
            }
        },
    )

    private val lock = Any()
    private val pendingCameraCallbacks = CopyOnWriteArrayList<(Boolean) -> Unit>()
    private val pendingAudioCallbacks = CopyOnWriteArrayList<(Boolean) -> Unit>()
    private val notificationPromptPending = AtomicBoolean(false)
    private val hasRequestedNotificationPermission = AtomicBoolean(false)

    fun hasPendingPermissionDialog(): Boolean = synchronized(lock) {
        pendingCameraCallbacks.isNotEmpty() ||
            pendingAudioCallbacks.isNotEmpty() ||
            notificationPromptPending.get()
    }

    fun whenCameraDecided(onDecided: (Boolean) -> Unit) {
        if (checkGranted(Manifest.permission.CAMERA)) {
            onDecided(true)
            return
        }
        val shouldPrompt: Boolean
        synchronized(lock) {
            shouldPrompt = pendingCameraCallbacks.isEmpty()
            pendingCameraCallbacks.add(onDecided)
        }
        if (shouldPrompt) {
            requestOnUiThread(Manifest.permission.CAMERA, CAMERA_PERMISSION_REQUEST_CODE)
        }
    }

    fun whenMicrophoneDecided(onDecided: (Boolean) -> Unit) {
        if (checkGranted(Manifest.permission.RECORD_AUDIO)) {
            onDecided(true)
            return
        }
        val shouldPrompt: Boolean
        synchronized(lock) {
            shouldPrompt = pendingAudioCallbacks.isEmpty()
            pendingAudioCallbacks.add(onDecided)
        }
        if (shouldPrompt) {
            requestOnUiThread(Manifest.permission.RECORD_AUDIO, AUDIO_PERMISSION_REQUEST_CODE)
        }
    }

    fun requestNotificationPermissionIfNeeded(activity: Activity): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return false
        }
        if (activity.isFinishing || activity.isDestroyed) {
            return false
        }
        if (checkGranted(Manifest.permission.POST_NOTIFICATIONS)) {
            return false
        }
        val shouldPrompt = synchronized(lock) {
            if (hasRequestedNotificationPermission.get() ||
                pendingCameraCallbacks.isNotEmpty() ||
                pendingAudioCallbacks.isNotEmpty() ||
                notificationPromptPending.get()
            ) {
                false
            } else {
                hasRequestedNotificationPermission.set(true)
                notificationPromptPending.set(true)
                true
            }
        }
        if (!shouldPrompt) {
            return false
        }
        requestOnUiThread(Manifest.permission.POST_NOTIFICATIONS, NOTIFICATION_PERMISSION_REQUEST_CODE)
        return true
    }

    fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray): Boolean {
        val granted = grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED
        val callbacks: List<(Boolean) -> Unit> = when (requestCode) {
            CAMERA_PERMISSION_REQUEST_CODE -> synchronized(lock) {
                pendingCameraCallbacks.toList().also { pendingCameraCallbacks.clear() }
            }
            AUDIO_PERMISSION_REQUEST_CODE -> synchronized(lock) {
                pendingAudioCallbacks.toList().also { pendingAudioCallbacks.clear() }
            }
            NOTIFICATION_PERMISSION_REQUEST_CODE -> {
                synchronized(lock) { notificationPromptPending.set(false) }
                return true
            }
            else -> return false
        }
        callbacks.forEach { callback -> callback(granted) }
        return true
    }

    fun completePendingWithDenial() {
        val (cam, aud) = synchronized(lock) {
            val c = pendingCameraCallbacks.toList().also { pendingCameraCallbacks.clear() }
            val a = pendingAudioCallbacks.toList().also { pendingAudioCallbacks.clear() }
            notificationPromptPending.set(false)
            Pair(c, a)
        }
        cam.forEach { callback -> callback(false) }
        aud.forEach { callback -> callback(false) }
    }

    companion object {
        private const val TAG = "FilmicPermissions"
        private const val PACKAGE_URI_SCHEME = "package"
        const val CAMERA_PERMISSION_REQUEST_CODE = 4201
        const val AUDIO_PERMISSION_REQUEST_CODE = 4202
        const val NOTIFICATION_PERMISSION_REQUEST_CODE = 4205

        fun openAppSettings(activity: Activity?): Boolean {
            val host = activity ?: return false
            if (host.isFinishing || host.isDestroyed) {
                return false
            }
            return runCatching {
                val intent = Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.fromParts(PACKAGE_URI_SCHEME, host.packageName, null),
                )
                host.startActivity(intent)
                true
            }.onFailure { err ->
                Log.w(TAG, "Failed to open app settings: ${err.message}", err)
            }.getOrDefault(false)
        }
    }
}
