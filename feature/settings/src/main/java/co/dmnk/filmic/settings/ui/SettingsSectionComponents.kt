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
import co.dmnk.filmic.settings.GridLinesUiState
import co.dmnk.filmic.settings.HiResUiState
import co.dmnk.filmic.settings.R
import co.dmnk.filmic.settings.ZebraStripesUiState
import co.dmnk.filmic.settings.ZslUiState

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

/**
 * A reusable on/off switch setting whose value maps directly to a boolean preference.
 *
 * @param tag the test tag applied to the switch row.
 * @param title the setting title.
 * @param descriptionOn the supporting text shown when the setting is enabled.
 * @param descriptionOff the supporting text shown when the setting is disabled.
 * @param isEnabled the current value of the setting.
 * @param onToggle callback invoked with the new value when the switch is toggled.
 * @param modifier the [Modifier] to be applied to this setting.
 */
@Composable
private fun ToggleSetting(
    tag: String,
    title: String,
    descriptionOn: String,
    descriptionOff: String,
    isEnabled: Boolean,
    onToggle: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    SwitchSettingUI(
        modifier = modifier.testTag(tag),
        title = title,
        description = if (isEnabled) descriptionOn else descriptionOff,
        leadingIcon = null,
        onSwitchChanged = onToggle,
        settingValue = isEnabled,
        enabled = true
    )
}

/**
 * A setting component that toggles the zebra stripes monitoring overlay.
 *
 * @param zebraStripesUiState the current UI state of the zebra stripes setting.
 * @param setZebraStripesEnabled callback to update whether zebra stripes are enabled.
 * @param modifier the [Modifier] to be applied to this setting.
 */
@Composable
fun ZebraStripesSetting(
    zebraStripesUiState: ZebraStripesUiState,
    setZebraStripesEnabled: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    ToggleSetting(
        modifier = modifier,
        tag = BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG,
        title = stringResource(id = R.string.zebra_stripes_title),
        descriptionOn = stringResource(id = R.string.zebra_stripes_description_on),
        descriptionOff = stringResource(id = R.string.zebra_stripes_description_off),
        isEnabled = when (zebraStripesUiState) {
            is ZebraStripesUiState.Enabled -> zebraStripesUiState.enabled
        },
        onToggle = setZebraStripesEnabled
    )
}

/**
 * A setting component that toggles the composition grid lines overlay.
 *
 * @param gridLinesUiState the current UI state of the grid lines setting.
 * @param setGridLinesEnabled callback to update whether grid lines are enabled.
 * @param modifier the [Modifier] to be applied to this setting.
 */
@Composable
fun GridLinesSetting(
    gridLinesUiState: GridLinesUiState,
    setGridLinesEnabled: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    ToggleSetting(
        modifier = modifier,
        tag = BTN_SWITCH_SETTING_GRID_LINES_TAG,
        title = stringResource(id = R.string.grid_lines_title),
        descriptionOn = stringResource(id = R.string.grid_lines_description_on),
        descriptionOff = stringResource(id = R.string.grid_lines_description_off),
        isEnabled = when (gridLinesUiState) {
            is GridLinesUiState.Enabled -> gridLinesUiState.enabled
        },
        onToggle = setGridLinesEnabled
    )
}

/**
 * A setting component that toggles Zero Shutter Lag (ZSL).
 *
 * @param zslUiState the current UI state of the ZSL setting.
 * @param setZslEnabled callback to update whether ZSL is enabled.
 * @param modifier the [Modifier] to be applied to this setting.
 */
@Composable
fun ZslSetting(
    zslUiState: ZslUiState,
    setZslEnabled: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    ToggleSetting(
        modifier = modifier,
        tag = BTN_SWITCH_SETTING_ZSL_TAG,
        title = stringResource(id = R.string.zsl_title),
        descriptionOn = stringResource(id = R.string.zsl_description_on),
        descriptionOff = stringResource(id = R.string.zsl_description_off),
        isEnabled = when (zslUiState) {
            is ZslUiState.Enabled -> zslUiState.enabled
        },
        onToggle = setZslEnabled
    )
}

/**
 * A setting component that toggles high-resolution capture mode.
 *
 * @param hiResUiState the current UI state of the high-resolution setting.
 * @param setHiResEnabled callback to update whether high-resolution capture is enabled.
 * @param modifier the [Modifier] to be applied to this setting.
 */
@Composable
fun HiResSetting(
    hiResUiState: HiResUiState,
    setHiResEnabled: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    ToggleSetting(
        modifier = modifier,
        tag = BTN_SWITCH_SETTING_HI_RES_TAG,
        title = stringResource(id = R.string.hi_res_title),
        descriptionOn = stringResource(id = R.string.hi_res_description_on),
        descriptionOff = stringResource(id = R.string.hi_res_description_off),
        isEnabled = when (hiResUiState) {
            is HiResUiState.Enabled -> hiResUiState.enabled
        },
        onToggle = setHiResEnabled
    )
}
