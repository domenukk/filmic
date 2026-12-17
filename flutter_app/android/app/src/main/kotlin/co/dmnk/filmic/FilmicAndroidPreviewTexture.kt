package co.dmnk.filmic

import android.app.Activity
import android.os.Looper
import android.util.Log
import android.util.Size
import android.view.Surface
import io.flutter.view.TextureRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * Strongly-typed wire values for [CameraKey.PREVIEW_RENDER_MODE] shared between Dart and Android.
 */
internal enum class PreviewRenderModeWire(val wire: String) {
    ENGINE_FRAME_STREAM("engineFrameStream"),
    FLUTTER_TEXTURE("flutterTexture");

    companion object {
        fun fromWireOrDefault(raw: String?): PreviewRenderModeWire =
            entries.firstOrNull { it.wire == raw } ?: ENGINE_FRAME_STREAM
    }
}

/**
 * Snapshot of a registered zero-copy Android Flutter preview texture and its active [Surface].
 */
internal data class RegisteredPreviewTexture(
    val textureId: Long,
    val surface: Surface,
    val width: Int,
    val height: Int,
)

/**
 * Minimal abstraction over Flutter's [TextureRegistry.SurfaceProducer] so lifecycle transitions,
 * resize updates, surface cleanup callbacks, and error fallbacks can be unit-tested on the JVM
 * without a running Android renderer.
 */
internal interface PreviewTextureSurfaceHandle {
    val textureId: Long
    val surface: Surface?
    fun setSize(width: Int, height: Int)
    fun setLifecycleCallbacks(onCleanup: () -> Unit, onAvailable: () -> Unit)
    fun release()
}

internal fun interface PreviewTextureFactory {
    fun create(): PreviewTextureSurfaceHandle?
}

private class FlutterSurfaceProducerHandle(
    private val producer: TextureRegistry.SurfaceProducer,
) : PreviewTextureSurfaceHandle {
    override val textureId: Long
        get() = producer.id()

    override val surface: Surface?
        get() = runCatching { producer.surface }
            .onFailure { err -> Log.d(SURFACE_HANDLE_TAG, "SurfaceProducer.surface unavailable: ${err.message}", err) }
            .getOrNull()

    private companion object {
        const val SURFACE_HANDLE_TAG = "FilmicAndroidTexture"
    }

    override fun setSize(width: Int, height: Int) {
        producer.setSize(width, height)
    }

    override fun setLifecycleCallbacks(onCleanup: () -> Unit, onAvailable: () -> Unit) {
        producer.setCallback(
            object : TextureRegistry.SurfaceProducer.Callback {
                override fun onSurfaceCleanup() {
                    onCleanup()
                }

                override fun onSurfaceAvailable() {
                    onAvailable()
                }
            },
        )
    }

    override fun release() {
        producer.setCallback(null)
        producer.release()
    }
}

/**
 * Thread-safe zero-copy Android `FlutterTexture` host backed by Flutter's
 * [TextureRegistry.SurfaceProducer] (`SurfaceTexture` / Impeller Vulkan external image).
 *
 * Mirrors iOS/macOS `FilmicMetalPreviewTexture`: registration and teardown are serialized under
 * [lock], texture IDs are only exposed while the producer and its [Surface] are genuinely alive,
 * and registration failure cleanly unregisters and lets callers fall back to `engineFrameStream`.
 */
internal class FilmicAndroidPreviewTexture(
    private val factory: PreviewTextureFactory?,
    private val runOnMainThreadSync: ((() -> Unit) -> Boolean)? = null,
    private val beforeSurfaceRelease: (() -> Unit)? = null,
    private val beforeSurfaceResize: (() -> Unit)? = null,
    private val onSurfaceCleanedUp: (() -> Unit)? = null,
    private val onSurfaceRestored: (() -> Unit)? = null,
) {
    constructor(
        activity: Activity,
        textureRegistry: TextureRegistry?,
        beforeSurfaceRelease: (() -> Unit)? = null,
        beforeSurfaceResize: (() -> Unit)? = null,
        onSurfaceCleanedUp: (() -> Unit)? = null,
        onSurfaceRestored: (() -> Unit)? = null,
    ) : this(
        factory = textureRegistry?.let { registry ->
            PreviewTextureFactory {
                FlutterSurfaceProducerHandle(registry.createSurfaceProducer())
            }
        },
        runOnMainThreadSync = { action -> runOnActivityUiThreadSync(activity, action) },
        beforeSurfaceRelease = beforeSurfaceRelease,
        beforeSurfaceResize = beforeSurfaceResize,
        onSurfaceCleanedUp = onSurfaceCleanedUp,
        onSurfaceRestored = onSurfaceRestored,
    )

    private val lock = Any()
    private var handle: PreviewTextureSurfaceHandle? = null
    private var registeredId: Long? = null
    private var currentWidth: Int = 0
    private var currentHeight: Int = 0
    private var surfaceAvailable: Boolean = false
    @Volatile
    private var activeTextureIdSnapshot: Long? = null
    @Volatile
    private var activeHandleSnapshot: PreviewTextureSurfaceHandle? = null
    @Volatile
    private var surfaceAvailableSnapshot: Boolean = false

    val isRegistered: Boolean
        get() = activeTextureIdSnapshot != null && activeHandleSnapshot != null

    val textureId: Long?
        get() = activeTextureIdSnapshot

    internal val currentSize: Size?
        get() = currentDimensions?.let { (w, h) -> Size(w, h) }

    internal val currentDimensions: Pair<Int, Int>?
        get() = synchronized(lock) {
            if (registeredId != null && surfaceAvailable && currentWidth > 0 && currentHeight > 0) {
                currentWidth to currentHeight
            } else {
                null
            }
        }

    fun activeSurface(): Surface? =
        if (surfaceAvailableSnapshot) activeHandleSnapshot?.surface else null

    /**
     * Registers (or resizes) a zero-copy `SurfaceProducer` at [size]. Returns `null` when no
     * [TextureRegistry] is bound, [size] is invalid, or the renderer fails to provide a [Surface].
     */
    fun registerOrResize(size: Size): RegisteredPreviewTexture? =
        registerOrResize(size.width, size.height)

    fun registerOrResize(width: Int, height: Int): RegisteredPreviewTexture? {
        if (width <= 0 || height <= 0) {
            Log.w(TAG, "Ignoring non-positive preview texture size ${width}x$height")
            return null
        }
        val activeFactory = factory ?: return null
        val existingHandleAndResize = synchronized(lock) {
            val current = handle
            val tid = registeredId
            if (current != null && tid != null && surfaceAvailable) {
                val surface = current.surface
                if (surface != null) {
                    val needsResize = currentWidth != width || currentHeight != height
                    Triple(current, tid, needsResize)
                } else {
                    null
                }
            } else {
                null
            }
        }
        if (existingHandleAndResize != null) {
            val (current, tid, needsResize) = existingHandleAndResize
            var resizeSucceeded = true
            if (needsResize) {
                (beforeSurfaceResize ?: beforeSurfaceRelease)?.invoke()
                val stillCurrentBeforeResize = synchronized(lock) {
                    handle === current && surfaceAvailable
                }
                if (!stillCurrentBeforeResize) {
                    resizeSucceeded = false
                } else {
                    val resizeErrorRef = AtomicReference<Throwable?>(null)
                    val resizedOnMain = invokeOnMainSync {
                        try {
                            current.setSize(width, height)
                        } catch (err: Throwable) {
                            resizeErrorRef.set(err)
                        }
                    }
                    if (!resizedOnMain) {
                        Log.w(TAG, "Timed out resizing SurfaceProducer $tid on main thread; recreating")
                        resizeSucceeded = false
                    } else {
                        val resizeErr = resizeErrorRef.get()
                        if (resizeErr != null) {
                            Log.w(TAG, "Failed to resize SurfaceProducer $tid: ${resizeErr.message}")
                            resizeSucceeded = false
                        } else {
                            synchronized(lock) {
                                if (handle === current && surfaceAvailable) {
                                    currentWidth = width
                                    currentHeight = height
                                } else {
                                    resizeSucceeded = false
                                }
                            }
                        }
                    }
                }
            }
            if (resizeSucceeded) {
                val liveSurface = synchronized(lock) {
                    if (handle === current && surfaceAvailable) current.surface else null
                }
                if (liveSurface != null) {
                    return RegisteredPreviewTexture(tid, liveSurface, width, height)
                }
            }
        }

        unregister()

        val createdRef = AtomicReference<PreviewTextureSurfaceHandle?>(null)
        val createErrorRef = AtomicReference<Throwable?>(null)
        val createdOnMain = invokeOnMainSync {
            try {
                val created = activeFactory.create()
                if (created != null) {
                    created.setSize(width, height)
                    createdRef.set(created)
                }
            } catch (err: Throwable) {
                createErrorRef.set(err)
            }
        }
        if (!createdOnMain) {
            Log.w(TAG, "Timed out creating SurfaceProducer on main thread; falling back to engineFrameStream")
            return null
        }
        createErrorRef.get()?.let { err ->
            Log.w(TAG, "SurfaceProducer creation failed: ${err.message}", err)
            return null
        }
        val created = createdRef.get() ?: return null
        val tid = created.textureId
        val surface = created.surface
        if (tid < MIN_VALID_TEXTURE_ID || surface == null) {
            Log.w(TAG, "SurfaceProducer returned invalid textureId=$tid or null surface; releasing")
            releaseHandleSafely(created)
            return null
        }

        created.setLifecycleCallbacks(
            onCleanup = {
                var wasCurrent = false
                synchronized(lock) {
                    if (handle === created) {
                        surfaceAvailable = false
                        surfaceAvailableSnapshot = false
                        wasCurrent = true
                    }
                }
                if (wasCurrent) {
                    beforeSurfaceRelease?.invoke()
                    onSurfaceCleanedUp?.invoke()
                }
            },
            onAvailable = {
                var wasCurrent = false
                synchronized(lock) {
                    if (handle === created) {
                        surfaceAvailable = true
                        surfaceAvailableSnapshot = true
                        wasCurrent = true
                    }
                }
                if (wasCurrent) {
                    onSurfaceRestored?.invoke()
                }
            },
        )

        synchronized(lock) {
            handle = created
            registeredId = tid
            currentWidth = width
            currentHeight = height
            surfaceAvailable = true
            activeHandleSnapshot = created
            activeTextureIdSnapshot = tid
            surfaceAvailableSnapshot = true
        }
        return RegisteredPreviewTexture(tid, surface, width, height)
    }

    /**
     * Releases any active `SurfaceProducer` and clears [textureId] / [activeSurface]. Safe to call
     * repeatedly from any thread.
     */
    fun unregister() {
        val toRelease = synchronized(lock) {
            val prev = handle
            handle = null
            registeredId = null
            currentWidth = 0
            currentHeight = 0
            surfaceAvailable = false
            activeHandleSnapshot = null
            activeTextureIdSnapshot = null
            surfaceAvailableSnapshot = false
            prev
        } ?: return
        beforeSurfaceRelease?.invoke()
        releaseHandleSafely(toRelease)
    }

    private fun releaseHandleSafely(target: PreviewTextureSurfaceHandle) {
        val ran = invokeOnMainSync {
            runCatching { target.release() }
                .onFailure { err -> Log.w(TAG, "SurfaceProducer release failed: ${err.message}") }
        }
        if (!ran) {
            runCatching { target.release() }
                .onFailure { err -> Log.w(TAG, "Fallback SurfaceProducer release failed: ${err.message}") }
        }
    }

    private fun invokeOnMainSync(action: () -> Unit): Boolean {
        val runner = runOnMainThreadSync
        if (runner != null) {
            return runner(action)
        }
        action()
        return true
    }

    companion object {
        private const val TAG = "FilmicAndroidTexture"
        private const val MIN_VALID_TEXTURE_ID = 0L
        private const val UI_THREAD_TIMEOUT_MS = 1_500L

        internal fun buildStartLiveStreamPayload(
            started: Boolean,
            registered: RegisteredPreviewTexture?,
        ): Map<String, Any?> = if (started && registered != null) {
            mapOf(
                CameraKey.STARTED to true,
                CameraKey.PREVIEW_TEXTURE_ID to registered.textureId,
                CameraKey.PREVIEW_TEXTURE_WIDTH to registered.width,
                CameraKey.PREVIEW_TEXTURE_HEIGHT to registered.height,
                CameraKey.PREVIEW_RENDER_MODE to PreviewRenderModeWire.FLUTTER_TEXTURE.wire,
            )
        } else {
            mapOf(
                CameraKey.STARTED to started,
                CameraKey.PREVIEW_TEXTURE_ID to null,
                CameraKey.PREVIEW_TEXTURE_WIDTH to null,
                CameraKey.PREVIEW_TEXTURE_HEIGHT to null,
                CameraKey.PREVIEW_RENDER_MODE to PreviewRenderModeWire.ENGINE_FRAME_STREAM.wire,
            )
        }

        internal fun buildPreviewTextureChangedPayload(
            renderMode: PreviewRenderModeWire,
            textureId: Long?,
            width: Int?,
            height: Int?,
        ): Map<String, Any?> = mapOf(
            CameraKey.PREVIEW_RENDER_MODE to renderMode.wire,
            CameraKey.PREVIEW_TEXTURE_ID to textureId,
            CameraKey.PREVIEW_TEXTURE_WIDTH to width,
            CameraKey.PREVIEW_TEXTURE_HEIGHT to height,
        )

        private fun runOnActivityUiThreadSync(activity: Activity, action: () -> Unit): Boolean {
            val mainLooper = runCatching { Looper.getMainLooper() }
                .onFailure { err -> Log.d(TAG, "Main looper lookup unavailable: ${err.message}", err) }
                .getOrNull()
            if (mainLooper != null && Looper.myLooper() === mainLooper) {
                action()
                return true
            }
            val latch = CountDownLatch(1)
            activity.runOnUiThread {
                try {
                    action()
                } finally {
                    latch.countDown()
                }
            }
            return try {
                latch.await(UI_THREAD_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
                false
            }
        }
    }
}
