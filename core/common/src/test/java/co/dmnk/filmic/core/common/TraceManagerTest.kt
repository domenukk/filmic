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
package co.dmnk.filmic.core.common

import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.test.runTest
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class TraceManagerTest {

    @Test
    fun verifyTraceFirstFramePreviewExecutesBlock() = runTest {
        var executed = false
        traceFirstFramePreview(101) {
            executed = true
        }
        assertThat(executed).isTrue()
        assertThat(FIRST_FRAME_TRACE_PREVIEW).isEqualTo("firstFrameTracePreview")
    }

    @Test
    fun verifyTraceFirstFrameMainActivityExecutesBlock() = runTest {
        var executed = false
        traceFirstFrameMainActivity(202) {
            executed = true
        }
        assertThat(executed).isTrue()
        assertThat(FIRST_FRAME_TRACE_MAIN_ACTIVITY).isEqualTo("firstFrameTraceMainActivity")
    }
}
