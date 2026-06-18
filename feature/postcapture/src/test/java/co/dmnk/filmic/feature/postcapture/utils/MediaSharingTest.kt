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

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.data.media.MediaDescriptor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

@RunWith(RobolectricTestRunner::class)
class MediaSharingTest {

    private lateinit var application: Application

    @Before
    fun setUp() {
        application = ApplicationProvider.getApplicationContext()
    }

    @Test
    fun shareMedia_singleItem_usesActionSend() {
        val uri = Uri.parse("content://media/external/images/media/1")
        val media = MediaDescriptor.Content.Image(
            uri = uri,
            thumbnail = null
        )

        MediaSharing.shareMedia(application, listOf(media))

        val shadowApp = shadowOf(application)
        val chooserIntent = shadowApp.nextStartedActivity
        assertNotNull(chooserIntent)
        assertEquals(Intent.ACTION_CHOOSER, chooserIntent.action)

        val intent = requireNotNull(
            androidx.core.content.IntentCompat.getParcelableExtra(
                chooserIntent,
                Intent.EXTRA_INTENT,
                Intent::class.java
            )
        ) { "Expected EXTRA_INTENT in chooser intent" }
        assertEquals(Intent.ACTION_SEND, intent.action)
        assertEquals("image/jpeg", intent.type)
        assertEquals(
            uri,
            androidx.core.content.IntentCompat.getParcelableExtra(
                intent,
                Intent.EXTRA_STREAM,
                Uri::class.java
            )
        )
    }

    @Test
    fun shareMedia_multipleItems_usesActionSendMultiple() {
        val uri1 = Uri.parse("content://media/external/images/media/1")
        val media1 = MediaDescriptor.Content.Image(
            uri = uri1,
            thumbnail = null
        )
        val uri2 = Uri.parse("content://media/external/images/media/2")
        val media2 = MediaDescriptor.Content.Image(
            uri = uri2,
            thumbnail = null
        )

        MediaSharing.shareMedia(application, listOf(media1, media2))

        val shadowApp = shadowOf(application)
        val chooserIntent = shadowApp.nextStartedActivity
        assertNotNull(chooserIntent)
        assertEquals(Intent.ACTION_CHOOSER, chooserIntent.action)

        val intent = requireNotNull(
            androidx.core.content.IntentCompat.getParcelableExtra(
                chooserIntent,
                Intent.EXTRA_INTENT,
                Intent::class.java
            )
        ) { "Expected EXTRA_INTENT in chooser intent" }
        assertEquals(Intent.ACTION_SEND_MULTIPLE, intent.action)
        assertEquals("image/jpeg", intent.type)

        val uris = requireNotNull(
            androidx.core.content.IntentCompat.getParcelableArrayListExtra(
                intent,
                Intent.EXTRA_STREAM,
                Uri::class.java
            )
        ) { "Expected EXTRA_STREAM URIs in send multiple intent" }
        assertEquals(2, uris.size)
        assertTrue(uris.contains(uri1))
        assertTrue(uris.contains(uri2))
    }

    @Test
    fun shareMedia_singleItem_excludesEditComponent() {
        val intentFilter = android.content.IntentFilter(Intent.ACTION_EDIT).apply {
            try {
                addDataType("image/jpeg")
            } catch (e: android.content.IntentFilter.MalformedMimeTypeException) {
                throw RuntimeException(e)
            }
        }

        val editActivityInfo = android.content.pm.ActivityInfo().apply {
            packageName = "com.test.editor"
            name = "com.test.editor.EditActivity"
        }

        val resolveInfo = android.content.pm.ResolveInfo().apply {
            activityInfo = editActivityInfo
            filter = intentFilter
        }

        val uri = Uri.parse("content://media/external/images/media/1")

        shadowOf(application.packageManager).addResolveInfoForIntent(
            Intent(Intent.ACTION_EDIT).apply { setDataAndType(uri, "image/jpeg") },
            resolveInfo
        )
        val media = MediaDescriptor.Content.Image(
            uri = uri,
            thumbnail = null
        )

        MediaSharing.shareMedia(application, listOf(media))

        val shadowApp = shadowOf(application)
        val chooserIntent = shadowApp.nextStartedActivity

        val excludeComponents = requireNotNull(
            androidx.core.content.IntentCompat.getParcelableArrayExtra(
                chooserIntent,
                Intent.EXTRA_EXCLUDE_COMPONENTS,
                android.content.ComponentName::class.java
            )
        ) { "Expected EXTRA_EXCLUDE_COMPONENTS in chooser intent" }
        assertTrue(excludeComponents.isNotEmpty())

        val hasEditor = excludeComponents.any {
            val comp = it as ComponentName
            comp.packageName == "com.test.editor" &&
                comp.className == "com.test.editor.EditActivity"
        }
        assertTrue("Editor not found in ${excludeComponents.joinToString()}", hasEditor)
    }
}
