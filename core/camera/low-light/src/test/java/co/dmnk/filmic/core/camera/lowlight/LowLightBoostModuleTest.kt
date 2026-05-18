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

import io.mockk.mockk
import java.util.AbstractMap
import javax.inject.Provider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class LowLightBoostModuleTest {

    private object TestKey1 : LowLightBoostFeatureKey
    private object TestKey2 : LowLightBoostFeatureKey

    @Test
    fun provideAvailabilityCheckerMap_correctlyAssociatesEntries() {
        val checker1: LowLightBoostAvailabilityChecker = mockk()
        val checker2: LowLightBoostAvailabilityChecker = mockk()
        val provider1 = Provider { checker1 }
        val provider2 = Provider { checker2 }

        val entry1: Map.Entry<LowLightBoostFeatureKey, Provider<LowLightBoostAvailabilityChecker>> =
            AbstractMap.SimpleEntry(TestKey1, provider1)
        val entry2: Map.Entry<LowLightBoostFeatureKey, Provider<LowLightBoostAvailabilityChecker>> =
            AbstractMap.SimpleEntry(TestKey2, provider2)

        val entriesSet = setOf(entry1, entry2)

        val map = LowLightBoostModule.provideAvailabilityCheckerMap(entriesSet)

        assertEquals(2, map.size)
        assertSame(provider1, map[TestKey1])
        assertSame(provider2, map[TestKey2])
        assertSame(checker1, map[TestKey1]?.get())
        assertSame(checker2, map[TestKey2]?.get())
    }

    @Test
    fun provideEffectProviderMap_correctlyAssociatesEntries() {
        val effectProvider1: LowLightBoostEffectProvider = mockk()
        val effectProvider2: LowLightBoostEffectProvider = mockk()
        val provider1 = Provider { effectProvider1 }
        val provider2 = Provider { effectProvider2 }

        val entry1 =
            AbstractMap.SimpleEntry<LowLightBoostFeatureKey, Provider<LowLightBoostEffectProvider>>(
                TestKey1,
                provider1
            )
        val entry2 =
            AbstractMap.SimpleEntry<LowLightBoostFeatureKey, Provider<LowLightBoostEffectProvider>>(
                TestKey2,
                provider2
            )

        val entriesSet = setOf(entry1, entry2)

        val map = LowLightBoostModule.provideEffectProviderMap(entriesSet)

        assertEquals(2, map.size)
        assertSame(provider1, map[TestKey1])
        assertSame(provider2, map[TestKey2])
        assertSame(effectProvider1, map[TestKey1]?.get())
        assertSame(effectProvider2, map[TestKey2]?.get())
    }
}
