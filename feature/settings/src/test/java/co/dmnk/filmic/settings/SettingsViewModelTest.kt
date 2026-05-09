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
package co.dmnk.filmic.settings

import co.dmnk.filmic.settings.model.TYPICAL_SYSTEM_CONSTRAINTS
import co.dmnk.filmic.settings.testing.FakeSettingsRepository
import com.google.common.truth.Truth.assertThat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(sdk = [34])
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class SettingsViewModelTest {

    private val settingsRepository = FakeSettingsRepository
    private val constraintsRepository = SettableConstraintsRepositoryImpl()
    private lateinit var viewModel: SettingsViewModel

    @Before
    fun setup() {
        Dispatchers.setMain(StandardTestDispatcher())
        constraintsRepository.updateSystemConstraints(TYPICAL_SYSTEM_CONSTRAINTS)
        viewModel = SettingsViewModel(settingsRepository, constraintsRepository)
    }

    @Test
    fun settingsUiState_initialState() = runTest {
        val uiState = viewModel.settingsUiState.first { it is SettingsUiState.Enabled }
        assertThat(uiState).isInstanceOf(SettingsUiState.Enabled::class.java)
        val enabledState = uiState as SettingsUiState.Enabled
        assertThat(
            enabledState.aspectRatioUiState
        ).isInstanceOf(AspectRatioUiState.Enabled::class.java)
    }

    @Test
    fun setAspectRatio_updatesRepository() = runTest {
        advanceUntilIdle()
        val newAspectRatio = co.dmnk.filmic.model.AspectRatio.NINE_SIXTEEN
        viewModel.setAspectRatio(newAspectRatio)
        advanceUntilIdle()
        assertThat(
            settingsRepository.getCurrentDefaultCameraAppSettings().aspectRatio
        ).isEqualTo(newAspectRatio)
    }

    @Test
    fun setDarkMode_updatesRepository() = runTest {
        advanceUntilIdle()
        val newDarkMode = co.dmnk.filmic.model.DarkMode.DARK
        viewModel.setDarkMode(newDarkMode)
        advanceUntilIdle()
        assertThat(
            settingsRepository.getCurrentDefaultCameraAppSettings().darkMode
        ).isEqualTo(newDarkMode)
    }

    @Test
    fun setFlashMode_updatesRepository() = runTest {
        advanceUntilIdle()
        val newFlashMode = co.dmnk.filmic.model.FlashMode.ON
        viewModel.setFlashMode(newFlashMode)
        advanceUntilIdle()
        assertThat(
            settingsRepository.getCurrentDefaultCameraAppSettings().flashMode
        ).isEqualTo(newFlashMode)
    }

    @Test
    fun setStreamConfig_updatesRepository() = runTest {
        advanceUntilIdle()
        val newStreamConfig = co.dmnk.filmic.model.StreamConfig.SINGLE_STREAM
        viewModel.setStreamConfig(newStreamConfig)
        advanceUntilIdle()
        assertThat(
            settingsRepository.getCurrentDefaultCameraAppSettings().streamConfig
        ).isEqualTo(newStreamConfig)
    }

    @Test
    fun setVideoQuality_updatesRepository() = runTest {
        advanceUntilIdle()
        val newVideoQuality = co.dmnk.filmic.model.VideoQuality.HD
        viewModel.setVideoQuality(newVideoQuality)
        advanceUntilIdle()
        assertThat(
            settingsRepository.getCurrentDefaultCameraAppSettings().videoQuality
        ).isEqualTo(newVideoQuality)
    }
}
