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
package co.dmnk.filmic.permissions.navigation

import android.Manifest
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.lifecycle.SavedStateHandle
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import co.dmnk.filmic.permissions.PermissionEnum
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@RunWith(RobolectricTestRunner::class)
class PermissionsNavigationTest {

    @get:Rule
    val composeTestRule = createComposeRule()

    @Test
    fun permissionsRoute_toString_isCorrect() {
        assertEquals("permissions", PermissionsRoute.toString())
    }

    @Test
    fun getRequestablePermissions_fromSavedStateHandle_returnsCorrectList() {
        val savedStateHandle = SavedStateHandle(
            mapOf(
                PermissionsRoute.ARG_REQUESTABLE_PERMISSIONS to arrayOf(
                    Manifest.permission.CAMERA,
                    Manifest.permission.RECORD_AUDIO
                )
            )
        )
        val permissions = savedStateHandle.getRequestablePermissions()
        assertEquals(listOf(PermissionEnum.CAMERA, PermissionEnum.RECORD_AUDIO), permissions)
    }

    @Test
    fun getRequestablePermissions_emptySavedStateHandle_returnsEmptyList() {
        val savedStateHandle = SavedStateHandle()
        val permissions = savedStateHandle.getRequestablePermissions()
        assertTrue(permissions.isEmpty())
    }

    @Test
    fun navigateToPermissions_navigatesToCorrectRoute() {
        lateinit var navController: NavHostController
        composeTestRule.setContent {
            navController = rememberNavController()
            NavHost(navController = navController, startDestination = "start") {
                composable("start") {}
                composable("permissions?requestable_permissions={requestable_permissions}") {}
            }
        }
        composeTestRule.runOnIdle {
            navController.navigateToPermissions(listOf(Manifest.permission.CAMERA))
        }
        composeTestRule.runOnIdle {
            val route = navController.currentBackStackEntry?.destination?.route
            assertEquals("permissions?requestable_permissions={requestable_permissions}", route)
        }
    }

    @Test
    fun popUpToPermissions_buildsCorrectNavOptions() {
        lateinit var navController: NavHostController
        composeTestRule.setContent {
            navController = rememberNavController()
            NavHost(navController = navController, startDestination = "start") {
                composable("start") {}
                composable("permissions") {}
                composable("other") {}
            }
        }
        composeTestRule.runOnIdle {
            navController.navigate("permissions")
            navController.navigate("other") {
                popUpToPermissions()
            }
        }
        composeTestRule.runOnIdle {
            val entries = navController.currentBackStack.value.map { it.destination.route }
            assertFalse(entries.contains("permissions"))
            assertTrue(entries.contains("other"))
            assertTrue(entries.contains("start"))
        }
    }
}
