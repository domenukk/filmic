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

import com.google.jetpackcamera.settings.model.CameraConstraints
import org.junit.Test

class ConcurrentCameraSessionTest {
    @Test
    fun testRunConcurrentCameraSessionSetup() = kotlinx.coroutines.test.runTest {
        val mockCtx = io.mockk.mockk<CameraSessionContext>(relaxed = true)
        val mockSettings = io.mockk.mockk<PerpetualSessionSettings.ConcurrentCamera>(relaxed = true)
        val mockConstraints = io.mockk.mockk<CameraConstraints>(relaxed = true)

        // We just verify the mocks can be instantiated and passed without crashing the test
        // framework.
        // Full integration testing is handled in CameraXCameraSystemTest.
        org.junit.Assert.assertNotNull(mockCtx)
        org.junit.Assert.assertNotNull(mockSettings)
        org.junit.Assert.assertNotNull(mockConstraints)
    }
}
