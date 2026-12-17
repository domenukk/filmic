import AVFoundation
import CoreGraphics
import Foundation

/// Requested macOS video recording controls: broadcast/cinema target FPS (`24/25/30/60`) and
/// optional explicit shutter lock (`exposureTimeNs` or 180° rule), or `nil` for Auto shutter.
@available(macOS 10.15, *)
struct FilmicMacVideoRecordingControls: Equatable {
  static let shutterAngle180Divisor: Int64 = 2
  static let frameRateMatchTolerance: Double = 0.25

  let targetFps: Int
  let lockedExposureTimeNs: Int64?

  init(targetFps: Int, exposureTimeNs: Int64?, lock180ShutterAngle: Bool) {
    let safeFps = max(1, targetFps)
    self.targetFps = safeFps
    if let explicitNs = exposureTimeNs, explicitNs > 0 {
      self.lockedExposureTimeNs = explicitNs
    } else if lock180ShutterAngle {
      self.lockedExposureTimeNs =
        Int64(FilmicCaptureConstants.nanosPerSecond)
        / (Int64(safeFps) * Self.shutterAngle180Divisor)
    } else {
      self.lockedExposureTimeNs = nil
    }
  }
}

/// A Mac camera session with a JPEG photo output at the largest size.
@available(macOS 10.15, *)
final class MacCameraSession {
  static let sensorOrientationDegrees = 0
  static let noRawReason = "macOS AVFoundation has no RAW photo capture; hardware JPEG tier"
  private static let nanosPerSecondTimescale: CMTimeScale = 1_000_000_000
  private static let postLockSceneChangeGraceSeconds: CFAbsoluteTime = 0.6
  private static let selectedResultKey = "selected"
  private static let focusDistanceResultKey = "focusDistanceM"
  private static let exposureBiasResultKey = "exposureBiasEv"
  private static let aeAfLockedResultKey = "aeAfLocked"
  private static let manualSensorActiveResultKey = "manualSensorActive"

  let session: AVCaptureSession
  let stateLock = NSRecursiveLock()
  private let controlQueue: DispatchQueue?
  private(set) var device: AVCaptureDevice
  private(set) var deviceInput: AVCaptureDeviceInput
  let photoOutput: AVCapturePhotoOutput
  private weak var previewVideoOutput: AVCaptureVideoDataOutput?
  private(set) var facing: LensFacingWire

  private(set) var focusPointNorm = CGPoint(
    x: FilmicMacCaptureConstants.centerNormalizedCoord,
    y: FilmicMacCaptureConstants.centerNormalizedCoord
  )
  private var pinnedTapFocusPoint: CGPoint?
  var tapExposurePinned: Bool = false
  private var afSceneChangeArmedAfter: CFAbsoluteTime = .infinity
  private var pendingTapAfScan: TapFocusKvoWaitHandle?
  private var subjectAreaObserver: NSObjectProtocol?
  private var unpolledAfSceneChanged: Bool = false
  private var shutterCapturePending: Bool = false
  private(set) var exposureBiasEv: Double = 0.0
  private(set) var aeAfLocked: Bool = false
  private var aeAfAwbLocked: Bool = false
  private var manualWbLocked: Bool = false
  private var effectiveAwbLocked: Bool { aeAfAwbLocked || manualWbLocked }
  private(set) var manualFocusActive: Bool = false
  private var halfPressLocked: Bool = false
  private(set) var focusDistanceM: Double = FilmicMacCaptureConstants.defaultFocusDistanceM
  private(set) var manualSensorActive: Bool = false
  var exposureTimeNs: Int64 = FilmicMacCaptureConstants.defaultExposureTimeNs
  var iso: Int = FilmicMacCaptureConstants.defaultIso
  var latestMeteredExposureTimeNs: Int64 = FilmicMacCaptureConstants.defaultExposureTimeNs
  var latestMeteredIso: Int = FilmicMacCaptureConstants.defaultIso
  var isBoundedCustomExposureActive: Bool = false
  var referenceConvergedLumaY: Double = FilmicMacCaptureConstants.defaultReferenceLumaY
  var lastBoundedAeUpdateTime: CFAbsoluteTime = 0.0
  var lastLumaSampleTime: CFAbsoluteTime = -FilmicMacCaptureConstants.minBoundedAeUpdateIntervalS
  var minIsoLimit: Int?
  var maxIsoLimit: Int?
  var minExposureTimeNsLimit: Int64?
  var maxExposureTimeNsLimit: Int64?
  private var videoRecordingControlsActive: Bool = false
  private var videoShutterLockApplied: Bool = false
  private(set) var flashConfiguration = FilmicFlashConfiguration()

  func notifyShutterCaptureStarting() {
    stateLock.lock()
    shutterCapturePending = true
    stateLock.unlock()
  }

  func clearShutterCapturePending() {
    stateLock.lock()
    shutterCapturePending = false
    stateLock.unlock()
  }

  var isShutterCapturePendingNow: Bool {
    stateLock.lock()
    defer { stateLock.unlock() }
    return shutterCapturePending
  }

  func consumeAfSceneChanged() -> Bool {
    stateLock.lock()
    defer { stateLock.unlock() }
    let changed = unpolledAfSceneChanged
    unpolledAfSceneChanged = false
    return changed
  }

  var hasAutoExposureLimits: Bool {
    stateLock.lock()
    defer { stateLock.unlock() }
    return minIsoLimit != nil || maxIsoLimit != nil || minExposureTimeNsLimit != nil
      || maxExposureTimeNsLimit != nil
  }

  func telemetryStateSnapshot() -> (
    manualSensorActive: Bool,
    isBoundedCustomExposureActive: Bool,
    exposureTimeNs: Int64,
    iso: Int,
    latestMeteredExposureTimeNs: Int64,
    latestMeteredIso: Int,
    focusDistanceM: Double
  ) {
    stateLock.lock()
    defer { stateLock.unlock() }
    return (
      manualSensorActive: manualSensorActive,
      isBoundedCustomExposureActive: isBoundedCustomExposureActive,
      exposureTimeNs: exposureTimeNs,
      iso: iso,
      latestMeteredExposureTimeNs: latestMeteredExposureTimeNs,
      latestMeteredIso: latestMeteredIso,
      focusDistanceM: focusDistanceM
    )
  }

  func captureTelemetrySnapshot() -> (
    cameraId: String,
    activePhysicalCameraId: String,
    apertureFNumber: Double?
  ) {
    stateLock.lock()
    let dev = device
    stateLock.unlock()
    let constituent = FilmicMacCameraDevices.resolveActiveConstituentTelemetry(for: dev)
    return (dev.uniqueID, constituent.activePhysicalCameraId, constituent.apertureFNumber)
  }

  func isLowLightSceneNow() -> Bool {
    stateLock.lock()
    let isoVal = isBoundedCustomExposureActive ? latestMeteredIso : iso
    let expNs = isBoundedCustomExposureActive ? latestMeteredExposureTimeNs : exposureTimeNs
    let lumaY = referenceConvergedLumaY
    stateLock.unlock()
    let expSec = Double(expNs) / FilmicCaptureConstants.nanosPerSecond
    return Float(isoVal) >= FilmicCaptureConstants.lowLightReferenceIsoThreshold
      || expSec >= FilmicCaptureConstants.lowLightReferenceExposureSeconds
      || (lumaY.isFinite && lumaY < FilmicMacCaptureConstants.minReferenceLumaY)
  }

  private static func makeDeviceInput(for device: AVCaptureDevice) throws -> AVCaptureDeviceInput {
    do {
      return try AVCaptureDeviceInput(device: device)
    } catch {
      throw FilmicCameraError.openFailed("\(device.localizedName): \(error.localizedDescription)")
    }
  }

  /// Disables hardware connection mirroring (`A2` Single-Mirror Invariant): sensor buffers
  /// stay unmirrored on both `photoOutput` and `videoOutput`, and Flutter's `ViewfinderBmpFrame`
  /// (`Transform.flip(flipX: true)`) performs the single horizontal selfie mirror on screen.
  static func disableVideoMirroring(on output: AVCaptureOutput?) {
    if let connection = output?.connection(with: .video), connection.isVideoMirroringSupported {
      connection.automaticallyAdjustsVideoMirroring = false
      connection.isVideoMirrored = false
    }
  }

  /// Leaves the session inside `beginConfiguration`; call `commit` after
  /// adding any preview output.
  init(
    facing: LensFacingWire,
    preferredCameraId: String? = nil,
    controlQueue: DispatchQueue? = nil
  ) throws {
    try FilmicCameraPermission.ensureGranted()
    self.controlQueue = controlQueue
    let device = try FilmicMacCameraDevices.find(facing, preferredCameraId: preferredCameraId)
    let input = try Self.makeDeviceInput(for: device)
    let session = AVCaptureSession()
    session.beginConfiguration()
    if session.canSetSessionPreset(.high) {
      session.sessionPreset = .high
    } else {
      session.sessionPreset = .photo
    }
    guard session.canAddInput(input) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected \(device.localizedName)")
    }
    session.addInput(input)
    let photoOutput = AVCapturePhotoOutput()
    guard session.canAddOutput(photoOutput) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected the photo output")
    }
    session.addOutput(photoOutput)
    Self.configureMaxPhotoDimensions(photoOutput: photoOutput, device: device)
    Self.disableVideoMirroring(on: photoOutput)
    self.session = session
    self.device = device
    self.deviceInput = input
    self.photoOutput = photoOutput
    self.facing = FilmicMacCameraDevices.inferFacing(for: device)
    registerSubjectAreaObserver(for: device)
  }

  deinit {
    unregisterSubjectAreaObserver()
    supersedePendingTapAfScan(converged: false)
  }

  private func registerSubjectAreaObserver(for targetDevice: AVCaptureDevice) {
    unregisterSubjectAreaObserver()
    subjectAreaObserver = NotificationCenter.default.addObserver(
      forName: Notification.Name(rawValue: FilmicCaptureConstants.subjectAreaDidChangeNotificationName),
      object: targetDevice,
      queue: nil
    ) { [weak self] _ in
      self?.handleSubjectAreaDidChange()
    }
  }

  private func unregisterSubjectAreaObserver() {
    if let observer = subjectAreaObserver {
      NotificationCenter.default.removeObserver(observer)
      subjectAreaObserver = nil
    }
  }

  private func handleSubjectAreaDidChange() {
    let releaseBlock = { [weak self] in
      guard let self = self else { return }
      guard !self.isShutterCapturePendingNow else { return }
      let centerPoint = CGPoint(
        x: FilmicMacCaptureConstants.centerNormalizedCoord,
        y: FilmicMacCaptureConstants.centerNormalizedCoord
      )
      self.stateLock.lock()
      let shouldRelease =
        (self.pinnedTapFocusPoint != nil || self.tapExposurePinned)
        && self.pendingTapAfScan == nil
        && !self.aeAfLocked
        && !self.manualFocusActive
        && CFAbsoluteTimeGetCurrent() >= self.afSceneChangeArmedAfter
      let manualExposure = self.manualSensorActive
      let boundedExposure = self.isBoundedCustomExposureActive
      if shouldRelease {
        self.pinnedTapFocusPoint = nil
        self.tapExposurePinned = false
        self.afSceneChangeArmedAfter = .infinity
        self.focusPointNorm = centerPoint
        self.unpolledAfSceneChanged = true
      }
      self.stateLock.unlock()
      guard shouldRelease else { return }

      self.supersedePendingTapAfScan(converged: false)
      self.withBestEffortLockedDevice { dev in
        if dev.isFocusPointOfInterestSupported {
          dev.focusPointOfInterest = centerPoint
        }
        Self.applyFocusMode(dev, primary: .continuousAutoFocus, fallback: .autoFocus)
        if !manualExposure {
          if dev.isExposurePointOfInterestSupported {
            dev.exposurePointOfInterest = centerPoint
          }
          if !boundedExposure {
            Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
          }
        }
      }
    }

    if let queue = controlQueue {
      queue.async(execute: releaseBlock)
    } else {
      releaseBlock()
    }
  }

  private static func configureMaxPhotoDimensions(
    photoOutput: AVCapturePhotoOutput,
    device: AVCaptureDevice
  ) {
    if #available(macOS 13.0, *),
      let largest = FilmicMacCameraDevices.largestSupportedMaxPhotoDimensions(for: device)
    {
      photoOutput.maxPhotoDimensions = largest
    }
  }

  func addPreview(
    delegate: AVCaptureVideoDataOutputSampleBufferDelegate, queue: DispatchQueue
  ) throws {
    let video = AVCaptureVideoDataOutput()
    video.videoSettings = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)
    ]
    video.alwaysDiscardsLateVideoFrames = true
    video.setSampleBufferDelegate(delegate, queue: queue)
    guard session.canAddOutput(video) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected the preview output")
    }
    session.addOutput(video)
    Self.disableVideoMirroring(on: video)
    previewVideoOutput = video
  }

  func commit() {
    session.commitConfiguration()
  }

  func startRunning() throws {
    session.startRunning()
    guard session.isRunning else {
      throw FilmicCameraError.sessionConfigureFailed("Capture session did not start")
    }
  }

  func stop() {
    unregisterSubjectAreaObserver()
    supersedePendingTapAfScan(converged: false)
    clearVideoRecordingControls()
    stateLock.lock()
    shutterCapturePending = false
    unpolledAfSceneChanged = false
    stateLock.unlock()
    session.stopRunning()
  }

  /// Applies target video frame rate (`activeVideoMinFrameDuration`/`activeVideoMaxFrameDuration`
  /// when supported by `device.activeFormat`) and optional explicit shutter-lock exposure for a
  /// recording session without clobbering user manual exposure or forcing locks in Auto mode.
  @discardableResult
  func applyVideoRecordingControls(_ controls: FilmicMacVideoRecordingControls) -> Int {
    let ranges = device.activeFormat.videoSupportedFrameRateRanges
    let requestedFps = Double(max(1, controls.targetFps))
    let clampedFps: Int
    let clampedFrameDuration: CMTime?
    if !ranges.isEmpty {
      let chosenRange =
        ranges.first {
          requestedFps >= $0.minFrameRate - FilmicMacVideoRecordingControls.frameRateMatchTolerance
            && requestedFps <= $0.maxFrameRate + FilmicMacVideoRecordingControls.frameRateMatchTolerance
        }
        ?? ranges.min { lhs, rhs in
          let lhsDist = min(abs(requestedFps - lhs.minFrameRate), abs(requestedFps - lhs.maxFrameRate))
          let rhsDist = min(abs(requestedFps - rhs.minFrameRate), abs(requestedFps - rhs.maxFrameRate))
          return lhsDist < rhsDist
        }
        ?? ranges[0]
      let boundedFps = min(max(requestedFps, chosenRange.minFrameRate), chosenRange.maxFrameRate)
      clampedFps = max(1, Int(boundedFps.rounded()))
      let rawDuration = CMTime(value: 1, timescale: CMTimeScale(clampedFps))
      let durationRange = CMTimeRangeFromTimeToTime(
        start: chosenRange.minFrameDuration,
        end: chosenRange.maxFrameDuration
      )
      clampedFrameDuration = CMTimeClampToRange(rawDuration, range: durationRange)
    } else {
      clampedFps = max(1, controls.targetFps)
      clampedFrameDuration = nil
    }

    stateLock.lock()
    let manualActive = manualSensorActive
    let lockedNs = controls.lockedExposureTimeNs
    let clampedLockedNs: Int64? = lockedNs.map { ns in
      min(
        max(ns, FilmicMacCaptureConstants.minExposureTimeNs),
        FilmicMacCaptureConstants.maxExposureTimeNs
      )
    }
    videoRecordingControlsActive = true
    if !manualActive, let appliedNs = clampedLockedNs {
      exposureTimeNs = appliedNs
      videoShutterLockApplied = true
    } else {
      videoShutterLockApplied = false
    }
    stateLock.unlock()

    withBestEffortLockedDevice { dev in
      if let frameDuration = clampedFrameDuration {
        dev.activeVideoMinFrameDuration = frameDuration
        dev.activeVideoMaxFrameDuration = frameDuration
      }
      if !manualActive && clampedLockedNs != nil {
        Self.applyExposureMode(dev, primary: .locked, fallback: .autoExpose)
      }
    }
    return clampedFps
  }

  /// Restores photo-mode frame rate bounds and releases any recording-scoped shutter lock.
  func clearVideoRecordingControls() {
    stateLock.lock()
    let wasActive = videoRecordingControlsActive
    let hadShutterLock = videoShutterLockApplied
    videoRecordingControlsActive = false
    videoShutterLockApplied = false
    let manualActive = manualSensorActive
    let keepLocked = aeAfLocked
    stateLock.unlock()
    guard wasActive || hadShutterLock else { return }
    if !manualActive {
      withBestEffortLockedDevice { dev in
        dev.activeVideoMinFrameDuration = .invalid
        dev.activeVideoMaxFrameDuration = .invalid
        if hadShutterLock && !keepLocked {
          Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
        }
      }
    }
  }

  var deviceMake: String { device.manufacturer }

  var deviceModel: String { "\(device.localizedName) (\(device.modelID))" }

  /// Largest still size of the configured output.
  var stillDimensions: CMVideoDimensions {
    if #available(macOS 13.0, *) {
      let maxDims = photoOutput.maxPhotoDimensions
      if maxDims.width > 0 && maxDims.height > 0 {
        return maxDims
      }
    }
    return CMVideoFormatDescriptionGetDimensions(device.activeFormat.formatDescription)
  }

  var capabilities: [String: Any] {
    let dimensions = stillDimensions
    let physicalSpecs = FilmicMacCameraDevices.enumeratePhysicalSpecs()
    let activeSpec = FilmicMacCameraDevices.lensDescriptor(for: device, facing: facing)
    let constituentTelemetry = FilmicMacCameraDevices.resolveActiveConstituentTelemetry(for: device)
    // macOS AVFoundation does not expose `AVCaptureDevice.lensAperture` (iOS-only API).
    let supportsVariableAperture = false
    let flashCaps = FilmicFlashControl.probeCapabilities(device: device, photoOutput: photoOutput)
    var map: [String: Any] = [
      FilmicCameraKey.hasCameraHardware: true,
      FilmicCameraKey.supportsRawSensor: false,
      FilmicCameraKey.deviceMake: deviceMake,
      FilmicCameraKey.deviceModel: deviceModel,
      FilmicCameraKey.cfaPattern: FilmicCaptureConstants.noCfaPattern,
      FilmicCameraKey.sensorWidth: max(1, Int(dimensions.width)),
      FilmicCameraKey.sensorHeight: max(1, Int(dimensions.height)),
      FilmicCameraKey.lensFacing: facing.rawValue,
      FilmicCameraKey.sensorOrientationDegrees: Self.sensorOrientationDegrees,
      FilmicCameraKey.rawResolutionMode: RawResolutionMode.none.rawValue,
      FilmicCameraKey.cameraId: device.uniqueID,
      FilmicCameraKey.activePhysicalCameraId: constituentTelemetry.activePhysicalCameraId,
      FilmicCameraKey.fallbackReason: Self.noRawReason,
      FilmicCameraKey.physicalCameras: physicalSpecs.map { $0.channelMap },
      FilmicCameraKey.focalLengthMm: activeSpec.focalLengthMm,
      FilmicCameraKey.sensorWidthMm: activeSpec.sensorWidthMm,
      FilmicCameraKey.sensorHeightMm: activeSpec.sensorHeightMm,
      FilmicCameraKey.pixelWidth: activeSpec.pixelWidth,
      FilmicCameraKey.pixelHeight: activeSpec.pixelHeight,
      FilmicCameraKey.equivalentFocalMm: activeSpec.equivalentFocalMm,
      FilmicCameraKey.supportsFocusRegions: device.isFocusPointOfInterestSupported,
      FilmicCameraKey.supportsExposureRegions: device.isExposurePointOfInterestSupported,
      FilmicCameraKey.supportsAeLock: device.isExposureModeSupported(.locked),
      FilmicCameraKey.supportsAfLock: device.isFocusModeSupported(.locked),
      FilmicCameraKey.supportsManualFocus: device.isFocusModeSupported(.locked),
      // macOS does not attach AVMetadata/Vision face detection; advertise honestly.
      FilmicCameraKey.supportsFaceDetection: false,
      FilmicCameraKey.supportsFlash: flashCaps.supportsFlash,
      FilmicCameraKey.supportsTorch: flashCaps.supportsTorch,
      FilmicCameraKey.supportsVariableTorchStrength: flashCaps.supportsVariableTorchStrength,
      FilmicCameraKey.supportsVariableAperture: supportsVariableAperture,
      FilmicCameraKey.focusDistanceCalibration: FocusCalibrationWire.approximate.rawValue,
      FilmicCameraKey.minFocusDistanceDiopters: FilmicMacCaptureConstants.defaultMaxDiopters,
      FilmicCameraKey.exposureCompensationRangeStops: [
        FilmicCameraKey.minEv: FilmicMacCaptureConstants.minExposureBiasEv,
        FilmicCameraKey.maxEv: FilmicMacCaptureConstants.maxExposureBiasEv,
        FilmicCameraKey.stepEv: FilmicMacCaptureConstants.defaultEvStep,
      ],
      FilmicCameraKey.exposureTimeRangeNs: [
        FilmicCameraKey.minNs: FilmicMacCaptureConstants.minExposureTimeNs,
        FilmicCameraKey.maxNs: FilmicMacCaptureConstants.maxExposureTimeNs,
      ],
      FilmicCameraKey.isoRange: [
        FilmicCameraKey.minIso: FilmicMacCaptureConstants.minIso,
        FilmicCameraKey.maxIso: FilmicMacCaptureConstants.maxIso,
      ],
      FilmicCameraKey.supportedLogSource: LogSourceWire.none.rawValue,
      FilmicCameraKey.supports10BitHdrEncode: false,
      FilmicCameraKey.maxVideoFps: max(
        0,
        Int(
          device.activeFormat.videoSupportedFrameRateRanges
            .map(\.maxFrameRate)
            .max()?
            .rounded() ?? 0
        )
      ),
      FilmicCameraKey.supportsOpticalStabilization: false,
      FilmicCameraKey.supportsVideoStabilization: false,
    ]
    if let aperture = constituentTelemetry.apertureFNumber ?? activeSpec.apertureFNumber {
      map[FilmicCameraKey.apertureFNumber] = aperture
    }
    return map
  }

  /// Switches the active `AVCaptureDevice` in this session to `cameraId` (`uniqueID`),
  /// reconfigures the session input, and returns the updated lens descriptor & capabilities map.
  func selectPhysicalCamera(cameraId: String) throws -> [String: Any] {
    let (newDevice, newFacing) = try FilmicMacCameraDevices.findById(cameraId)
    if newDevice.uniqueID != device.uniqueID {
      unregisterSubjectAreaObserver()
      supersedePendingTapAfScan(converged: false)
      let newInput = try Self.makeDeviceInput(for: newDevice)
      session.beginConfiguration()
      session.removeInput(deviceInput)
      guard session.canAddInput(newInput) else {
        if session.canAddInput(deviceInput) {
          session.addInput(deviceInput)
        }
        session.commitConfiguration()
        registerSubjectAreaObserver(for: device)
        throw FilmicCameraError.sessionConfigureFailed(
          "Session rejected input for \(newDevice.localizedName)"
        )
      }
      session.addInput(newInput)
      Self.configureMaxPhotoDimensions(photoOutput: photoOutput, device: newDevice)
      Self.disableVideoMirroring(on: photoOutput)
      Self.disableVideoMirroring(on: previewVideoOutput)
      session.commitConfiguration()
      stateLock.lock()
      self.device = newDevice
      self.deviceInput = newInput
      self.facing = newFacing
      self.pinnedTapFocusPoint = nil
      self.tapExposurePinned = false
      self.manualFocusActive = false
      self.halfPressLocked = false
      self.unpolledAfSceneChanged = false
      let keepWbLocked = self.aeAfLocked || self.effectiveAwbLocked
      stateLock.unlock()
      if !keepWbLocked {
        withBestEffortLockedDevice { dev in
          FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: false)
        }
      }
      registerSubjectAreaObserver(for: newDevice)
    }
    var updated = capabilities
    let descriptor = FilmicMacCameraDevices.lensDescriptor(for: device, facing: facing)
    for (k, v) in descriptor.channelMap {
      updated[k] = v
    }
    updated[Self.selectedResultKey] = true
    return updated
  }

  static func applyFocusMode(
    _ dev: AVCaptureDevice,
    primary: AVCaptureDevice.FocusMode,
    fallback: AVCaptureDevice.FocusMode? = nil
  ) {
    if dev.isFocusModeSupported(primary) {
      dev.focusMode = primary
    } else if let fallback = fallback, dev.isFocusModeSupported(fallback) {
      dev.focusMode = fallback
    }
  }

  static func applyExposureMode(
    _ dev: AVCaptureDevice,
    primary: AVCaptureDevice.ExposureMode,
    fallback: AVCaptureDevice.ExposureMode? = nil
  ) {
    if dev.isExposureModeSupported(primary) {
      dev.exposureMode = primary
    } else if let fallback = fallback, dev.isExposureModeSupported(fallback) {
      dev.exposureMode = fallback
    }
  }

  private func supersedePendingTapAfScan(converged: Bool) {
    stateLock.lock()
    let existing = pendingTapAfScan
    pendingTapAfScan = nil
    stateLock.unlock()
    if let existing = existing {
      existing.finish(converged: converged)
    }
  }

  /// Non-blocking KVO tap-AF (`AF-08`): applies focus & exposure point of interest without
  /// `Thread.sleep` and without clobbering active manual exposure (`manualSensorActive`).
  func setFocusMeteringPoint(
    normX: Double,
    normY: Double,
    continuousTracking: Bool = false,
    on queue: DispatchQueue,
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    let clampedX = min(max(normX, 0.0), 1.0)
    let clampedY = min(max(normY, 0.0), 1.0)
    let point = CGPoint(x: clampedX, y: clampedY)
    supersedePendingTapAfScan(converged: false)

    let canWaitForDiscreteAf =
      !continuousTracking
      && FilmicFocusConvergence.supportsMotorizedFocus(device)
      && !isShutterCapturePendingNow

    stateLock.lock()
    unpolledAfSceneChanged = false
    pinnedTapFocusPoint = continuousTracking ? nil : point
    tapExposurePinned = !continuousTracking && !manualSensorActive
    afSceneChangeArmedAfter =
      canWaitForDiscreteAf || continuousTracking
      ? .infinity
      : CFAbsoluteTimeGetCurrent() + Self.postLockSceneChangeGraceSeconds
    focusPointNorm = point
    manualFocusActive = false
    if !continuousTracking {
      aeAfLocked = false
      aeAfAwbLocked = false
      halfPressLocked = false
      if !manualSensorActive {
        isBoundedCustomExposureActive = false
      }
    }
    let keepWbLocked = effectiveAwbLocked
    let manualExposure = manualSensorActive
    let currentlyBounded = isBoundedCustomExposureActive
    stateLock.unlock()

    do {
      try withLockedDevice { dev in
        if !continuousTracking {
          FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: keepWbLocked)
        }
        if dev.isFocusPointOfInterestSupported {
          dev.focusPointOfInterest = point
        }
        Self.applyFocusMode(
          dev,
          primary: continuousTracking ? .continuousAutoFocus : .autoFocus,
          fallback: continuousTracking ? .autoFocus : .continuousAutoFocus
        )
        if dev.isExposurePointOfInterestSupported {
          dev.exposurePointOfInterest = point
        }
        if !manualExposure && (!continuousTracking || !currentlyBounded) {
          Self.applyExposureMode(
            dev,
            primary: continuousTracking ? .continuousAutoExposure : .autoExpose,
            fallback: continuousTracking ? .autoExpose : .continuousAutoExposure
          )
        }
      }
    } catch {
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)))
      return
    }

    let afAssistActive =
      flashConfiguration.afAssistLight.isEnabled && !flashConfiguration.flashMode.isContinuousTorch
    guard canWaitForDiscreteAf else {
      stateLock.lock()
      let state = controlStateMap()
      stateLock.unlock()
      completion(.success(state))
      return
    }

    var createdHandle: TapFocusKvoWaitHandle?
    let handle = TapFocusKvoWaitHandle(
      device: device,
      afAssistActive: afAssistActive,
      on: queue
    ) { [weak self] converged in
      guard let self = self else {
        completion(.failure(.notActive))
        return
      }
      self.stateLock.lock()
      let wasActiveScan: Bool
      if let activeHandle = createdHandle, self.pendingTapAfScan === activeHandle {
        self.pendingTapAfScan = nil
        wasActiveScan = true
      } else {
        wasActiveScan = false
      }
      let stillPinned = self.pinnedTapFocusPoint != nil
      let keepLocked = self.aeAfLocked
      if wasActiveScan && stillPinned && !keepLocked && !continuousTracking {
        self.afSceneChangeArmedAfter =
          CFAbsoluteTimeGetCurrent() + Self.postLockSceneChangeGraceSeconds
      }
      let state = self.controlStateMap(applied: converged)
      self.stateLock.unlock()
      completion(.success(state))
    }
    createdHandle = handle
    stateLock.lock()
    pendingTapAfScan = handle
    stateLock.unlock()
  }

  /// Stores EV exposure compensation bias without mutating `exposurePointOfInterest` or
  /// clobbering manual / bounded exposure state (`AF-15`).
  func setExposureBias(evStops: Double) throws -> [String: Any] {
    let clampedEv = min(
      max(evStops, FilmicMacCaptureConstants.minExposureBiasEv),
      FilmicMacCaptureConstants.maxExposureBiasEv
    )
    stateLock.lock()
    let skipContinuousRestore =
      aeAfLocked || tapExposurePinned || manualSensorActive || isBoundedCustomExposureActive || pinnedTapFocusPoint != nil
    stateLock.unlock()
    if !skipContinuousRestore {
      try withLockedDevice { dev in
        Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
      }
    }
    stateLock.lock()
    exposureBiasEv = clampedEv
    let state = controlStateMap()
    stateLock.unlock()
    return state
  }

  /// Locks or unlocks AE, AF, and AWB (`whiteBalanceMode`) on the active `AVCaptureDevice`
  /// (`AF-15`), preserving active manual exposure (`manualSensorActive`) when `locked == false`.
  func setAeAfLock(locked: Bool) throws -> [String: Any] {
    let centerPoint = CGPoint(
      x: FilmicMacCaptureConstants.centerNormalizedCoord,
      y: FilmicMacCaptureConstants.centerNormalizedCoord
    )
    if !locked {
      supersedePendingTapAfScan(converged: false)
    }
    stateLock.lock()
    let manualExposure = manualSensorActive
    let manualFocus = manualFocusActive
    let boundedExposure = isBoundedCustomExposureActive
    let keepWbLocked = locked || manualWbLocked
    stateLock.unlock()

    try withLockedDevice { dev in
      if !locked {
        if !manualFocus && dev.isFocusPointOfInterestSupported {
          dev.focusPointOfInterest = centerPoint
        }
        if !manualExposure && dev.isExposurePointOfInterestSupported {
          dev.exposurePointOfInterest = centerPoint
        }
      }
      if !manualFocus {
        Self.applyFocusMode(
          dev,
          primary: locked ? .locked : .continuousAutoFocus,
          fallback: locked ? nil : .autoFocus
        )
      }
      if !manualExposure {
        if locked {
          Self.applyExposureMode(dev, primary: .locked, fallback: nil)
        } else if !boundedExposure {
          Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
        }
      }
      FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: keepWbLocked)
    }
    stateLock.lock()
    unpolledAfSceneChanged = false
    aeAfLocked = locked
    aeAfAwbLocked = locked
    tapExposurePinned = false
    halfPressLocked = false
    if !locked {
      pinnedTapFocusPoint = nil
      focusPointNorm = centerPoint
    }
    let state = controlStateMap()
    stateLock.unlock()
    return state
  }

  /// Locks or unlocks `AVCaptureDevice.whiteBalanceMode` independently of AE/AF lock
  /// without disturbing focus or exposure modes.
  func setWhiteBalanceLock(locked: Bool) throws -> [String: Any] {
    stateLock.lock()
    let keepWbLocked = aeAfAwbLocked || locked
    stateLock.unlock()
    var applied = false
    try withLockedDevice { dev in
      applied = FilmicFocusConvergence.applyWhiteBalanceLock(on: dev, locked: keepWbLocked)
    }
    stateLock.lock()
    manualWbLocked = locked
    let state = controlStateMap(applied: applied)
    stateLock.unlock()
    return state
  }

  /// Locks `AVCaptureDevice` focus mode and records manual focus distance without overwriting
  /// `focusPointOfInterest` or resetting `manualSensorActive` (`AF-15`), or restores continuous
  /// autofocus when `focusDioptersOrNorm < 0.0`.
  func setManualFocus(focusDioptersOrNorm: Double) throws -> [String: Any] {
    supersedePendingTapAfScan(converged: false)
    stateLock.lock()
    unpolledAfSceneChanged = false
    pinnedTapFocusPoint = nil
    halfPressLocked = false
    let keepLocked = aeAfLocked
    let wasTapExposurePinned = tapExposurePinned
    let manualExposure = manualSensorActive
    let boundedExposure = isBoundedCustomExposureActive
    if !keepLocked {
      tapExposurePinned = false
    }
    stateLock.unlock()
    let releaseTapAe = wasTapExposurePinned && !keepLocked && !manualExposure && !boundedExposure

    if focusDioptersOrNorm < 0.0 {
      try withLockedDevice { dev in
        if !keepLocked {
          Self.applyFocusMode(dev, primary: .continuousAutoFocus, fallback: .autoFocus)
        }
        if releaseTapAe {
          Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
        }
      }
      stateLock.lock()
      focusDistanceM = FilmicMacCaptureConstants.defaultFocusDistanceM
      manualFocusActive = false
      let state = controlStateMap()
      stateLock.unlock()
      return state
    }
    let resolvedDistanceM: Double
    if focusDioptersOrNorm > 1.0 {
      resolvedDistanceM = min(
        max(1.0 / focusDioptersOrNorm, FilmicMacCaptureConstants.minFocusDistanceM),
        FilmicMacCaptureConstants.maxFocusDistanceM
      )
    } else {
      let clampedNorm = min(max(focusDioptersOrNorm, 0.0), 1.0)
      let minD = 1.0 / FilmicMacCaptureConstants.maxFocusDistanceM
      let maxD = 1.0 / FilmicMacCaptureConstants.minFocusDistanceM
      let diopter = minD + clampedNorm * (maxD - minD)
      resolvedDistanceM = min(
        max(
          1.0 / max(diopter, FilmicMacCaptureConstants.minManualDiopterFloor),
          FilmicMacCaptureConstants.minFocusDistanceM
        ),
        FilmicMacCaptureConstants.maxFocusDistanceM
      )
    }
    try withLockedDevice { dev in
      Self.applyFocusMode(dev, primary: .locked, fallback: .autoFocus)
      if releaseTapAe {
        Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
      }
    }
    stateLock.lock()
    focusDistanceM = resolvedDistanceM
    manualFocusActive = true
    let state = controlStateMap()
    stateLock.unlock()
    return state
  }

  /// Locks `AVCaptureDevice` exposure configuration and records manual shutter time & ISO.
  func setManualExposure(exposureTimeNs: Int64, iso: Int) throws -> [String: Any] {
    if exposureTimeNs <= 0 || iso <= 0 {
      stateLock.lock()
      let keepLocked = aeAfLocked
      tapExposurePinned = false
      stateLock.unlock()
      try withLockedDevice { dev in
        dev.activeVideoMinFrameDuration = .invalid
        dev.activeVideoMaxFrameDuration = .invalid
        if keepLocked {
          Self.applyExposureMode(dev, primary: .locked, fallback: .autoExpose)
        } else {
          Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
        }
      }
      stateLock.lock()
      manualSensorActive = false
      isBoundedCustomExposureActive = false
      let state = controlStateMap()
      stateLock.unlock()
      return state
    }
    let clampedNs = min(
      max(exposureTimeNs, FilmicMacCaptureConstants.minExposureTimeNs),
      FilmicMacCaptureConstants.maxExposureTimeNs
    )
    let clampedIso = min(
      max(iso, FilmicMacCaptureConstants.minIso),
      FilmicMacCaptureConstants.maxIso
    )
    try withLockedDevice { dev in
      let targetDuration = CMTimeMake(value: clampedNs, timescale: Self.nanosPerSecondTimescale)
      for range in dev.activeFormat.videoSupportedFrameRateRanges {
        if CMTimeCompare(targetDuration, range.minFrameDuration) >= 0
          && CMTimeCompare(targetDuration, range.maxFrameDuration) <= 0
        {
          dev.activeVideoMinFrameDuration = targetDuration
          dev.activeVideoMaxFrameDuration = targetDuration
          break
        }
      }
      // macOS AVFoundation marks `minISO`/`maxISO`/`setExposureModeCustom` unavailable;
      // lock exposure using macOS-supported exposure modes.
      Self.applyExposureMode(dev, primary: .locked, fallback: .autoExpose)
    }
    stateLock.lock()
    self.exposureTimeNs = clampedNs
    self.iso = clampedIso
    self.manualSensorActive = true
    self.tapExposurePinned = false
    self.isBoundedCustomExposureActive = false
    let state = controlStateMap()
    stateLock.unlock()
    return state
  }

  func controlStateMap(applied: Bool = true) -> [String: Any] {
    [
      FilmicCameraKey.applied: applied,
      Self.focusDistanceResultKey: focusDistanceM,
      Self.exposureBiasResultKey: exposureBiasEv,
      Self.aeAfLockedResultKey: aeAfLocked,
      Self.manualSensorActiveResultKey: manualSensorActive,
      FilmicCameraArg.normX: Double(focusPointNorm.x),
      FilmicCameraArg.normY: Double(focusPointNorm.y),
      FilmicCameraArg.exposureTimeNs: exposureTimeNs,
      FilmicCameraArg.iso: iso,
    ]
  }

  func withLockedDevice(_ body: (AVCaptureDevice) -> Void) throws {
    do {
      try device.lockForConfiguration()
    } catch {
      throw FilmicCameraError.captureFailed(
        "lockForConfiguration failed: \(error.localizedDescription)"
      )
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

  static func benchmarkVideoModes(activeDevice: AVCaptureDevice? = nil) -> [[String: Any]] {
    FilmicMacVideoRecorder.benchmarkVideoModes(activeDevice: activeDevice)
  }

  static func developLogVideoClip(
    sourceClipPath: String, outputClipPath: String, recipeJson: String, logSource: String
  ) throws -> [String: Any] {
    try FilmicMacVideoRecorder.developLogVideoClip(
      sourceClipPath: sourceClipPath, outputClipPath: outputClipPath,
      recipeJson: recipeJson, logSource: logSource)
  }

  func jpegSettings() throws -> AVCapturePhotoSettings {
    guard photoOutput.availablePhotoCodecTypes.contains(.jpeg) else {
      throw FilmicCameraError.captureFailed("Photo output has no JPEG codec")
    }
    let settings = AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg])
    if #available(macOS 13.0, *) {
      settings.maxPhotoDimensions = photoOutput.maxPhotoDimensions
    }
    return settings
  }

  func setFlashConfiguration(_ config: FilmicFlashConfiguration) -> Bool {
    flashConfiguration = config
    let caps = FilmicFlashControl.probeCapabilities(device: device, photoOutput: photoOutput)
    guard caps.supportsTorch else {
      return caps.supportsFlash
    }
    withBestEffortLockedDevice { dev in
      FilmicFlashControl.applyTorchLocked(
        to: dev,
        config: config,
        afAssistPulseActive: false
      )
    }
    return true
  }

  func prepareShutterHalfPress() -> Bool {
    guard !isShutterCapturePendingNow else { return false }
    stateLock.lock()
    let lockAf = !manualFocusActive && !aeAfLocked
    let lockAe = !manualSensorActive && !isBoundedCustomExposureActive && !aeAfLocked
    if lockAf || lockAe {
      halfPressLocked = true
    }
    stateLock.unlock()
    guard lockAf || lockAe else { return true }
    withBestEffortLockedDevice { dev in
      if lockAf {
        Self.applyFocusMode(dev, primary: .autoFocus, fallback: .locked)
      }
      if lockAe {
        Self.applyExposureMode(dev, primary: .locked, fallback: .autoExpose)
      }
    }
    return true
  }

  /// Releases a shutter half-press AF/AE lock and cancels any pending tap-AF KVO scan when a
  /// shutter gesture is aborted without taking a photo (`AF-15`).
  func cancelShutterHalfPress() -> Bool {
    guard !isShutterCapturePendingNow else { return false }
    supersedePendingTapAfScan(converged: false)
    stateLock.lock()
    let wasHalfPressLocked = halfPressLocked
    halfPressLocked = false
    let keepLocked = aeAfLocked
    stateLock.unlock()
    guard wasHalfPressLocked else { return false }
    if !keepLocked {
      restorePostCaptureAeAfIfNeeded()
    }
    return true
  }

  /// Restores continuous autofocus and auto-exposure after a still photo capture
  /// unless the user explicitly locked AE/AF, pinned a tap focus point, or is in manual mode.
  func restorePostCaptureAeAfIfNeeded() {
    stateLock.lock()
    let wasHalfPressLocked = halfPressLocked
    halfPressLocked = false
    let keepLocked = aeAfLocked
    let restoreAf = !keepLocked && !manualFocusActive && pinnedTapFocusPoint == nil
    let restoreAe = !keepLocked && !manualSensorActive && !isBoundedCustomExposureActive
    stateLock.unlock()
    guard wasHalfPressLocked || restoreAf || restoreAe else { return }
    withBestEffortLockedDevice { dev in
      if restoreAf {
        Self.applyFocusMode(dev, primary: .continuousAutoFocus, fallback: .autoFocus)
      }
      if restoreAe {
        Self.applyExposureMode(dev, primary: .continuousAutoExposure, fallback: .autoExpose)
      }
    }
  }
}
