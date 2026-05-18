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

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LowLightBoostFeatureKeyTest {

    private object TestFeatureKey1 : LowLightBoostFeatureKey
    private object TestFeatureKey2 : LowLightBoostFeatureKey

    @Test
    fun featureKey_canBeImplementedAndUsedAsIdentifier() {
        val key: LowLightBoostFeatureKey = TestFeatureKey1
        assertTrue(key is LowLightBoostFeatureKey)
    }

    @Test
    fun featureKeys_canBeStoredAndRetrievedInMap() {
        val map = mapOf(
            TestFeatureKey1 to "Implementation1",
            TestFeatureKey2 to "Implementation2"
        )

        assertEquals("Implementation1", map[TestFeatureKey1])
        assertEquals("Implementation2", map[TestFeatureKey2])
    }
}
