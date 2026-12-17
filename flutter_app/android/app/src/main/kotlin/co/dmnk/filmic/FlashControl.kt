package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.os.Build
import kotlin.math.roundToInt

/** Hardware flash / continuous LED torch mode wire contract. */
enum class FlashModeWire(val wire: String) {
    OFF("off"),
    AUTO("auto"),
    ON("on"),
    TORCH("torch");

    val isContinuousTorch: Boolean
        get() = this == TORCH

    val wantsStillStrobe: Boolean
        get() = this == AUTO || this == ON

    companion object {
        fun fromWireOrOff(wire: String?): FlashModeWire =
            entries.firstOrNull { it.wire == wire } ?: OFF
    }
}

/** Optional 20% AF-assist helping light wire contract. */
enum class AfAssistLightWire(val wire: String) {
    OFF("off"),
    LOW_20_PERCENT("low20Percent");

    val isEnabled: Boolean
        get() = this == LOW_20_PERCENT

    companion object {
        const val DEFAULT_LOW_TORCH_FRACTION = 0.20

        fun fromWireOrOff(wire: String?): AfAssistLightWire =
            entries.firstOrNull { it.wire == wire } ?: OFF
    }
}

/** Immutable snapshot of the active flash & AF-assist configuration on a camera session. */
data class FlashConfiguration(
    val flashMode: FlashModeWire = FlashModeWire.OFF,
    val afAssistLight: AfAssistLightWire = AfAssistLightWire.OFF,
    val afAssistTorchFraction: Double = AfAssistLightWire.DEFAULT_LOW_TORCH_FRACTION,
) {
    val sanitizedFraction: Double
        get() = if (afAssistTorchFraction.isFinite() && afAssistTorchFraction > 0.0) {
            afAssistTorchFraction.coerceIn(MIN_TORCH_FRACTION, MAX_TORCH_FRACTION)
        } else {
            AfAssistLightWire.DEFAULT_LOW_TORCH_FRACTION
        }

    private companion object {
        const val MIN_TORCH_FRACTION = 0.05
        const val MAX_TORCH_FRACTION = 1.0
    }
}

/** Probed flash and variable-strength torch capabilities for a Camera2 unit. */
data class FlashCapabilities(
    val supportsFlash: Boolean,
    val supportsTorch: Boolean,
    val maxTorchStrengthLevel: Int,
    val defaultTorchStrengthLevel: Int,
    val supportsVariableTorchStrength: Boolean,
)

/**
 * Pure + Camera2 request helpers for hardware flash (`Off`, `Auto`, `On`, `Torch`) and the
 * optional 20% AF-assist helping light.
 */
object FlashControl {
    private const val API_TIRAMISU = 33
    private const val API_VANILLA_ICE_CREAM = 35
    private const val SINGLE_LEVEL_TORCH = 1
    private const val AUTO_FLASH_LOW_LUMA_THRESHOLD_Y = 68.0
    private const val AUTO_FLASH_HIGH_ISO_THRESHOLD = 640

    /** Public Android 15 (API 35+) `CaptureRequest.FLASH_STRENGTH_LEVEL` key. */
    private val captureRequestFlashStrengthKey: CaptureRequest.Key<Int>?
        get() = if (Build.VERSION.SDK_INT >= API_VANILLA_ICE_CREAM) {
            CaptureRequest.FLASH_STRENGTH_LEVEL
        } else {
            null
        }

    /** Public Android 13 (API 33+) `CameraCharacteristics.FLASH_INFO_STRENGTH_MAXIMUM_LEVEL` key. */
    private val charsMaxStrengthKey: CameraCharacteristics.Key<Int>?
        get() = if (Build.VERSION.SDK_INT >= API_TIRAMISU) {
            CameraCharacteristics.FLASH_INFO_STRENGTH_MAXIMUM_LEVEL
        } else {
            null
        }

    /** Public Android 13 (API 33+) `CameraCharacteristics.FLASH_INFO_STRENGTH_DEFAULT_LEVEL` key. */
    private val charsDefaultStrengthKey: CameraCharacteristics.Key<Int>?
        get() = if (Build.VERSION.SDK_INT >= API_TIRAMISU) {
            CameraCharacteristics.FLASH_INFO_STRENGTH_DEFAULT_LEVEL
        } else {
            null
        }

    /** Probes flash, continuous torch, and API 35+ per-request variable torch strength support. */
    fun probeCapabilities(
        chars: CameraCharacteristics,
        logicalChars: CameraCharacteristics,
        sdkInt: Int = Build.VERSION.SDK_INT,
    ): FlashCapabilities {
        val flashAvailable = (chars.get(CameraCharacteristics.FLASH_INFO_AVAILABLE)
            ?: logicalChars.get(CameraCharacteristics.FLASH_INFO_AVAILABLE)) == true
        if (!flashAvailable) {
            return FlashCapabilities(
                supportsFlash = false,
                supportsTorch = false,
                maxTorchStrengthLevel = 0,
                defaultTorchStrengthLevel = 0,
                supportsVariableTorchStrength = false,
            )
        }
        val maxKey = if (sdkInt >= API_TIRAMISU) charsMaxStrengthKey else null
        val defKey = if (sdkInt >= API_TIRAMISU) charsDefaultStrengthKey else null
        val maxLevel = ((maxKey?.let { chars.get(it) ?: logicalChars.get(it) }) ?: SINGLE_LEVEL_TORCH)
            .coerceAtLeast(SINGLE_LEVEL_TORCH)
        val defaultLevel = ((defKey?.let { chars.get(it) ?: logicalChars.get(it) }) ?: maxLevel)
            .coerceIn(SINGLE_LEVEL_TORCH, maxLevel)
        val supportsPerRequestStrength = sdkInt >= API_VANILLA_ICE_CREAM &&
            maxLevel > SINGLE_LEVEL_TORCH &&
            captureRequestFlashStrengthKey != null
        return FlashCapabilities(
            supportsFlash = true,
            supportsTorch = true,
            maxTorchStrengthLevel = maxLevel,
            defaultTorchStrengthLevel = defaultLevel,
            supportsVariableTorchStrength = supportsPerRequestStrength,
        )
    }

    /**
     * Maps a desired fractional torch strength (e.g. `0.20` for 20% AF-assist) onto the hardware's
     * `[1..maxLevel]` integer strength scale.
     */
    fun computeAfAssistStrengthLevel(
        maxLevel: Int,
        fraction: Double = AfAssistLightWire.DEFAULT_LOW_TORCH_FRACTION,
    ): Int {
        if (maxLevel <= SINGLE_LEVEL_TORCH) {
            return SINGLE_LEVEL_TORCH
        }
        val safeFraction = if (fraction.isFinite()) fraction.coerceIn(0.01, 1.0) else AfAssistLightWire.DEFAULT_LOW_TORCH_FRACTION
        return (maxLevel.toDouble() * safeFraction).roundToInt().coerceIn(SINGLE_LEVEL_TORCH, maxLevel)
    }

    /**
     * True when a discrete autofocus scan (`continuousTracking == false`) should illuminate the
     * 20% AF-assist helping light. Never pulses during passive continuous AF or video recording.
     */
    fun shouldPulseAfAssist(
        supportsTorch: Boolean,
        config: FlashConfiguration,
        continuousTracking: Boolean,
        isManualFocusActive: Boolean,
        videoRecordingActive: Boolean,
    ): Boolean =
        supportsTorch &&
            config.afAssistLight.isEnabled &&
            !config.flashMode.isContinuousTorch &&
            !continuousTracking &&
            !isManualFocusActive &&
            !videoRecordingActive

    /** Applies `FLASH_MODE` (and API 35+ `FLASH_STRENGTH_LEVEL`) to a preview or video request. */
    fun applyRepeatingFlash(
        builder: CaptureRequest.Builder,
        selection: CameraSelection,
        config: FlashConfiguration,
        afAssistPulseActive: Boolean,
    ) {
        if (!selection.supportsTorch) {
            builder.set(CaptureRequest.FLASH_MODE, CameraMetadata.FLASH_MODE_OFF)
            return
        }
        when {
            config.flashMode.isContinuousTorch -> {
                builder.set(CaptureRequest.FLASH_MODE, CameraMetadata.FLASH_MODE_TORCH)
                applyTorchStrengthIfSupported(builder, selection, selection.defaultTorchStrengthLevel)
            }
            afAssistPulseActive && config.afAssistLight.isEnabled -> {
                builder.set(CaptureRequest.FLASH_MODE, CameraMetadata.FLASH_MODE_TORCH)
                val level = computeAfAssistStrengthLevel(
                    maxLevel = selection.maxTorchStrengthLevel,
                    fraction = config.sanitizedFraction,
                )
                applyTorchStrengthIfSupported(builder, selection, level)
            }
            else -> {
                builder.set(CaptureRequest.FLASH_MODE, CameraMetadata.FLASH_MODE_OFF)
            }
        }
    }

    private fun applyTorchStrengthIfSupported(
        builder: CaptureRequest.Builder,
        selection: CameraSelection,
        strengthLevel: Int,
    ) {
        if (!selection.supportsVariableTorchStrength) return
        val key = captureRequestFlashStrengthKey ?: return
        val clamped = strengthLevel.coerceIn(SINGLE_LEVEL_TORCH, selection.maxTorchStrengthLevel.coerceAtLeast(SINGLE_LEVEL_TORCH))
        builder.set(key, clamped)
    }

    /**
     * Resolves `(aeMode, flashMode)` for an auto-exposed still capture (`CONTROL_AE_MODE != OFF`).
     *
     * Per Camera2 specification, when `CONTROL_AE_MODE` is `ON_AUTO_FLASH` or `ON_ALWAYS_FLASH`,
     * `CaptureRequest.FLASH_MODE` must remain `FLASH_MODE_OFF` because the AE state machine owns
     * pre-flash metering and main-flash firing.
     */
    fun resolveAutoExposedStillFlashModes(
        availableAeModes: IntArray?,
        supportsFlash: Boolean,
        supportsTorch: Boolean,
        flashMode: FlashModeWire,
        isBurstOrBracket: Boolean,
        duringVideoRecording: Boolean,
        sceneIsLowLight: Boolean,
    ): Pair<Int, Int> {
        if (flashMode == FlashModeWire.TORCH && supportsTorch) {
            return CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_TORCH
        }
        if (!supportsFlash || isBurstOrBracket || duringVideoRecording || !flashMode.wantsStillStrobe) {
            return CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_OFF
        }
        val modes = availableAeModes ?: intArrayOf(CameraMetadata.CONTROL_AE_MODE_ON)
        return when (flashMode) {
            FlashModeWire.ON -> {
                if (modes.contains(CameraMetadata.CONTROL_AE_MODE_ON_ALWAYS_FLASH)) {
                    CameraMetadata.CONTROL_AE_MODE_ON_ALWAYS_FLASH to CameraMetadata.FLASH_MODE_OFF
                } else {
                    CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_SINGLE
                }
            }
            FlashModeWire.AUTO -> {
                if (modes.contains(CameraMetadata.CONTROL_AE_MODE_ON_AUTO_FLASH)) {
                    CameraMetadata.CONTROL_AE_MODE_ON_AUTO_FLASH to CameraMetadata.FLASH_MODE_OFF
                } else if (sceneIsLowLight) {
                    CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_SINGLE
                } else {
                    CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_OFF
                }
            }
            FlashModeWire.OFF, FlashModeWire.TORCH ->
                CameraMetadata.CONTROL_AE_MODE_ON to CameraMetadata.FLASH_MODE_OFF
        }
    }

    /**
     * Resolves `CaptureRequest.FLASH_MODE` when `CONTROL_AE_MODE == CONTROL_AE_MODE_OFF`
     * (manual shutter/ISO, bounded AE clamp, or EV-shifted still capture).
     */
    fun resolveManualExposedStillFlashMode(
        supportsFlash: Boolean,
        supportsTorch: Boolean,
        flashMode: FlashModeWire,
        isBurstOrBracket: Boolean,
        duringVideoRecording: Boolean,
        sceneIsLowLight: Boolean,
    ): Int {
        if (flashMode == FlashModeWire.TORCH && supportsTorch) {
            return CameraMetadata.FLASH_MODE_TORCH
        }
        if (!supportsFlash || isBurstOrBracket || duringVideoRecording) {
            return CameraMetadata.FLASH_MODE_OFF
        }
        return when (flashMode) {
            FlashModeWire.ON -> CameraMetadata.FLASH_MODE_SINGLE
            FlashModeWire.AUTO -> if (sceneIsLowLight) CameraMetadata.FLASH_MODE_SINGLE else CameraMetadata.FLASH_MODE_OFF
            FlashModeWire.OFF, FlashModeWire.TORCH -> CameraMetadata.FLASH_MODE_OFF
        }
    }

    /** True when preview luminance / ISO indicates low ambient light for `FlashMode.auto` fallback. */
    fun isSceneLowLight(referenceLumaY: Double, latestPreviewIso: Int?): Boolean =
        referenceLumaY < AUTO_FLASH_LOW_LUMA_THRESHOLD_Y ||
            (latestPreviewIso != null && latestPreviewIso >= AUTO_FLASH_HIGH_ISO_THRESHOLD)

    /** True when an AE precapture scan should run prior to firing a still capture. */
    fun requiresAePrecaptureForStill(
        aeMode: Int,
        flashMode: FlashModeWire,
        supportsFlash: Boolean,
        isBurstOrBracket: Boolean,
        duringVideoRecording: Boolean,
    ): Boolean =
        supportsFlash &&
            !isBurstOrBracket &&
            !duringVideoRecording &&
            flashMode.wantsStillStrobe &&
            (aeMode == CameraMetadata.CONTROL_AE_MODE_ON_AUTO_FLASH ||
                aeMode == CameraMetadata.CONTROL_AE_MODE_ON_ALWAYS_FLASH)
}
