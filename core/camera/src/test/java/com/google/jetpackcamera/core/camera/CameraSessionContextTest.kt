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
package com.google.jetpackcamera.core.camera

import com.google.jetpackcamera.core.common.FilePathGenerator
import io.mockk.mockk
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertTrue
import org.junit.Test

class CameraSessionContextTest {
    @Test
    fun verify_CameraSessionContext_initialization() {
        val context = CameraSessionContext(
            context = mockk(),
            cameraProvider = mockk(),
            backgroundDispatcher = kotlinx.coroutines.Dispatchers.Default,
            screenFlashEvents = mockk(),
            filePathGenerator = mockk<FilePathGenerator>(),
            focusMeteringEvents = mockk(),
            videoCaptureControlEvents = mockk(),
            imageCaptureEvents = mockk(),
            currentCameraState = MutableStateFlow(CameraState()),
            surfaceRequests = MutableStateFlow(null),
            transientSettings = MutableStateFlow(null),
            histogramData = MutableStateFlow(null)
        )
        assertTrue(context.surfaceRequests.value == null)
        assertTrue(context.histogramData.value == null)
    }
}
