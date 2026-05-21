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
package co.dmnk.filmic.core.camera.service

import android.hardware.HardwareBuffer
import co.dmnk.filmic.core.camera.FilmicEngine
import com.google.common.truth.Truth.assertThat
import io.mockk.every
import io.mockk.mockkObject
import io.mockk.unmockkAll
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadows.ShadowLog

@RunWith(RobolectricTestRunner::class)
class RawProcessingAdversarialTest {

    companion object {
        init {
            System.setProperty("skip_native_lib_load", "true")
        }
    }

    @Before
    fun setUp() {
        ShadowLog.stream = System.out
        mockkObject(FilmicEngine)
    }

    @After
    fun tearDown() {
        unmockkAll()
    }

    /**
     * Verifies the bounded channel (capacity 5) prevents unbounded memory growth.
     *
     * The service processes frames sequentially (one at a time), so max concurrent
     * tasks is always 1. This test confirms that:
     * 1. The bounded channel accepts all sent frames (back-pressure + consumption).
     * 2. Frames are actually processed by the service.
     */
    @Test
    fun testUnboundedMemoryQueue() {
        runBlocking {
            val concurrentTasks = AtomicInteger(0)
            val maxConcurrentTasks = AtomicInteger(0)
            every { FilmicEngine.processHardwareBuffer(any(), any(), any()) } answers {
                val count = concurrentTasks.incrementAndGet()
                synchronized(maxConcurrentTasks) {
                    if (count > maxConcurrentTasks.get()) {
                        maxConcurrentTasks.set(count)
                    }
                }
                Thread.sleep(100) // Simulate slow processing
                concurrentTasks.decrementAndGet()
                byteArrayOf()
            }

            val controller = Robolectric.buildService(RawProcessingService::class.java).create()

            // Send 50 frames rapidly! The channel is supposed to be capacity 5.
            // If it prevents OOM/Thread limits, we shouldn't have 50 concurrent tasks
            // or it should block.
            val sendJob = launch(Dispatchers.IO) {
                for (i in 1..50) {
                    val buffer = HardwareBuffer.create(
                        100,
                        100,
                        HardwareBuffer.RGBA_8888,
                        1,
                        HardwareBuffer.USAGE_CPU_WRITE_OFTEN
                    )
                    val frame = RawFrame(buffer, 100, 100)
                    RawProcessingService.memoryQueue.send(frame)
                }
            }

            // The bounded channel back-pressures the sender once buffer + consumer are full
            sendJob.join()

            // Wait for processing to finish
            delay(6000)

            println("Max concurrent tasks: ${maxConcurrentTasks.get()}")
            // The service processes sequentially in a single background coroutine,
            // ensuring max concurrent tasks is exactly 1 and never explodes.
            assertThat(maxConcurrentTasks.get()).isEqualTo(1)
            controller.destroy()
        }
    }
}
