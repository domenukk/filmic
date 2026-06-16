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
package co.dmnk.filmic.feature.postcapture.utils

import android.content.ComponentName
import android.util.Log
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import androidx.exifinterface.media.ExifInterface
import co.dmnk.filmic.data.media.MediaDescriptor
import co.dmnk.filmic.feature.postcapture.R
import java.io.File
import java.io.FileNotFoundException

private const val TAG = "MediaSharing"

object MediaSharing {
    /**
     * Starts an intent to share media.
     *
     * @param context the context of the calling component.
     * @param mediaDescriptors the list of [MediaDescriptor.Content] to be shared.
     */
    fun shareMedia(context: Context, mediaDescriptors: List<MediaDescriptor.Content>) {
        if (mediaDescriptors.isEmpty()) return

        val isMultiple = mediaDescriptors.size > 1

        val isAllImages = mediaDescriptors.all { it is MediaDescriptor.Content.Image }
        val isAllVideos = mediaDescriptors.all { it is MediaDescriptor.Content.Video }
        val mimeType = when {
            isAllImages -> "image/jpeg"
            isAllVideos -> "video/mp4"
            else -> "*/*"
        }

        val contentUris = mediaDescriptors.map { mediaDescriptor ->
            val uri = mediaDescriptor.uri
            if (uri.scheme == ContentResolver.SCHEME_CONTENT) uri else getShareableUri(context, uri)
        }

        val intent = Intent(
            if (isMultiple) Intent.ACTION_SEND_MULTIPLE else Intent.ACTION_SEND
        ).apply {
            type = mimeType
            if (isMultiple) {
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(contentUris))
            } else {
                putExtra(Intent.EXTRA_STREAM, contentUris.first())
                if (isAllImages) {
                    try {
                        val uri = mediaDescriptors.first().uri
                        context.contentResolver.openInputStream(uri)?.use { inputStream ->
                            val exif = ExifInterface(inputStream)
                            val tag = ExifInterface.TAG_USER_COMMENT
                            val comment = exif.getAttribute(tag)
                            if (!comment.isNullOrEmpty() && comment.contains("{")) {
                                val encoded = android.net.Uri.encode(comment)
                                val deepLink = "filmic://recipe?json=$encoded"
                                putExtra(
                                    Intent.EXTRA_TEXT,
                                    "Shot on Filmic. Try this look: $deepLink"
                                )
                            }
                        }
                    } catch (e: Exception) {
                        Log.w(TAG, "Failed to read EXIF data for recipe sharing", e)
                    }
                }
            }
            flags = Intent.FLAG_GRANT_READ_URI_PERMISSION
        }

        val title = context.getString(R.string.title_share_media_chooser)
        val chooserIntent = Intent.createChooser(intent, title).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }

        if (!isMultiple) {
            // Prevent "edit image" from appearing in the ShareSheet
            val editIntent = Intent(Intent.ACTION_EDIT).apply {
                setDataAndType(contentUris.first(), mimeType)
                flags = Intent.FLAG_GRANT_READ_URI_PERMISSION
            }
            val editComponents = context.packageManager.queryIntentActivities(editIntent, 0)
                .map { ComponentName(it.activityInfo.packageName, it.activityInfo.name) }
                .toTypedArray()

            if (android.os.Build.VERSION.SDK_INT >= 24 && editComponents.isNotEmpty()) {
                chooserIntent.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, editComponents)
            }
        }

        context.startActivity(chooserIntent)
    }

    /**
     * Creates a content Uri for a given file Uri.
     *
     * @param context the context of the calling component.
     * @param uri the Uri of the file.
     *
     * @return a content Uri to be used for sharing.
     */
    private fun getShareableUri(context: Context, uri: Uri): Uri {
        val authority = "${context.packageName}.fileprovider"
        val file =
            uri.path
                ?.let { File(it) }
                ?: throw FileNotFoundException("path does not exist")

        return FileProvider.getUriForFile(context, authority, file)
    }
}
