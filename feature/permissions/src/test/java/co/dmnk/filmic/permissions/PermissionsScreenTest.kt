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
package co.dmnk.filmic.permissions

import android.Manifest
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.lifecycle.SavedStateHandle
import co.dmnk.filmic.permissions.navigation.PermissionsRoute
import co.dmnk.filmic.permissions.ui.CAMERA_PERMISSION_BUTTON
import com.google.accompanist.permissions.ExperimentalPermissionsApi
import com.google.accompanist.permissions.PermissionStatus
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@OptIn(ExperimentalPermissionsApi::class)
@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class PermissionsScreenTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun permissionsScreen_allPermissionsGranted_callsOnAllPermissionsGranted() {
        var allGrantedCalled = false
        val multiplePermissionsState = FakeMultiplePermissionsState(
            listOf(FakePermissionState(Manifest.permission.CAMERA, PermissionStatus.Granted))
        )
        val savedStateHandle = SavedStateHandle(
            mapOf(
                PermissionsRoute.ARG_REQUESTABLE_PERMISSIONS to arrayOf(Manifest.permission.CAMERA)
            )
        )
        val viewModel = PermissionsViewModel(savedStateHandle)

        composeTestRule.setContent {
            PermissionsScreen(
                permissionStates = multiplePermissionsState,
                onAllPermissionsGranted = { allGrantedCalled = true },
                onOpenAppSettings = {},
                viewModel = viewModel
            )
        }

        composeTestRule.waitForIdle()
        assertTrue(allGrantedCalled)
    }

    @Test
    fun permissionsScreen_permissionsNeeded_showsPermissionTemplate() {
        val multiplePermissionsState = FakeMultiplePermissionsState(
            listOf(
                FakePermissionState(
                    Manifest.permission.CAMERA,
                    PermissionStatus.Denied(shouldShowRationale = false)
                )
            )
        )
        val savedStateHandle = SavedStateHandle(
            mapOf(
                PermissionsRoute.ARG_REQUESTABLE_PERMISSIONS to arrayOf(Manifest.permission.CAMERA)
            )
        )
        val viewModel = PermissionsViewModel(savedStateHandle)

        composeTestRule.setContent {
            PermissionsScreen(
                permissionStates = multiplePermissionsState,
                onAllPermissionsGranted = {},
                onOpenAppSettings = {},
                viewModel = viewModel
            )
        }

        composeTestRule.waitForIdle()
        composeTestRule.onNodeWithTag(CAMERA_PERMISSION_BUTTON).assertIsDisplayed()
    }
}
