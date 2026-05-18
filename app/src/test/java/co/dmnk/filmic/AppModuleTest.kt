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
package co.dmnk.filmic

import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.SaveMode
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class AppModuleTest {
    @Test
    fun providesDefaultCaptureModeOverride_returnsStandard() {
        val captureMode = AppModule.providesDefaultCaptureModeOverride()
        assertThat(captureMode).isEqualTo(CaptureMode.STANDARD)
    }

    @Test
    fun providesSaveMode_returnsImmediate() {
        val saveMode = AppModule.providesSaveMode()
        assertThat(saveMode).isEqualTo(SaveMode.Immediate)
    }

    @Test
    fun providesFilePathGenerator_returnsJcaFilePathGenerator() {
        val generator = AppModule.providesFilePathGenerator()
        assertThat(generator).isInstanceOf(JcaFilePathGenerator::class.java)
    }
}
