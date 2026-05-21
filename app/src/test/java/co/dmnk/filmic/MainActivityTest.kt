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
package co.dmnk.filmic

import android.content.Intent
import android.provider.MediaStore
import android.view.WindowManager
import dagger.hilt.android.testing.HiltAndroidRule
import dagger.hilt.android.testing.HiltAndroidTest
import dagger.hilt.android.testing.HiltTestApplication
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@HiltAndroidTest
@RunWith(RobolectricTestRunner::class)
@Config(application = HiltTestApplication::class, packageName = "co.dmnk.filmic")
class MainActivityTest {

    @get:Rule
    val hiltRule = HiltAndroidRule(this)

    @Test
    @Config(application = HiltTestApplication::class, sdk = [28])
    fun secureIntent_api28_callsSetShowWhenLocked() {
        val intent = Intent(MediaStore.ACTION_IMAGE_CAPTURE_SECURE)
        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()
        assertTrue(shadowOf(activity).showWhenLocked)
    }

    @Test
    @Config(application = HiltTestApplication::class, sdk = [26])
    fun secureIntent_api26_setsWindowFlag() {
        val intent = Intent(MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA_SECURE)
        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()
        val flags = activity.window.attributes.flags
        assertTrue((flags and WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED) != 0)
    }

    @Test
    @Config(application = HiltTestApplication::class, sdk = [28])
    fun normalIntent_doesNotSetShowWhenLocked() {
        val intent = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()
        assertFalse(shadowOf(activity).showWhenLocked)
    }

    @Test
    @Config(application = HiltTestApplication::class, sdk = [28])
    fun filmicRecipeDeepLink_mapsToStandardCaptureModeAndExtractsJson() {
        val jsonStr = "{\"name\":\"Warm Look\",\"temperature\":6200.0,\"tint\":1.5}"
        val uri = android.net.Uri.parse("filmic://recipe?json=${android.net.Uri.encode(jsonStr)}")
        val intent = Intent(Intent.ACTION_VIEW, uri)

        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()

        val externalCaptureModeMethod = MainActivity::class.java.getDeclaredMethod(
            "getExternalCaptureMode"
        )
        externalCaptureModeMethod.isAccessible = true
        val mode = externalCaptureModeMethod.invoke(
            activity
        ) as co.dmnk.filmic.model.ExternalCaptureMode

        val recipePresetJsonMethod = MainActivity::class.java.getDeclaredMethod(
            "getRecipePresetJson"
        )
        recipePresetJsonMethod.isAccessible = true
        val json = recipePresetJsonMethod.invoke(activity) as? String

        assertEquals(co.dmnk.filmic.model.ExternalCaptureMode.Standard, mode)
        assertEquals(jsonStr, json)
    }

    @Test
    @Config(application = HiltTestApplication::class, sdk = [28])
    fun normalActionView_withoutFilmicScheme_mapsToEditMedia() {
        val intent = Intent(Intent.ACTION_VIEW).apply {
            data = android.net.Uri.parse("content://media/external/images/media/1")
        }

        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()

        val externalCaptureModeMethod = MainActivity::class.java.getDeclaredMethod(
            "getExternalCaptureMode"
        )
        externalCaptureModeMethod.isAccessible = true
        val mode = externalCaptureModeMethod.invoke(
            activity
        ) as co.dmnk.filmic.model.ExternalCaptureMode

        val recipePresetJsonMethod = MainActivity::class.java.getDeclaredMethod(
            "getRecipePresetJson"
        )
        recipePresetJsonMethod.isAccessible = true
        val json = recipePresetJsonMethod.invoke(activity) as? String

        assertEquals(co.dmnk.filmic.model.ExternalCaptureMode.EditMedia, mode)
        assertNull(json)
    }
}
