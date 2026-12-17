import AVFoundation
import Flutter

extension FilmicCameraKey {
  static let exposureTimeNs = FilmicCameraArg.exposureTimeNs
  static let iso = FilmicCameraArg.iso
  static let focusDioptersOrNorm = FilmicCameraArg.focusDioptersOrNorm
}

enum PreviewRenderModeWire {
  static let flutterTexture = "flutterTexture"
  static let engineFrameStream = "engineFrameStream"
}

/// iOS hardware camera plugin (AVFoundation).
///
/// Stills are captured at `maxPhotoDimensions` (iOS 16+) or high-resolution
/// size, as ProRAW / Bayer RAW DNG when available, written to
/// `Library/Caches/captures`, and returned as file paths. The gravity vector
/// streams on a separate EventChannel.
public class FilmicHardwareCameraPlugin: NSObject, FlutterPlugin,
  AVCaptureVideoDataOutputSampleBufferDelegate, AVCaptureMetadataOutputObjectsDelegate
{
  static let sessionQueueLabel = "co.dmnk.filmic.ios.camera_session"
  static let previewQueueLabel = "co.dmnk.filmic.ios.camera_preview"
  static let photoLibraryIoQueueLabel = "co.dmnk.filmic.ios.photo_library_io"
  static let videoDevelopQueueLabel = "co.dmnk.filmic.ios.video_develop"
  static let millisPerSecond = 1000.0
  static let cameraSwitchFirstFrameTimeoutSeconds = 0.18
  /// Bound on the camera's restart into an Apple Log format before a quick Log clip starts.
  static let logModeFirstFrameTimeoutSeconds = 1.5
  static let minFaceDimensionNorm = 0.02
  static let defaultFaceConfidence = 0.90

  let sessionQueue = DispatchQueue(label: sessionQueueLabel, qos: .userInitiated)
  let previewQueue = DispatchQueue(label: previewQueueLabel, qos: .userInteractive)
  let photoLibraryIoQueue = DispatchQueue(label: photoLibraryIoQueueLabel, qos: .userInitiated)
  let videoDevelopQueue = DispatchQueue(label: videoDevelopQueueLabel, qos: .userInitiated)
  let previewStore = PreviewFrameStore()
  /// Lazily allocated only when `FilmicMetalPreviewTexture.supportsGradedFilmSimOutput` is enabled,
  /// avoiding unused `MTLDevice`, `MTLCommandQueue`, and 2x `CIContext` startup allocations.
  private var metalPreviewTextureStorage: FilmicMetalPreviewTexture?
  var metalPreviewTextureIfLoaded: FilmicMetalPreviewTexture? {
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
  let cameraSwitchFrameCondition = NSCondition()
  var cameraSwitchFrameGeneration: UInt64 = 0
  /// Whether the newest camera frame is Apple Log (guarded by `cameraSwitchFrameCondition`).
  var latestFrameIsAppleLog = false
  let telemetryLock = NSLock()
  var cachedDevice: AVCaptureDevice?
  var cachedMinFocusDistanceDiopters: Double = 0.0
  var cachedExposureTimeNs: Int?
  var cachedIso: Int?
  var cachedAeExposureTargetOffsetEv: Double?
  var cachedIsAdjustingExposure: Bool = false
  var cachedExposureShortfallEv: Double = 0.0
  var sensorLimitShortfall = FilmicSensorLimitShortfallTracker()
  var cachedFocusDioptersOrNorm: Double?
  var cachedAfState: String = AfStateWire.inactive.rawValue
  var cachedFacing: String = LensFacingWire.back.rawValue
  var cachedApertureFNumber: Double?
  var cachedActivePhysicalCameraId: String?
  var cachedCameraId: String?
  let gravity = FilmicGravityStreamHandler()
  let thermalMonitor = FilmicThermalTelemetryMonitor()
  let videoRecorder = FilmicVideoRecorder()
  let videoDeveloper = FilmicVideoDeveloper()
  let locationCoordinator = FilmicLocationCoordinator()
  let shutterCoordinator = FilmicHardwareShutterCoordinator()
  lazy var stillCapture = FilmicStillCapture(queue: sessionQueue)
  let recordingStillCapture = FilmicRecordingStillCapture()
  weak var textureRegistry: Optional<FlutterTextureRegistry> = nil
  var activeStorage: ActiveCameraSession?
  var active: ActiveCameraSession? {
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
  var selectedCameraIdOverride: String?
  /// Apple Log video mode Dart asked for (`configureVideoMode`); session queue only.
  var videoModeRequest: FilmicVideoModeRequest?
  /// A Log clip started outside video mode switched the camera to Apple Log just for itself;
  /// session queue only.
  var clipScopedLogMode = false
  /// Digital zoom Dart asked for, and whether it runs in the camera (Apple Log) instead of
  /// cropping preview and recorder frames. Read on the main thread, written on both.
  let zoomLock = NSLock()
  var zoomFactor = FilmicCaptureConstants.minCropFactor
  var zoomInCamera = false
  var pendingAeMinExposureTimeNs: Int64 = 0
  var pendingAeMaxExposureTimeNs: Int64 = 0
  var pendingAeMinIso: Int = 0
  var pendingAeMaxIso: Int = 0
  var pendingFlashConfiguration = FilmicFlashConfiguration()

  public static func register(with registrar: FlutterPluginRegistrar) {
    FilmicCaptureCache.sweepOrphanTempFilesAsync()
    let instance = FilmicHardwareCameraPlugin()
    instance.textureRegistry = registrar.textures()
    let methods = FlutterMethodChannel(
      name: FilmicCameraChannel.methods, binaryMessenger: registrar.messenger())
    registrar.addMethodCallDelegate(instance, channel: methods)
    let control = FlutterMethodChannel(
      name: FilmicCameraChannel.control, binaryMessenger: registrar.messenger())
    registrar.addMethodCallDelegate(instance, channel: control)
    instance.shutterCoordinator.controlChannel = control
    instance.thermalMonitor.controlChannel = control
    instance.shutterCoordinator.onHalfPress = { [weak instance] in
      guard let instance = instance else { return }
      instance.sessionQueue.async {
        guard let active = instance.active else { return }
        do {
          if !(try active.prepareShutterHalfPress(on: instance.sessionQueue)) {
            NSLog("FilmicHardwareCameraPlugin: hardware shutter half-press did not arm AF")
          }
          instance.updateTelemetrySnapshot(from: active)
        } catch {
          NSLog(
            "FilmicHardwareCameraPlugin: hardware shutter half-press failed: %@",
            String(describing: error)
          )
        }
      }
    }
    instance.shutterCoordinator.onCancelHalfPress = { [weak instance] in
      guard let instance = instance else { return }
      instance.sessionQueue.async {
        guard let active = instance.active else { return }
        _ = active.cancelShutterHalfPress()
        instance.updateTelemetrySnapshot(from: active)
      }
    }
    instance.shutterCoordinator.attachIfPossible()
    let orientation = FlutterEventChannel(
      name: FilmicCameraChannel.orientation, binaryMessenger: registrar.messenger())
    orientation.setStreamHandler(instance.gravity)
    let telemetry = FlutterEventChannel(
      name: FilmicCameraChannel.telemetry, binaryMessenger: registrar.messenger())
    telemetry.setStreamHandler(instance.thermalMonitor)
    let applyThermalAdaptation: (FilmicThermalPressureSnapshot) -> Void = { [weak instance] snap in
      guard let instance = instance else { return }
      instance.previewStore.setThermalResolutionScale(snap.effectivePreviewScale)
      FilmicRustBridge.setLivePreviewThermalThrottled(snap.shouldThrottlePreviewPasses)
    }
    instance.thermalMonitor.onSnapshotChanged = applyThermalAdaptation
    applyThermalAdaptation(instance.thermalMonitor.currentSnapshot())
    FilmicDisplayPosturePlugin.shared.onHingeStatusChanged = { [weak instance] nextStatus in
      guard let instance = instance else { return }
      instance.sessionQueue.async {
        instance.handleFoldableHingeTransition(to: nextStatus)
      }
    }
  }

  private func handleFoldableHingeTransition(to nextStatus: FilmicDisplayHingeStatus) {
    FilmicCameraDevices.invalidateCachedSpecs()
    guard let currentActive = active,
      currentActive.facing == .front,
      !videoRecorder.isRecording
    else {
      return
    }
    let frontDevices = FilmicCameraDevices.discoverAll(for: .front)
    guard
      let preferred = FilmicCameraDevices.preferredFrontDevice(
        in: frontDevices,
        hingeStatus: nextStatus
      ),
      preferred.uniqueID != currentActive.device.uniqueID
    else {
      return
    }
    do {
      _ = try selectPhysicalCamera(preferred.uniqueID)
      selectedCameraIdOverride = nil
    } catch {
      NSLog(
        "FilmicHardwareCameraPlugin: foldable front-camera handoff failed: %@",
        String(describing: error)
      )
    }
  }

  deinit {
    recordingStillCapture.cancelPending()
    thermalMonitor.observe(device: nil)
    metalPreviewTextureIfLoaded?.unregister()
  }

  func ensurePreviewTextureRegistered() -> Int64? {
    guard FilmicMetalPreviewTexture.supportsGradedFilmSimOutput else {
      NSLog(
        "FilmicHardwareCameraPlugin: %@",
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
      saveCaptureToPhotoLibrary(arguments: arguments, method: method, result: result)
    case .deleteFromSystemLibrary:
      deleteCapturesFromPhotoLibrary(arguments: arguments, method: method, result: result)
    case .startVideoRecording:
      handleStartVideoRecording(arguments: arguments, method: method, result: result)
    case .stopVideoRecording:
      handleStopVideoRecording(result: result)
    case .configureVideoMode:
      runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
        try self.configureVideoMode(FilmicChannelArgs(arguments, method: method))
      }
    case .benchmarkVideoModes:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        FilmicVideoRecorder.benchmarkVideoModes(activeDevice: self.active?.device)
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
      locationCoordinator.requestLocationPermission { granted in result(granted) }
    case .setZoomFactor:
      handleSetZoomFactor(arguments: arguments, method: method, result: result)
    case .setHardwareShutterEnabled:
      let enabled =
        (try? FilmicChannelArgs(arguments, method: method).optionalBool(FilmicCameraArg.enabled))
        ?? true
      shutterCoordinator.isEnabled = enabled
      reply(result, true)
    case .syncCameraControls:
      do {
        let config = try FilmicCameraControlsConfig(
          args: FilmicChannelArgs(arguments, method: method))
        sessionQueue.async { self.shutterCoordinator.syncControls(config) }
        reply(result, true)
      } catch {
        reply(
          result,
          FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      }
    case .onHardwareShutterEvent, .onThermalPressureChanged:
      reply(result, true)
    case .setFlashConfiguration:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let config = try FilmicFlashConfiguration(args: FilmicChannelArgs(arguments, method: method))
        self.pendingFlashConfiguration = config
        guard let active = self.active else { return false }
        return try active.setFlashConfiguration(config)
      }
    }
  }

  func handlePrepareShutterHalfPress(result: @escaping FlutterResult) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let active = try self.requireActiveSession()
      let prepared = try active.prepareShutterHalfPress(on: self.sessionQueue)
      self.updateTelemetrySnapshot(from: active)
      return prepared
    }
  }

  func handleCancelShutterHalfPress(result: @escaping FlutterResult) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      guard let active = self.active else { return false }
      let cancelled = active.cancelShutterHalfPress()
      self.updateTelemetrySnapshot(from: active)
      return cancelled
    }
  }

  func handleSetFocusMeteringPoint(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    sessionQueue.async { [weak self] in
      guard let self = self else {
        DispatchQueue.main.async { result(false) }
        return
      }
      var tapMeteringEpoch: UInt64 = 0
      do {
        let args = try FilmicChannelArgs(arguments, method: method)
        let active = try self.requireActiveSession()
        let sensorLeft = try args.requireInt(FilmicCameraArg.sensorLeft)
        let sensorTop = try args.requireInt(FilmicCameraArg.sensorTop)
        let sensorRight = try args.requireInt(FilmicCameraArg.sensorRight)
        let sensorBottom = try args.requireInt(FilmicCameraArg.sensorBottom)
        if sensorRight < sensorLeft || sensorBottom < sensorTop {
          throw FilmicCameraError.invalidArgument("sensor region bounds must be non-inverted")
        }
        let normX = try args.requireDouble(FilmicCameraArg.normX)
        let normY = try args.requireDouble(FilmicCameraArg.normY)
        let continuousTracking =
          (try args.optionalBool(FilmicCameraArg.continuousTracking)) ?? false
        if !continuousTracking {
          self.telemetryLock.lock()
          tapMeteringEpoch = self.sensorLimitShortfall.beginTapMetering()
          self.cachedExposureShortfallEv = 0.0
          self.telemetryLock.unlock()
        }
        active.setFocusMeteringPoint(
          normX: normX,
          normY: normY,
          continuousTracking: continuousTracking,
          on: self.sessionQueue
        ) { [weak self] outcome in
          guard let self = self else {
            DispatchQueue.main.async { result(false) }
            return
          }
          if tapMeteringEpoch != 0 {
            self.telemetryLock.lock()
            switch outcome {
            case .success:
              self.sensorLimitShortfall.finishTapMetering(epoch: tapMeteringEpoch)
            case .failure:
              self.sensorLimitShortfall.cancelTapMetering(epoch: tapMeteringEpoch)
            }
            self.telemetryLock.unlock()
          }
          self.updateTelemetrySnapshot(from: active)
          switch outcome {
          case .success(let applied):
            self.reply(result, applied)
          case .failure(let error):
            self.reply(result, error.flutterError)
          }
        }
      } catch {
        if tapMeteringEpoch != 0 {
          self.telemetryLock.lock()
          self.sensorLimitShortfall.cancelTapMetering(epoch: tapMeteringEpoch)
          self.telemetryLock.unlock()
        }
        self.reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed).flutterError)
      }
    }
  }

  func handleSetManualFocus(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let active = try self.requireActiveSession()
      let applied = try active.setManualFocus(
        focusDioptersOrNorm: args.requireDouble(FilmicCameraArg.focusDioptersOrNorm))
      self.updateTelemetrySnapshot(from: active)
      return applied
    }
  }

  func handleStopLiveStream(result: @escaping FlutterResult) {
    runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
      // Keep the footage: the clip is finalized and handed to the next stopVideoRecording.
      self.videoRecorder.finalizeInBackground(reason: "live stream stopped while recording")
      self.stop()
      return true
    }
  }

  func handleSetExposureBias(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let active = try self.requireActiveSession()
      let applied = try active.setExposureBias(
        evStops: args.requireDouble(FilmicCameraArg.evStops))
      self.updateTelemetrySnapshot(from: active)
      return applied
    }
  }

  func handleSetAeAfLock(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let active = try self.requireActiveSession()
      let applied = try active.setAeAfLock(
        locked: args.requireBool(FilmicCameraArg.locked))
      self.updateTelemetrySnapshot(from: active)
      return applied
    }
  }

  func handleSetWhiteBalanceLock(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let active = try self.requireActiveSession()
      let applied = try active.setWhiteBalanceLock(
        locked: args.requireBool(FilmicCameraArg.locked))
      self.updateTelemetrySnapshot(from: active)
      return applied
    }
  }

  func handleSetManualExposure(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    runOnSession(result, fallback: FilmicCameraError.captureFailed) {
      let args = try FilmicChannelArgs(arguments, method: method)
      let active = try self.requireActiveSession()
      let applied = try active.setManualExposure(
        exposureTimeNs: args.requireInt64(FilmicCameraArg.exposureTimeNs),
        iso: args.requireInt(FilmicCameraArg.iso))
      self.updateTelemetrySnapshot(from: active)
      return applied
    }
  }

  func handleSetAutoExposureLimits(_ args: FilmicChannelArgs) throws -> Bool {
    let resolved = try FilmicAutoExposureLimitArgs(from: args)
    telemetryLock.lock()
    pendingAeMinExposureTimeNs = resolved.minExposureTimeNs
    pendingAeMaxExposureTimeNs = resolved.maxExposureTimeNs
    pendingAeMinIso = resolved.minIso
    pendingAeMaxIso = resolved.maxIso
    let activeSession = activeStorage
    telemetryLock.unlock()
    if let active = activeSession {
      let applied = try active.setAutoExposureLimits(
        minExposureTimeNs: resolved.minExposureTimeNs,
        maxExposureTimeNs: resolved.maxExposureTimeNs,
        minIso: resolved.minIso,
        maxIso: resolved.maxIso
      )
      updateTelemetrySnapshot(from: active)
      return applied
    }
    return true
  }

  func handleSetZoomFactor(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    do {
      let args = try FilmicChannelArgs(arguments, method: method)
      let zoom = try args.requireDouble(FilmicCameraArg.zoomFactor)
      zoomLock.lock()
      zoomFactor = zoom
      let inCamera = zoomInCamera
      zoomLock.unlock()
      if inCamera {
        sessionQueue.async { self.applyCameraZoom() }
      } else {
        previewStore.setZoomRouting(softwareCropFactor: zoom, reportedCropFactor: zoom)
        videoRecorder.setCropFactor(zoom)
        sessionQueue.async { self.active?.resetDeviceZoomForSoftwareCrop() }
      }
      reply(result, true)
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
    }
  }

  func requireActiveSession() throws -> ActiveCameraSession {
    guard let active = active else { throw FilmicCameraError.notActive }
    return active
  }

  static func noCameraCapabilitiesMap(_ reason: String) -> [String: Any] {
    [
      FilmicCameraKey.hasCameraHardware: false,
      FilmicCameraKey.fallbackReason: reason,
    ]
  }

  func probe(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    if let currentActive = active {
      if currentActive.facing == facing {
        return try currentActive.capabilities()
      }
      do {
        let previousDeviceId = currentActive.device.uniqueID
        selectedCameraIdOverride = nil
        let switched = try currentActive.switchToFacing(facing)
        if switched {
          updateTelemetrySnapshot(from: currentActive)
        }
        syncAfterActiveDeviceSwitch(from: previousDeviceId, activeSession: currentActive)
        return try currentActive.capabilities()
      } catch FilmicCameraError.noCamera(let reason) {
        return Self.noCameraCapabilitiesMap(reason)
      }
    }
    let configured: ConfiguredPhotoSession
    do {
      configured = try ActiveCameraSession.makeOrReuseForProbe(
        facing: facing, preferredCameraId: selectedCameraIdOverride)
    } catch FilmicCameraError.noCamera(let reason) {
      return Self.noCameraCapabilitiesMap(reason)
    }
    return try configured.capabilities(facing: facing)
  }

  func selectPhysicalCamera(_ cameraId: String) throws -> [String: Any] {
    selectedCameraIdOverride = cameraId
    if let currentActive = active {
      let previousDeviceId = currentActive.device.uniqueID
      let switched = try currentActive.switchCamera(cameraId: cameraId)
      videoRecorder.setFrontCamera(currentActive.facing == .front)
      if switched {
        updateTelemetrySnapshot(from: currentActive)
      }
      syncAfterActiveDeviceSwitch(from: previousDeviceId, activeSession: currentActive)
      return try currentActive.capabilities()
    }
    let (matchedDevice, inferredFacing) = try FilmicCameraDevices.findById(cameraId)
    let configured = try ConfiguredPhotoSession.make(
      facing: inferredFacing, preferredCameraId: matchedDevice.uniqueID)
    configured.session.commitConfiguration()
    return try configured.capabilities(facing: inferredFacing)
  }

  func syncAfterActiveDeviceSwitch(
    from previousDeviceId: String,
    activeSession: ActiveCameraSession
  ) {
    videoRecorder.setFrontCamera(activeSession.facing == .front)
    guard activeSession.device.uniqueID != previousDeviceId,
      activeSession.configured.session.isRunning
    else {
      syncZoomRouting()
      return
    }
    thermalMonitor.observe(device: activeSession.device)
    zoomLock.lock()
    zoomFactor = FilmicCaptureConstants.minCropFactor
    zoomLock.unlock()
    syncZoomRouting()
    waitForNextPreviewFrame(timeoutSeconds: Self.cameraSwitchFirstFrameTimeoutSeconds)
  }

  /// Routes digital zoom for the current mode (`A4`): Apple Log zooms once in the camera ISP
  /// (`softwareCropFactor = 1.0`, `reportedCropFactor = appliedZoom`), while Photo / SDR Video
  /// keeps `device.videoZoomFactor == 1.0` and crops once in software (`softwareCropFactor = zoom`).
  func syncZoomRouting() {
    let inCamera = active?.appleLogMode != nil
    zoomLock.lock()
    zoomInCamera = inCamera
    let zoom = zoomFactor
    zoomLock.unlock()
    if inCamera {
      videoRecorder.setCropFactor(FilmicCaptureConstants.minCropFactor)
      applyCameraZoom()
    } else {
      active?.resetDeviceZoomForSoftwareCrop()
      previewStore.setZoomRouting(softwareCropFactor: zoom, reportedCropFactor: zoom)
      videoRecorder.setCropFactor(zoom)
    }
  }

  /// Applies the requested zoom in the camera while Apple Log runs and reports the applied zoom
  /// as `reportedCropFactor` (with `softwareCropFactor = 1.0`) so Dart never applies `zoom²`.
  func applyCameraZoom() {
    guard let active = active, active.appleLogMode != nil else { return }
    zoomLock.lock()
    let zoom = zoomFactor
    zoomLock.unlock()
    do {
      let appliedZoom = try active.setAppleLogZoom(zoom)
      previewStore.setZoomRouting(
        softwareCropFactor: FilmicCaptureConstants.minCropFactor,
        reportedCropFactor: appliedZoom
      )
    } catch {
      previewStore.setZoomRouting(
        softwareCropFactor: FilmicCaptureConstants.minCropFactor,
        reportedCropFactor: zoom
      )
      NSLog("FilmicHardwareCameraPlugin: Apple Log zoom failed: %@", String(describing: error))
    }
  }

  func waitForNextPreviewFrame(timeoutSeconds: TimeInterval) {
    let deadline = Date(timeIntervalSinceNow: timeoutSeconds)
    cameraSwitchFrameCondition.lock()
    let targetGeneration = cameraSwitchFrameGeneration &+ 1
    while cameraSwitchFrameGeneration < targetGeneration {
      if !cameraSwitchFrameCondition.wait(until: deadline) {
        break
      }
    }
    cameraSwitchFrameCondition.unlock()
  }

  func start(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    let reqWidth = try args.requireInt(FilmicCameraArg.width)
    let reqHeight = try args.requireInt(FilmicCameraArg.height)
    let requestedRenderMode =
      try args.optionalString(FilmicCameraKey.previewRenderMode)
      ?? PreviewRenderModeWire.engineFrameStream
    let requestedFlutterTexture = (requestedRenderMode == PreviewRenderModeWire.flutterTexture)
    if let current = active,
      current.facing == facing,
      current.configured.session.isRunning,
      selectedCameraIdOverride == nil || current.device.uniqueID == selectedCameraIdOverride
    {
      try previewStore.updateTargetDimensions(maxWidth: reqWidth, maxHeight: reqHeight)
      var map: [String: Any] = [
        FilmicCameraKey.started: true,
        FilmicCameraKey.previewRenderMode: PreviewRenderModeWire.engineFrameStream,
      ]
      if requestedFlutterTexture,
        FilmicMetalPreviewTexture.supportsGradedFilmSimOutput,
        let tid = ensurePreviewTextureRegistered()
      {
        map[FilmicCameraKey.previewRenderMode] = PreviewRenderModeWire.flutterTexture
        map[FilmicCameraKey.previewTextureId] = tid
        map[FilmicCameraKey.textureId] = tid
      }
      return map
    }
    try previewStore.configure(maxWidth: reqWidth, maxHeight: reqHeight)
    stop()
    let startedSession = try ActiveCameraSession(
      facing: facing,
      preferredCameraId: selectedCameraIdOverride,
      sampleDelegate: self,
      metadataDelegate: self,
      sampleQueue: previewQueue,
      controlQueue: sessionQueue)
    telemetryLock.lock()
    let aeMinExpNs = pendingAeMinExposureTimeNs
    let aeMaxExpNs = pendingAeMaxExposureTimeNs
    let aeMinIsoVal = pendingAeMinIso
    let aeMaxIsoVal = pendingAeMaxIso
    telemetryLock.unlock()
    if aeMinExpNs > 0 || aeMaxExpNs > 0 || aeMinIsoVal > 0 || aeMaxIsoVal > 0 {
      let applied = try startedSession.setAutoExposureLimits(
        minExposureTimeNs: aeMinExpNs,
        maxExposureTimeNs: aeMaxExpNs,
        minIso: aeMinIsoVal,
        maxIso: aeMaxIsoVal
      )
      if !applied {
        NSLog("[FilmicHardwareCameraPlugin] Initial auto-exposure limits returned false")
      }
    }
    if pendingFlashConfiguration.flashMode != .off
      || pendingFlashConfiguration.afAssistLight.isEnabled
    {
      do {
        if !(try startedSession.setFlashConfiguration(pendingFlashConfiguration)) {
          NSLog("FilmicHardwareCameraPlugin: initial flash configuration unsupported on device")
        }
      } catch {
        NSLog(
          "FilmicHardwareCameraPlugin: initial flash configuration failed: %@",
          String(describing: error)
        )
      }
    }
    active = startedSession
    clipScopedLogMode = false
    thermalMonitor.observe(device: startedSession.device)
    shutterCoordinator.attachIfPossible()
    shutterCoordinator.configureSessionControls(
      session: startedSession.configured.session,
      queue: sessionQueue
    )
    if let request = videoModeRequest {
      do {
        _ = try startedSession.configureVideoMode(appleLog: request)
      } catch {
        NSLog(
          "FilmicHardwareCameraPlugin: Apple Log mode not restored: %@", String(describing: error))
      }
    }
    syncZoomRouting()
    updateTelemetrySnapshot(from: startedSession)
    let registeredTextureId: Int64?
    if requestedFlutterTexture {
      if !FilmicMetalPreviewTexture.supportsGradedFilmSimOutput {
        NSLog(
          "FilmicHardwareCameraPlugin: startLiveStream requested flutterTexture — %@",
          FilmicMetalPreviewTexture.ungradedPreviewDeclineReason
        )
        registeredTextureId = nil
      } else {
        registeredTextureId = ensurePreviewTextureRegistered()
        if registeredTextureId == nil {
          NSLog(
            "FilmicHardwareCameraPlugin: FlutterTextureRegistry unavailable; falling back to engineFrameStream"
          )
        }
      }
    } else {
      registeredTextureId = nil
    }
    let hasInitialFrame: Bool
    do {
      hasInitialFrame = (try previewStore.latestChannelMap()) != nil
    } catch {
      NSLog(
        "FilmicCamera: initial preview frame probe failed during start: %@",
        String(describing: error)
      )
      hasInitialFrame = false
    }
    if !hasInitialFrame {
      waitForNextPreviewFrame(timeoutSeconds: Self.cameraSwitchFirstFrameTimeoutSeconds)
    }
    var map: [String: Any] = [
      FilmicCameraKey.started: true,
      FilmicCameraKey.previewRenderMode: PreviewRenderModeWire.engineFrameStream,
    ]
    if let tid = registeredTextureId {
      map[FilmicCameraKey.previewRenderMode] = PreviewRenderModeWire.flutterTexture
      map[FilmicCameraKey.previewTextureId] = tid
      map[FilmicCameraKey.textureId] = tid
    }
    return map
  }

  func stop() {
    recordingStillCapture.cancelPending()
    thermalMonitor.observe(device: nil)
    active?.stop()
    active = nil
    zoomLock.lock()
    zoomFactor = FilmicCaptureConstants.minCropFactor
    zoomInCamera = false
    zoomLock.unlock()
    updateTelemetrySnapshot(from: nil)
    previewStore.reset()
    metalPreviewTextureIfLoaded?.unregister()
  }

  func captureStill(
    arguments: Any?,
    method: FilmicCameraMethod,
    measureLatency: Bool,
    result: @escaping FlutterResult
  ) {
    let releaseStart = CFAbsoluteTimeGetCurrent()
    let request: StillRequest
    do {
      request = try StillRequest(args: FilmicChannelArgs(arguments, method: method))
    } catch {
      active?.clearShutterCapturePending()
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      return
    }
    guard let active = active else {
      reply(result, FilmicCameraError.notActive.flutterError)
      return
    }
    FilmicRustBridge.setStillCaptureActive(true)
    var sensorCaptureFinishedAt: CFAbsoluteTime?
    let markSensorCaptureFinished = { [weak self] in
      FilmicRustBridge.setStillCaptureActive(false)
      let now = CFAbsoluteTimeGetCurrent()
      self?.telemetryLock.lock()
      sensorCaptureFinishedAt = now
      self?.telemetryLock.unlock()
    }
    let onCaptured: (Result<CapturePayload, FilmicCameraError>) -> Void = { outcome in
      FilmicRustBridge.setStillCaptureActive(false)
      active.clearShutterCapturePending()
      switch outcome {
      case .success(let payload):
        var map = payload.channelMap
        if measureLatency {
          self.telemetryLock.lock()
          let finishedAt = sensorCaptureFinishedAt
          self.telemetryLock.unlock()
          let endTimestamp = finishedAt ?? CFAbsoluteTimeGetCurrent()
          let elapsedMs = max(
            0,
            Int((endTimestamp - releaseStart) * Self.millisPerSecond)
          )
          map[FilmicCameraKey.exposureLatencyMs] = elapsedMs
        }
        self.reply(result, map)
      case .failure(let error):
        self.reply(result, error.flutterError)
      }
    }
    // Apple Log disables AVCapturePhotoOutput, so stills come from video frames there too.
    guard videoRecorder.isRecording || active.appleLogMode != nil else {
      stillCapture.capture(
        active: active,
        request: request,
        onSensorCaptureFinished: markSensorCaptureFinished,
        completion: onCaptured)
      return
    }
    active.clearShutterCapturePending()
    let constituent = FilmicCameraDevices.resolveActiveConstituentTelemetry(for: active.device)
    do {
      recordingStillCapture.capture(
        request: request,
        lensFacing: active.facing,
        deviceModel: active.deviceModel,
        cache: try FilmicCaptureCache.appDefault(),
        queue: sessionQueue,
        cameraId: active.device.uniqueID,
        activePhysicalCameraId: constituent.activePhysicalCameraId,
        apertureFNumber: constituent.apertureFNumber,
        completion: onCaptured)
    } catch {
      onCaptured(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)))
    }
  }

  /// Runs `work` on `queue` and replies on the main thread.
  func runOnQueue(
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
