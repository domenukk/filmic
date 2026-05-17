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
package co.dmnk.filmic.ui.controller

import android.content.ContentResolver
import co.dmnk.filmic.model.CaptureEvent
import kotlinx.coroutines.channels.ReceiveChannel

/**
 * Interface for controlling capture operations like taking photos and recording videos.
 */
interface CaptureController {
    /**
     * A channel of [CaptureEvent]s that can be observed by the UI.
     */
    val captureEvents: ReceiveChannel<CaptureEvent>

    /**
     * True if a capture operation is currently in progress.
     */
    val isCapturing: Boolean

    /**
     * Captures a single image.
     *
     * @param contentResolver The [ContentResolver] to use for saving the image.
     */
    fun captureImage(contentResolver: ContentResolver)

    /**
     * Captures an image from the Zero Shutter Lag (ZSL) rolling buffer.
     *
     * @param contentResolver The [ContentResolver] to use for saving the image.
     */
    fun captureZslImage(contentResolver: ContentResolver, timestampNs: Long)

    /**
     * Captures a high-resolution burst of images and merges them.
     *
     * @param count The number of frames to capture and merge.
     * @param contentResolver The [ContentResolver] to use for saving the image.
     */
    fun captureHiResBurst(count: Int, contentResolver: ContentResolver)

    /**
     * Starts video recording.
     */
    fun startVideoRecording()

    /**
     * Stops the current video recording.
     */
    fun stopVideoRecording()

    /**
     * Sets whether the recording is locked, allowing for hands-free recording.
     *
     * @param isLocked True if the recording should be locked, false otherwise.
     */
    fun setLockedRecording(isLocked: Boolean)

    /**
     * Pauses or resumes video recording.
     *
     * @param shouldBePaused True to pause the recording, false to resume.
     */
    fun setPaused(shouldBePaused: Boolean)

    /**
     * Enables or disables audio recording for video capture.
     *
     * @param shouldEnableAudio True to enable audio, false to disable.
     */
    fun setAudioEnabled(shouldEnableAudio: Boolean)
}
