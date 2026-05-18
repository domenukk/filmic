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
import androidx.lifecycle.SavedStateHandle
import co.dmnk.filmic.permissions.navigation.PermissionsRoute
import com.google.accompanist.permissions.ExperimentalPermissionsApi
import com.google.accompanist.permissions.MultiplePermissionsState
import com.google.accompanist.permissions.PermissionState
import com.google.accompanist.permissions.PermissionStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalPermissionsApi::class)
class FakePermissionState(
    override val permission: String,
    override val status: PermissionStatus
) : PermissionState {
    override fun launchPermissionRequest() {}
}

@OptIn(ExperimentalPermissionsApi::class)
class FakeMultiplePermissionsState(
    override val permissions: List<PermissionState>
) : MultiplePermissionsState {
    override val revokedPermissions: List<PermissionState>
        get() = permissions.filter { it.status !is PermissionStatus.Granted }
    override val allPermissionsGranted: Boolean
        get() = permissions.all { it.status is PermissionStatus.Granted }
    override val shouldShowRationale: Boolean
        get() =
            permissions.any {
                it.status is PermissionStatus.Denied &&
                    (it.status as PermissionStatus.Denied).shouldShowRationale
            }
    override fun launchMultiplePermissionRequest() {}
}

@OptIn(ExperimentalPermissionsApi::class, ExperimentalCoroutinesApi::class)
class PermissionsViewModelTest {

    private val testDispatcher = StandardTestDispatcher()

    @Before
    fun setUp() {
        Dispatchers.setMain(testDispatcher)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun initialUiState_withNoPermissions_returnsAllPermissionsGranted() = runTest {
        val savedStateHandle = SavedStateHandle()
        val viewModel = PermissionsViewModel(savedStateHandle)
        val collectJob = backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            viewModel.permissionsUiState.collect {}
        }
        assertEquals(PermissionsUiState.AllPermissionsGranted, viewModel.permissionsUiState.value)
    }

    @Test
    fun initialUiState_withPermissions_returnsPermissionsNeededForFirst() = runTest {
        val savedStateHandle =
            SavedStateHandle(
                mapOf(
                    PermissionsRoute.ARG_REQUESTABLE_PERMISSIONS to
                        arrayOf(Manifest.permission.CAMERA, Manifest.permission.RECORD_AUDIO)
                )
            )
        val viewModel = PermissionsViewModel(savedStateHandle)
        val collectJob = backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            viewModel.permissionsUiState.collect {}
        }
        assertEquals(
            PermissionsUiState.PermissionsNeeded(PermissionEnum.CAMERA),
            viewModel.permissionsUiState.value
        )
    }

    @Test
    fun updatePermissionStates_allGranted_updatesToAllPermissionsGranted() = runTest {
        val savedStateHandle =
            SavedStateHandle(
                mapOf(
                    PermissionsRoute.ARG_REQUESTABLE_PERMISSIONS to
                        arrayOf(Manifest.permission.CAMERA)
                )
            )
        val viewModel = PermissionsViewModel(savedStateHandle)
        val collectJob = backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            viewModel.permissionsUiState.collect {}
        }
        assertEquals(
            PermissionsUiState.PermissionsNeeded(PermissionEnum.CAMERA),
            viewModel.permissionsUiState.value
        )

        val multiplePermissionsState = FakeMultiplePermissionsState(
            listOf(FakePermissionState(Manifest.permission.CAMERA, PermissionStatus.Granted))
        )

        viewModel.updatePermissionStates(multiplePermissionsState)
        testScheduler.advanceUntilIdle()
        assertEquals(PermissionsUiState.AllPermissionsGranted, viewModel.permissionsUiState.value)
    }

    @Test
    fun getRequestablePermissions_filtersGrantedAndDeniedOptionalPermissions() {
        val multiplePermissionsState = FakeMultiplePermissionsState(
            listOf(
                FakePermissionState(
                    Manifest.permission.CAMERA,
                    PermissionStatus.Denied(shouldShowRationale = true)
                ),
                FakePermissionState(
                    Manifest.permission.RECORD_AUDIO,
                    PermissionStatus.Denied(shouldShowRationale = true)
                ),
                FakePermissionState(
                    Manifest.permission.WRITE_EXTERNAL_STORAGE,
                    PermissionStatus.Granted
                )
            )
        )

        val requestable = getRequestablePermissions(multiplePermissionsState)
        assertEquals(listOf(PermissionEnum.CAMERA), requestable)
    }
}
