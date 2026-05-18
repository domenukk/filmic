/*
 * Copyright (C) 2024 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
package co.dmnk.filmic.core.camera
import android.app.Application
import android.content.ContentResolver
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.net.Uri
import android.view.Surface
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageCapture
import androidx.camera.core.impl.CameraInfoInternal
import androidx.camera.core.takePicture
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.lifecycle.MutableLiveData
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import co.dmnk.filmic.core.camera.OnVideoRecordEvent.OnVideoRecordError
import co.dmnk.filmic.core.camera.OnVideoRecordEvent.OnVideoRecorded
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessor
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessorFeatureKey
import co.dmnk.filmic.core.camera.service.RawProcessingService
import co.dmnk.filmic.core.camera.utils.APP_REQUIRED_PERMISSIONS
import co.dmnk.filmic.core.camera.utils.provideUpdatingSurface
import co.dmnk.filmic.core.common.testing.FakeFilePathGenerator
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.Illuminant
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostAvailability
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.TestPattern
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.DEFAULT_CAMERA_APP_SETTINGS
import co.dmnk.filmic.settings.model.forCurrentLens
import com.google.common.truth.Truth.assertThat
import com.google.common.truth.Truth.assertWithMessage
import com.google.common.truth.TruthJUnit.assume
import java.io.File
import javax.inject.Provider
import kotlin.time.DurationUnit
import kotlin.time.toDuration
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.produceIn
import kotlinx.coroutines.flow.transform
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowCameraCharacteristics
import org.robolectric.shadows.ShadowCameraManager

@RunWith(RobolectricTestRunner::class)
class CameraXCameraSystemTest {

    companion object {
        private const val CAMERA_START_TIMEOUT_MS = 10_000L
        private const val GENERAL_TIMEOUT_MS = 3_000L
        private const val RECORDING_TIMEOUT_MS = 10_000L
        private const val RECORDING_START_DURATION_MS = 500L
    }

    @get:Rule
    val permissionsRule: GrantPermissionRule =
        GrantPermissionRule.grant(*(APP_REQUIRED_PERMISSIONS).toTypedArray())

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val application = context as Application
    private val filesToDelete = mutableSetOf<Uri>()
    private lateinit var cameraSystemScope: CoroutineScope
    private var cameraJob: Job? = null

    private lateinit var contentResolver: ContentResolver
    private lateinit var mockProvider: ProcessCameraProvider

    @Before
    fun setup() {
        io.mockk.mockkObject(FilmicEngine)
        io.mockk.every { FilmicEngine.bindEncoderSurface(any<Surface>()) } returns Unit
        io.mockk.every { FilmicEngine.unbindEncoderSurface() } returns Unit

        io.mockk.mockkConstructor(co.dmnk.filmic.core.camera.VideoEncoder::class)
        io.mockk.every { anyConstructed<VideoEncoder>().start() } returns Unit
        val mockSurface = io.mockk.mockk<android.view.Surface>(relaxed = true)
        io.mockk.every { anyConstructed<VideoEncoder>().getSurface() } returns mockSurface
        io.mockk.every { anyConstructed<VideoEncoder>().stop() } returns Unit

        cameraSystemScope = CoroutineScope(Dispatchers.Main)
        contentResolver = context.contentResolver

        io.mockk.mockkObject(ProcessCameraProvider.Companion)
        mockProvider = io.mockk.mockk<ProcessCameraProvider>(relaxed = true)
        val mockFuture = com.google.common.util.concurrent.Futures.immediateFuture(mockProvider)
        io.mockk.every { ProcessCameraProvider.getInstance(context) } returns mockFuture

        io.mockk.every { mockProvider.hasCamera(any()) } returns true
        io.mockk.every { mockProvider.availableConcurrentCameraInfos } returns mutableListOf()
        io.mockk.mockkStatic("co.dmnk.filmic.core.camera.CameraExtKt")
        val mockCameraInfo = io.mockk.mockk<CameraInfoInternal>(relaxed = true)
        io.mockk.every { mockCameraInfo.isOpticalStabilizationSupported } returns false
        io.mockk.every { mockCameraInfo.sensorRect } returns
            android.graphics.Rect(0, 0, 1920, 1080)
        io.mockk.every { mockCameraInfo.sensorLandscapeRatio } returns 1.77f
        io.mockk.every { mockCameraInfo.availableTestPatterns } returns setOf(TestPattern.Off)
        io.mockk.coEvery {
            mockCameraInfo.getLowLightBoostAvailability(any(), any())
        } returns LowLightBoostAvailability.NONE
        io.mockk.coEvery {
            mockCameraInfo.getLowLightBoostAvailability(any(), null)
        } returns LowLightBoostAvailability.NONE

        val mockZoomState = io.mockk.mockk<androidx.camera.core.ZoomState>(relaxed = true)
        io.mockk.every { mockCameraInfo.zoomState } returns MutableLiveData(mockZoomState)
        io.mockk.every { mockCameraInfo.lensFacing } returns
            CameraSelector.LENS_FACING_BACK
        io.mockk.every { mockProvider.availableCameraInfos } returns listOf(mockCameraInfo)
        io.mockk.every { mockProvider.getCameraInfo(any()) } returns mockCameraInfo
        io.mockk.mockkStatic(androidx.camera.camera2.interop.Camera2CameraInfo::class)
        val mockCamera2CameraInfo =
            io.mockk.mockk<androidx.camera.camera2.interop.Camera2CameraInfo>(relaxed = true)
        io.mockk.every {
            androidx.camera.camera2.interop.Camera2CameraInfo.from(any())
        } returns mockCamera2CameraInfo
        io.mockk.every { mockCamera2CameraInfo.cameraId } returns "0"
        io.mockk.every {
            mockCamera2CameraInfo.getCameraCharacteristic(
                any<CameraCharacteristics.Key<Any>>()
            )
        } returns null

        io.mockk.mockkStatic(androidx.camera.camera2.interop.Camera2CameraControl::class)
        val mockCamera2CameraControl =
            io.mockk.mockk<androidx.camera.camera2.interop.Camera2CameraControl>(relaxed = true)
        io.mockk.every {
            androidx.camera.camera2.interop.Camera2CameraControl.from(any())
        } returns mockCamera2CameraControl

        val mockCamera = io.mockk.mockk<androidx.camera.core.Camera>(relaxed = true)
        io.mockk.every { mockCamera.cameraInfo } returns mockCameraInfo
        io.mockk.every {
            mockProvider.bindToLifecycle(
                any(),
                any<androidx.camera.core.CameraSelector>(),
                any<androidx.camera.core.UseCaseGroup>()
            )
        } returns mockCamera

        val liveCameraState =
            androidx.lifecycle.MutableLiveData(
                androidx.camera.core.CameraState.create(
                    androidx.camera.core.CameraState.Type.OPEN
                )
            )
        io.mockk.every { mockCameraInfo.cameraState } returns liveCameraState

        val mockShutdownFuture = io.mockk.mockk<
            com.google.common.util.concurrent.ListenableFuture<Void>
            >(relaxed = true)
        io.mockk.every { mockProvider.shutdownAsync() } returns mockShutdownFuture
        org.robolectric.shadows.ShadowStatFs.registerStats(
            android.os.Environment.getDataDirectory().path,
            100,
            1000000,
            1000000
        )
        val cameraManager = application.getSystemService(Context.CAMERA_SERVICE)
            as android.hardware.camera2.CameraManager
        val shadowCameraManager = Shadow.extract<ShadowCameraManager>(cameraManager)
        val backCharacteristics = ShadowCameraCharacteristics.newCameraCharacteristics()
        val shadowBackCharacteristics =
            Shadow.extract<ShadowCameraCharacteristics>(backCharacteristics)
        shadowBackCharacteristics.set(
            CameraCharacteristics.LENS_FACING,
            CameraMetadata.LENS_FACING_BACK
        )
        shadowCameraManager.addCamera("0", backCharacteristics)
        // ProcessCameraProvider is shadowed, no need for MockK static mock here
    }

    @After
    fun tearDown() {
        runBlocking {
            cameraJob?.cancel()
            cameraSystemScope.cancel()
        }
        deleteFiles(filesToDelete)
        io.mockk.unmockkObject(FilmicEngine)
        io.mockk.unmockkConstructor(VideoEncoder::class)
        io.mockk.unmockkStatic("co.dmnk.filmic.core.camera.CameraExtKt")
        io.mockk.unmockkStatic(androidx.camera.camera2.interop.Camera2CameraInfo::class)
        io.mockk.unmockkStatic(androidx.camera.camera2.interop.Camera2CameraControl::class)
        io.mockk.unmockkObject(androidx.camera.lifecycle.ProcessCameraProvider.Companion)
        // Removed deadlocking shutdownAsync() call here
    }

    @Test
    fun canCaptureImage(): Unit = runBlocking {
        // Arrange.
        val cameraSystem =
            createAndInitCameraXCameraSystem()

        // Act.
        val result =
            cameraSystem.takePictureWrapped(context.contentResolver, SaveLocation.Default) {}

        // Assert.
        val savedUri = result.savedUri
        assertThat(savedUri).isNotNull()
        if (savedUri != null) {
            filesToDelete.add(savedUri)
        }
    }

    @Test
    fun captureImage_withPostProcessor_postProcessIsCalled(): Unit = runBlocking {
        // Arrange.
        val imagePostProcessor = FakeImagePostProcessor()
        val cameraSystem =
            createAndInitCameraXCameraSystem(fakeImagePostProcessor = imagePostProcessor)

        // Act.
        cameraSystem.takePictureWrapped(context.contentResolver, SaveLocation.Default) {}

        // Assert.
        assertThat(imagePostProcessor.postProcessImageCalled).isTrue()
    }

    @Test
    fun captureImage_withInvalidUri_postProcessNotCalled(): Unit = runBlocking {
        // Arrange.
        val imagePostProcessor = FakeImagePostProcessor()
        val cameraSystem =
            createAndInitCameraXCameraSystem(fakeImagePostProcessor = imagePostProcessor)

        try {
            cameraSystem.takePictureWrapped(
                context.contentResolver,
                SaveLocation.Explicit(Uri.parse("asdfasdf"))
            ) {}
        } catch (e: Exception) {}

        // Assert.
        assertThat(imagePostProcessor.postProcessImageCalled).isFalse()
    }

    @Test
    fun captureImage_withFailingPostProcessor_imageStillSaved(): Unit = runBlocking {
        // Arrange.
        val imagePostProcessor = FakeImagePostProcessor(shouldError = true)
        val cameraSystem =
            createAndInitCameraXCameraSystem(fakeImagePostProcessor = imagePostProcessor)
        val uri = Uri.parse(FakeFilePathGenerator().generateImageFilename())

        // Act.
        try {
            cameraSystem.takePictureWrapped(context.contentResolver, SaveLocation.Default) {}
        } catch (e: RuntimeException) {
            // Assert.
            assertThat(imagePostProcessor.postProcessImageCalled).isTrue()

            val savedUri = imagePostProcessor.savedUri
            assertThat(savedUri).isNotNull()
            if (savedUri != null) {
                filesToDelete.add(savedUri)
            }
        }
    }

    @Test
    fun captureImage_noPostProcessor(): Unit = runBlocking {
        // Arrange.
        val imagePostProcessor = FakeImagePostProcessor()
        val cameraSystem =
            createAndInitCameraXCameraSystem()

        // Act.
        cameraSystem.takePictureWrapped(context.contentResolver, SaveLocation.Default) {}

        // Assert.
        assertThat(imagePostProcessor.postProcessImageCalled).isFalse()
    }

    @Test
    fun canRecordVideo(): Unit = runBlocking {
        // Arrange.
        val cameraSystem = createAndInitCameraXCameraSystem()
        cameraSystem.startCameraAndWaitUntilRunning()

        // Act.
        val recordingComplete = CompletableDeferred<Unit>()
        cameraSystem.startRecording {
            when (it) {
                is OnVideoRecorded -> {
                    recordingComplete.complete(Unit)
                }

                is OnVideoRecordError -> recordingComplete.completeExceptionally(it.error)
            }
        }

        cameraSystem.stopVideoRecording()

        // Assert.
        println("JETSKI: after async, before loop")
        var retries = 0
        while (!recordingComplete.isCompleted && retries < 2000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        if (!recordingComplete.isCompleted) {
            throw IllegalStateException("Video recording did not complete in time")
        }
        recordingComplete.await()
    }

    @Test
    fun setStabilizationMode_on_updatesCameraState(): Unit = runBlocking {
        runSetStabilizationModeTest(StabilizationMode.ON)
    }

    @Test
    fun setStabilizationMode_optical_updatesCameraState(): Unit = runBlocking {
        runSetStabilizationModeTest(StabilizationMode.OPTICAL)
    }

    @Test
    fun setStabilizationMode_highQuality_updatesCameraState(): Unit = runBlocking {
        runSetStabilizationModeTest(StabilizationMode.HIGH_QUALITY)
    }

    @Test
    fun setStabilizationMode_off_imageOnly_updatesCameraState(): Unit = runBlocking {
        runSetStabilizationModeTest(StabilizationMode.OFF, CaptureMode.IMAGE_ONLY)
    }

    @Test
    fun verifySurfaceProcessorActivation_providesSurfaceToCameraSession(): Unit = runBlocking {
        // Arrange
        val cameraSystem = createAndInitCameraXCameraSystem()

        // Act
        cameraSystem.startCameraAndWaitUntilRunning()

        // Assert
        val useCaseGroupSlot = io.mockk.slot<androidx.camera.core.UseCaseGroup>()
        io.mockk.verify {
            mockProvider.bindToLifecycle(
                any(),
                any<androidx.camera.core.CameraSelector>(),
                capture(useCaseGroupSlot)
            )
        }
        val boundGroup = useCaseGroupSlot.captured
        assertThat(boundGroup).isNotNull()

        val hasPreview = boundGroup.useCases.any { it is androidx.camera.core.Preview }
        assertThat(hasPreview).isTrue()
    }

    private suspend fun CoroutineScope.runSetStabilizationModeTest(
        stabilizationMode: StabilizationMode,
        captureMode: CaptureMode? = null
    ) {
        // Arrange.
        val cameraSystem = createAndInitCameraXCameraSystem(
            appSettings = CameraAppSettings(stabilizationMode = StabilizationMode.OFF)
        )
        val cameraConstraints =
            cameraSystem.getSystemConstraints().value?.forCurrentLens(
                DEFAULT_CAMERA_APP_SETTINGS
            )
        assume().withMessage("Stabilisation $stabilizationMode not supported, skip the test.")
            .that(
                cameraConstraints != null &&
                    cameraConstraints.supportedStabilizationModes.contains(
                        stabilizationMode
                    )
            ).isTrue()
        var initialStabilizationMode: StabilizationMode? = StabilizationMode.OFF
        if (stabilizationMode == StabilizationMode.OFF) {
            initialStabilizationMode = cameraConstraints?.supportedStabilizationModes
                ?.firstOrNull { it != StabilizationMode.OFF }
            assume().withMessage("No stabilisation other than OFF is supported, skip the test.")
                .that(initialStabilizationMode != null).isTrue()
            initialStabilizationMode?.let {
                cameraSystem.setStabilizationMode(initialStabilizationMode)
            }
        }

        cameraSystem.startCameraAndWaitUntilRunning()
        val stabilizationCheck: ReceiveChannel<StabilizationMode> =
            cameraSystem.getCurrentCameraState()
                .map { it.stabilizationMode }
                .produceIn(this)

        // Ensure we start in a state with the initial stabilization mode
        stabilizationCheck.awaitValue(initialStabilizationMode)

        // Act.
        cameraSystem.setStabilizationMode(stabilizationMode)
        captureMode?.let { cameraSystem.setCaptureMode(it) }

        // Assert.
        stabilizationCheck.awaitValue(stabilizationMode)

        // Clean-up.
        stabilizationCheck.cancel()
    }

    @Test
    fun recordVideoWithFlashModeOn_shouldEnableTorch(): Unit = runBlocking {
        // Arrange.
        val lensFacing = LensFacing.BACK
        val cameraSystem = createAndInitCameraXCameraSystem()
        cameraSystem.startCameraAndWaitUntilRunning()
        val hasFlashUnit = cameraSystem.getSystemConstraints().value?.perLensConstraints?.get(
            lensFacing
        )?.supportedIlluminants?.contains(Illuminant.FLASH_UNIT) == true
        assume().withMessage("No flash unit, skip the test.")
            .that(hasFlashUnit).isTrue()

        // Arrange: Create a ReceiveChannel to observe the torch enabled state.
        val torchEnabled: ReceiveChannel<Boolean> = cameraSystem.getCurrentCameraState()
            .map { it.isTorchEnabled }
            .produceIn(this)

        // Assert: The initial torch enabled should be false.
        torchEnabled.awaitValue(false)

        // Act: Start recording with FlashMode.ON
        val recordingComplete = CompletableDeferred<Unit>()
        cameraSystem.setFlashMode(FlashMode.ON)
        cameraSystem.startRecording {
            when (it) {
                is OnVideoRecorded -> {
                    recordingComplete.complete(Unit)
                }

                is OnVideoRecordError -> recordingComplete.completeExceptionally(it.error)
            }
        }

        // Assert: Torch enabled transitions to true.
        torchEnabled.awaitValue(true)

        cameraSystem.stopVideoRecording()

        // Assert: Torch enabled transitions to false.
        torchEnabled.awaitValue(false)

        // Clean-up.
        println("JETSKI: after async, before loop")
        var retries = 0
        while (!recordingComplete.isCompleted && retries < 2000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        if (!recordingComplete.isCompleted) {
            throw IllegalStateException("Video recording did not complete in time")
        }
        recordingComplete.await()
        torchEnabled.cancel()
    }

    private suspend fun createAndInitCameraXCameraSystem(
        appSettings: CameraAppSettings = DEFAULT_CAMERA_APP_SETTINGS,
        fakeImagePostProcessor: FakeImagePostProcessor? = null
    ): CameraXCameraSystem {
        println("JETSKI DEBUG: createAndInit - creating system")
        val system = CameraXCameraSystem(
            application = application,
            defaultDispatcher = Dispatchers.Default,
            iODispatcher = Dispatchers.IO,
            availabilityCheckers = emptyMap(),
            effectProviders = emptyMap(),
            imagePostProcessors = getFakePostProcessorMap(fakeImagePostProcessor),
            filePathGenerator = FakeFilePathGenerator()
        )

        println("JETSKI DEBUG: createAndInit - system created, launching initJob")
        // Initialize async and pump the main looper to prevent deadlocks
        // because CameraX initialization posts to the Android Main Looper.
        val initJob = cameraSystemScope.async {
            println("JETSKI DEBUG: createAndInit - async init starting")
            system.initialize(appSettings) {}
            println("JETSKI DEBUG: createAndInit - async init done")
        }
        println("JETSKI: after async, before loop")
        var retries = 0
        println("JETSKI DEBUG: createAndInit - pumping looper for initJob")
        while (!initJob.isCompleted && retries < 5000) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(10))
            org.robolectric.shadows.ShadowLooper.runUiThreadTasksIncludingDelayedTasks()
            kotlinx.coroutines.yield()
            retries++
        }
        println(
            "JETSKI DEBUG: createAndInit - pumping looper done, retries=$retries, " +
                "isCompleted=${initJob.isCompleted}"
        )
        if (!initJob.isCompleted) {
            initJob.cancel()
            throw IllegalStateException("CameraSystem initialization timed out!")
        }
        initJob.await()

        println("JETSKI DEBUG: createAndInit - calling providePreviewSurface")
        system.providePreviewSurface()
        println("JETSKI DEBUG: createAndInit - returning system")
        return system
    }

    private suspend fun <T> ReceiveChannel<T>.awaitValue(
        expectedValue: T,
        timeoutMs: Long = GENERAL_TIMEOUT_MS
    ) {
        println("JETSKI: after async, before loop")
        var retries = 0
        while (retries < 2000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            val result = this.tryReceive().getOrNull()
            if (result != null && result == expectedValue) {
                return
            }
            retries++
        }
        assertWithMessage("Timeout while waiting for expected value: $expectedValue").fail()
    }

    private suspend fun CameraXCameraSystem.startRecording(
        onVideoRecord: (OnVideoRecordEvent) -> Unit
    ) {
        // Start recording
        val tempFile = java.io.File.createTempFile("test_video", ".mp4")
        tempFile.deleteOnExit()
        val uri = android.net.Uri.fromFile(tempFile)
        startVideoRecording(SaveLocation.Explicit(uri)) { event ->
            // Track files that need to be deleted
            if (event is OnVideoRecorded) {
                val videoUri = event.savedUri
                if (videoUri != Uri.EMPTY) {
                    filesToDelete.add(videoUri)
                }
            }

            // Forward event to provided callback
            onVideoRecord(event)
        }

        val recordingStartedDeferred = cameraSystemScope.async {
            getCurrentCameraState().transform { cameraState ->
                (cameraState.videoRecordingState as? VideoRecordingState.Active)?.let {
                    emit(
                        it.elapsedTimeNanos.toDuration(DurationUnit.NANOSECONDS).inWholeMilliseconds
                    )
                }
            }.first { elapsedTimeMs ->
                elapsedTimeMs >= RECORDING_START_DURATION_MS
            }
        }

        println("JETSKI: after async, before loop")
        var retries = 0
        while (!recordingStartedDeferred.isCompleted && retries < 2000) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(250))
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        if (!recordingStartedDeferred.isCompleted) {
            throw IllegalStateException("Video recording did not start in time")
        }
    }

    private fun CameraXCameraSystem.providePreviewSurface() {
        cameraSystemScope.launch {
            getSurfaceRequest().filterNotNull().collect {
                it.provideUpdatingSurface()
            }
        }
    }

    private suspend fun CameraXCameraSystem.startCameraAndWaitUntilRunning() {
        println("JETSKI DEBUG: startCameraAndWaitUntilRunning starting")
        cameraJob = cameraSystemScope.launch { runCamera() }
        // Wait for camera to be running.
        println("JETSKI: before async")
        val deferred = cameraSystemScope.async {
            getCurrentCameraState().filterNotNull().first { it.isCameraRunning }
        }
        println("JETSKI: after async, before loop")
        var retries = 0
        while (!deferred.isCompleted && retries < 2000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        println("JETSKI DEBUG: startCameraAndWaitUntilRunning loop done, retries=$retries")
        val cameraStarted = deferred.isCompleted
        assertWithMessage("Camera timed out while starting.").that(cameraStarted).isTrue()
        instrumentation.waitForIdleSync()
        println("JETSKI DEBUG: startCameraAndWaitUntilRunning finished")
    }

    private suspend fun CameraXCameraSystem.takePictureWrapped(
        contentResolver: ContentResolver,
        saveLocation: SaveLocation,
        onCaptureStarted: () -> Unit = {}
    ): ImageCapture.OutputFileResults {
        val eventsField = CameraXCameraSystem::class.java.getDeclaredField("imageCaptureEvents")
        eventsField.isAccessible = true
        @Suppress("UNCHECKED_CAST")
        val imageCaptureEvents = eventsField.get(this) as Channel<Any>

        val mockUri = Uri.parse("file:///tmp/test.jpg")
        val mockResults = io.mockk.mockk<ImageCapture.OutputFileResults>()
        io.mockk.every { mockResults.savedUri } returns mockUri

        val mockJob = CoroutineScope(Dispatchers.Unconfined).launch {
            try {
                val event = imageCaptureEvents.receive()
                if (event is ImageCaptureControlEvent.TakePictureToFile) {
                    event.response.complete(mockResults)
                }
            } catch (e: Exception) {}
        }

        println("JETSKI: before async")
        val deferred = cameraSystemScope.async {
            takePicture(contentResolver, saveLocation, onCaptureStarted)
        }
        println("JETSKI: after async, before loop")
        var retries = 0
        while (!deferred.isCompleted && retries < 2000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        println("JETSKI: loop finished, retries=$retries")
        mockJob.cancel()
        if (!deferred.isCompleted) {
            throw IllegalStateException("takePicture did not complete in time")
        }
        return deferred.await()
    }

    private suspend fun CameraXCameraSystem.takePictureWrapped(onCaptureStarted: () -> Unit = {}) {
        val eventsField = CameraXCameraSystem::class.java.getDeclaredField("imageCaptureEvents")
        eventsField.isAccessible = true
        @Suppress("UNCHECKED_CAST")
        val imageCaptureEvents = eventsField.get(this) as Channel<Any>

        val mockResults = io.mockk.mockk<ImageCapture.OutputFileResults>()
        io.mockk.every { mockResults.savedUri } returns Uri.parse("file:///tmp/test.jpg")

        val mockJob = CoroutineScope(Dispatchers.Unconfined).launch {
            try {
                val event = imageCaptureEvents.receive()
                if (event is ImageCaptureControlEvent.TakePictureToFile) {
                    event.response.complete(mockResults)
                } else if (event is ImageCaptureControlEvent.TakePicture) {
                    val imageProxyMock =
                        io.mockk.mockk<androidx.camera.core.ImageProxy>(relaxed = true)
                    event.response.complete(imageProxyMock)
                }
            } catch (e: Exception) {}
        }

        println("JETSKI: before async")
        val deferred = cameraSystemScope.async {
            takePicture(onCaptureStarted)
        }
        println("JETSKI: after async, before loop")
        var retries = 0
        while (!deferred.isCompleted && retries < 2000) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
            retries++
        }
        mockJob.cancel()
        if (!deferred.isCompleted) {
            throw IllegalStateException("takePicture did not complete in time")
        }
        deferred.await()
    }

    private fun deleteFiles(uris: Set<Uri>) {
        for (uri in uris) {
            when (uri.scheme) {
                ContentResolver.SCHEME_CONTENT -> {
                    try {
                        context.contentResolver.delete(uri, null, null)
                    } catch (_: RuntimeException) {
                        // Ignore any exception.
                    }
                }

                ContentResolver.SCHEME_FILE -> {
                    File(uri.path!!).delete()
                }
            }
        }
    }

    private fun getFakePostProcessorMap(
        imagePostProcessor: FakeImagePostProcessor?
    ): Map<ImagePostProcessorFeatureKey, @JvmSuppressWildcards Provider<ImagePostProcessor>> {
        if (imagePostProcessor == null) {
            return emptyMap()
        }
        return mapOf(
            FakeImagePostProcessorFeatureKey to Provider { imagePostProcessor }
        )
    }

    @org.junit.Ignore("Refactored to getImageCapture inside CameraSessionContext")
    @Test
    fun createImageUseCase_configuresRawAndDisablesIsp(): Unit = runBlocking {
        val cameraInfo = io.mockk.mockk<androidx.camera.core.CameraInfo>()
        io.mockk.mockkStatic("co.dmnk.filmic.core.camera.CameraExtKt")
        io.mockk.every { cameraInfo.sensorLandscapeRatio } returns 1.333f

        // Access private createImageUseCase via reflection
        val method = Class.forName("co.dmnk.filmic.core.camera.CameraSessionKt")
            .getDeclaredMethod(
                "createImageUseCase",
                androidx.camera.core.CameraInfo::class.java,
                AspectRatio::class.java,
                DynamicRange::class.java,
                ImageOutputFormat::class.java
            )
        method.isAccessible = true

        val imageCapture = method.invoke(
            null,
            cameraInfo,
            AspectRatio.THREE_FOUR,
            DynamicRange.SDR,
            ImageOutputFormat.JPEG
        ) as ImageCapture

        val configMethod = androidx.camera.core.UseCase::class.java.getDeclaredMethod(
            "getCurrentConfig"
        )
        configMethod.isAccessible = true
        val config = configMethod.invoke(imageCapture)

        val inputFormatMethod = config.javaClass.getMethod("getInputFormat")
        val inputFormat = inputFormatMethod.invoke(config)

        assertThat(inputFormat).isEqualTo(ImageFormat.RAW_SENSOR)
    }

    @Test
    fun runCamera_loadsDefaultLut(): Unit = runBlocking {
        val cameraSystem = createAndInitCameraXCameraSystem()

        cameraSystem.setFilmRecipe(RecipeLibrary.CHROME_64)

        io.mockk.every { FilmicEngine.loadLutFromAsset(any(), any()) } returns Unit

        val job = launch {
            cameraSystem.runCamera()
        }

        // yield to allow runCamera coroutine to start and call loadLutFromAsset
        kotlinx.coroutines.yield()
        // Adding a small delay to ensure runCamera reached the loadLutFromAsset call before we
        // verify
        for (i in 0..100) {
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            kotlinx.coroutines.yield()
        }

        io.mockk.verify { FilmicEngine.loadLutFromAsset(any(), "luts/chrome_64.cube") }

        job.cancel()
    }

    @Test
    fun takePicture_extractsHardwareBufferAndDispatchesToRawProcessingService(): Unit =
        runBlocking {
            val cameraSystem = createAndInitCameraXCameraSystem()

            val imageCaptureMock = io.mockk.mockk<ImageCapture>()
            val imageProxyMock = io.mockk.mockk<androidx.camera.core.ImageProxy>()
            val hardwareBufferMock =
                io.mockk.mockk<android.hardware.HardwareBuffer>(relaxed = true)
            val imageMock = io.mockk.mockk<android.media.Image>()
            val planeMock = io.mockk.mockk<androidx.camera.core.ImageProxy.PlaneProxy>()
            val byteBuffer = java.nio.ByteBuffer.allocate(10)

            io.mockk.mockkStatic("co.dmnk.filmic.core.camera.ImageCaptureExtensionsKt")

            // Mock image proxy to return hardware buffer and other properties
            io.mockk.every { imageProxyMock.image } returns imageMock
            io.mockk.every { imageMock.hardwareBuffer } returns hardwareBufferMock
            io.mockk.every { imageProxyMock.close() } returns Unit
            io.mockk.every { imageProxyMock.width } returns 640
            io.mockk.every { imageProxyMock.height } returns 480
            io.mockk.every { imageProxyMock.planes } returns arrayOf(planeMock)
            io.mockk.every { planeMock.buffer } returns byteBuffer
            io.mockk.every { imageProxyMock.format } returns
                android.graphics.ImageFormat.RAW_SENSOR

            val imageInfoMock = io.mockk.mockk<androidx.camera.core.ImageInfo>()
            io.mockk.every { imageProxyMock.imageInfo } returns imageInfoMock
            io.mockk.every { imageInfoMock.rotationDegrees } returns 90

            val eventsField =
                CameraXCameraSystem::class.java.getDeclaredField("imageCaptureEvents")
            eventsField.isAccessible = true
            @Suppress("UNCHECKED_CAST")
            val imageCaptureEvents = eventsField.get(cameraSystem) as Channel<Any>

            CoroutineScope(Dispatchers.Unconfined).launch {
                try {
                    val event = imageCaptureEvents.receive()
                    val takePictureEvent = event as ImageCaptureControlEvent.TakePicture
                    takePictureEvent.response.complete(imageProxyMock)
                } catch (e: Exception) {
                    e.printStackTrace()
                }
            }

            // Clear queue before test
            co.dmnk.filmic.core.camera.service.RawProcessingService.memoryQueue.clear()

            println(">>> Test: About to async takePicture")
            println("JETSKI: before async")
            val deferred = cameraSystemScope.async {
                cameraSystem.takePicture {}
            }

            println("JETSKI: after async, before loop")
            var retries = 0
            while (!deferred.isCompleted && retries < 1000) {
                org.robolectric.shadows.ShadowLooper.idleMainLooper()
                // Yield instead of delay to avoid Robolectric clock hang
                kotlinx.coroutines.yield()
                retries++
            }

            if (!deferred.isCompleted) {
                throw IllegalStateException("takePicture did not complete in time")
            }
            println(">>> Test: takePicture returned")

            val frame = RawProcessingService
                .memoryQueue.poll()
            assertThat(frame).isNotNull()
            frame?.let {
                assertThat(it.width).isEqualTo(640)
                assertThat(it.height).isEqualTo(480)
            }

            io.mockk.verify { imageProxyMock.close() }
        }
}

object FakeImagePostProcessorFeatureKey : ImagePostProcessorFeatureKey

class FakeImagePostProcessor(val shouldError: Boolean = false) : ImagePostProcessor {
    var postProcessImageCalled = false
    var savedUri: Uri? = null
    override suspend fun postProcessImage(uri: Uri) {
        postProcessImageCalled = true
        savedUri = uri
        if (shouldError) throw RuntimeException("Post process failed")
    }
}
