import AVFoundation
import Foundation

/// The running camera session used by preview polling, focus/exposure HAL, and still capture.
final class ActiveCameraSession {
  private static let centerNormalizedCoord: CGFloat = 0.5
  private static let postLockSceneChangeGraceSeconds: CFAbsoluteTime = 0.6

  static var sharedSession: AVCaptureSession?
  static var sharedPhotoOutput: AVCapturePhotoOutput?
  static var sharedVideoOutput: AVCaptureVideoDataOutput?
  static var sharedMetadataOutput: AVCaptureMetadataOutput?
  static var sharedInput: AVCaptureDeviceInput?
  static var pendingStopItem: DispatchWorkItem?

  let configured: ConfiguredPhotoSession
  var facing: LensFacingWire
  let deviceModel: String
  private let controlQueue: DispatchQueue?
  /// Apple Log mode the plugin asked for; kept across camera switches and re-applied whenever
  /// a camera with Apple Log formats becomes active.
  var requestedLogMode: FilmicVideoModeRequest?
  /// Apple Log mode the current camera actually runs (`nil` = photo configuration).
  var appleLogMode: FilmicVideoModeRequest?
  /// Active SDR video controls (target FPS, 180° shutter-angle lock, stabilization).
  var sdrVideoConfig: FilmicSdrVideoConfig?
  var isSdrShutterAngleLocked: Bool = false
  let boundedAeLock = NSRecursiveLock()
  private(set) var flashConfiguration = FilmicFlashConfiguration()
  private(set) var isManualFocusActive: Bool = false
  private(set) var isVideoRecordingActive: Bool = false
  var afAssistPulseActive: Bool = false
  private var afAssistClearWorkItem: DispatchWorkItem?
  private var focusObservation: NSKeyValueObservation?
  private var pendingTapAfScan: TapFocusKvoWaitHandle?
  private var subjectAreaObserver: NSObjectProtocol?
  var unpolledAfSceneChanged: Bool = false
  var pinnedTapFocusPoint: CGPoint?
  var isTapExposurePinned: Bool = false
  var needsBoundedExposureBiasReapply: Bool = false
  private var afSceneChangeArmedAfter: CFAbsoluteTime = .infinity
  private(set) var aeAfExplicitlyLocked: Bool = false
  private var aeAfAwbLocked: Bool = false
  private var manualWbLocked: Bool = false
  var effectiveAwbLocked: Bool { aeAfAwbLocked || manualWbLocked }
  var halfPressLocked: Bool = false
  var isManualExposureActive: Bool = false
  var isBoundedCustomExposureActive: Bool = false
  var latestMeteredExposureTimeNs: Int?
  var latestMeteredIso: Int?
  var aeMinExposureTimeNs: Int64 = 0
  var aeMaxExposureTimeNs: Int64 = 0
  var aeMinIso: Int = 0
  var aeMaxIso: Int = 0
  var shutterCapturePending: Bool = false

  var isAfAssistPulseActive: Bool {
    boundedAeLock.lock()
    defer { boundedAeLock.unlock() }
    return afAssistPulseActive
  }

  func notifyShutterCaptureStarting() {
    boundedAeLock.lock()
    shutterCapturePending = true
    boundedAeLock.unlock()
  }

  func clearShutterCapturePending() {
    boundedAeLock.lock()
    shutterCapturePending = false
    boundedAeLock.unlock()
  }

  var isShutterCapturePendingNow: Bool {
    boundedAeLock.lock()
    defer { boundedAeLock.unlock() }
    return shutterCapturePending
  }

  func consumeAfSceneChanged() -> Bool {
    boundedAeLock.lock()
    defer { boundedAeLock.unlock() }
    let changed = unpolledAfSceneChanged
    unpolledAfSceneChanged = false
    return changed
  }

  var hasAutoExposureLimits: Bool {
    boundedAeLock.lock()
    defer { boundedAeLock.unlock() }
    return aeMinExposureTimeNs > 0 || aeMaxExposureTimeNs > 0 || aeMinIso > 0 || aeMaxIso > 0
  }

  func boundedMeteredTelemetrySnapshot() -> (
    isBoundedActive: Bool, meteredExposureTimeNs: Int?, meteredIso: Int?
  ) {
    boundedAeLock.lock()
    defer { boundedAeLock.unlock() }
    return (isBoundedCustomExposureActive, latestMeteredExposureTimeNs, latestMeteredIso)
  }

  var device: AVCaptureDevice { configured.device }
  var photoOutput: AVCapturePhotoOutput { configured.photoOutput }

  static func makeOrReuseForProbe(
    facing: LensFacingWire,
    preferredCameraId: String? = nil
  ) throws -> ConfiguredPhotoSession {
    let configured = try ConfiguredPhotoSession.make(
      facing: facing,
      preferredCameraId: preferredCameraId,
      existingSession: sharedSession,
      existingPhotoOutput: sharedPhotoOutput,
      existingInput: sharedInput
    )
    configured.session.commitConfiguration()
    sharedSession = configured.session
    sharedPhotoOutput = configured.photoOutput
    sharedInput = configured.input
    return configured
  }

  init(
    facing: LensFacingWire,
    preferredCameraId: String? = nil,
    sampleDelegate: AVCaptureVideoDataOutputSampleBufferDelegate,
    metadataDelegate: AVCaptureMetadataOutputObjectsDelegate? = nil,
    sampleQueue: DispatchQueue,
    controlQueue: DispatchQueue? = nil
  ) throws {
    Self.pendingStopItem?.cancel()
    Self.pendingStopItem = nil
    self.controlQueue = controlQueue

    let configured: ConfiguredPhotoSession
    if let existing = Self.sharedSession, let existingPhoto = Self.sharedPhotoOutput {
      configured = try ConfiguredPhotoSession.make(
        facing: facing,
        preferredCameraId: preferredCameraId,
        existingSession: existing,
        existingPhotoOutput: existingPhoto,
        existingInput: Self.sharedInput
      )
    } else {
      configured = try ConfiguredPhotoSession.make(
        facing: facing, preferredCameraId: preferredCameraId)
    }

    deviceModel = try FilmicCameraDevices.model(of: configured.device)

    let video: AVCaptureVideoDataOutput
    if let existingVideo = Self.sharedVideoOutput, configured.session.outputs.contains(existingVideo) {
      video = existingVideo
      video.setSampleBufferDelegate(sampleDelegate, queue: sampleQueue)
    } else {
      video = AVCaptureVideoDataOutput()
      video.videoSettings = [
        kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)
      ]
      video.alwaysDiscardsLateVideoFrames = true
      video.setSampleBufferDelegate(sampleDelegate, queue: sampleQueue)
      guard configured.session.canAddOutput(video) else {
        configured.session.commitConfiguration()
        throw FilmicCameraError.sessionConfigureFailed("Session rejected the preview output")
      }
      configured.session.addOutput(video)
    }
    ConfiguredPhotoSession.disableVideoMirroring(on: video)

    if let metaDelegate = metadataDelegate {
      let metadataOutput: AVCaptureMetadataOutput
      if let existingMeta = Self.sharedMetadataOutput,
        configured.session.outputs.contains(existingMeta)
      {
        metadataOutput = existingMeta
      } else {
        let candidate = AVCaptureMetadataOutput()
        if configured.session.canAddOutput(candidate) {
          configured.session.addOutput(candidate)
          Self.sharedMetadataOutput = candidate
        }
        metadataOutput = candidate
      }
      if configured.session.outputs.contains(metadataOutput) {
        metadataOutput.setMetadataObjectsDelegate(metaDelegate, queue: sampleQueue)
        if metadataOutput.availableMetadataObjectTypes.contains(.face) {
          metadataOutput.metadataObjectTypes = [.face]
        }
      }
    }

    // No microphone here: recording audio comes from FilmicRecordingAudioCapture, so the
    // mic is only live while a clip records and opening the camera never stops other
    // apps' audio.
    configured.session.automaticallyConfiguresApplicationAudioSession = false

    // A reused session may still run the Apple Log mode of an earlier stream; every stream
    // starts in the photo configuration and the plugin re-applies its video mode.
    if FilmicAppleLogMode.isActive(on: configured.device) || FilmicAppleLogMode.deliversLogFrames(video) {
      FilmicAppleLogMode.restorePhotoFormat(device: configured.device, session: configured.session)
      if !FilmicAppleLogMode.selectFrames(log: false, on: video) {
        NSLog("FilmicCameraSession: BGRA preview frames unavailable after leaving Apple Log")
      }
      ConfiguredPhotoSession.configureFullResolution(configured.photoOutput, device: configured.device)
    } else {
      FilmicAppleLogMode.resetDeviceZoomIfNeeded(on: configured.device)
    }

    configured.session.commitConfiguration()

    if !configured.session.isRunning {
      configured.session.startRunning()
      guard configured.session.isRunning else {
        throw FilmicCameraError.sessionConfigureFailed("Capture session did not start")
      }
    }

    Self.sharedSession = configured.session
    Self.sharedPhotoOutput = configured.photoOutput
    Self.sharedVideoOutput = video
    Self.sharedInput = configured.input

    self.configured = configured
    self.facing = facing

    withBestEffortLockedDevice { dev in
      Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: false)
      self.applyPhotoPreviewFrameRateFloorIfEligibleLocked(on: dev)
    }
    registerSubjectAreaObserver(for: configured.device)
  }

  deinit {
    unregisterSubjectAreaObserver()
    supersedePendingTapAfScan(converged: false, disarmAssist: false)
    cancelAfAssistMonitors()
  }

  static func applyPreferredFocusMode(
    _ dev: AVCaptureDevice,
    preferSingleShot: Bool
  ) {
    if preferSingleShot && dev.isFocusModeSupported(.autoFocus) {
      dev.focusMode = .autoFocus
    } else if dev.isFocusModeSupported(.continuousAutoFocus) {
      dev.focusMode = .continuousAutoFocus
    } else if dev.isFocusModeSupported(.autoFocus) {
      dev.focusMode = .autoFocus
    }
  }

  static func applyPreferredExposureMode(
    _ dev: AVCaptureDevice,
    preferSingleShot: Bool
  ) {
    if preferSingleShot && dev.isExposureModeSupported(.autoExpose) {
      dev.exposureMode = .autoExpose
    } else if dev.isExposureModeSupported(.continuousAutoExposure) {
      dev.exposureMode = .continuousAutoExposure
    } else if dev.isExposureModeSupported(.autoExpose) {
      dev.exposureMode = .autoExpose
    }
  }

  /// Photo-speed PDAF (`isSmoothAutoFocusEnabled = false`) in still photography; cinema-smooth
  /// focus pulls (`true`) enabled strictly while recording video (`AF-06`).
  static func applySmoothAutoFocusLocked(on dev: AVCaptureDevice, forVideoRecording: Bool) {
    if dev.isSmoothAutoFocusSupported {
      dev.isSmoothAutoFocusEnabled = forVideoRecording
    }
  }

  func registerSubjectAreaObserver(for targetDevice: AVCaptureDevice) {
    unregisterSubjectAreaObserver()
    subjectAreaObserver = NotificationCenter.default.addObserver(
      forName: Notification.Name.AVCaptureDeviceSubjectAreaDidChange,
      object: targetDevice,
      queue: nil
    ) { [weak self] _ in
      self?.handleSubjectAreaDidChange()
    }
  }

  func unregisterSubjectAreaObserver() {
    if let observer = subjectAreaObserver {
      NotificationCenter.default.removeObserver(observer)
      subjectAreaObserver = nil
    }
  }

  private func handleSubjectAreaDidChange() {
    let releaseBlock = { [weak self] in
      guard let self = self else { return }
      guard !self.isShutterCapturePendingNow else { return }
      self.boundedAeLock.lock()
      let shouldRelease =
        (self.pinnedTapFocusPoint != nil || self.isTapExposurePinned)
        && self.pendingTapAfScan == nil
        && !self.aeAfExplicitlyLocked
        && !self.isManualFocusActive
        && CFAbsoluteTimeGetCurrent() >= self.afSceneChangeArmedAfter
      let manualExposure = self.isManualExposureActive
      let boundedActive = self.isBoundedCustomExposureActive
      if shouldRelease {
        self.pinnedTapFocusPoint = nil
        self.isTapExposurePinned = false
        self.needsBoundedExposureBiasReapply = false
        self.afSceneChangeArmedAfter = .infinity
        self.unpolledAfSceneChanged = true
      }
      self.boundedAeLock.unlock()
      guard shouldRelease else { return }

      self.supersedePendingTapAfScan(converged: false, disarmAssist: true)
      let centerPoint = CGPoint(x: Self.centerNormalizedCoord, y: Self.centerNormalizedCoord)
      self.withBestEffortLockedDevice { dev in
        dev.isSubjectAreaChangeMonitoringEnabled = false
        if dev.isFocusPointOfInterestSupported {
          dev.focusPointOfInterest = centerPoint
        }
        Self.applyPreferredFocusMode(dev, preferSingleShot: false)
        Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
        if !manualExposure {
          if dev.isExposurePointOfInterestSupported {
            dev.exposurePointOfInterest = centerPoint
          }
          if !boundedActive {
            Self.applyPreferredExposureMode(dev, preferSingleShot: false)
          }
        }
      }
      if !manualExposure && self.hasAutoExposureLimits {
        self.enforceBoundedAutoExposureIfNeeded()
      }
    }

    if let queue = controlQueue {
      queue.async(execute: releaseBlock)
    } else {
      releaseBlock()
    }
  }

  func setFlashConfiguration(_ config: FilmicFlashConfiguration) throws -> Bool {
    flashConfiguration = config
    if !config.afAssistLight.isEnabled || config.flashMode.isContinuousTorch {
      cancelAfAssistMonitors()
      boundedAeLock.lock()
      afAssistPulseActive = false
      boundedAeLock.unlock()
    }
    try withLockedDevice { dev in
      FilmicFlashControl.applyTorchLocked(
        to: dev,
        config: config,
        afAssistPulseActive: self.isAfAssistPulseActive
      )
    }
    let caps = FilmicFlashControl.probeCapabilities(device: device, photoOutput: photoOutput)
    return caps.supportsFlash || caps.supportsTorch
  }

  func setVideoRecordingActive(_ active: Bool) {
    isVideoRecordingActive = active
    if active {
      disarmAfAssistPulse()
    }
    withBestEffortLockedDevice { dev in
      Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: active)
    }
  }

  func disarmAfAssistPulse() {
    cancelAfAssistMonitors()
    boundedAeLock.lock()
    let wasPulsing = afAssistPulseActive
    afAssistPulseActive = false
    boundedAeLock.unlock()
    guard wasPulsing else { return }
    withBestEffortLockedDevice { dev in
      FilmicFlashControl.applyTorchLocked(
        to: dev,
        config: self.flashConfiguration,
        afAssistPulseActive: false
      )
    }
  }

  func cancelAfAssistMonitors() {
    afAssistClearWorkItem?.cancel()
    afAssistClearWorkItem = nil
    focusObservation?.invalidate()
    focusObservation = nil
  }

  private func applyPostAssistTapExposureHoldIfNeeded() {
    boundedAeLock.lock()
    let shouldHold = isTapExposurePinned && !isManualExposureActive && !aeAfExplicitlyLocked
    boundedAeLock.unlock()
    guard shouldHold else { return }
    withBestEffortLockedDevice { dev in
      Self.applyPreferredExposureMode(dev, preferSingleShot: true)
    }
  }

  func supersedePendingTapAfScan(converged: Bool, disarmAssist: Bool) {
    boundedAeLock.lock()
    let existing = pendingTapAfScan
    pendingTapAfScan = nil
    boundedAeLock.unlock()
    if let existing = existing {
      existing.finish(converged: converged)
    }
    if disarmAssist {
      disarmAfAssistPulse()
    }
  }

  /// Non-blocking KVO tap-AF (`AF-05`, `AF-06`, `AF-08`): configures focus & metering POI,
  /// enables `isSubjectAreaChangeMonitoringEnabled` when tap-AF pins focus without AE/AF lock,
  /// keeps `isSmoothAutoFocusEnabled == false` in photo mode, and observes `device.isAdjustingFocus`
  /// asynchronously via KVO (`700 ms` normal / `1,100 ms` assist) without `Thread.sleep`.
  func setFocusMeteringPoint(
    normX: Double,
    normY: Double,
    continuousTracking: Bool = false,
    on queue: DispatchQueue,
    completion: @escaping (Result<Bool, FilmicCameraError>) -> Void
  ) {
    let point = CGPoint(x: min(max(normX, 0.0), 1.0), y: min(max(normY, 0.0), 1.0))
    let shouldPulse = FilmicFlashControl.shouldPulseAfAssist(
      supportsTorch: device.hasTorch && device.isTorchModeSupported(.on),
      config: flashConfiguration,
      continuousTracking: continuousTracking,
      isManualFocusActive: false,
      videoRecordingActive: isVideoRecordingActive
    )
    supersedePendingTapAfScan(converged: false, disarmAssist: !shouldPulse)
    cancelAfAssistMonitors()

    let canWaitForDiscreteAf =
      !continuousTracking
      && FilmicFocusConvergence.supportsMotorizedFocus(device)
      && !isShutterCapturePendingNow

    boundedAeLock.lock()
    isManualFocusActive = false
    unpolledAfSceneChanged = false
    pinnedTapFocusPoint = continuousTracking ? nil : point
    isTapExposurePinned = !continuousTracking && !isManualExposureActive
    needsBoundedExposureBiasReapply = false
    afSceneChangeArmedAfter =
      canWaitForDiscreteAf || continuousTracking
      ? .infinity
      : CFAbsoluteTimeGetCurrent() + Self.postLockSceneChangeGraceSeconds
    if !continuousTracking {
      aeAfExplicitlyLocked = false
      aeAfAwbLocked = false
      halfPressLocked = false
      if !isManualExposureActive {
        isBoundedCustomExposureActive = false
      }
    }
    if shouldPulse {
      afAssistPulseActive = true
    }
    let explicitlyLocked = aeAfExplicitlyLocked
    let keepWbLocked = effectiveAwbLocked
    let manualActive = isManualExposureActive
    let currentlyBounded = isBoundedCustomExposureActive
    boundedAeLock.unlock()

    do {
      try withLockedDevice { dev in
        if shouldPulse {
          FilmicFlashControl.applyTorchLocked(
            to: dev,
            config: self.flashConfiguration,
            afAssistPulseActive: true
          )
        }
        if !continuousTracking {
          FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: keepWbLocked)
        }
        if dev.isFocusPointOfInterestSupported {
          dev.focusPointOfInterest = point
        }
        if canWaitForDiscreteAf {
          dev.isSubjectAreaChangeMonitoringEnabled = false
        } else {
          dev.isSubjectAreaChangeMonitoringEnabled = !explicitlyLocked && !continuousTracking
        }
        Self.applyPreferredFocusMode(dev, preferSingleShot: !continuousTracking)
        Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
        if dev.isExposurePointOfInterestSupported {
          dev.exposurePointOfInterest = point
        }
        if !manualActive && (!continuousTracking || !currentlyBounded) {
          // Keep `.continuousAutoExposure` when a 20% AF-assist pulse fires so AE immediately
          // settles back to true ambient brightness once `disarmAfAssistPulse()` extinguishes the LED.
          Self.applyPreferredExposureMode(
            dev,
            preferSingleShot: !continuousTracking && !shouldPulse
          )
        }
      }
    } catch {
      if shouldPulse {
        disarmAfAssistPulse()
      }
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)))
      return
    }

    guard canWaitForDiscreteAf else {
      if shouldPulse {
        disarmAfAssistPulse()
        applyPostAssistTapExposureHoldIfNeeded()
      }
      if hasAutoExposureLimits && !isManualExposureActive {
        enforceBoundedAutoExposureIfNeeded()
      }
      completion(.success(true))
      return
    }

    var createdHandle: TapFocusKvoWaitHandle?
    let handle = TapFocusKvoWaitHandle(
      device: device,
      afAssistActive: shouldPulse,
      on: queue
    ) { [weak self] converged in
      guard let self = self else {
        completion(.success(false))
        return
      }
      self.boundedAeLock.lock()
      let wasActiveScan: Bool
      if let activeHandle = createdHandle, self.pendingTapAfScan === activeHandle {
        self.pendingTapAfScan = nil
        wasActiveScan = true
      } else {
        wasActiveScan = false
      }
      self.boundedAeLock.unlock()
      if wasActiveScan {
        self.withBestEffortLockedDevice { dev in
          self.boundedAeLock.lock()
          let explicitlyLocked = self.aeAfExplicitlyLocked
          let stillPinned = self.pinnedTapFocusPoint != nil
          if stillPinned && !explicitlyLocked && !continuousTracking {
            self.afSceneChangeArmedAfter =
              CFAbsoluteTimeGetCurrent() + Self.postLockSceneChangeGraceSeconds
          }
          self.boundedAeLock.unlock()
          if stillPinned {
            dev.isSubjectAreaChangeMonitoringEnabled = !explicitlyLocked && !continuousTracking
          }
        }
      }
      if shouldPulse {
        self.disarmAfAssistPulse()
        self.applyPostAssistTapExposureHoldIfNeeded()
      }
      if self.hasAutoExposureLimits && !self.isManualExposureActive {
        self.enforceBoundedAutoExposureIfNeeded()
      }
      completion(.success(converged))
    }
    createdHandle = handle
    boundedAeLock.lock()
    pendingTapAfScan = handle
    boundedAeLock.unlock()
  }

  func setExposureBias(evStops: Double) throws -> Bool {
    boundedAeLock.lock()
    if isBoundedCustomExposureActive && isTapExposurePinned {
      needsBoundedExposureBiasReapply = true
    }
    boundedAeLock.unlock()
    try withLockedDevice { dev in
      let clamped = min(max(Float(evStops), dev.minExposureTargetBias), dev.maxExposureTargetBias)
      dev.setExposureTargetBias(clamped, completionHandler: nil)
    }
    return true
  }

  /// Locks or unlocks AE, AF, and AWB (`whiteBalanceMode`) together (`AF-15`), while preserving
  /// active manual exposure (`.custom` ISO/shutter) when `locked == false`.
  func setAeAfLock(locked: Bool) throws -> Bool {
    if !locked {
      supersedePendingTapAfScan(converged: false, disarmAssist: true)
    }
    try withLockedDevice { dev in
      self.boundedAeLock.lock()
      self.unpolledAfSceneChanged = false
      self.aeAfExplicitlyLocked = locked
      self.aeAfAwbLocked = locked
      self.halfPressLocked = false
      self.isTapExposurePinned = false
      self.needsBoundedExposureBiasReapply = false
      let manualExposure = self.isManualExposureActive
      let manualFocus = self.isManualFocusActive
      let keepWbLocked = self.effectiveAwbLocked
      if !locked {
        self.pinnedTapFocusPoint = nil
      }
      self.boundedAeLock.unlock()

      if !locked {
        let centerPoint = CGPoint(x: Self.centerNormalizedCoord, y: Self.centerNormalizedCoord)
        if !manualFocus && dev.isFocusPointOfInterestSupported {
          dev.focusPointOfInterest = centerPoint
        }
        if !manualExposure && dev.isExposurePointOfInterestSupported {
          dev.exposurePointOfInterest = centerPoint
        }
      }
      dev.isSubjectAreaChangeMonitoringEnabled = !locked && self.pinnedTapFocusPoint != nil
      if !manualFocus {
        if locked {
          if dev.isFocusModeSupported(.locked) {
            dev.focusMode = .locked
          }
        } else {
          Self.applyPreferredFocusMode(dev, preferSingleShot: false)
          Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
        }
      }
      if !manualExposure {
        if locked {
          if dev.isExposureModeSupported(.locked) {
            dev.exposureMode = .locked
          }
        } else if self.hasAutoExposureLimits {
          self.boundedAeLock.lock()
          self.applyBoundedExposureLocked(on: dev, forceCustom: false)
          self.boundedAeLock.unlock()
        } else {
          Self.applyPreferredExposureMode(dev, preferSingleShot: false)
        }
      }
      FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: keepWbLocked)
    }
    return true
  }

  /// Locks or unlocks `AVCaptureDevice.whiteBalanceMode` independently of AE/AF lock
  /// without disturbing focus or exposure modes.
  func setWhiteBalanceLock(locked: Bool) throws -> Bool {
    var applied = false
    try withLockedDevice { dev in
      self.boundedAeLock.lock()
      self.manualWbLocked = locked
      let keepWbLocked = self.effectiveAwbLocked
      self.boundedAeLock.unlock()
      applied = FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: keepWbLocked)
    }
    return applied
  }

  func restorePostCaptureAeAfIfNeeded() {
    boundedAeLock.lock()
    halfPressLocked = false
    let manualExp = isManualExposureActive
    let manualFoc = isManualFocusActive
    let explicitlyLocked = aeAfExplicitlyLocked
    let tapPinned = pinnedTapFocusPoint != nil
    let tapAePinned = isTapExposurePinned
    boundedAeLock.unlock()

    if !manualExp && !explicitlyLocked && !tapAePinned {
      if hasAutoExposureLimits {
        enforceBoundedAutoExposureIfNeeded()
      } else if !isBoundedCustomExposureActive
        && device.exposureMode != .continuousAutoExposure
        && device.isExposureModeSupported(.continuousAutoExposure)
      {
        withBestEffortLockedDevice { dev in
          if dev.isExposureModeSupported(.continuousAutoExposure) {
            dev.exposureMode = .continuousAutoExposure
          }
        }
      }
    }
    if !manualFoc && !explicitlyLocked && !tapPinned {
      let prefersContinuous = device.isFocusModeSupported(.continuousAutoFocus)
      let needsFocusRestore = prefersContinuous
        ? device.focusMode != .continuousAutoFocus
        : (device.isFocusModeSupported(.autoFocus) && device.focusMode != .autoFocus)
      if needsFocusRestore {
        withBestEffortLockedDevice { dev in
          Self.applyPreferredFocusMode(dev, preferSingleShot: false)
          Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
        }
      }
    }
  }

  func setManualFocus(focusDioptersOrNorm: Double) throws -> Bool {
    supersedePendingTapAfScan(converged: false, disarmAssist: focusDioptersOrNorm >= 0.0)
    if focusDioptersOrNorm >= 0.0 {
      cancelAfAssistMonitors()
      boundedAeLock.lock()
      afAssistPulseActive = false
      halfPressLocked = false
      boundedAeLock.unlock()
    }
    try withLockedDevice { dev in
      self.boundedAeLock.lock()
      self.unpolledAfSceneChanged = false
      let wasTapAePinned = self.isTapExposurePinned
      let keepAeLocked = self.aeAfExplicitlyLocked
      let manualExp = self.isManualExposureActive
      self.pinnedTapFocusPoint = nil
      if !keepAeLocked {
        self.isTapExposurePinned = false
        self.needsBoundedExposureBiasReapply = false
      }
      let releaseTapAe = wasTapAePinned && !keepAeLocked && !manualExp
      if focusDioptersOrNorm < 0.0 {
        self.isManualFocusActive = false
        self.boundedAeLock.unlock()
        dev.isSubjectAreaChangeMonitoringEnabled = false
        if !keepAeLocked {
          let centerPoint = CGPoint(x: Self.centerNormalizedCoord, y: Self.centerNormalizedCoord)
          if dev.isFocusPointOfInterestSupported {
            dev.focusPointOfInterest = centerPoint
          }
          Self.applyPreferredFocusMode(dev, preferSingleShot: false)
          Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
        }
        if releaseTapAe {
          let centerPoint = CGPoint(x: Self.centerNormalizedCoord, y: Self.centerNormalizedCoord)
          if dev.isExposurePointOfInterestSupported {
            dev.exposurePointOfInterest = centerPoint
          }
          if self.hasAutoExposureLimits {
            self.boundedAeLock.lock()
            self.applyBoundedExposureLocked(on: dev, forceCustom: false)
            self.boundedAeLock.unlock()
          } else {
            Self.applyPreferredExposureMode(dev, preferSingleShot: false)
          }
        }
        return
      }
      self.isManualFocusActive = true
      self.boundedAeLock.unlock()
      dev.isSubjectAreaChangeMonitoringEnabled = false
      if releaseTapAe {
        let centerPoint = CGPoint(x: Self.centerNormalizedCoord, y: Self.centerNormalizedCoord)
        if dev.isExposurePointOfInterestSupported {
          dev.exposurePointOfInterest = centerPoint
        }
        if self.hasAutoExposureLimits {
          self.boundedAeLock.lock()
          self.applyBoundedExposureLocked(on: dev, forceCustom: false)
          self.boundedAeLock.unlock()
        } else {
          Self.applyPreferredExposureMode(dev, preferSingleShot: false)
        }
      }
      FilmicFlashControl.applyTorchLocked(
        to: dev,
        config: self.flashConfiguration,
        afAssistPulseActive: false
      )
      guard dev.isLockingFocusWithCustomLensPositionSupported else { return }
      let maxD = (configured.minFocusDistanceDiopters > 0.0)
        ? configured.minFocusDistanceDiopters
        : FilmicIosCaptureConstants.defaultMaxDiopters
      let clampedDiopters = min(max(focusDioptersOrNorm, 0.0), maxD)
      let norm = 1.0 - (clampedDiopters / maxD)
      dev.setFocusModeLocked(lensPosition: Float(norm), completionHandler: nil)
    }
    return true
  }

  func setManualExposure(exposureTimeNs: Int64, iso: Int) throws -> Bool {
    try withLockedDevice { dev in
      self.boundedAeLock.lock()
      defer { self.boundedAeLock.unlock() }
      self.isTapExposurePinned = false
      self.needsBoundedExposureBiasReapply = false
      if exposureTimeNs <= 0 || iso <= 0 {
        self.isManualExposureActive = false
        self.applyPhotoPreviewFrameRateFloorLocked(
          on: dev,
          manualExposureActive: false,
          maxExposureTimeNs: self.aeMaxExposureTimeNs
        )
        if self.aeAfExplicitlyLocked && dev.isExposureModeSupported(.locked) {
          dev.exposureMode = .locked
        } else if self.hasAutoExposureLimits {
          self.applyBoundedExposureLocked(on: dev, forceCustom: false)
        } else {
          self.isBoundedCustomExposureActive = false
          self.latestMeteredExposureTimeNs = nil
          self.latestMeteredIso = nil
          Self.applyPreferredExposureMode(dev, preferSingleShot: false)
        }
        return
      }
      self.isManualExposureActive = true
      self.isBoundedCustomExposureActive = false
      self.latestMeteredExposureTimeNs = nil
      self.latestMeteredIso = nil
      self.applyPhotoPreviewFrameRateFloorLocked(
        on: dev,
        manualExposureActive: true,
        maxExposureTimeNs: self.aeMaxExposureTimeNs
      )
      guard dev.isExposureModeSupported(.custom) else { return }
      let format = dev.activeFormat
      let requestedDuration = CMTimeMake(
        value: max(1, exposureTimeNs),
        timescale: FilmicIosCaptureConstants.exposureTimescale)
      let clampedDuration = CMTimeClampToRange(
        requestedDuration,
        range: CMTimeRangeFromTimeToTime(
          start: format.minExposureDuration, end: format.maxExposureDuration))
      let clampedIso = min(max(Float(iso), format.minISO), format.maxISO)
      dev.setExposureModeCustom(duration: clampedDuration, iso: clampedIso, completionHandler: nil)
    }
    return true
  }

  func prepareShutterHalfPress(on queue: DispatchQueue) throws -> Bool {
    guard !isShutterCapturePendingNow else { return false }
    cancelAfAssistMonitors()
    let shouldPulse = FilmicFlashControl.shouldPulseAfAssist(
      supportsTorch: device.hasTorch && device.isTorchModeSupported(.on),
      config: flashConfiguration,
      continuousTracking: false,
      isManualFocusActive: isManualFocusActive,
      videoRecordingActive: isVideoRecordingActive
    )
    if !shouldPulse {
      if isManualFocusActive {
        return true
      }
      let alreadyFocused =
        !device.isAdjustingFocus
        && (device.focusMode == .continuousAutoFocus
          || device.focusMode == .autoFocus
          || device.focusMode == .locked)
      let fixedFocusOnly = !FilmicFocusConvergence.supportsMotorizedFocus(device)
      if alreadyFocused || fixedFocusOnly {
        return true
      }
    }
    if shouldPulse {
      boundedAeLock.lock()
      afAssistPulseActive = true
      boundedAeLock.unlock()
    }
    try withLockedDevice { dev in
      if !self.aeAfExplicitlyLocked {
        self.halfPressLocked = true
      }
      // Lock true ambient exposure BEFORE illuminating the temporary 20% AF-assist beam.
      if !self.isManualExposureActive && !self.isBoundedCustomExposureActive
        && dev.isExposureModeSupported(.locked)
      {
        dev.exposureMode = .locked
      }
      if shouldPulse {
        FilmicFlashControl.applyTorchLocked(
          to: dev,
          config: self.flashConfiguration,
          afAssistPulseActive: true
        )
      }
      if !self.isManualFocusActive {
        Self.applySmoothAutoFocusLocked(on: dev, forVideoRecording: self.isVideoRecordingActive)
        if dev.isFocusModeSupported(.autoFocus) {
          dev.focusMode = .autoFocus
        } else if dev.isFocusModeSupported(.locked) {
          dev.focusMode = .locked
        }
      }
    }
    if shouldPulse {
      var sawAdjusting = false
      focusObservation = device.observe(\.isAdjustingFocus, options: [.new]) { [weak self] _, change in
        let adjusting = change.newValue ?? false
        queue.async { [weak self] in
          guard let self = self, self.isAfAssistPulseActive else { return }
          if adjusting {
            sawAdjusting = true
          } else if sawAdjusting {
            self.disarmAfAssistPulse()
          }
        }
      }
      let timeoutItem = DispatchWorkItem { [weak self] in
        self?.disarmAfAssistPulse()
      }
      afAssistClearWorkItem = timeoutItem
      queue.asyncAfter(
        deadline: .now() + FilmicFlashControl.afAssistSafetyTimeoutSeconds,
        execute: timeoutItem
      )
    }
    return true
  }

  /// Releases a shutter half-press AF/AE lock and disarms any temporary AF-assist pulse when a
  /// touch-down or Camera Control half-press is cancelled without taking a photo.
  func cancelShutterHalfPress() -> Bool {
    guard !isShutterCapturePendingNow else { return false }
    boundedAeLock.lock()
    let wasHalfPressLocked = halfPressLocked
    let hadAfAssistPulse = afAssistPulseActive
    halfPressLocked = false
    boundedAeLock.unlock()
    supersedePendingTapAfScan(converged: false, disarmAssist: false)
    if hadAfAssistPulse {
      disarmAfAssistPulse()
    } else {
      cancelAfAssistMonitors()
    }
    guard wasHalfPressLocked else { return hadAfAssistPulse }
    if !aeAfExplicitlyLocked {
      restorePostCaptureAeAfIfNeeded()
    }
    return true
  }

  func withLockedDevice(_ body: (AVCaptureDevice) -> Void) throws {
    do {
      try device.lockForConfiguration()
    } catch {
      throw FilmicCameraError.captureFailed(
        "lockForConfiguration failed: \(error.localizedDescription)")
    }
    defer { device.unlockForConfiguration() }
    body(device)
  }

  func withBestEffortLockedDevice(_ body: (AVCaptureDevice) -> Void) {
    do {
      try withLockedDevice(body)
    } catch {
      NSLog("FilmicCamera: configuration lock failed: %@", String(describing: error))
    }
  }
}
