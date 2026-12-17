import AVFoundation
import Cocoa
import FlutterMacOS

extension FilmicCameraKey {
  static let exposureTimeNs = FilmicCameraArg.exposureTimeNs
  static let iso = FilmicCameraArg.iso
  static let focusDioptersOrNorm = FilmicCameraArg.focusDioptersOrNorm
}

@available(macOS 10.15, *)
extension MacCameraSession {
  var activeCaptureDevice: AVCaptureDevice { device }
}

/// macOS hardware camera plugin (AVFoundation).
///
/// macOS has no RAW photo capture, so every still is a hardware JPEG at the
/// largest supported size, written to the sandbox `Library/Caches/captures`
/// and returned as a file path with the JPEG tier and its reason. There is no
/// gravity channel: Dart reports the fixed upright vector for desktops.
@available(macOS 10.15, *)
public class FilmicHardwareCameraPlugin: NSObject, FlutterPlugin,
  AVCaptureVideoDataOutputSampleBufferDelegate
{
  private static let sessionQueueLabel = "co.dmnk.filmic.macos.camera_session"
  private static let previewQueueLabel = "co.dmnk.filmic.macos.camera_preview"
  private static let photoLibraryIoQueueLabel = "co.dmnk.filmic.macos.photo_library_io"
  private static let videoDevelopQueueLabel = "co.dmnk.filmic.macos.video_develop"
  private static let previewRenderModeFlutterTexture = "flutterTexture"
  private static let previewRenderModeEngineFrameStream = "engineFrameStream"
  private static let millisPerSecond = 1000.0
  private static let nanosPerSecond = 1_000_000_000.0
  private static let singleFrame = 1

  let sessionQueue = DispatchQueue(label: sessionQueueLabel)
  private let previewQueue = DispatchQueue(label: previewQueueLabel)
  let photoLibraryIoQueue = DispatchQueue(label: photoLibraryIoQueueLabel, qos: .userInitiated)
  private let videoDevelopQueue = DispatchQueue(label: videoDevelopQueueLabel, qos: .userInitiated)
  private let previewStore = PreviewFrameStore()
  /// Lazily allocated only when `FilmicMetalPreviewTexture.supportsGradedFilmSimOutput` is enabled,
  /// avoiding unused `MTLDevice`, `MTLCommandQueue`, and 2x `CIContext` startup allocations.
  private var metalPreviewTextureStorage: FilmicMetalPreviewTexture?
  private var metalPreviewTextureIfLoaded: FilmicMetalPreviewTexture? {
    telemetryLock.lock()
    defer { telemetryLock.unlock() }
    return metalPreviewTextureStorage
  }

  private func requireMetalPreviewTexture() -> FilmicMetalPreviewTexture {
    telemetryLock.lock()
    if let existing = metalPreviewTextureStorage {
      telemetryLock.unlock()
      return existing
    }
    telemetryLock.unlock()
    let created = FilmicMetalPreviewTexture()
    telemetryLock.lock()
    if let existing = metalPreviewTextureStorage {
      telemetryLock.unlock()
      return existing
    }
    metalPreviewTextureStorage = created
    telemetryLock.unlock()
    return created
  }
  private let telemetryLock = NSLock()
  private var cachedExposureTimeNs: Int?
  private var cachedIso: Int?
  private var cachedFocusDioptersOrNorm: Double?
  private var cachedAfState: String = AfStateWire.inactive.rawValue
  private var cachedApertureFNumber: Double?
  private var cachedActivePhysicalCameraId: String?
  private var cachedCameraId: String?
  let videoRecorder = FilmicMacVideoRecorder()
  private let videoDeveloper = FilmicVideoDeveloper()
  private let locationCoordinator = FilmicLocationCoordinator()
  private weak var textureRegistry: Optional<FlutterTextureRegistry> = nil
  private var activeStorage: MacCameraSession?
  var active: MacCameraSession? {
    get {
      telemetryLock.lock()
      defer { telemetryLock.unlock() }
      return activeStorage
    }
    set {
      telemetryLock.lock()
      activeStorage = newValue
      telemetryLock.unlock()
    }
  }
  private var selectedCameraIdOverride: String?
  private var pendingAeMinExposureTimeNs: Int64 = 0
  private var pendingAeMaxExposureTimeNs: Int64 = 0
  private var pendingAeMinIso: Int = 0
  private var pendingAeMaxIso: Int = 0
  private var pendingFlashConfiguration = FilmicFlashConfiguration()
  private var inFlight: [Int64: StillCaptureProcessor] = [:]
  private var pendingFocusGates: [Int64: PreCaptureFocusWaitHandle] = [:]

  public static func register(with registrar: FlutterPluginRegistrar) {
    FilmicCaptureCache.sweepOrphanTempFilesAsync()
    let instance = FilmicHardwareCameraPlugin()
    instance.textureRegistry = registrar.textures
    let methods = FlutterMethodChannel(
      name: FilmicCameraChannel.methods, binaryMessenger: registrar.messenger)
    registrar.addMethodCallDelegate(instance, channel: methods)
    let control = FlutterMethodChannel(
      name: FilmicCameraChannel.control, binaryMessenger: registrar.messenger)
    registrar.addMethodCallDelegate(instance, channel: control)
  }

  deinit {
    metalPreviewTextureIfLoaded?.unregister()
  }

  private func ensurePreviewTextureRegistered() -> Int64? {
    guard FilmicMetalPreviewTexture.supportsGradedFilmSimOutput else {
      NSLog(
        "FilmicMacCamera: %@",
        FilmicMetalPreviewTexture.ungradedPreviewDeclineReason
      )
      return nil
    }
    return requireMetalPreviewTexture().register(with: textureRegistry)
  }

  public func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    guard let method = FilmicCameraMethod(rawValue: call.method) else {
      result(FlutterMethodNotImplemented)
      return
    }
    let arguments = call.arguments
    switch method {
    case .probeCapabilities:
      runOnSession(result, fallback: FilmicCameraError.openFailed) {
        try self.probe(FilmicChannelArgs(arguments, method: method))
      }
    case .startLiveStream:
      runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
        try self.start(FilmicChannelArgs(arguments, method: method))
      }
    case .pollPreviewFrame:
      handlePollPreviewFrame(arguments: arguments, result: result)
    case .captureStillPhoto:
      sessionQueue.async {
        self.active?.notifyShutterCaptureStarting()
        self.captureStill(arguments: arguments, method: method, measureLatency: false, result: result)
      }
    case .prepareShutterHalfPress:
      handlePrepareShutterHalfPress(result: result)
    case .cancelShutterHalfPress:
      handleCancelShutterHalfPress(result: result)
    case .releaseShutterFromZslRing:
      sessionQueue.async {
        self.active?.notifyShutterCaptureStarting()
        self.captureStill(arguments: arguments, method: method, measureLatency: true, result: result)
      }
    case .saveToSystemLibrary:
      handleSaveToSystemLibrary(arguments: arguments, method: method, result: result)
    case .deleteFromSystemLibrary:
      handleDeleteFromSystemLibrary(arguments: arguments, method: method, result: result)
    case .startVideoRecording:
      handleStartVideoRecording(arguments: arguments, method: method, result: result)
    case .stopVideoRecording:
      handleStopVideoRecording(result: result)
    case .configureVideoMode:
      reply(result, false)
    case .benchmarkVideoModes:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        MacCameraSession.benchmarkVideoModes(activeDevice: self.active?.device)
      }
    case .developVideoClip, .videoDevelopProgress, .cancelVideoDevelop:
      if !videoDeveloper.handle(method: method, arguments: arguments, result: result) {
        result(FlutterMethodNotImplemented)
      }
    case .developLogVideoClip:
      runOnQueue(videoDevelopQueue, result, fallback: FilmicCameraError.captureFailed) {
        try self.developLogClipFromArgs(arguments, method: method)
      }
    case .extractVideoScrubFrames:
      runOnQueue(videoDevelopQueue, result, fallback: FilmicCameraError.captureFailed) {
        try self.extractVideoScrubFramesFromArgs(arguments, method: method)
      }
    case .extractVideoFrameAtMs:
      runOnQueue(videoDevelopQueue, result, fallback: FilmicCameraError.captureFailed) {
        try self.extractVideoFrameAtMsFromArgs(arguments, method: method)
      }
    case .inspectVideoClip:
      runOnQueue(videoDevelopQueue, result, fallback: FilmicCameraError.captureFailed) {
        try self.inspectVideoClipFromArgs(arguments, method: method)
      }
    case .selectPhysicalCamera:
      runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
        let args = try FilmicChannelArgs(arguments, method: method)
        return try self.selectPhysicalCamera(args.requireString(FilmicCameraArg.cameraId))
      }
    case .setFocusMeteringPoint:
      handleSetFocusMeteringPoint(arguments: arguments, method: method, result: result)
    case .setManualFocus:
      handleSetManualFocus(arguments: arguments, method: method, result: result)
    case .setExposureBias:
      handleSetExposureBias(arguments: arguments, method: method, result: result)
    case .setAeAfLock:
      handleSetAeAfLock(arguments: arguments, method: method, result: result)
    case .setWhiteBalanceLock:
      handleSetWhiteBalanceLock(arguments: arguments, method: method, result: result)
    case .setManualExposure:
      handleSetManualExposure(arguments: arguments, method: method, result: result)
    case .setAutoExposureLimits:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        try self.handleSetAutoExposureLimits(FilmicChannelArgs(arguments, method: method))
      }
    case .stopLiveStream:
      handleStopLiveStream(result: result)
    case .queryGpsLocation:
      reply(result, locationCoordinator.queryLocation())
    case .startLocationUpdates:
      locationCoordinator.startUpdates()
      reply(result, true)
    case .stopLocationUpdates:
      locationCoordinator.stopUpdates()
      reply(result, true)
    case .requestLocationPermission:
      locationCoordinator.requestLocationPermission { [weak self] granted in
        guard let self = self else {
          DispatchQueue.main.async { result(granted) }
          return
        }
        self.reply(result, granted)
      }
    case .setZoomFactor:
      handleSetZoomFactor(arguments: arguments, method: method, result: result)
    case .setHardwareShutterEnabled, .syncCameraControls, .onHardwareShutterEvent,
      .onThermalPressureChanged:
      reply(result, true)
    case .setFlashConfiguration:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let config = try FilmicFlashConfiguration(args: FilmicChannelArgs(arguments, method: method))
        self.pendingFlashConfiguration = config
        return self.active?.setFlashConfiguration(config) ?? false
      }
    }
  }

  private func handlePollPreviewFrame(arguments: Any? = nil, result: @escaping FlutterResult) {
    do {
      let measuredGradeMs = PreviewFrameStore.extractMeasuredGradeMs(from: arguments)
      result(try pollPreviewFrameChannelMap(measuredGradeMs: measuredGradeMs))
    } catch {
      result(FilmicCameraError.wrap(error, as: FilmicCameraError.previewFailed).flutterError)
    }
  }

  private func handlePrepareShutterHalfPress(result: @escaping FlutterResult) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let camera = try self.requireActiveSession()
      let prepared = camera.prepareShutterHalfPress()
      self.updateTelemetrySnapshot(from: camera)
      return prepared
    }
  }

  private func handleCancelShutterHalfPress(result: @escaping FlutterResult) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      guard let camera = self.active else { return false }
      let cancelled = camera.cancelShutterHalfPress()
      self.updateTelemetrySnapshot(from: camera)
      return cancelled
    }
  }

  private static func sampleDeviceAfState(device: AVCaptureDevice) -> String {
    if device.isFocusModeSupported(.autoFocus) || device.isFocusModeSupported(.continuousAutoFocus)
      || device.isFocusModeSupported(.locked)
    {
      switch (device.focusMode, device.isAdjustingFocus) {
      case (.autoFocus, true):
        return AfStateWire.activeScan.rawValue
      case (.autoFocus, false), (.locked, false):
        return AfStateWire.focusedLocked.rawValue
      case (.continuousAutoFocus, true):
        return AfStateWire.passiveScan.rawValue
      case (.continuousAutoFocus, false):
        return AfStateWire.passiveFocused.rawValue
      default:
        return AfStateWire.inactive.rawValue
      }
    }
    return AfStateWire.inactive.rawValue
  }

  func updateTelemetrySnapshot(from session: MacCameraSession?) {
    guard let activeSession = session else {
      telemetryLock.lock()
      cachedExposureTimeNs = nil
      cachedIso = nil
      cachedFocusDioptersOrNorm = nil
      cachedAfState = AfStateWire.inactive.rawValue
      cachedApertureFNumber = nil
      cachedActivePhysicalCameraId = nil
      cachedCameraId = nil
      telemetryLock.unlock()
      return
    }
    let snap = activeSession.telemetryStateSnapshot()
    let dev = activeSession.activeCaptureDevice
    let minFrameSec = CMTimeGetSeconds(dev.activeVideoMinFrameDuration)
    let rawExposureNs: Int64
    let rawIso: Int
    if snap.manualSensorActive {
      rawExposureNs = snap.exposureTimeNs
      rawIso = max(FilmicMacCaptureConstants.minIso, snap.iso)
    } else if snap.isBoundedCustomExposureActive {
      rawExposureNs = snap.latestMeteredExposureTimeNs
      rawIso = max(FilmicMacCaptureConstants.minIso, snap.latestMeteredIso)
    } else if minFrameSec.isFinite && minFrameSec > 0.0 {
      let frameNs = Int64(minFrameSec * Self.nanosPerSecond)
      rawExposureNs = min(
        max(frameNs, FilmicMacCaptureConstants.minExposureTimeNs),
        FilmicMacCaptureConstants.maxExposureTimeNs
      )
      rawIso = max(FilmicMacCaptureConstants.minIso, snap.iso)
    } else {
      rawExposureNs = FilmicMacCaptureConstants.defaultExposureTimeNs
      rawIso = max(FilmicMacCaptureConstants.minIso, snap.iso)
    }
    let resolvedExposureNs = Int(rawExposureNs)
    let resolvedIso = rawIso
    let safeDistanceM = max(
      snap.focusDistanceM,
      FilmicMacCaptureConstants.minFocusDistanceM
    )
    let resolvedFocusDiopters = min(
      max(1.0 / safeDistanceM, 0.0),
      FilmicMacCaptureConstants.defaultMaxDiopters
    )
    let resolvedAfState = Self.sampleDeviceAfState(device: dev)
    let captureSnap = activeSession.captureTelemetrySnapshot()
    telemetryLock.lock()
    cachedExposureTimeNs = resolvedExposureNs
    cachedIso = resolvedIso
    cachedFocusDioptersOrNorm = resolvedFocusDiopters
    cachedAfState = resolvedAfState
    cachedApertureFNumber = captureSnap.apertureFNumber
    cachedActivePhysicalCameraId = captureSnap.activePhysicalCameraId
    cachedCameraId = captureSnap.cameraId
    telemetryLock.unlock()
  }

  private static let previewChannelMapCapacity = 16

  private func pollPreviewFrameChannelMap(measuredGradeMs: Double? = nil) throws -> [String: Any]? {
    guard var map = try previewStore.latestChannelMap(measuredGradeMs: measuredGradeMs) else {
      return nil
    }
    map.reserveCapacity(Self.previewChannelMapCapacity)
    let afSceneChanged = active?.consumeAfSceneChanged() ?? false
    telemetryLock.lock()
    let exposureTimeNs =
      cachedExposureTimeNs ?? Int(FilmicMacCaptureConstants.defaultExposureTimeNs)
    let iso = cachedIso ?? FilmicMacCaptureConstants.defaultIso
    let focusDioptersOrNorm =
      cachedFocusDioptersOrNorm
      ?? (1.0 / FilmicMacCaptureConstants.defaultFocusDistanceM)
    let afState = cachedAfState
    let apertureFNumber = cachedApertureFNumber
    let activePhysicalCameraId = cachedActivePhysicalCameraId
    let cameraId = cachedCameraId
    telemetryLock.unlock()

    map[FilmicCameraKey.exposureTimeNs] = exposureTimeNs
    map[FilmicCameraKey.iso] = iso
    map[FilmicCameraKey.focusDioptersOrNorm] = focusDioptersOrNorm
    map[FilmicCameraKey.afState] = afState
    map[FilmicCameraKey.afSceneChanged] = afSceneChanged
    if let apertureFNumber = apertureFNumber, apertureFNumber.isFinite && apertureFNumber > 0.0 {
      map[FilmicCameraKey.apertureFNumber] = apertureFNumber
    }
    if let activePhysicalCameraId = activePhysicalCameraId, !activePhysicalCameraId.isEmpty {
      map[FilmicCameraKey.activePhysicalCameraId] = activePhysicalCameraId
    }
    if let cameraId = cameraId, !cameraId.isEmpty {
      map[FilmicCameraKey.cameraId] = cameraId
    }
    return map
  }

  private func handleSetFocusMeteringPoint(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    sessionQueue.async { [weak self] in
      guard let self = self else {
        DispatchQueue.main.async { result(false) }
        return
      }
      do {
        let args = try FilmicChannelArgs(arguments, method: method)
        let camera = try self.requireActiveSession()
        let normX = try args.requireDouble(FilmicCameraArg.normX)
        let normY = try args.requireDouble(FilmicCameraArg.normY)
        let continuousTracking =
          (try args.optionalBool(FilmicCameraArg.continuousTracking)) ?? false
        camera.setFocusMeteringPoint(
          normX: normX,
          normY: normY,
          continuousTracking: continuousTracking,
          on: self.sessionQueue
        ) { [weak self] outcome in
          guard let self = self else {
            DispatchQueue.main.async { result(false) }
            return
          }
          self.updateTelemetrySnapshot(from: camera)
          switch outcome {
          case .success(let state):
            self.reply(result, state)
          case .failure(let error):
            self.reply(result, error.flutterError)
          }
        }
      } catch {
        self.reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed).flutterError)
      }
    }
  }

  private func handleSetManualFocus(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let camera = try self.requireActiveSession()
      let state = try camera.setManualFocus(
        focusDioptersOrNorm: args.requireDouble(FilmicCameraArg.focusDioptersOrNorm)
      )
      self.updateTelemetrySnapshot(from: camera)
      return state
    }
  }

  private func handleStopLiveStream(result: @escaping FlutterResult) {
    runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
      self.videoRecorder.stopSilently()
      self.stop()
      return true
    }
  }

  private func handleSetExposureBias(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let camera = try self.requireActiveSession()
      let state = try camera.setExposureBias(
        evStops: args.requireDouble(FilmicCameraArg.evStops))
      self.updateTelemetrySnapshot(from: camera)
      return state
    }
  }

  private func handleSetAeAfLock(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let camera = try self.requireActiveSession()
      let state = try camera.setAeAfLock(
        locked: args.requireBool(FilmicCameraArg.locked))
      self.updateTelemetrySnapshot(from: camera)
      return state
    }
  }

  private func handleSetWhiteBalanceLock(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let camera = try self.requireActiveSession()
      let state = try camera.setWhiteBalanceLock(
        locked: args.requireBool(FilmicCameraArg.locked))
      self.updateTelemetrySnapshot(from: camera)
      return state
    }
  }

  private func handleSetManualExposure(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let camera = try self.requireActiveSession()
      let state = try camera.setManualExposure(
        exposureTimeNs: args.requireInt64(FilmicCameraArg.exposureTimeNs),
        iso: args.requireInt(FilmicCameraArg.iso)
      )
      self.updateTelemetrySnapshot(from: camera)
      return state
    }
  }

  private func handleSetAutoExposureLimits(_ args: FilmicChannelArgs) throws -> Any {
    let resolved = try FilmicAutoExposureLimitArgs(from: args)
    telemetryLock.lock()
    pendingAeMinExposureTimeNs = resolved.minExposureTimeNs
    pendingAeMaxExposureTimeNs = resolved.maxExposureTimeNs
    pendingAeMinIso = resolved.minIso
    pendingAeMaxIso = resolved.maxIso
    let currentCamera = activeStorage
    telemetryLock.unlock()
    if let camera = currentCamera {
      let state = try camera.setAutoExposureLimits(
        minIso: resolved.minIso,
        maxIso: resolved.maxIso,
        minExposureTimeNs: resolved.minExposureTimeNs,
        maxExposureTimeNs: resolved.maxExposureTimeNs
      )
      updateTelemetrySnapshot(from: camera)
      return state
    }
    return true
  }

  private func handleSetZoomFactor(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    do {
      let args = try FilmicChannelArgs(arguments, method: method)
      let zoomFactor = try args.requireDouble(FilmicCameraArg.zoomFactor)
      previewStore.setCropFactor(zoomFactor)
      videoRecorder.setCropFactor(zoomFactor)
      reply(result, true)
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
    }
  }

  public func captureOutput(
    _ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    let currentSession = active
    let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer)
    let now = CFAbsoluteTimeGetCurrent()
    if let currentSession = currentSession {
      if currentSession.shouldSamplePreviewLuma(now: now),
        let meanY = MacCameraSession.samplePixelBufferLumaY(imageBuffer),
        currentSession.onPreviewLumaSampled(meanY: meanY, now: now)
      {
        updateTelemetrySnapshot(from: currentSession)
      } else {
        let captureSnap = currentSession.captureTelemetrySnapshot()
        let afState = Self.sampleDeviceAfState(device: currentSession.activeCaptureDevice)
        telemetryLock.lock()
        cachedAfState = afState
        cachedApertureFNumber = captureSnap.apertureFNumber
        cachedActivePhysicalCameraId = captureSnap.activePhysicalCameraId
        cachedCameraId = captureSnap.cameraId
        telemetryLock.unlock()
      }
    }
    let isFront = currentSession?.facing == .front
    // Single-Mirror Invariant (`A2`): `AVCaptureConnection` mirroring is disabled AND preview
    // resampler emits upright unmirrored pixels (`mirrorHorizontal: false`) so Flutter's
    // `ViewfinderBmpFrame` (`Transform.flip(flipX: true)`) performs the single selfie mirror.
    previewStore.ingest(imageBuffer, mirrorHorizontal: false, isFrontCamera: isFront)
    videoRecorder.appendVideoSampleBuffer(sampleBuffer)
    // Present zero-copy Metal IOSurface frame only when graded Metal texture preview is enabled
    // and a Flutter preview texture is registered.
    if FilmicMetalPreviewTexture.supportsGradedFilmSimOutput,
      let texture = metalPreviewTextureIfLoaded,
      texture.isRegistered,
      texture.present(
        imageBuffer,
        cropFactor: previewStore.currentSoftwareCropFactor,
        orientation: .up
      )
    {
      texture.notifyFrameAvailable()
    }
  }

  private func requireActiveSession() throws -> MacCameraSession {
    guard let camera = active else { throw FilmicCameraError.notActive }
    return camera
  }

  private func probe(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    if let active = active, active.facing == facing {
      return active.capabilities
    }
    let camera: MacCameraSession
    do {
      camera = try MacCameraSession(
        facing: facing,
        preferredCameraId: selectedCameraIdOverride
      )
    } catch FilmicCameraError.noCamera(let reason) {
      return [
        FilmicCameraKey.hasCameraHardware: false,
        FilmicCameraKey.fallbackReason: reason,
      ]
    }
    camera.commit()
    return camera.capabilities
  }

  private func selectPhysicalCamera(_ cameraId: String) throws -> [String: Any] {
    selectedCameraIdOverride = cameraId
    if let currentActive = active {
      let updated = try currentActive.selectPhysicalCamera(cameraId: cameraId)
      updateTelemetrySnapshot(from: currentActive)
      return updated
    }
    let (device, facing) = try FilmicMacCameraDevices.findById(cameraId)
    let camera = try MacCameraSession(facing: facing, preferredCameraId: device.uniqueID)
    camera.commit()
    return try camera.selectPhysicalCamera(cameraId: device.uniqueID)
  }

  private func start(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    let reqWidth = try args.requireInt(FilmicCameraArg.width)
    let reqHeight = try args.requireInt(FilmicCameraArg.height)
    let requestedMode = try args.optionalString(FilmicCameraKey.previewRenderMode)
      ?? Self.previewRenderModeEngineFrameStream
    let requestedFlutterTexture = (requestedMode == Self.previewRenderModeFlutterTexture)
    if let current = active,
      current.facing == facing,
      current.session.isRunning,
      selectedCameraIdOverride == nil || current.device.uniqueID == selectedCameraIdOverride
    {
      try previewStore.updateTargetDimensions(maxWidth: reqWidth, maxHeight: reqHeight)
      var map: [String: Any] = [
        FilmicCameraKey.started: true,
        FilmicCameraKey.previewRenderMode: Self.previewRenderModeEngineFrameStream,
      ]
      if requestedFlutterTexture,
        FilmicMetalPreviewTexture.supportsGradedFilmSimOutput,
        let tid = ensurePreviewTextureRegistered()
      {
        map[FilmicCameraKey.previewRenderMode] = Self.previewRenderModeFlutterTexture
        map[FilmicCameraKey.previewTextureId] = tid
        map[FilmicCameraKey.textureId] = tid
      }
      return map
    }
    try previewStore.configure(maxWidth: reqWidth, maxHeight: reqHeight)
    stop()
    let camera = try MacCameraSession(
      facing: facing,
      preferredCameraId: selectedCameraIdOverride,
      controlQueue: sessionQueue
    )
    try camera.addPreview(delegate: self, queue: previewQueue)
    videoRecorder.attach(to: camera.session)
    camera.commit()
    try camera.startRunning()
    telemetryLock.lock()
    let aeMinExpNs = pendingAeMinExposureTimeNs
    let aeMaxExpNs = pendingAeMaxExposureTimeNs
    let aeMinIsoVal = pendingAeMinIso
    let aeMaxIsoVal = pendingAeMaxIso
    telemetryLock.unlock()
    if aeMinExpNs > 0 || aeMaxExpNs > 0 || aeMinIsoVal > 0 || aeMaxIsoVal > 0 {
      let limitOutcome = try camera.setAutoExposureLimits(
        minIso: aeMinIsoVal,
        maxIso: aeMaxIsoVal,
        minExposureTimeNs: aeMinExpNs,
        maxExposureTimeNs: aeMaxExpNs
      )
      if (limitOutcome[FilmicCameraKey.applied] as? Bool) == false {
        NSLog("FilmicMacCamera: initial AE limits deferred during start")
      }
    }
    if pendingFlashConfiguration.flashMode != .off
      || pendingFlashConfiguration.afAssistLight.isEnabled
    {
      if !camera.setFlashConfiguration(pendingFlashConfiguration) {
        NSLog("FilmicMacCamera: initial flash configuration unsupported on device")
      }
    }
    active = camera
    updateTelemetrySnapshot(from: camera)
    var map: [String: Any] = [
      FilmicCameraKey.started: true,
      FilmicCameraKey.previewRenderMode: Self.previewRenderModeEngineFrameStream,
    ]
    if requestedFlutterTexture {
      if !FilmicMetalPreviewTexture.supportsGradedFilmSimOutput {
        NSLog(
          "FilmicMacCamera: startLiveStream requested flutterTexture — %@",
          FilmicMetalPreviewTexture.ungradedPreviewDeclineReason
        )
      } else if let tid = ensurePreviewTextureRegistered() {
        map[FilmicCameraKey.previewRenderMode] = Self.previewRenderModeFlutterTexture
        map[FilmicCameraKey.previewTextureId] = tid
        map[FilmicCameraKey.textureId] = tid
      } else {
        NSLog("FilmicMacCamera: FlutterTextureRegistry unavailable; falling back to engineFrameStream")
      }
    }
    return map
  }

  private func stop() {
    videoRecorder.stopSilently()
    active?.stop()
    active = nil
    pendingFocusGates.removeAll()
    updateTelemetrySnapshot(from: nil)
    previewStore.reset()
    metalPreviewTextureIfLoaded?.unregister()
  }

  private func captureStill(
    arguments: Any?,
    method: FilmicCameraMethod,
    measureLatency: Bool,
    result: @escaping FlutterResult
  ) {
    let releaseStart = CFAbsoluteTimeGetCurrent()
    let request: StillRequest
    let settings: AVCapturePhotoSettings
    let cache: FilmicCaptureCache
    guard let camera = active else {
      reply(result, FilmicCameraError.notActive.flutterError)
      return
    }
    camera.notifyShutterCaptureStarting()
    do {
      request = try StillRequest(args: FilmicChannelArgs(arguments, method: method))
      settings = try camera.jpegSettings()
      cache = try FilmicCaptureCache.appDefault()
    } catch {
      camera.clearShutterCapturePending()
      FilmicRustBridge.setStillCaptureActive(false)
      camera.restorePostCaptureAeAfIfNeeded()
      updateTelemetrySnapshot(from: camera)
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed).flutterError)
      return
    }
    let fallbackReason = request.mode.wantsRaw ? MacCameraSession.noRawReason : nil
    let uniqueId = settings.uniqueID
    FilmicRustBridge.setStillCaptureActive(true)
    let onSensorFinished = {
      camera.clearShutterCapturePending()
    }
    let processor = StillCaptureProcessor(
      kind: .jpeg, expectedFrames: Self.singleFrame, orientation: request.orientation,
      cache: cache, onSensorCaptureFinished: onSensorFinished
    ) { outcome, dimensions in
      self.sessionQueue.async {
        self.inFlight[uniqueId] = nil
        self.pendingFocusGates[uniqueId] = nil
        FilmicRustBridge.setStillCaptureActive(false)
        camera.clearShutterCapturePending()
        camera.restorePostCaptureAeAfIfNeeded()
        self.updateTelemetrySnapshot(from: camera)
        let captureSnap = camera.captureTelemetrySnapshot()
        switch outcome {
        case .success(let negatives):
          let payload = CapturePayload(
            tier: .hardwareJpegFallback, width: Int(dimensions.width),
            height: Int(dimensions.height), deviceMake: camera.deviceMake,
            deviceModel: camera.deviceModel, negatives: negatives, lensFacing: camera.facing,
            sensorOrientationDegrees: MacCameraSession.sensorOrientationDegrees,
            fallbackReason: fallbackReason,
            cameraId: captureSnap.cameraId,
            activePhysicalCameraId: captureSnap.activePhysicalCameraId,
            apertureFNumber: captureSnap.apertureFNumber)
          var map = payload.channelMap
          if measureLatency {
            let elapsedMs = max(
              0,
              Int((CFAbsoluteTimeGetCurrent() - releaseStart) * Self.millisPerSecond)
            )
            map[FilmicCameraKey.exposureLatencyMs] = elapsedMs
          }
          self.reply(result, map)
        case .failure(let error):
          self.reply(result, error.flutterError)
        }
      }
    }
    inFlight[uniqueId] = processor
    let duringVideoRecording = videoRecorder.isRecording
    let effectiveFlash = request.flashMode != .off
      ? request.flashMode
      : camera.flashConfiguration.flashMode
    let afAssistActive =
      effectiveFlash.wantsStillStrobe || camera.flashConfiguration.afAssistLight.isEnabled
    let lowLight = camera.isLowLightSceneNow()
    let submitCapture = { [weak self] in
      guard let self = self else {
        camera.clearShutterCapturePending()
        FilmicRustBridge.setStillCaptureActive(false)
        DispatchQueue.main.async { result(FilmicCameraError.notActive.flutterError) }
        return
      }
      self.pendingFocusGates[uniqueId] = nil
      guard camera.session.isRunning else {
        self.inFlight[uniqueId] = nil
        camera.clearShutterCapturePending()
        FilmicRustBridge.setStillCaptureActive(false)
        self.reply(result, FilmicCameraError.notActive.flutterError)
        return
      }
      camera.photoOutput.capturePhoto(with: settings, delegate: processor)
    }
    if let gate = PreCaptureFocusWaitHandle.waitIfAdjusting(
      device: camera.activeCaptureDevice,
      duringVideoRecording: duringVideoRecording,
      manualFocusActive: camera.manualFocusActive,
      afAssistActive: afAssistActive,
      sceneIsLowLight: lowLight,
      on: sessionQueue,
      proceed: submitCapture
    ) {
      pendingFocusGates[uniqueId] = gate
    }
  }

  /// Runs `work` on `queue` and replies on the main thread.
  private func runOnQueue(
    _ queue: DispatchQueue,
    _ result: @escaping FlutterResult,
    fallback: @escaping (String) -> FilmicCameraError,
    work: @escaping () throws -> Any
  ) {
    queue.async {
      do {
        self.reply(result, try work())
      } catch {
        self.reply(result, FilmicCameraError.wrap(error, as: fallback).flutterError)
      }
    }
  }

  /// Runs `work` on the session queue and replies on the main thread.
  func runOnSession(
    _ result: @escaping FlutterResult, fallback: @escaping (String) -> FilmicCameraError,
    work: @escaping () throws -> Any
  ) {
    runOnQueue(sessionQueue, result, fallback: fallback, work: work)
  }

  func reply(_ result: @escaping FlutterResult, _ value: Any) {
    DispatchQueue.main.async { result(value) }
  }
}

/// Registered on macOS 10.14, which lacks `AVCapturePhotoOutput`: probing
/// reports no camera hardware and every other call fails with `NO_CAMERA`.
public class FilmicCameraUnavailablePlugin: NSObject, FlutterPlugin {
  private static let reason = "Camera capture needs macOS 10.15 or later"

  public static func register(with registrar: FlutterPluginRegistrar) {
    let methods = FlutterMethodChannel(
      name: FilmicCameraChannel.methods, binaryMessenger: registrar.messenger)
    registrar.addMethodCallDelegate(FilmicCameraUnavailablePlugin(), channel: methods)
  }

  public func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch FilmicCameraMethod(rawValue: call.method) {
    case .probeCapabilities:
      result([
        FilmicCameraKey.hasCameraHardware: false,
        FilmicCameraKey.fallbackReason: Self.reason,
      ])
    case .startLiveStream, .pollPreviewFrame, .captureStillPhoto, .stopLiveStream,
      .selectPhysicalCamera, .setFocusMeteringPoint, .setExposureBias, .setAeAfLock,
      .setWhiteBalanceLock,
      .setManualFocus, .setManualExposure, .setAutoExposureLimits, .prepareShutterHalfPress,
      .cancelShutterHalfPress, .releaseShutterFromZslRing, .saveToSystemLibrary,
      .deleteFromSystemLibrary, .startVideoRecording, .stopVideoRecording, .benchmarkVideoModes,
      .developLogVideoClip, .developVideoClip, .videoDevelopProgress, .cancelVideoDevelop,
      .extractVideoScrubFrames, .extractVideoFrameAtMs, .inspectVideoClip,
      .queryGpsLocation, .startLocationUpdates, .stopLocationUpdates, .requestLocationPermission,
      .setZoomFactor, .configureVideoMode, .setFlashConfiguration,
      .setHardwareShutterEnabled, .syncCameraControls, .onHardwareShutterEvent,
      .onThermalPressureChanged:
      result(FilmicCameraError.noCamera(Self.reason).flutterError)
    case .none:
      result(FlutterMethodNotImplemented)
    }
  }
}
