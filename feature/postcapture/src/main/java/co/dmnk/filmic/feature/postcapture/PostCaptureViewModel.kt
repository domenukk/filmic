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
package co.dmnk.filmic.feature.postcapture

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.Player.COMMAND_CHANGE_MEDIA_ITEMS
import androidx.media3.common.Player.COMMAND_PLAY_PAUSE
import androidx.media3.common.Player.COMMAND_PREPARE
import androidx.media3.common.Player.COMMAND_SET_MEDIA_ITEM
import androidx.media3.exoplayer.ExoPlayer
import co.dmnk.filmic.core.camera.FilmicEngine
import co.dmnk.filmic.core.camera.VideoGrader
import co.dmnk.filmic.data.media.Media
import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.data.media.MediaRepository
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_IMAGE_EDIT_FAILURE
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_IMAGE_EDIT_SUCCESS
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_IMAGE_SAVE_FAILURE
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_IMAGE_SAVE_SUCCESS
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_IMAGE_DELETE_FAILURE
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_VIDEO_DELETE_FAILURE
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_VIDEO_EDIT_FAILURE
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_VIDEO_EDIT_SUCCESS
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_VIDEO_SAVE_FAILURE
import co.dmnk.filmic.feature.postcapture.ui.SNACKBAR_POST_CAPTURE_VIDEO_SAVE_SUCCESS
import co.dmnk.filmic.ui.controller.SnackBarController
import co.dmnk.filmic.ui.controller.impl.SnackBarControllerImpl
import co.dmnk.filmic.ui.uistate.SnackBarUiState
import co.dmnk.filmic.ui.uistate.SnackbarData
import co.dmnk.filmic.ui.uistate.postcapture.DeleteButtonUiState
import co.dmnk.filmic.ui.uistate.postcapture.MediaViewerUiState
import co.dmnk.filmic.ui.uistate.postcapture.PostCaptureUiState
import co.dmnk.filmic.ui.uistate.postcapture.ShareButtonUiState
import co.dmnk.filmic.ui.uistateadapter.postcapture.from
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import java.nio.ByteBuffer
import javax.inject.Inject
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val TAG = "PostCaptureViewModel"

@HiltViewModel
class PostCaptureViewModel @Inject constructor(
    private val mediaRepository: MediaRepository,

    @ApplicationContext private val context: Context
) : ViewModel() {

    private val videoGrader = VideoGrader(context)

    /** Expose video grading progress for UI progress indicators. */
    val videoGradeState: StateFlow<VideoGrader.GradeState> = videoGrader.state

    /**
     * Events that can be emitted from the [PostCaptureViewModel] to the UI.
     */
    sealed class PostCaptureEvent {
        /**
         * Event to request sharing a specific media item.
         *
         * @param media The [MediaDescriptor.Content] of the media to be shared.
         */
        data class ShareMedia(val media: MediaDescriptor.Content) : PostCaptureEvent()
    }

    private val _uiEvents = Channel<PostCaptureEvent>()
    val uiEvents: ReceiveChannel<PostCaptureEvent> = _uiEvents

    /**
     * This flow maps the latest [MediaRepository.currentMedia] and its loaded [Media]
     * counterpart to a [Pair]
     *
     * - [Pair.first] - [MediaDescriptor]
     * - [Pair.second] - [Media]
     */
    private val loadedMediaFlow: StateFlow<Pair<MediaDescriptor, Media>> =
        mediaRepository.currentMedia
            .map { mediaDescriptor -> mediaDescriptor to mediaRepository.load(mediaDescriptor) }
            .distinctUntilChanged().stateIn(
                scope = viewModelScope,
                started = SharingStarted.WhileSubscribed(),
                initialValue = (MediaDescriptor.None to Media.None)
            )
    private val _postCaptureUiState =
        MutableStateFlow<PostCaptureUiState>(PostCaptureUiState.Loading)

    val postCaptureUiState: StateFlow<PostCaptureUiState> = _postCaptureUiState

    private val _snackBarUiState: MutableStateFlow<SnackBarUiState.Enabled> =
        MutableStateFlow(SnackBarUiState.Enabled())
    val snackBarUiState: StateFlow<SnackBarUiState.Enabled> =
        _snackBarUiState.asStateFlow()
    val snackBarController: SnackBarController = SnackBarControllerImpl(
        snackBarUiState = _snackBarUiState,
        coroutineContext = viewModelScope.coroutineContext
    )
    private var player: ExoPlayer? = null

    private val playerState = MutableStateFlow<PlayerState>(PlayerState.Unavailable)
    private val playerListener = object : Player.Listener {
        /**
         * This callback is the single source of truth for
         * what the UI is allowed to do.
         */
        override fun onAvailableCommandsChanged(commands: Player.Commands) {
            super.onAvailableCommandsChanged(commands)
            updatePlayerState(commands)
        }
    }

    init {
        // coroutine to update viewmodel
        viewModelScope.launch {
            combine(
                loadedMediaFlow,
                playerState.map { it is PlayerState.Available }.distinctUntilChanged()
            ) { mediaPair, playerstate ->
                _postCaptureUiState.update { old ->
                    when (old) {
                        PostCaptureUiState.Loading -> PostCaptureUiState.Ready()
                        is PostCaptureUiState.Ready -> {
                            old
                        }
                    }.copy(
                        viewerUiState = MediaViewerUiState.from(
                            mediaPair.first,
                            mediaPair.second,
                            player,
                            playerstate
                        ),
                        shareButtonUiState = ShareButtonUiState.from(mediaPair.first),
                        deleteButtonUiState = DeleteButtonUiState.from(mediaPair.first)

                    )
                }
            }.collect { }
        }

        // release and remove player when no videos are loaded
        viewModelScope.launch {
            loadedMediaFlow.map { it.second is Media.Video }
                .distinctUntilChanged()
                .collectLatest { isVideoMedia ->
                    if (isVideoMedia) {
                        if (player == null) {
                            initPlayer()
                        }
                    } else if (player != null) {
                        releasePlayer()
                        player = null
                    }
                }
        }
    }

    // todo(kc): improve cache cleanup strategy
    override fun onCleared() {
        releasePlayer()
        val mediaDescriptor: MediaDescriptor = loadedMediaFlow.value.first

        if (mediaDescriptor is MediaDescriptor.Content && mediaDescriptor.isCached) {
            viewModelScope.launch(NonCancellable) {
                if (!mediaRepository.deleteMedia(mediaDescriptor)) {
                    Log.e(TAG, "Failed to delete media from cache: ${mediaDescriptor.uri}")
                }
            }
        }
        super.onCleared()
    }

    private fun updatePlayerState(commands: Player.Commands?) {
        viewModelScope.launch {
            playerState.update {
                if (commands == null) {
                    PlayerState.Unavailable
                } else {
                    PlayerState.Available(
                        canPrepare = commands.contains(COMMAND_PREPARE),
                        canPlayPause = commands.contains(COMMAND_PLAY_PAUSE),
                        canSetMediaItem = commands.contains(COMMAND_SET_MEDIA_ITEM),
                        canChangeMediaItem = commands.contains(COMMAND_CHANGE_MEDIA_ITEMS)
                    )
                }
            }
        }
    }

    // exoplayer controls

    /**
     * Initializes a new [ExoPlayer] instance with a [Player.Listener] attached.
     * Releases any pre-existing player.
     */
    private fun initPlayer() {
        releasePlayer()
        val exoplayer = ExoPlayer.Builder(context).build()
        updatePlayerState(exoplayer.availableCommands)
        exoplayer.addListener(playerListener)
        player = exoplayer
    }

    /**
     * Releases the current [ExoPlayer] instance. Resets [player] to null.
     */
    private fun releasePlayer() {
        player?.let {
            it.release()
            player = null
            updatePlayerState(null)
            Log.d(TAG, "successfully released ExoPlayer")
        }
    }

    /**
     * Loads and prepares the uistate's current video media for playback.
     */
    private fun loadVideo(media: Media) {
        if (media is Media.Video) {
            if (player?.isPlaying == true) {
                player?.stop()
            }
            val mediaItem = MediaItem.fromUri(media.uri)
            val availablePlayerState = playerState.value as? PlayerState.Available

            if (availablePlayerState?.canChangeMediaItem == true) {
                player?.clearMediaItems()
            }
            if (availablePlayerState?.canSetMediaItem == true) {
                player?.setMediaItem(mediaItem)
            }
            player?.prepare()
        }
    }

    // controls exposed to UI
    /**
     * Loads and plays the uiState's current video media.
     * playback of the video is an infinite loop.
     *
     * no-op if the current media is not a video
     */
    fun loadCurrentVideo() {
        viewModelScope.launch {
            val currentMedia = loadedMediaFlow.value.second
            if (currentMedia is Media.Video) {
                player?.let {
                    loadVideo(currentMedia)
                    it.repeatMode = ExoPlayer.REPEAT_MODE_ONE
                    if ((playerState.value as? PlayerState.Available)?.canPlayPause == true) {
                        it.playWhenReady = true
                    }
                }
            }
        }
    }

    /**
     * Saves the current media to the MediaStore.
     */
    fun saveCurrentMedia() {
        viewModelScope.launch {
            val currentMediaDescriptor = loadedMediaFlow.value.first
            (currentMediaDescriptor as? MediaDescriptor.Content)?.let {
                saveMedia(it)
            }
        }
    }

    fun deleteCurrentMedia(onDeleteSuccess: () -> Unit = {}) {
        viewModelScope.launch {
            val currentMediaDescriptor = loadedMediaFlow.value.first
            (currentMediaDescriptor as? MediaDescriptor.Content)?.let {
                if (deleteMedia(mediaDescriptor = it)) {
                    onDeleteSuccess()
                }
            }
        }
    }

    // private functions
    /**
     * saves the given media
     */

    private suspend fun saveMedia(mediaDescriptor: MediaDescriptor.Content) {
        val cookieInt = snackBarController.incrementAndGetSnackBarCount()
        val cookie = "MediaSave-$cookieInt"
        val result: Uri?
        try {
            result = mediaRepository.saveToMediaStore(
                mediaDescriptor,
                null
            )
            if (result != null) {
                val stringResource = when (mediaDescriptor) {
                    is MediaDescriptor.Content.Image ->
                        R.string.snackbar_save_image_success

                    is MediaDescriptor.Content.Video ->
                        R.string.snackbar_save_video_success
                }

                snackBarController.addSnackBarData(
                    SnackbarData(
                        cookie = cookie,
                        stringResource = stringResource,
                        withDismissAction = true,
                        testTag = when (mediaDescriptor) {
                            is MediaDescriptor.Content.Image ->
                                SNACKBAR_POST_CAPTURE_IMAGE_SAVE_SUCCESS

                            is MediaDescriptor.Content.Video ->
                                SNACKBAR_POST_CAPTURE_VIDEO_SAVE_SUCCESS
                        }
                    )
                )
            } else {
                // potential custom behavior for null
                Log.e(TAG, "null saved media Uri without exception")

                val stringResource = when (mediaDescriptor) {
                    is MediaDescriptor.Content.Image ->
                        R.string.snackbar_save_image_failure

                    is MediaDescriptor.Content.Video ->
                        R.string.snackbar_save_video_failure
                }

                snackBarController.addSnackBarData(
                    SnackbarData(
                        cookie = cookie,
                        stringResource = stringResource,
                        withDismissAction = true,
                        testTag = when (mediaDescriptor) {
                            is MediaDescriptor.Content.Image ->
                                SNACKBAR_POST_CAPTURE_IMAGE_SAVE_FAILURE

                            is MediaDescriptor.Content.Video ->
                                SNACKBAR_POST_CAPTURE_VIDEO_SAVE_FAILURE
                        }
                    )
                )
            }
        } catch (e: Exception) {
            // todo: custom message depending on failure reason
            val stringResource = when (mediaDescriptor) {
                is MediaDescriptor.Content.Image ->
                    R.string.snackbar_save_image_failure

                is MediaDescriptor.Content.Video ->
                    R.string.snackbar_save_video_failure
            }

            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = cookie,
                    stringResource = stringResource,
                    withDismissAction = true,
                    testTag = when (mediaDescriptor) {
                        is MediaDescriptor.Content.Image ->
                            SNACKBAR_POST_CAPTURE_IMAGE_SAVE_FAILURE

                        is MediaDescriptor.Content.Video ->
                            SNACKBAR_POST_CAPTURE_VIDEO_SAVE_FAILURE
                    }
                )
            )
        }
    }

    /**
     * Deletes the given media.
     *
     * @param mediaDescriptor the [MediaDescriptor] of the media to be deleted.
     */
    private suspend fun deleteMedia(mediaDescriptor: MediaDescriptor.Content): Boolean =
        viewModelScope.async {
            val result = try {
                mediaRepository.deleteMedia(mediaDescriptor)
            } catch (e: Exception) {
                Log.e(TAG, "Failed to delete media: ${mediaDescriptor.uri}", e)
                false
            }
            if (!result) {
                val cookieInt = snackBarController.incrementAndGetSnackBarCount()
                val cookie = "MediaDelete-$cookieInt"
                snackBarController.addSnackBarData(
                    SnackbarData(
                        cookie = cookie,
                        stringResource = when (mediaDescriptor) {
                            is MediaDescriptor.Content.Image ->
                                R.string.snackbar_delete_image_failure

                            is MediaDescriptor.Content.Video ->
                                R.string.snackbar_delete_video_failure
                        },
                        withDismissAction = true,
                        testTag = when (mediaDescriptor) {
                            is MediaDescriptor.Content.Image ->
                                SNACKBAR_POST_CAPTURE_IMAGE_DELETE_FAILURE

                            is MediaDescriptor.Content.Video ->
                                SNACKBAR_POST_CAPTURE_VIDEO_DELETE_FAILURE
                        }
                    )
                )
            }
            result
        }.await()

    /**
     * Sends a [ShareMedia] event to the UI to initiate sharing of the currently loaded media.
     * no-op if no media is currently loaded
     */
    fun onShareCurrentMedia() {
        val currentMediaDescriptor = loadedMediaFlow.value.first
        (currentMediaDescriptor as? MediaDescriptor.Content)?.let { content ->
            viewModelScope.launch {
                _uiEvents.send(PostCaptureEvent.ShareMedia(content))
            }
        }
    }

    fun onEditCurrentMedia() {
        viewModelScope.launch {
            val currentMediaDescriptor = loadedMediaFlow.value.first
            if (currentMediaDescriptor is MediaDescriptor.Content.Video) {
                gradeVideo(currentMediaDescriptor)
            } else if (currentMediaDescriptor is MediaDescriptor.Content.Image) {
                processRawImage(currentMediaDescriptor)
            }
        }
    }

    /** Cancel an in-progress video grading operation. */
    fun cancelVideoGrading() {
        videoGrader.cancel()
    }

    /**
     * Full video grading pipeline.
     *
     * Decodes every frame of the captured log video, grades each frame
     * through the Filmic GPU pipeline, and re-encodes to a new MP4
     * with the audio track copied verbatim.
     *
     * Progress is tracked via [videoGradeState].
     */
    private suspend fun gradeVideo(videoDescriptor: MediaDescriptor.Content.Video) {
        val cookieInt = snackBarController.incrementAndGetSnackBarCount()
        val cookie = "VideoGrade-$cookieInt"
        try {
            Log.d(TAG, "Full video grading starting for ${videoDescriptor.uri}")

            val cacheDir = context.cacheDir
            val outputUri = withContext(kotlinx.coroutines.Dispatchers.IO) {
                videoGrader.gradeVideo(videoDescriptor.uri, cacheDir)
            }

            Log.d(TAG, "Full video grading completed: $outputUri")

            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = cookie,
                    stringResource = R.string.snackbar_edit_video_success,
                    withDismissAction = true,
                    testTag = SNACKBAR_POST_CAPTURE_VIDEO_EDIT_SUCCESS
                )
            )
        } catch (e: Exception) {
            Log.e(TAG, "Full video grading failed", e)
            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = cookie,
                    stringResource = R.string.snackbar_edit_video_failure,
                    withDismissAction = true,
                    testTag = SNACKBAR_POST_CAPTURE_VIDEO_EDIT_FAILURE
                )
            )
        }
    }

    /**
     * Raw Photo Editor: loads image data from the content URI,
     * processes it through FilmicEngine's grading pipeline,
     * and saves the result as a JPEG to the MediaStore.
     */
    private suspend fun processRawImage(imageDescriptor: MediaDescriptor.Content.Image) {
        val cookieInt = snackBarController.incrementAndGetSnackBarCount()
        val cookie = "ImageEdit-$cookieInt"
        try {
            Log.d(TAG, "Raw Editor: processing image from ${imageDescriptor.uri}")

            val bitmap = context.contentResolver.openInputStream(imageDescriptor.uri)?.use {
                BitmapFactory.decodeStream(it)
            } ?: throw IllegalStateException("Failed to load image from URI")

            val gradedBytes = processBitmapThroughEngine(bitmap)
            bitmap.recycle()
            gradedBytes ?: throw IllegalStateException(
                "FilmicEngine returned null for raw image processing"
            )

            saveGradedJpegToMediaStore(gradedBytes, "FilmicEdited_Photo")
            Log.d(TAG, "Raw Editor: image processing completed successfully")

            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = cookie,
                    stringResource = R.string.snackbar_edit_image_success,
                    withDismissAction = true,
                    testTag = SNACKBAR_POST_CAPTURE_IMAGE_EDIT_SUCCESS
                )
            )
        } catch (e: Exception) {
            Log.e(TAG, "Raw image processing failed", e)
            snackBarController.addSnackBarData(
                SnackbarData(
                    cookie = cookie,
                    stringResource = R.string.snackbar_edit_image_failure,
                    withDismissAction = true,
                    testTag = SNACKBAR_POST_CAPTURE_IMAGE_EDIT_FAILURE
                )
            )
        }
    }

    /**
     * Extracts RGBA pixel data from a [Bitmap] and runs it through
     * [FilmicEngine.processExternalRawBytes].
     */
    private fun processBitmapThroughEngine(bitmap: Bitmap): ByteArray? {
        val width = bitmap.width
        val height = bitmap.height
        val rgbaBuffer = ByteBuffer.allocateDirect(width * height * 4)
        bitmap.copyPixelsToBuffer(rgbaBuffer)
        rgbaBuffer.rewind()
        return FilmicEngine.processExternalRawBytes(rgbaBuffer, width, height)
    }

    /**
     * Saves graded JPEG bytes to the public MediaStore image collection.
     */
    private fun saveGradedJpegToMediaStore(jpegBytes: ByteArray, prefix: String) {
        val filename = "${prefix}_${System.currentTimeMillis()}.jpg"
        val contentValues = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, filename)
            put(MediaStore.MediaColumns.MIME_TYPE, "image/jpeg")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.MediaColumns.RELATIVE_PATH, "DCIM/Camera")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
        }
        val uri = context.contentResolver.insert(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            contentValues
        ) ?: throw IllegalStateException("Failed to create MediaStore entry")

        context.contentResolver.openOutputStream(uri)?.use { it.write(jpegBytes) }
            ?: throw IllegalStateException("Failed to open output stream for $uri")

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            contentValues.clear()
            contentValues.put(MediaStore.MediaColumns.IS_PENDING, 0)
            val rowsUpdated = context.contentResolver.update(uri, contentValues, null, null)
            if (rowsUpdated == 0) {
                Log.w(TAG, "Failed to clear IS_PENDING flag for $uri")
            }
        }
        Log.d(TAG, "Saved graded result to MediaStore: $uri")
    }
}

sealed interface PlayerState {
    data object Unavailable : PlayerState
    data class Available(
        val canPrepare: Boolean = false,
        val canPlayPause: Boolean = false,
        val canSetMediaItem: Boolean = false,
        val canChangeMediaItem: Boolean = false
    ) : PlayerState
}
