import AVFoundation
import Flutter

private struct DeviceTelemetrySample {
  let exposureTimeNs: Int?
  let iso: Int?
  let aeExposureTargetOffsetEv: Double?
  let isAdjustingExposure: Bool
  let focusDioptersOrNorm: Double?
  let afState: String
  let apertureFNumber: Double?
  let activePhysicalCameraId: String
  let cameraId: String
}

extension FilmicHardwareCameraPlugin {
  private static let previewChannelMapCapacity = 24

  func handlePollPreviewFrame(arguments: Any? = nil, result: @escaping FlutterResult) {
    do {
      let measuredGradeMs = PreviewFrameStore.extractMeasuredGradeMs(from: arguments)
      result(try pollPreviewFrameChannelMap(measuredGradeMs: measuredGradeMs))
    } catch {
      result(FilmicCameraError.wrap(error, as: FilmicCameraError.previewFailed).flutterError)
    }
  }

  private static func sampleDeviceTelemetry(
    device: AVCaptureDevice,
    minFocusDistanceDiopters: Double
  ) -> DeviceTelemetrySample {
    var exposureTimeNs: Int?
    let expSec = CMTimeGetSeconds(device.exposureDuration)
    if expSec.isFinite && expSec > 0.0 {
      exposureTimeNs = Int(expSec * FilmicIosCaptureConstants.nanosPerSecond)
    }
    var iso: Int?
    if device.iso.isFinite && device.iso > 0.0 {
      iso = Int(device.iso.rounded())
    }
    // Emit native offset for both continuous AE and single-shot tap-to-meter `.autoExpose`
    // (excluding explicit `.locked` AE/AF lock and `.custom` manual/bounded-AE modes).
    // Dart requires physical sensor ceiling/floor saturation before spilling software EV,
    // preventing bright-room recompose jumps while keeping dark-room tap-to-focus `+EV` active.
    let supportsExposureOffsetTelemetry =
      device.exposureMode == .continuousAutoExposure || device.exposureMode == .autoExpose
    let aeExposureTargetOffsetEv: Double? =
      supportsExposureOffsetTelemetry && device.exposureTargetOffset.isFinite
      ? Double(device.exposureTargetOffset)
      : nil
    let isAdjustingExposure = device.isAdjustingExposure
    var focusDioptersOrNorm: Double?
    if device.lensPosition.isFinite && device.lensPosition >= 0.0 {
      let maxD =
        minFocusDistanceDiopters > 0.0
        ? minFocusDistanceDiopters
        : FilmicIosCaptureConstants.defaultMaxDiopters
      focusDioptersOrNorm = (1.0 - Double(device.lensPosition)) * maxD
    }
    let afState: String
    switch (device.focusMode, device.isAdjustingFocus) {
    case (.autoFocus, true):
      afState = AfStateWire.activeScan.rawValue
    case (.autoFocus, false), (.locked, false):
      afState = AfStateWire.focusedLocked.rawValue
    case (.continuousAutoFocus, true):
      afState = AfStateWire.passiveScan.rawValue
    case (.continuousAutoFocus, false):
      afState = AfStateWire.passiveFocused.rawValue
    default:
      afState = AfStateWire.inactive.rawValue
    }
    let constituent = FilmicCameraDevices.resolveActiveConstituentTelemetry(for: device)
    return DeviceTelemetrySample(
      exposureTimeNs: exposureTimeNs,
      iso: iso,
      aeExposureTargetOffsetEv: aeExposureTargetOffsetEv,
      isAdjustingExposure: isAdjustingExposure,
      focusDioptersOrNorm: focusDioptersOrNorm,
      afState: afState,
      apertureFNumber: constituent.apertureFNumber,
      activePhysicalCameraId: constituent.activePhysicalCameraId,
      cameraId: device.uniqueID
    )
  }

  func updateTelemetrySnapshot(from activeSession: ActiveCameraSession?) {
    guard let session = activeSession else {
      telemetryLock.lock()
      cachedDevice = nil
      cachedMinFocusDistanceDiopters = 0.0
      cachedExposureTimeNs = nil
      cachedIso = nil
      cachedAeExposureTargetOffsetEv = nil
      cachedIsAdjustingExposure = false
      cachedExposureShortfallEv = 0.0
      sensorLimitShortfall.reset()
      cachedFocusDioptersOrNorm = nil
      cachedAfState = AfStateWire.inactive.rawValue
      cachedFacing = LensFacingWire.back.rawValue
      cachedApertureFNumber = nil
      cachedActivePhysicalCameraId = nil
      cachedCameraId = nil
      telemetryLock.unlock()
      return
    }
    let dev = session.device
    let minFocusDiopters = session.configured.minFocusDistanceDiopters
    let facingWire = session.facing.rawValue
    let sampled = Self.sampleDeviceTelemetry(
      device: dev,
      minFocusDistanceDiopters: minFocusDiopters
    )
    let isCustomExposure =
      dev.exposureMode == .custom || session.boundedMeteredTelemetrySnapshot().isBoundedActive
    telemetryLock.lock()
    let deviceChanged = cachedDevice?.uniqueID != dev.uniqueID
    if deviceChanged || isCustomExposure {
      sensorLimitShortfall.reset()
      cachedExposureShortfallEv = 0.0
    }
    cachedDevice = dev
    cachedMinFocusDistanceDiopters = minFocusDiopters
    cachedExposureTimeNs = sampled.exposureTimeNs
    cachedIso = sampled.iso
    cachedAeExposureTargetOffsetEv = sampled.aeExposureTargetOffsetEv
    cachedIsAdjustingExposure = sampled.isAdjustingExposure
    cachedFocusDioptersOrNorm = sampled.focusDioptersOrNorm
    cachedAfState = sampled.afState
    cachedFacing = facingWire
    cachedApertureFNumber = sampled.apertureFNumber
    cachedActivePhysicalCameraId = sampled.activePhysicalCameraId
    cachedCameraId = sampled.cameraId
    telemetryLock.unlock()
  }

  func refreshTelemetrySnapshotOnFrame(
    connection: AVCaptureConnection,
    currentSession: ActiveCameraSession?
  ) -> String {
    telemetryLock.lock()
    let dev =
      (connection.inputPorts.first?.input as? AVCaptureDeviceInput)?.device
      ?? cachedDevice
    let minFocusDiopters = cachedMinFocusDistanceDiopters
    let facing = cachedFacing
    telemetryLock.unlock()

    guard let activeDev = dev else {
      return facing
    }
    let sampled = Self.sampleDeviceTelemetry(
      device: activeDev,
      minFocusDistanceDiopters: minFocusDiopters
    )
    let boundedTelemetry = currentSession?.boundedMeteredTelemetrySnapshot()
    let meteredExpNs = boundedTelemetry?.isBoundedActive == true
      ? (boundedTelemetry?.meteredExposureTimeNs ?? sampled.exposureTimeNs)
      : sampled.exposureTimeNs
    let meteredIso = boundedTelemetry?.isBoundedActive == true
      ? (boundedTelemetry?.meteredIso ?? sampled.iso)
      : sampled.iso
    let targetOffsetEv = Double(activeDev.exposureTargetOffset)
    // Tap to meter runs a single-shot exposure that then stays locked.
    let isExposureHeld = activeDev.exposureMode == .locked || activeDev.exposureMode == .autoExpose
    let isCustomExposure =
      activeDev.exposureMode == .custom || boundedTelemetry?.isBoundedActive == true
    let biasEv = Double(activeDev.exposureTargetBias)
    telemetryLock.lock()
    if cachedDevice != nil {
      cachedExposureTimeNs = meteredExpNs
      cachedIso = meteredIso
      cachedAeExposureTargetOffsetEv = sampled.aeExposureTargetOffsetEv
      cachedIsAdjustingExposure = sampled.isAdjustingExposure
      if isCustomExposure {
        sensorLimitShortfall.reset()
        cachedExposureShortfallEv = 0.0
      } else {
        cachedExposureShortfallEv = sensorLimitShortfall.update(
          exposureTimeNs: sampled.exposureTimeNs,
          iso: sampled.iso,
          targetOffsetEv: targetOffsetEv,
          isExposureHeld: isExposureHeld,
          isAdjustingExposure: sampled.isAdjustingExposure,
          biasEv: biasEv
        )
      }
      cachedFocusDioptersOrNorm = sampled.focusDioptersOrNorm
      cachedAfState = sampled.afState
      cachedApertureFNumber = sampled.apertureFNumber
      cachedActivePhysicalCameraId = sampled.activePhysicalCameraId
      cachedCameraId = sampled.cameraId
    }
    let latestFacing = cachedFacing
    telemetryLock.unlock()
    return latestFacing
  }

  func pollPreviewFrameChannelMap(measuredGradeMs: Double? = nil) throws -> [String: Any]? {
    guard var map = try previewStore.latestChannelMap(measuredGradeMs: measuredGradeMs) else {
      return nil
    }
    map.reserveCapacity(Self.previewChannelMapCapacity)
    let afSceneChanged = active?.consumeAfSceneChanged() ?? false
    telemetryLock.lock()
    let exposureTimeNs = cachedExposureTimeNs
    let iso = cachedIso
    let aeExposureTargetOffsetEv = cachedAeExposureTargetOffsetEv
    let isAdjustingExposure = cachedIsAdjustingExposure
    let exposureShortfallEv = cachedExposureShortfallEv
    let focusDioptersOrNorm = cachedFocusDioptersOrNorm
    let afState = cachedAfState
    let apertureFNumber = cachedApertureFNumber
    let activePhysicalCameraId = cachedActivePhysicalCameraId
    let cameraId = cachedCameraId
    telemetryLock.unlock()

    if let exposureTimeNs = exposureTimeNs {
      map[FilmicCameraKey.exposureTimeNs] = exposureTimeNs
    }
    if let iso = iso {
      map[FilmicCameraKey.iso] = iso
    }
    if let aeExposureTargetOffsetEv = aeExposureTargetOffsetEv {
      map[FilmicCameraKey.aeExposureTargetOffsetEv] = aeExposureTargetOffsetEv
    }
    if isAdjustingExposure {
      map[FilmicCameraKey.isAdjustingExposure] = true
    }
    if exposureShortfallEv > 0.0 {
      map[FilmicCameraKey.exposureShortfallEv] = exposureShortfallEv
    }
    if let focusDioptersOrNorm = focusDioptersOrNorm {
      map[FilmicCameraKey.focusDioptersOrNorm] = focusDioptersOrNorm
    }
    if let apertureFNumber = apertureFNumber, apertureFNumber.isFinite && apertureFNumber > 0.0 {
      map[FilmicCameraKey.apertureFNumber] = apertureFNumber
    }
    if let activePhysicalCameraId = activePhysicalCameraId, !activePhysicalCameraId.isEmpty {
      map[FilmicCameraKey.activePhysicalCameraId] = activePhysicalCameraId
    }
    if let cameraId = cameraId, !cameraId.isEmpty {
      map[FilmicCameraKey.cameraId] = cameraId
    }
    let thermalSnapshot = thermalMonitor.currentSnapshot()
    map[FilmicCameraKey.afState] = afState
    map[FilmicCameraKey.afSceneChanged] = afSceneChanged
    map[FilmicCameraKey.thermalState] = thermalSnapshot.thermalState
    map[FilmicCameraKey.systemPressureLevel] = thermalSnapshot.systemPressureLevel
    map[FilmicCameraKey.systemPressureFactors] = thermalSnapshot.systemPressureFactors
    if let audioLevels = videoRecorder.latestLiveAudioAmplitude() {
      map[FilmicCameraKey.audioRmsLinear] = audioLevels.rms
      map[FilmicCameraKey.audioPeakLinear] = audioLevels.peak
    }
    return map
  }

  public func captureOutput(
    _ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    let currentSession = active
    currentSession?.enforceBoundedAutoExposureIfNeeded()
    let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer)
    if let buffer = imageBuffer, !FilmicLogDisplayCube.isAppleLog(buffer),
      #available(iOS 17.2, *),
      let desc = CMSampleBufferGetFormatDescription(sampleBuffer),
      (CMFormatDescriptionGetExtension(
        desc, extensionKey: kCMFormatDescriptionExtension_LogTransferFunction) as? String)
        == (kCMFormatDescriptionLogTransferFunction_AppleLog as String)
    {
      CVBufferSetAttachment(
        buffer, kCVImageBufferLogTransferFunctionKey, kCVImageBufferLogTransferFunction_AppleLog,
        .shouldPropagate)
    }
    let facing = refreshTelemetrySnapshotOnFrame(
      connection: connection, currentSession: currentSession)
    let isFront = facing == LensFacingWire.front.rawValue
    // Single-Mirror Invariant (`A2`): `AVCaptureConnection` mirroring is disabled AND preview
    // resampler emits upright unmirrored pixels (`mirrorHorizontal: false`) so Flutter's
    // `ViewfinderBmpFrame` (`Transform.flip(flipX: true)`) performs the single selfie mirror.
    previewStore.ingest(imageBuffer, mirrorHorizontal: false, isFrontCamera: isFront)
    videoRecorder.setFrontCamera(isFront)
    videoRecorder.appendSampleBuffer(sampleBuffer)
    recordingStillCapture.tap.offer(imageBuffer)
    let isAppleLog = imageBuffer.map(FilmicLogDisplayCube.isAppleLog) ?? false
    cameraSwitchFrameCondition.lock()
    cameraSwitchFrameGeneration &+= 1
    latestFrameIsAppleLog = isAppleLog
    cameraSwitchFrameCondition.broadcast()
    cameraSwitchFrameCondition.unlock()
    if FilmicMetalPreviewTexture.supportsGradedFilmSimOutput,
      let texture = metalPreviewTextureIfLoaded,
      texture.isRegistered,
      texture.present(
        imageBuffer,
        cropFactor: previewStore.currentSoftwareCropFactor,
        orientation: .right
      )
    {
      texture.notifyFrameAvailable()
    }
  }

  public func metadataOutput(
    _ output: AVCaptureMetadataOutput,
    didOutput metadataObjects: [AVMetadataObject],
    from connection: AVCaptureConnection
  ) {
    telemetryLock.lock()
    let isFront = cachedFacing == LensFacingWire.front.rawValue
    telemetryLock.unlock()
    let faces: [DetectedFaceWire] = metadataObjects.compactMap { obj in
      guard let face = obj as? AVMetadataFaceObject else { return nil }
      let bounds = face.bounds
      // Sensor-native landscape bounds rotated 90° clockwise into upright portrait, then
      // mirrored horizontally when `isFront` to match Flutter's canonical screen-space `[0..1]`:
      let portraitMidX = 1.0 - Double(bounds.midY)
      let portraitMidY = Double(bounds.midX)
      let finalX = isFront ? (1.0 - portraitMidX) : portraitMidX
      let w = min(max(Double(bounds.height), Self.minFaceDimensionNorm), 1.0)
      let h = min(max(Double(bounds.width), Self.minFaceDimensionNorm), 1.0)
      return DetectedFaceWire(
        centerXNorm: min(max(finalX, 0.0), 1.0),
        centerYNorm: min(max(portraitMidY, 0.0), 1.0),
        widthNorm: w,
        heightNorm: h,
        confidence: Self.defaultFaceConfidence
      )
    }
    previewStore.updateMetadataFaces(faces)
  }
}

/// Detects auto exposure that has run out of shutter and ISO.
///
/// While auto exposure runs and the scene is darker than the sensor can expose for, the device
/// keeps reporting a negative `exposureTargetOffset` while its shutter and ISO stand still.
/// While exposure is held (tap to meter), that offset no longer says anything, so the shortfall
/// is what a change of exposure compensation since the hold asked for minus what the sensor
/// actually delivered, on top of the shortfall at the moment of the hold.
///
/// Either way a shortfall is only reported after the exposure has stood still for
/// `settledFrameCount` frames, so the ordinary lag of the sensor catching up with a change is
/// never mistaken for its limit.
struct FilmicSensorLimitShortfallTracker {
  private struct HeldExposureBaseline {
    let shortfallEv: Double
    let biasEv: Double
    let exposure: Double
  }

  static let settledFrameCount = 12
  static let offsetDeadbandEv = 0.25
  static let maxShortfallEv = 8.0
  static let exposureChangeTolerance = 0.02

  private var lastExposureTimeNs = 0
  private var lastIso = 0
  /// Consecutive frames on which the exposure stood still while short of its target.
  private var shortFrames = 0
  /// Shortfall, compensation and exposure (shutter x ISO) when the hold settled.
  private var heldBaseline: HeldExposureBaseline?
  private var lastRunningShortfallEv = 0.0
  private var lastRunningBiasEv = 0.0
  private var nextTapMeteringEpoch: UInt64 = 0
  private var activeTapMeteringEpoch: UInt64 = 0
  private var awaitingTapSettle = false

  mutating func reset() {
    lastExposureTimeNs = 0
    lastIso = 0
    shortFrames = 0
    heldBaseline = nil
    lastRunningShortfallEv = 0.0
    lastRunningBiasEv = 0.0
    activeTapMeteringEpoch = 0
    awaitingTapSettle = false
  }

  /// Marks an asynchronous single-shot tap-to-meter pass in flight so concurrent `previewQueue`
  /// frames cannot latch a stale pre-tap baseline before `TapFocusKvoWaitHandle` finishes.
  mutating func beginTapMetering() -> UInt64 {
    nextTapMeteringEpoch &+= 1
    if nextTapMeteringEpoch == 0 {
      nextTapMeteringEpoch = 1
    }
    activeTapMeteringEpoch = nextTapMeteringEpoch
    awaitingTapSettle = true
    heldBaseline = nil
    shortFrames = 0
    lastRunningShortfallEv = 0.0
    return activeTapMeteringEpoch
  }

  mutating func finishTapMetering(epoch: UInt64) {
    if activeTapMeteringEpoch == epoch {
      activeTapMeteringEpoch = 0
    }
  }

  mutating func cancelTapMetering(epoch: UInt64) {
    if activeTapMeteringEpoch == epoch {
      activeTapMeteringEpoch = 0
      awaitingTapSettle = false
    }
  }

  /// Synchronous single-shot tap-hold reset (used when KVO completion is not gated separately).
  mutating func notifyNewExposureHold() {
    activeTapMeteringEpoch = 0
    awaitingTapSettle = true
    heldBaseline = nil
    shortFrames = 0
    lastRunningShortfallEv = 0.0
  }

  /// Feeds one frame's sensor state; returns the shortfall in stops (`0` when none).
  mutating func update(
    exposureTimeNs: Int?,
    iso: Int?,
    targetOffsetEv: Double,
    isExposureHeld: Bool = false,
    isAdjustingExposure: Bool = false,
    biasEv: Double = 0.0
  ) -> Double {
    guard let exposureTimeNs = exposureTimeNs, let iso = iso, exposureTimeNs > 0, iso > 0,
      targetOffsetEv.isFinite, biasEv.isFinite
    else {
      reset()
      return 0.0
    }
    let previousExposure = Double(lastExposureTimeNs) * Double(lastIso)
    let unchanged =
      Self.isWithinTolerance(exposureTimeNs, lastExposureTimeNs)
      && Self.isWithinTolerance(iso, lastIso)
    lastExposureTimeNs = exposureTimeNs
    lastIso = iso
    let exposure = Double(exposureTimeNs) * Double(iso)

    let rawShortfallEv: Double
    if isExposureHeld {
      if activeTapMeteringEpoch != 0 || (heldBaseline == nil && isAdjustingExposure) {
        shortFrames = 0
        lastRunningBiasEv = biasEv
        return 0.0
      }
      let settledOffsetShortfallEv =
        targetOffsetEv < -Self.offsetDeadbandEv
        ? min(-targetOffsetEv, Self.maxShortfallEv)
        : 0.0
      let baseline: HeldExposureBaseline
      if let existing = heldBaseline {
        baseline = existing
      } else if awaitingTapSettle {
        awaitingTapSettle = false
        baseline = HeldExposureBaseline(
          shortfallEv: settledOffsetShortfallEv,
          biasEv: biasEv,
          exposure: exposure
        )
      } else {
        baseline = HeldExposureBaseline(
          shortfallEv: max(lastRunningShortfallEv, settledOffsetShortfallEv),
          biasEv: lastRunningBiasEv,
          exposure: unchanged && previousExposure > 0.0 ? previousExposure : exposure
        )
      }
      heldBaseline = baseline
      rawShortfallEv =
        baseline.shortfallEv + (biasEv - baseline.biasEv) - log2(exposure / baseline.exposure)
    } else {
      heldBaseline = nil
      if activeTapMeteringEpoch == 0 {
        awaitingTapSettle = false
      }
      rawShortfallEv = -targetOffsetEv
    }

    let isShort = unchanged && rawShortfallEv > Self.offsetDeadbandEv
    shortFrames = isShort ? min(shortFrames + 1, Self.settledFrameCount) : 0
    let shortfallEv =
      shortFrames >= Self.settledFrameCount ? min(rawShortfallEv, Self.maxShortfallEv) : 0.0
    if !isExposureHeld {
      lastRunningShortfallEv = shortfallEv
      lastRunningBiasEv = biasEv
    }
    return shortfallEv
  }

  private static func isWithinTolerance(_ value: Int, _ reference: Int) -> Bool {
    guard reference > 0 else { return false }
    return abs(Double(value - reference)) <= Double(reference) * exposureChangeTolerance
  }
}
