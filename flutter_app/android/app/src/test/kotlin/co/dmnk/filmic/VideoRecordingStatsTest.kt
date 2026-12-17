package co.dmnk.filmic

import org.junit.Assert.assertEquals
import org.junit.Test

class VideoRecordingStatsTest {
    @Test
    fun stagedFramesTheEncoderNeverSawCountAsDropped() {
        val stats = VideoRecordingSession.RecordingStats()
        repeat(30) { stats.stagedFrames.incrementAndGet() }
        assertEquals(8, stats.replacedFrames(encodedFrames = 22))
    }

    @Test
    fun replacedFramesNeverGoNegative() {
        val stats = VideoRecordingSession.RecordingStats()
        repeat(5) { stats.stagedFrames.incrementAndGet() }
        // Offline development and the fallback poster frame encode without staging.
        assertEquals(0, stats.replacedFrames(encodedFrames = 6))
    }
}
