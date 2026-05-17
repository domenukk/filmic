/*
 * Copyright (C) 2025 The Android Open Source Project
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
package co.dmnk.filmic.ui.uistateadapter.capture

import co.dmnk.filmic.core.camera.CameraState
import co.dmnk.filmic.core.camera.VideoRecordingState
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.settings.model.forCurrentLens
import co.dmnk.filmic.ui.components.capture.DisabledReason
import co.dmnk.filmic.ui.uistate.SingleSelectableUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeToggleUiState
import co.dmnk.filmic.ui.uistate.capture.CaptureModeUiState

private val ORDERED_UI_SUPPORTED_CAPTURE_MODES = listOf(
    CaptureMode.STANDARD,
    CaptureMode.IMAGE_ONLY,
    CaptureMode.VIDEO_ONLY
)

/**
 * Creates a [CaptureModeToggleUiState] based on the current camera and system state.
 *
 * This adapter determines whether the simplified capture mode toggle (between IMAGE_ONLY and
 * VIDEO_ONLY) should be available and what its state should be. The toggle is generally
 * unavailable if video is recording or if the current capture mode is STANDARD.
 *
 * @param systemConstraints The constraints of the entire camera system.
 * @param cameraAppSettings The current settings of the camera.
 * @param cameraState The real-time state of the camera hardware.
 * @param externalCaptureMode The mode influencing UI based on how the camera was launched.
 * @return A [CaptureModeToggleUiState] which is either [CaptureModeToggleUiState.Available]
 * containing the states for the image and video-only modes, or
 * [CaptureModeToggleUiState.Unavailable] if the toggle should not be shown.
 */
fun CaptureModeToggleUiState.Companion.from(
    systemConstraints: CameraSystemConstraints,
    cameraAppSettings: CameraAppSettings,
    cameraState: CameraState,
    externalCaptureMode: ExternalCaptureMode
): CaptureModeToggleUiState =
    if (cameraState.videoRecordingState !is VideoRecordingState.Inactive ||
        cameraAppSettings.captureMode == CaptureMode.STANDARD
    ) {
        CaptureModeToggleUiState.Unavailable
    } else {
        val availableCaptureModes = getAvailableCaptureModes(
            systemConstraints,
            cameraAppSettings,
            externalCaptureMode
        )
        // Find the IMAGE_ONLY and VIDEO_ONLY states
        val imageOnlyState = availableCaptureModes.first { item ->
            when (item) {
                is SingleSelectableUiState.SelectableUi -> item.value == CaptureMode.IMAGE_ONLY
                is SingleSelectableUiState.Disabled -> item.value == CaptureMode.IMAGE_ONLY
            }
        }
        val videoOnlyState = availableCaptureModes.first { item ->
            when (item) {
                is SingleSelectableUiState.SelectableUi -> item.value == CaptureMode.VIDEO_ONLY
                is SingleSelectableUiState.Disabled -> item.value == CaptureMode.VIDEO_ONLY
            }
        }
        CaptureModeToggleUiState.Available(
            selectedCaptureMode = cameraAppSettings.captureMode,
            imageOnlyUiState = imageOnlyState,
            videoOnlyUiState = videoOnlyState
        )
    }

/**
 * Creates a [CaptureModeUiState] for the full capture mode selection UI (e.g., in quick settings).
 *
 * This adapter is responsible for determining the list of all available and selectable capture
 * modes ([CaptureMode.STANDARD], [CaptureMode.IMAGE_ONLY], [CaptureMode.VIDEO_ONLY]) based on the
 * current system and camera constraints.
 *
 * @param systemConstraints The constraints of the entire camera system.
 * @param cameraAppSettings The current settings of the camera.
 * @param externalCaptureMode The mode influencing UI based on how the camera was launched.
 * @return A [CaptureModeUiState.Available] object containing the currently selected capture mode
 * and a list of all available modes, each represented as a [SingleSelectableUiState].
 */
fun CaptureModeUiState.Companion.from(
    systemConstraints: CameraSystemConstraints,
    cameraAppSettings: CameraAppSettings,
    externalCaptureMode: ExternalCaptureMode
): CaptureModeUiState {
    val availableCaptureModes = getAvailableCaptureModes(
        systemConstraints,
        cameraAppSettings,
        externalCaptureMode
    )
    return CaptureModeUiState.Available(
        selectedCaptureMode = cameraAppSettings.captureMode,
        availableCaptureModes = availableCaptureModes
    )
}

private fun getSupportedCaptureModes(
    cameraAppSettings: CameraAppSettings,
    isHdrOn: Boolean,
    currentHdrDynamicRangeSupported: Boolean,
    currentHdrImageFormatSupported: Boolean,
    externalCaptureMode: ExternalCaptureMode
): List<CaptureMode> = if (
    externalCaptureMode != ExternalCaptureMode.ImageCapture &&
    externalCaptureMode != ExternalCaptureMode.VideoCapture &&
    currentHdrDynamicRangeSupported &&
    currentHdrImageFormatSupported &&
    cameraAppSettings.concurrentCameraMode == ConcurrentCameraMode.OFF
) {
    // do not allow both use cases to be bound if hdr is on
    if (isHdrOn) {
        listOf(CaptureMode.IMAGE_ONLY, CaptureMode.VIDEO_ONLY)
    } else {
        listOf(CaptureMode.STANDARD, CaptureMode.IMAGE_ONLY, CaptureMode.VIDEO_ONLY)
    }
} else if (
    cameraAppSettings.concurrentCameraMode == ConcurrentCameraMode.OFF &&
    externalCaptureMode == ExternalCaptureMode.ImageCapture ||
    cameraAppSettings.imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR
) {
    listOf(CaptureMode.IMAGE_ONLY)
} else {
    listOf(CaptureMode.VIDEO_ONLY)
}

private fun getAvailableCaptureModes(
    systemConstraints: CameraSystemConstraints,
    cameraAppSettings: CameraAppSettings,
    externalCaptureMode: ExternalCaptureMode
): List<SingleSelectableUiState<CaptureMode>> {
    val cameraConstraints: CameraConstraints? = systemConstraints.forCurrentLens(
        cameraAppSettings
    )
    val isHdrOn = cameraAppSettings.dynamicRange == DynamicRange.HLG10 ||
        cameraAppSettings.imageFormat == ImageOutputFormat.JPEG_ULTRA_HDR
    val currentHdrDynamicRangeSupported =
        if (isHdrOn) {
            cameraConstraints?.supportedDynamicRanges?.contains(DynamicRange.HLG10) == true
        } else {
            true
        }

    val currentHdrImageFormatSupported =
        if (isHdrOn) {
            cameraConstraints?.supportedImageFormatsMap?.get(
                cameraAppSettings.streamConfig
            )?.contains(ImageOutputFormat.JPEG_ULTRA_HDR) == true
        } else {
            true
        }
    val supportedCaptureModes = getSupportedCaptureModes(
        cameraAppSettings,
        isHdrOn,
        currentHdrDynamicRangeSupported,
        currentHdrImageFormatSupported,
        externalCaptureMode
    )
    // if all capture modes are supported, return capturemodeuistate
    if (supportedCaptureModes.containsAll(ORDERED_UI_SUPPORTED_CAPTURE_MODES)) {
        return ORDERED_UI_SUPPORTED_CAPTURE_MODES.filter {
            it in supportedCaptureModes
        }.map { supportedCaptureMode ->
            SingleSelectableUiState.SelectableUi(supportedCaptureMode)
        }
    }
    // if all capture modes are not supported, give disabledReason
    // if image or video is not supported, default will also be disabled
    else {
        if (!supportedCaptureModes.contains(CaptureMode.VIDEO_ONLY)) {
            val disabledReason =
                getCaptureModeDisabledReason(
                    disabledCaptureMode = CaptureMode.VIDEO_ONLY,
                    hdrDynamicRangeSupported = currentHdrDynamicRangeSupported,
                    hdrImageFormatSupported = currentHdrImageFormatSupported,
                    systemConstraints = systemConstraints,
                    cameraAppSettings.cameraLensFacing,
                    cameraAppSettings.streamConfig,
                    cameraAppSettings.concurrentCameraMode,
                    externalCaptureMode = externalCaptureMode
                )
            return listOf(
                SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY),
                SingleSelectableUiState.Disabled(
                    CaptureMode.VIDEO_ONLY,
                    disabledReason = disabledReason
                ),
                SingleSelectableUiState.Disabled(
                    CaptureMode.STANDARD,
                    disabledReason = disabledReason
                )
            )
        } else if (!supportedCaptureModes.contains(CaptureMode.IMAGE_ONLY)) {
            val disabledReason =
                getCaptureModeDisabledReason(
                    disabledCaptureMode = CaptureMode.IMAGE_ONLY,
                    currentHdrDynamicRangeSupported,
                    currentHdrImageFormatSupported,
                    systemConstraints,
                    cameraAppSettings.cameraLensFacing,
                    cameraAppSettings.streamConfig,
                    cameraAppSettings.concurrentCameraMode,
                    externalCaptureMode = externalCaptureMode
                )
            return listOf(
                SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY),
                SingleSelectableUiState.Disabled(
                    CaptureMode.IMAGE_ONLY,
                    disabledReason = disabledReason
                ),
                SingleSelectableUiState.Disabled(
                    CaptureMode.STANDARD,
                    disabledReason = disabledReason
                )
            )
        } else {
            return listOf(
                SingleSelectableUiState.SelectableUi(CaptureMode.VIDEO_ONLY),
                SingleSelectableUiState.SelectableUi(CaptureMode.IMAGE_ONLY),
                SingleSelectableUiState.Disabled(
                    CaptureMode.STANDARD,
                    disabledReason = DisabledReason.HDR_SIMULTANEOUS_IMAGE_VIDEO_UNSUPPORTED
                )
            )
        }
    }
}

private fun getCaptureModeDisabledReason(
    disabledCaptureMode: CaptureMode,
    hdrDynamicRangeSupported: Boolean,
    hdrImageFormatSupported: Boolean,
    systemConstraints: CameraSystemConstraints,
    currentLensFacing: LensFacing,
    currentStreamConfig: StreamConfig,
    concurrentCameraMode: ConcurrentCameraMode,
    externalCaptureMode: ExternalCaptureMode
): DisabledReason {
    return when (disabledCaptureMode) {
        CaptureMode.IMAGE_ONLY -> {
            if (externalCaptureMode == ExternalCaptureMode.VideoCapture) {
                DisabledReason.IMAGE_CAPTURE_EXTERNAL_UNSUPPORTED
            } else if (concurrentCameraMode == ConcurrentCameraMode.DUAL) {
                DisabledReason.IMAGE_CAPTURE_UNSUPPORTED_CONCURRENT_CAMERA
            } else if (!hdrImageFormatSupported) {
                // First check if Ultra HDR image is supported on other capture modes
                if (systemConstraints
                        .perLensConstraints[currentLensFacing]
                        ?.supportedImageFormatsMap
                        ?.anySupportsUltraHdr { it != currentStreamConfig } == true
                ) {
                    when (currentStreamConfig) {
                        StreamConfig.MULTI_STREAM ->
                            DisabledReason.HDR_IMAGE_UNSUPPORTED_ON_MULTI_STREAM

                        StreamConfig.SINGLE_STREAM ->
                            DisabledReason.HDR_IMAGE_UNSUPPORTED_ON_SINGLE_STREAM
                    }
                } else if (systemConstraints.anySupportsUltraHdr { it != currentLensFacing }) {
                    // Check if any other lens supports HDR image
                    DisabledReason.HDR_IMAGE_UNSUPPORTED_ON_LENS
                } else {
                    // No lenses support HDR image on device
                    DisabledReason.HDR_IMAGE_UNSUPPORTED_ON_DEVICE
                }
            } else {
                throw RuntimeException("Unknown DisabledReason for capture mode.")
            }
        }

        CaptureMode.VIDEO_ONLY -> {
            if (externalCaptureMode == ExternalCaptureMode.ImageCapture ||
                externalCaptureMode == ExternalCaptureMode.MultipleImageCapture
            ) {
                DisabledReason.VIDEO_CAPTURE_EXTERNAL_UNSUPPORTED
            } else if (!hdrDynamicRangeSupported) {
                if (systemConstraints.anySupportsHdrDynamicRange { it != currentLensFacing }) {
                    DisabledReason.HDR_VIDEO_UNSUPPORTED_ON_LENS
                } else {
                    DisabledReason.HDR_VIDEO_UNSUPPORTED_ON_DEVICE
                }
            } else {
                throw RuntimeException("Unknown DisabledReason for video mode.")
            }
        }

        CaptureMode.STANDARD -> {
            DisabledReason.HDR_SIMULTANEOUS_IMAGE_VIDEO_UNSUPPORTED
        }
    }
}

private fun CameraSystemConstraints.anySupportsHdrDynamicRange(
    lensFilter: (LensFacing) -> Boolean
): Boolean = perLensConstraints.asSequence().firstOrNull {
    lensFilter(it.key) && it.value.supportedDynamicRanges.size > 1
} != null

private fun Map<StreamConfig, Set<ImageOutputFormat>>.anySupportsUltraHdr(
    captureModeFilter: (StreamConfig) -> Boolean
): Boolean {
    return asSequence().firstOrNull {
        captureModeFilter(it.key) && it.value.contains(ImageOutputFormat.JPEG_ULTRA_HDR)
    } != null
}

private fun CameraSystemConstraints.anySupportsUltraHdr(
    captureModeFilter: (StreamConfig) -> Boolean = { true },
    lensFilter: (LensFacing) -> Boolean
): Boolean = perLensConstraints.asSequence().firstOrNull { lensConstraints ->
    lensFilter(lensConstraints.key) &&
        lensConstraints.value.supportedImageFormatsMap.anySupportsUltraHdr {
            captureModeFilter(it)
        }
} != null

fun CaptureModeToggleUiState.updateFrom(
    systemConstraints: CameraSystemConstraints,
    cameraAppSettings: CameraAppSettings,
    cameraState: CameraState,
    externalCaptureMode: ExternalCaptureMode
): CaptureModeToggleUiState {
    val newState = CaptureModeToggleUiState.from(systemConstraints, cameraAppSettings, cameraState, externalCaptureMode)
    return if (this == newState) this else newState
}

fun CaptureModeUiState.updateFrom(
    systemConstraints: CameraSystemConstraints,
    cameraAppSettings: CameraAppSettings,
    externalCaptureMode: ExternalCaptureMode
): CaptureModeUiState {
    val newState = CaptureModeUiState.from(systemConstraints, cameraAppSettings, externalCaptureMode)
    return if (this == newState) this else newState
}
