package co.dmnk.filmic

import android.os.Process
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.atomic.AtomicBoolean

/**
 * One-line logcat milestones (tag `FilmicStartup`) measured from process start, so cold-start
 * latency can be read straight from `adb logcat -s FilmicStartup` on release builds.
 */
internal object StartupTrace {
    private const val TAG = "FilmicStartup"
    private val firstPreviewFrameLogged = AtomicBoolean(false)

    private fun sinceProcessStartMs(): Long =
        SystemClock.elapsedRealtime() - Process.getStartElapsedRealtime()

    fun mark(event: String) {
        Log.i(TAG, "$event +${sinceProcessStartMs()} ms")
    }

    /** Logs the first camera preview frame of the process (later sessions are not startup). */
    fun markFirstPreviewFrame() {
        if (firstPreviewFrameLogged.compareAndSet(false, true)) {
            mark("first camera preview frame")
        }
    }
}
