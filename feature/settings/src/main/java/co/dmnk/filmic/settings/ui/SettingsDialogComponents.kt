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
import co.dmnk.filmic.model.AspectRatio
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.LowLightBoostPriority
import co.dmnk.filmic.model.StabilizationMode
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.model.TARGET_FPS_15
import co.dmnk.filmic.model.TARGET_FPS_30
import co.dmnk.filmic.model.TARGET_FPS_60
import co.dmnk.filmic.model.TARGET_FPS_AUTO
import co.dmnk.filmic.model.UNLIMITED_VIDEO_DURATION
import co.dmnk.filmic.model.VideoQuality
import co.dmnk.filmic.settings.AspectRatioUiState
import co.dmnk.filmic.settings.FIVE_SECONDS_DURATION
import co.dmnk.filmic.settings.FlashUiState
import co.dmnk.filmic.settings.FpsUiState
import co.dmnk.filmic.settings.LowLightBoostPriorityUiState
import co.dmnk.filmic.settings.MaxVideoDurationUiState
import co.dmnk.filmic.settings.R
import co.dmnk.filmic.settings.SIXTY_SECONDS_DURATION
import co.dmnk.filmic.settings.SingleSelectableState
import co.dmnk.filmic.settings.StabilizationUiState
import co.dmnk.filmic.settings.StreamConfigUiState
import co.dmnk.filmic.settings.TEN_SECONDS_DURATION
import co.dmnk.filmic.settings.THIRTY_SECONDS_DURATION
import co.dmnk.filmic.settings.VideoQualityUiState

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
                        selectableState = flashUiState.autoSelectableState,
                        onClick = { setFlashMode(FlashMode.AUTO) }
                    )

                    SingleChoiceSelector(
                        modifier = Modifier.testTag(BTN_DIALOG_FLASH_OPTION_ON_TAG),
                        text = stringResource(id = R.string.flash_mode_selector_on),
                        selected = flashUiState.currentFlashMode == FlashMode.ON,
                        selectableState = flashUiState.onSelectableState,
                        onClick = { setFlashMode(FlashMode.ON) }
                    )

                    SingleChoiceSelector(
                        modifier = Modifier.testTag(BTN_DIALOG_FLASH_OPTION_LLB_TAG),
                        text = stringResource(id = R.string.flash_mode_selector_llb),
                        selected = flashUiState.currentFlashMode == FlashMode.LOW_LIGHT_BOOST,
                        selectableState = flashUiState.lowLightSelectableState,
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
            null
        },
        enabled = true,
        popupContents = {
            val enabledState = aspectRatioUiState as? AspectRatioUiState.Enabled
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = Modifier.testTag(BTN_DIALOG_ASPECT_RATIO_OPTION_9_16_TAG),
                    text = stringResource(id = R.string.aspect_ratio_selector_9_16),
                    selected = enabledState?.currentAspectRatio == AspectRatio.NINE_SIXTEEN,
                    enabled = true,
                    onClick = { setAspectRatio(AspectRatio.NINE_SIXTEEN) }
                )
                SingleChoiceSelector(
                    modifier = Modifier.testTag(BTN_DIALOG_ASPECT_RATIO_OPTION_3_4_TAG),
                    text = stringResource(id = R.string.aspect_ratio_selector_3_4),
                    selected = enabledState?.currentAspectRatio == AspectRatio.THREE_FOUR,
                    enabled = true,
                    onClick = { setAspectRatio(AspectRatio.THREE_FOUR) }
                )
                SingleChoiceSelector(
                    modifier = Modifier.testTag(BTN_DIALOG_ASPECT_RATIO_OPTION_1_1_TAG),
                    text = stringResource(id = R.string.aspect_ratio_selector_1_1),
                    selected = enabledState?.currentAspectRatio == AspectRatio.ONE_ONE,
                    enabled = true,
                    onClick = { setAspectRatio(AspectRatio.ONE_ONE) }
                )
            }
        }
    )
}

@Composable
fun StreamConfigSetting(
    streamConfigUiState: StreamConfigUiState,
    setStreamConfig: (StreamConfig) -> Unit,
    modifier: Modifier = Modifier
) {
    val enabled = streamConfigUiState is StreamConfigUiState.Enabled
    BasicPopupSetting(
        modifier = modifier.testTag(BTN_OPEN_DIALOG_SETTING_STREAM_CONFIG_TAG),
        title = stringResource(R.string.stream_config_title),
        leadingIcon = null,
        enabled = enabled,
        description = when (streamConfigUiState) {
            is StreamConfigUiState.Enabled -> {
                when (streamConfigUiState.currentStreamConfig) {
                    StreamConfig.MULTI_STREAM -> stringResource(
                        id = R.string.stream_config_description_multi_stream
                    )

                    StreamConfig.SINGLE_STREAM -> stringResource(
                        id = R.string.stream_config_description_single_stream
                    )
                }
            }

            is StreamConfigUiState.Disabled -> {
                disabledRationaleString(disabledRationale = streamConfigUiState.disabledRationale)
            }
        },
        popupContents = {
            if (streamConfigUiState is StreamConfigUiState.Enabled) {
                Column(Modifier.selectableGroup()) {
                    SingleChoiceSelector(
                        modifier = Modifier.testTag(
                            BTN_DIALOG_STREAM_CONFIG_OPTION_MULTI_STREAM_CAPTURE_TAG
                        ),
                        text = stringResource(id = R.string.stream_config_selector_multi_stream),
                        selected = streamConfigUiState.currentStreamConfig ==
                            StreamConfig.MULTI_STREAM,
                        enabled = true,
                        onClick = { setStreamConfig(StreamConfig.MULTI_STREAM) }
                    )
                    SingleChoiceSelector(
                        modifier = Modifier.testTag(
                            BTN_DIALOG_STREAM_CONFIG_OPTION_SINGLE_STREAM_TAG
                        ),
                        text = stringResource(
                            id = R.string.stream_config_description_single_stream
                        ),
                        selected = streamConfigUiState.currentStreamConfig ==
                            StreamConfig.SINGLE_STREAM,
                        enabled = true,
                        onClick = { setStreamConfig(StreamConfig.SINGLE_STREAM) }
                    )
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
            disabledRationaleString(
                (lowLightBoostPriorityUiState as LowLightBoostPriorityUiState.Disabled)
                    .disabledRationale
            )
        },
        popupContents = {
            val enabledState =
                lowLightBoostPriorityUiState as? LowLightBoostPriorityUiState.Enabled
            Column(Modifier.selectableGroup()) {
                SingleChoiceSelector(
                    modifier = Modifier.testTag(
                        BTN_DIALOG_LOW_LIGHT_BOOST_PRIORITY_OPTION_AE_MODE_TAG
                    ),
                    text = stringResource(id = R.string.low_light_boost_priority_selector_ae_mode),
                    selected = enabledState?.currentLowLightBoostPriority ==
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
                    selected = enabledState?.currentLowLightBoostPriority ==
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

internal fun getMaxVideoDurationTestTag(videoDuration: Long): String = when (videoDuration) {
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
            else -> {
                val seconds = (maxDuration / 1000).toInt()
                pluralStringResource(R.plurals.duration_description_seconds, seconds, seconds)
            }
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
                    val seconds = (maxDuration / 1000).toInt()
                    SingleChoiceSelector(
                        modifier = Modifier.testTag(getMaxVideoDurationTestTag(maxDuration)),
                        enabled = true,
                        text = pluralStringResource(
                            R.plurals.duration_description_seconds,
                            seconds,
                            seconds
                        ),
                        selected = maxVideoDurationUiState.currentMaxDurationMillis == maxDuration,
                        onClick = { setMaxDuration(maxDuration) }
                    )
                }
            }
        }
    )
}

internal fun getTargetFpsTestTag(fpsOption: Int): String = when (fpsOption) {
    TARGET_FPS_15 -> BTN_DIALOG_FPS_OPTION_15_TAG
    TARGET_FPS_30 -> BTN_DIALOG_FPS_OPTION_30_TAG
    TARGET_FPS_60 -> BTN_DIALOG_FPS_OPTION_60_TAG
    TARGET_FPS_AUTO -> BTN_DIALOG_FPS_OPTION_AUTO_TAG
    else -> throw IllegalArgumentException("Unknown FPS option: $fpsOption")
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
                else ->
                    throw IllegalArgumentException(
                        "Unknown FPS selection: ${fpsUiState.currentSelection}"
                    )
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
                        selectableState = fpsUiState.fpsAutoState
                    )
                    listOf(TARGET_FPS_15, TARGET_FPS_30, TARGET_FPS_60).forEach { fpsOption ->
                        SingleChoiceSelector(
                            modifier = Modifier.testTag(getTargetFpsTestTag(fpsOption)),
                            text = "%d".format(fpsOption),
                            selected = fpsUiState.currentSelection == fpsOption,
                            onClick = { setTargetFps(fpsOption) },
                            selectableState = when (fpsOption) {
                                TARGET_FPS_15 -> fpsUiState.fpsFifteenState
                                TARGET_FPS_30 -> fpsUiState.fpsThirtyState
                                TARGET_FPS_60 -> fpsUiState.fpsSixtyState
                                else -> SingleSelectableState.Selectable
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
internal fun getStabilizationStringRes(stabilizationMode: StabilizationMode): Int =
    when (stabilizationMode) {
        StabilizationMode.OFF -> R.string.stabilization_description_off
        StabilizationMode.AUTO -> R.string.stabilization_description_auto
        StabilizationMode.ON -> R.string.stabilization_description_on
        StabilizationMode.HIGH_QUALITY -> R.string.stabilization_description_high_quality
        StabilizationMode.OPTICAL -> R.string.stabilization_description_optical
    }

internal fun getVideoQualityStringRes(videoQuality: VideoQuality): Int = when (videoQuality) {
    VideoQuality.UNSPECIFIED -> R.string.video_quality_value_auto
    VideoQuality.SD -> R.string.video_quality_value_sd
    VideoQuality.HD -> R.string.video_quality_value_hd
    VideoQuality.FHD -> R.string.video_quality_value_fhd
    VideoQuality.UHD -> R.string.video_quality_value_uhd
}

internal fun getVideoQualitySecondaryStringRes(videoQuality: VideoQuality): Int =
    when (videoQuality) {
        VideoQuality.UNSPECIFIED -> R.string.video_quality_value_auto_info
        VideoQuality.SD -> R.string.video_quality_value_sd_info
        VideoQuality.HD -> R.string.video_quality_value_hd_info
        VideoQuality.FHD -> R.string.video_quality_value_fhd_info
        VideoQuality.UHD -> R.string.video_quality_value_uhd_info
    }

internal fun getVideoQualityOptionTestTag(quality: VideoQuality): String = when (quality) {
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
                // NOTE(b/328223562): device always resolves to 30fps
                // when using preview stabilization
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
                            selectableState = stabilizationUiState.stabilizationAutoState,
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
                            selectableState = stabilizationUiState.stabilizationOnState,
                            selected = stabilizationUiState.currentStabilizationMode
                                == StabilizationMode.ON,
                            onClick = {
                                setStabilizationMode(StabilizationMode.ON)
                            }
                        )

                        // high quality selector
                        // disabled if target fps = 60
                        // (see VideoCapabilities.isStabilizationSupported)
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
                            selectableState = stabilizationUiState.stabilizationHighQualityState,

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
                            selectableState = stabilizationUiState.stabilizationOpticalState,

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
                    selectableState = videQualityUiState.videoQualityAutoState,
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
                            selectableState = videQualityUiState.getSelectableState(videoQuality),
                            onClick = { setVideoQuality(videoQuality) }
                        )
                    }
            }
        }
    )
}
