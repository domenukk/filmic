package co.dmnk.filmic

import android.content.Intent
import android.net.LocalServerSocket
import android.net.LocalSocket
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.util.Log
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMethodCodec
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.EOFException
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Opt-in ADB USB camera tether server over an abstract Unix domain socket.
 *
 * Activated strictly when [MainActivity] is launched with boolean extra [EXTRA_USB_TETHER] set to
 * `true`. Every accepted [LocalSocket] is authenticated via kernel `SO_PEERCRED`
 * ([LocalSocket.getPeerCredentials]) so only `adbd` (`SHELL_UID` / `ROOT_UID`) may connect; zero
 * TCP ports or manifest permissions are opened, and only allowlisted camera control/capture methods
 * from [CameraMethod] are dispatched.
 */
internal class AdbTetherCameraServer(
    private val pluginProvider: () -> FilmicHardwareCameraPlugin?,
) {
    private sealed interface TetherCallOutcome {
        data class Success(val value: Any?) : TetherCallOutcome
        data class Error(val code: String, val message: String?, val details: Any?) : TetherCallOutcome
        data object NotImplemented : TetherCallOutcome
    }

    private val running = AtomicBoolean(false)
    private val mainHandler by lazy { Handler(Looper.getMainLooper()) }
    private val clientPool = Executors.newFixedThreadPool(MAX_TETHER_CLIENTS) { r ->
        Thread(r, CLIENT_THREAD_NAME).apply { isDaemon = true }
    }

    @Volatile
    private var serverSocket: LocalServerSocket? = null
    private var acceptThread: Thread? = null

    fun startIfNeeded() {
        if (!running.compareAndSet(false, true)) {
            return
        }
        val socket = try {
            LocalServerSocket(ABSTRACT_SOCKET_NAME)
        } catch (err: Exception) {
            running.set(false)
            Log.w(TAG, "USB tether socket bind skipped: ${err.message}")
            return
        }
        serverSocket = socket
        acceptThread = Thread({ acceptLoop(socket) }, ACCEPT_THREAD_NAME).apply {
            isDaemon = true
            start()
        }
        Log.i(TAG, "USB camera tether ready on localabstract:$ABSTRACT_SOCKET_NAME")
    }

    fun close() {
        if (!running.compareAndSet(true, false)) {
            return
        }
        runCatching { serverSocket?.close() }
            .onFailure { Log.d(TAG, "USB tether server close: ${it.message}") }
        serverSocket = null
        acceptThread?.interrupt()
        acceptThread = null
        clientPool.shutdownNow()
    }

    private fun acceptLoop(socket: LocalServerSocket) {
        while (running.get()) {
            val client = try {
                socket.accept()
            } catch (err: Exception) {
                if (running.get()) {
                    Log.d(TAG, "USB tether accept stopped: ${err.message}")
                }
                return
            }
            if (!isAuthorizedAdbPeer(client)) {
                runCatching { client.close() }
                    .onFailure { Log.d(TAG, "Unauthorized tether socket close: ${it.message}") }
                continue
            }
            try {
                clientPool.execute { serveClient(client) }
            } catch (err: RejectedExecutionException) {
                Log.d(TAG, "USB tether client rejected during shutdown: ${err.message}")
                runCatching { client.close() }
                    .onFailure { Log.d(TAG, "Rejected tether socket close: ${it.message}") }
            }
        }
    }

    private fun isAuthorizedAdbPeer(client: LocalSocket): Boolean {
        val creds = runCatching { client.peerCredentials }.getOrElse { err ->
            Log.w(TAG, "Rejected tether peer without credentials: ${err.message}")
            return false
        }
        if (!isAuthorizedPeerUid(creds.uid)) {
            Log.w(TAG, "Rejected tether peer with unauthorized uid=${creds.uid}")
            return false
        }
        return true
    }

    private fun serveClient(client: LocalSocket) {
        client.use { sock ->
            val input = DataInputStream(BufferedInputStream(sock.inputStream, IO_BUFFER_BYTES))
            val output = DataOutputStream(BufferedOutputStream(sock.outputStream, IO_BUFFER_BYTES))
            while (running.get()) {
                val reqLen = try {
                    input.readInt()
                } catch (_: EOFException) {
                    return
                } catch (err: Exception) {
                    Log.d(TAG, "USB tether client disconnected: ${err.message}")
                    return
                }
                if (reqLen <= 0 || reqLen > MAX_REQUEST_BYTES) {
                    Log.w(TAG, "USB tether invalid frame length: $reqLen")
                    return
                }
                val reqBytes = ByteArray(reqLen)
                try {
                    input.readFully(reqBytes)
                } catch (_: EOFException) {
                    return
                } catch (err: Exception) {
                    Log.d(TAG, "USB tether client read failed: ${err.message}")
                    return
                }
                val reply = dispatchEncodedCall(reqBytes)
                val size = reply.position()
                try {
                    output.writeInt(size)
                    reply.flip()
                    val chunk = ByteArray(minOf(size, IO_BUFFER_BYTES))
                    var remaining = size
                    while (remaining > 0) {
                        val step = minOf(remaining, chunk.size)
                        reply.get(chunk, 0, step)
                        output.write(chunk, 0, step)
                        remaining -= step
                    }
                    output.flush()
                } catch (err: Exception) {
                    Log.d(TAG, "USB tether client write failed: ${err.message}")
                    return
                }
            }
        }
    }

    private fun dispatchEncodedCall(reqBytes: ByteArray): ByteBuffer {
        val codec = StandardMethodCodec.INSTANCE
        val call = try {
            val direct = ByteBuffer.allocateDirect(reqBytes.size)
            direct.put(reqBytes)
            direct.flip()
            codec.decodeMethodCall(direct)
        } catch (err: Exception) {
            return codec.encodeErrorEnvelope(
                CameraErrorCode.INVALID_ARGUMENT,
                "Malformed tether method call: ${err.message}",
                null,
            )
        }
        if (!ALLOWED_METHODS.contains(call.method)) {
            return codec.encodeErrorEnvelope(
                CameraErrorCode.INVALID_ARGUMENT,
                "Method not permitted over USB tether: ${call.method}",
                null,
            )
        }
        val plugin = pluginProvider() ?: return codec.encodeErrorEnvelope(
            CameraErrorCode.CAMERA_NOT_ACTIVE,
            "Camera plugin unavailable",
            null,
        )
        return invokePluginSynchronously(codec, plugin, call)
    }

    private fun invokePluginSynchronously(
        codec: StandardMethodCodec,
        plugin: FilmicHardwareCameraPlugin,
        call: MethodCall,
    ): ByteBuffer {
        val latch = CountDownLatch(1)
        val outcomeRef = AtomicReference<TetherCallOutcome?>()
        val result = object : MethodChannel.Result {
            override fun success(value: Any?) {
                try {
                    outcomeRef.compareAndSet(null, TetherCallOutcome.Success(value))
                } finally {
                    latch.countDown()
                }
            }

            override fun error(code: String, message: String?, details: Any?) {
                try {
                    outcomeRef.compareAndSet(null, TetherCallOutcome.Error(code, message, details))
                } finally {
                    latch.countDown()
                }
            }

            override fun notImplemented() {
                try {
                    outcomeRef.compareAndSet(null, TetherCallOutcome.NotImplemented)
                } finally {
                    latch.countDown()
                }
            }
        }
        return try {
            val posted = mainHandler.post {
                try {
                    plugin.onMethodCall(call, result)
                } catch (err: Throwable) {
                    outcomeRef.compareAndSet(
                        null,
                        TetherCallOutcome.Error(CameraErrorCode.CAPTURE_FAILED, err.message, null),
                    )
                    latch.countDown()
                }
            }
            if (!posted) {
                return codec.encodeErrorEnvelope(
                    CameraErrorCode.CAMERA_NOT_ACTIVE,
                    "Main looper unavailable for USB tether call: ${call.method}",
                    null,
                )
            }
            if (!latch.await(CALL_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
                codec.encodeErrorEnvelope(
                    CameraErrorCode.CAPTURE_TIMEOUT,
                    "USB tether call timed out: ${call.method}",
                    null,
                )
            } else {
                when (val outcome = outcomeRef.get()) {
                    is TetherCallOutcome.Success -> encodeSuccessOutcome(codec, call.method, outcome.value)
                    is TetherCallOutcome.Error -> codec.encodeErrorEnvelope(outcome.code, outcome.message, outcome.details)
                    TetherCallOutcome.NotImplemented -> codec.encodeErrorEnvelope(
                        CameraErrorCode.INVALID_ARGUMENT,
                        "Not implemented: ${call.method}",
                        null,
                    )
                    null -> codec.encodeSuccessEnvelope(null)
                }
            }
        } catch (err: Exception) {
            Log.w(TAG, "USB tether call ${call.method} failed: ${err.message}")
            codec.encodeErrorEnvelope(CameraErrorCode.CAPTURE_FAILED, err.message, null)
        }
    }

    private fun encodeSuccessOutcome(
        codec: StandardMethodCodec,
        method: String,
        raw: Any?,
    ): ByteBuffer {
        val filesToDelete = ArrayList<File>()
        val materialized = when {
            CAPTURE_FILE_METHODS.contains(method) -> inlineCapturedNegativeBytes(raw, filesToDelete)
            method == CameraMethod.POLL_PREVIEW_FRAME -> materializePreviewRgbBytes(raw)
            else -> raw
        }
        val encoded = codec.encodeSuccessEnvelope(materialized)
        for (file in filesToDelete) {
            if (!file.delete()) {
                Log.d(TAG, "Temp tether negative kept: ${file.name}")
            }
        }
        return encoded
    }

    private fun inlineCapturedNegativeBytes(raw: Any?, filesToDelete: MutableList<File>): Any? {
        val payload = raw as? Map<*, *> ?: return raw
        val negatives = payload[CameraKey.NEGATIVES] as? List<*> ?: return raw
        val inlined = negatives.map { item ->
            val neg = item as? Map<*, *> ?: return@map item
            val path = neg[CameraKey.PATH] as? String ?: return@map item
            val file = File(path)
            if (!file.isFile) return@map item
            val bytes = file.readBytes()
            filesToDelete.add(file)
            val copy = LinkedHashMap<String, Any?>(neg.size + 1)
            for ((k, v) in neg) {
                if (k is String && k != CameraKey.PATH) {
                    copy[k] = v
                }
            }
            copy[TETHER_INLINE_BYTES_KEY] = bytes
            copy[TETHER_FILE_NAME_KEY] = file.name
            copy
        }
        val out = LinkedHashMap<String, Any?>(payload.size)
        for ((k, v) in payload) {
            if (k is String) {
                out[k] = if (k == CameraKey.NEGATIVES) inlined else v
            }
        }
        return out
    }

    private fun materializePreviewRgbBytes(raw: Any?): Any? =
        materializePreviewRgbMap(raw, FilmicNativePreviewBridge::copyLatestPreviewRgb)

    companion object {
        private const val TAG = "FilmicUsbTether"
        private const val RGB_CHANNELS = 3
        internal const val ABSTRACT_SOCKET_NAME = "co.dmnk.filmic.tether"
        internal const val EXTRA_USB_TETHER = "filmic_usb_tether"
        internal const val TETHER_INLINE_BYTES_KEY = "tetherBytes"
        internal const val TETHER_FILE_NAME_KEY = "tetherFileName"
        private const val ACCEPT_THREAD_NAME = "filmic-usb-tether-accept"
        private const val CLIENT_THREAD_NAME = "filmic-usb-tether-client"
        private const val MAX_TETHER_CLIENTS = 4
        private const val IO_BUFFER_BYTES = 65_536
        private const val MAX_REQUEST_BYTES = 1_048_576
        private const val CALL_TIMEOUT_MS = 25_000L

        internal fun materializePreviewRgbMap(
            raw: Any?,
            copyRgb: (ByteArray, Int, Int) -> Boolean,
        ): Any? {
            val frame = raw as? Map<*, *> ?: return null
            val existing = frame[CameraKey.RGB_BYTES] as? ByteArray
            if (existing != null && existing.isNotEmpty()) {
                return frame
            }
            val width = (frame[CameraKey.WIDTH] as? Number)?.toInt() ?: return null
            val height = (frame[CameraKey.HEIGHT] as? Number)?.toInt() ?: return null
            if (width <= 0 || height <= 0) {
                return null
            }
            val byteLen = width.toLong() * height.toLong() * RGB_CHANNELS
            if (byteLen <= 0L || byteLen > MAX_REQUEST_BYTES.toLong()) {
                return null
            }
            val rgb = ByteArray(byteLen.toInt())
            if (!copyRgb(rgb, width, height)) {
                return null
            }
            val copy = LinkedHashMap<String, Any?>(frame.size)
            for ((k, v) in frame) {
                if (k is String) {
                    copy[k] = if (k == CameraKey.RGB_BYTES) rgb else v
                }
            }
            return copy
        }

        internal val ALLOWED_METHODS: Set<String> = setOf(
            CameraMethod.PROBE_CAPABILITIES,
            CameraMethod.START_LIVE_STREAM,
            CameraMethod.POLL_PREVIEW_FRAME,
            CameraMethod.STOP_LIVE_STREAM,
            CameraMethod.CAPTURE_STILL_PHOTO,
            CameraMethod.PREPARE_SHUTTER_HALF_PRESS,
            CameraMethod.RELEASE_SHUTTER_FROM_ZSL_RING,
            CameraMethod.SELECT_PHYSICAL_CAMERA,
            CameraMethod.SET_FOCUS_METERING_POINT,
            CameraMethod.SET_EXPOSURE_BIAS,
            CameraMethod.SET_AE_AF_LOCK,
            CameraMethod.SET_WHITE_BALANCE_LOCK,
            CameraMethod.SET_MANUAL_FOCUS,
            CameraMethod.SET_MANUAL_EXPOSURE,
            CameraMethod.SET_AUTO_EXPOSURE_LIMITS,
            CameraMethod.SET_ZOOM_FACTOR,
            CameraMethod.SET_FLASH_CONFIGURATION,
            CameraMethod.QUERY_GPS_LOCATION,
        )

        private val CAPTURE_FILE_METHODS: Set<String> = setOf(
            CameraMethod.CAPTURE_STILL_PHOTO,
            CameraMethod.RELEASE_SHUTTER_FROM_ZSL_RING,
        )

        internal fun isRequestedByIntent(intent: Intent?): Boolean =
            intent?.getBooleanExtra(EXTRA_USB_TETHER, false) == true

        internal fun isAuthorizedPeerUid(uid: Int): Boolean =
            uid == Process.SHELL_UID || uid == Process.ROOT_UID
    }
}
