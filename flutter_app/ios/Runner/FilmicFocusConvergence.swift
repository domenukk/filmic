import AVFoundation
import Foundation

// Shared by the iOS and macOS Runner targets.

/// Live constituent aperture & physical-ID telemetry helpers (`B1`, `B6`, `B7`).
enum FilmicApertureTelemetry {
  private static let dedupPrecisionScale = 1_000.0

  static func sanitizedAperture(_ raw: Float) -> Double? {
    let value = Double(raw)
    guard value.isFinite && value > 0.0 else { return nil }
    return value
  }

  /// True only when a single physical camera exposes more than 1 distinct positive f-number.
  static func supportsVariableAperture(forSingleCameraApertures apertures: [Float]) -> Bool {
    var distinctMilliStops = Set<Int>()
    for raw in apertures {
      guard let valid = sanitizedAperture(raw) else { continue }
      distinctMilliStops.insert(Int((valid * dedupPrecisionScale).rounded()))
    }
    return distinctMilliStops.count > FilmicCaptureConstants.minVariableApertureStopCount
  }

  /// Resolves the live active constituent `AVCaptureDevice` on virtual multi-camera /
  /// Continuity Camera streams (`#available(iOS 15.0, macOS 12.0, *)`), falling back to `device`
  /// when non-virtual, and returns its `uniqueID` plus positive `lensAperture` when reported.
  static func resolveActiveConstituent(for device: AVCaptureDevice) -> (
    activePhysicalCameraId: String,
    apertureFNumber: Double?
  ) {
    let constituent: AVCaptureDevice
    if #available(iOS 15.0, macOS 12.0, *), let primary = device.activePrimaryConstituent {
      constituent = primary
    } else {
      constituent = device
    }
    #if os(iOS)
      let aperture =
        sanitizedAperture(constituent.lensAperture) ?? sanitizedAperture(device.lensAperture)
    #else
      let aperture: Double? = nil
    #endif
    return (constituent.uniqueID, aperture)
  }
}

/// Non-blocking KVO autofocus convergence handles shared by iOS and macOS (`AF-07`, `AF-08`).
///
/// Replaces all `Thread.sleep` AF polling loops with event-driven `NSKeyValueObservation` on
/// `AVCaptureDevice.isAdjustingFocus` paired with bounded `DispatchWorkItem` timeouts, guaranteeing
/// single-invocation completion and deterministic KVO + timer cleanup on every exit path.
enum FilmicFocusConvergence {
  /// Returns `true` when `device` supports motorized focus (`.autoFocus` or `.continuousAutoFocus`).
  static func supportsMotorizedFocus(_ device: AVCaptureDevice) -> Bool {
    device.isFocusModeSupported(.autoFocus) || device.isFocusModeSupported(.continuousAutoFocus)
  }

  /// Locks or unlocks `AVCaptureDevice.whiteBalanceMode` (`AF-15`), returning `true` when
  /// `device` supports the requested mode.
  @discardableResult
  static func applyWhiteBalanceLock(on device: AVCaptureDevice, locked: Bool) -> Bool {
    if locked {
      guard device.isWhiteBalanceModeSupported(.locked) else { return false }
      device.whiteBalanceMode = .locked
      return true
    }
    if device.isWhiteBalanceModeSupported(.continuousAutoWhiteBalance) {
      device.whiteBalanceMode = .continuousAutoWhiteBalance
      return true
    }
    if device.isWhiteBalanceModeSupported(.autoWhiteBalance) {
      device.whiteBalanceMode = .autoWhiteBalance
      return true
    }
    return false
  }

  /// Resolves bounded pre-capture AF convergence timeout (`450 ms` normal, `850 ms` when
  /// AF-assist or low-light metering is active).
  static func stillPreCaptureTimeoutSeconds(
    afAssistActive: Bool,
    sceneIsLowLight: Bool
  ) -> TimeInterval {
    (afAssistActive || sceneIsLowLight)
      ? FilmicCaptureConstants.stillAfLowLightTimeoutSeconds
      : FilmicCaptureConstants.stillAfConvergenceTimeoutSeconds
  }

  /// Resolves bounded tap-AF KVO timeout (`700 ms` normal, `1,100 ms` when AF-assist is pulsed).
  static func tapAfTimeoutSeconds(afAssistActive: Bool) -> TimeInterval {
    afAssistActive
      ? FilmicCaptureConstants.tapAfAssistTimeoutSeconds
      : FilmicCaptureConstants.tapAfTimeoutSeconds
  }

  /// Evaluates whether a still capture must wait for an in-flight AF scan before firing.
  static func shouldWaitBeforeStillCapture(
    device: AVCaptureDevice,
    duringVideoRecording: Bool,
    manualFocusActive: Bool
  ) -> Bool {
    guard !duringVideoRecording,
      !manualFocusActive,
      device.focusMode != .locked,
      supportsMotorizedFocus(device)
    else {
      return false
    }
    return device.isAdjustingFocus
  }
}

/// Thread-safe one-shot KVO handle for pre-capture `device.isAdjustingFocus` convergence (`AF-07`).
final class PreCaptureFocusWaitHandle {
  private let lock = NSLock()
  private var finished = false
  private var observation: NSKeyValueObservation?
  private var timeoutWorkItem: DispatchWorkItem?
  private let queue: DispatchQueue
  private let onDone: () -> Void

  private init(queue: DispatchQueue, onDone: @escaping () -> Void) {
    self.queue = queue
    self.onDone = onDone
  }

  /// Waits asynchronously on `queue` when `shouldWaitBeforeStillCapture` is `true`, otherwise
  /// invokes `proceed` synchronously (preserving 0 ms Zero Shutter Lag when already settled).
  @discardableResult
  static func waitIfAdjusting(
    device: AVCaptureDevice,
    duringVideoRecording: Bool,
    manualFocusActive: Bool,
    afAssistActive: Bool,
    sceneIsLowLight: Bool,
    on queue: DispatchQueue,
    proceed: @escaping () -> Void
  ) -> PreCaptureFocusWaitHandle? {
    guard
      FilmicFocusConvergence.shouldWaitBeforeStillCapture(
        device: device,
        duringVideoRecording: duringVideoRecording,
        manualFocusActive: manualFocusActive
      )
    else {
      proceed()
      return nil
    }
    let timeout = FilmicFocusConvergence.stillPreCaptureTimeoutSeconds(
      afAssistActive: afAssistActive,
      sceneIsLowLight: sceneIsLowLight
    )
    let handle = PreCaptureFocusWaitHandle(queue: queue, onDone: proceed)
    handle.start(observing: device, timeoutSeconds: timeout)
    return handle
  }

  private func start(observing device: AVCaptureDevice, timeoutSeconds: TimeInterval) {
    let obs = device.observe(\.isAdjustingFocus, options: [.new]) { [weak self] dev, change in
      let adjusting = change.newValue ?? dev.isAdjustingFocus
      if !adjusting {
        self?.complete()
      }
    }
    let workItem = DispatchWorkItem { [weak self] in
      self?.complete()
    }
    lock.lock()
    if finished {
      lock.unlock()
      obs.invalidate()
      workItem.cancel()
      return
    }
    observation = obs
    timeoutWorkItem = workItem
    lock.unlock()

    // Re-check immediately after attaching KVO to close any TOCTOU settle window.
    if !device.isAdjustingFocus {
      complete()
      return
    }
    queue.asyncAfter(deadline: .now() + max(0.0, timeoutSeconds), execute: workItem)
  }

  private func complete() {
    lock.lock()
    guard !finished else {
      lock.unlock()
      return
    }
    finished = true
    let obs = observation
    let workItem = timeoutWorkItem
    observation = nil
    timeoutWorkItem = nil
    lock.unlock()

    obs?.invalidate()
    workItem?.cancel()
    let callback = onDone
    queue.async(execute: callback)
  }
}

/// Thread-safe one-shot KVO handle for non-blocking discrete tap-AF convergence (`AF-08`).
final class TapFocusKvoWaitHandle {
  private let lock = NSLock()
  private var finished = false
  private var sawAdjusting = false
  private var observation: NSKeyValueObservation?
  private var settleCheckWorkItem: DispatchWorkItem?
  private var timeoutWorkItem: DispatchWorkItem?
  private let queue: DispatchQueue
  private let onFinish: (Bool) -> Void

  init(
    device: AVCaptureDevice,
    afAssistActive: Bool,
    on queue: DispatchQueue,
    onFinish: @escaping (Bool) -> Void
  ) {
    self.queue = queue
    self.onFinish = onFinish
    let timeoutSeconds = FilmicFocusConvergence.tapAfTimeoutSeconds(afAssistActive: afAssistActive)
    start(observing: device, timeoutSeconds: timeoutSeconds)
  }

  private func start(observing device: AVCaptureDevice, timeoutSeconds: TimeInterval) {
    let initiallyAdjusting = device.isAdjustingFocus
    let obs = device.observe(\.isAdjustingFocus, options: [.new]) { [weak self] dev, change in
      guard let self = self else { return }
      let adjusting = change.newValue ?? dev.isAdjustingFocus
      self.handleFocusAdjustmentChange(adjusting: adjusting)
    }
    let settleCheck = DispatchWorkItem { [weak self, weak device] in
      guard let self = self else { return }
      let stillIdle = !(device?.isAdjustingFocus ?? false)
      if self.shouldCompleteAtSettleGrace(deviceIdle: stillIdle) {
        self.finish(converged: true)
      }
    }
    let timeout = DispatchWorkItem { [weak self, weak device] in
      let settled = !(device?.isAdjustingFocus ?? false)
      self?.finish(converged: settled)
    }

    lock.lock()
    sawAdjusting = sawAdjusting || initiallyAdjusting
    if finished {
      lock.unlock()
      obs.invalidate()
      settleCheck.cancel()
      timeout.cancel()
      return
    }
    let hasStartedAdjusting = sawAdjusting
    observation = obs
    settleCheckWorkItem = settleCheck
    timeoutWorkItem = timeout
    lock.unlock()

    // Re-check immediately after attaching KVO to close any TOCTOU settle window.
    if hasStartedAdjusting && !device.isAdjustingFocus {
      finish(converged: true)
      return
    }

    queue.asyncAfter(
      deadline: .now() + FilmicCaptureConstants.tapAfSettledGraceSeconds,
      execute: settleCheck
    )
    queue.asyncAfter(deadline: .now() + max(0.0, timeoutSeconds), execute: timeout)
  }

  private func handleFocusAdjustmentChange(adjusting: Bool) {
    var shouldComplete = false
    lock.lock()
    if !finished {
      if adjusting {
        sawAdjusting = true
      } else if sawAdjusting {
        shouldComplete = true
      }
    }
    lock.unlock()
    if shouldComplete {
      finish(converged: true)
    }
  }

  private func shouldCompleteAtSettleGrace(deviceIdle: Bool) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    return !finished && !sawAdjusting && deviceIdle
  }

  /// Supersedes or completes the pending tap-AF KVO scan exactly once.
  @discardableResult
  func finish(converged: Bool) -> Bool {
    lock.lock()
    guard !finished else {
      lock.unlock()
      return false
    }
    finished = true
    let obs = observation
    let settleItem = settleCheckWorkItem
    let timeoutItem = timeoutWorkItem
    observation = nil
    settleCheckWorkItem = nil
    timeoutWorkItem = nil
    lock.unlock()

    obs?.invalidate()
    settleItem?.cancel()
    timeoutItem?.cancel()
    let callback = onFinish
    queue.async {
      callback(converged)
    }
    return true
  }
}
