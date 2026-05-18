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
package co.dmnk.filmic.data.media

import android.content.Context
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.core.common.testing.FakeFilePathGenerator
import com.google.common.truth.Truth.assertThat
import dagger.Binds
import dagger.Module
import javax.inject.Singleton
import kotlinx.coroutines.test.StandardTestDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [Build.VERSION_CODES.TIRAMISU])
class MediaModuleTest {

    @Test
    fun verifyMediaModuleAnnotationsAndSignature() {
        val clazz = MediaModule::class.java

        // 1. Verify Module annotation
        assertTrue(
            "MediaModule should be annotated with @Module",
            clazz.isAnnotationPresent(Module::class.java)
        )

        // 2. Verify bindsMediaRepository method signature and annotations
        val method = clazz.getMethod("bindsMediaRepository", LocalMediaRepository::class.java)
        assertNotNull("bindsMediaRepository method should exist", method)
        assertTrue(
            "bindsMediaRepository should be annotated with @Binds",
            method.isAnnotationPresent(Binds::class.java)
        )
        assertTrue(
            "bindsMediaRepository should be annotated with @Singleton",
            method.isAnnotationPresent(Singleton::class.java)
        )
        assertEquals(MediaRepository::class.java, method.returnType)
    }

    @Test
    fun verifyBindsMediaRepositoryOperation() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val testDispatcher = StandardTestDispatcher()
        val localRepo = LocalMediaRepository(context, testDispatcher, FakeFilePathGenerator())

        val module = object : MediaModule {
            override fun bindsMediaRepository(
                localMediaRepository: LocalMediaRepository
            ): MediaRepository {
                return localMediaRepository
            }
        }

        val boundRepo: MediaRepository = module.bindsMediaRepository(localRepo)
        assertThat(boundRepo).isSameInstanceAs(localRepo)
    }
}
