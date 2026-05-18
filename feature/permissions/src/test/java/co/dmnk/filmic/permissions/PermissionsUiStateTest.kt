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

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class PermissionsUiStateTest {

    @Test
    fun permissionsNeeded_hasCorrectPermission() {
        val state = PermissionsUiState.PermissionsNeeded(PermissionEnum.CAMERA)
        assertEquals(PermissionEnum.CAMERA, state.currentPermission)
    }

    @Test
    fun permissionsNeeded_equality() {
        val state1 = PermissionsUiState.PermissionsNeeded(PermissionEnum.CAMERA)
        val state2 = PermissionsUiState.PermissionsNeeded(PermissionEnum.CAMERA)
        val state3 = PermissionsUiState.PermissionsNeeded(PermissionEnum.RECORD_AUDIO)
        assertEquals(state1, state2)
        assertNotEquals(state1, state3)
    }

    @Test
    fun allPermissionsGranted_equality() {
        val state1 = PermissionsUiState.AllPermissionsGranted
        val state2 = PermissionsUiState.AllPermissionsGranted
        assertEquals(state1, state2)
    }
}
