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
package co.dmnk.filmic.core.camera

import android.graphics.Matrix
import android.graphics.Rect
import android.hardware.camera2.CameraCharacteristics
import android.os.Build
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.CameraControl
import androidx.camera.core.CameraInfo
import androidx.camera.core.FocusMeteringResult
import androidx.camera.core.SurfaceRequest
import com.google.common.util.concurrent.Futures
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.slot
import io.mockk.unmockkAll
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@ExperimentalCamera2Interop
@RunWith(RobolectricTestRunner::class)
@Config(minSdk = Build.VERSION_CODES.P)
class FocusMeteringTest {

    @Before
    fun setUp() {
        mockkStatic("androidx.camera.camera2.interop.Camera2CameraInfo")
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun verify_processFocusMeteringEvents_success() = runBlocking {
        val cameraInfo = mockk<CameraInfo>(relaxed = true)
        val cameraControl = mockk<CameraControl>(relaxed = true)

        val mockCamera2Info = mockk<Camera2CameraInfo>(relaxed = true)
        every { Camera2CameraInfo.from(cameraInfo) } returns mockCamera2Info
        every {
            mockCamera2Info.getCameraCharacteristic(
                CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE
            )
        } returns Rect(0, 0, 4000, 3000)

        every { cameraInfo.isFocusMeteringSupported(any()) } returns true

        val focusResult = mockk<FocusMeteringResult> {
            every { isFocusSuccessful } returns true
        }
        every {
            cameraControl.startFocusAndMetering(
                any()
            )
        } returns Futures.immediateFuture(focusResult)

        val mockSurfaceRequest = mockk<SurfaceRequest>(relaxed = true)
        val listenerSlot = slot<SurfaceRequest.TransformationInfoListener>()
        every {
            mockSurfaceRequest.setTransformationInfoListener(any(), capture(listenerSlot))
        } answers {
            println("JETSKI TEST DEBUG: setTransformationInfoListener answers block entered!")
            val mockInfo = mockk<SurfaceRequest.TransformationInfo>(relaxed = true) {
                every { sensorToBufferTransform } returns Matrix()
            }
            if (listenerSlot.isCaptured) {
                println("JETSKI TEST DEBUG: listener captured! Invoking onTransformationInfoUpdate")
                listenerSlot.captured.onTransformationInfoUpdate(mockInfo)
            } else {
                println("JETSKI TEST DEBUG: listener NOT captured!")
            }
        }

        val focusMeteringEventsChannel = Channel<CameraEvent.FocusMeteringEvent>(Channel.BUFFERED)
        val currentCameraStateFlow = MutableStateFlow(CameraState())
        val surfaceRequestsFlow = MutableStateFlow<SurfaceRequest?>(mockSurfaceRequest)

        val context = CameraSessionContext(
            context = mockk(relaxed = true),
            cameraProvider = mockk(relaxed = true),
            backgroundDispatcher = Dispatchers.Unconfined,
            screenFlashEvents = mockk(relaxed = true),
            filePathGenerator = mockk(relaxed = true),
            focusMeteringEvents = focusMeteringEventsChannel,
            videoCaptureControlEvents = mockk(relaxed = true),
            imageCaptureEvents = mockk(relaxed = true),
            currentCameraState = currentCameraStateFlow,
            surfaceRequests = surfaceRequestsFlow,
            transientSettings = MutableStateFlow(null),
            histogramData = MutableStateFlow(null)
        )

        val job = launch(Dispatchers.Unconfined) {
            context.processFocusMeteringEvents(cameraInfo, cameraControl)
        }

        focusMeteringEventsChannel.send(CameraEvent.FocusMeteringEvent(500f, 500f))
        kotlinx.coroutines.yield()
        kotlinx.coroutines.delay(200)

        val state = currentCameraStateFlow.value.focusState
        println("JETSKI TEST DEBUG: focusState is $state")
        assertTrue(state is FocusState.Specified)
        val specified = state as FocusState.Specified
        assertEquals(500f, specified.x)
        assertEquals(500f, specified.y)
        assertEquals(FocusState.Status.SUCCESS, specified.status)

        job.cancel()
    }
}
