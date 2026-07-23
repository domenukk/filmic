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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import co.dmnk.filmic.core.camera.effects.SingleStreamEffectKey
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.NONE_EFFECT_ID
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.TARGET_FPS_15
import co.dmnk.filmic.model.TARGET_FPS_30
import co.dmnk.filmic.model.TARGET_FPS_60
import co.dmnk.filmic.model.TARGET_FPS_AUTO
import co.dmnk.filmic.model.UNLIMITED_VIDEO_DURATION
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.AspectRatioUiState
import co.dmnk.filmic.settings.CameraEffectUiState
import co.dmnk.filmic.settings.FIVE_SECONDS_DURATION
import co.dmnk.filmic.settings.FlashUiState
import co.dmnk.filmic.settings.FpsUiState
import co.dmnk.filmic.settings.LowLightBoostPriorityUiState
import co.dmnk.filmic.settings.MaxVideoDurationUiState
import co.dmnk.filmic.settings.R
import co.dmnk.filmic.settings.SIXTY_SECONDS_DURATION
import co.dmnk.filmic.settings.SingleSelectableState
import co.dmnk.filmic.settings.StabilizationUiState
import co.dmnk.filmic.settings.TEN_SECONDS_DURATION
import co.dmnk.filmic.settings.THIRTY_SECONDS_DURATION
import co.dmnk.filmic.settings.VideoQualityUiState

/**
 * MAJOR SETTING UI COMPONENTS
 * these are ready to be popped into the ui
 */

@Composable
fun FlashModeSetting(
    flashUiState: FlashUiState,
    setFlashMode: (FlashMode) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_FLASH_TAG),
        title = stringResource(id = R.string.flash_mode_title),
        leadingIcon = null,
        enabled = flashUiState is FlashUiState.Enabled,
        description =
        when (flashUiState) {
            is FlashUiState.Enabled -> when (flashUiState.currentFlashMode) {
                FlashMode.AUTO -> stringResource(id = R.string.flash_mode_description_auto)
                FlashMode.ON -> stringResource(id = R.string.flash_mode_description_on)
                FlashMode.OFF -> stringResource(id = R.string.flash_mode_description_off)
                FlashMode.LOW_LIGHT_BOOST -> stringResource(
                    id = R.string.flash_mode_description_llb
                )
            }

            is FlashUiState.Disabled -> stringResource(
                flashUiState.disabledRationale.reasonTextResId,
                stringResource(flashUiState.disabledRationale.affectedSettingNameResId)
            )
        },
        popupContents = {
            if (flashUiState is FlashUiState.Enabled) {
                Column(Modifier.selectableGroup()) {
                    SingleChoiceSelector(
                        modifier = Modifier.testTag(BTN_DIALOG_FLASH_OPTION_AUTO_TAG),
                        text = stringResource(id = R.string.flash_mode_selector_auto),
                        selected = flashUiState.currentFlashMode == FlashMode.AUTO,
                        enabled = flashUiState.autoSelectableState is
                            SingleSelectableState.Selectable,
                        onClick = { setFlashMode(FlashMode.AUTO) }
                    )

                    SingleChoiceSelector(
                        modifier = Modifier.testTag(BTN_DIALOG_FLASH_OPTION_ON_TAG),
                        text = stringResource(id = R.string.flash_mode_selector_on),
                        selected = flashUiState.currentFlashMode == FlashMode.ON,
                        enabled = flashUiState.onSelectableState is
                            SingleSelectableState.Selectable,
                        onClick = { setFlashMode(FlashMode.ON) }
                    )

                    SingleChoiceSelector(
                        modifier = Modifier.testTag(BTN_DIALOG_FLASH_OPTION_LLB_TAG),
                        text = stringResource(id = R.string.flash_mode_selector_llb),
                        selected = flashUiState.currentFlashMode == FlashMode.LOW_LIGHT_BOOST,
                        enabled = flashUiState.lowLightSelectableState is
                            SingleSelectableState.Selectable,
                        onClick = { setFlashMode(FlashMode.LOW_LIGHT_BOOST) }
                    )

                    SingleChoiceSelector(
                        modifier = Modifier.testTag(BTN_DIALOG_FLASH_OPTION_OFF_TAG),
                        text = stringResource(id = R.string.flash_mode_selector_off),
                        selected = flashUiState.currentFlashMode == FlashMode.OFF,
                        enabled = true,
                        onClick = { setFlashMode(FlashMode.OFF) }
                    )
                }
            }
        }
    )
}

@Composable
fun AspectRatioSetting(
    aspectRatioUiState: AspectRatioUiState,
    setAspectRatio: (AspectRatio) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_ASPECT_RATIO_TAG),
        title = stringResource(id = R.string.aspect_ratio_title),
        leadingIcon = null,
        description =
        if (aspectRatioUiState is AspectRatioUiState.Enabled) {
            when (aspectRatioUiState.currentAspectRatio) {
                AspectRatio.NINE_SIXTEEN -> stringResource(
                    id = R.string.aspect_ratio_description_9_16
                )

                AspectRatio.THREE_FOUR -> stringResource(
                    id = R.string.aspect_ratio_description_3_4
                )

                AspectRatio.ONE_ONE -> stringResource(
                    id = R.string.aspect_ratio_description_1_1
                )
            }
        } else {
            TODO("aspect ratio currently has no disabled criteria")
        },
        enabled = true,
        popupContents = {
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = Modifier.testTag(BTN_DIALOG_ASPECT_RATIO_OPTION_9_16_TAG),
                    text = stringResource(id = R.string.aspect_ratio_selector_9_16),
                    selected = aspectRatioUiState.currentAspectRatio == AspectRatio.NINE_SIXTEEN,
                    enabled = true,
                    onClick = { setAspectRatio(AspectRatio.NINE_SIXTEEN) }
                )
                SingleChoiceSelector(
                    modifier = Modifier.testTag(BTN_DIALOG_ASPECT_RATIO_OPTION_3_4_TAG),
                    text = stringResource(id = R.string.aspect_ratio_selector_3_4),
                    selected = aspectRatioUiState.currentAspectRatio == AspectRatio.THREE_FOUR,
                    enabled = true,
                    onClick = { setAspectRatio(AspectRatio.THREE_FOUR) }
                )
                SingleChoiceSelector(
                    modifier = Modifier.testTag(BTN_DIALOG_ASPECT_RATIO_OPTION_1_1_TAG),
                    text = stringResource(id = R.string.aspect_ratio_selector_1_1),
                    selected = aspectRatioUiState.currentAspectRatio == AspectRatio.ONE_ONE,
                    enabled = true,
                    onClick = { setAspectRatio(AspectRatio.ONE_ONE) }
                )
            }
        }
    )
}

@Composable
fun CameraEffectSetting(
    cameraEffectUiState: CameraEffectUiState,
    setCameraEffect: (CameraEffectId) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_STREAM_CONFIG_TAG),
        title = stringResource(id = R.string.stream_config_title),
        leadingIcon = null,
        enabled = cameraEffectUiState is CameraEffectUiState.Enabled,
        description = when (cameraEffectUiState) {
            is CameraEffectUiState.Enabled -> {
                if (cameraEffectUiState.currentCameraEffect == NONE_EFFECT_ID) {
                    stringResource(id = R.string.stream_config_description_multi_stream)
                } else {
                    stringResource(id = R.string.stream_config_description_single_stream)
                }
            }

            is CameraEffectUiState.Disabled -> {
                disabledRationaleString(disabledRationale = cameraEffectUiState.disabledRationale)
            }
        },
        popupContents = {
            Column(Modifier.selectableGroup()) {
                if (cameraEffectUiState is CameraEffectUiState.Enabled) {
                    SingleChoiceSelector(
                        modifier = Modifier.testTag(
                            BTN_DIALOG_STREAM_CONFIG_OPTION_MULTI_STREAM_CAPTURE_TAG
                        ),
                        text = stringResource(
                            id = R.string.stream_config_selector_multi_stream
                        ),
                        selected = cameraEffectUiState.currentCameraEffect == NONE_EFFECT_ID,
                        enabled = true,
                        onClick = { setCameraEffect(NONE_EFFECT_ID) }
                    )
                    if (cameraEffectUiState.supportedEffects.contains(SingleStreamEffectKey.id)) {
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(
                                BTN_DIALOG_STREAM_CONFIG_OPTION_SINGLE_STREAM_TAG
                            ),
                            text = stringResource(
                                id = R.string.stream_config_selector_single_stream
                            ),
                            selected = cameraEffectUiState.currentCameraEffect ==
                                SingleStreamEffectKey.id,
                            enabled = true,
                            onClick = { setCameraEffect(SingleStreamEffectKey.id) }
                        )
                    }
                }
            }
        }
    )
}

@Composable
fun LowLightBoostPrioritySetting(
    lowLightBoostPriorityUiState: LowLightBoostPriorityUiState,
    setLowLightBoostPriority: (LowLightBoostPriority) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_LOW_LIGHT_BOOST_PRIORITY_TAG),
        title = stringResource(R.string.low_light_boost_priority_title),
        leadingIcon = null,
        enabled = true,
        description =
        if (lowLightBoostPriorityUiState is LowLightBoostPriorityUiState.Enabled) {
            when (lowLightBoostPriorityUiState.currentLowLightBoostPriority) {
                LowLightBoostPriority.PRIORITIZE_AE_MODE -> stringResource(
                    id = R.string.low_light_boost_priority_description_ae_mode
                )

                LowLightBoostPriority.PRIORITIZE_GOOGLE_PLAY_SERVICES -> stringResource(
                    id = R.string.low_light_boost_priority_description_camera_effect
                )
            }
        } else {
            TODO("low light boost priority currently has no disabled criteria")
        },
        popupContents = {
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = Modifier.testTag(
                        BTN_DIALOG_LOW_LIGHT_BOOST_PRIORITY_OPTION_AE_MODE_TAG
                    ),
                    text = stringResource(id = R.string.low_light_boost_priority_selector_ae_mode),
                    selected = lowLightBoostPriorityUiState.currentLowLightBoostPriority ==
                        LowLightBoostPriority.PRIORITIZE_AE_MODE,
                    enabled = true,
                    onClick = { setLowLightBoostPriority(LowLightBoostPriority.PRIORITIZE_AE_MODE) }
                )
                SingleChoiceSelector(
                    modifier = Modifier.testTag(
                        BTN_DIALOG_LOW_LIGHT_BOOST_PRIORITY_OPTION_GOOGLE_PLAY_SERVICES_TAG
                    ),
                    text = stringResource(
                        id = R.string.low_light_boost_priority_selector_camera_effect
                    ),
                    selected = lowLightBoostPriorityUiState.currentLowLightBoostPriority ==
                        LowLightBoostPriority.PRIORITIZE_GOOGLE_PLAY_SERVICES,
                    enabled = true,
                    onClick = {
                        setLowLightBoostPriority(
                            LowLightBoostPriority.PRIORITIZE_GOOGLE_PLAY_SERVICES
                        )
                    }
                )
            }
        }
    )
}

private fun getMaxVideoDurationTestTag(videoDuration: Long): String = when (videoDuration) {
    UNLIMITED_VIDEO_DURATION -> BTN_DIALOG_VIDEO_DURATION_OPTION_UNLIMITED_TAG
    FIVE_SECONDS_DURATION -> BTN_DIALOG_VIDEO_DURATION_OPTION_1S_TAG
    TEN_SECONDS_DURATION -> BTN_DIALOG_VIDEO_DURATION_OPTION_10S_TAG
    THIRTY_SECONDS_DURATION -> BTN_DIALOG_VIDEO_DURATION_OPTION_30S_TAG
    SIXTY_SECONDS_DURATION -> BTN_DIALOG_VIDEO_DURATION_OPTION_60S_TAG
    else -> BTN_DIALOG_VIDEO_DURATION_OPTION_UNLIMITED_TAG
}

@Composable
fun MaxVideoDurationSetting(
    maxVideoDurationUiState: MaxVideoDurationUiState.Enabled,
    setMaxDuration: (Long) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_VIDEO_DURATION_TAG),
        enabled = true,
        title = stringResource(R.string.duration_title),
        leadingIcon = null,
        description = when (val maxDuration = maxVideoDurationUiState.currentMaxDurationMillis) {
            UNLIMITED_VIDEO_DURATION -> stringResource(R.string.duration_description_none)
            else -> pluralStringResource(
                R.plurals.duration_description_seconds,
                (maxDuration / 1000).toInt(),
                (maxDuration / 1000).toInt()
            )
        },
        popupContents = {
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = modifier.testTag(
                        getMaxVideoDurationTestTag(
                            UNLIMITED_VIDEO_DURATION
                        )
                    ),
                    enabled = true,
                    text = stringResource(R.string.duration_description_none),
                    selected = maxVideoDurationUiState.currentMaxDurationMillis
                        == UNLIMITED_VIDEO_DURATION,
                    onClick = { setMaxDuration(UNLIMITED_VIDEO_DURATION) }
                )
                listOf(
                    FIVE_SECONDS_DURATION,
                    TEN_SECONDS_DURATION,
                    THIRTY_SECONDS_DURATION,
                    SIXTY_SECONDS_DURATION
                ).forEach { maxDuration ->
                    SingleChoiceSelector(
                        modifier = Modifier.testTag(getMaxVideoDurationTestTag(maxDuration)),
                        enabled = true,
                        text = pluralStringResource(
                            R.plurals.duration_description_seconds,
                            (maxDuration / 1000).toInt(),
                            (maxDuration / 1000).toInt()
                        ),
                        selected = maxVideoDurationUiState.currentMaxDurationMillis == maxDuration,
                        onClick = { setMaxDuration(maxDuration) }
                    )
                }
            }
        }
    )
}

private fun getTargetFpsTestTag(fpsOption: Int): String = when (fpsOption) {
    TARGET_FPS_15 -> BTN_DIALOG_FPS_OPTION_15_TAG
    TARGET_FPS_30 -> BTN_DIALOG_FPS_OPTION_30_TAG
    TARGET_FPS_60 -> BTN_DIALOG_FPS_OPTION_60_TAG
    TARGET_FPS_AUTO -> BTN_DIALOG_FPS_OPTION_AUTO_TAG
    else -> TODO("Unhandled FPS option for test tag: $fpsOption")
}

@Composable
fun TargetFpsSetting(
    fpsUiState: FpsUiState,
    setTargetFps: (Int) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_FPS_TAG),
        title = stringResource(id = R.string.fps_title),
        enabled = fpsUiState is FpsUiState.Enabled,
        leadingIcon = null,
        description = if (fpsUiState is FpsUiState.Enabled) {
            when (fpsUiState.currentSelection) {
                TARGET_FPS_15 -> stringResource(id = R.string.fps_description, TARGET_FPS_15)
                TARGET_FPS_30 -> stringResource(id = R.string.fps_description, TARGET_FPS_30)
                TARGET_FPS_60 -> stringResource(id = R.string.fps_description, TARGET_FPS_60)
                TARGET_FPS_AUTO -> stringResource(id = R.string.fps_description_auto)
                else -> TODO("Unhandled Target FPS")
            }
        } else {
            disabledRationaleString((fpsUiState as FpsUiState.Disabled).disabledRationale)
        },
        popupContents = {
            if (fpsUiState is FpsUiState.Enabled) {
                Column(Modifier.selectableGroup()) {
                    Text(
                        modifier = Modifier.testTag(getTargetFpsTestTag(TARGET_FPS_AUTO)),
                        text = stringResource(id = R.string.fps_stabilization_disclaimer),
                        fontStyle = FontStyle.Italic,
                        color = MaterialTheme.colorScheme.onPrimaryContainer
                    )

                    SingleChoiceSelector(
                        text = stringResource(id = R.string.fps_selector_auto),
                        selected = fpsUiState.currentSelection == TARGET_FPS_AUTO,
                        onClick = { setTargetFps(TARGET_FPS_AUTO) },
                        enabled = fpsUiState.fpsAutoState is SingleSelectableState.Selectable
                    )
                    listOf(TARGET_FPS_15, TARGET_FPS_30, TARGET_FPS_60).forEach { fpsOption ->
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(getTargetFpsTestTag(fpsOption)),
                            text = "%d".format(fpsOption),
                            selected = fpsUiState.currentSelection == fpsOption,
                            onClick = { setTargetFps(fpsOption) },
                            enabled = when (fpsOption) {
                                TARGET_FPS_15 ->
                                    fpsUiState.fpsFifteenState is
                                        SingleSelectableState.Selectable

                                TARGET_FPS_30 ->
                                    fpsUiState.fpsThirtyState is
                                        SingleSelectableState.Selectable

                                TARGET_FPS_60 ->
                                    fpsUiState.fpsSixtyState is
                                        SingleSelectableState.Selectable

                                else -> false
                            }
                        )
                    }
                }
            }
        }
    )
}

/**
 * Returns the description text depending on the preview/video stabilization configuration.
 * On - preview is on and video is NOT off.
 * High Quality - preview is unspecified and video is ON.
 * Off - Every other configuration.
 */
private fun getStabilizationStringRes(stabilizationMode: StabilizationMode): Int =
    when (stabilizationMode) {
        StabilizationMode.OFF -> R.string.stabilization_description_off
        StabilizationMode.AUTO -> R.string.stabilization_description_auto
        StabilizationMode.ON -> R.string.stabilization_description_on
        StabilizationMode.HIGH_QUALITY -> R.string.stabilization_description_high_quality
        StabilizationMode.OPTICAL -> R.string.stabilization_description_optical
    }

private fun getVideoQualityStringRes(videoQuality: VideoQuality): Int = when (videoQuality) {
    VideoQuality.UNSPECIFIED -> R.string.video_quality_value_auto
    VideoQuality.SD -> R.string.video_quality_value_sd
    VideoQuality.HD -> R.string.video_quality_value_hd
    VideoQuality.FHD -> R.string.video_quality_value_fhd
    VideoQuality.UHD -> R.string.video_quality_value_uhd
}

private fun getVideoQualitySecondaryStringRes(videoQuality: VideoQuality): Int =
    when (videoQuality) {
        VideoQuality.UNSPECIFIED -> R.string.video_quality_value_auto_info
        VideoQuality.SD -> R.string.video_quality_value_sd_info
        VideoQuality.HD -> R.string.video_quality_value_hd_info
        VideoQuality.FHD -> R.string.video_quality_value_fhd_info
        VideoQuality.UHD -> R.string.video_quality_value_uhd_info
    }

private fun getVideoQualityOptionTestTag(quality: VideoQuality): String = when (quality) {
    VideoQuality.UNSPECIFIED -> BTN_DIALOG_VIDEO_QUALITY_OPTION_UNSPECIFIED_TAG
    VideoQuality.SD -> BTN_DIALOG_VIDEO_QUALITY_OPTION_SD_TAG
    VideoQuality.HD -> BTN_DIALOG_VIDEO_QUALITY_OPTION_HD_TAG
    VideoQuality.FHD -> BTN_DIALOG_VIDEO_QUALITY_OPTION_FHD_TAG
    VideoQuality.UHD -> BTN_DIALOG_VIDEO_QUALITY_OPTION_UHD_TAG
}

/**
 * A Setting to set preview and video stabilization.
 *
 * ON - Both preview and video are stabilized.
 * HIGH_QUALITY - Video will be stabilized, preview might be stabilized, depending on the device.
 * OFF - Preview and video stabilization is disabled.
 *
 * @param stabilizationUiState the state for this setting.
 */
@Composable
fun StabilizationSetting(
    stabilizationUiState: StabilizationUiState,
    setStabilizationMode: (StabilizationMode) -> Unit,
    modifier: Modifier = Modifier
) {
    // entire setting disabled when no available fps or target fps = 60
    // stabilization is unsupported >30 fps
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_VIDEO_STABILIZATION_TAG),
        title = stringResource(R.string.video_stabilization_title),
        leadingIcon = null,
        enabled = stabilizationUiState is StabilizationUiState.Enabled,
        description = when (stabilizationUiState) {
            is StabilizationUiState.Enabled ->
                stringResource(
                    id = getStabilizationStringRes(stabilizationUiState.currentStabilizationMode)
                )

            is StabilizationUiState.Disabled -> {
                // disabled setting description
                disabledRationaleString(stabilizationUiState.disabledRationale)
            }
        },

        popupContents = {
            Column(Modifier.selectableGroup()) {
                Text(
                    text = stringResource(id = R.string.lens_stabilization_disclaimer),
                    fontStyle = FontStyle.Italic,
                    color = MaterialTheme.colorScheme.onPrimaryContainer
                )

                // on (preview) selector
                // disabled if target fps != (30 or off)
                // TODO(b/328223562): device always resolves to 30fps when using preview stabilization
                when (stabilizationUiState) {
                    is StabilizationUiState.Enabled -> {
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(
                                BTN_DIALOG_VIDEO_STABILIZATION_OPTION_AUTO_TAG
                            ),
                            text = stringResource(id = R.string.stabilization_selector_auto),
                            secondaryText = stringResource(
                                id = R.string.stabilization_selector_auto_info
                            ),
                            enabled = stabilizationUiState.stabilizationAutoState is
                                SingleSelectableState.Selectable,
                            selected = stabilizationUiState.currentStabilizationMode
                                == StabilizationMode.AUTO,
                            onClick = {
                                setStabilizationMode(StabilizationMode.AUTO)
                            }
                        )

                        SingleChoiceSelector(
                            modifier = Modifier.testTag(
                                BTN_DIALOG_VIDEO_STABILIZATION_OPTION_ON_TAG
                            ),
                            text = stringResource(id = R.string.stabilization_selector_on),
                            secondaryText = stringResource(
                                id = R.string.stabilization_selector_on_info
                            ),
                            enabled = stabilizationUiState.stabilizationOnState is
                                SingleSelectableState.Selectable,
                            selected = stabilizationUiState.currentStabilizationMode
                                == StabilizationMode.ON,
                            onClick = {
                                setStabilizationMode(StabilizationMode.ON)
                            }
                        )

                        // high quality selector
                        // disabled if target fps = 60 (see VideoCapabilities.isStabilizationSupported)
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(
                                BTN_DIALOG_VIDEO_STABILIZATION_OPTION_HIGH_QUALITY_TAG
                            ),
                            text = stringResource(
                                id = R.string.stabilization_selector_high_quality
                            ),
                            secondaryText = stringResource(
                                id = R.string.stabilization_selector_high_quality_info
                            ),
                            enabled = stabilizationUiState.stabilizationHighQualityState
                                == SingleSelectableState.Selectable,

                            selected = stabilizationUiState.currentStabilizationMode
                                == StabilizationMode.HIGH_QUALITY,
                            onClick = {
                                setStabilizationMode(StabilizationMode.HIGH_QUALITY)
                            }
                        )

                        // optical selector
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(
                                BTN_DIALOG_VIDEO_STABILIZATION_OPTION_OPTICAL_TAG
                            ),
                            text = stringResource(
                                id = R.string.stabilization_selector_optical
                            ),
                            secondaryText = stringResource(
                                id = R.string.stabilization_selector_optical_info
                            ),
                            enabled = stabilizationUiState.stabilizationOpticalState
                                == SingleSelectableState.Selectable,

                            selected = stabilizationUiState.currentStabilizationMode
                                == StabilizationMode.OPTICAL,
                            onClick = {
                                setStabilizationMode(StabilizationMode.OPTICAL)
                            }
                        )

                        // off selector
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(
                                BTN_DIALOG_VIDEO_STABILIZATION_OPTION_OFF_TAG
                            ),
                            text = stringResource(id = R.string.stabilization_selector_off),
                            selected = stabilizationUiState.currentStabilizationMode
                                == StabilizationMode.OFF,
                            onClick = {
                                setStabilizationMode(StabilizationMode.OFF)
                            },
                            enabled = true
                        )
                    }

                    else -> {}
                }
            }
        }
    )
}

@Composable
fun VideoQualitySetting(
    videQualityUiState: VideoQualityUiState,
    setVideoQuality: (VideoQuality) -> Unit,
    modifier: Modifier = Modifier
) {
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_VIDEO_QUALITY_TAG),
        title = stringResource(R.string.video_quality_title),
        leadingIcon = null,
        enabled = videQualityUiState is VideoQualityUiState.Enabled,
        description = when (videQualityUiState) {
            is VideoQualityUiState.Enabled ->
                stringResource(getVideoQualityStringRes(videQualityUiState.currentVideoQuality))

            is VideoQualityUiState.Disabled -> {
                disabledRationaleString(
                    disabledRationale = videQualityUiState.disabledRationale
                )
            }
        },
        popupContents = {
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = Modifier.testTag(
                        getVideoQualityOptionTestTag(VideoQuality.UNSPECIFIED)
                    ),
                    text = stringResource(getVideoQualityStringRes(VideoQuality.UNSPECIFIED)),
                    secondaryText = stringResource(
                        getVideoQualitySecondaryStringRes(
                            VideoQuality.UNSPECIFIED
                        )
                    ),
                    selected = (videQualityUiState as VideoQualityUiState.Enabled)
                        .currentVideoQuality == VideoQuality.UNSPECIFIED,
                    enabled = videQualityUiState.videoQualityAutoState is
                        SingleSelectableState.Selectable,
                    onClick = { setVideoQuality(VideoQuality.UNSPECIFIED) }
                )
                listOf(VideoQuality.SD, VideoQuality.HD, VideoQuality.FHD, VideoQuality.UHD)
                    .forEach { videoQuality ->
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(getVideoQualityOptionTestTag(videoQuality)),
                            text = stringResource(getVideoQualityStringRes(videoQuality)),
                            secondaryText = stringResource(
                                getVideoQualitySecondaryStringRes(
                                    videoQuality
                                )
                            ),
                            selected = videQualityUiState.currentVideoQuality == videoQuality,
                            enabled = videQualityUiState.getSelectableState(videoQuality) is
                                SingleSelectableState.Selectable,
                            onClick = { setVideoQuality(videoQuality) }
                        )
                    }
            }
        }
    )
}

