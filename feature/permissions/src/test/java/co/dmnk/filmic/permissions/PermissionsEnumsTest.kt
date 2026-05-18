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
package co.dmnk.filmic.permissions

import android.Manifest
import co.dmnk.filmic.permissions.ui.CAMERA_PERMISSION_BUTTON
import co.dmnk.filmic.permissions.ui.RECORD_AUDIO_PERMISSION_BUTTON
import co.dmnk.filmic.permissions.ui.WRITE_EXTERNAL_STORAGE_PERMISSION_BUTTON
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class PermissionsEnumsTest {

    @Test
    fun cameraPermissionProperties_areCorrect() {
        val permission = PermissionEnum.CAMERA
        assertEquals(Manifest.permission.CAMERA, permission.getPermission())
        assertFalse(permission.isOptional())
        assertEquals(CAMERA_PERMISSION_BUTTON, permission.getTestTag())
        assertEquals(R.drawable.ic_camera_alt, permission.getDrawableResId())
        assertEquals(R.string.camera_permission_screen_title, permission.getPermissionTitleResId())
        assertEquals(
            R.string.camera_permission_required_rationale,
            permission.getPermissionBodyTextResId()
        )
        assertEquals(
            R.string.camera_permission_declined_rationale,
            permission.getRationaleBodyTextResId()
        )
        assertEquals(
            R.string.camera_permission_accessibility_text,
            permission.getIconAccessibilityTextResId()
        )
    }

    @Test
    fun recordAudioPermissionProperties_areCorrect() {
        val permission = PermissionEnum.RECORD_AUDIO
        assertEquals(Manifest.permission.RECORD_AUDIO, permission.getPermission())
        assertTrue(permission.isOptional())
        assertEquals(RECORD_AUDIO_PERMISSION_BUTTON, permission.getTestTag())
        assertEquals(R.drawable.ic_mic, permission.getDrawableResId())
        assertEquals(
            R.string.microphone_permission_screen_title,
            permission.getPermissionTitleResId()
        )
        assertEquals(
            R.string.microphone_permission_required_rationale,
            permission.getPermissionBodyTextResId()
        )
        assertNull(permission.getRationaleBodyTextResId())
        assertEquals(
            R.string.microphone_permission_accessibility_text,
            permission.getIconAccessibilityTextResId()
        )
    }

    @Test
    fun writeStoragePermissionProperties_areCorrect() {
        val permission = PermissionEnum.WRITE_STORAGE
        assertEquals(Manifest.permission.WRITE_EXTERNAL_STORAGE, permission.getPermission())
        assertTrue(permission.isOptional())
        assertEquals(WRITE_EXTERNAL_STORAGE_PERMISSION_BUTTON, permission.getTestTag())
        assertEquals(R.drawable.ic_create_new_folder, permission.getDrawableResId())
        assertEquals(
            R.string.write_storage_permission_screen_title,
            permission.getPermissionTitleResId()
        )
        assertEquals(
            R.string.write_storage_permission_required_rationale,
            permission.getPermissionBodyTextResId()
        )
        assertNull(permission.getRationaleBodyTextResId())
        assertEquals(
            R.string.write_storage_permission_accessibility_text,
            permission.getIconAccessibilityTextResId()
        )
    }

    @Test
    fun fromString_validPermission_returnsEnum() {
        assertEquals(PermissionEnum.CAMERA, PermissionEnum.fromString(Manifest.permission.CAMERA))
        assertEquals(
            PermissionEnum.RECORD_AUDIO,
            PermissionEnum.fromString(Manifest.permission.RECORD_AUDIO)
        )
        assertEquals(
            PermissionEnum.WRITE_STORAGE,
            PermissionEnum.fromString(Manifest.permission.WRITE_EXTERNAL_STORAGE)
        )
    }

    @Test
    fun fromString_unknownPermission_throwsIllegalArgumentException() {
        assertThrows(IllegalArgumentException::class.java) {
            PermissionEnum.fromString("unknown.permission")
        }
    }
}
