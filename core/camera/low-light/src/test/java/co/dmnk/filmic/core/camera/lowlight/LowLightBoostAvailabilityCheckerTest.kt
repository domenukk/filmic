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
package co.dmnk.filmic.core.camera.lowlight

import android.content.Context
import androidx.camera.core.CameraInfo
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LowLightBoostAvailabilityCheckerTest {

    @Test
    fun whenImplementationIsAvailable_returnsTrue() = runTest {
        val cameraInfo: CameraInfo = mockk()
        val context: Context = mockk()
        val checker = object : LowLightBoostAvailabilityChecker {
            override suspend fun isImplementationAvailable(
                cameraInfo: CameraInfo,
                context: Context
            ): Boolean = true
        }

        assertTrue(checker.isImplementationAvailable(cameraInfo, context))
    }

    @Test
    fun whenImplementationIsNotAvailable_returnsFalse() = runTest {
        val cameraInfo: CameraInfo = mockk()
        val context: Context = mockk()
        val checker = mockk<LowLightBoostAvailabilityChecker>()
        coEvery { checker.isImplementationAvailable(cameraInfo, context) } returns false

        assertFalse(checker.isImplementationAvailable(cameraInfo, context))
        coVerify(exactly = 1) { checker.isImplementationAvailable(cameraInfo, context) }
    }
}
