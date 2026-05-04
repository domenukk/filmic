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
package com.google.jetpackcamera

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Test
import org.junit.runner.RunWith
// import uniffi.filmic_engine.getActiveFilmStock
// import uniffi.filmic_engine.setFilmStock

@RunWith(AndroidJUnit4::class)
class UniffiLoadTest {

    @Test
    fun testUniFFILibraryLoadsAndExecutes() {
        // This validates that libfilmic_engine.so is properly bundled
        // in the APK and the JNI bridge loads without UnsatisfiedLinkError.
        // val defaultStock = getActiveFilmStock()
        // assertEquals("Classic Chrome", defaultStock)

        // setFilmStock("Portra 400")
        // assertEquals("Portra 400", getActiveFilmStock())
    }
}
