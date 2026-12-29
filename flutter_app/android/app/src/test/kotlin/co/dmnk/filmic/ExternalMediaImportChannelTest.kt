package co.dmnk.filmic

import android.os.Build
import android.provider.MediaStore
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * JVM unit tests for [ExternalMediaImportChannel] cold-boot queuing, `notImplemented()`/`error()`
 * re-queue recovery, and `detach()` executor lifecycle cleanup.
 */
class ExternalMediaImportChannelTest {

    private class RecordingTransport : ExternalImportTransport {
        var activeHandler: MethodChannel.MethodCallHandler? = null
        val invocations = CopyOnWriteArrayList<Pair<List<Map<String, String>>, MethodChannel.Result>>()

        override fun setHandler(handler: MethodChannel.MethodCallHandler?) {
            activeHandler = handler
        }

        override fun invokeOnExternalFilesOpened(
            payloads: List<Map<String, String>>,
            result: MethodChannel.Result,
        ) {
            invocations.add(payloads to result)
        }
    }

    private fun consumePending(channel: ExternalMediaImportChannel): List<Map<String, String>> {
        var captured: List<Map<String, String>>? = null
        channel.onMethodCall(
            MethodCall(ExternalMediaImportChannel.METHOD_CONSUME_PENDING_IMPORTS, null),
            object : MethodChannel.Result {
                override fun success(result: Any?) {
                    captured = (result as? List<*>)?.mapNotNull { entry ->
                        val rawMap = entry as? Map<*, *> ?: return@mapNotNull null
                        buildMap {
                            for ((k, v) in rawMap) {
                                if (k is String && v is String) {
                                    put(k, v)
                                }
                            }
                        }
                    }
                }

                override fun error(code: String, message: String?, details: Any?) {
                    throw AssertionError("unexpected error: $code $message")
                }

                override fun notImplemented() {
                    throw AssertionError("consumePendingImports unexpectedly notImplemented")
                }
            },
        )
        return requireNotNull(captured)
    }

    @Test
    fun coldBootStagesBeforeConsumePendingAreQueuedUntilDartReadyThenDeliveredLive() {
        val mainQueue = CopyOnWriteArrayList<Runnable>()
        val createdExecutors = ArrayList<ExecutorService>()
        val channel = ExternalMediaImportChannel(
            appContext = null,
            postToMainThread = { mainQueue.add(it) },
            executorFactory = {
                Executors.newSingleThreadExecutor().also { createdExecutors.add(it) }
            },
        )
        try {
            val transport = RecordingTransport()
            channel.attachTransport(transport)

            val coldPayload = listOf(mapOf(KEY_PATH to "/cache/incoming_imports/cold.dng", KEY_FILE_NAME to "cold.dng"))
            val stagedLatch = CountDownLatch(1)
            channel.enqueueStagingTask {
                stagedLatch.countDown()
                coldPayload
            }
            assertTrue(stagedLatch.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            drainMainQueue(mainQueue)

            // Before Dart calls consumePendingImports, nothing is pushed over the MethodChannel.
            assertTrue(transport.invocations.isEmpty())

            // Cold-boot consume drains queued payloads and arms live delivery.
            val consumed = consumePending(channel)
            assertEquals(coldPayload, consumed)
            assertTrue(consumePending(channel).isEmpty())

            // Warm intent after consumePendingImports pushes immediately.
            val warmPayload = listOf(mapOf(KEY_PATH to "/cache/incoming_imports/warm.dng", KEY_FILE_NAME to "warm.dng"))
            val warmLatch = CountDownLatch(1)
            channel.enqueueStagingTask {
                warmLatch.countDown()
                warmPayload
            }
            assertTrue(warmLatch.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            drainMainQueue(mainQueue)

            assertEquals(1, transport.invocations.size)
            assertEquals(warmPayload, transport.invocations[0].first)
            transport.invocations[0].second.success(null)
            assertTrue(consumePending(channel).isEmpty())
        } finally {
            channel.detach()
            createdExecutors.forEach { it.shutdownNow() }
        }
    }

    @Test
    fun notImplementedAndErrorCallbacksRequeuePayloadsWithoutDropping() {
        val mainQueue = CopyOnWriteArrayList<Runnable>()
        val createdExecutors = ArrayList<ExecutorService>()
        val channel = ExternalMediaImportChannel(
            appContext = null,
            postToMainThread = { mainQueue.add(it) },
            executorFactory = {
                Executors.newSingleThreadExecutor().also { createdExecutors.add(it) }
            },
        )
        try {
            val transport = RecordingTransport()
            channel.attachTransport(transport)
            assertTrue(consumePending(channel).isEmpty())

            // 1. Error callback re-queues payload so a later consume recovers it.
            val errorPayload = listOf(mapOf(KEY_PATH to "/cache/incoming_imports/err.jpg", KEY_FILE_NAME to "err.jpg"))
            val errLatch = CountDownLatch(1)
            channel.enqueueStagingTask {
                errLatch.countDown()
                errorPayload
            }
            assertTrue(errLatch.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            drainMainQueue(mainQueue)
            assertEquals(1, transport.invocations.size)
            transport.invocations[0].second.error("IO_ERR", "transient failure", null)
            assertEquals(errorPayload, consumePending(channel))

            // 2. notImplemented() re-queues payload AND resets dartListenerReady to false.
            val unreadyPayload = listOf(mapOf(KEY_PATH to "/cache/incoming_imports/unready.dng", KEY_FILE_NAME to "unready.dng"))
            val unreadyLatch = CountDownLatch(1)
            channel.enqueueStagingTask {
                unreadyLatch.countDown()
                unreadyPayload
            }
            assertTrue(unreadyLatch.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            drainMainQueue(mainQueue)
            assertEquals(2, transport.invocations.size)
            transport.invocations[1].second.notImplemented()

            // Next intent while listener is unready must queue directly without invoking channel.
            val queuedFollowUp = listOf(mapOf(KEY_PATH to "/cache/incoming_imports/next.dng", KEY_FILE_NAME to "next.dng"))
            val followUpLatch = CountDownLatch(1)
            channel.enqueueStagingTask {
                followUpLatch.countDown()
                queuedFollowUp
            }
            assertTrue(followUpLatch.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            drainMainQueue(mainQueue)
            assertEquals(2, transport.invocations.size)

            assertEquals(unreadyPayload + queuedFollowUp, consumePending(channel))
        } finally {
            channel.detach()
            createdExecutors.forEach { it.shutdownNow() }
        }
    }

    @Test
    fun detachShutsDownExecutorClearsHandlerAndReattachRecreatesExecutorSafely() {
        val mainQueue = CopyOnWriteArrayList<Runnable>()
        val createdExecutors = ArrayList<ExecutorService>()
        val channel = ExternalMediaImportChannel(
            appContext = null,
            postToMainThread = { mainQueue.add(it) },
            executorFactory = {
                Executors.newSingleThreadExecutor().also { createdExecutors.add(it) }
            },
        )
        try {
            val firstTransport = RecordingTransport()
            channel.attachTransport(firstTransport)
            assertEquals(1, createdExecutors.size)
            val firstExecutor = createdExecutors[0]
            assertFalse(firstExecutor.isShutdown)
            assertEquals(channel, firstTransport.activeHandler)

            channel.detach()
            assertTrue(firstExecutor.isShutdown)
            assertNull(firstTransport.activeHandler)

            // Post-detach enqueue is safely ignored without throwing or spawning a new executor.
            var ranAfterDetach = false
            channel.enqueueStagingTask {
                ranAfterDetach = true
                emptyList()
            }
            assertFalse(ranAfterDetach)
            assertEquals(1, createdExecutors.size)

            // Re-attaching creates a fresh active executor and resets readiness until consumed.
            val secondTransport = RecordingTransport()
            channel.attachTransport(secondTransport)
            assertEquals(2, createdExecutors.size)
            val secondExecutor = createdExecutors[1]
            assertNotSame(firstExecutor, secondExecutor)
            assertFalse(secondExecutor.isShutdown)

            val reattachedPayload = listOf(mapOf(KEY_PATH to "/cache/incoming_imports/reattach.dng", KEY_FILE_NAME to "reattach.dng"))
            val latch = CountDownLatch(1)
            channel.enqueueStagingTask {
                latch.countDown()
                reattachedPayload
            }
            assertTrue(latch.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            drainMainQueue(mainQueue)
            assertTrue(secondTransport.invocations.isEmpty())
            assertEquals(reattachedPayload, consumePending(channel))
        } finally {
            channel.detach()
            createdExecutors.forEach { it.shutdownNow() }
        }
    }

    @Test
    fun vendorRawMimeFallbackAndMediaStoreNegativeResolutionPreserveExtensions() {
        assertEquals(".dng", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-adobe-dng"))
        assertEquals(".cr2", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-canon-cr2"))
        assertEquals(".cr3", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-canon-cr3"))
        assertEquals(".nef", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-nikon-nef"))
        assertEquals(".arw", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-sony-arw"))
        assertEquals(".orf", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-olympus-orf"))
        assertEquals(".rw2", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-panasonic-rw2"))
        assertEquals(".raf", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-fuji-raf"))
        assertEquals(".pef", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-pentax-pef"))
        assertEquals(".srw", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/x-samsung-srw"))
        assertEquals(".filmic", ExternalMediaImportChannel.resolveFallbackExtensionForMime("application/vnd.filmic.recipe+json"))
        assertEquals(".cube", ExternalMediaImportChannel.resolveFallbackExtensionForMime("application/x-cube-lut"))
        assertEquals(".heic", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/heic"))
        assertEquals(".jxl", ExternalMediaImportChannel.resolveFallbackExtensionForMime("image/jxl"))
        assertEquals(".jpg", ExternalMediaImportChannel.resolveFallbackExtensionForMime(null))

        val deepLinkDir = java.nio.file.Files.createTempDirectory("filmic_deeplink_test").toFile()
        try {
            val rawLink = "filmic://recipe?json=%7B%22filmStock%22%3A%22Golden200%22%7D"
            val staged = ExternalMediaImportChannel.stageDeepLinkPayload(deepLinkDir, rawLink)
            val stagedMap = requireNotNull(staged)
            val stagedPath = requireNotNull(stagedMap[KEY_PATH])
            val stagedName = requireNotNull(stagedMap[KEY_FILE_NAME])
            assertTrue(stagedPath.contains("/incoming_imports/"))
            assertTrue(stagedName.endsWith(".filmic"))
            assertEquals(rawLink, java.io.File(stagedPath).readText(Charsets.UTF_8))

            val httpsLink = "https://domenukk.github.io/filmic/app/?recipe=%7B%22film_stock%22%3A%22Golden200%22%7D"
            val stagedHttps = ExternalMediaImportChannel.stageDeepLinkPayload(deepLinkDir, httpsLink)
            val stagedHttpsMap = requireNotNull(stagedHttps)
            val stagedHttpsPath = requireNotNull(stagedHttpsMap[KEY_PATH])
            assertTrue(requireNotNull(stagedHttpsMap[KEY_FILE_NAME]).endsWith(".filmic"))
            assertEquals(httpsLink, java.io.File(stagedHttpsPath).readText(Charsets.UTF_8))

            assertNull(ExternalMediaImportChannel.stageDeepLinkPayload(deepLinkDir, "https://example.com/recipe"))
            assertTrue(ExternalMediaImportChannel.isRecipeDeepLinkUri("https://dmnk.co/filmic/app?recipe=1"))
            assertFalse(ExternalMediaImportChannel.isRecipeDeepLinkUri("http://dmnk.co/filmic/app?recipe=1"))
            assertFalse(ExternalMediaImportChannel.isRecipeDeepLinkUri("https://evil.com/filmic/app?recipe=1"))
            assertFalse(ExternalMediaImportChannel.isRecipeDeepLinkUri("https://dmnk.co/filmic/app2?recipe=1"))
            assertFalse(ExternalMediaImportChannel.isRecipeDeepLinkUri("https://dmnk.co/other?recipe=1"))

            assertTrue(ExternalMediaImportChannel.isDisallowedImportUri("file", null, "co.dmnk.filmic.fileprovider"))
            assertTrue(
                ExternalMediaImportChannel.isDisallowedImportUri(
                    "content",
                    "co.dmnk.filmic.fileprovider",
                    "co.dmnk.filmic.fileprovider",
                ),
            )
            assertFalse(
                ExternalMediaImportChannel.isDisallowedImportUri(
                    "content",
                    "media",
                    "co.dmnk.filmic.fileprovider",
                ),
            )

            val longMultibyte = "\uD83D\uDCF7".repeat(100) + ".dng"
            val truncated = ExternalMediaImportChannel.truncateDisplayName(longMultibyte)
            assertTrue(truncated.endsWith(".dng"))
            assertTrue(
                truncated.removeSuffix(".dng").toByteArray(Charsets.UTF_8).size <=
                    ExternalMediaImportChannel.MAX_DISPLAY_NAME_STEM_UTF8_BYTES,
            )

            val exactBytes = ByteArray(16) { it.toByte() }
            val out = java.io.ByteArrayOutputStream()
            assertEquals(16L, ExternalMediaImportChannel.copyBounded(exactBytes.inputStream(), out, 16L))
            var threwOverflow = false
            try {
                ExternalMediaImportChannel.copyBounded(exactBytes.inputStream(), java.io.ByteArrayOutputStream(), 15L)
            } catch (_: java.io.IOException) {
                threwOverflow = true
            }
            assertTrue(threwOverflow)
        } finally {
            deepLinkDir.deleteRecursively()
        }

        val tempDir = java.nio.file.Files.createTempDirectory("filmic_raw_ext_test").toFile()
        try {
            val orfStoredAsNegative = java.io.File(tempDir, "negative.dng").apply {
                writeBytes("IIRO\u0008\u0000\u0000\u0000".toByteArray(Charsets.ISO_8859_1))
            }
            val cr2Exported = java.io.File(tempDir, "FMC_20261126_120000.cr2").apply {
                writeBytes("II*\u0000\u0010\u0000\u0000\u0000CR\u0002\u0000".toByteArray(Charsets.ISO_8859_1))
            }
            val nefExported = java.io.File(tempDir, "FMC_20261126_120001.nef").apply {
                writeBytes(byteArrayOf(0x4D, 0x4D, 0x00, 0x2A, 0x00, 0x00, 0x00, 0x08))
            }

            var rejectedImagesCount = 0
            val savedItems = ArrayList<Triple<MediaCollectionKind, String, String>>()
            val writer = SystemMediaStoreWriter(
                object : MediaStoreOps {
                    override fun openTruncatedOutputStream(uriString: String) = null
                    override fun insertPendingItem(
                        collection: MediaCollectionKind,
                        displayName: String,
                        mimeType: String,
                        relativePath: String,
                        capturedAtEpochMs: Long?,
                    ): String {
                        if (collection == MediaCollectionKind.IMAGES && mimeType != SystemMediaStoreWriter.MIME_TYPE_DNG) {
                            rejectedImagesCount += 1
                            throw IllegalArgumentException("Unsupported MIME type $mimeType")
                        }
                        savedItems.add(Triple(collection, displayName, mimeType))
                        return "content://media/external/downloads/${savedItems.size}"
                    }

                    override fun openInsertOutputStream(uriString: String) = java.io.ByteArrayOutputStream()
                    override fun publishPendingItem(uriString: String) {}
                    override fun deleteUri(uriString: String) = 1
                },
            )

            assertEquals("orf" to SystemMediaStoreWriter.MIME_TYPE_ORF, writer.resolveRawNegativeExtensionAndMime(orfStoredAsNegative))
            assertEquals("cr2" to SystemMediaStoreWriter.MIME_TYPE_CR2, writer.resolveRawNegativeExtensionAndMime(cr2Exported))
            assertEquals("nef" to SystemMediaStoreWriter.MIME_TYPE_NEF, writer.resolveRawNegativeExtensionAndMime(nefExported))

            writer.saveToSystemLibrary(
                jpegPath = null,
                basename = "FMC_20261126_120000",
                dngPath = orfStoredAsNegative.absolutePath,
            )
            assertEquals(1, rejectedImagesCount)
            assertEquals(1, savedItems.size)
            assertEquals(MediaCollectionKind.DOWNLOADS, savedItems[0].first)
            assertEquals("FMC_20261126_120000.orf", savedItems[0].second)
            assertEquals(SystemMediaStoreWriter.MIME_TYPE_ORF, savedItems[0].third)
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun shouldRequestOriginalMediaLocationRequiresApi29MediaStoreAuthorityAndPermission() {
        assertTrue(
            ExternalMediaImportChannel.shouldRequestOriginalMediaLocation(
                sdkInt = Build.VERSION_CODES.Q,
                uriAuthority = MediaStore.AUTHORITY,
                hasMediaLocationPermission = true,
            ),
        )
        assertFalse(
            ExternalMediaImportChannel.shouldRequestOriginalMediaLocation(
                sdkInt = Build.VERSION_CODES.P,
                uriAuthority = MediaStore.AUTHORITY,
                hasMediaLocationPermission = true,
            ),
        )
        assertFalse(
            ExternalMediaImportChannel.shouldRequestOriginalMediaLocation(
                sdkInt = Build.VERSION_CODES.Q,
                uriAuthority = MediaStore.AUTHORITY,
                hasMediaLocationPermission = false,
            ),
        )
        assertFalse(
            ExternalMediaImportChannel.shouldRequestOriginalMediaLocation(
                sdkInt = Build.VERSION_CODES.Q,
                uriAuthority = "com.android.providers.downloads.documents",
                hasMediaLocationPermission = true,
            ),
        )
        assertTrue(
            ExternalMediaImportChannel.shouldPromptForMediaLocation(
                sdkInt = Build.VERSION_CODES.Q,
                uriAuthority = MediaStore.AUTHORITY,
                hasMediaLocationPermission = false,
            ),
        )
        assertFalse(
            ExternalMediaImportChannel.shouldPromptForMediaLocation(
                sdkInt = Build.VERSION_CODES.Q,
                uriAuthority = MediaStore.AUTHORITY,
                hasMediaLocationPermission = true,
            ),
        )
        assertFalse(
            ExternalMediaImportChannel.shouldPromptForMediaLocation(
                sdkInt = Build.VERSION_CODES.P,
                uriAuthority = MediaStore.AUTHORITY,
                hasMediaLocationPermission = false,
            ),
        )
    }

    @Test
    fun hostJniPinnedAxisAeLocksOnFrameOneAndYPlaneQrScannerHandlesNoQr() {
        val tvLocked = CameraSessionConfigurer.resolveBoundedAutoExposureBounds(
            meteredExposureTimeNs = 8_000_000L,
            meteredIso = 200,
            sensorMinExpNs = 100_000L,
            sensorMaxExpNs = 1_000_000_000L,
            sensorMinIso = 50,
            sensorMaxIso = 6400,
            minExposureTimeNs = 8_000_000L,
            maxExposureTimeNs = 8_000_000L,
            minIso = 0,
            maxIso = 1600,
            forceResolve = false,
        )
        assertEquals(8_000_000L to 200, tvLocked)
        assertFalse(
            CameraSessionConfigurer.evaluateClampedAeRelease(
                meteredExposureTimeNs = 8_000_000L,
                meteredIso = 200,
                sensorMinExpNs = 100_000L,
                sensorMaxExpNs = 1_000_000_000L,
                sensorMinIso = 50,
                sensorMaxIso = 6400,
                minExposureTimeNs = 8_000_000L,
                maxExposureTimeNs = 8_000_000L,
                minIso = 0,
                maxIso = 1600,
            ),
        )

        val isoLocked = CameraSessionConfigurer.resolveBoundedAutoExposureBounds(
            meteredExposureTimeNs = 4_000_000L,
            meteredIso = 400,
            sensorMinExpNs = 100_000L,
            sensorMaxExpNs = 1_000_000_000L,
            sensorMinIso = 50,
            sensorMaxIso = 6400,
            minExposureTimeNs = 0L,
            maxExposureTimeNs = 0L,
            minIso = 400,
            maxIso = 400,
            forceResolve = false,
        )
        assertEquals(4_000_000L to 400, isoLocked)

        // Real host-jni symbol `scanQrFromYPlaneDirectNative` links cleanly and returns null on uniform luma.
        val blankSize = 128 * 96
        val blankY = java.nio.ByteBuffer.allocateDirect(blankSize)
        repeat(blankSize) { blankY.put(210.toByte()) }
        blankY.flip()
        assertNull(
            FilmicNativePreviewBridge.scanQrFromYPlaneDirect(
                yBuffer = blankY,
                byteLimit = blankSize,
                width = 120,
                height = 96,
                rowStride = 128,
                pixelStride = 1,
                rotationDegrees = 90,
                cropFactor = 1.5,
            ),
        )
    }

    private fun drainMainQueue(queue: CopyOnWriteArrayList<Runnable>) {
        // Wait briefly for the background worker to finish posting after counting down its latch.
        val deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(POST_WAIT_MS)
        while (queue.isEmpty() && System.nanoTime() < deadline) {
            Thread.sleep(1L)
        }
        val snapshot = ArrayList(queue)
        queue.clear()
        snapshot.forEach { it.run() }
    }

    private companion object {
        const val KEY_PATH = "path"
        const val KEY_FILE_NAME = "fileName"
        const val LATCH_TIMEOUT_MS = 2_000L
        const val POST_WAIT_MS = 1_000L
    }
}
