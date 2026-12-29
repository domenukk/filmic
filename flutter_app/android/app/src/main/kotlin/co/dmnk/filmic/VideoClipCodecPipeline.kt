package co.dmnk.filmic

import android.media.Image
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.Build
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.CancellationException
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * Pipelined hardware [MediaCodec] decode + non-zero `cropRect` plane slicing + Rust direct-plane
 * grading + asynchronous encoder bitstream drain/mux pipeline shared by [VideoClipDeveloper].
 *
 * Overlaps three single-owner stages with strictly bounded (`<= 2`) in-flight decoder output
 * buffers so `MediaCodec` never exhausts its `Image` pool:
 * 1. **Decoder worker** (`FilmicClipDecode`): feeds [MediaExtractor] packets and dequeues up to
 *    [MAX_IN_FLIGHT_BUFFERS] in-trim output frames in deterministic PTS order.
 * 2. **Grader loop** (caller thread): grades each decoded [Image] directly into an encoder input
 *    [Image], releases the decoder buffer immediately, and reports monotonic progress/checkpoints.
 * 3. **Drain & mux worker** (`FilmicClipDrain`): drains encoded bitstream packets and interleaves
 *    AAC audio into `MediaMuxer` concurrently with the next frame's decode + grade.
 */
internal object VideoClipCodecPipeline {
    private const val TAG = "FilmicVideoDeveloper"
    private const val VIDEO_MIME_PREFIX = "video/"
    private const val DECODE_THREAD_NAME = "FilmicClipDecode"
    private const val DRAIN_THREAD_NAME = "FilmicClipDrain"
    private const val ROTATION_0_DEGREES = 0
    private const val DECODER_TIMEOUT_US = 10_000L
    private const val DECODER_STALL_TIMEOUT_MS = 5_000L
    private const val QUEUE_POLL_MS = 25L
    private const val DRAIN_WAIT_MS = 10L
    private const val WORKER_JOIN_TIMEOUT_MS = 3_000L
    private const val MAX_ENCODER_INPUT_ATTEMPTS = 40
    private const val P010_BYTES_PER_SAMPLE = 2
    private const val CHROMA_SUBSAMPLE_FACTOR = 2
    private const val FULL_TURN_DEGREES = 360
    private const val MIN_PTS_STEP_US = 1L

    /** Strict upper bound on simultaneously held decoder output buffers (`MediaCodec` `Image` slots). */
    internal const val MAX_IN_FLIGHT_BUFFERS = 2

    /** Validated byte offsets into Y, U, and V decoder output planes for a non-zero `cropRect`. */
    internal data class CropPlaneByteOffsets(
        val yOffsetBytes: Int,
        val uOffsetBytes: Int,
        val vOffsetBytes: Int,
    )

    /** Immutable per-frame colorimetry snapshot passed safely from the decoder thread to grading. */
    private data class DecodedColorSnapshot(
        val standard: Int,
        val transfer: Int,
        val fullRange: Boolean,
        val containerRotationDegrees: Int,
    )

    /** Single in-flight decoded frame slot holding one `MediaCodec` output buffer index. */
    private data class DecodedOutputSlot(
        val outputIndex: Int,
        val safePtsUs: Long,
        val extraRotationDegrees: Int,
        val color: DecodedColorSnapshot,
    )

    private sealed interface StageEnvelope<out T> {
        data class Item<T>(val value: T) : StageEnvelope<T>
        data object EndOfStream : StageEnvelope<Nothing>
    }

    /** Execution summary returned by [runBoundedPipelinedStages]. */
    internal data class PipelinedRunSummary(
        val processedCount: Int,
        val peakInFlight: Int,
        val drainedTicks: Int,
    )

    /**
     * Bounded single-thread encoder bitstream drain + audio interleave worker. Keeps all
     * `encoder.dequeueOutputBuffer` and `audioRemuxer.muxUpTo` calls single-thread-confined while
     * running concurrently with decode + Rust/GPU frame grading.
     */
    internal class AsyncDrainWorker(
        threadName: String = DRAIN_THREAD_NAME,
        maxQueueDepth: Int = MAX_IN_FLIGHT_BUFFERS,
        private val drainStep: (Long) -> Unit,
    ) : AutoCloseable {
        private val queue = LinkedBlockingQueue<StageEnvelope<Long>>(maxQueueDepth.coerceAtLeast(1))
        private val aborted = AtomicBoolean(false)
        private val closed = AtomicBoolean(false)
        private val failureRef = AtomicReference<Throwable?>(null)
        private val completedCycles = AtomicLong(0L)
        private val cycleLock = ReentrantLock()
        private val cycleCondition = cycleLock.newCondition()
        private val drainedTickCounter = AtomicInteger(0)
        private val executor: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, threadName).apply { isDaemon = true }
        }

        val drainedTicks: Int
            get() = drainedTickCounter.get()

        init {
            executor.execute(::runLoop)
        }

        private fun runLoop() {
            var lastPtsUs = 0L
            try {
                while (!aborted.get()) {
                    val envelope = queue.poll(QUEUE_POLL_MS, TimeUnit.MILLISECONDS) ?: continue
                    when (envelope) {
                        is StageEnvelope.Item -> {
                            lastPtsUs = maxOf(lastPtsUs, envelope.value)
                            drainStep(lastPtsUs)
                            drainedTickCounter.incrementAndGet()
                            signalCycleComplete()
                        }
                        StageEnvelope.EndOfStream -> {
                            drainStep(lastPtsUs)
                            signalCycleComplete()
                            return
                        }
                    }
                }
            } catch (interrupted: InterruptedException) {
                Thread.currentThread().interrupt()
                if (!aborted.get()) {
                    failureRef.compareAndSet(
                        null,
                        CancellationException("Encoder drain worker interrupted").apply {
                            initCause(interrupted)
                        },
                    )
                }
            } catch (err: Throwable) {
                failureRef.compareAndSet(null, err)
            } finally {
                signalCycleComplete()
            }
        }

        private fun signalCycleComplete() {
            cycleLock.withLock {
                completedCycles.incrementAndGet()
                cycleCondition.signalAll()
            }
        }

        fun submitPts(ptsUs: Long) {
            throwIfFailed()
            while (!aborted.get()) {
                if (Thread.currentThread().isInterrupted) {
                    throw CancellationException("Video clip drain submit interrupted")
                }
                throwIfFailed()
                try {
                    if (queue.offer(StageEnvelope.Item(ptsUs), QUEUE_POLL_MS, TimeUnit.MILLISECONDS)) {
                        return
                    }
                } catch (err: InterruptedException) {
                    Thread.currentThread().interrupt()
                    throw CancellationException("Video clip drain submit interrupted").apply {
                        initCause(err)
                    }
                }
            }
            throwIfFailed()
        }

        /** Requests an immediate encoder output drain cycle when encoder input buffers are full. */
        fun nudgeAndAwaitCycle(fallbackPtsUs: Long) {
            throwIfFailed()
            val before = completedCycles.get()
            queue.offer(StageEnvelope.Item(fallbackPtsUs))
            cycleLock.withLock {
                if (completedCycles.get() == before && failureRef.get() == null && !aborted.get()) {
                    try {
                        cycleCondition.await(DRAIN_WAIT_MS, TimeUnit.MILLISECONDS)
                    } catch (err: InterruptedException) {
                        Thread.currentThread().interrupt()
                        throw CancellationException("Interrupted waiting for encoder drain").apply {
                            initCause(err)
                        }
                    }
                }
            }
            throwIfFailed()
        }

        fun throwIfFailed() {
            failureRef.get()?.let { throw it }
        }

        fun abort() {
            if (aborted.compareAndSet(false, true)) {
                queue.clear()
                executor.shutdownNow()
                signalCycleComplete()
            }
        }

        fun finishAndJoin() {
            if (!closed.compareAndSet(false, true)) {
                throwIfFailed()
                return
            }
            try {
                while (!aborted.get() && failureRef.get() == null) {
                    if (queue.offer(StageEnvelope.EndOfStream, QUEUE_POLL_MS, TimeUnit.MILLISECONDS)) {
                        break
                    }
                }
                executor.shutdown()
                if (!executor.awaitTermination(WORKER_JOIN_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
                    aborted.set(true)
                    executor.shutdownNow()
                    executor.awaitTermination(WORKER_JOIN_TIMEOUT_MS, TimeUnit.MILLISECONDS)
                }
            } catch (err: InterruptedException) {
                aborted.set(true)
                executor.shutdownNow()
                Thread.currentThread().interrupt()
                throw CancellationException("Interrupted flushing encoder drain worker").apply {
                    initCause(err)
                }
            }
            throwIfFailed()
        }

        override fun close() {
            if (!closed.compareAndSet(false, true)) {
                return
            }
            aborted.set(true)
            queue.clear()
            executor.shutdownNow()
            try {
                executor.awaitTermination(WORKER_JOIN_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            } catch (err: InterruptedException) {
                Log.d(TAG, "Drain worker join interrupted: ${err.message}")
                Thread.currentThread().interrupt()
            }
        }
    }

    /**
     * Runs a bounded 3-stage pipeline (`produce` -> `consume` -> `drainStep`) guaranteeing:
     * - At most [maxInFlight] produced items are unreleased at any instant,
     * - Strict FIFO delivery order from `produce` to `consume` to `drainStep`,
     * - Deterministic `releaseItem` execution for every produced item on normal exit, cancellation,
     *   or exception in any of the three stages,
     * - Complete worker thread termination before returning (zero leaked threads).
     */
    internal fun <T : Any> runBoundedPipelinedStages(
        maxInFlight: Int = MAX_IN_FLIGHT_BUFFERS,
        produce: (emit: (T) -> Boolean, isAborted: () -> Boolean) -> Unit,
        consume: (item: T, index: Int, drainWorker: AsyncDrainWorker) -> Long?,
        drainStep: (ptsUs: Long) -> Unit,
        releaseItem: (T) -> Unit,
    ): PipelinedRunSummary {
        val safeCap = maxInFlight.coerceIn(1, MAX_IN_FLIGHT_BUFFERS)
        val permits = Semaphore(safeCap)
        val queue = LinkedBlockingQueue<StageEnvelope<T>>(safeCap + 1)
        val aborted = AtomicBoolean(false)
        val producerFailure = AtomicReference<Throwable?>(null)
        val currentInFlight = AtomicInteger(0)
        val peakInFlight = AtomicInteger(0)
        val drainWorker = AsyncDrainWorker(maxQueueDepth = safeCap, drainStep = drainStep)
        val decodeExecutor = Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, DECODE_THREAD_NAME).apply { isDaemon = true }
        }

        fun releaseTracked(item: T) {
            try {
                runCatching { releaseItem(item) }
                    .onFailure { err -> Log.d(TAG, "Decoded slot release ignored: ${err.message}") }
            } finally {
                currentInFlight.decrementAndGet()
                permits.release()
            }
        }

        val emitItem: (T) -> Boolean = emit@{ item ->
            var acquired = false
            try {
                while (!aborted.get()) {
                    if (Thread.currentThread().isInterrupted) {
                        runCatching { releaseItem(item) }
                            .onFailure { err -> Log.d(TAG, "Cancelled slot release ignored: ${err.message}") }
                        throw CancellationException("Video clip decode interrupted")
                    }
                    if (permits.tryAcquire(QUEUE_POLL_MS, TimeUnit.MILLISECONDS)) {
                        acquired = true
                        break
                    }
                }
                if (!acquired || aborted.get()) {
                    if (acquired) {
                        permits.release()
                        acquired = false
                    }
                    runCatching { releaseItem(item) }
                        .onFailure { err -> Log.d(TAG, "Aborted slot release ignored: ${err.message}") }
                    return@emit false
                }
                val inFlightNow = currentInFlight.incrementAndGet()
                peakInFlight.accumulateAndGet(inFlightNow, ::maxOf)
                if (aborted.get() || !queue.offer(StageEnvelope.Item(item))) {
                    releaseTracked(item)
                    return@emit false
                }
                true
            } catch (interrupted: InterruptedException) {
                Thread.currentThread().interrupt()
                if (acquired) {
                    permits.release()
                }
                runCatching { releaseItem(item) }
                    .onFailure { err -> Log.d(TAG, "Interrupted slot release ignored: ${err.message}") }
                throw CancellationException("Video clip decode interrupted").apply {
                    initCause(interrupted)
                }
            } catch (err: Throwable) {
                if (acquired) {
                    permits.release()
                }
                throw err
            }
        }

        decodeExecutor.execute {
            try {
                produce(emitItem) { aborted.get() }
            } catch (err: Throwable) {
                if (!aborted.get()) {
                    producerFailure.compareAndSet(null, err)
                }
            } finally {
                while (!aborted.get()) {
                    if (queue.offer(StageEnvelope.EndOfStream)) {
                        break
                    }
                    try {
                        Thread.sleep(1L)
                    } catch (err: InterruptedException) {
                        Log.d(TAG, "Decode EOS enqueue interrupted: ${err.message}")
                        Thread.currentThread().interrupt()
                        break
                    }
                }
            }
        }

        var processedCount = 0
        var primaryError: Throwable? = null
        try {
            var done = false
            while (!done) {
                if (Thread.currentThread().isInterrupted) {
                    throw CancellationException("Video clip decode interrupted")
                }
                drainWorker.throwIfFailed()
                val envelope = try {
                    queue.poll(QUEUE_POLL_MS, TimeUnit.MILLISECONDS)
                } catch (err: InterruptedException) {
                    Thread.currentThread().interrupt()
                    throw CancellationException("Video clip decode interrupted").apply {
                        initCause(err)
                    }
                }
                if (envelope == null) {
                    producerFailure.get()?.let { throw it }
                    if (decodeExecutor.isTerminated && queue.isEmpty()) {
                        done = true
                    }
                    continue
                }
                when (envelope) {
                    is StageEnvelope.Item -> {
                        val item = envelope.value
                        val emittedPtsUs: Long? = try {
                            consume(item, processedCount, drainWorker)
                        } finally {
                            releaseTracked(item)
                        }
                        if (emittedPtsUs == null) {
                            aborted.set(true)
                            done = true
                        } else {
                            processedCount += 1
                            drainWorker.submitPts(emittedPtsUs)
                        }
                    }
                    StageEnvelope.EndOfStream -> {
                        producerFailure.get()?.let { throw it }
                        done = true
                    }
                }
            }
            producerFailure.get()?.let { throw it }
            if (!aborted.get()) {
                drainWorker.finishAndJoin()
            }
        } catch (err: Throwable) {
            primaryError = err
            aborted.set(true)
            drainWorker.abort()
        } finally {
            aborted.set(true)
            decodeExecutor.shutdownNow()
            var joinInterrupted = false
            try {
                decodeExecutor.awaitTermination(WORKER_JOIN_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            } catch (err: InterruptedException) {
                Log.d(TAG, "Decode worker join interrupted: ${err.message}")
                joinInterrupted = true
            }
            while (true) {
                val leftover = queue.poll() ?: break
                if (leftover is StageEnvelope.Item) {
                    releaseTracked(leftover.value)
                }
            }
            drainWorker.close()
            if (joinInterrupted) {
                Thread.currentThread().interrupt()
            }
        }
        primaryError?.let { throw it }
        return PipelinedRunSummary(
            processedCount = processedCount,
            peakInFlight = peakInFlight.get(),
            drainedTicks = drainWorker.drainedTicks,
        )
    }

    /**
     * Computes byte offsets for `[cropLeft, cropTop]` across 4:2:0 Y, U, and V planes (both 8-bit
     * `YUV_420_888` and 10-bit `P010` where `yPixelStride == 2` and `u/vPixelStride == 4`),
     * returning `null` if the crop or strides are invalid or out of bounds.
     */
    internal fun computeCropPlaneByteOffsets(
        cropLeft: Int,
        cropTop: Int,
        cropWidth: Int,
        cropHeight: Int,
        yRowStride: Int,
        yPixelStride: Int,
        uRowStride: Int,
        uPixelStride: Int,
        vRowStride: Int,
        vPixelStride: Int,
        yLimitBytes: Int,
        uLimitBytes: Int,
        vLimitBytes: Int,
    ): CropPlaneByteOffsets? {
        if (cropLeft < 0 || cropTop < 0 || cropWidth <= 0 || cropHeight <= 0) {
            return null
        }
        if (yRowStride <= 0 || yPixelStride <= 0 ||
            uRowStride <= 0 || uPixelStride <= 0 ||
            vRowStride <= 0 || vPixelStride <= 0
        ) {
            return null
        }
        val chromaLeft = cropLeft / CHROMA_SUBSAMPLE_FACTOR
        val chromaTop = cropTop / CHROMA_SUBSAMPLE_FACTOR
        val yOffset = cropTop.toLong() * yRowStride.toLong() + cropLeft.toLong() * yPixelStride.toLong()
        val uOffset = chromaTop.toLong() * uRowStride.toLong() + chromaLeft.toLong() * uPixelStride.toLong()
        val vOffset = chromaTop.toLong() * vRowStride.toLong() + chromaLeft.toLong() * vPixelStride.toLong()
        if (yOffset < 0L || uOffset < 0L || vOffset < 0L ||
            yOffset >= yLimitBytes.toLong() || uOffset >= uLimitBytes.toLong() || vOffset >= vLimitBytes.toLong()
        ) {
            return null
        }
        return CropPlaneByteOffsets(
            yOffsetBytes = yOffset.toInt(),
            uOffsetBytes = uOffset.toInt(),
            vOffsetBytes = vOffset.toInt(),
        )
    }

    /**
     * Returns a direct [ByteBuffer] whose native base address (`GetDirectBufferAddress`) starts at
     * [offsetBytes] without mutating [buffer]'s position or limit.
     */
    internal fun sliceDirectPlaneBuffer(buffer: ByteBuffer, offsetBytes: Int): ByteBuffer {
        if (offsetBytes == 0 && buffer.position() == 0) {
            return buffer
        }
        val dup = buffer.duplicate()
        dup.position(offsetBytes)
        return dup.slice()
    }

    private fun readDecodedColor(format: MediaFormat, into: VideoClipDeveloper.DecodedColor) {
        VideoClipDeveloper.applyDecodedColorTags(
            into = into,
            colorStandard = if (format.containsKey(MediaFormat.KEY_COLOR_STANDARD)) {
                format.getInteger(MediaFormat.KEY_COLOR_STANDARD)
            } else {
                null
            },
            colorTransfer = if (format.containsKey(MediaFormat.KEY_COLOR_TRANSFER)) {
                format.getInteger(MediaFormat.KEY_COLOR_TRANSFER)
            } else {
                null
            },
            colorRange = if (format.containsKey(MediaFormat.KEY_COLOR_RANGE)) {
                format.getInteger(MediaFormat.KEY_COLOR_RANGE)
            } else {
                null
            },
        )
    }

    private fun VideoClipDeveloper.DecodedColor.snapshot(): DecodedColorSnapshot =
        DecodedColorSnapshot(
            standard = standard,
            transfer = transfer,
            fullRange = fullRange,
            containerRotationDegrees = containerRotationDegrees,
        )

    private fun readTrackRotationDegrees(trackFormat: MediaFormat): Int =
        if (trackFormat.containsKey(MediaFormat.KEY_ROTATION)) {
            VideoFrameGeometry.snapToQuarterTurn(trackFormat.getInteger(MediaFormat.KEY_ROTATION))
        } else {
            ROTATION_0_DEGREES
        }

    private fun isTenBitTrack(format: MediaFormat): Boolean {
        val mime = format.getString(MediaFormat.KEY_MIME)
        val profile = if (format.containsKey(MediaFormat.KEY_PROFILE)) format.getInteger(MediaFormat.KEY_PROFILE) else -1
        return mime == MediaFormat.MIMETYPE_VIDEO_HEVC && (
            profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10 ||
                profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10 ||
                profile == MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10HDR10Plus
            )
    }

    /** Computes the next strictly monotonic rebased presentation timestamp (µs) for trim + speed. */
    internal fun computeSafeRebasedPtsUs(
        rawPtsUs: Long,
        trimRangeUs: VideoClipDeveloper.VideoTrimRangeUs,
        previousPtsUs: Long,
    ): Long {
        val clampedRawUs = rawPtsUs.coerceAtLeast(0L)
        val rebasedPtsUs = trimRangeUs.scaleRebasedPtsUs(clampedRawUs - trimRangeUs.startUs)
        return if (previousPtsUs < 0L) {
            rebasedPtsUs
        } else {
            maxOf(rebasedPtsUs, previousPtsUs + MIN_PTS_STEP_US)
        }
    }

    internal fun developWithMediaCodec(
        session: VideoRecordingSession,
        sourceFile: File,
        state: VideoRecordingSession.ActiveRecordingState,
        encoder: MediaCodec,
        recipeJson: String,
        stockName: String?,
        totalFramesHint: Int,
        audioRemuxer: VideoAudioMuxFeed? = null,
        trimRangeUs: VideoClipDeveloper.VideoTrimRangeUs = VideoClipDeveloper.VideoTrimRangeUs(),
        onProgress: ((Double) -> Unit)?,
    ): VideoClipDeveloper.CodecDevelopResult {
        val extractor = MediaExtractor()
        var decoder: MediaCodec? = null
        val decodeNs = AtomicLong(0L)
        val encodeNs = AtomicLong(0L)
        val times = VideoClipDeveloper.DevelopStageTimes()
        val developStartMs = SystemClock.elapsedRealtime()
        val rotationSpans = Hlg10SurfaceRecording.readRotationSpansFromSidecar(sourceFile)
        val committedFrames = AtomicInteger(0)
        val firstFrameRejected = AtomicBoolean(false)
        try {
            extractor.setDataSource(sourceFile.absolutePath)
            val track = (0 until extractor.trackCount).firstOrNull { idx ->
                extractor.getTrackFormat(idx).getString(MediaFormat.KEY_MIME)?.startsWith(VIDEO_MIME_PREFIX) == true
            } ?: return VideoClipDeveloper.CodecDevelopResult.NOT_STARTED
            extractor.selectTrack(track)
            if (trimRangeUs.startUs > 0L) {
                extractor.seekTo(trimRangeUs.startUs, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
            }
            val trackFormat = extractor.getTrackFormat(track)
            val mime = trackFormat.getString(MediaFormat.KEY_MIME)
                ?: return VideoClipDeveloper.CodecDevelopResult.NOT_STARTED
            val tenBit = isTenBitTrack(trackFormat)
            val color = VideoClipDeveloper.defaultDecodedColor(
                tenBit = tenBit,
                containerRotationDegrees = readTrackRotationDegrees(trackFormat),
            )
            readDecodedColor(trackFormat, color)
            val colorFormat = if (tenBit && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                MediaCodecInfo.CodecCapabilities.COLOR_FormatYUVP010
            } else {
                MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible
            }
            trackFormat.setInteger(MediaFormat.KEY_COLOR_FORMAT, colorFormat)
            val codec = MediaCodec.createDecoderByType(mime)
            decoder = codec
            codec.configure(trackFormat, null, null, 0)
            codec.start()
            val totalFrames = totalFramesHint.coerceAtLeast(1)
            val latestColorSnapshot = AtomicReference(color.snapshot())

            runBoundedPipelinedStages<DecodedOutputSlot>(
                maxInFlight = MAX_IN_FLIGHT_BUFFERS,
                produce = { emit, isAborted ->
                    decodeTrackFrames(
                        session = session,
                        extractor = extractor,
                        codec = codec,
                        color = color,
                        latestColorSnapshot = latestColorSnapshot,
                        trimRangeUs = trimRangeUs,
                        rotationSpans = rotationSpans,
                        initialLastPtsUs = state.lastPtsUs,
                        decodeNs = decodeNs,
                        emit = emit,
                        isAborted = isAborted,
                    )
                },
                consume = consume@{ slot, frameIdx, drainWorker ->
                    VideoClipDeveloper.yieldToLiveRecording(session)
                    val queued = developDecodedOutput(
                        session = session,
                        state = state,
                        encoder = encoder,
                        decoder = codec,
                        slot = slot,
                        recipeJson = recipeJson,
                        stockName = stockName,
                        frameIdx = frameIdx,
                        times = times,
                        drainWorker = drainWorker,
                    )
                    if (!queued && frameIdx == 0) {
                        firstFrameRejected.set(true)
                        return@consume null
                    }
                    if (!queued) {
                        state.droppedFrames.incrementAndGet()
                    }
                    val nextCount = committedFrames.incrementAndGet()
                    onProgress?.invoke((nextCount.toDouble() / totalFrames).coerceAtMost(1.0))
                    slot.safePtsUs
                },
                drainStep = { maxQueuedPtsUs ->
                    val drainStartNs = System.nanoTime()
                    session.drainEncoderInternal(state, encoder, endOfStream = false)
                    audioRemuxer?.muxUpTo(
                        state,
                        state.lastMuxedVideoPtsUs.coerceAtLeast(maxQueuedPtsUs),
                    )
                    encodeNs.addAndGet(System.nanoTime() - drainStartNs)
                },
                releaseItem = { slot ->
                    codec.releaseOutputBuffer(slot.outputIndex, false)
                },
            )

            if (firstFrameRejected.get()) {
                return VideoClipDeveloper.CodecDevelopResult.NOT_STARTED
            }
            times.decodeNs += decodeNs.get()
            times.encodeNs += encodeNs.get()
            val finalColor = latestColorSnapshot.get()
            Log.i(
                TAG,
                "FilmicVideoDevelopStats: ${times.summary(SystemClock.elapsedRealtime() - developStartMs)} " +
                    "${state.encodeWidth}x${state.encodeHeight} via pipelined MediaCodec (10-bit=$tenBit, " +
                    "standard=${finalColor.standard}, transfer=${finalColor.transfer}, " +
                    "fullRange=${finalColor.fullRange}, rot=${finalColor.containerRotationDegrees})",
            )
            return VideoClipDeveloper.CodecDevelopResult.COMPLETED
        } catch (err: CancellationException) {
            throw err
        } catch (err: Exception) {
            if (committedFrames.get() == 0) {
                Log.w(TAG, "MediaCodec develop unavailable for ${sourceFile.name}, using frame retriever: ${err.message}")
                return VideoClipDeveloper.CodecDevelopResult.NOT_STARTED
            }
            throw err
        } finally {
            runCatching { decoder?.stop() }
                .onFailure { Log.d(TAG, "Decoder stop ignored: ${it.message}") }
            runCatching { decoder?.release() }
                .onFailure { Log.d(TAG, "Decoder release ignored: ${it.message}") }
            runCatching { extractor.release() }
                .onFailure { Log.d(TAG, "MediaExtractor release ignored: ${it.message}") }
        }
    }

    private fun decodeTrackFrames(
        session: VideoRecordingSession,
        extractor: MediaExtractor,
        codec: MediaCodec,
        color: VideoClipDeveloper.DecodedColor,
        latestColorSnapshot: AtomicReference<DecodedColorSnapshot>,
        trimRangeUs: VideoClipDeveloper.VideoTrimRangeUs,
        rotationSpans: List<Hlg10SurfaceRecording.RotationSpan>,
        initialLastPtsUs: Long,
        decodeNs: AtomicLong,
        emit: (DecodedOutputSlot) -> Boolean,
        isAborted: () -> Boolean,
    ) {
        val info = MediaCodec.BufferInfo()
        var inputDone = false
        var outputDone = false
        var decodedFrames = 0
        var lastScheduledPtsUs = initialLastPtsUs
        var lastProgressMs = SystemClock.elapsedRealtime()
        while (!outputDone && !isAborted()) {
            if (Thread.currentThread().isInterrupted) {
                throw CancellationException("Video clip decode interrupted")
            }
            if (VideoClipDeveloper.yieldToLiveRecording(session)) {
                lastProgressMs = SystemClock.elapsedRealtime()
            }
            check(SystemClock.elapsedRealtime() - lastProgressMs < DECODER_STALL_TIMEOUT_MS) {
                "Decoder stalled after $decodedFrames frames"
            }
            val decodeStartNs = System.nanoTime()
            if (!inputDone) {
                val inIdx = codec.dequeueInputBuffer(DECODER_TIMEOUT_US)
                if (inIdx >= 0) {
                    val buf = codec.getInputBuffer(inIdx)
                    val size = if (buf != null) extractor.readSampleData(buf, 0) else -1
                    if (size < 0) {
                        codec.queueInputBuffer(inIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                        inputDone = true
                    } else {
                        val sampleFlags = extractor.sampleFlags
                        if ((sampleFlags and MediaExtractor.SAMPLE_FLAG_ENCRYPTED) != 0) {
                            throw IllegalStateException("Encrypted video track is not supported for development")
                        }
                        codec.queueInputBuffer(inIdx, 0, size, extractor.sampleTime.coerceAtLeast(0L), 0)
                        extractor.advance()
                    }
                    lastProgressMs = SystemClock.elapsedRealtime()
                }
            }
            val outIdx = codec.dequeueOutputBuffer(info, DECODER_TIMEOUT_US)
            decodeNs.addAndGet(System.nanoTime() - decodeStartNs)
            when {
                outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    readDecodedColor(codec.outputFormat, color)
                    latestColorSnapshot.set(color.snapshot())
                }
                outIdx >= 0 -> {
                    lastProgressMs = SystemClock.elapsedRealtime()
                    val eos = (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0
                    val rawPtsUs = info.presentationTimeUs.coerceAtLeast(0L)
                    val beforeTrimStart = trimRangeUs.startUs > 0L && rawPtsUs < trimRangeUs.startUs
                    val afterTrimEnd = trimRangeUs.endUs != null && rawPtsUs > trimRangeUs.endUs
                    if (info.size > 0 && !beforeTrimStart && !afterTrimEnd) {
                        val safePtsUs = computeSafeRebasedPtsUs(
                            rawPtsUs = rawPtsUs,
                            trimRangeUs = trimRangeUs,
                            previousPtsUs = lastScheduledPtsUs,
                        )
                        lastScheduledPtsUs = safePtsUs
                        val extraRotation = Hlg10SurfaceRecording.extraRotationAtPtsUs(rotationSpans, rawPtsUs)
                        val slot = DecodedOutputSlot(
                            outputIndex = outIdx,
                            safePtsUs = safePtsUs,
                            extraRotationDegrees = extraRotation,
                            color = color.snapshot(),
                        )
                        if (!emit(slot)) {
                            return
                        }
                        decodedFrames += 1
                        lastProgressMs = SystemClock.elapsedRealtime()
                    } else {
                        codec.releaseOutputBuffer(outIdx, false)
                    }
                    outputDone = eos || afterTrimEnd
                }
            }
        }
    }

    private fun developDecodedOutput(
        session: VideoRecordingSession,
        state: VideoRecordingSession.ActiveRecordingState,
        encoder: MediaCodec,
        decoder: MediaCodec,
        slot: DecodedOutputSlot,
        recipeJson: String,
        stockName: String?,
        frameIdx: Int,
        times: VideoClipDeveloper.DevelopStageTimes,
        drainWorker: AsyncDrainWorker,
    ): Boolean {
        val image = decoder.getOutputImage(slot.outputIndex) ?: return false
        return image.use { decoded ->
            val crop = decoded.cropRect
            if (crop.left < 0 || crop.top < 0 || crop.width() <= 0 || crop.height() <= 0) {
                return@use false
            }
            val color = slot.color
            val ptsUs = slot.safePtsUs
            val decodedTenBit = decoded.planes[0].pixelStride >= P010_BYTES_PER_SAMPLE
            val baseRotation = VideoClipDeveloper.effectiveDecodedRotationDegrees(
                containerRotationDegrees = color.containerRotationDegrees,
                decodedWidth = crop.width(),
                decodedHeight = crop.height(),
                uprightEncodeWidth = state.encodeWidth,
                uprightEncodeHeight = state.encodeHeight,
            )
            val rotationDegrees = (baseRotation + slot.extraRotationDegrees) % FULL_TURN_DEGREES
            val startNs = System.nanoTime()
            state.lastPtsUs = ptsUs
            val writePlanes: (Image, Int, Int, Boolean) -> Boolean = { input, w, h, encoderTenBit ->
                FilmicNativePreviewBridge.developDecodedFrameIntoImage(
                    decoded = decoded,
                    decodedWidth = crop.width(),
                    decodedHeight = crop.height(),
                    decodedTenBit = decodedTenBit,
                    decodedColorStandard = color.standard,
                    decodedColorTransfer = color.transfer,
                    decodedFullRange = color.fullRange,
                    decodedRotationDegrees = rotationDegrees,
                    recipeJson = recipeJson,
                    stockName = stockName,
                    frameIndex = frameIdx.toLong(),
                    encoderInput = input,
                    encoderWidth = w,
                    encoderHeight = h,
                    encoderTenBit = encoderTenBit,
                    decodedCropLeft = crop.left,
                    decodedCropTop = crop.top,
                )
            }
            var result = session.queueImageFrameInternal(state, encoder, ptsUs, writePlanes)
            var attempts = 1
            while (result == VideoRecordingSession.ImageQueueResult.NO_INPUT_BUFFER &&
                attempts < MAX_ENCODER_INPUT_ATTEMPTS
            ) {
                drainWorker.nudgeAndAwaitCycle(ptsUs)
                result = session.queueImageFrameInternal(state, encoder, ptsUs, writePlanes)
                attempts += 1
            }
            val queued = result == VideoRecordingSession.ImageQueueResult.QUEUED
            times.gradeNs += System.nanoTime() - startNs
            if (queued) times.frames += 1
            queued
        }
    }
}
