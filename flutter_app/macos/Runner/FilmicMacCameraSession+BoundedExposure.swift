import AVFoundation
import CoreGraphics
import Foundation

@available(macOS 10.15, *)
extension MacCameraSession {
  /// Returns `true` only when bounded auto-exposure guardrails or auto-flash metering are active,
  /// manual exposure and AE lock are off, and the `minBoundedAeUpdateIntervalS` cooldown has
  /// elapsed (across both clamped and unclamped frames), avoiding a per-frame
  /// `CVPixelBufferLockBaseAddress` read on normal preview frames.
  func shouldSamplePreviewLuma(now: CFAbsoluteTime) -> Bool {
    stateLock.lock()
    defer { stateLock.unlock() }
    let autoFlashActive = flashConfiguration.flashMode == .auto
    guard !manualSensorActive, !aeAfLocked, !tapExposurePinned,
      (hasAutoExposureLimits || autoFlashActive)
    else {
      return false
    }
    guard now - lastLumaSampleTime >= FilmicMacCaptureConstants.minBoundedAeUpdateIntervalS else {
      return false
    }
    if isBoundedCustomExposureActive && hasAutoExposureLimits {
      guard now - lastBoundedAeUpdateTime >= FilmicMacCaptureConstants.minBoundedAeUpdateIntervalS
      else {
        return false
      }
    }
    lastLumaSampleTime = now
    return true
  }

  /// Stores auto-exposure guardrail bounds (`Min ISO`, `Max ISO`, `Fastest Shutter`, `Slowest Shutter`)
  /// and clamps or releases the active exposure state when not in manual sensor override (`S31.2`).
  func setAutoExposureLimits(
    minIso: Int?,
    maxIso: Int?,
    minExposureTimeNs: Int64?,
    maxExposureTimeNs: Int64?
  ) throws -> [String: Any] {
    stateLock.lock()
    minIsoLimit = (minIso ?? 0) > 0 ? minIso : nil
    maxIsoLimit = (maxIso ?? 0) > 0 ? maxIso : nil
    minExposureTimeNsLimit = (minExposureTimeNs ?? 0) > 0 ? minExposureTimeNs : nil
    maxExposureTimeNsLimit = (maxExposureTimeNs ?? 0) > 0 ? maxExposureTimeNs : nil
    lastLumaSampleTime = -FilmicMacCaptureConstants.minBoundedAeUpdateIntervalS
    let shouldReconcile = !manualSensorActive && !aeAfLocked && !tapExposurePinned
    let hasLimits = hasAutoExposureLimits
    let wasBounded = isBoundedCustomExposureActive
    if shouldReconcile {
      if !hasLimits {
        isBoundedCustomExposureActive = false
      } else {
        let bounded = enforceBoundedExposure(
          meteredExposureTimeNs: latestMeteredExposureTimeNs,
          meteredIso: latestMeteredIso
        )
        exposureTimeNs = bounded.exposureTimeNs
        iso = bounded.iso
        isBoundedCustomExposureActive = bounded.clamped
      }
    }
    let state = controlStateMap()
    stateLock.unlock()
    if shouldReconcile && !hasLimits && wasBounded {
      try withLockedDevice { dev in
        Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
      }
    }
    return state
  }

  /// Samples a fast 16x16 grid of Rec.709 luma (`[0.0, 255.0]`) from a `32BGRA` `CVPixelBuffer`.
  static func samplePixelBufferLumaY(_ pixelBuffer: CVImageBuffer?) -> Double? {
    guard let buf = pixelBuffer else { return nil }
    let width = CVPixelBufferGetWidth(buf)
    let height = CVPixelBufferGetHeight(buf)
    guard width > 0 && height > 0 else { return nil }
    CVPixelBufferLockBaseAddress(buf, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(buf, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(buf) else { return nil }
    let bytesPerRow = CVPixelBufferGetBytesPerRow(buf)
    let ptr = base.assumingMemoryBound(to: UInt8.self)
    let stepX = max(1, width / FilmicMacCaptureConstants.lumaSampleGridSteps)
    let stepY = max(1, height / FilmicMacCaptureConstants.lumaSampleGridSteps)
    var sum = 0.0
    var count = 0
    var y = stepY / 2
    while y < height {
      let rowOffset = y * bytesPerRow
      var x = stepX / 2
      while x < width {
        let px = rowOffset + x * FilmicMacCaptureConstants.rgbaChannels
        let b = Double(ptr[px])
        let g = Double(ptr[px + 1])
        let r = Double(ptr[px + 2])
        sum += FilmicMacCaptureConstants.lumaWeightR * r
          + FilmicMacCaptureConstants.lumaWeightG * g
          + FilmicMacCaptureConstants.lumaWeightB * b
        count += 1
        x += stepX
      }
      y += stepY
    }
    return count > 0 ? (sum / Double(count)) : nil
  }

  /// Estimates unconstrained scene-metered `(exposureTimeNs, iso)` from live frame luma.
  static func estimateSceneMeteredExposureFromLuma(
    appliedExposureTimeNs: Int64,
    appliedIso: Int,
    measuredLumaY: Double,
    targetLumaY: Double
  ) -> (exposureTimeNs: Int64, iso: Int) {
    let sMin = FilmicMacCaptureConstants.minExposureTimeNs
    let sMax = FilmicMacCaptureConstants.maxExposureTimeNs
    let iMin = FilmicMacCaptureConstants.minIso
    let iMax = FilmicMacCaptureConstants.maxIso
    let safeExp = min(max(appliedExposureTimeNs, sMin), sMax)
    let safeIso = min(max(appliedIso, iMin), iMax)
    let safeTarget = targetLumaY.isFinite
      ? min(
        max(targetLumaY, FilmicMacCaptureConstants.minReferenceLumaY),
        FilmicMacCaptureConstants.maxReferenceLumaY
      )
      : FilmicMacCaptureConstants.defaultReferenceLumaY
    let safeMeasured = measuredLumaY.isFinite
      ? max(measuredLumaY, FilmicMacCaptureConstants.minMeasuredLumaY)
      : safeTarget
    let ratio = min(
      max(safeTarget / safeMeasured, FilmicMacCaptureConstants.minLumaRatioStep),
      FilmicMacCaptureConstants.maxLumaRatioStep
    )
    let energy = Double(safeExp) * Double(safeIso) * ratio
    let kneeNs = min(max(FilmicMacCaptureConstants.defaultHandheldKneeNs, sMin), sMax)
    let shutterAtBase = Int64((energy / Double(iMin)).rounded())
    if shutterAtBase <= kneeNs {
      let clampedExp = min(max(shutterAtBase, sMin), sMax)
      let solvedIso = min(max(Int((energy / Double(clampedExp)).rounded()), iMin), iMax)
      return (clampedExp, solvedIso)
    }
    let isoAtKnee = Int((energy / Double(kneeNs)).rounded())
    if isoAtKnee <= iMax {
      return (kneeNs, min(max(isoAtKnee, iMin), iMax))
    }
    let slowExp = min(max(Int64((energy / Double(iMax)).rounded()), sMin), sMax)
    return (slowExp, iMax)
  }

  /// Evaluates whether a clamped bounded-AE session can safely release back to continuous AE.
  func evaluateClampedAeRelease(meteredExposureTimeNs: Int64, meteredIso: Int) -> Bool {
    guard hasAutoExposureLimits else { return true }
    let hPlus = 1.0 + FilmicMacCaptureConstants.clampReleaseHysteresisRatio
    let hMinus = 1.0 - FilmicMacCaptureConstants.clampReleaseHysteresisRatio
    if let minNs = minExposureTimeNsLimit,
      meteredExposureTimeNs < Int64(ceil(Double(minNs) * hPlus))
    {
      return false
    }
    if let maxNs = maxExposureTimeNsLimit,
      meteredExposureTimeNs > Int64(floor(Double(maxNs) * hMinus))
    {
      return false
    }
    if let loIso = minIsoLimit, meteredIso < Int(ceil(Double(loIso) * hPlus)) {
      return false
    }
    if let hiIso = maxIsoLimit, meteredIso > Int(floor(Double(hiIso) * hMinus)) {
      return false
    }
    return true
  }

  /// Continuously updates scene metering from preview luma and enforces or releases AE guardrails.
  func onPreviewLumaSampled(meanY: Double, now: CFAbsoluteTime) -> Bool {
    guard meanY.isFinite && meanY > 0.0 else { return false }
    stateLock.lock()
    if manualSensorActive || aeAfLocked || tapExposurePinned {
      stateLock.unlock()
      return false
    }
    let hasLimits = hasAutoExposureLimits
    if !hasLimits || !isBoundedCustomExposureActive {
      referenceConvergedLumaY = min(
        max(
          0.85 * referenceConvergedLumaY + 0.15 * meanY,
          FilmicMacCaptureConstants.minReferenceLumaY
        ),
        FilmicMacCaptureConstants.maxReferenceLumaY
      )
      if !hasLimits {
        stateLock.unlock()
        return false
      }
    }
    guard now - lastBoundedAeUpdateTime >= FilmicMacCaptureConstants.minBoundedAeUpdateIntervalS else {
      stateLock.unlock()
      return false
    }
    let metered = Self.estimateSceneMeteredExposureFromLuma(
      appliedExposureTimeNs: exposureTimeNs,
      appliedIso: iso,
      measuredLumaY: meanY,
      targetLumaY: referenceConvergedLumaY
    )
    latestMeteredExposureTimeNs = metered.exposureTimeNs
    latestMeteredIso = metered.iso
    if isBoundedCustomExposureActive
      && evaluateClampedAeRelease(
        meteredExposureTimeNs: metered.exposureTimeNs, meteredIso: metered.iso)
    {
      isBoundedCustomExposureActive = false
      exposureTimeNs = metered.exposureTimeNs
      iso = metered.iso
      lastBoundedAeUpdateTime = now
      stateLock.unlock()
      withBestEffortLockedDevice { dev in
        Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
      }
      return true
    }
    let bounded = enforceBoundedExposure(
      meteredExposureTimeNs: metered.exposureTimeNs,
      meteredIso: metered.iso
    )
    exposureTimeNs = bounded.exposureTimeNs
    iso = bounded.iso
    isBoundedCustomExposureActive = bounded.clamped
    lastBoundedAeUpdateTime = now
    stateLock.unlock()
    return true
  }

  /// Clamps `(meteredExposureTimeNs, meteredIso)` to the active auto-exposure guardrails
  /// while attempting ISO/shutter reciprocal recovery.
  func enforceBoundedExposure(
    meteredExposureTimeNs: Int64,
    meteredIso: Int
  ) -> (exposureTimeNs: Int64, iso: Int, clamped: Bool) {
    guard hasAutoExposureLimits else {
      return (meteredExposureTimeNs, meteredIso, false)
    }
    let loIso = max(
      FilmicMacCaptureConstants.minIso,
      minIsoLimit ?? FilmicMacCaptureConstants.minIso
    )
    let hiIso = min(
      FilmicMacCaptureConstants.maxIso,
      maxIsoLimit ?? FilmicMacCaptureConstants.maxIso
    )
    let loNs = max(
      FilmicMacCaptureConstants.minExposureTimeNs,
      minExposureTimeNsLimit ?? FilmicMacCaptureConstants.minExposureTimeNs
    )
    let hiNs = min(
      FilmicMacCaptureConstants.maxExposureTimeNs,
      maxExposureTimeNsLimit ?? FilmicMacCaptureConstants.maxExposureTimeNs
    )
    let safeHiIso = max(loIso, hiIso)
    let safeHiNs = max(loNs, hiNs)

    let targetEv = Double(max(1, meteredExposureTimeNs)) * Double(max(1, meteredIso))
    var outNs = min(max(meteredExposureTimeNs, loNs), safeHiNs)
    var outIso = min(max(meteredIso, loIso), safeHiIso)
    var clamped = (outNs != meteredExposureTimeNs) || (outIso != meteredIso)

    if outNs != meteredExposureTimeNs {
      let neededIso = Int((targetEv / Double(max(1, outNs))).rounded())
      let recoveredIso = min(max(neededIso, loIso), safeHiIso)
      if recoveredIso != outIso {
        clamped = true
      }
      outIso = recoveredIso
    } else if outIso != meteredIso {
      let maxRecoveryNs = maxExposureTimeNsLimit != nil
        ? safeHiNs
        : FilmicMacCaptureConstants.maxExposureTimeNs
      let neededNs = Int64((targetEv / Double(max(1, outIso))).rounded())
      let recoveredNs = min(max(neededNs, loNs), maxRecoveryNs)
      if recoveredNs != outNs {
        clamped = true
      }
      outNs = recoveredNs
    }
    return (outNs, outIso, clamped)
  }
}
