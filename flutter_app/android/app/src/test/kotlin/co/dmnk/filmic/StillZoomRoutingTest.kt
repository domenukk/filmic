package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Zoom handling of still captures and preview frames around HLG10 Surface recording. */
class StillZoomRoutingTest {
    private val baseZoom = 1.0f
    private val ispCropZoom = 2.04f
    private val switchedAtNanos = 5_000_000_000L
    private val frameIntervalNanos = 33_333_333L

    @Test
    fun stillsKeepTheActiveZoomWithoutSurfaceRecording() {
        assertEquals(
            baseZoom,
            StillRequests.stillZoomRatio(surfaceRecording = false, activeZoomRatio = baseZoom, baseZoomRatio = baseZoom),
        )
    }

    @Test
    fun stillsDuringSurfaceRecordingUseTheUncroppedBaseZoom() {
        // The finishing crops the still to the lens framing; the ISP crop of the recording
        // must not be applied on top of it.
        assertEquals(
            baseZoom,
            StillRequests.stillZoomRatio(
                surfaceRecording = true,
                activeZoomRatio = ispCropZoom,
                baseZoomRatio = baseZoom,
            ),
        )
    }

    @Test
    fun previewFramesAreHeldWhileTheZoomSessionSwitches() {
        assertFalse(
            Hlg10SurfaceRecording.isPreviewFrameAfterSessionSwitch(
                switching = true,
                captureNanos = switchedAtNanos + frameIntervalNanos,
                switchedAtNanos = Long.MIN_VALUE,
            ),
        )
    }

    @Test
    fun framesCapturedBeforeTheSwitchFinishedAreDropped() {
        assertFalse(
            Hlg10SurfaceRecording.isPreviewFrameAfterSessionSwitch(
                switching = false,
                captureNanos = switchedAtNanos - frameIntervalNanos,
                switchedAtNanos = switchedAtNanos,
            ),
        )
        assertTrue(
            Hlg10SurfaceRecording.isPreviewFrameAfterSessionSwitch(
                switching = false,
                captureNanos = switchedAtNanos + frameIntervalNanos,
                switchedAtNanos = switchedAtNanos,
            ),
        )
    }

    @Test
    fun framesFlowWhenNoSwitchHappened() {
        assertTrue(
            Hlg10SurfaceRecording.isPreviewFrameAfterSessionSwitch(
                switching = false,
                captureNanos = 0L,
                switchedAtNanos = Long.MIN_VALUE,
            ),
        )
    }

    @Test
    fun surfaceRecordingNeedsHlg10AndStandardInOneRequest() {
        // Pixel 9 Pro: `availableDynamicRangeProfilesMap = [HLG10, HLG10, 0]`.
        assertFalse(Hlg10SurfaceRecording.hlg10CombinesWithStandard(setOf(hlg10Profile), standardProfile))
        assertTrue(
            Hlg10SurfaceRecording.hlg10CombinesWithStandard(setOf(hlg10Profile, standardProfile), standardProfile),
        )
        // An empty constraint set means the profile combines with any other.
        assertTrue(Hlg10SurfaceRecording.hlg10CombinesWithStandard(emptySet(), standardProfile))
    }

    @Test
    fun nativeTonemapModeAvoidsManualContrastCurveOnRepeatingPreviewAndStillJpeg() {
        val deviceModes = intArrayOf(
            CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE,
            CameraMetadata.TONEMAP_MODE_FAST,
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_FAST,
            StillRequests.selectPreferredTonemapMode(deviceModes, preferHighQuality = false),
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
            StillRequests.selectPreferredTonemapMode(deviceModes, preferHighQuality = true),
        )
        assertNull(
            StillRequests.selectPreferredTonemapMode(
                intArrayOf(CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE),
                preferHighQuality = false,
            ),
        )
    }

    private companion object {
        /** `DynamicRangeProfiles.STANDARD` / `HLG10`. */
        const val standardProfile = 1L
        const val hlg10Profile = 2L
    }
}
