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

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.intl.Locale
import androidx.compose.ui.text.toUpperCase
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import co.dmnk.filmic.settings.DisabledRationale
import co.dmnk.filmic.settings.DynamicColorUiState
import co.dmnk.filmic.settings.R
import co.dmnk.filmic.settings.SingleSelectableState
import co.dmnk.filmic.settings.ui.theme.SettingsPreviewTheme

/**
 * MAJOR SETTING UI COMPONENTS
 * these are ready to be popped into the ui
 */

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsPageHeader(
    title: String,
    navBack: () -> Unit,
    modifier: Modifier = Modifier,
    scrollBehavior: TopAppBarScrollBehavior? = null
) {
    TopAppBar(
        modifier = modifier,
        title = {
            Text(title)
        },
        navigationIcon = {
            IconButton(
                modifier = Modifier.testTag(BACK_BUTTON),
                onClick = { navBack() }
            ) {
                Icon(
                    painter = painterResource(id = R.drawable.ic_arrow_back),
                    contentDescription = stringResource(id = R.string.nav_back_accessibility)
                )
            }
        },
        scrollBehavior = scrollBehavior
    )
}

@Composable
fun SectionHeader(title: String, modifier: Modifier = Modifier) {
    Text(
        modifier = modifier
            .padding(start = 20.dp, top = 10.dp),
        text = title,
        color = MaterialTheme.colorScheme.primary,
        fontSize = 18.sp
    )
}

@Composable
fun DynamicColorSetting(
    dynamicColorUiState: DynamicColorUiState,
    setDynamicColor: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val description = stringResource(
        when (dynamicColorUiState) {
            is DynamicColorUiState.Enabled -> {
                if (dynamicColorUiState.isDynamicColorEnabled) {
                    R.string.dynamic_color_description_on
                } else {
                    R.string.dynamic_color_description_off
                }
            }
        }
    )
    SwitchSettingUI(
        modifier = modifier
            .testTag("BTN_SWITCH_SETTING_DYNAMIC_COLOR")
            .semantics {
                stateDescription = description
            },
        title = stringResource(id = R.string.dynamic_color_title),
        description = null,
        leadingIcon = null,
        onSwitchChanged = { on ->
            setDynamicColor(on)
        },
        settingValue = when (dynamicColorUiState) {
            is DynamicColorUiState.Enabled -> dynamicColorUiState.isDynamicColorEnabled
        },
        enabled = dynamicColorUiState is DynamicColorUiState.Enabled
    )
}

@Composable
fun VersionInfo(versionName: String, modifier: Modifier = Modifier, buildType: String = "") {
    val versionString = versionName +
        if (buildType.isNotEmpty()) {
            "/${buildType.toUpperCase(Locale.current)}"
        } else {
            ""
        }
    SettingUI(
        modifier = modifier,
        title = stringResource(id = R.string.version_info_title),
        leadingIcon = null,
        enabled = true,
        trailingContent = {
            Text(text = versionString, modifier = Modifier.testTag(TEXT_SETTING_APP_VERSION_TAG))
        }
    )
}

@Composable
fun SliderSettingUI(
    title: String,
    value: Float,
    onValueChange: (Float) -> Unit,
    range: ClosedFloatingPointRange<Float>,
    modifier: Modifier = Modifier,
    steps: Int = 0
) {
    Column {
        SettingUI(
            modifier = modifier,
            title = title,
            description = null,
            leadingIcon = null,
            enabled = true,
            trailingContent = null
        )
        Slider(
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 0.dp),
            value = value,
            onValueChange = onValueChange,
            valueRange = range,
            steps = steps
        )
    }
}

@Composable
fun ColorSelectorSettingUI(
    title: String,
    colors: List<Color>,
    currentColorIndex: Int,
    onColorSelected: (Int) -> Unit,
    modifier: Modifier = Modifier
) {
    ListItem(
        modifier = modifier,
        headlineContent = { Text(title) },
        trailingContent = {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                colors.forEachIndexed { index, color ->
                    val isSelected = currentColorIndex == index
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .border(
                                width = if (isSelected) 3.dp else 1.dp,
                                color = if (isSelected) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    Color.Gray
                                },
                                shape = CircleShape
                            )
                            .padding(4.dp)
                            .background(color, CircleShape)
                            .clickable { onColorSelected(index) }
                            .testTag("PEAKING_COLOR_$index"),
                        contentAlignment = Alignment.Center
                    ) {
                        if (isSelected) {
                            Text(
                                text = "✓",
                                color = if (color == Color.White) Color.Black else Color.White,
                                fontSize = 16.sp
                            )
                        }
                    }
                }
            }
        }
    )
}

/*
 * Setting UI sub-Components
 * small and whimsical :)
 * don't use these directly, use them to build the ready-to-use setting components
 */

/** a composable for creating a simple popup setting **/

@Composable
fun BasicPopupSetting(
    title: String,
    description: String?,
    leadingIcon: @Composable (() -> Unit)?,
    popupContents: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean,
    popupStatus: MutableState<Boolean> = remember { mutableStateOf(false) }
) {
    SettingUI(
        modifier = modifier.clickable(enabled = enabled) { popupStatus.value = true },
        title = title,
        enabled = enabled,
        description = description,
        leadingIcon = leadingIcon,
        trailingContent = null
    )
    if (popupStatus.value) {
        AlertDialog(
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            onDismissRequest = { popupStatus.value = false },
            confirmButton = {
                Text(
                    text = "Close",
                    modifier = Modifier
                        .testTag(CLOSE_BUTTON)
                        .clickable { popupStatus.value = false }
                )
            },
            title = { Text(text = title) },
            text = {
                // Apply a scroll state to ensure content is reachable
                val scrollState = rememberScrollState()
                Column(
                    modifier = Modifier
                        .testTag(CONTAINER_DIALOG_CONTENTS)
                        .verticalScroll(scrollState)
                ) {
                    MaterialTheme(
                        colorScheme = MaterialTheme.colorScheme.copy(surface = Color.Transparent),
                        content = popupContents
                    )
                }
            }
        )
    }
}

/**
 * A composable for creating a setting with a Switch.
 *
 * <p> the value should correspond to the setting's UI state value. the switch will only change
 * appearance if the UI state has been successfully updated
 */
@Composable
fun SwitchSettingUI(
    title: String,
    description: String?,
    leadingIcon: @Composable (() -> Unit)?,
    onSwitchChanged: (Boolean) -> Unit,
    settingValue: Boolean,
    enabled: Boolean,
    modifier: Modifier = Modifier
) {
    SettingUI(
        modifier = modifier
            .toggleable(
                enabled = enabled,
                role = Role.Switch,
                value = settingValue,
                onValueChange = { value -> onSwitchChanged(value) }
            ),
        enabled = enabled,
        title = title,
        description = description,
        leadingIcon = leadingIcon,
        trailingContent = {
            Switch(
                enabled = enabled,
                checked = settingValue,
                onCheckedChange = { value ->
                    onSwitchChanged(value)
                }
            )
        }
    )
}

/**
 * A composable used as a template used to construct other settings components
 */
@Composable
fun SettingUI(
    title: String,
    leadingIcon: @Composable (() -> Unit)?,
    modifier: Modifier = Modifier,
    enabled: Boolean,
    description: String? = null,
    trailingContent: @Composable (() -> Unit)?
) {
    ListItem(
        modifier = modifier,
        headlineContent = {
            if (enabled) {
                Text(title)
            } else {
                Text(text = title, color = LocalContentColor.current.copy(alpha = .7f))
            }
        },
        supportingContent = {
            if (description != null) {
                if (enabled) {
                    Text(description)
                } else {
                    Text(
                        text = description,
                        color = LocalContentColor.current.copy(alpha = .7f)
                    )
                }
            }
        },
        leadingContent = leadingIcon,
        trailingContent = trailingContent
    )
}

/**
 * A component for a single-choice selector for a multiple choice list
 */
@Composable
fun SingleChoiceSelector(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    secondaryText: String? = null,
    enabled: Boolean = true,
    selectableState: SingleSelectableState = SingleSelectableState.Selectable
) {
    val isEnabled = enabled && (selectableState is SingleSelectableState.Selectable)
    val description = if (selectableState is SingleSelectableState.Disabled) {
        disabledRationaleString(selectableState.disabledRationale)
    } else {
        secondaryText
    }
    Row(
        modifier
            .fillMaxWidth()
            .selectable(
                selected = selected,
                role = Role.RadioButton,
                onClick = onClick,
                enabled = isEnabled
            ),
        verticalAlignment = Alignment.CenterVertically
    ) {
        SettingUI(
            title = text,
            description = description,
            enabled = isEnabled,
            leadingIcon = {
                RadioButton(
                    selected = selected,
                    onClick = onClick,
                    enabled = isEnabled
                )
            },
            trailingContent = null
        )
    }
}

@Composable
@ReadOnlyComposable
fun disabledRationaleString(disabledRationale: DisabledRationale): String =
    when (disabledRationale) {
        is DisabledRationale.DeviceUnsupportedRationale -> stringResource(

            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.FpsUnsupportedRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId),
            disabledRationale.currentFps
        )

        is DisabledRationale.LensUnsupportedRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.StabilizationUnsupportedRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.VideoQualityUnsupportedRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.PermissionRecordAudioNotGrantedRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.ConcurrentCameraDisabledRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.ConcurrentCameraActiveRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )

        is DisabledRationale.UltraHdrUnsupportedRationale -> stringResource(
            disabledRationale.reasonTextResId,
            stringResource(disabledRationale.affectedSettingNameResId)
        )
    }

@Preview(name = "Light Mode")
@Preview(name = "Dark Mode", uiMode = Configuration.UI_MODE_NIGHT_YES)
@Composable
private fun Preview_VersionInfo() {
    SettingsPreviewTheme {
        VersionInfo(versionName = "0.1.0", buildType = "debug")
    }
}

@Preview(name = "Light Mode")
@Preview(name = "Dark Mode", uiMode = Configuration.UI_MODE_NIGHT_YES)
@Composable
private fun Preview_Popup() {
    SettingsPreviewTheme {
        BasicPopupSetting(
            title = "Test Popup",
            description = "Test Description",
            leadingIcon = null,
            popupContents = {
                Column(Modifier.selectableGroup()) {
                    Text(
                        text = "Test sub-text",
                        fontStyle = FontStyle.Italic,
                        color = MaterialTheme.colorScheme.onPrimaryContainer
                    )
                    SingleChoiceSelector(
                        text = "Option 1",
                        selected = true,
                        enabled = true,
                        onClick = { }
                    )
                    SingleChoiceSelector(
                        text = "Option 2",
                        selected = false,
                        enabled = true,
                        onClick = { }
                    )
                }
            },
            enabled = true,
            popupStatus = remember { mutableStateOf(true) }
        )
    }
}
