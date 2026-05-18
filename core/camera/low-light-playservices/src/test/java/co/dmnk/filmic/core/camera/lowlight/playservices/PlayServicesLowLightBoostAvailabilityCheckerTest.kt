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

import android.content.Context
import android.os.Build
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.core.CameraInfo
import com.google.android.gms.cameralowlight.LowLightBoost
import com.google.android.gms.cameralowlight.LowLightBoostClient
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.tasks.Tasks
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkAll
import io.mockk.verify
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
class PlayServicesLowLightBoostAvailabilityCheckerTest {

    private lateinit var context: Context
    private lateinit var cameraInfo: CameraInfo
    private lateinit var camera2Info: Camera2CameraInfo
    private lateinit var lowLightBoostClient: LowLightBoostClient
    private lateinit var googleApiAvailability: GoogleApiAvailability
    private lateinit var availabilityChecker: PlayServicesLowLightBoostAvailabilityChecker

    @Before
    fun setUp() {
        context = mockk(relaxed = true)
        cameraInfo = mockk(relaxed = true)
        camera2Info = mockk(relaxed = true)
        lowLightBoostClient = mockk(relaxed = true)
        googleApiAvailability = mockk(relaxed = true)

        mockkStatic(Camera2CameraInfo::class)
        every { Camera2CameraInfo.from(cameraInfo) } returns camera2Info
        every { camera2Info.cameraId } returns "0"

        mockkStatic(GoogleApiAvailability::class)
        every { GoogleApiAvailability.getInstance() } returns googleApiAvailability

        mockkStatic(LowLightBoost::class)
        every { LowLightBoost.getClient(context) } returns lowLightBoostClient

        availabilityChecker = PlayServicesLowLightBoostAvailabilityChecker()
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    @Test
    @Config(sdk = [Build.VERSION_CODES.Q])
    fun verify_isImplementationAvailable_falseWhenSdkLessThanR() = runTest {
        assertFalse(availabilityChecker.isImplementationAvailable(cameraInfo, context))
    }

    @Test
    @Config(sdk = [Build.VERSION_CODES.R])
    fun verify_isImplementationAvailable_falseWhenPlayServicesTooOld() = runTest {
        every {
            googleApiAvailability.isGooglePlayServicesAvailable(context, 253300000)
        } returns ConnectionResult.SERVICE_VERSION_UPDATE_REQUIRED

        assertFalse(availabilityChecker.isImplementationAvailable(cameraInfo, context))
    }

    @Test
    @Config(sdk = [Build.VERSION_CODES.R])
    fun verify_isImplementationAvailable_trueWhenSupportedAndAvailable() = runTest {
        every {
            googleApiAvailability.isGooglePlayServicesAvailable(context, 253300000)
        } returns ConnectionResult.SUCCESS
        every { lowLightBoostClient.isCameraSupported("0") } returns Tasks.forResult(true)
        every { lowLightBoostClient.isModuleInstalled() } returns Tasks.forResult(true)

        assertTrue(availabilityChecker.isImplementationAvailable(cameraInfo, context))
    }

    @Test
    @Config(sdk = [Build.VERSION_CODES.R])
    fun verify_isImplementationAvailable_installsModuleWhenSupportedButNotAvailable() = runTest {
        every {
            googleApiAvailability.isGooglePlayServicesAvailable(context, 253300000)
        } returns ConnectionResult.SUCCESS
        every { lowLightBoostClient.isCameraSupported("0") } returns Tasks.forResult(true)
        every { lowLightBoostClient.isModuleInstalled() } returns Tasks.forResult(false)
        every { lowLightBoostClient.installModule(null) } returns Tasks.forResult(null)

        assertFalse(availabilityChecker.isImplementationAvailable(cameraInfo, context))
        verify { lowLightBoostClient.installModule(null) }
    }

    @Test
    @Config(sdk = [Build.VERSION_CODES.R])
    fun verify_isImplementationAvailable_falseWhenExceptionThrown() = runTest {
        every {
            googleApiAvailability.isGooglePlayServicesAvailable(context, 253300000)
        } returns ConnectionResult.SUCCESS
        every { lowLightBoostClient.isCameraSupported("0") } throws
            RuntimeException("Play services error")

        assertFalse(availabilityChecker.isImplementationAvailable(cameraInfo, context))
    }
}
