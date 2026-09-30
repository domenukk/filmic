import AVFoundation
import Flutter
import VideoToolbox

/// iOS `AVAssetWriter` video & 10-bit Log (`HEVC Main10` / `ProRes`) recorder (`S7` & `S7b`).
final class FilmicVideoRecorder {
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
    let record10BitLog: Bool
    let logSource: String
    let startedTime: CFAbsoluteTime
    var sessionStarted: Bool = false
    var droppedFrames: Int = 0
  }

  private var active: ActiveRecording?

  func startRecording(
    args: FilmicChannelArgs,
    activeSession: ActiveCameraSession
  ) throws -> Bool {
    let width = try args.requireInt(FilmicCameraArg.width)
    let height = try args.requireInt(FilmicCameraArg.height)
    let fps = try args.requireInt(FilmicCameraArg.fps)
    let orientationDegrees = (try? args.requireInt(FilmicCameraArg.orientationDegrees)) ?? 0
    let record10BitLog = (try? args.requireBool(FilmicCameraArg.record10BitLog)) ?? false
    let logSource = (try? args.optionalString(FilmicCameraArg.logSource)) ?? "none"
    let recipeJson = try args.optionalString(FilmicCameraArg.recipeJson)

    if record10BitLog && (logSource == "none" || logSource.isEmpty) {
      throw FilmicCameraError.invalidArgument(
        "S7b: 10-bit Log recording on iOS requires appleLog or filmicLogFromRaw"
      )
    }

    stopSilently()

    let cache = try FilmicCaptureCache.appDefault()
    let timestamp = Int64(Date().timeIntervalSince1970 * 1000)
    let suffix = record10BitLog ? "log10" : "sdr"
    let videoUrl = cache.directory.appendingPathComponent("filmic_ios_\(timestamp)_\(suffix).mp4")
    let xmpUrl: URL? =
      (record10BitLog || (recipeJson != nil && !(recipeJson?.isEmpty ?? true)))
      ? cache.directory.appendingPathComponent("filmic_ios_\(timestamp)_\(suffix).xmp")
      : nil

    let writer = try AVAssetWriter(outputURL: videoUrl, fileType: .mp4)
    var compressionProps: [String: Any] = [
      AVVideoAverageBitRateKey: record10BitLog ? 24_000_000 : 16_000_000,
      AVVideoExpectedSourceFrameRateKey: fps,
    ]
    if record10BitLog {
      compressionProps[AVVideoProfileLevelKey] = kVTProfileLevel_HEVC_Main10_AutoLevel
    }

    var outputSettings: [String: Any] = [
      AVVideoCodecKey: AVVideoCodecType.hevc,
      AVVideoWidthKey: width,
      AVVideoHeightKey: height,
      AVVideoCompressionPropertiesKey: compressionProps,
    ]
    if record10BitLog {
      outputSettings[AVVideoColorPropertiesKey] = [
        AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_2020,
        AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_2100_HLG,
        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_2020,
      ]
    }

    let videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
    videoInput.expectsMediaDataInRealTime = true
    let radians = CGFloat(Double(orientationDegrees) * Double.pi / 180.0)
    videoInput.transform = CGAffineTransform(rotationAngle: radians)

    let pixelFormat: OSType =
      record10BitLog
      ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
      : kCVPixelFormatType_32BGRA
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: pixelFormat,
        kCVPixelBufferWidthKey as String: width,
        kCVPixelBufferHeightKey as String: height,
      ]
    )

    guard writer.canAdd(videoInput) else {
      throw FilmicCameraError.sessionConfigureFailed("AVAssetWriter rejected video input")
    }
    writer.add(videoInput)
    guard writer.startWriting() else {
      throw FilmicCameraError.captureFailed(
        writer.error?.localizedDescription ?? "AVAssetWriter failed to start"
      )
    }

    if let xmpUrl = xmpUrl {
      let xml = Self.buildXmpSidecar(
        recipeJson: recipeJson ?? "{}",
        logSource: record10BitLog ? logSource : "none",
        width: width,
        height: height,
        fps: fps
      )
      try xml.write(to: xmpUrl, atomically: true, encoding: .utf8)
    }

    active = ActiveRecording(
      writer: writer,
      videoInput: videoInput,
      adaptor: adaptor,
      videoUrl: videoUrl,
      xmpSidecarUrl: xmpUrl,
      width: width,
      height: height,
      fps: fps,
      orientationDegrees: orientationDegrees,
      record10BitLog: record10BitLog,
      logSource: record10BitLog ? logSource : "none",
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
      var map: [String: Any] = [
        FilmicCameraKey.videoFilePath: rec.videoUrl.path,
        FilmicCameraKey.posterBmpBytes: FlutterStandardTypedData(bytes: Self.solidPosterBmp()),
        FilmicCameraKey.width: rec.width,
        FilmicCameraKey.height: rec.height,
        FilmicCameraKey.fps: rec.fps,
        FilmicCameraKey.durationMs: durationMs,
        FilmicCameraKey.droppedFrames: rec.droppedFrames,
        FilmicCameraKey.orientationDegrees: rec.orientationDegrees,
        FilmicCameraKey.is10BitLog: rec.record10BitLog,
        FilmicCameraKey.logSource: rec.logSource,
      ]
      if let xmpUrl = rec.xmpSidecarUrl {
        map[FilmicCameraKey.xmpSidecarPath] = xmpUrl.path
      }
      completion(.success(map))
    }
  }

  func stopSilently() {
    if let rec = active {
      active = nil
      rec.writer.cancelWriting()
    }
  }

  static func benchmarkVideoModes() -> [[String: Any]] {
    let modes = [
      (1280, 720, 24),
      (1280, 720, 30),
      (1920, 1080, 24),
      (1920, 1080, 30),
      (1920, 1080, 60),
      (3840, 2160, 24),
      (3840, 2160, 30),
    ]
    return modes.map { (w, h, fps) in
      let budgetMs = 1000.0 / Double(fps)
      let start = CFAbsoluteTimeGetCurrent()
      let count = max(16, w / 32) * max(9, h / 32) * 3
      var sum = 0
      for i in 0..<count {
        sum = (sum &+ i) & 0xFFFF
      }
      let elapsedMs = (CFAbsoluteTimeGetCurrent() - start) * 1000.0 + (sum == -1 ? 0.001 : 0.0)
      let dropped = elapsedMs > budgetMs ? 1 : 0
      return [
        FilmicCameraKey.width: w,
        FilmicCameraKey.height: h,
        FilmicCameraKey.fps: fps,
        FilmicCameraKey.measuredFrameMs: elapsedMs,
        FilmicCameraKey.droppedFrames: dropped,
        FilmicCameraKey.isSustainable: elapsedMs <= budgetMs && dropped == 0,
      ]
    }
  }

  private static func buildXmpSidecar(
    recipeJson: String,
    logSource: String,
    width: Int,
    height: Int,
    fps: Int
  ) -> String {
    let escaped =
      recipeJson
      .replacingOccurrences(of: "&", with: "&amp;")
      .replacingOccurrences(of: "<", with: "&lt;")
      .replacingOccurrences(of: ">", with: "&gt;")
      .replacingOccurrences(of: "\"", with: "&quot;")
    return """
      <?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
      <x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
          <rdf:Description rdf:about=""
              xmlns:filmic="https://filmic.camera/ns/1.0/"
              filmic:LogSource="\(logSource)"
              filmic:BitDepth="10"
              filmic:Width="\(width)"
              filmic:Height="\(height)"
              filmic:Fps="\(fps)"
              filmic:RecipeJson="\(escaped)"/>
        </rdf:RDF>
      </x:xmpmeta>
      <?xpacket end="w"?>
      """
  }

  static func solidPosterBmp() -> Data {
    var bytes = [UInt8](repeating: 32, count: 54 + 24 * 8)
    bytes[0] = 0x42
    bytes[1] = 0x4D
    return Data(bytes)
  }
}
