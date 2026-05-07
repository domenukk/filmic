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
package co.dmnk.filmic.ui.controller.impl

import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.model.IntProgress
import co.dmnk.filmic.model.SaveLocation
import co.dmnk.filmic.model.SaveMode

object Utils {
    /**
     * Posts the given [MediaDescriptor] to the [MediaRepository] as the current media.
     *
     * @param mediaRepository The repository to update.
     * @param mediaDescriptor The media to set as current.
     */
    suspend fun postCurrentMediaToMediaRepository(
        mediaRepository: MediaRepository,
        mediaDescriptor: MediaDescriptor
    ) {
        mediaRepository.setCurrentMedia(mediaDescriptor)
    }

    /**
     * Determines the next [SaveLocation] and optional [IntProgress] for a capture.
     *
     * @param saveMode The current [SaveMode].
     * @param externalCaptureMode The current [ExternalCaptureMode].
     * @param externalCapturesCallback A callback to retrieve the save location and progress for
     * external captures.
     * @return A [Pair] containing the [SaveLocation] and optional [IntProgress].
     */
    fun nextSaveLocation(
        saveMode: SaveMode,
        externalCaptureMode: ExternalCaptureMode,
        externalCapturesCallback: () -> Pair<SaveLocation, IntProgress?>
    ): Pair<SaveLocation, IntProgress?> {
        return when (externalCaptureMode) {
            ExternalCaptureMode.ImageCapture,
            ExternalCaptureMode.MultipleImageCapture,
            ExternalCaptureMode.VideoCapture,
            ExternalCaptureMode.EditMedia -> {
                externalCapturesCallback()
            }

            ExternalCaptureMode.Standard -> {
                val defaultSaveLocation =
                    if (saveMode is SaveMode.CacheAndReview) {
                        SaveLocation.Cache(saveMode.cacheDir)
                    } else {
                        SaveLocation.Default
                    }
                Pair(defaultSaveLocation, null)
            }
        }
    }
}
