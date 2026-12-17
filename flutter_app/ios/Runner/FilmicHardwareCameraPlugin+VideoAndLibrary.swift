import AVFoundation
import CoreGraphics
import Flutter

extension FilmicHardwareCameraPlugin {
  func handleStartVideoRecording(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    let parsedArgs: FilmicChannelArgs
    let enableAudio: Bool
    let locationMetadata: FilmicVideoLocationMetadata?
    do {
      parsedArgs = try FilmicChannelArgs(arguments, method: method)
      enableAudio = (try parsedArgs.optionalBool(FilmicCameraArg.enableAudio)) ?? true
      locationMetadata = FilmicVideoLocationMetadata(
        latitudeDeg: try parsedArgs.optionalDouble(FilmicCameraArg.gpsLatitude),
        longitudeDeg: try parsedArgs.optionalDouble(FilmicCameraArg.gpsLongitude),
        altitudeM: try parsedArgs.optionalDouble(FilmicCameraArg.gpsAltitude)
      )
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      return
    }
    let startOnSession = {
      self.runOnSession(result, fallback: FilmicCameraError.captureFailed) {
        let active = try self.requireActiveSession()
        try self.enterClipScopedLogModeIfNeeded(parsedArgs, active: active)
        active.setVideoRecordingActive(true)
        self.videoRecorder.setFrontCamera(active.facing == .front)
        self.videoRecorder.setCropFactor(self.previewStore.currentSoftwareCropFactor)
        do {
          return try self.videoRecorder.startRecording(
            args: parsedArgs,
            activeSession: active,
            locationOverride: locationMetadata
          )
        } catch {
          active.setVideoRecordingActive(false)
          self.leaveClipScopedLogMode()
          throw error
        }
      }
    }
    // Honor `enableAudio == false` strictly: never request microphone permission when muted.
    if enableAudio {
      FilmicCameraPermission.whenMicrophoneDecided(startOnSession)
    } else {
      startOnSession()
    }
  }

  func handleStopVideoRecording(result: @escaping FlutterResult) {
    sessionQueue.async {
      self.videoRecorder.stopRecording { outcome in
        self.sessionQueue.async {
          self.active?.setVideoRecordingActive(false)
          self.leaveClipScopedLogMode()
        }
        switch outcome {
        case .success(let map):
          self.reply(result, map)
        case .failure(let error):
          self.reply(result, error.flutterError)
        }
      }
    }
  }

  func developLogClipFromArgs(
    _ arguments: Any?,
    method: FilmicCameraMethod
  ) throws -> [String: Any] {
    let args = try FilmicChannelArgs(arguments, method: method)
    let sourceClipPath = try args.requireString(FilmicCameraArg.sourceClipPath)
    let outputClipPath = try args.requireString(FilmicCameraArg.outputClipPath)
    let rawRecipeJson = (try args.optionalString(FilmicCameraArg.recipeJson)) ?? "{}"
    let recipeJson = FilmicRecipeStockFallback.ensureFilmStock(
      rawRecipeJson,
      stockId: try args.optionalString(FilmicCameraArg.stockId)
    )
    let logSource =
      (try args.optionalString(FilmicCameraArg.logSource)) ?? LogSourceWire.appleLog.rawValue
    return try FilmicVideoRecorder.developLogClip(
      sourceClipPath: sourceClipPath,
      outputClipPath: outputClipPath,
      recipeJson: recipeJson,
      logSource: logSource
    )
  }

  /// Extracts evenly spaced downscaled 24-bit BMP scrub frames from `videoPath` on `videoDevelopQueue`.
  func extractVideoScrubFramesFromArgs(
    _ arguments: Any?,
    method: FilmicCameraMethod
  ) throws -> [String: Any] {
    let args = try FilmicChannelArgs(arguments, method: method)
    let rawPath = try args.requireString(FilmicCameraArg.videoPath)
    let clipUrl = try Self.validatedVideoScrubUrl(rawPath: rawPath, method: method)
    let requestedCount =
      (try args.optionalInt(FilmicCameraArg.frameCount))
      ?? FilmicCaptureConstants.defaultScrubFrameCount
    let targetCount = min(
      max(requestedCount, FilmicCaptureConstants.minScrubFrameCount),
      FilmicCaptureConstants.maxScrubFrameCount
    )
    let requestedMaxEdge =
      (try args.optionalInt(FilmicCameraArg.maxEdge)) ?? FilmicCaptureConstants.defaultScrubMaxEdge
    let clampedMaxEdge = min(
      max(requestedMaxEdge, FilmicCaptureConstants.minScrubMaxEdge),
      FilmicCaptureConstants.maxScrubMaxEdge
    )
    let (generator, durationMs) = try Self.makeScrubImageGenerator(
      for: clipUrl,
      maxEdge: clampedMaxEdge,
      toleranceMs: FilmicCaptureConstants.scrubToleranceMs
    )
    var frames: [FlutterStandardTypedData] = []
    frames.reserveCapacity(targetCount)
    var lastDecodeError: Error?
    for idx in 0..<targetCount {
      let timeMs: Int64 =
        (targetCount <= 1 || durationMs <= 0)
        ? 0
        : (durationMs * Int64(idx)) / Int64(targetCount - 1)
      let requestTime = CMTime(value: timeMs, timescale: FilmicCaptureConstants.scrubTimescale)
      autoreleasepool {
        do {
          let cgImage = try generator.copyCGImage(at: requestTime, actualTime: nil)
          if let bmp = Self.encodeScrubCgImageToBmp(cgImage, maxEdge: clampedMaxEdge) {
            frames.append(FlutterStandardTypedData(bytes: bmp))
          }
        } catch {
          lastDecodeError = error
          NSLog(
            "FilmicHardwareCameraPlugin: scrub frame decode failed at %lldms for %@: %@",
            timeMs,
            clipUrl.lastPathComponent,
            error.localizedDescription
          )
        }
      }
    }
    if frames.isEmpty {
      let detail = lastDecodeError?.localizedDescription ?? "no decodable video frames"
      throw FilmicCameraError.captureFailed(
        "extractVideoScrubFrames failed for \(clipUrl.lastPathComponent): \(detail)"
      )
    }
    return [FilmicCameraKey.scrubFrameBmps: frames]
  }

  /// Decodes a single downscaled 24-bit BMP frame near `timeMs` from `videoPath` on `videoDevelopQueue`.
  func extractVideoFrameAtMsFromArgs(
    _ arguments: Any?,
    method: FilmicCameraMethod
  ) throws -> [String: Any] {
    let args = try FilmicChannelArgs(arguments, method: method)
    let rawPath = try args.requireString(FilmicCameraArg.videoPath)
    let clipUrl = try Self.validatedVideoScrubUrl(rawPath: rawPath, method: method)
    let rawTimeMs = (try args.optionalInt64(FilmicCameraArg.timeMs)) ?? 0
    let requestedMaxEdge =
      (try args.optionalInt(FilmicCameraArg.maxEdge))
      ?? FilmicCaptureConstants.defaultSingleFrameMaxEdge
    let clampedMaxEdge = min(
      max(requestedMaxEdge, FilmicCaptureConstants.minScrubMaxEdge),
      FilmicCaptureConstants.maxScrubMaxEdge
    )
    let exactFrame = (try args.optionalBool(FilmicCameraArg.exactFrame)) ?? true
    let (generator, durationMs) = try Self.makeScrubImageGenerator(
      for: clipUrl,
      maxEdge: clampedMaxEdge,
      toleranceMs: exactFrame ? 0 : FilmicCaptureConstants.scrubToleranceMs
    )
    let clampedMs = durationMs > 0 ? min(max(rawTimeMs, 0), durationMs) : max(rawTimeMs, 0)
    let requestTime = CMTime(value: clampedMs, timescale: FilmicCaptureConstants.scrubTimescale)
    let bmpData: Data = try autoreleasepool {
      let cgImage: CGImage
      do {
        cgImage = try generator.copyCGImage(at: requestTime, actualTime: nil)
      } catch {
        NSLog(
          "FilmicHardwareCameraPlugin: exact frame decode at %lldms fell back to tolerant seek (%@)",
          clampedMs,
          error.localizedDescription
        )
        let tolerance = CMTime(
          value: FilmicCaptureConstants.scrubToleranceMs,
          timescale: FilmicCaptureConstants.scrubTimescale
        )
        generator.requestedTimeToleranceBefore = tolerance
        generator.requestedTimeToleranceAfter = tolerance
        cgImage = try generator.copyCGImage(at: requestTime, actualTime: nil)
      }
      guard let encoded = Self.encodeScrubCgImageToBmp(cgImage, maxEdge: clampedMaxEdge) else {
        throw FilmicCameraError.captureFailed(
          "extractVideoFrameAtMs: BMP encode failed for \(clipUrl.lastPathComponent)"
        )
      }
      return encoded
    }
    return [FilmicCameraKey.frameBmpBytes: FlutterStandardTypedData(bytes: bmpData)]
  }

  private static let defaultInspectVideoFps = 30
  private static let inspectPosterMaxEdge = 640
  private static let inspectPosterCandidateTimesMs: [Int64] = [0, 100, 500]
  private static let uprightOrientationDegrees = 0

  /// Inspects a recorded or interrupted fragmented `.mov`/`.mp4` clip on disk for crash-recovery
  /// adoption, returning `[valid: false]` when missing, empty, or containing zero decodable video.
  func inspectVideoClipFromArgs(
    _ arguments: Any?,
    method: FilmicCameraMethod
  ) throws -> [String: Any] {
    let args = try FilmicChannelArgs(arguments, method: method)
    let rawPath = try args.requireString(FilmicCameraArg.videoPath)
    let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else {
      return [FilmicCameraKey.valid: false]
    }
    let resolved = FilmicCaptureCache.resolveSandboxUrl(URL(fileURLWithPath: trimmed))
    var isDirectory: ObjCBool = false
    guard FileManager.default.fileExists(atPath: resolved.path, isDirectory: &isDirectory),
      !isDirectory.boolValue
    else {
      return [FilmicCameraKey.valid: false]
    }
    let fileSize: Int64
    do {
      let attrs = try FileManager.default.attributesOfItem(atPath: resolved.path)
      fileSize = (attrs[.size] as? NSNumber)?.int64Value ?? 0
    } catch {
      NSLog(
        "FilmicHardwareCameraPlugin: inspectVideoClip stat failed for %@: %@",
        resolved.lastPathComponent,
        error.localizedDescription
      )
      return [FilmicCameraKey.valid: false]
    }
    guard fileSize > 0 else {
      return [FilmicCameraKey.valid: false]
    }
    let asset = AVURLAsset(url: resolved)
    guard let track = asset.tracks(withMediaType: .video).first else {
      return [FilmicCameraKey.valid: false]
    }
    let assetSec = CMTimeGetSeconds(asset.duration)
    let trackSec = CMTimeGetSeconds(track.timeRange.duration)
    let durationSec = (assetSec.isFinite && assetSec > 0.0) ? assetSec : trackSec
    guard durationSec.isFinite, durationSec > 0.0 else {
      return [FilmicCameraKey.valid: false]
    }
    let durationMs = Int((durationSec * Double(FilmicCaptureConstants.scrubTimescale)).rounded())
    guard durationMs > 0 else {
      return [FilmicCameraKey.valid: false]
    }
    let transformedSize = track.naturalSize.applying(track.preferredTransform)
    let width = Int(abs(transformedSize.width).rounded())
    let height = Int(abs(transformedSize.height).rounded())
    guard width > 0, height > 0 else {
      return [FilmicCameraKey.valid: false]
    }
    let fps = track.nominalFrameRate > 0
      ? max(1, Int(track.nominalFrameRate.rounded()))
      : Self.defaultInspectVideoFps
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(
      width: CGFloat(Self.inspectPosterMaxEdge),
      height: CGFloat(Self.inspectPosterMaxEdge)
    )
    let tolerance = CMTime(
      value: FilmicCaptureConstants.scrubToleranceMs,
      timescale: FilmicCaptureConstants.scrubTimescale
    )
    generator.requestedTimeToleranceBefore = tolerance
    generator.requestedTimeToleranceAfter = tolerance
    var posterBmp = Data()
    for candidateMs in Self.inspectPosterCandidateTimesMs where candidateMs == 0 || Int(candidateMs) <= durationMs {
      let requestTime = CMTime(value: candidateMs, timescale: FilmicCaptureConstants.scrubTimescale)
      let decoded: Data? = autoreleasepool {
        do {
          let cgImage = try generator.copyCGImage(at: requestTime, actualTime: nil)
          return Self.encodeScrubCgImageToBmp(cgImage, maxEdge: Self.inspectPosterMaxEdge)
        } catch {
          NSLog(
            "FilmicHardwareCameraPlugin: inspectVideoClip poster decode at %lldms skipped for %@: %@",
            candidateMs,
            resolved.lastPathComponent,
            error.localizedDescription
          )
          return nil
        }
      }
      if let bmp = decoded, !bmp.isEmpty {
        posterBmp = bmp
        break
      }
    }
    let detectedTransfer = FilmicVideoDeveloper.resolveTrackTransfer(track: track, requested: .hlg10)
    let is10BitLog = detectedTransfer != .sdr
    let logSourceWire: String
    switch detectedTransfer {
    case .appleLog:
      logSourceWire = LogSourceWire.appleLog.rawValue
    case .hlg10:
      logSourceWire = LogSourceWire.hlg10.rawValue
    case .acesCct:
      logSourceWire = LogSourceWire.filmicLogFromRaw.rawValue
    case .sdr:
      logSourceWire = LogSourceWire.none.rawValue
    }
    return [
      FilmicCameraKey.valid: true,
      FilmicCameraKey.width: width,
      FilmicCameraKey.height: height,
      FilmicCameraKey.fps: fps,
      FilmicCameraKey.durationMs: durationMs,
      FilmicCameraKey.orientationDegrees: Self.uprightOrientationDegrees,
      FilmicCameraKey.posterBmpBytes: FlutterStandardTypedData(bytes: posterBmp),
      FilmicCameraKey.is10BitLog: is10BitLog,
      FilmicCameraKey.logSource: logSourceWire,
    ]
  }

  private static func validatedVideoScrubUrl(
    rawPath: String,
    method: FilmicCameraMethod
  ) throws -> URL {
    let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else {
      throw FilmicCameraError.invalidArgument(
        "\(method.rawValue): '\(FilmicCameraArg.videoPath)' must not be empty"
      )
    }
    let resolved = FilmicCaptureCache.resolveSandboxUrl(URL(fileURLWithPath: trimmed))
    var isDirectory: ObjCBool = false
    guard FileManager.default.fileExists(atPath: resolved.path, isDirectory: &isDirectory),
      !isDirectory.boolValue
    else {
      throw FilmicCameraError.invalidArgument("Video clip does not exist: \(trimmed)")
    }
    let fileSize =
      ((try? FileManager.default.attributesOfItem(atPath: resolved.path))?[.size] as? NSNumber)?
      .int64Value ?? 0
    guard fileSize > 0 else {
      throw FilmicCameraError.invalidArgument("Video clip is empty: \(trimmed)")
    }
    return resolved
  }

  private static func makeScrubImageGenerator(
    for clipUrl: URL,
    maxEdge: Int,
    toleranceMs: Int64
  ) throws -> (generator: AVAssetImageGenerator, durationMs: Int64) {
    let asset = AVURLAsset(url: clipUrl)
    guard !asset.tracks(withMediaType: .video).isEmpty else {
      throw FilmicCameraError.captureFailed(
        "Video clip contains no decodable video track: \(clipUrl.lastPathComponent)"
      )
    }
    let durationSec = CMTimeGetSeconds(asset.duration)
    let durationMs: Int64 =
      (durationSec.isFinite && durationSec > 0.0)
      ? Int64((durationSec * Double(FilmicCaptureConstants.scrubTimescale)).rounded())
      : 0
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(width: CGFloat(maxEdge), height: CGFloat(maxEdge))
    let tolerance = CMTime(value: toleranceMs, timescale: FilmicCaptureConstants.scrubTimescale)
    generator.requestedTimeToleranceBefore = tolerance
    generator.requestedTimeToleranceAfter = tolerance
    return (generator, durationMs)
  }

  private static func encodeScrubCgImageToBmp(_ cgImage: CGImage, maxEdge: Int) -> Data? {
    let srcW = max(1, cgImage.width)
    let srcH = max(1, cgImage.height)
    let (w, h) = FilmicRustBridge.fitDimensionsWithin(
      srcWidth: srcW,
      srcHeight: srcH,
      maxWidth: maxEdge,
      maxHeight: maxEdge
    )
    let bytesPerRow = w * FilmicCaptureConstants.rgbaChannels
    var rgba = [UInt8](repeating: 0, count: h * bytesPerRow)
    let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
    let rendered = rgba.withUnsafeMutableBytes { ptr -> Bool in
      guard let base = ptr.baseAddress,
        let ctx = CGContext(
          data: base,
          width: w,
          height: h,
          bitsPerComponent: FilmicCaptureConstants.bitsPerComponent,
          bytesPerRow: bytesPerRow,
          space: colorSpace,
          bitmapInfo: bitmapInfo
        )
      else {
        return false
      }
      ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: w, height: h))
      return true
    }
    guard rendered else { return nil }
    let rgb = FilmicRustBridge.unpackRgbaToRgb(rgba: rgba, width: w, height: h)
    let bmp = FilmicRustBridge.encodeRgbToBmp(rgb: rgb, width: w, height: h)
    return bmp.isEmpty ? nil : bmp
  }

  /// `configureVideoMode`: Apple Log video (`record10BitLog`) or the photo configuration.
  /// Returns the camera's capabilities (camera switches are unavailable while recording Log).
  func configureVideoMode(_ args: FilmicChannelArgs) throws -> [String: Any] {
    guard !videoRecorder.isRecording else {
      throw FilmicCameraError.invalidArgument("The video mode cannot change while a clip records")
    }
    let wantsLog = try args.optionalBool(FilmicCameraArg.record10BitLog) ?? false
    videoModeRequest =
      wantsLog
      ? FilmicVideoModeRequest(
        width: try args.requireInt(FilmicCameraArg.width),
        height: try args.requireInt(FilmicCameraArg.height),
        fps: try args.requireInt(FilmicCameraArg.fps))
      : nil
    let active = try requireActiveSession()
    clipScopedLogMode = false
    _ = try active.configureVideoMode(appleLog: videoModeRequest)
    let requestedStabilization = try args.optionalString(FilmicCameraArg.videoStabilizationMode)
    let requestedExposureNs = try args.optionalInt64(FilmicCameraArg.exposureTimeNs)
    let lock180Shutter = (try args.optionalBool(FilmicCameraArg.lock180ShutterAngle)) ?? false
    if wantsLog {
      active.clearSdrVideoControls()
      if requestedStabilization != nil || lock180Shutter || (requestedExposureNs ?? 0) > 0 {
        let stabilization = FilmicVideoStabilizationWire(
          wireOrDefault: requestedStabilization,
          fallback: .off
        )
        active.applyAppleLogRecordingControls(
          stabilizationMode: stabilization,
          lock180ShutterAngle: lock180Shutter,
          lockedExposureTimeNs: requestedExposureNs
        )
      }
      FilmicVideoRecorder.prewarmCodecsIfNeeded()
    } else {
      if requestedStabilization != nil || lock180Shutter || (requestedExposureNs ?? 0) > 0 {
        let sdrFps = (try args.optionalInt(FilmicCameraArg.fps)) ?? FilmicSdrVideoConfig.defaultSdrFps
        let stabilization = FilmicVideoStabilizationWire(
          wireOrDefault: requestedStabilization,
          fallback: .off
        )
        active.applySdrVideoControls(
          FilmicSdrVideoConfig(
            targetFps: sdrFps,
            lock180ShutterAngle: lock180Shutter,
            lockedExposureTimeNs: requestedExposureNs,
            stabilizationMode: stabilization
          )
        )
      } else {
        active.clearSdrVideoControls()
      }
    }
    syncZoomRouting()
    updateTelemetrySnapshot(from: active)
    return try active.capabilities()
  }

  /// A Log clip requested outside video mode (quick video from photo mode) switches the camera
  /// to Apple Log for this clip only; `leaveClipScopedLogMode` restores the requested mode.
  func enterClipScopedLogModeIfNeeded(
    _ args: FilmicChannelArgs, active: ActiveCameraSession
  ) throws {
    let wantsLog = try args.optionalBool(FilmicCameraArg.record10BitLog) ?? false
    let logSource = try args.optionalString(FilmicCameraArg.logSource)
    guard wantsLog, logSource == LogSourceWire.appleLog.rawValue, active.appleLogMode == nil,
      videoModeRequest == nil, FilmicAppleLogMode.isSupported(by: active.device)
    else {
      return
    }
    let request = FilmicVideoModeRequest(
      width: try args.requireInt(FilmicCameraArg.width),
      height: try args.requireInt(FilmicCameraArg.height),
      fps: try args.requireInt(FilmicCameraArg.fps))
    guard try active.configureVideoMode(appleLog: request) else { return }
    clipScopedLogMode = true
    syncZoomRouting()
    waitForAppleLogFrames(timeoutSeconds: Self.logModeFirstFrameTimeoutSeconds)
  }

  func leaveClipScopedLogMode() {
    guard clipScopedLogMode else { return }
    clipScopedLogMode = false
    guard let active = active else { return }
    do {
      _ = try active.configureVideoMode(appleLog: videoModeRequest)
    } catch {
      NSLog(
        "FilmicHardwareCameraPlugin: restoring the photo configuration failed: %@",
        String(describing: error))
    }
    syncZoomRouting()
  }

  /// Waits (bounded) until the camera delivers Apple Log frames after a mode switch, so a Log
  /// clip's REC timer starts with its first recorded frame.
  func waitForAppleLogFrames(timeoutSeconds: TimeInterval) {
    let deadline = Date(timeIntervalSinceNow: timeoutSeconds)
    cameraSwitchFrameCondition.lock()
    defer { cameraSwitchFrameCondition.unlock() }
    while !latestFrameIsAppleLog {
      if !cameraSwitchFrameCondition.wait(until: deadline) {
        NSLog("FilmicHardwareCameraPlugin: no Apple Log frame within %.1fs", timeoutSeconds)
        return
      }
    }
  }

  func saveCaptureToPhotoLibrary(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    let jpegPath: String?
    let basename: String
    let dngPath: String?
    let videoPath: String?
    let replaceJpegUri: String?
    let capturedAtEpochMs: Int64?
    do {
      let args = try FilmicChannelArgs(arguments, method: method)
      jpegPath = try args.optionalString(FilmicCameraArg.jpegPath)
      basename = try args.requireString(FilmicCameraArg.basename)
      dngPath = try args.optionalString(FilmicCameraArg.dngPath)
      videoPath = try args.optionalString(FilmicCameraArg.videoPath)
      replaceJpegUri =
        try args.optionalString(FilmicCameraArg.replacePhotoUri)
        ?? args.optionalString(FilmicCameraArg.replaceJpegUri)
      capturedAtEpochMs = try args.optionalInt64(FilmicCameraArg.capturedAtEpochMs)
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      return
    }
    photoLibraryIoQueue.async {
      FilmicPhotoLibraryWriter.saveToSystemLibrary(
        jpegPath: jpegPath,
        basename: basename,
        dngPath: dngPath,
        videoPath: videoPath,
        replaceJpegUri: replaceJpegUri,
        capturedAtEpochMs: capturedAtEpochMs
      ) { outcome in
        switch outcome {
        case .success(let payload):
          self.reply(result, payload)
        case .failure(let error):
          self.reply(result, error.flutterError)
        }
      }
    }
  }

  func deleteCapturesFromPhotoLibrary(
    arguments: Any?,
    method: FilmicCameraMethod,
    result: @escaping FlutterResult
  ) {
    let uris: [String]
    do {
      let args = try FilmicChannelArgs(arguments, method: method)
      uris = try args.optionalStringArray(FilmicCameraArg.uris)
    } catch {
      reply(result, FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
      return
    }
    photoLibraryIoQueue.async {
      FilmicPhotoLibraryWriter.deleteFromSystemLibrary(uris: uris) { outcome in
        switch outcome {
        case .success(let payload):
          self.reply(result, payload)
        case .failure(let error):
          self.reply(result, error.flutterError)
        }
      }
    }
  }
}
