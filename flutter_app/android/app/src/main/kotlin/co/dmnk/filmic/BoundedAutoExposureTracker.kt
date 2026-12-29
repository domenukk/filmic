package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraMetadata
import kotlin.math.abs

/**
 * Hardware sensor exposure-time (ns) and ISO sensitivity bounds extracted from
 * [CameraCharacteristics] for bounded auto-exposure and manual sensor clamping.
 */
internal data class SensorExposureBounds(
    val minExposureTimeNs: Long,
    val maxExposureTimeNs: Long,
    val minIso: Int,
    val maxIso: Int,
) {
    companion object {
        fun fromSelection(selection: CameraSelection): SensorExposureBounds? {
            if (!StillRequests.supportsManualSensor(selection.characteristics, selection.logicalCharacteristics)) {
                return null
            }
            val expRange = selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
                ?: selection.logicalCharacteristics.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
                ?: return null
            val isoRange = selection.characteristics.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
                ?: selection.logicalCharacteristics.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
                ?: return null
            return SensorExposureBounds(
                minExposureTimeNs = expRange.lower,
                maxExposureTimeNs = expRange.upper,
                minIso = isoRange.lower,
                maxIso = isoRange.upper,
            )
        }
    }
}

/**
 * Tracks live preview metering, manual sensor exposure overrides, and bounded auto-exposure
 * guardrails (`Min/Max ISO`, `Fastest/Slowest Shutter`, `1/f` floor) for [ActiveCameraSession].
 */
internal class BoundedAutoExposureTracker {
    @Volatile var manualExposureTimeNs: Long? = null
        private set

    @Volatile var manualIso: Int? = null
        private set

    @Volatile private var aeMinExposureTimeNs: Long = 0L
    @Volatile private var aeMaxExposureTimeNs: Long = 0L
    @Volatile private var aeMinIso: Int = 0
    @Volatile private var aeMaxIso: Int = 0

    @Volatile var boundedAeExposureTimeNs: Long? = null
        private set

    @Volatile var boundedAeIso: Int? = null
        private set

    @Volatile var referenceConvergedLumaY: Double = DEFAULT_REFERENCE_LUMA_Y
        private set

    @Volatile private var hasSampledReferenceLuma: Boolean = false
    @Volatile private var lastBoundedAeUpdateElapsedMs: Long = 0L
    @Volatile private var lastLumaSampleElapsedMs: Long = UNSET_ELAPSED_MS
    @Volatile private var clampedAeSensorConfirmed: Boolean = false

    @Volatile var latestPreviewExposureTimeNs: Long? = null
        private set

    @Volatile var latestPreviewIso: Int? = null
        private set

    @Volatile var latestPreviewPostRawSensitivityBoost: Int = NEUTRAL_POST_RAW_SENSITIVITY_BOOST
        private set

    val isManualExposureActive: Boolean
        get() = manualExposureTimeNs != null && manualIso != null

    val hasAutoExposureLimits: Boolean
        get() = aeMinExposureTimeNs > 0L || aeMaxExposureTimeNs > 0L || aeMinIso > 0 || aeMaxIso > 0

    val isBoundedAutoExposureActive: Boolean
        get() = !isManualExposureActive && boundedAeExposureTimeNs != null && boundedAeIso != null

    val effectiveSensorOverride: Pair<Long, Int>?
        get() {
            val expNs = manualExposureTimeNs ?: boundedAeExposureTimeNs
            val isoVal = manualIso ?: boundedAeIso
            return if (expNs != null && isoVal != null) expNs to isoVal else null
        }

    fun shouldSamplePreviewLuma(
        nowElapsedMs: Long,
        isClosed: Boolean,
        aeLocked: Boolean,
        afAssistPulseActive: Boolean,
        autoFlashActive: Boolean,
    ): Boolean {
        if (isClosed || isManualExposureActive || aeLocked || afAssistPulseActive) {
            return false
        }
        val elapsedSinceSampleMs = nowElapsedMs - lastLumaSampleElapsedMs
        if (elapsedSinceSampleMs < MIN_BOUNDED_AE_UPDATE_INTERVAL_MS) {
            return false
        }
        val clamped = boundedAeExposureTimeNs != null && boundedAeIso != null
        if (clamped && hasAutoExposureLimits) {
            val elapsedSinceClampMs = nowElapsedMs - lastBoundedAeUpdateElapsedMs
            val confirmedReady = clampedAeSensorConfirmed &&
                elapsedSinceClampMs >= MIN_BOUNDED_AE_UPDATE_INTERVAL_MS
            val unconfirmedAutoFlashFallback = autoFlashActive &&
                !clampedAeSensorConfirmed &&
                elapsedSinceClampMs >= AUTO_FLASH_UNCONFIRMED_FALLBACK_MS &&
                elapsedSinceSampleMs >= AUTO_FLASH_UNCONFIRMED_FALLBACK_MS
            if (!confirmedReady && !unconfirmedAutoFlashFallback) {
                return false
            }
            lastLumaSampleElapsedMs = nowElapsedMs
            return true
        }
        if (!hasAutoExposureLimits && !autoFlashActive) {
            if (elapsedSinceSampleMs < UNCLAMPED_REFERENCE_LUMA_INTERVAL_MS) {
                return false
            }
            lastLumaSampleElapsedMs = nowElapsedMs
            return true
        }
        lastLumaSampleElapsedMs = nowElapsedMs
        return true
    }

    fun resetBoundedAeIfNeeded() {
        boundedAeExposureTimeNs = null
        boundedAeIso = null
        clampedAeSensorConfirmed = false
    }

    fun clearManualExposure() {
        manualExposureTimeNs = null
        manualIso = null
    }

    fun recordCaptureResultExposure(
        sensorExposureTimeNs: Long?,
        sensorSensitivityIso: Int?,
        postRawSensitivityBoost: Int?,
        controlAeMode: Int?,
        afAssistPulseActive: Boolean,
    ) {
        if (!isBoundedAutoExposureActive && !afAssistPulseActive) {
            clampedAeSensorConfirmed = false
            if (sensorExposureTimeNs != null && sensorExposureTimeNs > 0L) {
                latestPreviewExposureTimeNs = sensorExposureTimeNs
            }
            if (sensorSensitivityIso != null && sensorSensitivityIso > 0) {
                latestPreviewIso = sensorSensitivityIso
            }
            if (postRawSensitivityBoost != null && postRawSensitivityBoost > 0) {
                latestPreviewPostRawSensitivityBoost = postRawSensitivityBoost
            }
        } else if (controlAeMode == CameraMetadata.CONTROL_AE_MODE_OFF) {
            clampedAeSensorConfirmed = true
        }
    }

    fun setAutoExposureLimits(
        minExposureTimeNs: Long,
        maxExposureTimeNs: Long,
        minIso: Int,
        maxIso: Int,
        sensorBounds: SensorExposureBounds?,
        nowElapsedMs: Long,
    ) {
        aeMinExposureTimeNs = minExposureTimeNs.coerceAtLeast(0L)
        aeMaxExposureTimeNs = maxExposureTimeNs.coerceAtLeast(0L)
        aeMinIso = minIso.coerceAtLeast(0)
        aeMaxIso = maxIso.coerceAtLeast(0)
        lastLumaSampleElapsedMs = UNSET_ELAPSED_MS
        if (!hasAutoExposureLimits || isManualExposureActive) {
            resetBoundedAeIfNeeded()
        } else {
            evaluateBoundedExposure(
                sensorBounds = sensorBounds,
                forceResolve = boundedAeExposureTimeNs != null,
                nowElapsedMs = nowElapsedMs,
            )
        }
    }

    fun enforceForVideo(
        preferredExposureTimeNs: Long?,
        sensorBounds: SensorExposureBounds?,
        nowElapsedMs: Long,
    ): Boolean {
        if (!hasAutoExposureLimits || isManualExposureActive) {
            return false
        }
        if (latestPreviewExposureTimeNs == null && preferredExposureTimeNs != null && preferredExposureTimeNs > 0L) {
            latestPreviewExposureTimeNs = preferredExposureTimeNs
        }
        evaluateBoundedExposure(
            sensorBounds = sensorBounds,
            forceResolve = true,
            nowElapsedMs = nowElapsedMs,
        )
        return true
    }

    fun applyManualSensorExposureLocked(
        exposureTimeNs: Long,
        iso: Int,
        sensorBounds: SensorExposureBounds?,
        nowElapsedMs: Long,
    ): Boolean {
        if (exposureTimeNs <= 0L || iso <= 0) {
            manualExposureTimeNs = null
            manualIso = null
            if (hasAutoExposureLimits) {
                evaluateBoundedExposure(
                    sensorBounds = sensorBounds,
                    forceResolve = false,
                    nowElapsedMs = nowElapsedMs,
                )
            } else {
                resetBoundedAeIfNeeded()
            }
            return true
        }
        val bounds = sensorBounds ?: return false
        manualExposureTimeNs = exposureTimeNs.coerceIn(bounds.minExposureTimeNs, bounds.maxExposureTimeNs)
        manualIso = iso.coerceIn(bounds.minIso, bounds.maxIso)
        return true
    }

    fun onPreviewLumaSampled(
        meanY: Double,
        nowElapsedMs: Long,
        isClosed: Boolean,
        aeLocked: Boolean,
        afAssistPulseActive: Boolean,
        sensorBounds: SensorExposureBounds?,
    ): Boolean {
        if (!meanY.isFinite() || meanY <= 0.0 || isClosed || isManualExposureActive || aeLocked || afAssistPulseActive) {
            return false
        }
        lastLumaSampleElapsedMs = nowElapsedMs
        val clampedExpNs = boundedAeExposureTimeNs
        val clampedIso = boundedAeIso
        if (clampedExpNs == null || clampedIso == null || !hasAutoExposureLimits) {
            recordReferenceLuma(meanY)
            return false
        }
        if (!clampedAeSensorConfirmed) {
            recordReferenceLuma(meanY)
            return false
        }
        if (nowElapsedMs - lastBoundedAeUpdateElapsedMs < MIN_BOUNDED_AE_UPDATE_INTERVAL_MS) {
            return false
        }
        val bounds = sensorBounds ?: return false
        val estimatedMetered = CameraSessionConfigurer.estimateSceneMeteredExposureFromLuma(
            appliedExposureTimeNs = clampedExpNs,
            appliedIso = clampedIso,
            measuredLumaY = meanY,
            targetLumaY = referenceConvergedLumaY,
            sensorMinExpNs = bounds.minExposureTimeNs,
            sensorMaxExpNs = boundedAutoSensorMaxExpNs(bounds),
            sensorMinIso = bounds.minIso,
            sensorMaxIso = bounds.maxIso,
        )
        latestPreviewExposureTimeNs = estimatedMetered.first
        latestPreviewIso = estimatedMetered.second
        latestPreviewPostRawSensitivityBoost = NEUTRAL_POST_RAW_SENSITIVITY_BOOST
        if (evaluateBoundedExposure(sensorBounds = bounds, forceResolve = false, nowElapsedMs = nowElapsedMs)) {
            lastBoundedAeUpdateElapsedMs = nowElapsedMs
            return true
        }
        return false
    }

    private fun recordReferenceLuma(meanY: Double) {
        val clampedY = meanY.coerceIn(MIN_REFERENCE_LUMA_Y, MAX_REFERENCE_LUMA_Y)
        referenceConvergedLumaY = if (!hasSampledReferenceLuma) {
            hasSampledReferenceLuma = true
            clampedY
        } else {
            (LUMA_EMA_RETENTION * referenceConvergedLumaY + LUMA_EMA_ALPHA * clampedY)
                .coerceIn(MIN_REFERENCE_LUMA_Y, MAX_REFERENCE_LUMA_Y)
        }
    }

    private fun boundedAutoSensorMaxExpNs(bounds: SensorExposureBounds): Long =
        if (aeMaxExposureTimeNs > 0L) {
            bounds.maxExposureTimeNs
        } else {
            bounds.maxExposureTimeNs.coerceAtMost(
                MAX_BOUNDED_AE_AUTO_SHUTTER_NS.coerceAtLeast(bounds.minExposureTimeNs),
            )
        }

    fun evaluateBoundedExposure(
        sensorBounds: SensorExposureBounds?,
        forceResolve: Boolean,
        nowElapsedMs: Long,
    ): Boolean {
        val meteredExpNs = latestPreviewExposureTimeNs ?: return false
        val rawIso = latestPreviewIso ?: return false
        val boost = latestPreviewPostRawSensitivityBoost.coerceAtLeast(NEUTRAL_POST_RAW_SENSITIVITY_BOOST)
        val meteredIso = ((rawIso.toLong() * boost.toLong()) / NEUTRAL_POST_RAW_SENSITIVITY_BOOST_LONG).toInt()
        val wasClamped = boundedAeExposureTimeNs != null && boundedAeIso != null
        val autoSensorMaxExpNs = sensorBounds?.let(::boundedAutoSensorMaxExpNs)
        if (wasClamped && !forceResolve && sensorBounds != null && autoSensorMaxExpNs != null) {
            val shouldRelease = CameraSessionConfigurer.evaluateClampedAeRelease(
                meteredExposureTimeNs = meteredExpNs,
                meteredIso = meteredIso,
                sensorMinExpNs = sensorBounds.minExposureTimeNs,
                sensorMaxExpNs = autoSensorMaxExpNs,
                sensorMinIso = sensorBounds.minIso,
                sensorMaxIso = sensorBounds.maxIso,
                minExposureTimeNs = aeMinExposureTimeNs,
                maxExposureTimeNs = aeMaxExposureTimeNs,
                minIso = aeMinIso,
                maxIso = aeMaxIso,
            )
            if (shouldRelease) {
                resetBoundedAeIfNeeded()
                return true
            }
        }
        val bounded = if (sensorBounds != null && autoSensorMaxExpNs != null) {
            CameraSessionConfigurer.resolveBoundedAutoExposureBounds(
                meteredExposureTimeNs = meteredExpNs,
                meteredIso = meteredIso,
                sensorMinExpNs = sensorBounds.minExposureTimeNs,
                sensorMaxExpNs = autoSensorMaxExpNs,
                sensorMinIso = sensorBounds.minIso,
                sensorMaxIso = sensorBounds.maxIso,
                minExposureTimeNs = aeMinExposureTimeNs,
                maxExposureTimeNs = aeMaxExposureTimeNs,
                minIso = aeMinIso,
                maxIso = aeMaxIso,
                forceResolve = forceResolve || wasClamped,
            )
        } else {
            null
        }
        if (bounded == null) {
            resetBoundedAeIfNeeded()
            return wasClamped
        }
        val prevExpNs = boundedAeExposureTimeNs
        val prevIso = boundedAeIso
        val changed = prevExpNs == null || prevIso == null ||
            abs(bounded.first - prevExpNs).toDouble() > prevExpNs.toDouble() * BOUNDED_AE_DEADBAND_RATIO ||
            abs(bounded.second - prevIso).toDouble() > prevIso.toDouble() * BOUNDED_AE_DEADBAND_RATIO
        if (changed) {
            boundedAeExposureTimeNs = bounded.first
            boundedAeIso = bounded.second
            clampedAeSensorConfirmed = false
            lastBoundedAeUpdateElapsedMs = nowElapsedMs
        }
        return changed
    }

    companion object {
        const val NEUTRAL_POST_RAW_SENSITIVITY_BOOST = 100
        private const val NEUTRAL_POST_RAW_SENSITIVITY_BOOST_LONG = 100L
        const val DEFAULT_REFERENCE_LUMA_Y = 112.0
        const val MIN_REFERENCE_LUMA_Y = 16.0
        const val MAX_REFERENCE_LUMA_Y = 220.0
        const val MIN_BOUNDED_AE_UPDATE_INTERVAL_MS = 180L
        const val UNCLAMPED_REFERENCE_LUMA_INTERVAL_MS = 350L
        const val AUTO_FLASH_UNCONFIRMED_FALLBACK_MS = 250L
        const val MAX_BOUNDED_AE_AUTO_SHUTTER_NS = 250_000_000L
        private const val UNSET_ELAPSED_MS = Long.MIN_VALUE / 2L
        private const val BOUNDED_AE_DEADBAND_RATIO = 0.08
        private const val LUMA_EMA_RETENTION = 0.85
        private const val LUMA_EMA_ALPHA = 0.15
    }
}
