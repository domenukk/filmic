package co.dmnk.filmic

import android.media.AudioRecord
import android.media.Image
import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import androidx.annotation.RequiresApi
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.roundToInt

/**
 * Android hardware video & 10-bit HLG10 recording session (`S7` & `S7b`).
 *
 * - **Hardware-Surface 10-bit HLG (`DynamicRangeProfiles.HLG10`, API 33+):** Camera2 streams true
 *   10-bit BT.2020 HLG frames directly into a `MediaCodec` `COLOR_FormatSurface` HEVC Main10
 *   encoder over hardware Gralloc/DMA-BUF (alongside either a `STANDARD` YUV or a 10-bit
 *   `YCBCR_P010` preview reader depending on HAL dynamic-range constraints).
 * - **Honest 8-bit BT.709 CPU-staged SDR (and fallback):** Camera `YUV_420_888` frames are staged
 *   upright in Rust and encoded cleanly as 8-bit BT.709 SDR (never inflated via `<< 2` as fake
 *   10-bit Log), supporting live front/back camera switching and mid-clip RAW still capture.
 * - **Sample-accurate AAC audio:** Anchored to the exact same `elapsedRealtimeNanos` start time as
 *   video frames via [AudioPresentationClock], with clean `BUFFER_FLAG_END_OF_STREAM` drain on stop.
 */
class VideoRecordingSession(
    cacheRootDir: File,
    /** App-private storage root a requested clip folder must lie in. */
    private val appStorageRoot: File,
) {
    private val cacheDirectory = File(cacheRootDir, CAPTURE_SUBDIR).apply { mkdirs() }
    private val videoEncodeExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, VIDEO_ENCODE_THREAD_NAME).apply { isDaemon = true }
    }

    @Volatile
    private var activeRecording: ActiveRecordingState? = null

    val isRecording: Boolean
        get() = activeRecording != null

    /** `true` while an active recording is fed directly from a Camera2 hardware [Surface]. */
    val isSurfaceRecording: Boolean
        get() = activeRecording?.inputSurface != null

    /** Frame rate of the active recording, or `null` when idle. */
    val activeFps: Int?
        get() = activeRecording?.fps

    /** Stabilization preference of the active recording, or `null` when idle / default. */
    val activeStabilizationMode: VideoStabilizationModeWire?
        get() = activeRecording?.stabilizationMode

    /** Explicit locked exposure duration (ns) of the active recording, or `null` when Auto. */
    val activeLockedExposureTimeNs: Long?
        get() = activeRecording?.lockedExposureTimeNs

    /** Where and how the camera frame of [selection] must be staged for the active recording. */
    data class VideoStageTarget(val width: Int, val height: Int, val transform: VideoStageTransform)

    /** Honest CPU-staged recording bit-depth & log-source outcome. */
    internal data class CpuStagedRecordingProfile(
        val is10BitLog: Boolean,
        val logSource: String,
    )

    fun activeStageTarget(selection: CameraSelection): VideoStageTarget? {
        val state = activeRecording ?: return null
        if (!state.running.get() || state.inputSurface != null) {
            return null
        }
        return VideoStageTarget(
            width = state.encodeWidth,
            height = state.encodeHeight,
            transform = VideoFrameGeometry.stageTransform(
                sensorOrientationDegrees = selection.sensorOrientationDegrees,
                facing = selection.lensFacing,
                deviceOrientationDegrees = state.orientationDegrees,
            ),
        )
    }

    internal class PosterFrameRgb(
        val width: Int,
        val height: Int,
        val rgbBytes: ByteArray,
    )

    /** Snapshot of the live recording's allocated disk paths and container geometry for crash-safe WAL. */
    internal data class ActiveRecordingMetadata(
        val videoFilePath: String,
        val xmpSidecarPath: String?,
        val width: Int,
        val height: Int,
        val fps: Int,
        val orientationDegrees: Int,
        val record10BitLog: Boolean,
        val logSource: String,
    )

    internal fun activeRecordingMetadata(): ActiveRecordingMetadata? {
        val state = activeRecording ?: return null
        return ActiveRecordingMetadata(
            videoFilePath = state.videoFile.absolutePath,
            xmpSidecarPath = state.xmpSidecarFile?.absolutePath,
            width = state.width,
            height = state.height,
            fps = state.fps,
            orientationDegrees = state.orientationDegrees,
            record10BitLog = state.record10BitLog,
            logSource = state.logSource,
        )
    }

    internal data class HardwareEncoderSetup(
        val codec: MediaCodec?,
        val surface: Surface?,
        val muxer: VideoRecordingMuxer?,
        val audio: AudioRecord?,
        val audioCodec: MediaCodec? = null,
        val audioTrackFormat: MediaFormat? = null,
    )

    internal class ActiveRecordingState(
        val width: Int,
        val height: Int,
        val encodeWidth: Int,
        val encodeHeight: Int,
        val fps: Int,
        val stabilizationMode: VideoStabilizationModeWire? = null,
        val lockedExposureTimeNs: Long? = null,
        val orientationDegrees: Int,
        val record10BitLog: Boolean,
        val logSource: String,
        val recipeJson: String?,
        val gradeParams: VideoArtifactBuilder.RecipeGradeParams,
        val videoFile: File,
        val xmpSidecarFile: File?,
        val videoCodec: MediaCodec?,
        val inputSurface: Surface?,
        val muxer: VideoRecordingMuxer?,
        var audioRecord: AudioRecord?,
        var audioCodec: MediaCodec? = null,
        var audioTrackFormat: MediaFormat? = null,
        @Volatile var startedElapsedMs: Long,
        @Volatile var startedElapsedNanos: Long = 0L,
        val hasRealtimeSensorTimestamps: Boolean = false,
        val droppedFrames: AtomicInteger = AtomicInteger(0),
        val encodedFrames: AtomicInteger = AtomicInteger(0),
        val running: AtomicBoolean = AtomicBoolean(true),
        val encodeInFlight: AtomicBoolean = AtomicBoolean(false),
        val firstPosterRgb: AtomicReference<PosterFrameRgb?> = AtomicReference(null),
        val latestPosterRgb: AtomicReference<PosterFrameRgb?> = AtomicReference(null),
        val codecLock: Any = Any(),
        val audioCodecLock: Any = Any(),
        val muxerLock: Any = Any(),
        @Volatile var muxerTrackIndex: Int = -1,
        @Volatile var audioMuxerTrackIndex: Int = -1,
        @Volatile var muxerStarted: Boolean = false,
        val muxerError: AtomicReference<Throwable?> = AtomicReference(null),
        @Volatile var firstMuxedVideoPtsUs: Long = -1L,
        @Volatile var lastMuxedVideoPtsUs: Long = -1L,
        var lastPtsUs: Long = -1L,
        var surfaceBasePtsUs: Long = Hlg10SurfaceRecording.NO_BASE_PTS_US,
        val paused: AtomicBoolean = AtomicBoolean(false),
        @Volatile var pauseStartedElapsedNanos: Long = NO_CAPTURE_NANOS,
        val totalPausedDurationUs: AtomicLong = AtomicLong(0L),
        val initialSurfacePlan: Hlg10SurfaceRecording.Hlg10SurfacePlan? = null,
        @Volatile var pendingSurfaceSwitchAfterRawUs: Long = Hlg10SurfaceRecording.NO_SWITCH_FENCE_RAW_US,
        @Volatile var pendingSurfaceExtraRotationDeg: Int = 0,
        val surfaceRotationSpans: java.util.concurrent.CopyOnWriteArrayList<Hlg10SurfaceRecording.RotationSpan> =
            java.util.concurrent.CopyOnWriteArrayList(),
        var lastAudioPtsUs: Long = -1L,
        var lastMuxedAudioPtsUs: Long = -1L,
        var audioClock: AudioPresentationClock? = null,
        var audioThread: Thread? = null,
        val clock: VideoPresentationClock? = null,
        val latestStagedCaptureNanos: AtomicLong = AtomicLong(NO_CAPTURE_NANOS),
        val lastEncodedStagedNanos: AtomicLong = AtomicLong(NO_CAPTURE_NANOS),
        val stats: RecordingStats = RecordingStats(),
    )

    /** Throughput counters of one live recording. */
    internal class RecordingStats {
        val stagedFrames = AtomicInteger(0)
        private val encodeCount = AtomicInteger(0)
        private val encodeNanosTotal = AtomicLong(0L)
        private val encodeNanosMax = AtomicLong(0L)
        private val pixelNanosTotal = AtomicLong(0L)
        private val pixelCount = AtomicInteger(0)
        @Volatile private var lastLogElapsedMs = 0L

        fun recordEncode(elapsedNanos: Long) {
            encodeCount.incrementAndGet()
            encodeNanosTotal.addAndGet(elapsedNanos)
            encodeNanosMax.accumulateAndGet(elapsedNanos, ::maxOf)
        }

        fun recordPixelWork(elapsedNanos: Long) {
            pixelCount.incrementAndGet()
            pixelNanosTotal.addAndGet(elapsedNanos)
        }

        fun replacedFrames(encodedFrames: Int): Int =
            (stagedFrames.get() - encodedFrames).coerceAtLeast(0)

        fun summary(state: ActiveRecordingState, elapsedMs: Long): String {
            val encoded = state.encodedFrames.get()
            val fps = if (elapsedMs > 0) encoded * MILLIS_PER_SECOND.toDouble() / elapsedMs else 0.0
            if (state.inputSurface != null) {
                val modeLabel = if (state.record10BitLog) {
                    Hlg10SurfaceRecording.MODE_SURFACE_HLG10
                } else {
                    Hlg10SurfaceRecording.MODE_SURFACE_SDR
                }
                return "mode=$modeLabel encoded=$encoded fps=${"%.1f".format(fps)} " +
                    "(target ${state.fps}) sensor=${state.encodeWidth}x${state.encodeHeight} " +
                    "upright=${state.width}x${state.height}"
            }
            val count = encodeCount.get().coerceAtLeast(1)
            val avgMs = encodeNanosTotal.get().toDouble() / count / NANOS_PER_MILLI
            val maxMs = encodeNanosMax.get().toDouble() / NANOS_PER_MILLI
            val pixelMs = pixelNanosTotal.get().toDouble() / pixelCount.get().coerceAtLeast(1) / NANOS_PER_MILLI
            return "staged=${stagedFrames.get()} encoded=$encoded replaced=${replacedFrames(encoded)} " +
                "codecDrops=${state.droppedFrames.get()} encodeAvg=${"%.1f".format(avgMs)}ms " +
                "encodeMax=${"%.1f".format(maxMs)}ms pixels=${"%.1f".format(pixelMs)}ms " +
                "fps=${"%.1f".format(fps)} (target ${state.fps}) ${state.encodeWidth}x${state.encodeHeight}"
        }

        fun maybeLog(state: ActiveRecordingState) {
            val now = SystemClock.elapsedRealtime()
            if (now - lastLogElapsedMs < STATS_LOG_INTERVAL_MS) return
            lastLogElapsedMs = now
            Log.i(TAG, "FilmicVideoRecStats: ${summary(state, now - state.startedElapsedMs)}")
        }
    }

    /**
     * Prepares a zero-copy Camera2 8-bit BT.709 SDR `COLOR_FormatSurface` encoder + `MediaMuxer`
     * + companion `.xmp` recipe sidecar (`mode=surface-sdr`). Returns `null` when unavailable or
     * rejected so caller falls back cleanly to CPU-staged [startRecording].
     */
    internal fun prepareSdrSurfaceRecording(
        selection: CameraSelection,
        width: Int,
        height: Int,
        fps: Int,
        orientationDegrees: Int,
        recipeJson: String?,
        outputDirectory: String? = null,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
        gpsLocation: VideoGpsLocation? = null,
    ): Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>? {
        if (Build.VERSION.SDK_INT < Hlg10SurfaceRecording.API_LEVEL_SDR_SURFACE) {
            return null
        }
        val deviceOrientation = VideoFrameGeometry.snapToQuarterTurn(orientationDegrees)
        val plan = Hlg10SurfaceRecording.resolveSdrSurfacePlan(
            selection = selection,
            requestedWidth = width,
            requestedHeight = height,
            fps = fps,
            deviceOrientationDegrees = deviceOrientation,
        ) ?: return null
        val effectiveRecipeJson = Hlg10SurfaceRecording.resolveEffectiveRecipeJson(recipeJson)
        return allocatePreparedSurfaceState(
            selection = selection,
            plan = plan.copy(is10BitLog = false),
            deviceOrientation = deviceOrientation,
            is10BitLog = false,
            effectiveLog = LogSourceWire.NONE.wire,
            effectiveRecipeJson = effectiveRecipeJson,
            sidecarRecipeArg = effectiveRecipeJson,
            outputDirectory = outputDirectory,
            stabilizationMode = stabilizationMode,
            lockedExposureTimeNs = lockedExposureTimeNs,
            gpsLocation = gpsLocation,
        )
    }

    /**
     * Prepares a zero-copy Camera2 `HLG10` `Surface` encoder + `MediaMuxer` (`S7b`).
     * Returns `null` when unavailable so caller falls back cleanly to honest 8-bit [startRecording].
     */
    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    internal fun prepareHlg10SurfaceRecording(
        selection: CameraSelection,
        width: Int,
        height: Int,
        fps: Int,
        orientationDegrees: Int,
        logSource: String,
        recipeJson: String?,
        outputDirectory: String? = null,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
        gpsLocation: VideoGpsLocation? = null,
    ): Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>? {
        val effectiveLog = validate10BitLog(selection, logSource)
        if (!Hlg10SurfaceRecording.canUseHlg10Surface(
                sdkInt = Build.VERSION.SDK_INT,
                record10BitLog = true,
                effectiveLogSource = effectiveLog,
                supportedLogSource = selection.supportedLogSource,
                supports10BitHdrEncode = selection.supports10BitHdrEncode,
            )
        ) {
            return null
        }
        val deviceOrientation = VideoFrameGeometry.snapToQuarterTurn(orientationDegrees)
        val plan = Hlg10SurfaceRecording.resolveSurfacePlan(
            selection = selection,
            requestedWidth = width,
            requestedHeight = height,
            fps = fps,
            deviceOrientationDegrees = deviceOrientation,
        ) ?: return null
        val effectiveRecipeJson = Hlg10SurfaceRecording.resolveEffectiveRecipeJson(recipeJson)
        return allocatePreparedSurfaceState(
            selection = selection,
            plan = plan.copy(is10BitLog = true),
            deviceOrientation = deviceOrientation,
            is10BitLog = true,
            effectiveLog = effectiveLog,
            effectiveRecipeJson = effectiveRecipeJson,
            sidecarRecipeArg = recipeJson,
            outputDirectory = outputDirectory,
            stabilizationMode = stabilizationMode,
            lockedExposureTimeNs = lockedExposureTimeNs,
            gpsLocation = gpsLocation,
        )
    }

    private fun allocatePreparedSurfaceState(
        selection: CameraSelection,
        plan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        deviceOrientation: Int,
        is10BitLog: Boolean,
        effectiveLog: String,
        effectiveRecipeJson: String,
        sidecarRecipeArg: String?,
        outputDirectory: String?,
        stabilizationMode: VideoStabilizationModeWire?,
        lockedExposureTimeNs: Long?,
        gpsLocation: VideoGpsLocation?,
    ): Pair<Surface, Hlg10SurfaceRecording.Hlg10SurfacePlan>? {
        stopActiveSilently()
        cacheDirectory.mkdirs()
        val clipDirectory = ClipDirectory.resolve(outputDirectory, cacheDirectory, appStorageRoot)
        VideoStorageGuard.ensureRecordingSpace(clipDirectory)
        val (videoFile, xmpFile) = VideoEncoderConfigurator.createVideoArtifactFiles(
            directory = clipDirectory,
            timestamp = System.currentTimeMillis(),
            isTrue10BitLog = is10BitLog,
            recipeJson = sidecarRecipeArg,
        )

        var codec: MediaCodec? = null
        var surface: Surface? = null
        var muxer: VideoRecordingMuxer? = null
        try {
            val pair = Hlg10SurfaceRecording.createSurfaceEncoder(plan)
            codec = pair.first
            surface = pair.second
            val resolvedMime = runCatching { codec.codecInfo.supportedTypes.firstOrNull() }
                .onFailure { err -> Log.w(TAG, "Resolved encoder MIME query failed: ${err.message}", err) }
                .getOrNull()
            val activePlan = if (!is10BitLog && !resolvedMime.isNullOrBlank()) {
                plan.copy(codecMime = resolvedMime)
            } else {
                plan
            }
            muxer = VideoEncoderConfigurator.createRecordingMuxer(
                videoFile = videoFile,
                orientationDegrees = activePlan.muxerRotationDegrees,
                muxerKind = RecordingMuxerKind.FRAGMENTED_MP4,
            )
            Hlg10SurfaceRecording.applyMuxerLocationIfValid(
                muxer, gpsLocation?.latitudeDeg, gpsLocation?.longitudeDeg,
            )
            xmpFile?.writeText(
                VideoArtifactBuilder.buildXmpSidecarXml(
                    recipeJson = effectiveRecipeJson,
                    logSource = effectiveLog,
                    width = activePlan.uprightSize.width,
                    height = activePlan.uprightSize.height,
                    fps = activePlan.fps,
                ),
            )
            val nowElapsedMs = SystemClock.elapsedRealtime()
            val nowElapsedNanos = SystemClock.elapsedRealtimeNanos()
            val state = ActiveRecordingState(
                width = activePlan.uprightSize.width,
                height = activePlan.uprightSize.height,
                encodeWidth = activePlan.sensorSize.width,
                encodeHeight = activePlan.sensorSize.height,
                fps = activePlan.fps,
                stabilizationMode = stabilizationMode,
                lockedExposureTimeNs = lockedExposureTimeNs,
                orientationDegrees = deviceOrientation,
                record10BitLog = is10BitLog,
                logSource = effectiveLog,
                recipeJson = effectiveRecipeJson,
                gradeParams = VideoArtifactBuilder.parseRecipeGradeParams(effectiveRecipeJson),
                videoFile = videoFile,
                xmpSidecarFile = xmpFile,
                videoCodec = codec,
                inputSurface = surface,
                muxer = muxer,
                audioRecord = null,
                startedElapsedMs = nowElapsedMs,
                startedElapsedNanos = nowElapsedNanos,
                hasRealtimeSensorTimestamps = selection.hasRealtimeSensorTimestamps,
                initialSurfacePlan = activePlan,
            )
            activeRecording = state
            FilmicNativePreviewBridge.setVideoRecordingActive(true)
            return surface to activePlan
        } catch (err: Exception) {
            Log.w(
                TAG,
                "${plan.telemetryMode} prep failed; falling back to CPU-staged 8-bit SDR: ${err.message}",
                err,
            )
            VideoEncoderConfigurator.releaseEncoderAndAudioHandles(
                null, null, codec, surface, muxer, suffix = " on surface-prep abort",
            )
            runCatching { videoFile.delete() }.onFailure { Log.d(TAG, "Video delete ignored: ${it.message}") }
            runCatching { xmpFile?.delete() }.onFailure { Log.d(TAG, "XMP delete ignored: ${it.message}") }
            return null
        }
    }

    /** Starts the sample-accurate audio loop and hardware Surface encoder drain once Camera2 streams. */
    internal fun activateSurfaceRecording(
        enableAudio: Boolean,
        unprocessedAudio: Boolean = false,
    ) {
        val state = activeRecording ?: return
        val codec = state.videoCodec ?: return
        if (state.inputSurface == null) return

        val audioPipe = if (enableAudio) {
            VideoRecordingAudio.tryCreateAudioPipeline(unprocessedAudio = unprocessedAudio)
        } else {
            null
        }
        val originNanos = SystemClock.elapsedRealtimeNanos()
        state.startedElapsedMs = SystemClock.elapsedRealtime()
        state.startedElapsedNanos = originNanos
        if (audioPipe != null) {
            state.audioRecord = audioPipe.first
            state.audioCodec = audioPipe.second
            state.audioTrackFormat = audioPipe.third
            state.audioClock = AudioPresentationClock(originNanos)
            state.audioThread = VideoRecordingAudio.startAudioRecordLoop(state, audioPipe.first, audioPipe.second)
        }
        val modeLabel = state.initialSurfacePlan?.telemetryMode ?: Hlg10SurfaceRecording.MODE_SURFACE_SDR
        Log.i(
            TAG,
            "FilmicSurfaceRec($modeLabel): armed ${state.encodeWidth}x${state.encodeHeight}@${state.fps}fps " +
                "(upright ${state.width}x${state.height}, device=${state.orientationDegrees}°)",
        )
        try {
            videoEncodeExecutor.execute { VideoRecordingCodec.drainSurfaceEncoderLoop(state, codec) }
        } catch (err: RejectedExecutionException) {
            state.running.set(false)
            Log.w(TAG, "Video encode executor rejected surface drain (shutting down): ${err.message}")
            throw CameraPluginException.NotActive("Video recording session is shutting down", err)
        }
    }

    internal fun activateHlg10SurfaceRecording(
        enableAudio: Boolean,
        unprocessedAudio: Boolean = false,
    ) = activateSurfaceRecording(enableAudio = enableAudio, unprocessedAudio = unprocessedAudio)

    /** Pauses or resumes hardware Surface input gating while keeping elapsed PTS gap-free. */
    internal fun setSurfaceRecordingPaused(paused: Boolean): Boolean {
        val state = activeRecording ?: return false
        val codec = state.videoCodec ?: return false
        if (state.inputSurface == null || !state.running.get()) return false
        if (paused) {
            if (!state.paused.compareAndSet(false, true)) return true
            state.pauseStartedElapsedNanos = SystemClock.elapsedRealtimeNanos()
            val params = android.os.Bundle().apply {
                putInt(MediaCodec.PARAMETER_KEY_SUSPEND, 1)
            }
            runCatching { codec.setParameters(params) }
                .onFailure { err -> Log.w(TAG, "Surface encoder suspend parameter failed: ${err.message}") }
        } else {
            if (!state.paused.compareAndSet(true, false)) return true
            val pausedStart = state.pauseStartedElapsedNanos
            state.pauseStartedElapsedNanos = NO_CAPTURE_NANOS
            if (pausedStart != NO_CAPTURE_NANOS) {
                val deltaUs = ((SystemClock.elapsedRealtimeNanos() - pausedStart).coerceAtLeast(0L)) /
                    VideoRecordingCodec.NANOS_PER_MICRO
                state.totalPausedDurationUs.addAndGet(deltaUs)
            }
            val params = android.os.Bundle().apply {
                putInt(MediaCodec.PARAMETER_KEY_SUSPEND, 0)
            }
            runCatching { codec.setParameters(params) }
                .onFailure { err -> Log.w(TAG, "Surface encoder resume parameter failed: ${err.message}") }
        }
        return true
    }

    /** True when [targetSelection] can hot-swap onto the active hardware `MediaCodec` `Surface`. */
    internal fun canSwitchSurfaceCamera(targetSelection: CameraSelection): Boolean {
        val state = activeRecording ?: return false
        val surface = state.inputSurface ?: return false
        val initialPlan = state.initialSurfacePlan ?: return false
        if (initialPlan.is10BitLog && Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return false
        if (!state.running.get() || !surface.isValid) return false
        return Hlg10SurfaceRecording.resolveCompatibleSwitchPlan(
            activePlan = initialPlan,
            activeHasRealtimeTimestamps = state.hasRealtimeSensorTimestamps,
            targetSelection = targetSelection,
            deviceOrientationDegrees = state.orientationDegrees,
        ) != null
    }

    internal fun canSwitchHlg10Camera(targetSelection: CameraSelection): Boolean =
        canSwitchSurfaceCamera(targetSelection)

    internal data class Hlg10CameraSwitchSpec(
        val surface: Surface,
        val targetPlan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        val extraRotationDegrees: Int,
        val initialPlan: Hlg10SurfaceRecording.Hlg10SurfacePlan,
        val deviceOrientationDegrees: Int,
    )

    /**
     * Validates a mid-recording rear↔front switch on the active persistent hardware `Surface`
     * (both 10-bit HLG10 and 8-bit BT.709 SDR) without moving the timestamp fence yet; call
     * [armHlg10CameraSwitchFence] once the outgoing `CameraDevice` is closed.
     */
    internal fun resolveSurfaceCameraSwitch(targetSelection: CameraSelection): Hlg10CameraSwitchSpec? {
        val state = activeRecording ?: return null
        val surface = state.inputSurface ?: return null
        val initialPlan = state.initialSurfacePlan ?: return null
        if (initialPlan.is10BitLog && Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return null
        if (!state.running.get() || !surface.isValid) return null
        val targetPlan = Hlg10SurfaceRecording.resolveCompatibleSwitchPlan(
            activePlan = initialPlan,
            activeHasRealtimeTimestamps = state.hasRealtimeSensorTimestamps,
            targetSelection = targetSelection,
            deviceOrientationDegrees = state.orientationDegrees,
        ) ?: return null
        val extraRotation = Hlg10SurfaceRecording.computeExtraRotationDegrees(
            initialMuxerRotation = initialPlan.muxerRotationDegrees,
            targetMuxerRotation = targetPlan.muxerRotationDegrees,
        )
        return Hlg10CameraSwitchSpec(
            surface = surface,
            targetPlan = targetPlan,
            extraRotationDegrees = extraRotation,
            initialPlan = initialPlan,
            deviceOrientationDegrees = state.orientationDegrees,
        )
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    internal fun resolveHlg10CameraSwitch(targetSelection: CameraSelection): Hlg10CameraSwitchSpec? =
        resolveSurfaceCameraSwitch(targetSelection)

    /** Latches the exact `elapsedRealtime` sensor-timestamp fence after the outgoing device closes. */
    internal fun armHlg10CameraSwitchFence(extraRotationDegrees: Int) {
        val state = activeRecording ?: return
        state.pendingSurfaceExtraRotationDeg = extraRotationDegrees
        state.pendingSurfaceSwitchAfterRawUs = SystemClock.elapsedRealtimeNanos() / VideoRecordingCodec.NANOS_PER_MICRO
    }

    internal fun cancelPendingHlg10CameraSwitch() {
        val state = activeRecording ?: return
        state.pendingSurfaceSwitchAfterRawUs = Hlg10SurfaceRecording.NO_SWITCH_FENCE_RAW_US
    }

    /** Releases a prepared Surface recording and deletes its empty files after a Camera2 HAL rejection. */
    internal fun abortPreparedSurfaceRecording() {
        val state = activeRecording ?: return
        activeRecording = null
        state.running.set(false)
        FilmicNativePreviewBridge.setVideoRecordingActive(false)
        releaseRecordingResources(state)
        runCatching { state.videoFile.delete() }
            .onFailure { Log.d(TAG, "Aborted surface video delete ignored: ${it.message}") }
        runCatching { state.xmpSidecarFile?.delete() }
            .onFailure { Log.d(TAG, "Aborted surface XMP delete ignored: ${it.message}") }
    }

    /**
     * Starts an honest 8-bit BT.709 CPU-staged recording. If called as fallback from a rejected
     * 10-bit HLG10 Surface session, reports `is10BitLog = false` and `logSource = "none"` rather
     * than inflating 8-bit `YUV_420_888` samples via `<< 2`.
     */
    fun startRecording(
        selection: CameraSelection,
        width: Int,
        height: Int,
        fps: Int,
        orientationDegrees: Int,
        record10BitLog: Boolean,
        logSource: String,
        recipeJson: String?,
        enableAudio: Boolean,
        outputDirectory: String? = null,
        unprocessedAudio: Boolean = false,
        stabilizationMode: VideoStabilizationModeWire? = null,
        lockedExposureTimeNs: Long? = null,
        gpsLocation: VideoGpsLocation? = null,
    ): Boolean {
        val clipDirectory = ClipDirectory.resolve(outputDirectory, cacheDirectory, appStorageRoot)
        VideoStorageGuard.ensureRecordingSpace(clipDirectory)
        val profile = resolveCpuStagedRecordingProfile(
            supportedLogSource = selection.supportedLogSource,
            supports10BitHdrEncode = selection.supports10BitHdrEncode,
            record10BitLog = record10BitLog,
            logSource = logSource,
        )
        if (record10BitLog && !profile.is10BitLog) {
            Log.i(
                TAG,
                "Camera ${selection.cameraId} recording honest 8-bit BT.709 SDR via CPU staging " +
                    "(no <<2 P010 inflation on 8-bit YUV_420_888)",
            )
        }
        stopActiveSilently()

        cacheDirectory.mkdirs()
        val safeFps = fps.coerceAtLeast(1)
        val (videoFile, xmpFile) = VideoEncoderConfigurator.createVideoArtifactFiles(
            directory = clipDirectory,
            timestamp = System.currentTimeMillis(),
            isTrue10BitLog = profile.is10BitLog,
            recipeJson = recipeJson,
        )
        val deviceOrientation = VideoFrameGeometry.snapToQuarterTurn(orientationDegrees)
        val upright = VideoFrameGeometry.uprightRecordingSize(
            requestedWidth = width,
            requestedHeight = height,
            sensorOrientationDegrees = selection.sensorOrientationDegrees,
            facing = selection.lensFacing,
            deviceOrientationDegrees = deviceOrientation,
        )
        val (encodeWidth, encodeHeight) = VideoEncoderConfigurator.calculateDimensionBounds(
            width = upright.width,
            height = upright.height,
            record10BitLog = profile.is10BitLog,
        )
        val setup = VideoEncoderConfigurator.initCpuHardwareEncoder(
            encodeWidth = encodeWidth,
            encodeHeight = encodeHeight,
            fps = safeFps,
            orientationDegrees = VideoFrameGeometry.UPRIGHT_ROTATION_HINT_DEGREES,
            videoFile = videoFile,
            enableAudio = enableAudio,
            logSource = profile.logSource,
            unprocessedAudio = unprocessedAudio,
        )
        Hlg10SurfaceRecording.applyMuxerLocationIfValid(
            setup.muxer, gpsLocation?.latitudeDeg, gpsLocation?.longitudeDeg,
        )
        try {
            xmpFile?.writeText(
                VideoArtifactBuilder.buildXmpSidecarXml(
                    recipeJson = recipeJson ?: DEFAULT_RECIPE_JSON,
                    logSource = profile.logSource,
                    width = encodeWidth,
                    height = encodeHeight,
                    fps = safeFps,
                ),
            )
        } catch (err: Exception) {
            Log.w(TAG, "Failed writing XMP sidecar on start; releasing encoder resources", err)
            VideoEncoderConfigurator.releaseEncoderAndAudioHandles(
                setup.audio, setup.audioCodec, setup.codec, setup.surface, setup.muxer, suffix = " on abort",
            )
            runCatching { if (videoFile.exists() && videoFile.length() == 0L) videoFile.delete() }
                .onFailure { Log.d(TAG, "Empty video delete on XMP abort ignored: ${it.message}") }
            runCatching { xmpFile?.delete() }
                .onFailure { Log.d(TAG, "Partial XMP delete on XMP abort ignored: ${it.message}") }
            throw CameraPluginException.CaptureFailed("Failed writing XMP sidecar: ${err.message}", err)
        }

        val originNanos = SystemClock.elapsedRealtimeNanos()
        val state = ActiveRecordingState(
            width = encodeWidth,
            height = encodeHeight,
            encodeWidth = encodeWidth,
            encodeHeight = encodeHeight,
            fps = safeFps,
            stabilizationMode = stabilizationMode,
            lockedExposureTimeNs = lockedExposureTimeNs,
            orientationDegrees = deviceOrientation,
            record10BitLog = profile.is10BitLog,
            logSource = profile.logSource,
            recipeJson = recipeJson,
            // Pure 8-float parse (clears THREAD_VIDEO_RECIPE_OVERRIDE on MethodChannel thread).
            gradeParams = VideoArtifactBuilder.parseRecipeGradeParams(recipeJson ?: DEFAULT_RECIPE_JSON),
            videoFile = videoFile,
            xmpSidecarFile = xmpFile,
            videoCodec = setup.codec,
            inputSurface = setup.surface,
            muxer = setup.muxer,
            audioRecord = setup.audio,
            audioCodec = setup.audioCodec,
            audioTrackFormat = setup.audioTrackFormat,
            startedElapsedMs = SystemClock.elapsedRealtime(),
            startedElapsedNanos = originNanos,
            hasRealtimeSensorTimestamps = selection.hasRealtimeSensorTimestamps,
            audioClock = if (setup.audio != null && setup.audioCodec != null) {
                AudioPresentationClock(originNanos)
            } else {
                null
            },
            clock = VideoPresentationClock(originNanos),
        )
        FilmicNativePreviewBridge.resetVideoRecordingScratch()
        FilmicNativePreviewBridge.setVideoRecordingActive(true)
        if (setup.audio != null && setup.audioCodec != null) {
            state.audioThread = VideoRecordingAudio.startAudioRecordLoop(state, setup.audio, setup.audioCodec)
        }
        activeRecording = state
        return true
    }

    internal fun activeFilePaths(): Set<String> {
        val state = activeRecording ?: return emptySet()
        return buildSet {
            add(state.videoFile.absolutePath)
            state.xmpSidecarFile?.let { add(it.absolutePath) }
        }
    }

    internal fun validate10BitLog(selection: CameraSelection, logSource: String): String =
        validate10BitLog(
            supportedLogSource = selection.supportedLogSource,
            supports10BitHdrEncode = selection.supports10BitHdrEncode,
            logSource = logSource,
        )

    private fun nextPtsUsLocked(state: ActiveRecordingState, captureNanos: Long): Long {
        val clock = state.clock
        val ptsUs = if (clock != null) {
            val arrival = if (captureNanos == NO_CAPTURE_NANOS) SystemClock.elapsedRealtimeNanos() else captureNanos
            clock.ptsUsFor(arrival)
        } else {
            (state.lastPtsUs + MICROS_PER_SECOND / state.fps.coerceAtLeast(1)).coerceAtLeast(0L)
        }
        state.lastPtsUs = ptsUs
        return ptsUs
    }

    fun onVideoFrameStagedAsync(captureNanos: Long) {
        val state = activeRecording ?: return
        if (!state.running.get() || state.inputSurface != null) {
            return
        }
        state.latestStagedCaptureNanos.set(captureNanos)
        state.stats.stagedFrames.incrementAndGet()
        val codec = state.videoCodec ?: return
        if (!state.encodeInFlight.compareAndSet(false, true)) {
            return
        }
        try {
            videoEncodeExecutor.execute { encodeStagedFrames(state, codec) }
        } catch (err: RejectedExecutionException) {
            state.encodeInFlight.set(false)
            Log.w(TAG, "Video encode executor rejected staged frame (shutting down): ${err.message}")
        }
    }

    private fun encodeStagedFrames(state: ActiveRecordingState, codec: MediaCodec) {
        do {
            try {
                while (state.running.get()) {
                    val signal = state.latestStagedCaptureNanos.get()
                    val frameNanos = FilmicNativePreviewBridge.materializeStagedVideoFrame()
                    state.lastEncodedStagedNanos.set(signal)
                    if (frameNanos == FilmicNativePreviewBridge.NO_STAGED_VIDEO_FRAME) {
                        break
                    }
                    synchronized(state.codecLock) {
                        if (!state.running.get()) {
                            return
                        }
                        val ptsUs = nextPtsUsLocked(state, frameNanos)
                        val encodeStartNs = System.nanoTime()
                        try {
                            VideoRecordingCodec.queueScratchFrameLocked(state, codec, ptsUs)
                            VideoRecordingCodec.drainEncoderLocked(state, codec, endOfStream = false)
                        } catch (err: Exception) {
                            Log.w(TAG, "Scratch frame encode skipped: ${err.message}", err)
                        }
                        state.stats.recordEncode(System.nanoTime() - encodeStartNs)
                        state.stats.maybeLog(state)
                    }
                }
            } finally {
                state.encodeInFlight.set(false)
            }
        } while (
            state.running.get() &&
            state.latestStagedCaptureNanos.get() != state.lastEncodedStagedNanos.get() &&
            state.encodeInFlight.compareAndSet(false, true)
        )
    }

    fun stopRecording(): Map<String, Any?> {
        val state = activeRecording ?: run {
            FilmicNativePreviewBridge.setVideoRecordingActive(false)
            throw CameraPluginException.NotActive()
        }
        activeRecording = null
        state.running.set(false)
        var resourcesReleased = false
        var succeeded = false
        try {
            val stopElapsedMs = SystemClock.elapsedRealtime()
            runCatching { state.audioRecord?.stop() }
                .onFailure { Log.d(TAG, "AudioRecord stop on finalize ignored: ${it.message}") }
            runCatching { videoEncodeExecutor.submit {}.get(ENCODE_FLUSH_TIMEOUT_MS, TimeUnit.MILLISECONDS) }
                .onFailure { Log.w(TAG, "Video encode flush wait interrupted", it) }
            runCatching { state.audioThread?.join(VideoRecordingAudio.AUDIO_THREAD_JOIN_TIMEOUT_MS) }
                .onFailure { Log.w(TAG, "Audio thread join interrupted", it) }

            val wallDurationMs = (stopElapsedMs - state.startedElapsedMs).coerceAtLeast(0L)
            val preFinalizeDurationMs = resolveRecordedDurationMs(
                wallElapsedMs = wallDurationMs,
                firstVideoPtsUs = state.firstMuxedVideoPtsUs,
                lastVideoPtsUs = state.lastPtsUs,
                lastAudioPtsUs = state.audioClock?.endOfStreamPtsUs() ?: state.lastAudioPtsUs,
                fps = state.fps,
            )

            synchronized(state.codecLock) {
                state.videoCodec?.let { codec ->
                    VideoRecordingCodec.drainAndFinalizeCodec(state, codec, preFinalizeDurationMs)
                }
            }
            synchronized(state.audioCodecLock) {
                state.audioCodec?.let { aCodec ->
                    VideoRecordingAudio.signalEndOfStreamAndDrainLocked(state, aCodec)
                }
            }
            val durationMs = resolveRecordedDurationMs(
                wallElapsedMs = wallDurationMs,
                firstVideoPtsUs = state.firstMuxedVideoPtsUs,
                lastVideoPtsUs = state.lastMuxedVideoPtsUs.coerceAtLeast(state.lastPtsUs),
                lastAudioPtsUs = state.lastMuxedAudioPtsUs,
                fps = state.fps,
            )
            synchronized(state.muxerLock) {
                releaseRecordingResources(state)
                resourcesReleased = true
            }
            state.muxerError.get()?.let { muxErr ->
                throw CameraPluginException.CaptureFailed(
                    "Video muxer failed while recording: ${muxErr.message}",
                    muxErr,
                )
            }

            val colrBox = if (state.record10BitLog && state.logSource == LogSourceWire.HLG10.wire) {
                VideoArtifactBuilder.buildMp4ColrBox10Bit(state.logSource)
            } else {
                null
            }
            if (!state.videoFile.exists() || state.videoFile.length() == 0L) {
                throw CameraPluginException.CaptureFailed("Video recording produced 0 encoded bytes")
            }
            persistSurfaceRotationSpansIfNeeded(state)
            Log.i(TAG, "FilmicVideoRecStats (final): ${state.stats.summary(state, durationMs.toLong())}")

            val recordedFrameCount = state.encodedFrames.get()
            val droppedFrames = if (state.inputSurface != null) {
                state.droppedFrames.get()
            } else {
                state.droppedFrames.get() + state.stats.replacedFrames(recordedFrameCount)
            }
            val clip = VideoChannelMaps.recordedClip(
                videoFilePath = state.videoFile.absolutePath,
                xmpSidecarPath = state.xmpSidecarFile?.absolutePath,
                posterBmpBytes = VideoEncoderConfigurator.resolveRecordedPosterBmp(state),
                size = EncodeSize(state.width, state.height),
                fps = state.fps,
                durationMs = durationMs,
                droppedFrames = droppedFrames,
                is10BitLog = state.record10BitLog,
                logSource = state.logSource,
                mp4ColrBoxBytes = colrBox,
                frameCount = recordedFrameCount,
            )
            succeeded = true
            return clip
        } finally {
            if (!resourcesReleased) {
                synchronized(state.muxerLock) {
                    releaseRecordingResources(state)
                }
            }
            if (!succeeded) {
                cleanupEmptyFailedRecordingFiles(state)
            }
            FilmicNativePreviewBridge.setVideoRecordingActive(false)
        }
    }

    private fun cleanupEmptyFailedRecordingFiles(state: ActiveRecordingState) {
        val videoMissingOrEmpty = !state.videoFile.exists() || state.videoFile.length() == 0L
        if (videoMissingOrEmpty) {
            runCatching { if (state.videoFile.exists()) state.videoFile.delete() }
                .onFailure { Log.d(TAG, "Empty failed video delete ignored: ${it.message}") }
            state.xmpSidecarFile?.let { xmp ->
                runCatching { if (xmp.exists()) xmp.delete() }
                    .onFailure { Log.d(TAG, "Failed recording XMP delete ignored: ${it.message}") }
            }
        }
    }

    private fun persistSurfaceRotationSpansIfNeeded(state: ActiveRecordingState) {
        val xmpFile = state.xmpSidecarFile ?: return
        val spans = state.surfaceRotationSpans.toList()
        if (spans.none { it.extraRotationDegrees != 0 } || !xmpFile.isFile) return
        runCatching {
            val updated = Hlg10SurfaceRecording.injectRotationSpansIntoXmp(xmpFile.readText(), spans)
            xmpFile.writeText(updated)
        }.onFailure { err ->
            Log.w(TAG, "Failed persisting HLG10 rotation spans into ${xmpFile.name}: ${err.message}", err)
        }
    }

    private fun releaseRecordingResources(state: ActiveRecordingState) {
        VideoEncoderConfigurator.releaseEncoderAndAudioHandles(
            audio = state.audioRecord,
            audioCodec = state.audioCodec,
            videoCodec = state.videoCodec,
            inputSurface = state.inputSurface,
            muxer = state.muxer,
            stopMuxer = state.muxerStarted,
        )
    }

    fun benchmarkVideoModes(): List<Map<String, Any>> = VideoArtifactBuilder.benchmarkVideoModes()

    internal fun calculateDimensionBoundsInternal(
        width: Int,
        height: Int,
        record10BitLog: Boolean,
    ): Pair<Int, Int> = VideoEncoderConfigurator.calculateDimensionBounds(width, height, record10BitLog)

    internal fun initHardwareEncoderInternal(
        encodeWidth: Int,
        encodeHeight: Int,
        fps: Int,
        orientationDegrees: Int,
        videoFile: File,
        enableAudio: Boolean,
    ): HardwareEncoderSetup = VideoEncoderConfigurator.initCpuHardwareEncoder(
        encodeWidth = encodeWidth,
        encodeHeight = encodeHeight,
        fps = fps,
        orientationDegrees = orientationDegrees,
        videoFile = videoFile,
        enableAudio = enableAudio,
        logSource = LogSourceWire.NONE.wire,
        muxerKind = RecordingMuxerKind.STANDARD_MP4,
    )

    internal fun queueRgbFrameInternal(
        state: ActiveRecordingState,
        codec: MediaCodec,
        srcWidth: Int,
        srcHeight: Int,
        rgbBytes: ByteArray,
        ptsUs: Long,
    ) = VideoRecordingCodec.queueRgbFrameLocked(state, codec, srcWidth, srcHeight, rgbBytes, ptsUs)

    internal enum class ImageQueueResult { QUEUED, NO_INPUT_BUFFER, WRITE_FAILED }

    internal fun queueImageFrameInternal(
        state: ActiveRecordingState,
        codec: MediaCodec,
        ptsUs: Long,
        writePlanes: (Image, Int, Int, Boolean) -> Boolean,
    ): ImageQueueResult = VideoRecordingCodec.queueImageFrameLocked(state, codec, ptsUs, writePlanes)

    internal fun drainEncoderInternal(
        state: ActiveRecordingState,
        codec: MediaCodec,
        endOfStream: Boolean,
    ) = VideoRecordingCodec.drainEncoderLocked(state, codec, endOfStream)

    internal fun drainAndFinalizeCodecInternal(
        state: ActiveRecordingState,
        codec: MediaCodec,
        durationMs: Int,
    ) = VideoRecordingCodec.drainAndFinalizeCodec(state, codec, durationMs)

    internal fun releaseRecordingResourcesInternal(state: ActiveRecordingState) =
        releaseRecordingResources(state)

    fun developVideoClip(
        sourceClipPath: String,
        outputClipPath: String,
        recipeJson: String,
        logSource: String,
        stockName: String? = null,
        onProgress: ((Double) -> Unit)? = null,
    ): Map<String, Any?> = VideoClipDeveloper.developVideoClip(
        session = this,
        sourceClipPath = sourceClipPath,
        outputClipPath = outputClipPath,
        recipeJson = recipeJson,
        logSource = logSource,
        stockName = stockName,
        onProgress = onProgress,
    )

    fun developLogVideoClip(
        sourceClipPath: String,
        outputClipPath: String,
        recipeJson: String,
        logSource: String,
        stockName: String? = null,
        recipe: Map<String, Any?>? = null,
        onProgress: ((Double) -> Unit)? = null,
    ): Map<String, Any?> = VideoClipDeveloper.developLogVideoClip(
        session = this,
        sourceClipPath = sourceClipPath,
        outputClipPath = outputClipPath,
        recipeJson = recipeJson,
        logSource = logSource,
        stockName = HardwareCameraVideoAndLibraryHandler.resolveFallbackStockName(
            recipeJson = recipeJson, stockName = stockName, recipeMap = recipe,
        ),
        recipe = recipe,
        onProgress = onProgress,
    )

    fun stopActiveSilently(): Map<String, Any?>? {
        if (activeRecording != null) {
            return try {
                stopRecording()
            } catch (err: Exception) {
                Log.w(TAG, "Silent stop exception: ${err.message}", err)
                activeRecording = null
                FilmicNativePreviewBridge.setVideoRecordingActive(false)
                null
            }
        }
        FilmicNativePreviewBridge.setVideoRecordingActive(false)
        return null
    }

    fun dispose() {
        stopActiveSilently()
        videoEncodeExecutor.shutdown()
    }

    companion object {
        private const val TAG = "FilmicVideoRecSession"
        private const val VIDEO_ENCODE_THREAD_NAME = "FilmicVideoEncode"
        private const val ENCODE_FLUSH_TIMEOUT_MS = 500L
        private const val CAPTURE_SUBDIR = "captures"
        private const val DEFAULT_RECIPE_JSON = "{}"
        internal const val VIDEO_I_FRAME_INTERVAL_SECONDS = 1
        private const val NO_CAPTURE_NANOS = -1L
        private const val MICROS_PER_SECOND = 1_000_000L
        private const val MICROS_PER_MILLI = 1_000L
        private const val HALF_MILLI_US = 500L
        private const val MILLIS_PER_SECOND = 1_000L
        private const val NANOS_PER_MILLI = 1_000_000.0
        private const val STATS_LOG_INTERVAL_MS = 2_000L

        /** Rate-aware recorded clip duration from muxed presentation timestamps + single-frame tail. */
        internal fun resolveRecordedDurationMs(
            wallElapsedMs: Long,
            firstVideoPtsUs: Long,
            lastVideoPtsUs: Long,
            lastAudioPtsUs: Long,
            fps: Int,
        ): Int {
            val safeFps = fps.coerceAtLeast(1)
            val minFrameMs = (MILLIS_PER_SECOND.toDouble() / safeFps.toDouble()).roundToInt().coerceAtLeast(1)
            val frameStepUs = MICROS_PER_SECOND / safeFps.toLong()
            val videoEndMs = if (lastVideoPtsUs >= 0L) {
                val originUs = if (firstVideoPtsUs in 0L..lastVideoPtsUs) firstVideoPtsUs else 0L
                ((lastVideoPtsUs - originUs + frameStepUs + HALF_MILLI_US) / MICROS_PER_MILLI)
            } else {
                0L
            }
            val audioEndMs = if (lastAudioPtsUs > 0L) {
                (lastAudioPtsUs + HALF_MILLI_US) / MICROS_PER_MILLI
            } else {
                0L
            }
            val bestMs = if (videoEndMs > 0L) {
                maxOf(videoEndMs, audioEndMs)
            } else {
                maxOf(wallElapsedMs, audioEndMs)
            }
            return bestMs.coerceIn(minFrameMs.toLong(), Int.MAX_VALUE.toLong()).toInt()
        }

        internal fun validate10BitLog(
            supportedLogSource: LogSourceWire,
            supports10BitHdrEncode: Boolean,
            logSource: String,
        ): String {
            val requested = if (logSource.isEmpty() || logSource == LogSourceWire.NONE.wire) {
                supportedLogSource.wire
            } else {
                logSource
            }
            if (requested != LogSourceWire.HLG10.wire ||
                supportedLogSource != LogSourceWire.HLG10 ||
                !supports10BitHdrEncode
            ) {
                throw CameraPluginException.InvalidArgument(
                    "10-bit HLG10 video recording requires Camera2 DynamicRangeProfiles.HLG10 " +
                        "and hardware HEVC Main10 Surface support (requested=$requested, supported=${supportedLogSource.wire})",
                )
            }
            return LogSourceWire.HLG10.wire
        }

        /**
         * CPU-staged `startRecording` receives 8-bit SDR `YUV_420_888` frames, so even when invoked
         * as runtime fallback for a validated `HLG10` request it reports honest 8-bit BT.709 SDR
         * (`is10BitLog = false`, `logSource = "none"`) with zero `<< 2` 10-bit inflation.
         */
        internal fun resolveCpuStagedRecordingProfile(
            supportedLogSource: LogSourceWire,
            supports10BitHdrEncode: Boolean,
            record10BitLog: Boolean,
            logSource: String,
        ): CpuStagedRecordingProfile {
            if (!record10BitLog) {
                return CpuStagedRecordingProfile(is10BitLog = false, logSource = LogSourceWire.NONE.wire)
            }
            validate10BitLog(supportedLogSource, supports10BitHdrEncode, logSource)
            return CpuStagedRecordingProfile(is10BitLog = false, logSource = LogSourceWire.NONE.wire)
        }

        internal fun resolveCpuStagedLogSource(
            supportedLogSource: LogSourceWire,
            supports10BitHdrEncode: Boolean,
            record10BitLog: Boolean,
            logSource: String,
        ): String = resolveCpuStagedRecordingProfile(
            supportedLogSource = supportedLogSource,
            supports10BitHdrEncode = supports10BitHdrEncode,
            record10BitLog = record10BitLog,
            logSource = logSource,
        ).logSource
    }
}
