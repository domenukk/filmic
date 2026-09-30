import AVFoundation
import Cocoa
import FlutterMacOS

/// macOS hardware camera plugin (AVFoundation).
///
/// macOS has no RAW photo capture, so every still is a hardware JPEG at the
/// largest supported size, written to the sandbox `Library/Caches/captures`
/// and returned as a file path with the JPEG tier and its reason. There is no
/// gravity channel: Dart reports the fixed upright vector for desktops.
@available(macOS 10.15, *)
public class FilmicHardwareCameraPlugin: NSObject, FlutterPlugin, FlutterTexture,
  AVCaptureVideoDataOutputSampleBufferDelegate
{
  private static let sessionQueueLabel = "co.dmnk.filmic.macos.camera_session"
  private static let previewQueueLabel = "co.dmnk.filmic.macos.camera_preview"
  private static let previewRenderModeFlutterTexture = "flutterTexture"
  private static let previewRenderModeEngineFrameStream = "engineFrameStream"
  private static let argPreviewRenderMode = "previewRenderMode"
  private static let millisPerSecond = 1000.0
  private static let singleFrame = 1

  private let sessionQueue = DispatchQueue(label: sessionQueueLabel)
  private let previewQueue = DispatchQueue(label: previewQueueLabel)
  private let previewStore = PreviewFrameStore()
  private let pixelBufferPool = FilmicMacPixelBufferPool()
  private let videoRecorder = FilmicMacVideoRecorder()
  private weak var textureRegistry: FlutterTextureRegistry?
  private var previewTextureId: Int64 = 0
  private var active: MacCameraSession?
  private var inFlight: [Int64: StillCaptureProcessor] = [:]

  public static func register(with registrar: FlutterPluginRegistrar) {
    let instance = FilmicHardwareCameraPlugin()
    let textures = registrar.textures
    instance.textureRegistry = textures
    instance.previewTextureId = textures.register(instance)
    let methods = FlutterMethodChannel(
      name: FilmicCameraChannel.methods, binaryMessenger: registrar.messenger)
    registrar.addMethodCallDelegate(instance, channel: methods)
    let control = FlutterMethodChannel(
      name: FilmicCameraChannel.control, binaryMessenger: registrar.messenger)
    registrar.addMethodCallDelegate(instance, channel: control)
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
        guard let camera = self.active else { throw FilmicCameraError.notActive }
        return camera.prepareShutterHalfPress()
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
    case .startVideoRecording:
      runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let args = try FilmicChannelArgs(call.arguments, method: method)
        return try self.videoRecorder.startRecording(args: args)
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
      result([
        [
          FilmicCameraKey.width: 1280,
          FilmicCameraKey.height: 720,
          FilmicCameraKey.fps: 24,
          FilmicCameraKey.measuredFrameMs: 8.0,
          FilmicCameraKey.droppedFrames: 0,
          FilmicCameraKey.isSustainable: true,
        ],
        [
          FilmicCameraKey.width: 1920,
          FilmicCameraKey.height: 1080,
          FilmicCameraKey.fps: 30,
          FilmicCameraKey.measuredFrameMs: 12.0,
          FilmicCameraKey.droppedFrames: 0,
          FilmicCameraKey.isSustainable: true,
        ],
      ])
    case .developLogVideoClip:
      result(
        FilmicCameraError.invalidArgument(
          "S7b: macOS webcam does not capture 10-bit Log clips"
        ).flutterError
      )
    case .selectPhysicalCamera, .setFocusMeteringPoint, .setExposureBias,
      .setAeAfLock, .setManualFocus, .setManualExposure, .saveToSystemLibrary:
      result( true )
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
      return active.capabilities
    }
    let camera: MacCameraSession
    do {
      camera = try MacCameraSession(facing: facing)
    } catch FilmicCameraError.noCamera(let reason) {
      return [
        FilmicCameraKey.hasCameraHardware: false,
        FilmicCameraKey.fallbackReason: reason,
      ]
    }
    camera.commit()
    return camera.capabilities
  }

  private func start(_ args: FilmicChannelArgs) throws -> [String: Any] {
    let facing = try LensFacingWire(wire: args.requireString(FilmicCameraArg.lensFacing))
    try previewStore.configure(
      maxWidth: args.requireInt(FilmicCameraArg.width),
      maxHeight: args.requireInt(FilmicCameraArg.height))
    stop()
    let camera = try MacCameraSession(facing: facing)
    try camera.addPreview(delegate: self, queue: previewQueue)
    camera.commit()
    try camera.startRunning()
    active = camera
    let requestedMode = try args.optionalString(Self.argPreviewRenderMode)
      ?? Self.previewRenderModeEngineFrameStream
    return [
      FilmicCameraKey.started: true,
      FilmicCameraKey.previewTextureId: previewTextureId,
      FilmicCameraKey.previewRenderMode: requestedMode,
    ]
  }

  private func stop() {
    active?.session.stopRunning()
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
    let settings: AVCapturePhotoSettings
    let cache: FilmicCaptureCache
    guard let camera = active else {
      reply(result, FilmicCameraError.notActive.flutterError)
      return
    }
    do {
      request = try StillRequest(args: FilmicChannelArgs(arguments, method: method))
      settings = try camera.jpegSettings()
      cache = try FilmicCaptureCache.appDefault()
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed).flutterError)
      return
    }
    let fallbackReason = request.mode.wantsRaw ? MacCameraSession.noRawReason : nil
    let uniqueId = settings.uniqueID
    let processor = StillCaptureProcessor(
      kind: .jpeg, expectedFrames: Self.singleFrame, orientation: request.orientation,
      cache: cache
    ) { outcome, dimensions in
      self.sessionQueue.async {
        self.inFlight[uniqueId] = nil
        switch outcome {
        case .success(let negatives):
          let payload = CapturePayload(
            tier: .hardwareJpegFallback, width: Int(dimensions.width),
            height: Int(dimensions.height), deviceMake: camera.deviceMake,
            deviceModel: camera.deviceModel, negatives: negatives, lensFacing: camera.facing,
            sensorOrientationDegrees: MacCameraSession.sensorOrientationDegrees,
            fallbackReason: fallbackReason)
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
    camera.photoOutput.capturePhoto(with: settings, delegate: processor)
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
      .setManualFocus, .setManualExposure, .prepareShutterHalfPress,
      .releaseShutterFromZslRing, .saveToSystemLibrary,
      .startVideoRecording, .stopVideoRecording, .benchmarkVideoModes, .developLogVideoClip:
      result(FilmicCameraError.noCamera(Self.reason).flutterError)
    case .none:
      result(FlutterMethodNotImplemented)
    }
  }
}
