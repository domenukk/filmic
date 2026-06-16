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

import androidx.datastore.core.CorruptionException
import androidx.datastore.core.Serializer
import co.dmnk.filmic.model.UNLIMITED_VIDEO_DURATION
import co.dmnk.filmic.model.proto.AspectRatio
import co.dmnk.filmic.model.proto.ConcurrentCameraMode as ConcurrentCameraModeProto
import co.dmnk.filmic.model.proto.DarkMode
import co.dmnk.filmic.model.proto.DynamicRange
import co.dmnk.filmic.model.proto.FlashMode
import co.dmnk.filmic.model.proto.ImageOutputFormat
import co.dmnk.filmic.model.proto.LensFacing
import co.dmnk.filmic.model.proto.StabilizationMode
import co.dmnk.filmic.model.proto.StreamConfig
import co.dmnk.filmic.model.proto.VideoQuality
import com.google.protobuf.InvalidProtocolBufferException
import java.io.InputStream
import java.io.OutputStream
object JcaSettingsSerializer : Serializer<JcaSettings> {

    override val defaultValue: JcaSettings = JcaSettings.newBuilder()
        .setDarkModeStatus(DarkMode.DARK_MODE_DARK)
        .setDefaultLensFacing(LensFacing.LENS_FACING_BACK)
        .setFlashModeStatus(FlashMode.FLASH_MODE_OFF)
        .setAspectRatioStatus(AspectRatio.ASPECT_RATIO_NINE_SIXTEEN)
        .setStreamConfigStatus(StreamConfig.STREAM_CONFIG_MULTI_STREAM)
        .setStabilizationMode(StabilizationMode.STABILIZATION_MODE_AUTO)
        .setDynamicRangeStatus(DynamicRange.DYNAMIC_RANGE_UNSPECIFIED)
        .setImageFormatStatus(ImageOutputFormat.IMAGE_OUTPUT_FORMAT_JPEG)
        .setMaxVideoDurationMillis(UNLIMITED_VIDEO_DURATION)
        .setVideoQuality(VideoQuality.VIDEO_QUALITY_UNSPECIFIED)
        .setAudioEnabledStatus(true)
        .setDynamicColorStatus(true)
        .setShowHistogram(false)
        .setShowLevel(false)
        .setZebraStripesEnabled(false)
        .setPeakingSensitivity(0f)
        .setPeakingColor(0)
        .setGridLinesEnabled(false)
        .setZslEnabled(false)
        .setHiResEnabled(false)
        .setBurstCount(1)
        .setConcurrentCameraModeStatus(ConcurrentCameraModeProto.CONCURRENT_CAMERA_MODE_OFF)
        .build()

    override suspend fun readFrom(input: InputStream): JcaSettings {
        try {
            return JcaSettings.parseFrom(input)
        } catch (exception: InvalidProtocolBufferException) {
            throw CorruptionException("Cannot read proto.", exception)
        }
    }

    override suspend fun writeTo(t: JcaSettings, output: OutputStream) = t.writeTo(output)
}
