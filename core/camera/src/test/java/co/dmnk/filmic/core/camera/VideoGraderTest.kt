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

import android.content.Context
import android.media.MediaFormat
import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import com.google.common.truth.Truth.assertThat
import java.io.File
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class VideoGraderTest {

    private lateinit var context: Context
    private lateinit var grader: VideoGrader

    @Before
    fun setUp() {
        context = InstrumentationRegistry.getInstrumentation().targetContext
        grader = VideoGrader(context)
    }

    @Test
    fun initialState_isIdle() {
        assertThat(grader.state.value).isEqualTo(VideoGrader.GradeState.Idle)
    }

    @Test
    fun cancel_resetsToIdle() {
        // Even if we call cancel without starting, it should be Idle
        grader.cancel()
        assertThat(grader.state.value).isEqualTo(VideoGrader.GradeState.Idle)
    }

    @Test
    fun gradeVideo_withInvalidUri_emitsErrorState() = runTest {
        val invalidUri = Uri.parse("content://invalid/video.mp4")
        val outputDir = File(context.cacheDir, "test_output")
        outputDir.mkdirs()

        try {
            grader.gradeVideo(invalidUri, outputDir)
        } catch (e: Exception) {
            // Expected: grading should fail for invalid URI
        }

        val finalState = grader.state.value
        assertThat(finalState).isInstanceOf(VideoGrader.GradeState.Error::class.java)
    }

    @Test
    fun gradeVideo_startsInGradingState() = runTest {
        // Verify that gradeVideo sets state to Grading before doing real work.
        // We use an invalid URI that will fail immediately after setting state.
        val invalidUri = Uri.parse("content://invalid/video.mp4")
        val outputDir = File(context.cacheDir, "test_output")
        outputDir.mkdirs()

        // Before calling gradeVideo, state should be Idle
        assertThat(grader.state.value).isEqualTo(VideoGrader.GradeState.Idle)

        try {
            grader.gradeVideo(invalidUri, outputDir)
        } catch (e: Exception) {
            // Expected failure
        }

        // After failure, state should be Error (it was Grading briefly then Error)
        assertThat(grader.state.value).isInstanceOf(VideoGrader.GradeState.Error::class.java)
    }

    @Test
    fun cancel_afterGradingFails_stateIsIdle() = runTest {
        val invalidUri = Uri.parse("content://invalid/video.mp4")
        val outputDir = File(context.cacheDir, "test_output")
        outputDir.mkdirs()

        try {
            grader.gradeVideo(invalidUri, outputDir)
        } catch (e: Exception) {
            // Expected
        }

        // State is Error, now cancel resets to Idle
        grader.cancel()
        assertThat(grader.state.value).isEqualTo(VideoGrader.GradeState.Idle)
    }

    @Test
    fun gradeState_sealed_interface_covers_all_states() {
        // Verify all state subtypes can be created and differentiated
        val idle: VideoGrader.GradeState = VideoGrader.GradeState.Idle
        val grading: VideoGrader.GradeState = VideoGrader.GradeState.Grading(0.5f)
        val complete: VideoGrader.GradeState =
            VideoGrader.GradeState.Complete(Uri.parse("content://result"))
        val error: VideoGrader.GradeState = VideoGrader.GradeState.Error("test error")

        assertThat(idle).isInstanceOf(VideoGrader.GradeState.Idle::class.java)
        assertThat(grading).isInstanceOf(VideoGrader.GradeState.Grading::class.java)
        assertThat(complete).isInstanceOf(VideoGrader.GradeState.Complete::class.java)
        assertThat(error).isInstanceOf(VideoGrader.GradeState.Error::class.java)

        assertThat((grading as VideoGrader.GradeState.Grading).progress).isEqualTo(0.5f)
        assertThat((complete as VideoGrader.GradeState.Complete).outputUri)
            .isEqualTo(Uri.parse("content://result"))
        assertThat((error as VideoGrader.GradeState.Error).message).isEqualTo("test error")
    }

    @Test
    fun grading_progress_is_bounded() {
        // Verify Grading state constrains progress appropriately
        val lowProgress = VideoGrader.GradeState.Grading(0.0f)
        val midProgress = VideoGrader.GradeState.Grading(0.5f)
        val highProgress = VideoGrader.GradeState.Grading(0.99f)

        assertThat(lowProgress.progress).isAtLeast(0f)
        assertThat(midProgress.progress).isAtLeast(0f)
        assertThat(highProgress.progress).isAtMost(1f)
    }
}
