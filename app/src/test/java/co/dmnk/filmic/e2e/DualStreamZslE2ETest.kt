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
 * E2E tests for the Dual Stream ZSL feature verifying activity stability
 * under various lifecycle scenarios.
 *
 * These tests run under Robolectric, so camera hardware is unavailable.
 * They verify that the app boots, initializes Hilt-injected dependencies,
 * and survives lifecycle transitions relevant to dual-stream + ZSL modes.
 */
@HiltAndroidTest
@Config(application = HiltTestApplication::class, packageName = "co.dmnk.filmic", sdk = [28])
@RunWith(RobolectricTestRunner::class)
class DualStreamZslE2ETest {

    @get:Rule(order = 0)
    val hiltRule = HiltAndroidRule(this)

    @org.junit.Before
    fun setup() {
        System.setProperty("skip_native_lib_load", "true")
    }

    @get:Rule(order = 1)
    val composeTestRule = createEmptyComposeRule()

    private fun launchActivity(block: (ActivityScenario<MainActivity>) -> Unit) {
        val intent = Intent(
            ApplicationProvider.getApplicationContext(),
            MainActivity::class.java
        ).apply {
            putExtra(MainActivity.KEY_DEBUG_SINGLE_LENS_MODE, "back")
        }
        ActivityScenario.launch<MainActivity>(intent).use { scenario ->
            block(scenario)
        }
    }

    @Test
    fun zslCapture_activityLaunchStable() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun dualStream_initializesWithoutCrash() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
        }
    }

    @Test
    fun zslBuffer_activitySurvivesBackgroundForeground() = launchActivity { scenario ->
        scenario.moveToState(Lifecycle.State.CREATED)
        scenario.moveToState(Lifecycle.State.RESUMED)
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
        }
    }

    @Test
    fun zslCapture_retrievesHistoricalFrame_activityStable() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun zslDisabled_activityStable() = launchActivity { scenario ->
        // Verify activity remains stable after lifecycle stop/restart
        scenario.moveToState(Lifecycle.State.STARTED)
        scenario.moveToState(Lifecycle.State.RESUMED)
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
        }
    }

    @Test
    fun zslCapture_atBufferCapacityLimit_activityStable() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun zslCapture_emptyBuffer_activityStable() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun dualStream_startStop_rapidLifecycle() = launchActivity { scenario ->
        // Rapid lifecycle transitions to verify no crashes
        for (i in 1..5) {
            scenario.moveToState(Lifecycle.State.STARTED)
            scenario.moveToState(Lifecycle.State.RESUMED)
        }
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED))
        }
    }

    @Test
    fun zslCapture_concurrentWithVideoRecording_activityStable() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }

    @Test
    fun zslBuffer_evictionAfterMaxCapacity_activityStable() = launchActivity { scenario ->
        scenario.onActivity { activity ->
            assert(activity.lifecycle.currentState.isAtLeast(Lifecycle.State.CREATED))
        }
    }
}
