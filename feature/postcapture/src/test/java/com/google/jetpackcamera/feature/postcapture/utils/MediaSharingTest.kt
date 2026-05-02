package com.google.jetpackcamera.feature.postcapture.utils

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import com.google.jetpackcamera.data.media.MediaDescriptor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import java.util.Date

@RunWith(RobolectricTestRunner::class)
class MediaSharingTest {

    private lateinit var application: Application

    @Before
    fun setUp() {
        application = ApplicationProvider.getApplicationContext()
    }

    @Suppress("DEPRECATION")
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

        val intent = chooserIntent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
        assertNotNull(intent)
        assertEquals(Intent.ACTION_SEND, intent!!.action)
        assertEquals("image/jpeg", intent.type)
        assertEquals(uri, intent.getParcelableExtra(Intent.EXTRA_STREAM))
    }

    @Suppress("DEPRECATION")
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

        val intent = chooserIntent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
        assertNotNull(intent)
        assertEquals(Intent.ACTION_SEND_MULTIPLE, intent!!.action)
        assertEquals("image/jpeg", intent.type)
        
        val uris = intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
        assertNotNull(uris)
        assertEquals(2, uris!!.size)
        assertTrue(uris.contains(uri1))
        assertTrue(uris.contains(uri2))
    }

    @Suppress("DEPRECATION")
    @Test
    fun shareMedia_singleItem_excludesEditComponent() {
        val intentFilter = android.content.IntentFilter(Intent.ACTION_EDIT).apply {
            try {
                addDataType("image/jpeg")
            } catch (e: android.content.IntentFilter.MalformedMimeTypeException) { }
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
        
        val excludeComponents = chooserIntent.getParcelableArrayExtra(Intent.EXTRA_EXCLUDE_COMPONENTS)
        assertNotNull(excludeComponents)
        assertTrue(excludeComponents!!.isNotEmpty())
        
        val hasEditor = excludeComponents.any { 
            val comp = it as ComponentName
            comp.packageName == "com.test.editor" && comp.className == "com.test.editor.EditActivity" 
        }
        assertTrue("Editor not found in ${excludeComponents.joinToString()}", hasEditor)
    }
}