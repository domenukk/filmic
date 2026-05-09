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
package co.dmnk.filmic.settings.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class TestTagsTest {

    @Test
    fun testTags_areUnique() {
        val klass = Class.forName("co.dmnk.filmic.settings.ui.TestTagsKt")
        val fields = klass.declaredFields
        val stringValues = fields
            .filter { it.type == String::class.java }
            .map {
                it.isAccessible = true
                it.get(null) as String
            }

        val uniqueValues = stringValues.toSet()

        assertEquals("Duplicate test tags found", stringValues.size, uniqueValues.size)
    }
}
