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

import android.net.Uri
import co.dmnk.filmic.model.SaveLocation
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class VideoCaptureControlEventTest {
    @Test
    fun verifyStartRecordingEvent() {
        var recordedEvent: OnVideoRecordEvent? = null
        val onVideoRecord: (OnVideoRecordEvent) -> Unit = { event ->
            recordedEvent = event
        }

        val startEvent = VideoCaptureControlEvent.StartRecordingEvent(
            saveLocation = SaveLocation.Default,
            maxVideoDuration = 10000L,
            onVideoRecord = onVideoRecord
        )

        assertEquals(SaveLocation.Default, startEvent.saveLocation)
        assertEquals(10000L, startEvent.maxVideoDuration)

        val dummyUri = Uri.parse("content://media/external/video/123")
        val recordSuccess = OnVideoRecordEvent.OnVideoRecorded(dummyUri)
        startEvent.onVideoRecord(recordSuccess)

        assertEquals(recordSuccess, recordedEvent)
    }

    @Test
    fun verifyControlEventObjects() {
        val pause = VideoCaptureControlEvent.PauseRecordingEvent
        val resume = VideoCaptureControlEvent.ResumeRecordingEvent
        val stop = VideoCaptureControlEvent.StopRecordingEvent

        assertTrue(pause is VideoCaptureControlEvent)
        assertTrue(resume is VideoCaptureControlEvent)
        assertTrue(stop is VideoCaptureControlEvent)
    }
}
