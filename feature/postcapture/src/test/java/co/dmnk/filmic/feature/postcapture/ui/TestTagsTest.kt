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
package co.dmnk.filmic.feature.postcapture.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TestTagsTest {
    @Test
    fun verifyTestTagsAreUniqueAndCorrect() {
        val tags = listOf(
            BUTTON_POST_CAPTURE_EXIT,
            BUTTON_POST_CAPTURE_SAVE,
            BUTTON_POST_CAPTURE_SHARE,
            BUTTON_POST_CAPTURE_DELETE,
            VIEWER_POST_CAPTURE_VIDEO,
            VIEWER_POST_CAPTURE_IMAGE,
            SNACKBAR_POST_CAPTURE_IMAGE_SAVE_SUCCESS,
            SNACKBAR_POST_CAPTURE_VIDEO_SAVE_SUCCESS,
            SNACKBAR_POST_CAPTURE_IMAGE_SAVE_FAILURE,
            SNACKBAR_POST_CAPTURE_VIDEO_SAVE_FAILURE,
            SNACKBAR_POST_CAPTURE_IMAGE_DELETE_FAILURE,
            SNACKBAR_POST_CAPTURE_VIDEO_DELETE_FAILURE,
            SNACKBAR_POST_CAPTURE_IMAGE_EDIT_SUCCESS,
            SNACKBAR_POST_CAPTURE_VIDEO_EDIT_SUCCESS,
            SNACKBAR_POST_CAPTURE_IMAGE_EDIT_FAILURE,
            SNACKBAR_POST_CAPTURE_VIDEO_EDIT_FAILURE
        )

        val distinctTags = tags.distinct()
        assertEquals("All test tags must be unique", tags.size, distinctTags.size)

        tags.forEach { tag ->
            assertTrue("Test tag must not be blank", tag.isNotBlank())
        }
    }
}
