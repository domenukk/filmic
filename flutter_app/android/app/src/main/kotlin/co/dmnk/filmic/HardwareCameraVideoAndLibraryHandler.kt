package co.dmnk.filmic

import android.app.Activity
import android.content.Context
import android.hardware.camera2.CameraManager
import android.os.Build
import android.util.Log
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File

/**
 * Handles MediaStore photo/video library I/O (`SAVE_TO_SYSTEM_LIBRARY`,
 * `DELETE_FROM_SYSTEM_LIBRARY`) on the dedicated MediaStore I/O lane and video recording /
 * background clip development (`DEVELOP_LOG_VIDEO_CLIP`, `DEVELOP_VIDEO_CLIP`) so Camera2's
 * control queue is never blocked by storage or transcode I/O.
 */
internal class HardwareCameraVideoAndLibraryHandler(
    private val tag: String,
    private val activity: Activity,
    private val permissionCoordinator: FilmicPermissionCoordinator,
    private val videoRecordingSession: VideoRecordingSession,
    private val mediaStoreWriter: SystemMediaStoreWriter,
    private val videoDevelopSearchDirsProvider: () -> List<File>,
    private val activeSessionProvider: () -> ActiveCameraSession?,
    private val closeActiveSession: () -> Unit,
    private val onSurfaceRecordingStopped: () -> Unit = {},
    private val onSurfacePreviewSourceChanged: ((CameraSelection, android.util.Size, android.util.Size) -> Unit)? = null,
    private val displayRotationDegreesProvider: () -> Int = { DEFAULT_ORIENTATION_DEGREES },
    private val runOnLane: (CameraExecutionLane, MethodChannel.Result, () -> Any?) -> Unit,
    private val isDisposedProvider: () -> Boolean = { false },
) {
    fun handleLibraryCall(call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            CameraMethod.SAVE_TO_SYSTEM_LIBRARY -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    mediaStoreWriter.saveToSystemLibrary(
                        jpegPath = call.argument<String>(CameraArg.JPEG_PATH),
                        basename = call.requireArg(CameraArg.BASENAME),
                        dngPath = call.argument<String>(CameraArg.DNG_PATH),
                        videoPath = call.argument<String>(CameraArg.VIDEO_PATH),
                        relativePath = call.argument<String>(CameraArg.RELATIVE_PATH)
                            ?: SystemMediaStoreWriter.DEFAULT_RELATIVE_PATH,
                        replaceJpegUri = call.argument<String>(CameraArg.REPLACE_PHOTO_URI)
                            ?: call.argument<String>(CameraArg.REPLACE_JPEG_URI),
                        capturedAtEpochMs = call.argument<Number>(CameraArg.CAPTURED_AT_EPOCH_MS)?.toLong(),
                    )
                }
                return true
            }
            CameraMethod.DELETE_FROM_SYSTEM_LIBRARY -> {
                val rawUris = call.argument<List<*>>(CameraArg.URIS).orEmpty()
                val uris = rawUris.mapNotNull { it as? String }
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    val deletedCount = SystemMediaStoreWriter.deleteFromSystemLibrary(
                        activity.applicationContext,
                        uris,
                    )
                    mapOf(CameraKey.DELETED_COUNT to deletedCount)
                }
                return true
            }
            else -> return false
        }
    }

    fun handleVideoCall(call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            CameraMethod.START_VIDEO_RECORDING -> {
                handleStartVideoRecording(call, result)
                return true
            }
            CameraMethod.CONFIGURE_VIDEO_MODE -> {
                handleConfigureVideoMode(call, result)
                return true
            }
            CameraMethod.STOP_VIDEO_RECORDING -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    val wasSurfaceRecording = videoRecordingSession.isSurfaceRecording
                    if (wasSurfaceRecording) {
                        runCatching { activeSessionProvider()?.detachRecordingSurface() }
                            .onFailure { err ->
                                Log.w(tag, "Failed detaching HLG10 recording surface; closing session", err)
                                closeActiveSession()
                            }
                    } else {
                        runCatching { activeSessionProvider()?.setVideoRecordingActive(false) }
                            .onFailure { err ->
                                Log.w(tag, "Failed resetting video recording controls", err)
                            }
                    }
                    val stopPayload = videoRecordingSession.stopRecording()
                    if (wasSurfaceRecording) {
                        runCatching { onSurfaceRecordingStopped() }
                            .onFailure { err ->
                                Log.w(tag, "Post-recording lens reconciliation skipped: ${err.message}", err)
                            }
                    }
                    stopPayload
                }
                return true
            }
            CameraMethod.BENCHMARK_VIDEO_MODES -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    videoRecordingSession.benchmarkVideoModes()
                }
                return true
            }
            CameraMethod.DEVELOP_LOG_VIDEO_CLIP -> {
                permissionCoordinator.requestNotificationPermissionIfNeeded(activity)
                val appContext = activity.applicationContext ?: activity
                FilmicVideoDevelopService.enqueue(
                    context = appContext,
                    onSuccess = { outMap ->
                        HardwareCameraPluginRules.dispatchToUiThreadIfActive(
                            activity::runOnUiThread,
                            isDisposedProvider,
                        ) {
                            result.success(outMap)
                        }
                    },
                    onError = { err ->
                        HardwareCameraPluginRules.reportResultErrorOnUiThread(
                            tag = tag,
                            activity = activity,
                            result = result,
                            err = err,
                            isDisposedProvider = isDisposedProvider,
                        )
                    },
                ) {
                    val recipeJson = call.argument<String>(CameraArg.RECIPE_JSON) ?: DEFAULT_RECIPE_JSON
                    val fallbackStock = resolveFallbackStockName(
                        recipeJson = recipeJson,
                        stockName = call.argument<String>(CameraArg.STOCK_ID),
                    )
                    videoRecordingSession.developLogVideoClip(
                        sourceClipPath = call.requireArg(CameraArg.SOURCE_CLIP_PATH),
                        outputClipPath = call.requireArg(CameraArg.OUTPUT_CLIP_PATH),
                        recipeJson = recipeJson,
                        logSource = call.requireArg(CameraArg.LOG_SOURCE),
                        stockName = fallbackStock,
                    )
                }
                return true
            }
            CameraMethod.DEVELOP_VIDEO_CLIP -> {
                permissionCoordinator.requestNotificationPermissionIfNeeded(activity)
                val jobId: String = call.requireArg(CameraArg.DEVELOP_JOB_ID)
                val sourcePath: String = call.requireArg(CameraArg.SOURCE_CLIP_PATH)
                val outputPath: String = call.requireArg(CameraArg.OUTPUT_CLIP_PATH)
                val recipeJson: String = call.argument<String>(CameraArg.RECIPE_JSON) ?: DEFAULT_RECIPE_JSON
                val stockName: String? = call.argument<String>(CameraArg.STOCK_ID)
                val logSource: String = call.argument<String>(CameraArg.LOG_SOURCE) ?: LogSourceWire.NONE.wire

                HardwareCameraPluginRules.enqueueVideoClipDevelop(
                    activity = activity,
                    session = videoRecordingSession,
                    jobId = jobId,
                    sourceClipPath = sourcePath,
                    outputClipPath = outputPath,
                    recipeJson = recipeJson,
                    stockName = stockName,
                    logSource = logSource,
                    result = result,
                    isDisposedProvider = isDisposedProvider,
                )
                return true
            }
            CameraMethod.VIDEO_DEVELOP_PROGRESS -> {
                val jobId: String = call.requireArg(CameraArg.DEVELOP_JOB_ID)
                val cached = FilmicVideoDevelopService.peekInMemoryProgress(jobId)
                if (cached != null) {
                    result.success(mapOf(CameraKey.DEVELOP_PROGRESS to cached))
                } else {
                    runOnLane(CameraExecutionLane.MEDIA_STORE_IO, result) {
                        val progress = FilmicVideoDevelopService.queryProgress(
                            jobId = jobId,
                            searchDirs = videoDevelopSearchDirsProvider(),
                        )
                        if (progress != null) {
                            mapOf(CameraKey.DEVELOP_PROGRESS to progress)
                        } else {
                            emptyMap<String, Any?>()
                        }
                    }
                }
                return true
            }
            CameraMethod.CANCEL_VIDEO_DEVELOP -> {
                val jobId: String = call.requireArg(CameraArg.DEVELOP_JOB_ID)
                runOnLane(CameraExecutionLane.MEDIA_STORE_IO, result) {
                    FilmicVideoDevelopService.cancelJob(jobId)
                    null
                }
                return true
            }
            CameraMethod.EXTRACT_VIDEO_SCRUB_FRAMES -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    val clipPath: String = call.requireArg(CameraArg.VIDEO_PATH)
                    val frameCount: Int = call.argument<Number>(CameraArg.FRAME_COUNT)?.toInt()
                        ?: DEFAULT_SCRUB_FRAME_COUNT
                    val maxEdge: Int = call.argument<Number>(CameraArg.MAX_EDGE)?.toInt()
                        ?: DEFAULT_SCRUB_MAX_EDGE
                    val frames = VideoArtifactBuilder.extractScrubFrameBmpsFromClip(
                        clipFile = File(clipPath),
                        frameCount = frameCount,
                        maxEdge = maxEdge,
                    )
                    mapOf(CameraKey.SCRUB_FRAME_BMPS to frames)
                }
                return true
            }
            CameraMethod.EXTRACT_VIDEO_FRAME_AT_MS -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    val clipPath: String = call.requireArg(CameraArg.VIDEO_PATH)
                    val timeMs: Long = call.argument<Number>(CameraArg.TIME_MS)?.toLong() ?: 0L
                    val maxEdge: Int = call.argument<Number>(CameraArg.MAX_EDGE)?.toInt()
                        ?: DEFAULT_SINGLE_FRAME_MAX_EDGE
                    val exactFrame: Boolean = call.argument<Boolean>(CameraArg.EXACT_FRAME) ?: true
                    val frameBmp = VideoArtifactBuilder.extractFrameBmpAtTimeMs(
                        clipFile = File(clipPath),
                        timeMs = timeMs,
                        maxEdge = maxEdge,
                        exactFrame = exactFrame,
                    )
                    if (frameBmp != null) {
                        mapOf(CameraKey.FRAME_BMP_BYTES to frameBmp)
                    } else {
                        emptyMap<String, Any?>()
                    }
                }
                return true
            }
            CameraMethod.INSPECT_VIDEO_CLIP -> {
                val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
                runOnLane(lane, result) {
                    val clipPath: String = call.requireArg(CameraArg.VIDEO_PATH)
                    buildInspectVideoClipResponse(VideoArtifactBuilder.inspectVideoClip(File(clipPath)))
                }
                return true
            }
            else -> return false
        }
    }

    private fun handleConfigureVideoMode(call: MethodCall, result: MethodChannel.Result) {
        val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
        runOnLane(lane, result) {
            if (videoRecordingSession.isRecording) {
                throw CameraPluginException.InvalidArgument(
                    "The video mode cannot change while a clip records",
                )
            }
            val active = activeSessionProvider()?.takeUnless { it.isClosed }
                ?: throw CameraPluginException.NotActive()
            val wantsLog = call.argument<Boolean>(CameraArg.RECORD_10_BIT_LOG) ?: false
            val fps = (call.argument<Number>(CameraArg.FPS)?.toInt() ?: DEFAULT_VIDEO_PREVIEW_FPS)
                .coerceAtLeast(1)
            val stabilizationMode = VideoStabilizationModeWire.fromWireOrNull(
                call.argument<String>(CameraArg.VIDEO_STABILIZATION_MODE),
            )
            val rawExposureNs = call.argument<Number>(CameraArg.EXPOSURE_TIME_NS)?.toLong()
            val lock180ShutterAngle = call.argument<Boolean>(CameraArg.LOCK_180_SHUTTER_ANGLE) ?: false
            val lockedExposureNs = VideoRecordingRequests.resolveLockedExposureTimeNs(
                requestedExposureTimeNs = rawExposureNs,
                lock180ShutterAngle = lock180ShutterAngle,
                fps = fps,
            )
            val enableVideoPreview = wantsLog || stabilizationMode != null || lockedExposureNs != null
            active.setVideoRecordingActive(
                active = enableVideoPreview,
                fps = fps,
                stabilizationMode = stabilizationMode,
                lockedExposureTimeNs = lockedExposureNs,
            )
            val cameraManager = activity.getSystemService(Context.CAMERA_SERVICE) as? CameraManager
            val canFlip = cameraManager?.let {
                CameraSelector.hasAlternateFacingCamera(it, active.selection.lensFacing)
            } ?: true
            active.currentCapabilitiesMap(supportsCameraFlip = canFlip)
        }
    }

    private fun handleStartVideoRecording(call: MethodCall, result: MethodChannel.Result) {
        val requestedAudio = call.argument<Boolean>(CameraArg.ENABLE_AUDIO) ?: true
        val startWithAudioDecision: (Boolean) -> Unit = { audioPermitted ->
            val lane = HardwareCameraPluginRules.executionLaneForMethod(call.method)
            runOnLane(lane, result) {
                val active = activeSessionProvider() ?: throw CameraPluginException.NotActive()
                val width = call.requireIntArg(CameraArg.WIDTH)
                val height = call.requireIntArg(CameraArg.HEIGHT)
                val recordingFps = call.requireIntArg(CameraArg.FPS)
                val rawExposureNs = call.argument<Number>(CameraArg.EXPOSURE_TIME_NS)?.toLong()
                val lock180ShutterAngle = call.argument<Boolean>(CameraArg.LOCK_180_SHUTTER_ANGLE) ?: false
                val lockedExposureNs = VideoRecordingRequests.resolveLockedExposureTimeNs(
                    requestedExposureTimeNs = rawExposureNs,
                    lock180ShutterAngle = lock180ShutterAngle,
                    fps = recordingFps,
                )
                if (active.isManualExposureActive && lockedExposureNs != null) {
                    active.setManualExposure(
                        exposureTimeNs = lockedExposureNs,
                        iso = active.activeManualIso ?: DEFAULT_VIDEO_MANUAL_ISO,
                    )
                } else if (active.hasAutoExposureLimits && lockedExposureNs == null) {
                    active.enforceBoundedAutoExposureForVideo(preferredExposureTimeNs = null)
                }
                val requestedOrientationDegrees =
                    call.argument<Number>(CameraArg.ORIENTATION_DEGREES)?.toInt()
                        ?: DEFAULT_ORIENTATION_DEGREES
                val orientationDegrees = HardwareCameraPluginRules.resolveEffectiveVideoOrientationDegrees(
                    gravityOrientationDegrees = requestedOrientationDegrees,
                    displayRotationDegrees = displayRotationDegreesProvider(),
                )
                val record10BitLog = call.argument<Boolean>(CameraArg.RECORD_10_BIT_LOG) ?: false
                val logSource = call.argument<String>(CameraArg.LOG_SOURCE) ?: LogSourceWire.NONE.wire
                val recipeJson = call.argument<String>(CameraArg.RECIPE_JSON)
                val enableAudio = requestedAudio && audioPermitted
                val audioPermissionDenied = requestedAudio && !audioPermitted
                val audioInputMode = AudioInputModeWire.fromWireOrDefault(
                    call.argument<String>(CameraArg.AUDIO_INPUT_MODE),
                )
                val stabilizationMode = VideoStabilizationModeWire.fromWireOrNull(
                    call.argument<String>(CameraArg.VIDEO_STABILIZATION_MODE),
                )
                val unprocessedAudio = audioInputMode == AudioInputModeWire.UNPROCESSED
                val outputDirectory = call.argument<String>(CameraArg.OUTPUT_DIRECTORY)
                val gpsLocation = VideoGpsLocation.fromCallOrNull(call)

                val started = startRecordingWithSurfaceFallback(
                    tag = tag,
                    prepareSurface = {
                        if (record10BitLog) {
                            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                videoRecordingSession.prepareHlg10SurfaceRecording(
                                    selection = active.selection,
                                    width = width,
                                    height = height,
                                    fps = recordingFps,
                                    orientationDegrees = orientationDegrees,
                                    logSource = logSource,
                                    recipeJson = recipeJson,
                                    outputDirectory = outputDirectory,
                                    stabilizationMode = stabilizationMode,
                                    lockedExposureTimeNs = lockedExposureNs,
                                    gpsLocation = gpsLocation,
                                )
                            } else {
                                null
                            }
                        } else if (Build.VERSION.SDK_INT >= Hlg10SurfaceRecording.API_LEVEL_SDR_SURFACE) {
                            videoRecordingSession.prepareSdrSurfaceRecording(
                                selection = active.selection,
                                width = width,
                                height = height,
                                fps = recordingFps,
                                orientationDegrees = orientationDegrees,
                                recipeJson = recipeJson,
                                outputDirectory = outputDirectory,
                                stabilizationMode = stabilizationMode,
                                lockedExposureTimeNs = lockedExposureNs,
                                gpsLocation = gpsLocation,
                            )
                        } else {
                            null
                        }
                    },
                    attachAndActivateSurface = { prepared ->
                        active.attachRecordingSurface(
                            surface = prepared.first,
                            plan = prepared.second,
                            stabilizationMode = stabilizationMode,
                            lockedExposureTimeNs = lockedExposureNs,
                        )
                        active.activeP010PreviewSize?.let { activeP010 ->
                            onSurfacePreviewSourceChanged?.invoke(
                                active.selection,
                                active.previewTarget,
                                activeP010,
                            )
                        }
                        try {
                            videoRecordingSession.activateSurfaceRecording(
                                enableAudio = enableAudio,
                                unprocessedAudio = unprocessedAudio,
                            )
                        } catch (activateErr: Exception) {
                            runCatching { active.detachRecordingSurface() }
                                .onFailure { detachErr ->
                                    Log.w(
                                        tag,
                                        "Failed detaching recording surface after activate failure: ${detachErr.message}",
                                        detachErr,
                                    )
                                }
                            throw activateErr
                        }
                    },
                    abortPreparedSurface = videoRecordingSession::abortPreparedSurfaceRecording,
                    isSessionClosed = { active.isClosed },
                    startCpuFallback = {
                        val cpuStarted = videoRecordingSession.startRecording(
                            selection = active.selection,
                            width = width,
                            height = height,
                            fps = recordingFps,
                            orientationDegrees = orientationDegrees,
                            record10BitLog = record10BitLog,
                            logSource = logSource,
                            recipeJson = recipeJson,
                            enableAudio = enableAudio,
                            outputDirectory = outputDirectory,
                            unprocessedAudio = unprocessedAudio,
                            stabilizationMode = stabilizationMode,
                            lockedExposureTimeNs = lockedExposureNs,
                            gpsLocation = gpsLocation,
                        )
                        if (cpuStarted) {
                            active.setVideoRecordingActive(
                                active = true,
                                fps = recordingFps,
                                stabilizationMode = stabilizationMode,
                                lockedExposureTimeNs = lockedExposureNs,
                            )
                        }
                        cpuStarted
                    },
                )
                buildStartVideoRecordingResponse(
                    started = started,
                    audioPermissionDenied = audioPermissionDenied,
                    recordingMetadata = if (started) videoRecordingSession.activeRecordingMetadata() else null,
                )
            }
        }
        if (requestedAudio) {
            permissionCoordinator.whenMicrophoneDecided(startWithAudioDecision)
        } else {
            startWithAudioDecision(false)
        }
    }

    internal companion object {
        const val DEFAULT_VIDEO_MANUAL_ISO = 400
        const val DEFAULT_VIDEO_PREVIEW_FPS = VideoRecordingControlState.DEFAULT_FPS
        const val DEFAULT_ORIENTATION_DEGREES = 0
        const val DEFAULT_RECIPE_JSON = "{}"
        const val DEFAULT_SCRUB_FRAME_COUNT = VideoClipMediaInspector.DEFAULT_SCRUB_FRAME_COUNT
        const val DEFAULT_SCRUB_MAX_EDGE = VideoClipMediaInspector.DEFAULT_SCRUB_MAX_EDGE
        const val DEFAULT_SINGLE_FRAME_MAX_EDGE = VideoClipMediaInspector.DEFAULT_SINGLE_FRAME_MAX_EDGE
        private const val JSON_KEY_FILM_STOCK = "film_stock"
        private const val JSON_NULL_LITERAL = "null"
        private const val MAX_FILM_STOCK_JSON_DEPTH = 2

        /**
         * Returns [stockName] only when [recipeJson] (and optional [recipeMap]) omits a concrete
         * `film_stock`, so clip-level stock fallbacks never clobber an explicit recipe stock.
         */
        fun resolveFallbackStockName(
            recipeJson: String,
            stockName: String?,
            recipeMap: Map<String, Any?>? = null,
        ): String? {
            val cleanStock = stockName?.trim()?.takeIf { it.isNotEmpty() } ?: return null
            val mapStock = (recipeMap?.get(JSON_KEY_FILM_STOCK) as? String)?.trim()
            if (!mapStock.isNullOrEmpty() && !mapStock.equals(JSON_NULL_LITERAL, ignoreCase = true)) {
                return null
            }
            val parsedStock = extractJsonStringProperty(recipeJson, JSON_KEY_FILM_STOCK)?.trim()
            if (!parsedStock.isNullOrEmpty() && !parsedStock.equals(JSON_NULL_LITERAL, ignoreCase = true)) {
                return null
            }
            return cleanStock
        }

        /**
         * Pure-Kotlin RFC-8259 lexer extracting a top-level or nested (`recipe.film_stock`) string
         * property without depending on `android.jar`'s stubbed `org.json.JSONObject` in JVM tests.
         */
        internal fun extractJsonStringProperty(json: String, targetKey: String): String? {
            var idx = 0
            var depth = 0
            val len = json.length

            fun skipWhitespace() {
                while (idx < len && json[idx].isWhitespace()) idx += 1
            }

            fun readQuotedString(): String? {
                if (idx >= len || json[idx] != '"') return null
                idx += 1
                val sb = StringBuilder()
                while (idx < len) {
                    val ch = json[idx]
                    idx += 1
                    if (ch == '"') return sb.toString()
                    if (ch == '\\' && idx < len) {
                        sb.append(json[idx])
                        idx += 1
                    } else {
                        sb.append(ch)
                    }
                }
                return null
            }

            while (idx < len) {
                when (json[idx]) {
                    '{' -> {
                        depth += 1
                        idx += 1
                    }
                    '}' -> {
                        depth = (depth - 1).coerceAtLeast(0)
                        idx += 1
                    }
                    '"' -> {
                        val token = readQuotedString() ?: return null
                        skipWhitespace()
                        if (idx < len && json[idx] == ':') {
                            idx += 1
                            skipWhitespace()
                            if (token == targetKey && depth in 1..MAX_FILM_STOCK_JSON_DEPTH) {
                                return if (idx < len && json[idx] == '"') readQuotedString() else null
                            }
                        }
                    }
                    else -> idx += 1
                }
            }
            return null
        }

        /**
         * Attempts zero-copy Camera2 `COLOR_FormatSurface` recording (both 10-bit HLG10 and 8-bit
         * BT.709 SDR) and automatically aborts + falls back to CPU-staged recording if surface
         * encoder preparation, Camera2 session configuration, or drain activation returns `null` or
         * throws on a quirky device/emulator HAL. Rethrows explicit invalid-argument / low-storage
         * preconditions so caller error contracts remain intact.
         */
        internal fun <T : Any> startRecordingWithSurfaceFallback(
            tag: String,
            prepareSurface: () -> T?,
            attachAndActivateSurface: (T) -> Unit,
            abortPreparedSurface: () -> Unit,
            startCpuFallback: () -> Boolean,
            isSessionClosed: () -> Boolean = { false },
        ): Boolean {
            val prepared: T? = try {
                prepareSurface()
            } catch (preconditionErr: CameraPluginException.InvalidArgument) {
                throw preconditionErr
            } catch (storageErr: CameraPluginException.InsufficientStorage) {
                throw storageErr
            } catch (prepErr: Exception) {
                Log.w(
                    tag,
                    "Surface recording preparation threw (${prepErr.message}); falling back to CPU-staged SDR",
                    prepErr,
                )
                null
            }
            if (prepared != null) {
                try {
                    attachAndActivateSurface(prepared)
                    return true
                } catch (surfaceErr: Exception) {
                    Log.w(
                        tag,
                        "Camera2 Surface recording session rejected (${surfaceErr.message}); " +
                            "falling back to honest 8-bit BT.709 CPU-staged recording",
                        surfaceErr,
                    )
                    runCatching { abortPreparedSurface() }
                        .onFailure { abortErr ->
                            Log.w(tag, "Aborted Surface cleanup warning: ${abortErr.message}", abortErr)
                        }
                }
            }
            if (isSessionClosed()) {
                throw CameraPluginException.NotActive()
            }
            return startCpuFallback()
        }

        fun buildStartVideoRecordingResponse(
            started: Boolean,
            audioPermissionDenied: Boolean,
            recordingMetadata: VideoRecordingSession.ActiveRecordingMetadata? = null,
        ): Map<String, Any> = buildMap {
            put(CameraKey.STARTED, started)
            put(CameraKey.AUDIO_PERMISSION_DENIED, audioPermissionDenied)
            if (started && recordingMetadata != null) {
                put(CameraKey.VIDEO_FILE_PATH, recordingMetadata.videoFilePath)
                recordingMetadata.xmpSidecarPath?.let { put(CameraKey.XMP_SIDECAR_PATH, it) }
                put(CameraKey.WIDTH, recordingMetadata.width)
                put(CameraKey.HEIGHT, recordingMetadata.height)
                put(CameraKey.FPS, recordingMetadata.fps)
                put(CameraKey.ORIENTATION_DEGREES, recordingMetadata.orientationDegrees)
                put(CameraKey.IS_10_BIT_LOG, recordingMetadata.record10BitLog)
                put(CameraKey.LOG_SOURCE, recordingMetadata.logSource)
            }
        }

        internal fun buildInspectVideoClipResponse(
            inspected: VideoClipMediaInspector.InspectedVideoClip?,
        ): Map<String, Any> {
            if (inspected == null) {
                return mapOf(CameraKey.VALID to false)
            }
            return mapOf(
                CameraKey.VALID to true,
                CameraKey.WIDTH to inspected.width,
                CameraKey.HEIGHT to inspected.height,
                CameraKey.FPS to inspected.fps,
                CameraKey.DURATION_MS to inspected.durationMs,
                CameraKey.ORIENTATION_DEGREES to inspected.orientationDegrees,
                CameraKey.POSTER_BMP_BYTES to inspected.posterBmpBytes,
                CameraKey.IS_10_BIT_LOG to inspected.is10BitLog,
                CameraKey.LOG_SOURCE to inspected.logSource,
            )
        }
    }
}
