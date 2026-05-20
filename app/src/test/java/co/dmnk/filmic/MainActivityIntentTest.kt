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
import android.net.Uri
import co.dmnk.filmic.model.ExternalCaptureMode
import dagger.hilt.android.testing.HiltAndroidRule
import dagger.hilt.android.testing.HiltAndroidTest
import dagger.hilt.android.testing.HiltTestApplication
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@HiltAndroidTest
@RunWith(RobolectricTestRunner::class)
@Config(application = HiltTestApplication::class, sdk = [28])
class MainActivityIntentTest {

    @get:Rule
    val hiltRule = HiltAndroidRule(this)

    @Test
    fun filmicRecipeDeepLink_mapsToStandardCaptureModeAndExtractsJson() {
        val jsonStr = "{\"name\":\"Warm Look\",\"temperature\":6200.0,\"tint\":1.5}"
        val uri = Uri.parse("filmic://recipe?json=${Uri.encode(jsonStr)}")
        val intent = Intent(Intent.ACTION_VIEW, uri)

        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()

        // Get the private properties via reflection to verify their values
        val externalCaptureModeProp = MainActivity::class.java.getDeclaredField("externalCaptureMode")
        externalCaptureModeProp.isAccessible = true
        val mode = externalCaptureModeProp.get(activity) as ExternalCaptureMode

        val recipePresetJsonProp = MainActivity::class.java.getDeclaredField("recipePresetJson")
        recipePresetJsonProp.isAccessible = true
        val json = recipePresetJsonProp.get(activity) as? String

        assertEquals(ExternalCaptureMode.Standard, mode)
        assertEquals(jsonStr, json)
    }

    @Test
    fun normalActionView_withoutFilmicScheme_mapsToEditMedia() {
        val intent = Intent(Intent.ACTION_VIEW).apply {
            data = Uri.parse("content://media/external/images/media/1")
        }

        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create()
        val activity = controller.get()

        val externalCaptureModeProp = MainActivity::class.java.getDeclaredField("externalCaptureMode")
        externalCaptureModeProp.isAccessible = true
        val mode = externalCaptureModeProp.get(activity) as ExternalCaptureMode

        val recipePresetJsonProp = MainActivity::class.java.getDeclaredField("recipePresetJson")
        recipePresetJsonProp.isAccessible = true
        val json = recipePresetJsonProp.get(activity) as? String

        assertEquals(ExternalCaptureMode.EditMedia, mode)
        assertNull(json)
    }
}
