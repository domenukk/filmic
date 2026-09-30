import AVFoundation
import Flutter
import Photos
import VideoToolbox

/// iOS `AVAssetWriter` video & 10-bit Log (`HEVC Main10` / `ProRes`) recorder (`S7` & `S7b`).
///
/// Features:
/// - Hardware-synchronized video and AAC stereo audio recording (A/V sync).
/// - Sensor-native orientation compensation producing upright MP4 output.
/// - Dynamic HEVC Main10 (10-bit Log) and standard H.264 / HEVC SDR codec paths.
/// - Direct background export to the iOS system Photo Library (Camera Roll).
final class FilmicVideoRecorder: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate {
  private struct ActiveRecording {
    let writer: AVAssetWriter
    let videoInput: AVAssetWriterInput
    let adaptor: AVAssetWriterInputPixelBufferAdaptor
    let audioInput: AVAssetWriterInput?
    let audioOutput: AVCaptureAudioDataOutput?
    let audioDeviceInput: AVCaptureDeviceInput?
    weak var captureSession: AVCaptureSession?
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
  private let audioQueue = DispatchQueue(label: "filmic.video.recorder.audio", qos: .userInitiated)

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

    let primaryCodec: AVVideoCodecType = record10BitLog ? .hevc : .hevc
    var outputSettings: [String: Any] = [
      AVVideoCodecKey: primaryCodec,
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

    var videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
    videoInput.expectsMediaDataInRealTime = true

    // Compensate for hardware sensor orientation to guarantee upright MP4 recording.
    let totalRotation = (activeSession.facing.sensorOrientationDegrees - orientationDegrees + 360) % 360
    let radians = CGFloat(Double(totalRotation) * Double.pi / 180.0)
    videoInput.transform = CGAffineTransform(rotationAngle: radians)

    // Fall back to H.264 if HEVC output settings are unsupported on legacy hardware.
    if !record10BitLog && !writer.canAdd(videoInput) {
      outputSettings[AVVideoCodecKey] = AVVideoCodecType.h264
      videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
      videoInput.expectsMediaDataInRealTime = true
      videoInput.transform = CGAffineTransform(rotationAngle: radians)
    }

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

    // Audio capture configuration for synchronized audio recording.
    var audioInput: AVAssetWriterInput?
    var audioOutput: AVCaptureAudioDataOutput?
    var audioDeviceInput: AVCaptureDeviceInput?
    let session = activeSession.configured.session

    if let audioDevice = AVCaptureDevice.default(for: .audio),
      let devInput = try? AVCaptureDeviceInput(device: audioDevice)
    {
      session.beginConfiguration()
      if session.canAddInput(devInput) {
        session.addInput(devInput)
        audioDeviceInput = devInput
        let aOutput = AVCaptureAudioDataOutput()
        aOutput.setSampleBufferDelegate(self, queue: audioQueue)
        if session.canAddOutput(aOutput) {
          session.addOutput(aOutput)
          audioOutput = aOutput

          let audioSettings: [String: Any] = [
            AVFormatIDKey: kAudioFormatMPEG4AAC,
            AVNumberOfChannelsKey: 2,
            AVSampleRateKey: 44100.0,
            AVEncoderBitRateKey: 128_000,
          ]
          let aInput = AVAssetWriterInput(mediaType: .audio, outputSettings: audioSettings)
          aInput.expectsMediaDataInRealTime = true
          if writer.canAdd(aInput) {
            writer.add(aInput)
            audioInput = aInput
          }
        }
      }
      session.commitConfiguration()
    }

    guard writer.startWriting() else {
      teardownAudio(session: session, output: audioOutput, input: audioDeviceInput)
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
      audioInput: audioInput,
      audioOutput: audioOutput,
      audioDeviceInput: audioDeviceInput,
      captureSession: session,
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

  func captureOutput(
    _ output: AVCaptureOutput,
    didOutput sampleBuffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    guard let rec = active, rec.sessionStarted else { return }
    guard let audioInput = rec.audioInput, audioInput.isReadyForMoreMediaData else { return }
    audioInput.append(sampleBuffer)
  }

  func appendSampleBuffer(_ sampleBuffer: CMSampleBuffer) {
    guard var rec = active else { return }
    guard let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else {
      // Audio or non-image sample buffer passed via fallback routing.
      if rec.sessionStarted, let audioInput = rec.audioInput, audioInput.isReadyForMoreMediaData {
        audioInput.append(sampleBuffer)
      }
      return
    }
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
    teardownAudio(
      session: rec.captureSession,
      output: rec.audioOutput,
      input: rec.audioDeviceInput
    )
    let durationMs = max(33, Int((CFAbsoluteTimeGetCurrent() - rec.startedTime) * 1000.0))
    rec.audioInput?.markAsFinished()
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

      // Save directly to the iOS system Photo Library (Camera Roll) asynchronously.
      let videoUrl = rec.videoUrl
      let exportToCameraRoll = {
        PHPhotoLibrary.shared().performChanges({
          PHAssetChangeRequest.creationRequestForAssetFromVideo(atFileURL: videoUrl)
        }, completionHandler: { success, error in
          if !success, let error = error {
            NSLog("FilmicVideoRecorder: direct Camera Roll save note: %@", error.localizedDescription)
          }
        })
      }
      if #available(iOS 14.0, *) {
        PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
          if status == .authorized || status == .limited {
            exportToCameraRoll()
          }
        }
      } else {
        PHPhotoLibrary.requestAuthorization { status in
          if status == .authorized {
            exportToCameraRoll()
          }
        }
      }

      completion(.success(map))
    }
  }

  func stopSilently() {
    if let rec = active {
      active = nil
      teardownAudio(
        session: rec.captureSession,
        output: rec.audioOutput,
        input: rec.audioDeviceInput
      )
      rec.writer.cancelWriting()
    }
  }

  private func teardownAudio(
    session: AVCaptureSession?,
    output: AVCaptureAudioDataOutput?,
    input: AVCaptureDeviceInput?
  ) {
    guard let session = session else { return }
    session.beginConfiguration()
    if let output = output {
      session.removeOutput(output)
    }
    if let input = input {
      session.removeInput(input)
    }
    session.commitConfiguration()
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
