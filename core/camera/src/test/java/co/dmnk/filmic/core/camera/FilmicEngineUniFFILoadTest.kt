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
package co.dmnk.filmic.core.camera

import java.io.File
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.JUnit4

@RunWith(JUnit4::class)
class FilmicEngineUniFFILoadTest {
    @Test
    fun `filmic engine uniffi layer loads without UnsatisfiedLinkError`() {
        try {
            io.mockk.mockkStatic(android.util.Log::class)
            io.mockk.every { android.util.Log.e(any(), any()) } returns 0
            io.mockk.every { android.util.Log.e(any(), any(), any()) } returns 0
            io.mockk.every { android.util.Log.w(any(), any<String>()) } returns 0
            io.mockk.every { android.util.Log.w(any(), any<Throwable>()) } returns 0
            io.mockk.every { android.util.Log.w(any(), any(), any()) } returns 0
            io.mockk.every { android.util.Log.d(any(), any()) } returns 0
            io.mockk.every { android.util.Log.d(any(), any(), any()) } returns 0
            io.mockk.every { android.util.Log.i(any(), any()) } returns 0
            io.mockk.every { android.util.Log.i(any(), any(), any()) } returns 0
            io.mockk.every { android.util.Log.v(any(), any()) } returns 0
            io.mockk.every { android.util.Log.v(any(), any(), any()) } returns 0

            val libPath = System.getProperty("java.library.path")
            println("java.library.path = $libPath")

            // Check if the file actually exists in the provided library path
            var found = false
            if (libPath != null) {
                for (path in libPath.split(File.pathSeparator)) {
                    if (File(path, "libfilmic_engine.so").exists() ||
                        File(path, "libfilmic_engine.dylib").exists() ||
                        File(path, "filmic_engine.dll").exists()
                    ) {
                        found = true
                        break
                    }
                }
            }
            if (!found) {
                println("WARNING: libfilmic_engine.so not found in java.library.path!")
            }

            // Trigger class initialization, which will call System.loadLibrary("filmic_engine")
            val clazz = Class.forName("co.dmnk.filmic.core.camera.FilmicEngine")
            assertNotNull(clazz)
        } catch (e: UnsatisfiedLinkError) {
            throw AssertionError(
                "UniFFI native library 'filmic_engine' failed to load. " +
                    "Ensure it is built and available on the library path.",
                e
            )
        } catch (e: ExceptionInInitializerError) {
            if (e.cause is UnsatisfiedLinkError) {
                throw AssertionError(
                    "UniFFI native library 'filmic_engine' failed to load. " +
                        "Ensure it is built and available on the library path.",
                    e.cause
                )
            }
            throw e
        }
    }
}
