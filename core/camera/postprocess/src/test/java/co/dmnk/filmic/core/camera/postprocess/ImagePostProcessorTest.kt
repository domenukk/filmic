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

import android.net.Uri
import com.google.common.truth.Truth.assertThat
import io.mockk.mockk
import kotlinx.coroutines.test.runTest
import org.junit.Test

class ImagePostProcessorTest {

    private class StubImagePostProcessor : ImagePostProcessor {
        var processedUri: Uri? = null
            private set
        var invocationCount = 0
            private set

        override suspend fun postProcessImage(uri: Uri) {
            processedUri = uri
            invocationCount++
        }
    }

    @Test
    fun verifyPostProcessImageExecution() = runTest {
        val processor = StubImagePostProcessor()
        val targetUri: Uri = mockk()

        processor.postProcessImage(targetUri)

        assertThat(processor.invocationCount).isEqualTo(1)
        assertThat(processor.processedUri).isSameInstanceAs(targetUri)
    }
}
