package co.dmnk.filmic

import android.hardware.camera2.CameraMetadata
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Unit tests for hardware flash modes and 20% AF-assist helping light logic. */
class FlashControlTest {

    @Test
    fun defaultsAreStrictlyOffAndUnknownWireValuesFallBackToOff() {
        val defaultConfig = FlashConfiguration()
        assertEquals(FlashModeWire.OFF, defaultConfig.flashMode)
        assertEquals(AfAssistLightWire.OFF, defaultConfig.afAssistLight)
        assertEquals(0.20, defaultConfig.sanitizedFraction, 1e-6)

        assertEquals(FlashModeWire.OFF, FlashModeWire.fromWireOrOff(null))
        assertEquals(FlashModeWire.OFF, FlashModeWire.fromWireOrOff("unknown_mode"))
        assertEquals(FlashModeWire.AUTO, FlashModeWire.fromWireOrOff("auto"))
        assertEquals(FlashModeWire.ON, FlashModeWire.fromWireOrOff("on"))
        assertEquals(FlashModeWire.TORCH, FlashModeWire.fromWireOrOff("torch"))

        assertEquals(AfAssistLightWire.OFF, AfAssistLightWire.fromWireOrOff(null))
        assertEquals(AfAssistLightWire.OFF, AfAssistLightWire.fromWireOrOff("invalid"))
        assertEquals(AfAssistLightWire.LOW_20_PERCENT, AfAssistLightWire.fromWireOrOff("low20Percent"))
    }

    @Test
    fun computeAfAssistStrengthLevelScales20PercentAcrossHardwareRanges() {
        assertEquals(1, FlashControl.computeAfAssistStrengthLevel(maxLevel = 1, fraction = 0.20))
        assertEquals(1, FlashControl.computeAfAssistStrengthLevel(maxLevel = 5, fraction = 0.20))
        assertEquals(2, FlashControl.computeAfAssistStrengthLevel(maxLevel = 10, fraction = 0.20))
        assertEquals(9, FlashControl.computeAfAssistStrengthLevel(maxLevel = 45, fraction = 0.20))
        assertEquals(26, FlashControl.computeAfAssistStrengthLevel(maxLevel = 128, fraction = 0.20))
        assertEquals(9, FlashControl.computeAfAssistStrengthLevel(maxLevel = 45, fraction = Double.NaN))
    }

    @Test
    fun afAssistPulsesOnlyOnDiscreteAutofocusOutsideTorchManualFocusAndVideo() {
        val enabledConfig = FlashConfiguration(
            flashMode = FlashModeWire.OFF,
            afAssistLight = AfAssistLightWire.LOW_20_PERCENT,
        )
        assertTrue(
            FlashControl.shouldPulseAfAssist(
                supportsTorch = true,
                config = enabledConfig,
                continuousTracking = false,
                isManualFocusActive = false,
                videoRecordingActive = false,
            ),
        )
        // Default-off config never pulses.
        assertFalse(
            FlashControl.shouldPulseAfAssist(
                supportsTorch = true,
                config = FlashConfiguration(),
                continuousTracking = false,
                isManualFocusActive = false,
                videoRecordingActive = false,
            ),
        )
        // Continuous subject tracking never pulses.
        assertFalse(
            FlashControl.shouldPulseAfAssist(
                supportsTorch = true,
                config = enabledConfig,
                continuousTracking = true,
                isManualFocusActive = false,
                videoRecordingActive = false,
            ),
        )
        // Continuous Torch mode already illuminates the scene; do not dim to 20%.
        assertFalse(
            FlashControl.shouldPulseAfAssist(
                supportsTorch = true,
                config = enabledConfig.copy(flashMode = FlashModeWire.TORCH),
                continuousTracking = false,
                isManualFocusActive = false,
                videoRecordingActive = false,
            ),
        )
        // Manual focus and video recording never pulse AF-assist.
        assertFalse(
            FlashControl.shouldPulseAfAssist(
                supportsTorch = true,
                config = enabledConfig,
                continuousTracking = false,
                isManualFocusActive = true,
                videoRecordingActive = false,
            ),
        )
        assertFalse(
            FlashControl.shouldPulseAfAssist(
                supportsTorch = true,
                config = enabledConfig,
                continuousTracking = false,
                isManualFocusActive = false,
                videoRecordingActive = true,
            ),
        )
    }

    @Test
    fun autoExposedStillFlashModesFollowCamera2SpecAndSuppressBurstOrVideoStrobe() {
        val fullAeModes = intArrayOf(
            CameraMetadata.CONTROL_AE_MODE_OFF,
            CameraMetadata.CONTROL_AE_MODE_ON,
            CameraMetadata.CONTROL_AE_MODE_ON_AUTO_FLASH,
            CameraMetadata.CONTROL_AE_MODE_ON_ALWAYS_FLASH,
        )

        assertEquals(
            CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_OFF,
            FlashControl.resolveAutoExposedStillFlashModes(
                availableAeModes = fullAeModes,
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.OFF,
                isBurstOrBracket = false,
                duringVideoRecording = false,
                sceneIsLowLight = true,
            ),
        )

        val onModes = FlashControl.resolveAutoExposedStillFlashModes(
            availableAeModes = fullAeModes,
            supportsFlash = true,
            supportsTorch = true,
            flashMode = FlashModeWire.ON,
            isBurstOrBracket = false,
            duringVideoRecording = false,
            sceneIsLowLight = false,
        )
        assertEquals(CameraMetadata.CONTROL_AE_MODE_ON_ALWAYS_FLASH to CameraMetadata.FLASH_MODE_OFF, onModes)
        assertTrue(
            FlashControl.requiresAePrecaptureForStill(
                aeMode = onModes.first,
                flashMode = FlashModeWire.ON,
                supportsFlash = true,
                isBurstOrBracket = false,
                duringVideoRecording = false,
            ),
        )

        val autoModes = FlashControl.resolveAutoExposedStillFlashModes(
            availableAeModes = fullAeModes,
            supportsFlash = true,
            supportsTorch = true,
            flashMode = FlashModeWire.AUTO,
            isBurstOrBracket = false,
            duringVideoRecording = false,
            sceneIsLowLight = false,
        )
        assertEquals(CameraMetadata.CONTROL_AE_MODE_ON_AUTO_FLASH to CameraMetadata.FLASH_MODE_OFF, autoModes)
        assertTrue(
            FlashControl.requiresAePrecaptureForStill(
                aeMode = autoModes.first,
                flashMode = FlashModeWire.AUTO,
                supportsFlash = true,
                isBurstOrBracket = false,
                duringVideoRecording = false,
            ),
        )

        // Torch stays continuous without AE precapture strobe.
        val torchModes = FlashControl.resolveAutoExposedStillFlashModes(
            availableAeModes = fullAeModes,
            supportsFlash = true,
            supportsTorch = true,
            flashMode = FlashModeWire.TORCH,
            isBurstOrBracket = false,
            duringVideoRecording = true,
            sceneIsLowLight = false,
        )
        assertEquals(CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_TORCH, torchModes)
        assertFalse(
            FlashControl.requiresAePrecaptureForStill(
                aeMode = torchModes.first,
                flashMode = FlashModeWire.TORCH,
                supportsFlash = true,
                isBurstOrBracket = false,
                duringVideoRecording = false,
            ),
        )

        // Burst/bracket and video snapshot suppress still strobe.
        assertEquals(
            CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_OFF,
            FlashControl.resolveAutoExposedStillFlashModes(
                availableAeModes = fullAeModes,
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.ON,
                isBurstOrBracket = true,
                duringVideoRecording = false,
                sceneIsLowLight = true,
            ),
        )
        assertEquals(
            CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_OFF,
            FlashControl.resolveAutoExposedStillFlashModes(
                availableAeModes = fullAeModes,
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.ON,
                isBurstOrBracket = false,
                duringVideoRecording = true,
                sceneIsLowLight = true,
            ),
        )
    }

    @Test
    fun manualExposedStillFlashModesFireSingleStrobeOrLowLightAutoFallback() {
        assertEquals(
            CameraMetadata.FLASH_MODE_SINGLE,
            FlashControl.resolveManualExposedStillFlashMode(
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.ON,
                isBurstOrBracket = false,
                duringVideoRecording = false,
                sceneIsLowLight = false,
            ),
        )
        assertEquals(
            CameraMetadata.FLASH_MODE_SINGLE,
            FlashControl.resolveManualExposedStillFlashMode(
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.AUTO,
                isBurstOrBracket = false,
                duringVideoRecording = false,
                sceneIsLowLight = FlashControl.isSceneLowLight(referenceLumaY = 42.0, latestPreviewIso = 800),
            ),
        )
        assertEquals(
            CameraMetadata.FLASH_MODE_OFF,
            FlashControl.resolveManualExposedStillFlashMode(
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.AUTO,
                isBurstOrBracket = false,
                duringVideoRecording = false,
                sceneIsLowLight = FlashControl.isSceneLowLight(referenceLumaY = 120.0, latestPreviewIso = 100),
            ),
        )
        assertEquals(
            CameraMetadata.FLASH_MODE_TORCH,
            FlashControl.resolveManualExposedStillFlashMode(
                supportsFlash = true,
                supportsTorch = true,
                flashMode = FlashModeWire.TORCH,
                isBurstOrBracket = true,
                duringVideoRecording = true,
                sceneIsLowLight = false,
            ),
        )
    }
}
