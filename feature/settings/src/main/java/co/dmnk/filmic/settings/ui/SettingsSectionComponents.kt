/*
 * Copyright (C) 2023 The Android Open Source Project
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
package co.dmnk.filmic.settings.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.settings.AudioUiState
import co.dmnk.filmic.settings.ConcurrentCameraUiState
import co.dmnk.filmic.settings.DarkModeUiState
import co.dmnk.filmic.settings.FlipLensUiState
import co.dmnk.filmic.settings.R

@Composable
fun DarkModeSetting(
    darkModeUiState: DarkModeUiState,
    setDarkMode: (DarkMode) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_DARK_MODE_TAG),
        title = stringResource(id = R.string.dark_mode_title),
        leadingIcon = null,
        enabled = true,
        description = when (darkModeUiState) {
            is DarkModeUiState.Enabled -> {
                when (darkModeUiState.currentDarkMode) {
                    DarkMode.SYSTEM -> stringResource(id = R.string.dark_mode_description_system)
                    DarkMode.DARK -> stringResource(id = R.string.dark_mode_description_dark)
                    DarkMode.LIGHT -> stringResource(id = R.string.dark_mode_description_light)
                }
            }
        },
        popupContents = {
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = modifier.testTag(BTN_DIALOG_DARK_MODE_OPTION_ON_TAG),
                    text = stringResource(id = R.string.dark_mode_selector_dark),
                    selected = darkModeUiState.currentDarkMode == DarkMode.DARK,
                    enabled = true,
                    onClick = { setDarkMode(DarkMode.DARK) }
                )
                SingleChoiceSelector(
                    modifier = modifier.testTag(BTN_DIALOG_DARK_MODE_OPTION_OFF_TAG),
                    text = stringResource(id = R.string.dark_mode_selector_light),
                    selected = darkModeUiState.currentDarkMode == DarkMode.LIGHT,
                    enabled = true,
                    onClick = { setDarkMode(DarkMode.LIGHT) }
                )
                SingleChoiceSelector(
                    modifier = modifier.testTag(BTN_DIALOG_DARK_MODE_OPTION_SYSTEM_TAG),
                    text = stringResource(id = R.string.dark_mode_selector_system),
                    selected = darkModeUiState.currentDarkMode == DarkMode.SYSTEM,
                    enabled = true,
                    onClick = { setDarkMode(DarkMode.SYSTEM) }
                )
            }
        }
    )
}

@Composable
fun DefaultCameraFacing(
    modifier: Modifier = Modifier,
    lensUiState: FlipLensUiState,
    setDefaultLensFacing: (LensFacing) -> Unit
) {
    val description = stringResource(
        when (lensUiState.currentLensFacing) {
            LensFacing.FRONT -> R.string.default_facing_camera_description_front
            LensFacing.BACK -> R.string.default_facing_camera_description_back
        }
    )
    SwitchSettingUI(
        modifier = modifier
            .testTag(BTN_SWITCH_SETTING_LENS_FACING_TAG)
            .semantics {
                stateDescription = description
            },
        title = stringResource(id = R.string.default_facing_camera_title),
        description = when (lensUiState) {
            is FlipLensUiState.Disabled -> {
                disabledRationaleString(disabledRationale = lensUiState.disabledRationale)
            }

            is FlipLensUiState.Enabled -> {
                null
            }
        },
        leadingIcon = null,
        onSwitchChanged = { on ->
            setDefaultLensFacing(if (on) LensFacing.FRONT else LensFacing.BACK)
        },
        settingValue = lensUiState.currentLensFacing == LensFacing.FRONT,
        enabled = lensUiState is FlipLensUiState.Enabled
    )
}

@Composable
fun RecordingAudioSetting(
    modifier: Modifier = Modifier,
    audioUiState: AudioUiState,
    setDefaultAudio: (Boolean) -> Unit
) {
    SwitchSettingUI(
        modifier = modifier.testTag(BTN_SWITCH_SETTING_ENABLE_AUDIO_TAG),
        title = stringResource(id = R.string.audio_title),
        description = when (audioUiState) {
            is AudioUiState.Enabled.On -> {
                stringResource(R.string.audio_selector_on)
            }

            is AudioUiState.Enabled.Mute -> {
                stringResource(R.string.audio_selector_off)
            }

            is AudioUiState.Disabled -> {
                disabledRationaleString(disabledRationale = audioUiState.disabledRationale)
            }
        },
        leadingIcon = null,
        onSwitchChanged = { on -> setDefaultAudio(on) },
        settingValue = when (audioUiState) {
            is AudioUiState.Enabled.On -> true
            is AudioUiState.Disabled, is AudioUiState.Enabled.Mute -> false
        },
        enabled = audioUiState is AudioUiState.Enabled
    )
}

/**
 * A setting component that allows the user to enable or disable concurrent camera mode.
 *
 * @param modifier the [Modifier] to be applied to this setting.
 * @param concurrentCameraUiState the current UI state of the concurrent camera setting.
 * @param setConcurrentCameraMode callback to update the concurrent camera mode.
 */
@Composable
internal fun ConcurrentCameraSetting(
    modifier: Modifier = Modifier,
    concurrentCameraUiState: ConcurrentCameraUiState,
    setConcurrentCameraMode: (ConcurrentCameraMode) -> Unit
) {
    SwitchSettingUI(
        modifier = modifier.testTag(BTN_SWITCH_SETTING_CONCURRENT_CAMERA_TAG),
        title = stringResource(id = R.string.concurrent_camera_title),
        description = when (concurrentCameraUiState) {
            is ConcurrentCameraUiState.Enabled -> {
                when (concurrentCameraUiState.currentConcurrentCameraMode) {
                    ConcurrentCameraMode.DUAL -> stringResource(
                        R.string.concurrent_camera_description_on
                    )

                    ConcurrentCameraMode.OFF -> stringResource(
                        R.string.concurrent_camera_description_off
                    )
                }
            }

            is ConcurrentCameraUiState.Disabled -> {
                disabledRationaleString(
                    disabledRationale = concurrentCameraUiState.disabledRationale
                )
            }
        },
        leadingIcon = null,
        onSwitchChanged = { on ->
            setConcurrentCameraMode(
                if (on) ConcurrentCameraMode.DUAL else ConcurrentCameraMode.OFF
            )
        },
        settingValue = when (concurrentCameraUiState) {
            is ConcurrentCameraUiState.Enabled ->
                concurrentCameraUiState.currentConcurrentCameraMode ==
                    ConcurrentCameraMode.DUAL

            is ConcurrentCameraUiState.Disabled -> false
        },
        enabled = concurrentCameraUiState is ConcurrentCameraUiState.Enabled
    )
}
