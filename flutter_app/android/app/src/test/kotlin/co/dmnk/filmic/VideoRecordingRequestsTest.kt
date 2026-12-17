package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VideoRecordingRequestsTest {
    private val stabilizationOff = 0
    private val stabilizationOn = 1
    private val previewStabilization = 2

    @Test
    fun prefersExactFixedFpsRange() {
        val ranges = listOf(15 to 30, 30 to 30, 24 to 24, 30 to 60)
        assertEquals(1, VideoRecordingRequests.selectFpsRangeIndex(ranges, 30))
        assertEquals(2, VideoRecordingRequests.selectFpsRangeIndex(ranges, 24))
    }

    @Test
    fun fallsBackToRangeEndingAtFpsWithHighestFloor() {
        val ranges = listOf(7 to 30, 15 to 30, 30 to 60)
        assertEquals(1, VideoRecordingRequests.selectFpsRangeIndex(ranges, 30))
    }

    @Test
    fun keepsHalDefaultWhenNoRangeReachesFps() {
        assertNull(VideoRecordingRequests.selectFpsRangeIndex(listOf(15 to 30), 60))
        assertNull(VideoRecordingRequests.selectFpsRangeIndex(emptyList(), 30))
    }

    @Test
    fun picksPreviewStabilizationOnApi33Plus() {
        val modes = listOf(stabilizationOff, stabilizationOn, previewStabilization)
        assertEquals(previewStabilization, VideoRecordingRequests.selectVideoStabilizationMode(modes, 33))
        assertEquals(previewStabilization, VideoRecordingRequests.selectVideoStabilizationMode(modes, 35))
    }

    @Test
    fun fallsBackToClassicEisBelowApi33OrWhenPreviewModeMissing() {
        val all = listOf(stabilizationOff, stabilizationOn, previewStabilization)
        assertEquals(stabilizationOn, VideoRecordingRequests.selectVideoStabilizationMode(all, 32))
        assertEquals(
            stabilizationOn,
            VideoRecordingRequests.selectVideoStabilizationMode(listOf(stabilizationOff, stabilizationOn), 34),
        )
    }

    @Test
    fun noStabilizationWhenUnsupported() {
        assertNull(VideoRecordingRequests.selectVideoStabilizationMode(listOf(stabilizationOff), 34))
        assertNull(VideoRecordingRequests.selectVideoStabilizationMode(emptyList(), 34))
    }

    @Test
    fun selectsOffThenMinimalNoiseReductionFor10BitLogVideo() {
        val fullCaps = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                fullCaps,
                VideoRecordingNoiseProfile.LOG_10BIT,
            ),
        )

        val minimalOnly = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                minimalOnly,
                VideoRecordingNoiseProfile.LOG_10BIT,
            ),
        )

        val fastAndHqOnly = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
        )
        assertNull(
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                fastAndHqOnly,
                VideoRecordingNoiseProfile.LOG_10BIT,
            ),
        )
        assertNull(
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                null,
                VideoRecordingNoiseProfile.LOG_10BIT,
            ),
        )
    }

    @Test
    fun selectsMinimalThenOffThenFastNoiseReductionForSdrVideo() {
        val fullCaps = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                fullCaps,
                VideoRecordingNoiseProfile.SDR,
            ),
        )

        val offAndFast = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                offAndFast,
                VideoRecordingNoiseProfile.SDR,
            ),
        )

        val fastOnly = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                fastOnly,
                VideoRecordingNoiseProfile.SDR,
            ),
        )

        assertNull(
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                intArrayOf(CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY),
                VideoRecordingNoiseProfile.SDR,
            ),
        )
        assertNull(
            VideoRecordingRequests.selectVideoNoiseReductionMode(
                intArrayOf(),
                VideoRecordingNoiseProfile.SDR,
            ),
        )
    }

    @Test
    fun recordingControlStateTracksLifecycleAcrossSdrAndHlg10() {
        val state = VideoRecordingControlState()
        assertFalse(state.isRecordingActive)
        assertNull(state.stabilizationMode)
        assertNull(state.lockedExposureTimeNs)

        state.attachHlg10Surface(
            fps = 24,
            stabilizationMode = VideoStabilizationModeWire.OPTICAL,
            lockedExposureTimeNs = 20_833_333L,
        )
        assertTrue(state.isRecordingActive)
        assertEquals(24, state.targetFps)
        assertEquals(VideoStabilizationModeWire.OPTICAL, state.stabilizationMode)
        assertEquals(20_833_333L, state.lockedExposureTimeNs)

        state.startSdrRecording(
            fps = 30,
            stabilizationMode = VideoStabilizationModeWire.ELECTRONIC,
            lockedExposureTimeNs = null,
        )
        assertEquals(30, state.targetFps)
        assertEquals(VideoStabilizationModeWire.ELECTRONIC, state.stabilizationMode)
        assertNull(state.lockedExposureTimeNs)

        state.reset()
        assertFalse(state.isRecordingActive)
        assertNull(state.stabilizationMode)
        assertNull(state.lockedExposureTimeNs)
    }

    @Test
    fun mergeRecipeJsonWithMapPreservesExistingFieldsAndAppliesOverrides() {
        val baseJson = """{"film_stock":"Golden200","grain_amount":0.25,"contrast":1.08}"""
        val merged = VideoClipDeveloper.mergeRecipeJsonWithMap(
            recipeJson = baseJson,
            recipe = mapOf("exposure_compensation" to 0.5, "grain_amount" to 0.35),
        )
        assertEquals(
            VideoArtifactBuilder.mergeRecipeJsonWithMap(
                recipeJson = baseJson,
                recipe = mapOf("exposure_compensation" to 0.5, "grain_amount" to 0.35),
            ),
            merged,
        )
        assertTrue(merged.contains("\"film_stock\":\"Golden200\""))
        assertTrue(merged.contains("\"exposure_compensation\":0.5"))
        assertTrue(merged.contains("\"grain_amount\":0.35"))

        val fallbackMerged = VideoClipDeveloper.mergeRecipeJsonWithMap(
            recipeJson = "   ",
            recipe = null,
        )
        assertEquals("{}", fallbackMerged)
    }

    @Test
    fun mergeRecipeJsonWithMapHandlesRfc8259EscapesControlCharsTypedArraysAndStockFallback() {
        val escapedBase = """{"note\n\"\\\u0041":"old","slash\/key":"v1"}"""
        val merged = VideoArtifactBuilder.mergeRecipeJsonWithMap(
            recipeJson = escapedBase,
            recipe = mapOf(
                "note\n\"\\A" to "ctrl:\u0000\u0007\u001F\b\u000C\n\r\t",
                "doubles" to doubleArrayOf(1.25, Double.NaN, Double.POSITIVE_INFINITY),
                "floats" to floatArrayOf(0.5f, Float.NEGATIVE_INFINITY),
                "ints" to intArrayOf(1, -2, 3),
                "longs" to longArrayOf(10L, 20L),
                "bools" to booleanArrayOf(true, false),
                "tags" to arrayOf("p3", "log"),
            ),
            fallbackStockName = "Golden200",
        )
        assertTrue(merged.contains(""""note\n\"\\A":"ctrl:\u0000\u0007\u001f\b\f\n\r\t""""))
        assertFalse(merged.contains(""""old""""))
        assertTrue(merged.contains(""""slash/key":"v1""""))
        assertTrue(merged.contains(""""doubles":[1.25,0,0]"""))
        assertTrue(merged.contains(""""floats":[0.5,0]"""))
        assertTrue(merged.contains(""""ints":[1,-2,3]"""))
        assertTrue(merged.contains(""""longs":[10,20]"""))
        assertTrue(merged.contains(""""bools":[true,false]"""))
        assertTrue(merged.contains(""""tags":["p3","log"]"""))
        assertTrue(merged.contains(""""film_stock":"Golden200""""))

        // Existing non-blank film_stock is preserved over fallbackStockName.
        val keptExistingStock = VideoArtifactBuilder.mergeRecipeJsonWithMap(
            recipeJson = """{"film_stock":"Mono400","contrast":1.1}""",
            recipe = mapOf("exposure_compensation" to 0.25),
            fallbackStockName = "Golden200",
        )
        assertTrue(keptExistingStock.contains(""""film_stock":"Mono400""""))
        assertFalse(keptExistingStock.contains("Golden200"))

        // Effective recipe JSON is idempotent when re-merged for sidecar comparison/writing.
        val remerged = VideoClipDeveloper.mergeRecipeJsonWithMap(
            recipeJson = merged,
            recipe = null,
            fallbackStockName = "Golden200",
        )
        assertEquals(merged, remerged)
    }

    @Test
    fun previewRequestNoiseProfileRoutesHlg10SurfaceToLog10BitAndSdrToSdr() {
        val fullCaps = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
        )
        val logProfile = ActiveCameraPreviewRequests.resolveRecordingNoiseProfile(
            hasHardwareLogRecordingSurface = true,
        )
        assertEquals(VideoRecordingNoiseProfile.LOG_10BIT, logProfile)
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
            VideoRecordingRequests.selectVideoNoiseReductionMode(fullCaps, logProfile),
        )

        val sdrProfile = ActiveCameraPreviewRequests.resolveRecordingNoiseProfile(
            hasHardwareLogRecordingSurface = false,
        )
        assertEquals(VideoRecordingNoiseProfile.SDR, sdrProfile)
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_MINIMAL,
            VideoRecordingRequests.selectVideoNoiseReductionMode(fullCaps, sdrProfile),
        )
    }

    @Test
    fun parseRecipeGradeParamsAndScopedNativeVideoRecipeAlwaysClearThreadOverride() {
        val parseCalls = mutableListOf<String>()
        val parsed = VideoArtifactBuilder.parseRecipeGradeParams(
            recipeJson = """{"film_stock":"Golden200"}""",
            recipeMap = mapOf("exposure_compensation" to 0.75),
            nativeParse = { json ->
                parseCalls += json
                if (json.isNotEmpty()) floatArrayOf(0.75f, 1.1f, 0.1f, -0.05f, 1.05f, 0.2f, 0.05f, 0.3f) else null
            },
        )
        assertEquals(0.75f, parsed.exposureEv, 1e-6f)
        assertEquals(0.3f, parsed.grainAmount, 1e-6f)
        assertEquals(2, parseCalls.size)
        assertTrue(parseCalls[0].contains(""""exposure_compensation":0.75"""))
        assertEquals("", parseCalls[1])

        // parseRecipeGradeParams must still clear THREAD_VIDEO_RECIPE_OVERRIDE when nativeParse throws.
        val failingCalls = mutableListOf<String>()
        var parseThrew = false
        try {
            VideoArtifactBuilder.parseRecipeGradeParams(
                recipeJson = """{"film_stock":"Mono400"}""",
                nativeParse = { json ->
                    failingCalls += json
                    if (json.isNotEmpty()) throw IllegalStateException("simulated native parse failure")
                    null
                },
            )
        } catch (_: IllegalStateException) {
            parseThrew = true
        }
        assertTrue(parseThrew)
        assertEquals(listOf("""{"film_stock":"Mono400"}""", ""), failingCalls)

        // withScopedNativeVideoRecipe binds before block and clears in finally (normal + exception).
        val scopedCalls = mutableListOf<String>()
        val result = VideoArtifactBuilder.withScopedNativeVideoRecipe(
            recipeJson = """{"film_stock":"Golden200"}""",
            enabled = true,
            syncNative = { scopedCalls += it },
        ) {
            assertEquals(listOf("""{"film_stock":"Golden200"}"""), scopedCalls)
            42
        }
        assertEquals(42, result)
        assertEquals(listOf("""{"film_stock":"Golden200"}""", ""), scopedCalls)

        val exceptionCalls = mutableListOf<String>()
        var blockThrew = false
        try {
            VideoArtifactBuilder.withScopedNativeVideoRecipe(
                recipeJson = """{"film_stock":"Chrome64"}""",
                enabled = true,
                syncNative = { exceptionCalls += it },
            ) {
                throw IllegalArgumentException("simulated decode abort")
            }
        } catch (_: IllegalArgumentException) {
            blockThrew = true
        }
        assertTrue(blockThrew)
        assertEquals(listOf("""{"film_stock":"Chrome64"}""", ""), exceptionCalls)

        // Disabled or blank recipes must not invoke native sync at all.
        val skippedCalls = mutableListOf<String>()
        VideoArtifactBuilder.withScopedNativeVideoRecipe(
            recipeJson = """{"film_stock":"Golden200"}""",
            enabled = false,
            syncNative = { skippedCalls += it },
        ) {}
        VideoArtifactBuilder.withScopedNativeVideoRecipe(
            recipeJson = "   ",
            enabled = true,
            syncNative = { skippedCalls += it },
        ) {}
        assertTrue(skippedCalls.isEmpty())
    }
}
