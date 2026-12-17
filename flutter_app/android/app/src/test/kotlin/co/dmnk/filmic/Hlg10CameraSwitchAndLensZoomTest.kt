package co.dmnk.filmic

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

class Hlg10CameraSwitchAndLensZoomTest {
    @Test
    fun extraRotationCoversPortraitAndLandscapeRearToFrontFlips() {
        val rearSensorDeg = 90
        val frontSensorDeg = 270

        val portraitRear = Hlg10SurfaceRecording.muxerOrientationHint(rearSensorDeg, LensFacingWire.BACK, 0)
        val portraitFront = Hlg10SurfaceRecording.muxerOrientationHint(frontSensorDeg, LensFacingWire.FRONT, 0)
        assertEquals(90, portraitRear)
        assertEquals(270, portraitFront)
        assertEquals(180, Hlg10SurfaceRecording.computeExtraRotationDegrees(portraitRear, portraitFront))
        assertEquals(180, Hlg10SurfaceRecording.computeExtraRotationDegrees(portraitFront, portraitRear))

        val landscapeRear = Hlg10SurfaceRecording.muxerOrientationHint(rearSensorDeg, LensFacingWire.BACK, 90)
        val landscapeFront = Hlg10SurfaceRecording.muxerOrientationHint(frontSensorDeg, LensFacingWire.FRONT, 90)
        assertEquals(180, landscapeRear)
        assertEquals(180, landscapeFront)
        assertEquals(0, Hlg10SurfaceRecording.computeExtraRotationDegrees(landscapeRear, landscapeFront))

        val reversePortraitRear = Hlg10SurfaceRecording.muxerOrientationHint(rearSensorDeg, LensFacingWire.BACK, 180)
        val reversePortraitFront = Hlg10SurfaceRecording.muxerOrientationHint(frontSensorDeg, LensFacingWire.FRONT, 180)
        assertEquals(270, reversePortraitRear)
        assertEquals(90, reversePortraitFront)
        assertEquals(180, Hlg10SurfaceRecording.computeExtraRotationDegrees(reversePortraitRear, reversePortraitFront))

        val quarterTurnFront = Hlg10SurfaceRecording.muxerOrientationHint(0, LensFacingWire.FRONT, 0)
        assertEquals(270, Hlg10SurfaceRecording.computeExtraRotationDegrees(portraitRear, quarterTurnFront))
    }

    @Test
    fun rotationSpansRoundTripAndResolveFrameExactSegments() {
        val spans = listOf(
            Hlg10SurfaceRecording.RotationSpan(startPtsUs = 5_200_000L, extraRotationDegrees = 0),
            Hlg10SurfaceRecording.RotationSpan(startPtsUs = 0L, extraRotationDegrees = 0),
            Hlg10SurfaceRecording.RotationSpan(startPtsUs = 2_400_000L, extraRotationDegrees = 180),
        )
        val encoded = Hlg10SurfaceRecording.serializeRotationSpans(spans)
        assertEquals("0:0,2400000:180,5200000:0", encoded)

        val parsed = Hlg10SurfaceRecording.parseRotationSpans(encoded)
        assertEquals(3, parsed.size)
        assertEquals(0, Hlg10SurfaceRecording.extraRotationAtPtsUs(parsed, 0L))
        assertEquals(0, Hlg10SurfaceRecording.extraRotationAtPtsUs(parsed, 2_399_999L))
        assertEquals(180, Hlg10SurfaceRecording.extraRotationAtPtsUs(parsed, 2_400_000L))
        assertEquals(180, Hlg10SurfaceRecording.extraRotationAtPtsUs(parsed, 4_000_000L))
        assertEquals(0, Hlg10SurfaceRecording.extraRotationAtPtsUs(parsed, 5_200_000L))
        assertEquals(0, Hlg10SurfaceRecording.extraRotationAtPtsUs(parsed, 8_900_000L))
    }

    @Test
    fun parseRotationSpansRejectsMalformedEntries() {
        val parsed = Hlg10SurfaceRecording.parseRotationSpans("0:0, invalid, -5:180, 1000:45, 2000:180")
        assertEquals(
            listOf(
                Hlg10SurfaceRecording.RotationSpan(0L, 0),
                Hlg10SurfaceRecording.RotationSpan(2000L, 180),
            ),
            parsed,
        )
    }

    @Test
    fun sidecarXmpInjectsRotationSpansOnlyWhenNeeded() {
        val baseXmp = """
            <?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
            <x:xmpmeta xmlns:x="adobe:ns:meta/">
              <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
                <rdf:Description rdf:about=""
                    xmlns:filmic="https://filmic.camera/ns/1.0/"
                    filmic:LogSource="hlg10"
                    filmic:BitDepth="10"
                    filmic:Width="1080"
                    filmic:Height="1920"
                    filmic:Fps="30"
                    filmic:RecipeJson="{}"/>
              </rdf:RDF>
            </x:xmpmeta>
            <?xpacket end="w"?>
        """.trimIndent()
        val singleCam = Hlg10SurfaceRecording.injectRotationSpansIntoXmp(
            baseXmp,
            listOf(Hlg10SurfaceRecording.RotationSpan(0L, 0)),
        )
        assertFalse(singleCam.contains(Hlg10SurfaceRecording.XMP_ROTATION_SPANS_ATTR))

        val multiCamSpans = listOf(
            Hlg10SurfaceRecording.RotationSpan(0L, 0),
            Hlg10SurfaceRecording.RotationSpan(3_100_000L, 180),
            Hlg10SurfaceRecording.RotationSpan(6_450_000L, 0),
        )
        val injected = Hlg10SurfaceRecording.injectRotationSpansIntoXmp(baseXmp, multiCamSpans)
        assertTrue(injected.contains("${Hlg10SurfaceRecording.XMP_ROTATION_SPANS_ATTR}=\"0:0,3100000:180,6450000:0\""))
        assertEquals(multiCamSpans, Hlg10SurfaceRecording.extractRotationSpansFromXmp(injected))

        val tempDir = Files.createTempDirectory("filmic_hlg10_switch_test").toFile()
        try {
            val mp4 = tempDir.resolve("clip.mp4").apply { writeBytes(byteArrayOf(0)) }
            tempDir.resolve("clip.xmp").writeText(injected)
            assertEquals(multiCamSpans, Hlg10SurfaceRecording.readRotationSpansFromSidecar(mp4))
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun hlg10OutputRoutesLogicallyAcrossMultiLensRearAndPinsSingleLens() {
        assertNull(ActiveCameraSessionLifecycle.resolveHlg10OutputPhysicalCameraId("2", physicalCameraCount = 4))
        assertEquals("5", ActiveCameraSessionLifecycle.resolveHlg10OutputPhysicalCameraId("5", physicalCameraCount = 1))
        assertNull(ActiveCameraSessionLifecycle.resolveHlg10OutputPhysicalCameraId(null, physicalCameraCount = 0))
    }

    @Test
    fun foldableFrontPostureFiltersInactiveDisplaySensorWhilePreservingRearLenses() {
        val orientations = mapOf("5" to 270, "6" to 0, "2" to 90, "3" to 90, "4" to 90)
        val closedFront = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("5", "6"),
            facing = LensFacingWire.FRONT,
            logicalOrientation = 270,
            orientationForId = orientations::get,
        )
        assertEquals(listOf("5"), closedFront.toList())

        val unfoldedFront = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("5", "6"),
            facing = LensFacingWire.FRONT,
            logicalOrientation = 0,
            orientationForId = orientations::get,
        )
        assertEquals(listOf("6"), unfoldedFront.toList())

        val dualCoverFront = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("5", "8"),
            facing = LensFacingWire.FRONT,
            logicalOrientation = 270,
            orientationForId = mapOf("5" to 270, "8" to 270)::get,
        )
        assertEquals(listOf("5", "8"), dualCoverFront.toList())

        val rearMulti = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("2", "3", "4"),
            facing = LensFacingWire.BACK,
            logicalOrientation = 90,
            orientationForId = orientations::get,
        )
        assertEquals(listOf("2", "3", "4"), rearMulti.toList())
    }

    @Test
    fun foldableFrontPosturePrefersAvailableAndHardwareMatchedInnerSensorOverCompatOrientation() {
        val innerSig = FoldableCameraPostureFilter.PhysicalSignature(
            orientation = 0,
            focalLengthMm = 2.50,
            aperture = 2.0f,
            pixelWidth = 3280,
            pixelHeight = 2464,
        )
        val outerSig = FoldableCameraPostureFilter.PhysicalSignature(
            orientation = 270,
            focalLengthMm = 3.06,
            aperture = 2.2f,
            pixelWidth = 3840,
            pixelHeight = 2464,
        )
        val sigs = mapOf("6" to innerSig, "5" to outerSig)

        // Even when Android compat rewrites logical SENSOR_ORIENTATION to 270° while unfolded,
        // CameraManager's onPhysicalCameraUnavailable("1", "5") selects the inner selfie ("6").
        val byAvailability = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("6", "5"),
            facing = LensFacingWire.FRONT,
            logicalOrientation = 270,
            orientationForId = { sigs[it]?.orientation },
            unavailableIds = setOf("5"),
            logicalSignature = innerSig.copy(orientation = 270),
            signatureForId = sigs::get,
        )
        assertEquals(listOf("6"), byAvailability.toList())

        // Even before AvailabilityCallback fires, live optics/pixel signature (2.50mm, f/2.0, 3280x2464)
        // selects the inner unfolded selfie ("6") instead of outer cover ("5").
        val byHardwareSignature = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("6", "5"),
            facing = LensFacingWire.FRONT,
            logicalOrientation = 270,
            orientationForId = { sigs[it]?.orientation },
            unavailableIds = emptySet(),
            logicalSignature = innerSig.copy(orientation = 270),
            signatureForId = sigs::get,
        )
        assertEquals(listOf("6"), byHardwareSignature.toList())

        // When folded, live signature matches outer cover ("5", 3.06mm, f/2.2, 3840x2464).
        val foldedBySignature = CameraSelector.selectPostureActivePhysicalIds(
            ids = listOf("6", "5"),
            facing = LensFacingWire.FRONT,
            logicalOrientation = 270,
            orientationForId = { sigs[it]?.orientation },
            unavailableIds = setOf("6"),
            logicalSignature = outerSig,
            signatureForId = sigs::get,
        )
        assertEquals(listOf("5"), foldedBySignature.toList())
    }

    @Test
    fun `resolveEffectiveCameraId redirects inactive foldable front sub-camera without double-open`() {
        val innerSpec = PhysicalCameraSpecWire(
            cameraId = "6",
            lensFacing = LensFacingWire.FRONT,
            focalLengthMm = 2.50,
            sensorWidthMm = 4.6,
            sensorHeightMm = 3.45,
            pixelWidth = 3280,
            pixelHeight = 2464,
            equivalentFocalMm = 24.0,
            apertureFNumber = 2.0,
        )
        val redirected = CameraSelector.resolveEffectiveCameraId(
            cameraId = "5",
            openableId = "1",
            facing = LensFacingWire.FRONT,
            logicalBaseSpec = innerSpec.copy(cameraId = "1"),
            physicalCameras = listOf(innerSpec),
        )
        assertEquals("6", redirected)

        // Explicit rear telephoto selection stays untouched even if passed directly.
        val rearWide = innerSpec.copy(cameraId = "2", lensFacing = LensFacingWire.BACK)
        val keptRear = CameraSelector.resolveEffectiveCameraId(
            cameraId = "4",
            openableId = "0",
            facing = LensFacingWire.BACK,
            logicalBaseSpec = rearWide,
            physicalCameras = listOf(rearWide),
        )
        assertEquals("4", keptRear)
    }

    @Test
    fun `computeRelativePreviewRotationDegrees keeps front and back cameras upright across display rotations`() {
        // Unfolded foldable inner front sensor (0° at ROTATION_0) adds display rotation (AOSP spec).
        assertEquals(0, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(0, 0, LensFacingWire.FRONT))
        assertEquals(90, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(0, 90, LensFacingWire.FRONT))
        assertEquals(180, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(0, 180, LensFacingWire.FRONT))
        assertEquals(270, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(0, 270, LensFacingWire.FRONT))

        // Folded cover front sensor (270° at ROTATION_0).
        assertEquals(270, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(270, 0, LensFacingWire.FRONT))
        assertEquals(0, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(270, 90, LensFacingWire.FRONT))

        // Rear camera sensor (90° at ROTATION_0) subtracts display rotation.
        assertEquals(90, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(90, 0, LensFacingWire.BACK))
        assertEquals(0, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(90, 90, LensFacingWire.BACK))
        assertEquals(270, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(90, 180, LensFacingWire.BACK))
        assertEquals(180, HardwareCameraPluginRules.computeRelativePreviewRotationDegrees(90, 270, LensFacingWire.BACK))

        assertTrue(HardwareCameraPluginRules.isQuarterTurnRotated(90))
        assertTrue(HardwareCameraPluginRules.isQuarterTurnRotated(270))
        assertFalse(HardwareCameraPluginRules.isQuarterTurnRotated(0))
        assertFalse(HardwareCameraPluginRules.isQuarterTurnRotated(180))
    }
}
