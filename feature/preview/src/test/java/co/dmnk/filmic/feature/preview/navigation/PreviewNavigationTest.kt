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

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.core.net.toUri
import androidx.lifecycle.SavedStateHandle
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.DebugSettings.Companion.encodeAsByteArray
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.SaveMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class PreviewNavigationTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun getRequestedSaveMode_whenTrue_returnsCacheAndReview() {
        val handle = SavedStateHandle(mapOf(PreviewRoute.ARG_REVIEW_AFTER_CAPTURE to true))
        val saveMode = handle.getRequestedSaveMode()
        assertTrue(saveMode is SaveMode.CacheAndReview)
    }

    @Test
    fun getRequestedSaveMode_whenFalse_returnsNull() {
        val handle = SavedStateHandle(mapOf(PreviewRoute.ARG_REVIEW_AFTER_CAPTURE to false))
        assertNull(handle.getRequestedSaveMode())
    }

    @Test
    fun getExternalCaptureMode_whenPresent_returnsCorrectValue() {
        val handle =
            SavedStateHandle(
                mapOf(PreviewRoute.ARG_EXTERNAL_CAPTURE_MODE to ExternalCaptureMode.EditMedia)
            )
        assertEquals(ExternalCaptureMode.EditMedia, handle.getExternalCaptureMode())
    }

    @Test
    fun getExternalCaptureMode_whenMissing_returnsStandard() {
        val handle = SavedStateHandle()
        assertEquals(ExternalCaptureMode.Standard, handle.getExternalCaptureMode())
    }

    @Test
    fun getCaptureUris_whenPresent_returnsCorrectUris() {
        val uriStr = "content://media/test"
        val handle = SavedStateHandle(mapOf(PreviewRoute.ARG_CAPTURE_URIS to arrayOf(uriStr)))
        assertEquals(listOf(uriStr.toUri()), handle.getCaptureUris())
    }

    @Test
    fun getCaptureUris_whenMissing_returnsEmptyList() {
        val handle = SavedStateHandle()
        assertTrue(handle.getCaptureUris().isEmpty())
    }

    @Test
    fun getDebugSettings_whenPresent_returnsCorrectSettings() {
        val settings = DebugSettings(isDebugModeEnabled = true)
        val handle =
            SavedStateHandle(
                mapOf(PreviewRoute.ARG_DEBUG_SETTINGS to settings.encodeAsByteArray())
            )
        assertEquals(settings, handle.getDebugSettings())
    }

    @Test
    fun navigateToPreview_buildsCorrectRoute() {
        lateinit var navController: NavHostController
        composeTestRule.setContent {
            navController = rememberNavController()
            NavHost(navController = navController, startDestination = "start") {
                composable("start") {}
                composable(
                    "preview?externalCaptureMode={externalCaptureMode}&" +
                        "reviewAfterCapture={reviewAfterCapture}&" +
                        "captureUris={captureUris}&debugSettings={debugSettings}"
                ) {}
            }
        }
        composeTestRule.runOnIdle {
            navController.navigateToPreview(saveMode = true)
        }
        composeTestRule.runOnIdle {
            val route = navController.currentBackStackEntry?.destination?.route
            assertTrue(route?.startsWith("preview") == true)
        }
    }
}
