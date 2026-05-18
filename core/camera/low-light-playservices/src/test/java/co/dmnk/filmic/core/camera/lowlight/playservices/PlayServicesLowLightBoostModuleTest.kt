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

import io.mockk.mockk
import javax.inject.Provider
import org.junit.Assert.assertEquals
import org.junit.Test

class PlayServicesLowLightBoostModuleTest {

    @Test
    fun verify_provideAvailabilityCheckerEntry() {
        val mockChecker = mockk<PlayServicesLowLightBoostAvailabilityChecker>()
        val provider = Provider { mockChecker }

        val entry = PlayServicesLowLightBoostModule.provideAvailabilityCheckerEntry(provider)

        assertEquals(PlayServicesLowLightBoostFeatureKey, entry.key)
        assertEquals(mockChecker, entry.value.get())
    }

    @Test
    fun verify_provideEffectProviderEntry() {
        val mockEffectProvider = mockk<PlayServicesLowLightBoostEffectProvider>()
        val provider = Provider { mockEffectProvider }

        val entry = PlayServicesLowLightBoostModule.provideEffectProviderEntry(provider)

        assertEquals(PlayServicesLowLightBoostFeatureKey, entry.key)
        assertEquals(mockEffectProvider, entry.value.get())
    }
}
