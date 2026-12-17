import AVFoundation
import Foundation

/// Wire representation of iOS `AVCaptureVideoStabilizationMode`.
enum FilmicVideoStabilizationWire: String, Equatable {
  case off
  case standard
  case cinematic
  case cinematicExtended
  case auto

  /// Dart's `VideoStabilizationMode.optical`: lens-shift stabilization only. The lens stabilizer
  /// runs on its own, so no electronic stabilization (and none of its crop) is requested.
  static let dartOpticalWire = "optical"
  /// Dart's `VideoStabilizationMode.electronic`: sensor-crop electronic stabilization.
  static let dartElectronicWire = "electronic"

  init(wireOrDefault wire: String?, fallback: FilmicVideoStabilizationWire) {
    guard let wire = wire else {
      self = fallback
      return
    }
    switch wire {
    case Self.dartOpticalWire:
      self = .off
    case Self.dartElectronicWire:
      self = .standard
    default:
      self = FilmicVideoStabilizationWire(rawValue: wire) ?? fallback
    }
  }

  /// Ordered fallback preference chain for `AVCaptureDevice.Format.isVideoStabilizationModeSupported`.
  var candidateModes: [AVCaptureVideoStabilizationMode] {
    switch self {
    case .off:
      return [.off]
    case .standard:
      return [.standard, .auto, .off]
    case .cinematic:
      return [.cinematic, .standard, .auto, .off]
    case .cinematicExtended:
      if #available(iOS 13.0, *) {
        return [.cinematicExtended, .cinematic, .standard, .auto, .off]
      }
      return [.cinematic, .standard, .auto, .off]
    case .auto:
      return [.auto, .standard, .off]
    }
  }
}

/// Requested video recording controls: cinema/broadcast target FPS (`24/25/30/50/60`),
/// optional shutter-angle exposure lock (`lockedExposureTimeNs` or 180° `1 / (2 * fps)`),
/// and video stabilization mode.
struct FilmicSdrVideoConfig: Equatable {
  static let defaultSdrFps: Int = 30
  static let shutterAngle180Divisor: Int = 2

  let targetFps: Int
  let lock180ShutterAngle: Bool
  let lockedExposureTimeNs: Int64?
  let stabilizationMode: FilmicVideoStabilizationWire

  init(
    targetFps: Int,
    lock180ShutterAngle: Bool = false,
    lockedExposureTimeNs: Int64? = nil,
    stabilizationMode: FilmicVideoStabilizationWire = .standard
  ) {
    self.targetFps = max(1, targetFps)
    self.lock180ShutterAngle = lock180ShutterAngle
    if let explicitNs = lockedExposureTimeNs, explicitNs > 0 {
      self.lockedExposureTimeNs = explicitNs
    } else {
      self.lockedExposureTimeNs = nil
    }
    self.stabilizationMode = stabilizationMode
  }

  /// Resolves the explicit locked exposure duration when either `lockedExposureTimeNs > 0`
  /// or `lock180ShutterAngle == true`, or `nil` when shutter angle is Auto (let AE run).
  func resolvedLockedShutterDuration(clampedFps: Int) -> CMTime? {
    if let explicitNs = lockedExposureTimeNs, explicitNs > 0 {
      return CMTimeMake(value: explicitNs, timescale: FilmicIosCaptureConstants.exposureTimescale)
    }
    if lock180ShutterAngle {
      let shutterTimescale = CMTimeScale(max(1, clampedFps * Self.shutterAngle180Divisor))
      return CMTime(value: 1, timescale: shutterTimescale)
    }
    return nil
  }
}

/// Pure value descriptor of an `AVFrameRateRange` for unit-testable photo/video frame-duration
/// resolution without requiring live `AVCaptureDevice.Format` hardware.
struct FilmicFrameRateRangeDescriptor: Equatable {
  let minFrameRate: Double
  let maxFrameRate: Double
  let minFrameDuration: CMTime
  let maxFrameDuration: CMTime

  init(
    minFrameRate: Double,
    maxFrameRate: Double,
    minFrameDuration: CMTime,
    maxFrameDuration: CMTime
  ) {
    self.minFrameRate = minFrameRate
    self.maxFrameRate = maxFrameRate
    self.minFrameDuration = minFrameDuration
    self.maxFrameDuration = maxFrameDuration
  }

  init(_ range: AVFrameRateRange) {
    self.minFrameRate = range.minFrameRate
    self.maxFrameRate = range.maxFrameRate
    self.minFrameDuration = range.minFrameDuration
    self.maxFrameDuration = range.maxFrameDuration
  }
}

/// In-place physical camera switching, Apple Log & SDR video mode transactions, ISP zoom routing,
/// and session teardown for iOS `ActiveCameraSession`.
extension ActiveCameraSession {
  private static let sessionStopGraceMilliseconds = 150
  private static let frameRateMatchTolerance = 0.25
  static let photoPreviewMinFps: Double = 20.0
  static let photoPreviewMaxFps: Double = 30.0
  /// Maximum AE slowest-shutter guardrail (`50 ms` = `1/20 s`) compatible with the 20 fps photo
  /// preview floor. Slower explicit guardrails release the floor so AE can reach longer exposures.
  static let photoPreviewMaxFrameDurationNs: Int64 = 50_000_000

  /// Resolves a variable `[minFps, maxFps]` photo-mode preview frame duration range clamped
  /// strictly inside the active format's supported frame-rate ranges (preventing `AVCaptureDevice`
  /// range exceptions while keeping indoor/ultra-wide photo viewfinders at `>= 20 fps`).
  static func resolvePhotoPreviewFrameDurations(
    ranges: [FilmicFrameRateRangeDescriptor],
    minFps: Double = ActiveCameraSession.photoPreviewMinFps,
    maxFps: Double = ActiveCameraSession.photoPreviewMaxFps
  ) -> (min: CMTime, max: CMTime)? {
    guard minFps.isFinite, maxFps.isFinite, minFps > 0.0, maxFps >= minFps else {
      return nil
    }
    let eligible = ranges.filter {
      $0.maxFrameRate >= minFps - frameRateMatchTolerance
        && $0.minFrameRate <= maxFps + frameRateMatchTolerance
        && $0.minFrameDuration.isValid && !$0.minFrameDuration.isIndefinite
        && $0.maxFrameDuration.isValid && !$0.maxFrameDuration.isIndefinite
        && CMTimeCompare($0.minFrameDuration, $0.maxFrameDuration) <= 0
    }
    guard
      let chosen = eligible.max(by: { lhs, rhs in
        let lhsCoversBoth =
          lhs.minFrameRate <= minFps + frameRateMatchTolerance
          && lhs.maxFrameRate >= maxFps - frameRateMatchTolerance
        let rhsCoversBoth =
          rhs.minFrameRate <= minFps + frameRateMatchTolerance
          && rhs.maxFrameRate >= maxFps - frameRateMatchTolerance
        if lhsCoversBoth != rhsCoversBoth {
          return !lhsCoversBoth && rhsCoversBoth
        }
        return min(lhs.maxFrameRate, maxFps) < min(rhs.maxFrameRate, maxFps)
      })
    else {
      return nil
    }
    let durationRange = CMTimeRangeFromTimeToTime(
      start: chosen.minFrameDuration,
      end: chosen.maxFrameDuration
    )
    let rawMinDuration = CMTime(value: 1, timescale: CMTimeScale(max(1, Int(maxFps.rounded()))))
    let rawMaxDuration = CMTime(value: 1, timescale: CMTimeScale(max(1, Int(minFps.rounded()))))
    let clampedMin = CMTimeClampToRange(rawMinDuration, range: durationRange)
    let clampedMax = CMTimeClampToRange(rawMaxDuration, range: durationRange)
    guard
      clampedMin.isValid && !clampedMin.isIndefinite,
      clampedMax.isValid && !clampedMax.isIndefinite,
      CMTimeCompare(clampedMin, clampedMax) <= 0
    else {
      return nil
    }
    return (min: clampedMin, max: clampedMax)
  }

  /// Applies or clears the photo-mode `[20, 30]` fps preview frame-rate floor on a locked device.
  /// Callers holding `boundedAeLock` pass `manualExposureActive` and `maxExposureTimeNs` directly;
  /// never touches active Apple Log or SDR video recording configurations.
  func applyPhotoPreviewFrameRateFloorLocked(
    on dev: AVCaptureDevice,
    manualExposureActive: Bool,
    maxExposureTimeNs: Int64
  ) {
    guard appleLogMode == nil && sdrVideoConfig == nil else {
      return
    }
    let allowsFloor =
      !manualExposureActive
      && (maxExposureTimeNs <= 0 || maxExposureTimeNs <= Self.photoPreviewMaxFrameDurationNs)
    guard allowsFloor else {
      dev.activeVideoMinFrameDuration = .invalid
      dev.activeVideoMaxFrameDuration = .invalid
      return
    }
    let descriptors = dev.activeFormat.videoSupportedFrameRateRanges.map(
      FilmicFrameRateRangeDescriptor.init
    )
    if let resolved = Self.resolvePhotoPreviewFrameDurations(ranges: descriptors) {
      dev.activeVideoMinFrameDuration = resolved.min
      dev.activeVideoMaxFrameDuration = resolved.max
    } else {
      dev.activeVideoMinFrameDuration = .invalid
      dev.activeVideoMaxFrameDuration = .invalid
    }
  }

  /// Convenience variant for callers that do NOT currently hold `boundedAeLock`.
  func applyPhotoPreviewFrameRateFloorIfEligibleLocked(on dev: AVCaptureDevice) {
    boundedAeLock.lock()
    let manualActive = isManualExposureActive
    let maxExpNs = aeMaxExposureTimeNs
    boundedAeLock.unlock()
    applyPhotoPreviewFrameRateFloorLocked(
      on: dev,
      manualExposureActive: manualActive,
      maxExposureTimeNs: maxExpNs
    )
  }

  /// In-place physical camera switch without reconstructing the session wrapper.
  func switchCamera(cameraId: String) throws -> Bool {
    let (newDevice, newFacing) = try FilmicCameraDevices.findById(cameraId)
    return try switchDevice(to: newDevice, facing: newFacing)
  }

  /// Switches the active session to the default device for `newFacing` in-place.
  func switchToFacing(_ newFacing: LensFacingWire) throws -> Bool {
    let newDevice = try FilmicCameraDevices.find(newFacing, preferredCameraId: nil)
    return try switchDevice(to: newDevice, facing: newFacing)
  }

  func switchDevice(to newDevice: AVCaptureDevice, facing newFacing: LensFacingWire) throws -> Bool {
    guard newDevice.uniqueID != device.uniqueID else {
      self.facing = newFacing
      return true
    }
    unregisterSubjectAreaObserver()
    supersedePendingTapAfScan(converged: false, disarmAssist: false)
    cancelAfAssistMonitors()
    boundedAeLock.lock()
    afAssistPulseActive = false
    unpolledAfSceneChanged = false
    boundedAeLock.unlock()
    if device.hasTorch && device.torchMode != .off {
      withBestEffortLockedDevice { oldDev in
        if oldDev.isTorchModeSupported(.off) {
          oldDev.torchMode = .off
        }
      }
    }
    let newInput = try AVCaptureDeviceInput(device: newDevice)
    let session = configured.session
    session.beginConfiguration()
    if #available(iOS 14.3, *) {
      configured.photoOutput.isAppleProRAWEnabled = false
    }
    for existing in session.inputs {
      if let devInput = existing as? AVCaptureDeviceInput,
        devInput.device.hasMediaType(.video)
      {
        session.removeInput(existing)
      }
    }
    guard session.canAddInput(newInput) else {
      if session.canAddInput(configured.input) {
        session.addInput(configured.input)
      }
      ConfiguredPhotoSession.configureFullResolution(configured.photoOutput, device: device)
      session.commitConfiguration()
      registerSubjectAreaObserver(for: device)
      throw FilmicCameraError.sessionConfigureFailed(
        "Session rejected input for \(newDevice.localizedName)"
      )
    }
    // The Camera Control overlay holds app-defined controls that are not bound to a camera,
    // so it stays attached (and open) across the input swap.
    session.addInput(newInput)
    configured.device = newDevice
    configured.input = newInput
    Self.sharedInput = newInput
    self.facing = newFacing
    self.boundedAeLock.lock()
    self.pinnedTapFocusPoint = nil
    self.halfPressLocked = false
    self.isBoundedCustomExposureActive = false
    self.latestMeteredExposureTimeNs = nil
    self.latestMeteredIso = nil
    self.boundedAeLock.unlock()
    ConfiguredPhotoSession.disableVideoMirroring(on: configured.photoOutput)
    ConfiguredPhotoSession.disableVideoMirroring(on: Self.sharedVideoOutput)
    let logModeInvolved = requestedLogMode != nil || appleLogMode != nil
    if logModeInvolved, let video = Self.sharedVideoOutput {
      do {
        try applyRequestedFormat(videoOutput: video)
      } catch {
        // `applyFormat` already fell back to the photo preset.
        appleLogMode = nil
        NSLog(
          "FilmicCameraSession: Apple Log unavailable on %@: %@", newDevice.localizedName,
          String(describing: error))
      }
    } else {
      ConfiguredPhotoSession.configureFullResolution(configured.photoOutput, device: newDevice)
    }
    session.commitConfiguration()
    if logModeInvolved, let video = Self.sharedVideoOutput {
      finishVideoMode(videoOutput: video)
    } else if let activeSdrConfig = sdrVideoConfig {
      applySdrVideoControls(activeSdrConfig)
    }
    withBestEffortLockedDevice { dev in
      Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
      if self.appleLogMode == nil {
        Self.applyGeometricDistortionOffLocked(on: dev)
      }
      self.applyPhotoPreviewFrameRateFloorIfEligibleLocked(on: dev)
      self.boundedAeLock.lock()
      let keepWbLocked = self.aeAfExplicitlyLocked || self.effectiveAwbLocked
      self.boundedAeLock.unlock()
      if !keepWbLocked {
        FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: false)
      }
    }
    registerSubjectAreaObserver(for: newDevice)
    if hasAutoExposureLimits && !isManualExposureActive {
      enforceBoundedAutoExposureIfNeeded()
    }
    if flashConfiguration.flashMode.isContinuousTorch {
      withBestEffortLockedDevice { dev in
        FilmicFlashControl.applyTorchLocked(
          to: dev,
          config: self.flashConfiguration,
          afAssistPulseActive: false
        )
      }
    }
    return true
  }

  /// Switches between the photo configuration (`request == nil`) and Apple Log video. Returns
  /// `true` when the current camera runs Apple Log afterwards; `false` when it has no Apple Log
  /// format (the request is kept for the next capable camera).
  func configureVideoMode(appleLog request: FilmicVideoModeRequest?) throws -> Bool {
    requestedLogMode = request
    let alreadyApplied =
      request == appleLogMode && (request == nil || FilmicAppleLogMode.isActive(on: device))
    guard !alreadyApplied else {
      return appleLogMode != nil
    }
    guard let video = Self.sharedVideoOutput else {
      throw FilmicCameraError.notActive
    }
    let session = configured.session
    session.beginConfiguration()
    do {
      try applyRequestedFormat(videoOutput: video)
    } catch {
      session.commitConfiguration()
      throw error
    }
    session.commitConfiguration()
    finishVideoMode(videoOutput: video)
    withBestEffortLockedDevice { dev in
      Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
      self.applyPhotoPreviewFrameRateFloorIfEligibleLocked(on: dev)
      if self.flashConfiguration.flashMode.isContinuousTorch {
        FilmicFlashControl.applyTorchLocked(
          to: dev,
          config: self.flashConfiguration,
          afAssistPulseActive: false
        )
      }
    }
    return appleLogMode != nil
  }

  /// Puts the current camera into the requested Apple Log format, or back to the photo preset,
  /// inside an open configuration transaction.
  private func applyRequestedFormat(videoOutput: AVCaptureVideoDataOutput) throws {
    if let request = requestedLogMode,
      let format = FilmicAppleLogMode.format(for: device, request: request)
    {
      appleLogMode = nil
      try FilmicAppleLogMode.applyFormat(
        format, fps: request.fps, device: device, session: configured.session,
        photoOutput: photoOutput)
      appleLogMode = request
      return
    }
    if appleLogMode != nil || FilmicAppleLogMode.isActive(on: device)
      || FilmicAppleLogMode.deliversLogFrames(videoOutput)
    {
      FilmicAppleLogMode.restorePhotoFormat(device: device, session: configured.session)
    }
    appleLogMode = nil
  }

  /// Second transaction of a mode change, once the session offers the new format's frames:
  /// 10-bit frames for Apple Log (falling back to the photo configuration when the session
  /// offers none), else BGRA frames and full-resolution stills.
  private func finishVideoMode(videoOutput: AVCaptureVideoDataOutput) {
    let session = configured.session
    session.beginConfiguration()
    defer { session.commitConfiguration() }
    if appleLogMode != nil {
      if FilmicAppleLogMode.selectFrames(log: true, on: videoOutput) {
        return
      }
      FilmicAppleLogMode.restorePhotoFormat(device: device, session: session)
      appleLogMode = nil
    }
    if !FilmicAppleLogMode.selectFrames(log: false, on: videoOutput) {
      NSLog("FilmicCameraSession: BGRA preview frames unavailable")
    }
    ConfiguredPhotoSession.configureFullResolution(photoOutput, device: device)
  }

  /// Capabilities of the running camera. An Apple Log recording keeps its camera: its frames
  /// are written untouched under one fixed track orientation, so a hot swap cannot join it.
  func capabilities() throws -> [String: Any] {
    var map = try configured.capabilities(facing: facing)
    if appleLogMode != nil {
      map[FilmicCameraKey.supportsCameraSwitchWhileRecording] = false
    }
    return map
  }

  /// Applies SDR video controls (target FPS clamped to `videoSupportedFrameRateRanges`,
  /// optional explicit shutter-angle lock, and `preferredVideoStabilizationMode`).
  /// Returns the effective clamped FPS actually applied on the active device format.
  @discardableResult
  func applySdrVideoControls(_ config: FilmicSdrVideoConfig) -> Int {
    guard appleLogMode == nil else {
      applyAppleLogRecordingControls(
        stabilizationMode: config.stabilizationMode,
        lock180ShutterAngle: config.lock180ShutterAngle,
        lockedExposureTimeNs: config.lockedExposureTimeNs
      )
      return appleLogMode?.fps ?? config.targetFps
    }
    sdrVideoConfig = config
    let resolvedFps = Self.applyClampedFrameRateAndShutter(
      config: config,
      session: self
    )
    Self.applyVideoStabilization(
      mode: config.stabilizationMode,
      device: device,
      videoOutput: Self.sharedVideoOutput
    )
    return resolvedFps
  }

  /// Applies video stabilization and optional explicit shutter-angle lock while an Apple Log
  /// session is active, without disturbing the active `.appleLog` format or color space.
  func applyAppleLogRecordingControls(
    stabilizationMode: FilmicVideoStabilizationWire,
    lock180ShutterAngle: Bool,
    lockedExposureTimeNs: Int64?
  ) {
    Self.applyVideoStabilization(
      mode: stabilizationMode,
      device: device,
      videoOutput: Self.sharedVideoOutput
    )
    let effectiveFps = appleLogMode?.fps ?? FilmicSdrVideoConfig.defaultSdrFps
    let config = FilmicSdrVideoConfig(
      targetFps: effectiveFps,
      lock180ShutterAngle: lock180ShutterAngle,
      lockedExposureTimeNs: lockedExposureTimeNs,
      stabilizationMode: stabilizationMode
    )
    let desiredShutter = config.resolvedLockedShutterDuration(clampedFps: effectiveFps)
    boundedAeLock.lock()
    let manualExposure = isManualExposureActive
    boundedAeLock.unlock()
    let frameDuration = CMTime(value: 1, timescale: CMTimeScale(max(1, effectiveFps)))
    withBestEffortLockedDevice { dev in
      Self.applyOptionalShutterLockLocked(
        on: dev,
        desiredShutter: desiredShutter,
        maxFrameDuration: frameDuration,
        manualExposure: manualExposure,
        session: self
      )
    }
  }

  /// Restores stabilization to `.off` and releases any recording-scoped shutter lock when an
  /// Apple Log clip finishes or aborts, keeping the active `.appleLog` format intact.
  func clearAppleLogRecordingControls() {
    boundedAeLock.lock()
    let hadShutterLock = isSdrShutterAngleLocked
    isSdrShutterAngleLocked = false
    boundedAeLock.unlock()
    Self.applyVideoStabilization(
      mode: .off,
      device: device,
      videoOutput: Self.sharedVideoOutput
    )
    if hadShutterLock {
      restorePostCaptureAeAfIfNeeded()
    }
  }

  /// Restores photo-mode frame rate bounds, releases any recording-scoped shutter-angle lock,
  /// and resets video stabilization to `.off` so photo viewfinder framing matches still capture.
  func clearSdrVideoControls() {
    let hadConfig = sdrVideoConfig != nil
    sdrVideoConfig = nil
    boundedAeLock.lock()
    let hadShutterLock = isSdrShutterAngleLocked
    isSdrShutterAngleLocked = false
    boundedAeLock.unlock()
    if appleLogMode == nil && (hadConfig || hadShutterLock) {
      withBestEffortLockedDevice { dev in
        self.applyPhotoPreviewFrameRateFloorIfEligibleLocked(on: dev)
      }
      Self.applyVideoStabilization(
        mode: .off,
        device: device,
        videoOutput: Self.sharedVideoOutput
      )
      if hadShutterLock {
        restorePostCaptureAeAfIfNeeded()
      }
    }
  }

  private static func applyOptionalShutterLockLocked(
    on dev: AVCaptureDevice,
    desiredShutter: CMTime?,
    maxFrameDuration: CMTime,
    manualExposure: Bool,
    session: ActiveCameraSession
  ) {
    if let desiredShutter = desiredShutter, !manualExposure, dev.isExposureModeSupported(.custom) {
      let format = dev.activeFormat
      let maxAllowedShutter =
        CMTimeCompare(format.maxExposureDuration, maxFrameDuration) > 0
        ? maxFrameDuration
        : format.maxExposureDuration
      let shutterRange = CMTimeRangeFromTimeToTime(
        start: format.minExposureDuration,
        end: max(format.minExposureDuration, maxAllowedShutter)
      )
      let clampedShutter = CMTimeClampToRange(desiredShutter, range: shutterRange)
      dev.setExposureModeCustom(
        duration: clampedShutter,
        iso: AVCaptureDevice.currentISO,
        completionHandler: nil
      )
      session.boundedAeLock.lock()
      session.isSdrShutterAngleLocked = true
      session.isBoundedCustomExposureActive = false
      session.boundedAeLock.unlock()
    } else {
      session.boundedAeLock.lock()
      let wasShutterLocked = session.isSdrShutterAngleLocked
      session.isSdrShutterAngleLocked = false
      session.boundedAeLock.unlock()
      if wasShutterLocked && !manualExposure {
        Self.applyPreferredExposureMode(dev, preferSingleShot: false)
      }
    }
  }

  /// Disables Apple's automatic SDR video HDR tone-mapping and ISP geometric distortion crop
  /// where supported so SDR video preserves true sensor FOV and organic micro-texture while
  /// leaving Apple Log / HDR formats untouched.
  private static func applySdrVideoPurityLocked(on dev: AVCaptureDevice) {
    if dev.automaticallyAdjustsVideoHDREnabled {
      dev.automaticallyAdjustsVideoHDREnabled = false
    }
    if dev.activeFormat.isVideoHDRSupported && dev.isVideoHDREnabled {
      dev.isVideoHDREnabled = false
    }
    applyGeometricDistortionOffLocked(on: dev)
  }

  private static func applyGeometricDistortionOffLocked(on dev: AVCaptureDevice) {
    if #available(iOS 13.0, *), dev.isGeometricDistortionCorrectionSupported,
      dev.isGeometricDistortionCorrectionEnabled
    {
      dev.isGeometricDistortionCorrectionEnabled = false
    }
  }

  private static func applyClampedFrameRateAndShutter(
    config: FilmicSdrVideoConfig,
    session: ActiveCameraSession
  ) -> Int {
    let targetFps = config.targetFps
    let format = session.device.activeFormat
    let ranges = format.videoSupportedFrameRateRanges
    guard !ranges.isEmpty else {
      session.withBestEffortLockedDevice { dev in
        Self.applySdrVideoPurityLocked(on: dev)
      }
      return targetFps
    }
    let requested = Double(max(1, targetFps))
    let chosenRange =
      ranges.first {
        requested >= $0.minFrameRate - frameRateMatchTolerance
          && requested <= $0.maxFrameRate + frameRateMatchTolerance
      }
      ?? ranges.min { lhs, rhs in
        let lhsDist = min(abs(requested - lhs.minFrameRate), abs(requested - lhs.maxFrameRate))
        let rhsDist = min(abs(requested - rhs.minFrameRate), abs(requested - rhs.maxFrameRate))
        return lhsDist < rhsDist
      }
      ?? ranges[0]

    let clampedFpsDouble = min(max(requested, chosenRange.minFrameRate), chosenRange.maxFrameRate)
    let clampedFps = max(1, Int(clampedFpsDouble.rounded()))
    let rawFrameDuration = CMTime(value: 1, timescale: CMTimeScale(clampedFps))
    let durationRange = CMTimeRangeFromTimeToTime(
      start: chosenRange.minFrameDuration,
      end: chosenRange.maxFrameDuration
    )
    let clampedFrameDuration = CMTimeClampToRange(rawFrameDuration, range: durationRange)
    let desiredShutter = config.resolvedLockedShutterDuration(clampedFps: clampedFps)

    session.boundedAeLock.lock()
    let manualExposure = session.isManualExposureActive
    session.boundedAeLock.unlock()

    session.withBestEffortLockedDevice { dev in
      Self.applySdrVideoPurityLocked(on: dev)
      dev.activeVideoMinFrameDuration = clampedFrameDuration
      dev.activeVideoMaxFrameDuration = clampedFrameDuration
      Self.applyOptionalShutterLockLocked(
        on: dev,
        desiredShutter: desiredShutter,
        maxFrameDuration: clampedFrameDuration,
        manualExposure: manualExposure,
        session: session
      )
    }
    return clampedFps
  }

  static func applyVideoStabilization(
    mode: FilmicVideoStabilizationWire,
    device: AVCaptureDevice,
    videoOutput: AVCaptureVideoDataOutput?
  ) {
    guard let connection = videoOutput?.connection(with: .video),
      connection.isVideoStabilizationSupported
    else {
      return
    }
    let format = device.activeFormat
    let resolved =
      mode.candidateModes.first { format.isVideoStabilizationModeSupported($0) } ?? .off
    if connection.preferredVideoStabilizationMode != resolved {
      connection.preferredVideoStabilizationMode = resolved
    }
  }

  /// Digital zoom in Apple Log mode: the camera's own (ISP) zoom, because Log frames are
  /// recorded untouched (`A4`). Returns the clamped zoom factor actually applied in hardware.
  @discardableResult
  func setAppleLogZoom(_ factor: Double) throws -> Double {
    try FilmicAppleLogMode.setDeviceZoom(factor, on: device)
  }

  func resetDeviceZoomForSoftwareCrop() {
    FilmicAppleLogMode.resetDeviceZoomIfNeeded(on: device)
  }

  func stop() {
    unregisterSubjectAreaObserver()
    supersedePendingTapAfScan(converged: false, disarmAssist: false)
    cancelAfAssistMonitors()
    sdrVideoConfig = nil
    boundedAeLock.lock()
    afAssistPulseActive = false
    unpolledAfSceneChanged = false
    shutterCapturePending = false
    isSdrShutterAngleLocked = false
    boundedAeLock.unlock()
    Self.applyVideoStabilization(mode: .off, device: device, videoOutput: Self.sharedVideoOutput)
    withBestEffortLockedDevice { dev in
      dev.activeVideoMinFrameDuration = .invalid
      dev.activeVideoMaxFrameDuration = .invalid
      Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: false)
      if dev.hasTorch && dev.torchMode != .off && dev.isTorchModeSupported(.off) {
        dev.torchMode = .off
      }
    }
    Self.pendingStopItem?.cancel()
    let session = configured.session
    let item = DispatchWorkItem { [weak session] in
      session?.stopRunning()
      if Self.sharedSession === session {
        Self.sharedSession = nil
        Self.sharedPhotoOutput = nil
        Self.sharedVideoOutput = nil
        Self.sharedMetadataOutput = nil
        Self.sharedInput = nil
      }
    }
    Self.pendingStopItem = item
    DispatchQueue.global(qos: .userInitiated).asyncAfter(
      deadline: .now() + .milliseconds(Self.sessionStopGraceMilliseconds),
      execute: item
    )
  }
}
