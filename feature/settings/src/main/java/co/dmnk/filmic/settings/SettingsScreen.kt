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
package co.dmnk.filmic.settings

import android.Manifest
import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DarkMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.ui.AspectRatioSetting
import co.dmnk.filmic.settings.ui.BTN_SWITCH_SETTING_GRID_LINES_TAG
import co.dmnk.filmic.settings.ui.BTN_SWITCH_SETTING_HI_RES_TAG
import co.dmnk.filmic.settings.ui.BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG
import co.dmnk.filmic.settings.ui.BTN_SWITCH_SETTING_ZSL_TAG
import co.dmnk.filmic.settings.ui.ColorSelectorSettingUI
import co.dmnk.filmic.settings.ui.ConcurrentCameraSetting
import co.dmnk.filmic.settings.ui.DarkModeSetting
import co.dmnk.filmic.settings.ui.DefaultCameraFacing
import co.dmnk.filmic.settings.ui.DynamicColorSetting
import co.dmnk.filmic.settings.ui.FlashModeSetting
import co.dmnk.filmic.settings.ui.LowLightBoostPrioritySetting
import co.dmnk.filmic.settings.ui.MaxVideoDurationSetting
import co.dmnk.filmic.settings.ui.RecordingAudioSetting
import co.dmnk.filmic.settings.ui.SETTINGS_TITLE
import co.dmnk.filmic.settings.ui.SectionHeader
import co.dmnk.filmic.settings.ui.SettingsPageHeader
import co.dmnk.filmic.settings.ui.SliderSettingUI
import co.dmnk.filmic.settings.ui.StabilizationSetting
import co.dmnk.filmic.settings.ui.StreamConfigSetting
import co.dmnk.filmic.settings.ui.SwitchSettingUI
import co.dmnk.filmic.settings.ui.TargetFpsSetting
import co.dmnk.filmic.settings.ui.VersionInfo
import co.dmnk.filmic.settings.ui.VideoQualitySetting
import co.dmnk.filmic.settings.ui.theme.SettingsPreviewTheme
import com.google.accompanist.permissions.ExperimentalPermissionsApi
import com.google.accompanist.permissions.rememberMultiplePermissionsState

/**
 * Screen used for the Settings feature.
 */

@OptIn(ExperimentalPermissionsApi::class)
@Composable
fun SettingsScreen(
    versionInfo: VersionInfoHolder,
    viewModel: SettingsViewModel = hiltViewModel(),
    onNavigateBack: () -> Unit
) {
    val settingsUiState by viewModel.settingsUiState.collectAsState()

    SettingsScreen(
        uiState = settingsUiState,
        versionInfo = versionInfo,
        onNavigateBack = onNavigateBack,
        setDefaultLensFacing = viewModel::setDefaultLensFacing,
        setFlashMode = viewModel::setFlashMode,
        setTargetFrameRate = viewModel::setTargetFrameRate,
        setAspectRatio = viewModel::setAspectRatio,
        setCaptureMode = viewModel::setStreamConfig,
        setAudio = viewModel::setVideoAudio,
        setStabilizationMode = viewModel::setStabilizationMode,
        setMaxVideoDuration = viewModel::setMaxVideoDuration,
        setDarkMode = viewModel::setDarkMode,
        setVideoQuality = viewModel::setVideoQuality,
        setLowLightBoostPriority = viewModel::setLowLightBoostPriority,
        setDynamicColor = viewModel::setDynamicColor,
        setZebraStripesEnabled = viewModel::setZebraStripesEnabled,
        setPeakingSensitivity = viewModel::setPeakingSensitivity,
        setPeakingColor = viewModel::setPeakingColor,
        setGridLinesEnabled = viewModel::setGridLinesEnabled,
        setZslEnabled = viewModel::setZslEnabled,
        setHiResEnabled = viewModel::setHiResEnabled,
        setBurstCount = viewModel::setBurstCount,
        setConcurrentCameraMode = viewModel::setConcurrentCameraMode
    )
    val permissionStates = rememberMultiplePermissionsState(
        permissions =
        listOf(
            Manifest.permission.CAMERA,
            Manifest.permission.RECORD_AUDIO,
            Manifest.permission.READ_EXTERNAL_STORAGE
        )
    )

    viewModel.setGrantedPermissions(permissionStates)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SettingsScreen(
    uiState: SettingsUiState,
    versionInfo: VersionInfoHolder,
    onNavigateBack: () -> Unit = {},
    setDefaultLensFacing: (LensFacing) -> Unit = {},
    setFlashMode: (FlashMode) -> Unit = {},
    setTargetFrameRate: (Int) -> Unit = {},
    setAspectRatio: (AspectRatio) -> Unit = {},
    setCaptureMode: (StreamConfig) -> Unit = {},
    setStabilizationMode: (StabilizationMode) -> Unit = {},
    setAudio: (Boolean) -> Unit = {},
    setMaxVideoDuration: (Long) -> Unit = {},
    setDarkMode: (DarkMode) -> Unit = {},
    setVideoQuality: (VideoQuality) -> Unit = {},
    setLowLightBoostPriority: (LowLightBoostPriority) -> Unit = {},
    setDynamicColor: (Boolean) -> Unit = {},
    setZebraStripesEnabled: (Boolean) -> Unit = {},
    setPeakingSensitivity: (Float) -> Unit = {},
    setPeakingColor: (Int) -> Unit = {},
    setGridLinesEnabled: (Boolean) -> Unit = {},
    setZslEnabled: (Boolean) -> Unit = {},
    setHiResEnabled: (Boolean) -> Unit = {},
    setBurstCount: (Int) -> Unit = {},
    setConcurrentCameraMode: (ConcurrentCameraMode) -> Unit = {}
) {
    val scrollBehavior = TopAppBarDefaults.pinnedScrollBehavior(
        rememberTopAppBarState()
    )

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        topBar = {
            SettingsPageHeader(
                modifier = Modifier.testTag(SETTINGS_TITLE),
                title = stringResource(id = R.string.settings_title),
                navBack = onNavigateBack,
                scrollBehavior = scrollBehavior
            )
        }
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .background(color = MaterialTheme.colorScheme.background)
        ) {
            if (uiState is SettingsUiState.Enabled) {
                SettingsList(
                    uiState = uiState,
                    versionInfo = versionInfo,
                    setDefaultLensFacing = setDefaultLensFacing,
                    setFlashMode = setFlashMode,
                    setTargetFrameRate = setTargetFrameRate,
                    setAspectRatio = setAspectRatio,
                    setCaptureMode = setCaptureMode,
                    setStabilizationMode = setStabilizationMode,
                    setAudio = setAudio,
                    setMaxVideoDuration = setMaxVideoDuration,
                    setDarkMode = setDarkMode,
                    setVideoQuality = setVideoQuality,
                    setLowLightBoostPriority = setLowLightBoostPriority,
                    setDynamicColor = setDynamicColor,
                    setZebraStripesEnabled = setZebraStripesEnabled,
                    setPeakingSensitivity = setPeakingSensitivity,
                    setPeakingColor = setPeakingColor,
                    setGridLinesEnabled = setGridLinesEnabled,
                    setZslEnabled = setZslEnabled,
                    setHiResEnabled = setHiResEnabled,
                    setBurstCount = setBurstCount,
                    setConcurrentCameraMode = setConcurrentCameraMode
                )
            }
        }
    }
}

@Composable
internal fun SettingsList(
    uiState: SettingsUiState.Enabled,
    versionInfo: VersionInfoHolder,
    setDefaultLensFacing: (LensFacing) -> Unit = {},
    setFlashMode: (FlashMode) -> Unit = {},
    setTargetFrameRate: (Int) -> Unit = {},
    setAspectRatio: (AspectRatio) -> Unit = {},
    setCaptureMode: (StreamConfig) -> Unit = {},
    setLowLightBoostPriority: (LowLightBoostPriority) -> Unit = {},
    setAudio: (Boolean) -> Unit = {},
    setStabilizationMode: (StabilizationMode) -> Unit = {},
    setVideoQuality: (VideoQuality) -> Unit = {},
    setMaxVideoDuration: (Long) -> Unit = {},
    setDarkMode: (DarkMode) -> Unit = {},
    setDynamicColor: (Boolean) -> Unit = {},
    setZebraStripesEnabled: (Boolean) -> Unit = {},
    setPeakingSensitivity: (Float) -> Unit = {},
    setPeakingColor: (Int) -> Unit = {},
    setGridLinesEnabled: (Boolean) -> Unit = {},
    setZslEnabled: (Boolean) -> Unit = {},
    setHiResEnabled: (Boolean) -> Unit = {},
    setBurstCount: (Int) -> Unit = {},
    setConcurrentCameraMode: (ConcurrentCameraMode) -> Unit = {}
) {
    SectionHeader(title = stringResource(id = R.string.section_title_camera_settings))

    DefaultCameraFacing(
        lensUiState = uiState.lensFlipUiState,
        setDefaultLensFacing = setDefaultLensFacing
    )

    FlashModeSetting(
        flashUiState = uiState.flashUiState,
        setFlashMode = setFlashMode
    )

    TargetFpsSetting(
        fpsUiState = uiState.fpsUiState,
        setTargetFps = setTargetFrameRate
    )

    AspectRatioSetting(
        aspectRatioUiState = uiState.aspectRatioUiState,
        setAspectRatio = setAspectRatio
    )

    StreamConfigSetting(
        streamConfigUiState = uiState.streamConfigUiState,
        setStreamConfig = setCaptureMode
    )

    LowLightBoostPrioritySetting(
        lowLightBoostPriorityUiState = uiState.lowLightBoostPriorityUiState,
        setLowLightBoostPriority = setLowLightBoostPriority
    )
    SectionHeader(title = stringResource(R.string.section_title_recording_settings))

    RecordingAudioSetting(
        audioUiState = uiState.audioUiState,
        setDefaultAudio = setAudio
    )

    MaxVideoDurationSetting(
        maxVideoDurationUiState = uiState.maxVideoDurationUiState,
        setMaxDuration = setMaxVideoDuration
    )

    ConcurrentCameraSetting(
        concurrentCameraUiState = uiState.concurrentCameraUiState,
        setConcurrentCameraMode = setConcurrentCameraMode
    )

    StabilizationSetting(
        stabilizationUiState = uiState.stabilizationUiState,
        setStabilizationMode = setStabilizationMode
    )

    VideoQualitySetting(
        videQualityUiState = uiState.videoQualityUiState,
        setVideoQuality = setVideoQuality
    )

    SectionHeader(title = stringResource(id = R.string.section_title_monitoring_settings))

    SwitchSettingUI(
        modifier = Modifier.testTag(BTN_SWITCH_SETTING_ZEBRA_STRIPES_TAG),
        title = stringResource(id = R.string.zebra_stripes_title),
        settingValue = (uiState.zebraStripesUiState as ZebraStripesUiState.Enabled).isEnabled,
        onSwitchChanged = setZebraStripesEnabled,
        enabled = true,
        description = null,
        leadingIcon = null
    )

    SwitchSettingUI(
        modifier = Modifier.testTag(BTN_SWITCH_SETTING_GRID_LINES_TAG),
        title = stringResource(id = R.string.grid_lines_title),
        settingValue = (uiState.gridLinesUiState as GridLinesUiState.Enabled).isEnabled,
        onSwitchChanged = setGridLinesEnabled,
        enabled = true,
        description = null,
        leadingIcon = null
    )

    SwitchSettingUI(
        modifier = Modifier.testTag(BTN_SWITCH_SETTING_ZSL_TAG),
        title = stringResource(id = R.string.zsl_title),
        settingValue = (uiState.zslUiState as ZslUiState.Enabled).isEnabled,
        onSwitchChanged = setZslEnabled,
        enabled = true,
        description = null,
        leadingIcon = null
    )

    SwitchSettingUI(
        modifier = Modifier.testTag(BTN_SWITCH_SETTING_HI_RES_TAG),
        title = stringResource(id = R.string.hi_res_title),
        settingValue = (uiState.hiResUiState as HiResUiState.Enabled).isEnabled,
        onSwitchChanged = setHiResEnabled,
        enabled = true,
        description = null,
        leadingIcon = null
    )

    SliderSettingUI(
        value = (
            uiState.peakingSensitivityUiState
                as PeakingSensitivityUiState.Enabled
            ).sensitivity,
        onValueChange = setPeakingSensitivity,
        range = 0f..100f,
        title = stringResource(id = R.string.peaking_sensitivity_title),
        modifier = Modifier.testTag("SLIDER_PEAKING")
    )

    ColorSelectorSettingUI(
        title = stringResource(id = R.string.peaking_color_title),
        colors = listOf(Color(0xFFE53935), Color.Green, Color.White),
        currentColorIndex = (uiState.peakingColorUiState as PeakingColorUiState.Enabled).color,
        onColorSelected = setPeakingColor
    )

    SliderSettingUI(
        value = (uiState.burstCountUiState as BurstCountUiState.Enabled).count.toFloat(),
        onValueChange = { setBurstCount(it.toInt()) },
        range = 1f..12f,
        steps = 10,
        title = stringResource(id = R.string.burst_count_title),
        modifier = Modifier.testTag("SLIDER_BURST_COUNT")
    )

    Spacer(modifier = Modifier.height(16.dp))

    SectionHeader(title = stringResource(id = R.string.section_title_app_settings))

    DarkModeSetting(
        darkModeUiState = uiState.darkModeUiState,
        setDarkMode = setDarkMode
    )

    DynamicColorSetting(
        dynamicColorUiState = uiState.dynamicColorUiState,
        setDynamicColor = setDynamicColor
    )

    SectionHeader(title = stringResource(id = R.string.section_title_software_info))

    VersionInfo(
        versionName = versionInfo.versionName,
        buildType = versionInfo.buildType
    )
}

data class VersionInfoHolder(val versionName: String, val buildType: String)

@Preview(name = "Light Mode")
@Preview(name = "Dark Mode", uiMode = Configuration.UI_MODE_NIGHT_YES)
@Composable
private fun Preview_SettingsScreen() {
    SettingsPreviewTheme {
        SettingsScreen(
            uiState = TYPICAL_SETTINGS_UISTATE,
            versionInfo = VersionInfoHolder(
                versionName = "1.0.0",
                buildType = "release"
            )
        )
    }
}
