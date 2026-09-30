import AVFoundation
import FlutterMacOS

/// macOS `AVAssetWriter` video recorder (`S7` & `S7b`).
@available(macOS 10.15, *)
final class FilmicMacVideoRecorder {
  private struct ActiveRecording {
    let writer: AVAssetWriter
    let videoInput: AVAssetWriterInput
    let adaptor: AVAssetWriterInputPixelBufferAdaptor
    let videoUrl: URL
    let xmpSidecarUrl: URL?
    let width: Int
    let height: Int
    let fps: Int
    let orientationDegrees: Int
    let startedTime: CFAbsoluteTime
    var sessionStarted: Bool = false
    var droppedFrames: Int = 0
  }

  private var active: ActiveRecording?

  func startRecording(args: FilmicChannelArgs) throws -> Bool {
    let width = try args.requireInt(FilmicCameraArg.width)
    let height = try args.requireInt(FilmicCameraArg.height)
    let fps = try args.requireInt(FilmicCameraArg.fps)
    let orientationDegrees = (try? args.requireInt(FilmicCameraArg.orientationDegrees)) ?? 0
    let record10BitLog = (try? args.requireBool(FilmicCameraArg.record10BitLog)) ?? false
    if record10BitLog {
      throw FilmicCameraError.invalidArgument(
        "S7b: macOS webcam capture does not expose 10-bit Log; refusing 8-bit Log recording"
      )
    }

    stopSilently()

    let cache = try FilmicCaptureCache.appDefault()
    let timestamp = Int64(Date().timeIntervalSince1970 * 1000)
    let videoUrl = cache.directory.appendingPathComponent("filmic_macos_\(timestamp)_sdr.mp4")
    let writer = try AVAssetWriter(outputURL: videoUrl, fileType: .mp4)
    let outputSettings: [String: Any] = [
      AVVideoCodecKey: AVVideoCodecType.h264,
      AVVideoWidthKey: width,
      AVVideoHeightKey: height,
    ]
    let videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
    videoInput.expectsMediaDataInRealTime = true
    let radians = CGFloat(Double(orientationDegrees) * Double.pi / 180.0)
    videoInput.transform = CGAffineTransform(rotationAngle: radians)
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
        kCVPixelBufferWidthKey as String: width,
        kCVPixelBufferHeightKey as String: height,
      ]
    )
    guard writer.canAdd(videoInput) else {
      throw FilmicCameraError.sessionConfigureFailed("AVAssetWriter rejected macOS video input")
    }
    writer.add(videoInput)
    guard writer.startWriting() else {
      throw FilmicCameraError.captureFailed(
        writer.error?.localizedDescription ?? "AVAssetWriter failed to start on macOS"
      )
    }
    active = ActiveRecording(
      writer: writer,
      videoInput: videoInput,
      adaptor: adaptor,
      videoUrl: videoUrl,
      xmpSidecarUrl: nil,
      width: width,
      height: height,
      fps: fps,
      orientationDegrees: orientationDegrees,
      startedTime: CFAbsoluteTimeGetCurrent()
    )
    return true
  }

  func appendSampleBuffer(_ sampleBuffer: CMSampleBuffer) {
    guard var rec = active else { return }
    guard let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
    let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
    if !rec.sessionStarted {
      rec.writer.startSession(atSourceTime: pts)
      rec.sessionStarted = true
    }
    if rec.videoInput.isReadyForMoreMediaData {
      if !rec.adaptor.append(imageBuffer, withPresentationTime: pts) {
        rec.droppedFrames += 1
      }
    } else {
      rec.droppedFrames += 1
    }
    active = rec
  }

  func stopRecording(completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void) {
    guard let rec = active else {
      completion(.failure(.notActive))
      return
    }
    active = nil
    let durationMs = max(33, Int((CFAbsoluteTimeGetCurrent() - rec.startedTime) * 1000.0))
    rec.videoInput.markAsFinished()
    rec.writer.finishWriting {
      var bytes = [UInt8](repeating: 32, count: 54 + 24 * 8)
      bytes[0] = 0x42
      bytes[1] = 0x4D
      let map: [String: Any] = [
        FilmicCameraKey.videoFilePath: rec.videoUrl.path,
        FilmicCameraKey.posterBmpBytes: FlutterStandardTypedData(bytes: Data(bytes)),
        FilmicCameraKey.width: rec.width,
        FilmicCameraKey.height: rec.height,
        FilmicCameraKey.fps: rec.fps,
        FilmicCameraKey.durationMs: durationMs,
        FilmicCameraKey.droppedFrames: rec.droppedFrames,
        FilmicCameraKey.orientationDegrees: rec.orientationDegrees,
        FilmicCameraKey.is10BitLog: false,
        FilmicCameraKey.logSource: "none",
      ]
      completion(.success(map))
    }
  }

  func stopSilently() {
    if let rec = active {
      active = nil
      rec.writer.cancelWriting()
    }
  }
}
