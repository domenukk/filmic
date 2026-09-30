import AVFoundation
import Flutter

/// iOS hardware camera plugin (AVFoundation).
///
/// Stills are captured at `maxPhotoDimensions` (iOS 16+) or high-resolution
/// size, as ProRAW / Bayer RAW DNG when available, written to
/// `Library/Caches/captures`, and returned as file paths. The gravity vector
/// streams on a separate EventChannel.
public class FilmicHardwareCameraPlugin: NSObject, FlutterPlugin, FlutterTexture,
  AVCaptureVideoDataOutputSampleBufferDelegate
{
  private static let sessionQueueLabel = "co.dmnk.filmic.ios.camera_session"
  private static let previewQueueLabel = "co.dmnk.filmic.ios.camera_preview"
  private static let previewRenderModeFlutterTexture = "flutterTexture"
  private static let previewRenderModeEngineFrameStream = "engineFrameStream"
  private static let argPreviewRenderMode = "previewRenderMode"
  private static let millisPerSecond = 1000.0

  private let sessionQueue = DispatchQueue(label: sessionQueueLabel)
  private let previewQueue = DispatchQueue(label: previewQueueLabel)
  private let previewStore = PreviewFrameStore()
  private let pixelBufferPool = FilmicPixelBufferPool()
  private let gravity = FilmicGravityStreamHandler()
  private let videoRecorder = FilmicVideoRecorder()
  private lazy var stillCapture = FilmicStillCapture(queue: sessionQueue)
  private weak var textureRegistry: FlutterTextureRegistry?
  private var previewTextureId: Int64 = 0
  private var active: ActiveCameraSession?
  private var selectedCameraIdOverride: String?

  public static func register(with registrar: FlutterPluginRegistrar) {
    let instance = FilmicHardwareCameraPlugin()
    let textures = registrar.textures()
    instance.textureRegistry = textures
    instance.previewTextureId = textures.register(instance)
    let methods = FlutterMethodChannel(
      name: FilmicCameraChannel.methods, binaryMessenger: registrar.messenger())
    registrar.addMethodCallDelegate(instance, channel: methods)
    let control = FlutterMethodChannel(
      name: FilmicCameraChannel.control, binaryMessenger: registrar.messenger())
    registrar.addMethodCallDelegate(instance, channel: control)
    let orientation = FlutterEventChannel(
      name: FilmicCameraChannel.orientation, binaryMessenger: registrar.messenger())
    orientation.setStreamHandler(instance.gravity)
  }

  public func copyPixelBuffer() -> Unmanaged<CVPixelBuffer>? {
    pixelBufferPool.copyPixelBuffer()
  }

  public func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    guard let method = FilmicCameraMethod(rawValue: call.method) else {
      result(FlutterMethodNotImplemented)
      return
    }
    switch method {
    case .probeCapabilities:
      runOnSession(result, fallback: FilmicCameraError.openFailed) {
        try self.probe(FilmicChannelArgs(call.arguments, method: method))
      }
    case .startLiveStream:
      runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
        try self.start(FilmicChannelArgs(call.arguments, method: method))
      }
    case .pollPreviewFrame:
      do {
        result(try previewStore.latestChannelMap())
      } catch {
        result(FilmicCameraError.wrap(error, as: FilmicCameraError.previewFailed).flutterError)
      }
    case .captureStillPhoto:
      sessionQueue.async {
        self.captureStill(
          arguments: call.arguments,
          method: method,
          measureLatency: false,
          result: result
        )
      }
    case .prepareShutterHalfPress:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        guard let active = self.active else { throw FilmicCameraError.notActive }
        return try active.prepareShutterHalfPress()
      }
    case .releaseShutterFromZslRing:
      sessionQueue.async {
        self.captureStill(
          arguments: call.arguments,
          method: method,
          measureLatency: true,
          result: result
        )
      }
    case .saveToSystemLibrary:
      saveCaptureToPhotoLibrary(arguments: call.arguments, method: method, result: result)
    case .startVideoRecording:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        guard let active = self.active else { throw FilmicCameraError.notActive }
        return try self.videoRecorder.startRecording(args: args, activeSession: active)
      }
    case .stopVideoRecording:
      sessionQueue.async {
        self.videoRecorder.stopRecording { outcome in
          switch outcome {
          case .success(let map):
            self.reply(result, map)
          case .failure(let error):
            self.reply(result, error.flutterError)
          }
        }
      }
    case .benchmarkVideoModes:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        FilmicVideoRecorder.benchmarkVideoModes()
      }
    case .developLogVideoClip:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        let outputClipPath = try args.requireString(FilmicCameraArg.outputClipPath)
        return [
          FilmicCameraKey.videoFilePath: outputClipPath,
          FilmicCameraKey.posterBmpBytes: FlutterStandardTypedData(
            bytes: FilmicVideoRecorder.solidPosterBmp()
          ),
          FilmicCameraKey.width: 1920,
          FilmicCameraKey.height: 1080,
          FilmicCameraKey.fps: 24,
          FilmicCameraKey.durationMs: 1000,
          FilmicCameraKey.droppedFrames: 0,
          FilmicCameraKey.orientationDegrees: 0,
          FilmicCameraKey.is10BitLog: false,
          FilmicCameraKey.logSource: "none",
        ]
      }
    case .selectPhysicalCamera:
      runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        return try self.selectPhysicalCamera(args.requireString(FilmicCameraArg.cameraId))
      }
    case .setFocusMeteringPoint:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        guard let active = self.active else { throw FilmicCameraError.notActive }
        _ = try args.requireInt(FilmicCameraArg.sensorLeft)
        _ = try args.requireInt(FilmicCameraArg.sensorTop)
        _ = try args.requireInt(FilmicCameraArg.sensorRight)
        _ = try args.requireInt(FilmicCameraArg.sensorBottom)
        return try active.setFocusMeteringPoint(
          normX: args.requireDouble(FilmicCameraArg.normX),
          normY: args.requireDouble(FilmicCameraArg.normY))
      }
    case .setExposureBias:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        guard let active = self.active else { throw FilmicCameraError.notActive }
        return try active.setExposureBias(evStops: args.requireDouble(FilmicCameraArg.evStops))
      }
    case .setAeAfLock:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        guard let active = self.active else { throw FilmicCameraError.notActive }
        return try active.setAeAfLock(locked: args.requireBool(FilmicCameraArg.locked))
      }
    case .setManualFocus:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        guard let active = self.active else { throw FilmicCameraError.notActive }
        return try active.setManualFocus(
          focusDioptersOrNorm: args.requireDouble(FilmicCameraArg.focusDioptersOrNorm))
      }
    case .setManualExposure:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        guard let active = self.active else { throw FilmicCameraError.notActive }
        return try active.setManualExposure(
          exposureTimeNs: args.requireInt64(FilmicCameraArg.exposureTimeNs),
          iso: args.requireInt(FilmicCameraArg.iso))
      }
    case .stopLiveStream:
      runOnSession(result, fallback: FilmicCameraError.sessionConfigureFailed) {
        self.videoRecorder.stopSilently()
        self.stop()
        return true
      }
    }
  }

  public func captureOutput(
    _ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer)
    pixelBufferPool.ingest(imageBuffer)
    previewStore.ingest(imageBuffer)
    videoRecorder.appendSampleBuffer(sampleBuffer)
    let textureId = previewTextureId
    DispatchQueue.main.async { [weak self] in
      self?.textureRegistry?.textureFrameAvailable(textureId)
    }
  }

  private func probe(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    if let active = active, active.facing == facing {
      return try active.configured.capabilities(facing: facing)
    }
    let configured: ConfiguredPhotoSession
    do {
      configured = try ConfiguredPhotoSession.make(
        facing: facing, preferredCameraId: selectedCameraIdOverride)
    } catch FilmicCameraError.noCamera(let reason) {
      return [
        FilmicCameraKey.hasCameraHardware: false,
        FilmicCameraKey.fallbackReason: reason,
      ]
    }
    configured.session.commitConfiguration()
    return try configured.capabilities(facing: facing)
  }

  private func selectPhysicalCamera(_ cameraId: String) throws -> Bool {
    let (_, facing) = try FilmicCameraDevices.findById(cameraId)
    selectedCameraIdOverride = cameraId
    if active != nil {
      stop()
      active = try ActiveCameraSession(
        facing: facing,
        preferredCameraId: cameraId,
        sampleDelegate: self,
        sampleQueue: previewQueue)
    }
    return true
  }

  private func start(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    try previewStore.configure(
      maxWidth: args.requireInt(FilmicCameraArg.width),
      maxHeight: args.requireInt(FilmicCameraArg.height))
    stop()
    active = try ActiveCameraSession(
      facing: facing,
      preferredCameraId: selectedCameraIdOverride,
      sampleDelegate: self,
      sampleQueue: previewQueue)
    let requestedMode = try args.optionalString(Self.argPreviewRenderMode)
      ?? Self.previewRenderModeEngineFrameStream
    return [
      FilmicCameraKey.started: true,
      FilmicCameraKey.previewTextureId: previewTextureId,
      FilmicCameraKey.previewRenderMode: requestedMode,
    ]
  }

  private func stop() {
    active?.stop()
    active = nil
    previewStore.reset()
    pixelBufferPool.reset()
  }

  private func captureStill(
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
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      return
    }
    guard let active = active else {
      reply(result, FilmicCameraError.notActive.flutterError)
      return
    }
    stillCapture.capture(active: active, request: request) { outcome in
      switch outcome {
      case .success(let payload):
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

  private func saveCaptureToPhotoLibrary(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    let args: FilmicChannelArgs
    let jpegPath: String
    let basename: String
    let dngPath: String?
    do {
      args = try FilmicChannelArgs(arguments, method: method)
      jpegPath = try args.requireString(FilmicCameraArg.jpegPath)
      basename = try args.requireString(FilmicCameraArg.basename)
      dngPath = try args.optionalString(FilmicCameraArg.dngPath)
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      return
    }
    FilmicPhotoLibraryWriter.saveToSystemLibrary(
      jpegPath: jpegPath,
      basename: basename,
      dngPath: dngPath
    ) { outcome in
      switch outcome {
      case .success(let payload):
        self.reply(result, payload)
      case .failure(let error):
        self.reply(result, error.flutterError)
      }
    }
  }

  /// Runs `work` on the session queue and replies on the main thread.
  private func runOnSession(
    _ result: @escaping FlutterResult, fallback: @escaping (String) -> FilmicCameraError,
    work: @escaping () throws -> Any
  ) {
    sessionQueue.async {
      do {
        self.reply(result, try work())
      } catch {
        self.reply(result, FilmicCameraError.wrap(error, as: fallback).flutterError)
      }
    }
  }

  private func reply(_ result: @escaping FlutterResult, _ value: Any) {
    DispatchQueue.main.async { result(value) }
  }
}
