/*
 * Copyright (C) 2026 The Android Open Source Project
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
package co.dmnk.filmic.core.camera.lowlight.playservices

import android.hardware.camera2.TotalCaptureResult
import android.os.Build
import android.util.Size
import android.view.Surface
import androidx.camera.core.SurfaceOutput
import androidx.camera.core.SurfaceRequest
import androidx.core.util.Consumer
import com.google.android.gms.cameralowlight.LowLightBoostCallback
import com.google.android.gms.cameralowlight.LowLightBoostClient
import com.google.android.gms.cameralowlight.LowLightBoostSession
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Status
import com.google.android.gms.tasks.Tasks
import io.mockk.every
import io.mockk.mockk
import io.mockk.slot
import io.mockk.unmockkAll
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [Build.VERSION_CODES.R])
class PlayServicesLowLightBoostSurfaceProcessorTest {

    private lateinit var lowLightBoostClient: LowLightBoostClient
    private lateinit var mockSession: LowLightBoostSession
    private lateinit var captureResultsFlow: MutableStateFlow<TotalCaptureResult?>
    private lateinit var testScope: CoroutineScope
    private var errorCallbackReceived: Exception? = null
    private lateinit var surfaceProcessor: PlayServicesLowLightBoostSurfaceProcessor

    @Before
    fun setUp() {
        lowLightBoostClient = mockk(relaxed = true)
        mockSession = mockk(relaxed = true)
        captureResultsFlow = MutableStateFlow(null)
        testScope = CoroutineScope(Dispatchers.Default)
        errorCallbackReceived = null

        surfaceProcessor = PlayServicesLowLightBoostSurfaceProcessor(
            cameraId = "0",
            lowLightBoostClient = lowLightBoostClient,
            captureResults = captureResultsFlow,
            coroutineScope = testScope,
            sceneDetectorCallback = mockk(relaxed = true),
            onLowLightBoostErrorCallback = { errorCallbackReceived = it }
        )
    }

    @After
    fun tearDown() {
        testScope.cancel()
        unmockkAll()
    }

    @Test
    fun verify_successfulSessionCreationAndSurfacePlumbing() = runTest {
        val mockOutputSurface = mockk<Surface>(relaxed = true)
        val mockCameraSurface = mockk<Surface>(relaxed = true)
        every { mockSession.getCameraSurface() } returns mockCameraSurface

        val callbackSlot = slot<LowLightBoostCallback>()
        every {
            lowLightBoostClient.createSession(any(), capture(callbackSlot))
        } returns Tasks.forResult(mockSession)

        every { mockSession.release() } answers {
            if (callbackSlot.isCaptured) {
                callbackSlot.captured.onSessionDestroyed()
            }
        }

        val mockSurfaceOutput = mockk<SurfaceOutput>(relaxed = true)
        every { mockSurfaceOutput.size } returns Size(1920, 1080)
        every {
            mockSurfaceOutput.getSurface(any(), any())
        } returns mockOutputSurface

        val mockSurfaceRequest = mockk<SurfaceRequest>(relaxed = true)
        every { mockSurfaceRequest.resolution } returns Size(1920, 1080)
        every {
            mockSurfaceRequest.provideSurface(any(), any(), any())
        } answers {
            @Suppress("UNCHECKED_CAST")
            val consumer = arg<Consumer<SurfaceRequest.Result>>(2)
            val mockResult = mockk<SurfaceRequest.Result>(relaxed = true)
            every { mockResult.resultCode } returns
                SurfaceRequest.Result.RESULT_SURFACE_USED_SUCCESSFULLY
            consumer.accept(mockResult)
        }

        surfaceProcessor.onOutputSurface(mockSurfaceOutput)
        surfaceProcessor.onInputSurface(mockSurfaceRequest)

        // Emit a capture result and verify it gets processed
        val mockCaptureResult = mockk<TotalCaptureResult>(relaxed = true)
        captureResultsFlow.value = mockCaptureResult

        verify(timeout = 3000) {
            lowLightBoostClient.createSession(any(), any())
            mockSession.setSceneDetectorCallback(any(), any())
            mockSession.processCaptureResult(mockCaptureResult)
        }
    }

    @Test
    fun verify_errorHandlingWhenCreateSessionThrows() = runTest {
        val expectedException = ApiException(Status(CommonStatusCodes.ERROR))
        every {
            lowLightBoostClient.createSession(any(), any())
        } throws expectedException

        val mockOutputSurface = mockk<Surface>(relaxed = true)
        val mockSurfaceOutput = mockk<SurfaceOutput>(relaxed = true)
        every { mockSurfaceOutput.size } returns Size(1920, 1080)
        every {
            mockSurfaceOutput.getSurface(any(), any())
        } returns mockOutputSurface

        val mockSurfaceRequest = mockk<SurfaceRequest>(relaxed = true)
        every { mockSurfaceRequest.resolution } returns Size(1920, 1080)

        surfaceProcessor.onOutputSurface(mockSurfaceOutput)
        surfaceProcessor.onInputSurface(mockSurfaceRequest)

        verify(timeout = 3000) {
            mockSurfaceRequest.willNotProvideSurface()
        }
        assertNotNull(errorCallbackReceived)
        assertEquals(expectedException, errorCallbackReceived)
    }
}
