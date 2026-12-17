import AVFoundation
import Foundation

/// Bounded auto-exposure guardrails (`Min ISO`, `Max ISO`, `Fastest Shutter`, `Slowest Shutter`)
/// for iOS `ActiveCameraSession` (`S31.2`).
extension ActiveCameraSession {
  private static let minSensorExposureSeconds = 1e-6
  private static let defaultHandheldKneeSeconds = 1.0 / 60.0
  private static let maxOffsetClampEv = 8.0
  private static let boundedAeOffsetDeadbandEv = 0.10
  private static let clampEnterToleranceRatio = 0.005
  private static let clampReleaseHysteresisRatio = 0.05
  private static let shutterDeltaEpsilonSeconds = 1e-7

  func setAutoExposureLimits(
    minExposureTimeNs: Int64,
    maxExposureTimeNs: Int64,
    minIso: Int,
    maxIso: Int
  ) throws -> Bool {
    boundedAeLock.lock()
    aeMinExposureTimeNs = max(0, minExposureTimeNs)
    aeMaxExposureTimeNs = max(0, maxExposureTimeNs)
    aeMinIso = max(0, minIso)
    aeMaxIso = max(0, maxIso)
    let manualActive = isManualExposureActive
    boundedAeLock.unlock()
    guard !manualActive else { return true }
    try withLockedDevice { dev in
      self.boundedAeLock.lock()
      defer { self.boundedAeLock.unlock() }
      self.applyPhotoPreviewFrameRateFloorLocked(
        on: dev,
        manualExposureActive: false,
        maxExposureTimeNs: self.aeMaxExposureTimeNs
      )
      if self.hasAutoExposureLimits {
        self.applyBoundedExposureLocked(on: dev, forceCustom: false)
      } else {
        self.isBoundedCustomExposureActive = false
        self.needsBoundedExposureBiasReapply = false
        self.latestMeteredExposureTimeNs = nil
        self.latestMeteredIso = nil
        if !self.aeAfExplicitlyLocked {
          Self.applyPreferredExposureMode(dev, preferSingleShot: self.isTapExposurePinned)
        }
      }
    }
    return true
  }

  func enforceBoundedAutoExposureIfNeeded() {
    guard !afAssistPulseActive, !isShutterCapturePendingNow else { return }
    boundedAeLock.lock()
    let manualActive = isManualExposureActive
    let shutterAngleLocked = isSdrShutterAngleLocked
    let explicitlyLocked = aeAfExplicitlyLocked
    let tapAePinned = isTapExposurePinned
    let biasReapply = needsBoundedExposureBiasReapply
    let hasLimits = hasAutoExposureLimits
    let currentlyBounded = isBoundedCustomExposureActive
    boundedAeLock.unlock()
    guard !manualActive, !shutterAngleLocked, !explicitlyLocked else { return }
    guard hasLimits else {
      if currentlyBounded {
        withBestEffortLockedDevice { dev in
          self.boundedAeLock.lock()
          self.isBoundedCustomExposureActive = false
          self.needsBoundedExposureBiasReapply = false
          self.latestMeteredExposureTimeNs = nil
          self.latestMeteredIso = nil
          let holdSingleShot = self.isTapExposurePinned
          self.boundedAeLock.unlock()
          Self.applyPreferredExposureMode(dev, preferSingleShot: holdSingleShot)
        }
      }
      return
    }
    if tapAePinned && currentlyBounded && !biasReapply {
      return
    }
    guard !device.isAdjustingExposure else { return }
    let offsetEv = device.exposureTargetOffset.isFinite ? Double(device.exposureTargetOffset) : 0.0
    boundedAeLock.lock()
    let target = computeBoundedCustomExposure(for: device, forceCustom: false)
    let activeNow = isBoundedCustomExposureActive
    boundedAeLock.unlock()
    if let (targetDuration, targetIso) = target {
      guard !activeNow || biasReapply || abs(offsetEv) > Self.boundedAeOffsetDeadbandEv else {
        return
      }
      withBestEffortLockedDevice { dev in
        guard dev.isExposureModeSupported(.custom) else { return }
        self.boundedAeLock.lock()
        self.isBoundedCustomExposureActive = true
        self.needsBoundedExposureBiasReapply = false
        self.boundedAeLock.unlock()
        dev.setExposureModeCustom(duration: targetDuration, iso: targetIso, completionHandler: nil)
      }
    } else if activeNow || device.exposureMode == .custom {
      // Scene lighting returned within safe guardrail bounds: restore continuous AE
      // (or single-shot hold when a tap-to-meter point is still pinned).
      withBestEffortLockedDevice { dev in
        self.boundedAeLock.lock()
        self.isBoundedCustomExposureActive = false
        self.needsBoundedExposureBiasReapply = false
        let holdSingleShot = self.isTapExposurePinned
        self.boundedAeLock.unlock()
        Self.applyPreferredExposureMode(dev, preferSingleShot: holdSingleShot)
      }
    }
  }

  func applyBoundedExposureLocked(on dev: AVCaptureDevice, forceCustom: Bool) {
    needsBoundedExposureBiasReapply = false
    if let (targetDuration, targetIso) = computeBoundedCustomExposure(
      for: dev, forceCustom: forceCustom), dev.isExposureModeSupported(.custom)
    {
      isBoundedCustomExposureActive = true
      dev.setExposureModeCustom(duration: targetDuration, iso: targetIso, completionHandler: nil)
    } else if !forceCustom {
      isBoundedCustomExposureActive = false
      Self.applyPreferredExposureMode(dev, preferSingleShot: isTapExposurePinned)
    }
  }

  private struct BoundedAeBounds {
    let sMin: Double
    let sMax: Double
    let fastestS: Double
    let slowestS: Double
    let iMin: Double
    let iMax: Double
    let floorIso: Double
    let ceilIso: Double
    let hasFastestGuard: Bool
    let hasSlowestGuard: Bool
    let hasFloorIso: Bool
    let hasCeilIso: Bool

    var isPinnedAxis: Bool {
      let pinnedShutter =
        hasFastestGuard && hasSlowestGuard
        && abs(fastestS - slowestS) <= ActiveCameraSession.shutterDeltaEpsilonSeconds
      let pinnedIso = hasFloorIso && hasCeilIso && abs(floorIso - ceilIso) <= 0.5
      return pinnedShutter || pinnedIso
    }
  }

  /// Evaluates whether a clamped `.custom` exposure session has returned safely inside
  /// all active guardrails (with release hysteresis) and can restore `.continuousAutoExposure`.
  private static func evaluateClampedAeRelease(
    meteredSec: Double,
    meteredIso: Double,
    bounds: BoundedAeBounds
  ) -> Bool {
    if bounds.isPinnedAxis {
      return false
    }
    let hPlus = 1.0 + clampReleaseHysteresisRatio
    let hMinus = 1.0 - clampReleaseHysteresisRatio
    return !(bounds.hasFastestGuard && bounds.fastestS < bounds.sMax && meteredSec < bounds.fastestS * hPlus)
      && !(bounds.hasSlowestGuard && bounds.slowestS > bounds.sMin && meteredSec > bounds.slowestS * hMinus)
      && !(bounds.hasFloorIso && bounds.floorIso < bounds.iMax && meteredIso < bounds.floorIso * hPlus)
      && !(bounds.hasCeilIso && bounds.ceilIso > bounds.iMin && meteredIso > bounds.ceilIso * hMinus)
  }

  private func resolveBoundedAeBounds(for format: AVCaptureDevice.Format) -> BoundedAeBounds {
    let sMin = max(Self.minSensorExposureSeconds, CMTimeGetSeconds(format.minExposureDuration))
    let sMax = max(sMin, CMTimeGetSeconds(format.maxExposureDuration))
    let hasFastest = aeMinExposureTimeNs > 0
    let fastestS = hasFastest
      ? min(max(Double(aeMinExposureTimeNs) / FilmicIosCaptureConstants.nanosPerSecond, sMin), sMax)
      : sMin
    let hasSlowest = aeMaxExposureTimeNs > 0
    let slowestS = hasSlowest
      ? min(max(Double(aeMaxExposureTimeNs) / FilmicIosCaptureConstants.nanosPerSecond, fastestS), sMax)
      : sMax
    let iMin = max(1.0, Double(format.minISO))
    let iMax = max(iMin, Double(format.maxISO))
    let floorIso = aeMinIso > 0 ? min(max(Double(aeMinIso), iMin), iMax) : iMin
    let ceilIso = aeMaxIso > 0 ? min(max(Double(aeMaxIso), floorIso), iMax) : iMax
    return BoundedAeBounds(
      sMin: sMin, sMax: sMax, fastestS: fastestS, slowestS: slowestS, iMin: iMin, iMax: iMax,
      floorIso: floorIso, ceilIso: ceilIso, hasFastestGuard: hasFastest,
      hasSlowestGuard: hasSlowest, hasFloorIso: aeMinIso > 0, hasCeilIso: aeMaxIso > 0)
  }

  private func computeBoundedCustomExposure(
    for dev: AVCaptureDevice,
    forceCustom: Bool
  ) -> (CMTime, Float)? {
    guard hasAutoExposureLimits else { return nil }
    let b = resolveBoundedAeBounds(for: dev.activeFormat)
    let curSec = CMTimeGetSeconds(dev.exposureDuration)
    let curIso = Double(dev.iso)
    guard curSec.isFinite && curSec > 0.0 && curIso.isFinite && curIso > 0.0 else { return nil }
    let isCurrentlyClamped = isBoundedCustomExposureActive || dev.exposureMode == .custom
    let offsetEv = dev.exposureTargetOffset.isFinite ? Double(dev.exposureTargetOffset) : 0.0
    let evScale = isCurrentlyClamped
      ? pow(2.0, -min(max(offsetEv, -Self.maxOffsetClampEv), Self.maxOffsetClampEv)) : 1.0
    let targetEnergy = curSec * curIso * evScale

    let kneeS = min(max(Self.defaultHandheldKneeSeconds, b.sMin), b.sMax)
    let (meteredSec, meteredIso): (Double, Double)
    if targetEnergy / b.iMin <= kneeS {
      let s = min(max(targetEnergy / b.iMin, b.sMin), b.sMax)
      (meteredSec, meteredIso) = (s, min(max(targetEnergy / s, b.iMin), b.iMax))
    } else if targetEnergy / kneeS <= b.iMax {
      (meteredSec, meteredIso) = (kneeS, min(max(targetEnergy / kneeS, b.iMin), b.iMax))
    } else {
      (meteredSec, meteredIso) = (min(max(targetEnergy / b.iMax, b.sMin), b.sMax), b.iMax)
    }
    latestMeteredExposureTimeNs = Int((meteredSec * FilmicIosCaptureConstants.nanosPerSecond).rounded())
    latestMeteredIso = Int(meteredIso.rounded())

    let checkSec = isCurrentlyClamped ? meteredSec : curSec
    let checkIso = isCurrentlyClamped ? meteredIso : curIso
    if !forceCustom && !b.isPinnedAxis {
      if isCurrentlyClamped {
        if Self.evaluateClampedAeRelease(meteredSec: checkSec, meteredIso: checkIso, bounds: b) {
          return nil
        }
      } else {
        let (lo, hi) = (1.0 - Self.clampEnterToleranceRatio, 1.0 + Self.clampEnterToleranceRatio)
        if checkSec >= b.fastestS * lo && checkSec <= b.slowestS * hi
          && checkIso >= b.floorIso * lo && checkIso <= b.ceilIso * hi
        {
          return nil
        }
      }
    }
    var shutterS = min(max(checkSec, b.fastestS), b.slowestS)
    var isoF = abs(shutterS - checkSec) > Self.shutterDeltaEpsilonSeconds
      ? (targetEnergy / shutterS) : checkIso
    if isoF > b.ceilIso {
      isoF = b.ceilIso
      shutterS = min(max(targetEnergy / isoF, b.fastestS), b.hasSlowestGuard ? b.slowestS : b.sMax)
    } else if isoF < b.floorIso {
      isoF = b.floorIso
      shutterS = min(max(targetEnergy / isoF, b.fastestS), b.slowestS)
    }
    let resolvedS = min(max(shutterS, b.fastestS), max(b.slowestS, b.fastestS))
    let resolvedIso = Float(min(max(isoF, b.floorIso), b.ceilIso))
    return (
      CMTime(seconds: resolvedS, preferredTimescale: FilmicIosCaptureConstants.exposureTimescale),
      resolvedIso
    )
  }
}
