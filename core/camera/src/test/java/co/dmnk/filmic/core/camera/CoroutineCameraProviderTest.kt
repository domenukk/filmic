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

import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.Job
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class CoroutineCameraProviderTest {
    @Test
    fun verifyCoroutineLifecycleOwner_activeJob() = runTest {
        val job = Job()
        val owner = createCoroutineLifecycleOwner(job)
        assertEquals(Lifecycle.State.RESUMED, owner.lifecycle.currentState)

        job.cancel()
        assertEquals(Lifecycle.State.DESTROYED, owner.lifecycle.currentState)
    }

    @Test
    fun verifyCoroutineLifecycleOwner_inactiveJob() = runTest {
        val job = Job().apply { cancel() }
        val owner = createCoroutineLifecycleOwner(job)
        assertEquals(Lifecycle.State.DESTROYED, owner.lifecycle.currentState)
    }

    private fun createCoroutineLifecycleOwner(context: CoroutineContext): LifecycleOwner {
        val clazz = Class.forName("co.dmnk.filmic.core.camera.CoroutineLifecycleOwner")
        val constructor = clazz.getDeclaredConstructor(CoroutineContext::class.java).apply {
            isAccessible = true
        }
        return constructor.newInstance(context) as LifecycleOwner
    }
}
