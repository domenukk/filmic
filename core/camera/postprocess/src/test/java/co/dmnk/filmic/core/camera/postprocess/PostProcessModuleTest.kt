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
package co.dmnk.filmic.core.camera.postprocess

import com.google.common.truth.Truth.assertThat
import io.mockk.mockk
import java.util.AbstractMap
import javax.inject.Provider
import org.junit.Test

class PostProcessModuleTest {

    private object FeatureKey1 : ImagePostProcessorFeatureKey
    private object FeatureKey2 : ImagePostProcessorFeatureKey

    @Test
    fun verifyProvideImagePostProcessorMapConversion() {
        val mockProcessor1: ImagePostProcessor = mockk()
        val mockProcessor2: ImagePostProcessor = mockk()
        val provider1 = Provider { mockProcessor1 }
        val provider2 = Provider { mockProcessor2 }

        val entry1 =
            AbstractMap.SimpleEntry<ImagePostProcessorFeatureKey, Provider<ImagePostProcessor>>(
                FeatureKey1,
                provider1
            )
        val entry2 =
            AbstractMap.SimpleEntry<ImagePostProcessorFeatureKey, Provider<ImagePostProcessor>>(
                FeatureKey2,
                provider2
            )

        val entries = setOf(entry1, entry2)

        val map = PostProcessModule.provideImagePostProcessorMap(entries)

        assertThat(map).hasSize(2)
        assertThat(map[FeatureKey1]).isSameInstanceAs(provider1)
        assertThat(map[FeatureKey1]?.get()).isSameInstanceAs(mockProcessor1)
        assertThat(map[FeatureKey2]).isSameInstanceAs(provider2)
        assertThat(map[FeatureKey2]?.get()).isSameInstanceAs(mockProcessor2)
    }
}
