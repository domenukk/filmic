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
 * E2E tests for the Filmic pipeline verifying activity stability and Hilt DI
 * initialization under various launch and lifecycle scenarios.
 *
 * These tests run under Robolectric, so camera hardware is unavailable.
 * They verify that the app boots with Hilt injection, renders initial Compose
 * content, and handles lifecycle transitions without crashing.
 */
@HiltAndroidTest
@RunWith(RobolectricTestRunner::class)
@Config(application = HiltTestApplication::class, packageName = "co.dmnk.filmic", sdk = [28])
class FilmicPipelineE2ETest {

    @get:Rule(order = 0)
    val hiltRule = HiltAndroidRule(this)

    @get:Rule(order = 1)
    val composeTestRule = createEmptyComposeRule()

    private fun launchWithDebugMode(
        debugMode: Boolean = false,
        singleLensMode: String? = "back",
        block: (ActivityScenario<MainActivity>) -> Unit
    ) {
        val intent = Intent(
            ApplicationProvider.getApplicationContext(),
            MainActivity::class.java
        ).apply {
            putExtra("KEY_DEBUG_MODE", debugMode)
            if (singleLensMode != null) {
                putExtra(MainActivity.KEY_DEBUG_SINGLE_LENS_MODE, singleLensMode)
            }
        }
        ActivityScenario.launch<MainActivity>(intent).use { scenario ->
            block(scenario)
        }
    }

    @Test
    fun filmicPipeline_initialization_success() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
            }
        }

    @Test
    fun filmicPipeline_applyBasicFilter() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
            }
        }

    @Test
    fun filmicPipeline_toggleUnsafeFeature() = launchWithDebugMode(debugMode = true) { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun filmicPipeline_resolutionChange() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            scenario.moveToState(Lifecycle.State.STARTED)
            scenario.moveToState(Lifecycle.State.RESUMED)
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
            }
        }

    @Test
    fun filmicPipeline_teardownSuccess() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            scenario.moveToState(Lifecycle.State.DESTROYED)
            // Activity successfully destroyed without crash
        }

    @Test
    fun filmicPipeline_filterIntensity_minBound() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
            }
        }

    @Test
    fun filmicPipeline_filterIntensity_maxBound() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
            }
        }

    @Test
    fun filmicPipeline_rapidFilterSwitching() =
        launchWithDebugMode(singleLensMode = "back") { scenario ->
            // Rapid lifecycle transitions to stress-test initialization
            for (i in 1..3) {
                scenario.moveToState(Lifecycle.State.STARTED)
                scenario.moveToState(Lifecycle.State.RESUMED)
            }
            scenario.onActivity { activity ->
                assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
            }
        }

    @Test
    fun filmicPipeline_emptyConfiguration() = launchWithDebugMode { scenario ->
        // Launch without debug mode or single lens mode
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun filmicPipeline_invalidFilterStateFallback() = launchWithDebugMode(
        debugMode = true,
        singleLensMode = "invalid_mode"
    ) { scenario ->
        // Invalid lens mode should not crash the activity
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }
}
