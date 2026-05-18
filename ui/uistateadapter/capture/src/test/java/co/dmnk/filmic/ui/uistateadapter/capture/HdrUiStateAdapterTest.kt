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
package co.dmnk.filmic.ui.uistateadapter.capture

import android.util.Range
import co.dmnk.filmic.model.CaptureMode
import co.dmnk.filmic.model.ConcurrentCameraMode
import co.dmnk.filmic.model.DynamicRange
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.FlashMode
import co.dmnk.filmic.model.ImageOutputFormat
import co.dmnk.filmic.model.LensFacing
import co.dmnk.filmic.model.StreamConfig
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.CameraConstraints
import co.dmnk.filmic.settings.model.CameraSystemConstraints
import co.dmnk.filmic.ui.uistate.capture.HdrUiState
import com.google.common.truth.Truth.assertThat
import org.junit.Test

class HdrUiStateAdapterTest {

    private val defaultAppSettings = CameraAppSettings(
        cameraLensFacing = LensFacing.BACK,
        captureMode = CaptureMode.STANDARD,
        streamConfig = StreamConfig.SINGLE_STREAM,
        imageFormat = ImageOutputFormat.JPEG,
        dynamicRange = DynamicRange.SDR,
        flashMode = FlashMode.OFF,
        concurrentCameraMode = ConcurrentCameraMode.OFF
    )

    private val hdrConstraints = CameraConstraints(
        supportedStabilizationModes = emptySet(),
        supportedFixedFrameRates = emptySet(),
        supportedDynamicRanges = setOf(DynamicRange.SDR, DynamicRange.HLG10),
        supportedVideoQualitiesMap = emptyMap(),
        supportedImageFormatsMap = mapOf(
            StreamConfig.SINGLE_STREAM to setOf(
                ImageOutputFormat.JPEG,
                ImageOutputFormat.JPEG_ULTRA_HDR
            )
        ),
        supportedIlluminants = emptySet(),
        supportedFlashModes = emptySet(),
        supportedZoomRange = Range(1.0f, 10.0f),
        unsupportedStabilizationFpsMap = emptyMap(),
        supportedTestPatterns = emptySet()
    )

    private val systemConstraints = CameraSystemConstraints(
        perLensConstraints = mapOf(LensFacing.BACK to hdrConstraints)
    )

    @Test
    fun from_standardModeWithHdrSupported_returnsAvailable() {
        val result = HdrUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        assertThat(result).isEqualTo(
            HdrUiState.Available(
                selectedImageFormat = ImageOutputFormat.JPEG,
                selectedDynamicRange = DynamicRange.SDR
            )
        )
    }

    @Test
    fun from_standardModeWithLowLightBoost_returnsUnavailable() {
        val result = HdrUiState.from(
            cameraAppSettings = defaultAppSettings.copy(flashMode = FlashMode.LOW_LIGHT_BOOST),
            systemConstraints = systemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        assertThat(result).isEqualTo(HdrUiState.Unavailable)
    }

    @Test
    fun from_videoCaptureWithHlg10Supported_returnsAvailable() {
        val result = HdrUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            externalCaptureMode = ExternalCaptureMode.VideoCapture
        )

        assertThat(result).isEqualTo(
            HdrUiState.Available(
                selectedImageFormat = ImageOutputFormat.JPEG,
                selectedDynamicRange = DynamicRange.SDR
            )
        )
    }

    @Test
    fun from_imageCaptureWithUltraHdrSupported_returnsAvailable() {
        val result = HdrUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            externalCaptureMode = ExternalCaptureMode.ImageCapture
        )

        assertThat(result).isEqualTo(
            HdrUiState.Available(
                selectedImageFormat = ImageOutputFormat.JPEG,
                selectedDynamicRange = DynamicRange.SDR
            )
        )
    }

    @Test
    fun updateFrom_sameState_returnsSameInstance() {
        val initialState = HdrUiState.from(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        val updatedState = initialState.updateFrom(
            cameraAppSettings = defaultAppSettings,
            systemConstraints = systemConstraints,
            externalCaptureMode = ExternalCaptureMode.Standard
        )

        assertThat(updatedState).isSameInstanceAs(initialState)
    }
}
