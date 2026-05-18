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
import org.junit.Test

class ImagePostProcessorFeatureKeyTest {

    private object TestFeatureA : ImagePostProcessorFeatureKey
    private object TestFeatureB : ImagePostProcessorFeatureKey

    @Test
    fun verifyFeatureKeyEqualityAndDistinctness() {
        assertThat(TestFeatureA).isEqualTo(TestFeatureA)
        assertThat(TestFeatureA).isNotEqualTo(TestFeatureB)
    }

    @Test
    fun verifyFeatureKeyIndexingInMap() {
        val featureMap = mapOf<ImagePostProcessorFeatureKey, String>(
            TestFeatureA to "FeatureProcessorA",
            TestFeatureB to "FeatureProcessorB"
        )

        assertThat(featureMap[TestFeatureA]).isEqualTo("FeatureProcessorA")
        assertThat(featureMap[TestFeatureB]).isEqualTo("FeatureProcessorB")
    }
}
