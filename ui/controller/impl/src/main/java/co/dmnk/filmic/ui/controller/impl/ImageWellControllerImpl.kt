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

import android.net.Uri
import android.util.Log
import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.ui.controller.ImageWellController
import co.dmnk.filmic.ui.controller.impl.Utils.postCurrentMediaToMediaRepository
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.job
import kotlinx.coroutines.launch

/**
 * Implementation of [ImageWellController] that handles image well actions.
 *
 * @param mediaRepository The [MediaRepository] for accessing media.
 * @param updateLastCapturedMediaCallback Callback to update the last captured media.
 * @param coroutineContext The [CoroutineContext] for launching coroutines.
 */
private const val TAG = "ImageWellController"

class ImageWellControllerImpl(
    private val mediaRepository: MediaRepository,
    private val updateLastCapturedMediaCallback: (MediaDescriptor?) -> Unit,
    coroutineContext: CoroutineContext
) : ImageWellController {
    private val job = Job(parent = coroutineContext[Job.Key])
    private val scope = CoroutineScope(coroutineContext + job)
    override fun imageWellToRepository(mediaDescriptor: MediaDescriptor) {
        scope.launch {
            postCurrentMediaToMediaRepository(
                mediaRepository,
                mediaDescriptor
            )
        }
    }
    override fun updateLastCapturedMedia(uri: Uri, isVideo: Boolean) {
        scope.launch {
            val mediaDescriptor = mediaRepository.getMediaDescriptor(uri, isVideo)
            updateLastCapturedMediaCallback(mediaDescriptor)
        }
    }

    override fun updateLastCapturedMedia() {
        refreshLastCapturedMedia()
    }

    override fun refreshLastCapturedMedia() {
        scope.launch {
            try {
                val descriptor = mediaRepository.getLastCapturedMedia()
                updateLastCapturedMediaCallback(descriptor)
            } catch (e: Exception) {
                Log.w(TAG, "Failed to refresh last media", e)
            }
        }
    }

    /**
     * Initiates the cancellation of this controller's scope and returns its Job.
     * To wait for cancellation to complete, call .join() on the returned Job.
     */
    fun cancelScope(): Job {
        scope.cancel()
        return scope.coroutineContext.job
    }
}
