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
package co.dmnk.filmic.feature.preview.navigation

import android.os.Bundle
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.TestPattern
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class DebugSettingsNavTypeTest {

    @Test
    fun putAndGet_bundle_isCorrect() {
        val bundle = Bundle()
        val settings = DebugSettings(
            isDebugModeEnabled = true,
            singleLensMode = LensFacing.FRONT,
            testPattern = TestPattern.SolidColor.RED
        )

        DebugSettingsNavType.put(bundle, "key", settings)
        val retrieved = DebugSettingsNavType.get(bundle, "key")

        assertEquals(settings, retrieved)
    }

    @Test
    fun serializeAndParse_isCorrect() {
        val settings = DebugSettings(
            isDebugModeEnabled = false,
            singleLensMode = LensFacing.BACK,
            testPattern = TestPattern.Off
        )

        val serialized = DebugSettingsNavType.serializeAsValue(settings)
        val parsed = DebugSettingsNavType.parseValue(serialized)

        assertEquals(settings, parsed)
    }

    @Test
    fun name_isCorrect() {
        assertEquals("DebugSettingsNavType", DebugSettingsNavType.name)
    }
}
