package co.dmnk.filmic

import android.Manifest
import android.content.pm.PackageManager
import android.hardware.camera2.CameraMetadata
import android.media.MediaCodecInfo
import android.media.MediaFormat
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.OutputStream
import java.nio.file.Files
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

class CameraReleaseReadinessTest {
    @Test
    fun locationPermissionRequestCodeIsDistinctFromCameraAndAudioRequestCodes() {
        assertNotEquals(
            FilmicPermissionCoordinator.CAMERA_PERMISSION_REQUEST_CODE,
            FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
        )
        assertNotEquals(
            FilmicPermissionCoordinator.AUDIO_PERMISSION_REQUEST_CODE,
            FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
        )
        assertNotEquals(
            FilmicPermissionCoordinator.NOTIFICATION_PERMISSION_REQUEST_CODE,
            FilmicPermissionCoordinator.CAMERA_PERMISSION_REQUEST_CODE,
        )
        assertNotEquals(
            FilmicPermissionCoordinator.NOTIFICATION_PERMISSION_REQUEST_CODE,
            FilmicPermissionCoordinator.AUDIO_PERMISSION_REQUEST_CODE,
        )
        assertNotEquals(
            FilmicPermissionCoordinator.NOTIFICATION_PERMISSION_REQUEST_CODE,
            FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
        )
        assertEquals("openAppSettings", CameraMethod.OPEN_APP_SETTINGS)
        assertFalse(FilmicPermissionCoordinator.openAppSettings(null))
        val coordinator = FilmicPermissionCoordinator(
            checkGranted = { false },
            requestOnUiThread = { _, _ -> },
        )
        assertFalse(
            coordinator.onRequestPermissionsResult(
                FilmicGpsLocationTracker.LOCATION_PERMISSION_REQUEST_CODE,
                intArrayOf(PackageManager.PERMISSION_GRANTED),
            ),
        )
    }

    @Test
    fun explicitGpsRequestMayRepromptWhilePassiveStartPromptsAtMostOnce() {
        assertTrue(
            FilmicGpsLocationTracker.shouldPromptForLocation(
                hasPromptedOnce = false,
                isExplicitUserRequest = false,
            ),
        )
        assertFalse(
            FilmicGpsLocationTracker.shouldPromptForLocation(
                hasPromptedOnce = true,
                isExplicitUserRequest = false,
            ),
        )
        assertTrue(
            FilmicGpsLocationTracker.shouldPromptForLocation(
                hasPromptedOnce = false,
                isExplicitUserRequest = true,
            ),
        )
        assertTrue(
            FilmicGpsLocationTracker.shouldPromptForLocation(
                hasPromptedOnce = true,
                isExplicitUserRequest = true,
            ),
        )
    }
    @Test
    fun cameraPermissionRequestsCameraOnlyAndContinuesWhenGranted() {
        val requested = mutableListOf<Pair<String, Int>>()
        var cameraGranted = false
        val coordinator = FilmicPermissionCoordinator(
            checkGranted = { perm -> perm == Manifest.permission.CAMERA && cameraGranted },
            requestOnUiThread = { perm, code -> requested.add(perm to code) },
        )

        val outcomes = mutableListOf<Boolean>()
        coordinator.whenCameraDecided { outcomes.add(it) }
        coordinator.whenCameraDecided { outcomes.add(it) }

        assertEquals(
            listOf(Manifest.permission.CAMERA to FilmicPermissionCoordinator.CAMERA_PERMISSION_REQUEST_CODE),
            requested,
        )
        assertTrue(outcomes.isEmpty())

        cameraGranted = true
        val handled = coordinator.onRequestPermissionsResult(
            FilmicPermissionCoordinator.CAMERA_PERMISSION_REQUEST_CODE,
            intArrayOf(PackageManager.PERMISSION_GRANTED),
        )
        assertTrue(handled)
        assertEquals(listOf(true, true), outcomes)
    }

    @Test
    fun microphonePermissionDeferredUntilVideoAndFallsBackCleanlyWhenDenied() {
        val requested = mutableListOf<Pair<String, Int>>()
        val coordinator = FilmicPermissionCoordinator(
            checkGranted = { false },
            requestOnUiThread = { perm, code -> requested.add(perm to code) },
        )

        var audioOutcome: Boolean? = null
        coordinator.whenMicrophoneDecided { audioOutcome = it }
        assertEquals(
            listOf(Manifest.permission.RECORD_AUDIO to FilmicPermissionCoordinator.AUDIO_PERMISSION_REQUEST_CODE),
            requested,
        )

        val handled = coordinator.onRequestPermissionsResult(
            FilmicPermissionCoordinator.AUDIO_PERMISSION_REQUEST_CODE,
            intArrayOf(PackageManager.PERMISSION_DENIED),
        )
        assertTrue(handled)
        assertEquals(false, audioOutcome)
    }

    @Test
    fun completePendingWithDenialFlushesInFlightCallbacksOnDispose() {
        val coordinator = FilmicPermissionCoordinator(
            checkGranted = { false },
            requestOnUiThread = { _, _ -> },
        )
        var camResult: Boolean? = null
        var audResult: Boolean? = null
        coordinator.whenCameraDecided { camResult = it }
        coordinator.whenMicrophoneDecided { audResult = it }

        coordinator.completePendingWithDenial()

        assertEquals(false, camResult)
        assertEquals(false, audResult)
        assertFalse(coordinator.onRequestPermissionsResult(9999, intArrayOf()))
    }

    @Test
    fun videoColorMetadataTagsCpuFallbackAsHonest8BitBt709AndHardwareHlg10SurfaceAsBt2020Main10() {
        val sdr = VideoFrameEncoder.resolveColorMetadata(record10BitLog = false, logSource = LogSourceWire.NONE.wire)
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, sdr.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, sdr.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, sdr.colorRange)
        assertNull(sdr.hevcProfileOrNull)

        val hwHlg10 = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = true,
            logSource = LogSourceWire.HLG10.wire,
            isHardwareSurface = true,
        )
        assertEquals(MediaFormat.COLOR_STANDARD_BT2020, hwHlg10.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_HLG, hwHlg10.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, hwHlg10.colorRange)
        assertEquals(MediaCodecInfo.CodecProfileLevel.HEVCProfileMain10, hwHlg10.hevcProfileOrNull)

        val cpuHlg10 = VideoFrameEncoder.resolveColorMetadata(
            record10BitLog = true,
            logSource = LogSourceWire.HLG10.wire,
            isHardwareSurface = false,
        )
        assertEquals(MediaFormat.COLOR_STANDARD_BT709, cpuHlg10.colorStandard)
        assertEquals(MediaFormat.COLOR_TRANSFER_SDR_VIDEO, cpuHlg10.colorTransfer)
        assertEquals(MediaFormat.COLOR_RANGE_LIMITED, cpuHlg10.colorRange)
        assertNull(cpuHlg10.hevcProfileOrNull)
    }

    @Test
    fun boundedAutoExposureClampsLowLightAndReleasesWhenSceneBrightens() {
        val sensorMinExpNs = 100_000L
        val sensorMaxExpNs = 500_000_000L
        val sensorMinIso = 50
        val sensorMaxIso = 6400
        val maxIsoLimit = 800
        val maxExpNsLimit = 8_000_000L // 1/125s slowest shutter

        // 1. Low light: hardware AE metered 1/15s (66_666_667ns) @ ISO 3200.
        // Both limits are exceeded, so bounded AE clamps to 1/125s @ ISO 800.
        val clampedLowLight = CameraSessionConfigurer.resolveBoundedAutoExposureBounds(
            meteredExposureTimeNs = 66_666_667L,
            meteredIso = 3200,
            sensorMinExpNs = sensorMinExpNs,
            sensorMaxExpNs = sensorMaxExpNs,
            sensorMinIso = sensorMinIso,
            sensorMaxIso = sensorMaxIso,
            minExposureTimeNs = 0L,
            maxExposureTimeNs = maxExpNsLimit,
            minIso = 0,
            maxIso = maxIsoLimit,
            forceResolve = false,
        )
        assertNotNull(clampedLowLight)
        assertEquals(maxExpNsLimit to maxIsoLimit, clampedLowLight)

        // 2. Scene brightens moderately while clamped at 1/125s @ ISO 800:
        // measured Y luma rises from target 112.0 to 179.2 -> unconstrained hardware AE
        // (with 1/60s handheld knee) would pick ~1/60s @ ISO 240, which still violates the
        // 1/125s shutter guardrail, so resolveBoundedAutoExposureBounds keeps clamping shutter
        // to 1/125s while lowering bounded ISO from 800 down to 500.
        val moderateBrightMeter = CameraSessionConfigurer.estimateSceneMeteredExposureFromLuma(
            appliedExposureTimeNs = maxExpNsLimit,
            appliedIso = maxIsoLimit,
            measuredLumaY = 179.2,
            targetLumaY = 112.0,
            sensorMinExpNs = sensorMinExpNs,
            sensorMaxExpNs = sensorMaxExpNs,
            sensorMinIso = sensorMinIso,
            sensorMaxIso = sensorMaxIso,
        )
        val moderateClamped = CameraSessionConfigurer.resolveBoundedAutoExposureBounds(
            meteredExposureTimeNs = moderateBrightMeter.first,
            meteredIso = moderateBrightMeter.second,
            sensorMinExpNs = sensorMinExpNs,
            sensorMaxExpNs = sensorMaxExpNs,
            sensorMinIso = sensorMinIso,
            sensorMaxIso = sensorMaxIso,
            minExposureTimeNs = 0L,
            maxExposureTimeNs = maxExpNsLimit,
            minIso = 0,
            maxIso = maxIsoLimit,
            forceResolve = false,
        )
        assertNotNull(moderateClamped)
        assertEquals(maxExpNsLimit to 500, moderateClamped)

        // 3. Scene brightens into safe outdoor daylight: from 1/125s @ ISO 50, measured Y luma
        // hits 224.0 (2x target 112.0) -> unconstrained scene metering is 1/250s (4_000_000ns) @ ISO 50,
        // which is strictly inside both maxExposureTimeNs (8_000_000ns) and maxIso (800).
        // resolveBoundedAutoExposureBounds(..., forceResolve = false) returns null so the session
        // automatically releases CONTROL_AE_MODE_OFF and restores hardware CONTROL_AE_MODE_ON!
        val brightSafeMeter = CameraSessionConfigurer.estimateSceneMeteredExposureFromLuma(
            appliedExposureTimeNs = maxExpNsLimit,
            appliedIso = 50,
            measuredLumaY = 224.0,
            targetLumaY = 112.0,
            sensorMinExpNs = sensorMinExpNs,
            sensorMaxExpNs = sensorMaxExpNs,
            sensorMinIso = sensorMinIso,
            sensorMaxIso = sensorMaxIso,
        )
        assertEquals(4_000_000L, brightSafeMeter.first)
        assertEquals(50, brightSafeMeter.second)

        val released = CameraSessionConfigurer.resolveBoundedAutoExposureBounds(
            meteredExposureTimeNs = brightSafeMeter.first,
            meteredIso = brightSafeMeter.second,
            sensorMinExpNs = sensorMinExpNs,
            sensorMaxExpNs = sensorMaxExpNs,
            sensorMinIso = sensorMinIso,
            sensorMaxIso = sensorMaxIso,
            minExposureTimeNs = 0L,
            maxExposureTimeNs = maxExpNsLimit,
            minIso = 0,
            maxIso = maxIsoLimit,
            forceResolve = false,
        )
        assertNull(released)
    }

    @Test
    fun resolveAutoExposureLimitExposureNanosEnforcesReciprocalAndShutterSeconds() {
        // 1. 1/f reciprocal shutter at 50mm with 1.5x safety factor -> 1/75s = 13_333_333ns,
        // tightening slowestShutterSeconds = 1/30s (33_333_333ns); fastest = 1/4000s = 250_000ns.
        val reciprocal50Mm = HardwareCameraPluginRules.resolveAutoExposureLimitExposureNanos(
            minExposureTimeNs = 0L,
            maxExposureTimeNs = 0L,
            slowestShutterSeconds = 1.0 / 30.0,
            fastestShutterSeconds = 1.0 / 4000.0,
            enforceReciprocalShutter = true,
            reciprocalSafetyFactor = 1.5,
            effectiveFocalLengthMm = 50.0,
        )
        assertEquals(250_000L to 13_333_333L, reciprocal50Mm)

        // 2. When explicit maxExposureTimeNs (1/250s = 4_000_000ns) is already faster than 1/f (20_000_000ns),
        // min(maxExpNs, reciprocalNs) preserves the tighter 4_000_000ns bound.
        val tighterExplicit = HardwareCameraPluginRules.resolveAutoExposureLimitExposureNanos(
            minExposureTimeNs = 125_000L,
            maxExposureTimeNs = 4_000_000L,
            slowestShutterSeconds = 0.0,
            fastestShutterSeconds = 0.0,
            enforceReciprocalShutter = true,
            reciprocalSafetyFactor = 1.0,
            effectiveFocalLengthMm = 50.0,
        )
        assertEquals(125_000L to 4_000_000L, tighterExplicit)

        // 3. Disabled/reset guardrails stay at 0ns even when focal length is reported.
        val disabledReset = HardwareCameraPluginRules.resolveAutoExposureLimitExposureNanos(
            minExposureTimeNs = 0L,
            maxExposureTimeNs = 0L,
            slowestShutterSeconds = 0.0,
            fastestShutterSeconds = 0.0,
            enforceReciprocalShutter = false,
            reciprocalSafetyFactor = 1.0,
            effectiveFocalLengthMm = 50.0,
        )
        assertEquals(0L to 0L, disabledReset)
    }

    @Test
    fun resolveHardwareKeyActionHandlesVolumeCameraAndFocusKeysWithZeroRepeat() {
        for (keyCode in listOf(
            android.view.KeyEvent.KEYCODE_VOLUME_UP,
            android.view.KeyEvent.KEYCODE_VOLUME_DOWN,
            android.view.KeyEvent.KEYCODE_CAMERA,
        )) {
            assertEquals(
                HardwareKeyDecision(
                    consumed = true,
                    dispatchAction = HardwareShutterActionWire.TRIGGER_SHUTTER,
                ),
                HardwareCameraPluginRules.resolveHardwareKeyAction(
                    keyCode = keyCode,
                    action = android.view.KeyEvent.ACTION_DOWN,
                    repeatCount = 0,
                    enabled = true,
                ),
            )
            // Key repeat and ACTION_UP are consumed (returning null action to avoid duplicate shots)
            assertEquals(
                HardwareKeyDecision(consumed = true, dispatchAction = null),
                HardwareCameraPluginRules.resolveHardwareKeyAction(
                    keyCode = keyCode,
                    action = android.view.KeyEvent.ACTION_DOWN,
                    repeatCount = 2,
                    enabled = true,
                ),
            )
            assertEquals(
                HardwareKeyDecision(consumed = true, dispatchAction = null),
                HardwareCameraPluginRules.resolveHardwareKeyAction(
                    keyCode = keyCode,
                    action = android.view.KeyEvent.ACTION_UP,
                    repeatCount = 0,
                    enabled = true,
                ),
            )
            // Outside Viewfinder (enabled = false), volume keys pass through to OS audio controls
            assertEquals(
                HardwareKeyDecision(consumed = false, dispatchAction = null),
                HardwareCameraPluginRules.resolveHardwareKeyAction(
                    keyCode = keyCode,
                    action = android.view.KeyEvent.ACTION_DOWN,
                    repeatCount = 0,
                    enabled = false,
                ),
            )
        }

        assertEquals(
            HardwareKeyDecision(
                consumed = true,
                dispatchAction = HardwareShutterActionWire.HALF_PRESS_FOCUS,
            ),
            HardwareCameraPluginRules.resolveHardwareKeyAction(
                keyCode = android.view.KeyEvent.KEYCODE_FOCUS,
                action = android.view.KeyEvent.ACTION_DOWN,
                repeatCount = 0,
                enabled = true,
            ),
        )
        assertEquals(
            HardwareKeyDecision(consumed = false, dispatchAction = null),
            HardwareCameraPluginRules.resolveHardwareKeyAction(
                keyCode = android.view.KeyEvent.KEYCODE_BACK,
                action = android.view.KeyEvent.ACTION_DOWN,
                repeatCount = 0,
                enabled = true,
            ),
        )
    }

    @Test
    fun selfHealBacksOffExponentiallyAndSurfacesPersistentFailures() {
        assertEquals(350L, HardwareCameraPluginRules.selfHealRetryIntervalMs(0))
        assertEquals(700L, HardwareCameraPluginRules.selfHealRetryIntervalMs(1))
        assertEquals(1_400L, HardwareCameraPluginRules.selfHealRetryIntervalMs(2))
        assertEquals(2_800L, HardwareCameraPluginRules.selfHealRetryIntervalMs(3))
        // Capped: never waits longer than 2.8 s between attempts.
        assertEquals(2_800L, HardwareCameraPluginRules.selfHealRetryIntervalMs(50))
        assertEquals(350L, HardwareCameraPluginRules.selfHealRetryIntervalMs(-1))

        // A one-off HAL hiccup is retried silently; a persistent failure is reported to Dart
        // instead of leaving the viewfinder frozen with endless background retries.
        for (failures in 0 until HardwareCameraPluginRules.MAX_SELF_HEAL_FAILURES) {
            assertFalse(HardwareCameraPluginRules.shouldSurfaceSelfHealFailure(failures))
        }
        assertTrue(
            HardwareCameraPluginRules.shouldSurfaceSelfHealFailure(HardwareCameraPluginRules.MAX_SELF_HEAL_FAILURES),
        )
    }

    @Test
    fun adbTetherSecurityGatesPeerUidAndMethodAllowlist() {
        assertTrue(AdbTetherCameraServer.isAuthorizedPeerUid(android.os.Process.SHELL_UID))
        assertTrue(AdbTetherCameraServer.isAuthorizedPeerUid(android.os.Process.ROOT_UID))
        assertFalse(AdbTetherCameraServer.isAuthorizedPeerUid(android.os.Process.SYSTEM_UID))
        assertFalse(AdbTetherCameraServer.isAuthorizedPeerUid(10_000))
        assertFalse(AdbTetherCameraServer.isAuthorizedPeerUid(10_231))
        assertFalse(AdbTetherCameraServer.isAuthorizedPeerUid(-1))
        assertFalse(AdbTetherCameraServer.isRequestedByIntent(null))

        assertTrue(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.PROBE_CAPABILITIES))
        assertTrue(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.CAPTURE_STILL_PHOTO))
        assertTrue(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.SET_FOCUS_METERING_POINT))
        assertTrue(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.SET_EXPOSURE_BIAS))
        assertFalse(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.DELETE_FROM_SYSTEM_LIBRARY))
        assertFalse(AdbTetherCameraServer.ALLOWED_METHODS.contains(CameraMethod.SAVE_TO_SYSTEM_LIBRARY))

        val stagedMap = mapOf(
            CameraKey.WIDTH to TETHER_TEST_W,
            CameraKey.HEIGHT to TETHER_TEST_H,
            CameraKey.RGB_BYTES to ByteArray(0),
            CameraKey.CAMERA_ID to "0",
        )
        val populated = AdbTetherCameraServer.materializePreviewRgbMap(stagedMap) { dst, w, h ->
            assertEquals(TETHER_TEST_W, w)
            assertEquals(TETHER_TEST_H, h)
            dst.fill(TETHER_TEST_PIXEL_VAL)
            true
        } as Map<*, *>
        val rgbOut = populated[CameraKey.RGB_BYTES] as ByteArray
        assertEquals(TETHER_TEST_W * TETHER_TEST_H * TETHER_RGB_CHANNELS, rgbOut.size)
        assertEquals(TETHER_TEST_PIXEL_VAL, rgbOut.first())
        assertEquals("0", populated[CameraKey.CAMERA_ID])

        assertNull(
            AdbTetherCameraServer.materializePreviewRgbMap(
                mapOf(CameraKey.WIDTH to TETHER_OVERSIZED_DIM, CameraKey.HEIGHT to TETHER_OVERSIZED_DIM, CameraKey.RGB_BYTES to ByteArray(0)),
            ) { _, _, _ -> true },
        )
        assertNull(
            AdbTetherCameraServer.materializePreviewRgbMap(stagedMap) { _, _, _ -> false },
        )
    }

    @Test
    fun resolveExposureCompensationIndexHandlesLogicalSubCameraRangeAndNonFiniteGuards() {
        val thirdStop = 1.0 / 3.0
        assertEquals(
            -1,
            ActiveCameraSession.resolveExposureCompensationIndex(
                evStops = -0.33,
                stepEv = thirdStop,
                lowerIndex = -12,
                upperIndex = 12,
            ),
        )
        assertEquals(
            4,
            ActiveCameraSession.resolveExposureCompensationIndex(
                evStops = 1.33,
                stepEv = thirdStop,
                lowerIndex = -12,
                upperIndex = 12,
            ),
        )
        assertEquals(
            -6,
            ActiveCameraSession.resolveExposureCompensationIndex(
                evStops = -4.0,
                stepEv = 0.5,
                lowerIndex = -6,
                upperIndex = 6,
            ),
        )
        assertEquals(
            null,
            ActiveCameraSession.resolveExposureCompensationIndex(
                evStops = Double.NaN,
                stepEv = thirdStop,
                lowerIndex = -12,
                upperIndex = 12,
            ),
        )
        assertEquals(
            null,
            ActiveCameraSession.resolveExposureCompensationIndex(
                evStops = 1.0,
                stepEv = 0.0,
                lowerIndex = -12,
                upperIndex = 12,
            ),
        )
        assertEquals(
            null,
            ActiveCameraSession.resolveExposureCompensationIndex(
                evStops = 1.0,
                stepEv = thirdStop,
                lowerIndex = null,
                upperIndex = null,
            ),
        )
    }

    @Test
    fun transientScreenOffCameraErrorsDeferWithoutMaskingTrueHardwareOrPolicyFailures() {
        // Screen Dozing / non-interactive: camera open/disconnect is always transient.
        assertTrue(
            HardwareCameraPluginRules.isTransientScreenOffCameraError(
                isScreenInteractive = false,
                activityStopped = false,
                isPolicyCameraDisabled = false,
                errorMessage = "camera 0 error 3",
            ),
        )
        // Brief showWhenLocked wake window where ERROR_CAMERA_DISABLED (3) fires without MDM policy block.
        assertTrue(
            HardwareCameraPluginRules.isTransientScreenOffCameraError(
                isScreenInteractive = true,
                activityStopped = false,
                isPolicyCameraDisabled = false,
                errorMessage = "camera 0 error 3",
            ),
        )
        // Enterprise MDM policy disabling camera must surface as a real error, never suppressed.
        assertFalse(
            HardwareCameraPluginRules.isTransientScreenOffCameraError(
                isScreenInteractive = true,
                activityStopped = false,
                isPolicyCameraDisabled = true,
                errorMessage = "camera 0 error 3",
            ),
        )
        // Real hardware/in-use errors while interactive must still surface immediately.
        assertFalse(
            HardwareCameraPluginRules.isTransientScreenOffCameraError(
                isScreenInteractive = true,
                activityStopped = false,
                isPolicyCameraDisabled = false,
                errorMessage = "camera 0 error 4",
            ),
        )
    }

    @Test
    fun rawDngWriterUsesSpecCompliantDeflateCompressionConstant() {
        assertEquals(8, RawDngWriter.COMPRESSION_DEFLATE)
        assertEquals(0x0103, RawDngWriter.TAG_COMPRESSION)
        assertEquals(0x0111, RawDngWriter.TAG_STRIP_OFFSETS)
        assertEquals(0x0117, RawDngWriter.TAG_STRIP_BYTE_COUNTS)
        assertEquals(0xC613, RawDngWriter.TAG_DNG_BACKWARD_VERSION)
    }

    @Test
    fun nativeDngCompressionModesMatchRustFfiWireContract() {
        assertEquals(
            EXPECTED_FAST_CAPTURE_STAGING_WIRE_CODE,
            NativeDngCompressionMode.FAST_CAPTURE_STAGING.wireCode,
        )
        assertEquals(
            EXPECTED_ARCHIVAL_LOSSLESS_WIRE_CODE,
            NativeDngCompressionMode.ARCHIVAL_LOSSLESS.wireCode,
        )
        val distinctWireCodes = NativeDngCompressionMode.entries.map { it.wireCode }.toSet()
        assertEquals(NativeDngCompressionMode.entries.size, distinctWireCodes.size)
    }

    @Test
    fun previewAndStillTonemapSelectionNeverPicksManualContrastOrPresetCurves() {
        val standardModes = intArrayOf(
            CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE,
            CameraMetadata.TONEMAP_MODE_FAST,
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_FAST,
            StillRequests.selectPreferredTonemapMode(standardModes, preferHighQuality = false),
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
            StillRequests.selectPreferredTonemapMode(standardModes, preferHighQuality = true),
        )

        val allModesWithPreset = intArrayOf(
            CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE,
            CameraMetadata.TONEMAP_MODE_FAST,
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
            CameraMetadata.TONEMAP_MODE_GAMMA_VALUE,
            CameraMetadata.TONEMAP_MODE_PRESET_CURVE,
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_FAST,
            StillRequests.selectPreferredTonemapMode(allModesWithPreset, preferHighQuality = false),
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
            StillRequests.selectPreferredTonemapMode(allModesWithPreset, preferHighQuality = true),
        )

        val manualCurvesOnly = intArrayOf(
            CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE,
            CameraMetadata.TONEMAP_MODE_GAMMA_VALUE,
            CameraMetadata.TONEMAP_MODE_PRESET_CURVE,
        )
        assertNull(StillRequests.selectPreferredTonemapMode(manualCurvesOnly, preferHighQuality = false))
        assertNull(StillRequests.selectPreferredTonemapMode(manualCurvesOnly, preferHighQuality = true))
        assertNull(StillRequests.selectPreferredTonemapMode(null))
        assertNull(StillRequests.selectPreferredTonemapMode(intArrayOf()))

        assertEquals(
            CameraMetadata.TONEMAP_MODE_HIGH_QUALITY,
            StillRequests.selectPreferredTonemapMode(
                intArrayOf(CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE, CameraMetadata.TONEMAP_MODE_HIGH_QUALITY),
                preferHighQuality = false,
            ),
        )
        assertEquals(
            CameraMetadata.TONEMAP_MODE_FAST,
            StillRequests.selectPreferredTonemapMode(
                intArrayOf(CameraMetadata.TONEMAP_MODE_CONTRAST_CURVE, CameraMetadata.TONEMAP_MODE_FAST),
                preferHighQuality = true,
            ),
        )
    }

    @Test
    fun previewIspModeSelectorsRespectHardwareCapabilities() {
        val offOnlyAberration = intArrayOf(CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_OFF)
        assertEquals(
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_OFF,
            StillRequests.selectPreferredAberrationMode(offOnlyAberration, preferHighQuality = false),
        )
        assertEquals(
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_OFF,
            StillRequests.selectPreferredAberrationMode(offOnlyAberration, preferHighQuality = true),
        )
        val fullAberration = intArrayOf(
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_OFF,
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_FAST,
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_HIGH_QUALITY,
        )
        assertEquals(
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_FAST,
            StillRequests.selectPreferredAberrationMode(fullAberration, preferHighQuality = false),
        )
        assertEquals(
            CameraMetadata.COLOR_CORRECTION_ABERRATION_MODE_HIGH_QUALITY,
            StillRequests.selectPreferredAberrationMode(fullAberration, preferHighQuality = true),
        )
        assertNull(StillRequests.selectPreferredAberrationMode(null))

        val nrModes = intArrayOf(
            CameraMetadata.NOISE_REDUCTION_MODE_OFF,
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_FAST,
            StillRequests.selectPreferredNoiseReductionMode(nrModes, preferHighQuality = false),
        )
        assertEquals(
            CameraMetadata.NOISE_REDUCTION_MODE_HIGH_QUALITY,
            StillRequests.selectPreferredNoiseReductionMode(nrModes, preferHighQuality = true),
        )
        assertNull(
            StillRequests.selectPreferredNoiseReductionMode(intArrayOf(CameraMetadata.NOISE_REDUCTION_MODE_OFF)),
        )

        assertEquals(
            CameraMetadata.EDGE_MODE_OFF,
            StillRequests.selectPreferredEdgeMode(
                intArrayOf(CameraMetadata.EDGE_MODE_OFF, CameraMetadata.EDGE_MODE_FAST),
            ),
        )
        assertNull(
            StillRequests.selectPreferredEdgeMode(intArrayOf(CameraMetadata.EDGE_MODE_FAST)),
        )
        assertNull(StillRequests.selectPreferredEdgeMode(null))
    }

    @Test
    fun effectivePreviewIsoAppliesPostRawSensitivityBoostWithoutOverflowOrUnderflow() {
        assertNull(HardwareCameraPluginRules.computeEffectivePreviewIso(null, NEUTRAL_POST_RAW_BOOST))
        assertEquals(
            BASE_PREVIEW_ISO_STANDARD,
            HardwareCameraPluginRules.computeEffectivePreviewIso(
                BASE_PREVIEW_ISO_STANDARD,
                SUB_NEUTRAL_POST_RAW_BOOST,
            ),
        )
        assertEquals(
            EXPECTED_DOUBLED_HIGH_ISO,
            HardwareCameraPluginRules.computeEffectivePreviewIso(
                BASE_PREVIEW_ISO_HIGH,
                DOUBLE_POST_RAW_BOOST,
            ),
        )
        assertEquals(
            EXPECTED_QUAD_EXTREME_ISO,
            HardwareCameraPluginRules.computeEffectivePreviewIso(
                BASE_PREVIEW_ISO_EXTREME,
                QUAD_POST_RAW_BOOST,
            ),
        )
    }

    @Test
    fun tiffOrientationAndCaptureModeWireContractsRoundTripExhaustively() {
        for (code in EXIF_ORIENTATION_MIN_CODE..EXIF_ORIENTATION_MAX_CODE) {
            val orientation = TiffOrientation.fromCode(code)
            assertEquals(code, orientation.code)
            assertEquals(code, orientation.exifValue)
        }
        assertEquals(TiffOrientation.NORMAL, TiffOrientation.fromCode(INVALID_ORIENTATION_ZERO))
        assertEquals(TiffOrientation.NORMAL, TiffOrientation.fromCode(INVALID_ORIENTATION_OUT_OF_RANGE))

        for (mode in CaptureModeWire.entries) {
            assertEquals(mode, CaptureModeWire.fromWire(mode.wire))
            assertTrue("Expected non-empty EV stops for ${mode.wire}", mode.evStops.isNotEmpty())
        }
        val err = assertThrows(CameraPluginException.InvalidArgument::class.java) {
            CaptureModeWire.fromWire(UNKNOWN_CAPTURE_MODE_WIRE)
        }
        assertEquals(CameraErrorCode.INVALID_ARGUMENT, err.code)
    }

    @Test
    fun shouldLockStillExposureToManualPreservesZslWhenNativeAeIsWithinGuardrails() {
        // Native Camera2 AE guardrails active and scene safely within bounds -> keep CONTROL_AE_MODE_ON + ZSL.
        assertFalse(
            StillRequests.shouldLockStillExposureToManual(
                isManualExposureActive = false,
                isBoundedAutoExposureActive = false,
                hasNativeAutoExposureLimits = true,
                enforceBoundedExposure = true,
            ),
        )
        assertFalse(
            StillRequests.shouldLockStillExposureToManual(
                isManualExposureActive = false,
                isBoundedAutoExposureActive = false,
                hasNativeAutoExposureLimits = true,
                enforceBoundedExposure = false,
            ),
        )
        assertFalse(
            StillRequests.shouldLockStillExposureToManual(
                isManualExposureActive = false,
                isBoundedAutoExposureActive = false,
                hasNativeAutoExposureLimits = false,
                enforceBoundedExposure = false,
            ),
        )

        // Fallback bounded exposure without native session limits must still lock to manual ISO/shutter.
        assertTrue(
            StillRequests.shouldLockStillExposureToManual(
                isManualExposureActive = false,
                isBoundedAutoExposureActive = false,
                hasNativeAutoExposureLimits = false,
                enforceBoundedExposure = true,
            ),
        )

        var totalCombinations = 0
        var lockedCount = 0
        var zslAutoCount = 0
        val boolDomain = listOf(false, true)
        for (isManual in boolDomain) {
            for (isBoundedClamping in boolDomain) {
                for (hasNativeLimits in boolDomain) {
                    for (enforceBounded in boolDomain) {
                        totalCombinations += 1
                        val actual = StillRequests.shouldLockStillExposureToManual(
                            isManualExposureActive = isManual,
                            isBoundedAutoExposureActive = isBoundedClamping,
                            hasNativeAutoExposureLimits = hasNativeLimits,
                            enforceBoundedExposure = enforceBounded,
                        )
                        val expected = when {
                            isManual -> true
                            isBoundedClamping -> true
                            enforceBounded && !hasNativeLimits -> true
                            else -> false
                        }
                        assertEquals(
                            "Mismatch for manual=$isManual, bounded=$isBoundedClamping, " +
                                "nativeLimits=$hasNativeLimits, enforce=$enforceBounded",
                            expected,
                            actual,
                        )
                        if (actual) {
                            lockedCount += 1
                        } else {
                            zslAutoCount += 1
                        }
                    }
                }
            }
        }
        assertEquals(EXPECTED_EXPOSURE_LOCK_COMBINATION_COUNT, totalCombinations)
        assertEquals(EXPECTED_LOCKED_EXPOSURE_COMBINATIONS, lockedCount)
        assertEquals(EXPECTED_ZSL_AUTO_EXPOSURE_COMBINATIONS, zslAutoCount)
    }

    @Test
    fun boundedAutoExposureTrackerClampsRecoversReleasesAndGuardsLumaSampling() {
        val bounds = SensorExposureBounds(
            TRACKER_SENSOR_MIN_EXP_NS,
            TRACKER_SENSOR_MAX_EXP_NS,
            TRACKER_SENSOR_MIN_ISO,
            TRACKER_SENSOR_MAX_ISO,
        )
        val tracker = BoundedAutoExposureTracker()
        // Passive unclamped reference luma sampling runs at UNCLAMPED_REFERENCE_LUMA_INTERVAL_MS (350 ms).
        assertTrue(tracker.shouldSamplePreviewLuma(TRACKER_T0_MS, false, false, false, false))
        assertFalse(
            tracker.shouldSamplePreviewLuma(
                TRACKER_T0_MS + BoundedAutoExposureTracker.MIN_BOUNDED_AE_UPDATE_INTERVAL_MS,
                false,
                false,
                false,
                false,
            ),
        )
        val passiveNextMs = TRACKER_T0_MS + BoundedAutoExposureTracker.UNCLAMPED_REFERENCE_LUMA_INTERVAL_MS
        assertTrue(tracker.shouldSamplePreviewLuma(passiveNextMs, false, false, false, false))
        // Unclamped auto-flash luma sampling stays throttled by MIN_BOUNDED_AE_UPDATE_INTERVAL_MS (180 ms).
        assertFalse(tracker.shouldSamplePreviewLuma(passiveNextMs + TRACKER_SUB_COOLDOWN_MS, false, false, false, true))
        assertTrue(
            tracker.shouldSamplePreviewLuma(
                passiveNextMs + BoundedAutoExposureTracker.MIN_BOUNDED_AE_UPDATE_INTERVAL_MS,
                false,
                false,
                false,
                true,
            ),
        )

        tracker.setAutoExposureLimits(0L, TRACKER_MAX_EXP_LIMIT_NS, 0, TRACKER_MAX_ISO_LIMIT, bounds, TRACKER_T0_MS)
        assertTrue(tracker.shouldSamplePreviewLuma(TRACKER_T0_MS, false, false, false, false))
        assertFalse(tracker.shouldSamplePreviewLuma(TRACKER_T0_MS + TRACKER_SUB_COOLDOWN_MS, false, false, false, false))
        assertFalse(tracker.shouldSamplePreviewLuma(TRACKER_T0_MS, false, true, false, false))

        tracker.recordCaptureResultExposure(
            TRACKER_LOW_LIGHT_EXP_NS,
            TRACKER_LOW_LIGHT_ISO,
            NEUTRAL_POST_RAW_BOOST,
            android.hardware.camera2.CameraMetadata.CONTROL_AE_MODE_ON,
            false,
        )
        assertTrue(tracker.evaluateBoundedExposure(bounds, forceResolve = false, nowElapsedMs = TRACKER_T0_MS))
        assertEquals(TRACKER_MAX_EXP_LIMIT_NS to TRACKER_MAX_ISO_LIMIT, tracker.effectiveSensorOverride)
        assertFalse(tracker.shouldSamplePreviewLuma(TRACKER_T1_MS, false, false, false, false))
        // Auto-flash unconfirmed sensor fallback: blocked at +200 ms, allowed at +250 ms, then throttled again.
        assertFalse(tracker.shouldSamplePreviewLuma(TRACKER_T1_MS, false, false, false, true))
        val fallbackMs = TRACKER_T0_MS + BoundedAutoExposureTracker.AUTO_FLASH_UNCONFIRMED_FALLBACK_MS
        assertTrue(tracker.shouldSamplePreviewLuma(fallbackMs, false, false, false, true))
        assertFalse(tracker.onPreviewLumaSampled(TRACKER_DARK_SCENE_LUMA_Y, fallbackMs, false, false, false, bounds))
        assertTrue(tracker.referenceConvergedLumaY < BoundedAutoExposureTracker.DEFAULT_REFERENCE_LUMA_Y)
        assertFalse(tracker.shouldSamplePreviewLuma(fallbackMs + BoundedAutoExposureTracker.MIN_BOUNDED_AE_UPDATE_INTERVAL_MS, false, false, false, true))

        tracker.recordCaptureResultExposure(null, null, null, android.hardware.camera2.CameraMetadata.CONTROL_AE_MODE_OFF, false)
        assertFalse(tracker.shouldSamplePreviewLuma(fallbackMs + TRACKER_SUB_COOLDOWN_MS, false, false, false, false))
        val confirmedReadyMs = fallbackMs + BoundedAutoExposureTracker.MIN_BOUNDED_AE_UPDATE_INTERVAL_MS
        assertTrue(tracker.shouldSamplePreviewLuma(confirmedReadyMs, false, false, false, false))
        for (step in 0 until TRACKER_RELEASE_CONVERGENCE_STEPS) {
            tracker.recordCaptureResultExposure(null, null, null, android.hardware.camera2.CameraMetadata.CONTROL_AE_MODE_OFF, false)
            tracker.onPreviewLumaSampled(TRACKER_BRIGHT_DAYLIGHT_LUMA_Y, confirmedReadyMs + step * TRACKER_STEP_INTERVAL_MS, false, false, false, bounds)
        }
        assertFalse(tracker.isBoundedAutoExposureActive)

        assertTrue(tracker.applyManualSensorExposureLocked(TRACKER_SENSOR_MAX_EXP_NS * 2L, TRACKER_SENSOR_MAX_ISO * 2, bounds, TRACKER_T1_MS))
        assertEquals(TRACKER_SENSOR_MAX_EXP_NS to TRACKER_SENSOR_MAX_ISO, tracker.effectiveSensorOverride)
        assertFalse(tracker.shouldSamplePreviewLuma(TRACKER_T1_MS, false, false, false, true))
        tracker.resetBoundedAeIfNeeded()
        tracker.clearManualExposure()
        assertFalse(tracker.isManualExposureActive)
    }

    @Test
    fun maxIsoLockInDarkScenePreservesBrightnessAndNeverSpiralsToLongBulbShutter() {
        val bounds = SensorExposureBounds(
            minExposureTimeNs = TRACKER_SENSOR_MIN_EXP_NS,
            maxExposureTimeNs = LONG_BULB_SENSOR_MAX_EXP_NS,
            minIso = TRACKER_SENSOR_MIN_ISO,
            maxIso = TRACKER_SENSOR_MAX_ISO,
        )
        val tracker = BoundedAutoExposureTracker()

        // Passive unclamped sampling seeds referenceConvergedLumaY directly to dark-room brightness (22.0).
        assertTrue(tracker.shouldSamplePreviewLuma(TRACKER_T0_MS, false, false, false, false))
        assertFalse(tracker.onPreviewLumaSampled(DARK_ROOM_MEAN_LUMA_Y, TRACKER_T0_MS, false, false, false, bounds))
        assertEquals(DARK_ROOM_MEAN_LUMA_Y, tracker.referenceConvergedLumaY, LUMA_ASSERT_EPSILON)

        // Live hardware AE meters 1/25s @ ISO 2000; setting Max ISO = 800 clamps to 1/10s @ ISO 800.
        tracker.recordCaptureResultExposure(
            sensorExposureTimeNs = DARK_ROOM_METERED_EXP_NS,
            sensorSensitivityIso = DARK_ROOM_METERED_ISO,
            postRawSensitivityBoost = NEUTRAL_POST_RAW_BOOST,
            controlAeMode = CameraMetadata.CONTROL_AE_MODE_ON,
            afAssistPulseActive = false,
        )
        tracker.setAutoExposureLimits(
            minExposureTimeNs = 0L,
            maxExposureTimeNs = 0L,
            minIso = 0,
            maxIso = TRACKER_MAX_ISO_LIMIT,
            sensorBounds = bounds,
            nowElapsedMs = TRACKER_T1_MS,
        )
        assertEquals(DARK_ROOM_EXPECTED_CLAMPED_EXP_NS, tracker.boundedAeExposureTimeNs)
        assertEquals(TRACKER_MAX_ISO_LIMIT, tracker.boundedAeIso)
        assertEquals(DARK_ROOM_EXPECTED_CLAMPED_EXP_NS to TRACKER_MAX_ISO_LIMIT, tracker.effectiveSensorOverride)

        // Confirm CONTROL_AE_MODE_OFF and feed 5 consecutive stable dark-room luma samples: zero upward drift.
        tracker.recordCaptureResultExposure(null, null, null, CameraMetadata.CONTROL_AE_MODE_OFF, false)
        var tickMs = TRACKER_T1_MS + TRACKER_STEP_INTERVAL_MS
        for (step in 0 until DARK_ROOM_STABILITY_TICKS) {
            assertTrue(tracker.shouldSamplePreviewLuma(tickMs, false, false, false, false))
            assertFalse(tracker.onPreviewLumaSampled(DARK_ROOM_MEAN_LUMA_Y, tickMs, false, false, false, bounds))
            assertEquals(DARK_ROOM_EXPECTED_CLAMPED_EXP_NS, tracker.boundedAeExposureTimeNs)
            assertEquals(TRACKER_MAX_ISO_LIMIT, tracker.boundedAeIso)
            tickMs += TRACKER_STEP_INTERVAL_MS
        }

        // Pitch-black scene over 10 ticks must cap auto shutter recovery at 1/4s (never 15s sensor bulb max).
        for (step in 0 until PITCH_BLACK_STRESS_TICKS) {
            tracker.recordCaptureResultExposure(null, null, null, CameraMetadata.CONTROL_AE_MODE_OFF, false)
            assertTrue(tracker.shouldSamplePreviewLuma(tickMs, false, false, false, false))
            tracker.onPreviewLumaSampled(PITCH_BLACK_MEAN_LUMA_Y, tickMs, false, false, false, bounds)
            val clampedExpNs = requireNotNull(tracker.boundedAeExposureTimeNs)
            assertTrue(
                "Expected bounded AE shutter $clampedExpNs <= ${BoundedAutoExposureTracker.MAX_BOUNDED_AE_AUTO_SHUTTER_NS}",
                clampedExpNs <= BoundedAutoExposureTracker.MAX_BOUNDED_AE_AUTO_SHUTTER_NS,
            )
            assertEquals(TRACKER_MAX_ISO_LIMIT, tracker.boundedAeIso)
            tickMs += TRACKER_STEP_INTERVAL_MS
        }
        assertEquals(BoundedAutoExposureTracker.MAX_BOUNDED_AE_AUTO_SHUTTER_NS, tracker.boundedAeExposureTimeNs)

        // Explicit Manual (M) mode retains full 15s hardware bulb exposure capability.
        assertTrue(
            tracker.applyManualSensorExposureLocked(
                exposureTimeNs = LONG_BULB_SENSOR_MAX_EXP_NS,
                iso = TRACKER_MAX_ISO_LIMIT,
                sensorBounds = bounds,
                nowElapsedMs = tickMs,
            ),
        )
        assertEquals(LONG_BULB_SENSOR_MAX_EXP_NS, tracker.manualExposureTimeNs)
        assertEquals(LONG_BULB_SENSOR_MAX_EXP_NS to TRACKER_MAX_ISO_LIMIT, tracker.effectiveSensorOverride)
    }

    @Test
    fun mediaStoreAndVideoDevelopRoutingNeverBlocksControlExecutor() {
        assertEquals(CameraExecutionLane.MEDIA_STORE_IO, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.SAVE_TO_SYSTEM_LIBRARY))
        assertEquals(CameraExecutionLane.MEDIA_STORE_IO, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.DELETE_FROM_SYSTEM_LIBRARY))
        assertEquals(CameraExecutionLane.VIDEO_DEVELOP_BG, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.DEVELOP_LOG_VIDEO_CLIP))
        assertEquals(CameraExecutionLane.VIDEO_DEVELOP_BG, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.DEVELOP_VIDEO_CLIP))
        assertEquals(CameraExecutionLane.STILL_CAPTURE, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.CAPTURE_STILL_PHOTO))
        assertEquals(CameraExecutionLane.CONTROL, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.PREPARE_SHUTTER_HALF_PRESS))
        assertEquals(CameraExecutionLane.CONTROL, HardwareCameraPluginRules.executionLaneForMethod(CameraMethod.SET_ZOOM_FACTOR))

        val controlExec = Executors.newSingleThreadExecutor()
        val mediaExec = Executors.newSingleThreadExecutor { r -> Thread(r, FilmicHardwareCameraPlugin.MEDIA_STORE_THREAD_NAME) }
        val blockersEntered = CountDownLatch(EXPECTED_CONCURRENT_IO_BLOCKERS)
        val releaseBlockers = CountDownLatch(1)
        val developThreadName = AtomicReference<String>()
        try {
            mediaExec.execute {
                blockersEntered.countDown()
                releaseBlockers.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            }
            FilmicVideoDevelopService.enqueue(context = null) {
                developThreadName.set(Thread.currentThread().name)
                blockersEntered.countDown()
                releaseBlockers.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            }
            assertTrue(blockersEntered.await(LATCH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            val controlDone = CountDownLatch(1)
            controlExec.execute { controlDone.countDown() }
            assertTrue(controlDone.await(CONTROL_FAST_PATH_TIMEOUT_MS, TimeUnit.MILLISECONDS))
            assertEquals(FilmicVideoDevelopService.WORKER_THREAD_NAME, developThreadName.get())
        } finally {
            releaseBlockers.countDown()
            mediaExec.shutdown()
            controlExec.shutdown()
        }
        val selfHeal = CameraStreamSelfHealCoordinator(SELF_HEAL_TEST_TAG)
        selfHeal.onFatalSessionLost(POLICY_DISCONNECT_REASON, isPolicyCameraDisabled = true, isCameraOwner = true)
        assertEquals(POLICY_DISCONNECT_REASON, selfHeal.consumePendingDisconnectReason())
        assertNull(selfHeal.consumePendingDisconnectReason())
    }

    @Test
    fun `foldable unfold escapes portrait letterbox while folded cover locks portrait`() {
        val coverSw = MainActivity.effectiveSmallestScreenWidthDp(
            configSmallestWidthDp = PIXEL_FOLD_COVER_CONFIG_SW_DP,
            maxBoundsWidthPx = PIXEL_FOLD_COVER_W_PX,
            maxBoundsHeightPx = PIXEL_FOLD_COVER_H_PX,
            density = PIXEL_FOLD_DENSITY,
        )
        assertEquals(
            android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT,
            MainActivity.targetScreenOrientationForSmallestWidthDp(coverSw),
        )

        val unfoldedLetterboxedSw = MainActivity.effectiveSmallestScreenWidthDp(
            configSmallestWidthDp = PIXEL_FOLD_LETTERBOXED_CONFIG_SW_DP,
            maxBoundsWidthPx = PIXEL_FOLD_UNFOLDED_W_PX,
            maxBoundsHeightPx = PIXEL_FOLD_UNFOLDED_H_PX,
            density = PIXEL_FOLD_DENSITY,
        )
        assertTrue(unfoldedLetterboxedSw >= MainActivity.TABLET_SMALLEST_WIDTH_DP)
        assertEquals(
            android.content.pm.ActivityInfo.SCREEN_ORIENTATION_NOSENSOR,
            MainActivity.targetScreenOrientationForSmallestWidthDp(unfoldedLetterboxedSw),
        )
        assertEquals(
            android.view.WindowManager.LayoutParams.ROTATION_ANIMATION_SEAMLESS,
            MainActivity.rotationAnimationModeForSdk(android.os.Build.VERSION_CODES.O),
        )
        assertEquals(
            android.view.WindowManager.LayoutParams.ROTATION_ANIMATION_JUMPCUT,
            MainActivity.rotationAnimationModeForSdk(android.os.Build.VERSION_CODES.N_MR1),
        )
    }

    private companion object {
        const val DOWNLOADS_MEDIA_URI_PREFIX = "content://media/external/downloads/"
        const val TEST_JXL_NAME = "developed.jxl"
        val TEST_JXL_ISOBMFF_HEADER = byteArrayOf(
            0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87.toByte(), 0x0A,
            0x00, 0x00, 0x00, 0x14,
        )
        const val PIXEL_FOLD_COVER_CONFIG_SW_DP = 411
        const val TETHER_TEST_W = 4
        const val TETHER_TEST_H = 3
        const val TETHER_RGB_CHANNELS = 3
        const val TETHER_OVERSIZED_DIM = 4_096
        const val TETHER_TEST_PIXEL_VAL: Byte = 0x5A
        const val PIXEL_FOLD_LETTERBOXED_CONFIG_SW_DP = 394
        const val PIXEL_FOLD_COVER_W_PX = 1080
        const val PIXEL_FOLD_COVER_H_PX = 2092
        const val PIXEL_FOLD_UNFOLDED_W_PX = 2208
        const val PIXEL_FOLD_UNFOLDED_H_PX = 1840
        const val PIXEL_FOLD_DENSITY = 2.625f
        const val EXPECTED_FAST_CAPTURE_STAGING_WIRE_CODE = 0
        const val EXPECTED_ARCHIVAL_LOSSLESS_WIRE_CODE = 1
        const val NEUTRAL_POST_RAW_BOOST = 100
        const val SUB_NEUTRAL_POST_RAW_BOOST = 50
        const val DOUBLE_POST_RAW_BOOST = 200
        const val QUAD_POST_RAW_BOOST = 400
        const val BASE_PREVIEW_ISO_STANDARD = 400
        const val BASE_PREVIEW_ISO_HIGH = 3_200
        const val EXPECTED_DOUBLED_HIGH_ISO = 6_400
        const val BASE_PREVIEW_ISO_EXTREME = 102_400
        const val EXPECTED_QUAD_EXTREME_ISO = 409_600
        const val EXIF_ORIENTATION_MIN_CODE = 1
        const val EXIF_ORIENTATION_MAX_CODE = 8
        const val INVALID_ORIENTATION_ZERO = 0
        const val INVALID_ORIENTATION_OUT_OF_RANGE = 99
        const val UNKNOWN_CAPTURE_MODE_WIRE = "unsupportedSyntheticMode"
        const val EXPECTED_EXPOSURE_LOCK_COMBINATION_COUNT = 16
        const val EXPECTED_LOCKED_EXPOSURE_COMBINATIONS = 13
        const val EXPECTED_ZSL_AUTO_EXPOSURE_COMBINATIONS = 3
        const val MEDIA_STORE_TEST_DIR_PREFIX = "filmic_mediastore_test_"
        const val TEST_INITIAL_JPEG_NAME = "initial.jpg"
        const val TEST_EDITED_JPEG_NAME = "edited.jpg"
        const val TEST_SECOND_EDIT_JPEG_NAME = "edited_v2.jpg"
        const val TEST_DNG_NAME = "negative.dng"
        const val TEST_VIDEO_NAME = "clip.mp4"
        const val TEST_EXPORT_STEM = "FMC_20261111_120000_001"
        const val TEST_VIDEO_STEM = "FMC_20261111_120500_002"
        const val IMAGE_MEDIA_URI_PREFIX = "content://media/external/images/media/"
        const val VIDEO_MEDIA_URI_PREFIX = "content://media/external/video/media/"
        const val PROTECTED_FOREIGN_CONTENT_URI = "content://media/external/images/media/9999"
        const val NON_CONTENT_LOCAL_PATH = "file:///storage/emulated/0/DCIM/Filmic/ignored.jpg"
        const val INITIAL_MEDIA_STORE_ID = 501
        const val EXPECTED_THREE_MEDIA_ITEMS = 3
        const val TRACKER_SENSOR_MIN_EXP_NS = 100_000L
        const val TRACKER_SENSOR_MAX_EXP_NS = 500_000_000L
        const val TRACKER_SENSOR_MIN_ISO = 50
        const val TRACKER_SENSOR_MAX_ISO = 6_400
        const val TRACKER_MAX_EXP_LIMIT_NS = 8_000_000L
        const val TRACKER_MAX_ISO_LIMIT = 800
        const val TRACKER_LOW_LIGHT_EXP_NS = 66_666_667L
        const val TRACKER_LOW_LIGHT_ISO = 3_200
        const val TRACKER_T0_MS = 1_000L
        const val TRACKER_SUB_COOLDOWN_MS = 30L
        const val TRACKER_T1_MS = 1_200L
        const val TRACKER_STEP_INTERVAL_MS = 200L
        const val TRACKER_RELEASE_CONVERGENCE_STEPS = 4
        const val TRACKER_BRIGHT_DAYLIGHT_LUMA_Y = 248.0
        const val TRACKER_DARK_SCENE_LUMA_Y = 48.0
        const val LONG_BULB_SENSOR_MAX_EXP_NS = 15_000_000_000L
        const val DARK_ROOM_MEAN_LUMA_Y = 22.0
        const val DARK_ROOM_METERED_EXP_NS = 40_000_000L
        const val DARK_ROOM_METERED_ISO = 2_000
        const val DARK_ROOM_EXPECTED_CLAMPED_EXP_NS = 100_000_000L
        const val DARK_ROOM_STABILITY_TICKS = 5
        const val PITCH_BLACK_MEAN_LUMA_Y = 4.0
        const val PITCH_BLACK_STRESS_TICKS = 10
        const val LUMA_ASSERT_EPSILON = 1e-6
        const val SELF_HEAL_TEST_TAG = "SelfHealTest"
        const val POLICY_DISCONNECT_REASON = "camera 0 disabled by policy"
        const val EXPECTED_CONCURRENT_IO_BLOCKERS = 2
        const val LATCH_TIMEOUT_MS = 2_000L
        const val CONTROL_FAST_PATH_TIMEOUT_MS = 250L
        val INITIAL_JPEG_BYTES = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x01, 0x02)
        val EDITED_JPEG_BYTES = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x09, 0x0A, 0x0B)
        val SECOND_EDITED_JPEG_BYTES = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x11, 0x12, 0x13, 0x14)
        val TEST_DNG_BYTES = byteArrayOf(0x49, 0x49, 0x2A, 0x00)
        val TEST_VIDEO_BYTES = byteArrayOf(0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70)
    }
}
