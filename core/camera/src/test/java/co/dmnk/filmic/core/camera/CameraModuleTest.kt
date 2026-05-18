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
package co.dmnk.filmic.core.camera

import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessor
import io.mockk.mockk
import javax.inject.Provider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class CameraModuleTest {
    @Test
    fun verifyRecipePostProcessModuleBinding() {
        val mockProcessor: RecipeExifPostProcessor = mockk()
        val processorProvider = Provider { mockProcessor }

        val entry = RecipePostProcessModule.provideRecipeExifPostProcessorEntry(processorProvider)

        assertEquals(RecipeExifPostProcessorFeatureKey, entry.key)
        val imagePostProcessor: ImagePostProcessor = entry.value.get()
        assertSame(mockProcessor, imagePostProcessor)
    }
}
