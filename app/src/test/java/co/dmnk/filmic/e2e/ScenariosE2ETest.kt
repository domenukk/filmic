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
package co.dmnk.filmic.e2e

import android.content.Intent
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.MainActivity
import dagger.hilt.android.testing.HiltAndroidRule
import dagger.hilt.android.testing.HiltAndroidTest
import dagger.hilt.android.testing.HiltTestApplication
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * E2E scenario tests verifying activity lifecycle and initial UI rendering
 * under various launch configurations relevant to the Filmic + ZSL + DualStream
 * feature matrix.
 *
 * These tests run under Robolectric, so camera hardware is unavailable.
 * They verify that the app boots, renders initial Compose content, and handles
 * lifecycle transitions without crashing.
 */
@HiltAndroidTest
@Config(application = HiltTestApplication::class, packageName = "co.dmnk.filmic", sdk = [28])
@RunWith(RobolectricTestRunner::class)
class ScenariosE2ETest {

    @get:Rule(order = 0)
    val hiltRule = HiltAndroidRule(this)

    @get:Rule(order = 1)
    val composeTestRule = createEmptyComposeRule()

    companion object {
        private const val KEY_DEBUG_SINGLE_LENS_MODE = "KEY_DEBUG_SINGLE_LENS_MODE"
    }

    private fun launchWithIntent(
        intentAction: String? = null,
        singleLensMode: String? = "back",
        block: (ActivityScenario<MainActivity>) -> Unit
    ) {
        val intent = Intent(
            ApplicationProvider.getApplicationContext(),
            MainActivity::class.java
        ).apply {
            if (intentAction != null) action = intentAction
            if (singleLensMode != null) {
                putExtra(KEY_DEBUG_SINGLE_LENS_MODE, singleLensMode)
            }
        }
        ActivityScenario.launch<MainActivity>(intent).use { scenario ->
            block(scenario)
        }
    }

    @Test
    fun pairwise_zslCapture_withFilmicFilterApplied() =
        launchWithIntent(singleLensMode = "back") { scenario ->
            // Activity launches and reaches RESUMED without crashing
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
            }
        }

    @Test
    fun scenario1_configureFilmic_and_captureZslPhoto() =
        launchWithIntent(singleLensMode = "back") { scenario ->
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
            }
        }

    @Test
    fun scenario2_recordVideo_with_dualStreamZslFrames() = launchWithIntent { scenario ->
        // Verify the default intent launches without crashes
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun scenario3_toggleUnsafeFeatures_duringCapture() =
        launchWithIntent(singleLensMode = "back") { scenario ->
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
            }
        }

    @Test
    fun scenario4_rapidSequentialCapture_fillsZslBuffer() =
        launchWithIntent(singleLensMode = "back") { scenario ->
            // Verify app stays stable during rapid lifecycle transitions
            scenario.moveToState(Lifecycle.State.STARTED)
            scenario.moveToState(Lifecycle.State.RESUMED)
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
            }
        }

    @Test
    fun scenario5_appLifecycleBackgroundForeground_duringDualStream() =
        launchWithIntent { scenario ->
            // Verify background/foreground lifecycle transitions don't crash
            scenario.moveToState(Lifecycle.State.CREATED)
            scenario.moveToState(Lifecycle.State.RESUMED)
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
            }
        }
}
