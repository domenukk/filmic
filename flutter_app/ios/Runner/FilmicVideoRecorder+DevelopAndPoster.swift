import AVFoundation
import CoreImage
import Flutter

extension FilmicVideoRecorder {
  private static let defaultDevelopClipWidth = 320
  private static let defaultDevelopClipHeight = 180
  private static let defaultDevelopClipFps = 24
  private static let defaultDevelopClipDurationMs = 1_000
  private static let defaultDevelopClipFrameCount = 12
  private static let minRecordedDurationMs = 42
  private static let maxExtractedPosterEdge = 640.0
  private static let maxExtractedPosterEdgeInt = 640
  private static let defaultExtractedPosterWidth = 640
  private static let defaultExtractedPosterHeight = 360
  private static let rgbaChannels = 4
  private static let bitsPerComponent = 8

  static func benchmarkVideoModes(activeDevice: AVCaptureDevice? = nil) -> [[String: Any]] {
    let presets = Set(AVAssetExportSession.allExportPresets())
    let hasHighest = presets.contains(AVAssetExportPresetHighestQuality)
    let canExport4k = presets.contains(AVAssetExportPreset3840x2160) || hasHighest
    let canExport1080p = presets.contains(AVAssetExportPreset1920x1080) || hasHighest
    let canExport720p = presets.contains(AVAssetExportPreset1280x720) || hasHighest

    var hardwareFormats: [(width: Int, height: Int, maxFps: Int)] = []
    if let dev = activeDevice {
      for fmt in dev.formats {
        let dims = CMVideoFormatDescriptionGetDimensions(fmt.formatDescription)
        let maxFps = Int((fmt.videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0.0).rounded())
        if dims.width > 0 && dims.height > 0 && maxFps > 0 {
          hardwareFormats.append((Int(dims.width), Int(dims.height), maxFps))
        }
      }
    }
    return FilmicRustBridge.planAndBenchmarkVideoModes(
      hardwareFormats: hardwareFormats,
      canExport4k: canExport4k,
      canExport1080p: canExport1080p,
      canExport720p: canExport720p
    )
  }

  private struct SourceClipMetadata {
    let asset: AVURLAsset?
    let width: Int
    let height: Int
    let fps: Int
    let durationMs: Int
    let frameCount: Int
    let hasVideoTrack: Bool
  }

  private static func inspectSourceClipMetadata(sourceUrl: URL) -> SourceClipMetadata {
    var width = defaultDevelopClipWidth
    var height = defaultDevelopClipHeight
    var fps = defaultDevelopClipFps
    var durationMs = defaultDevelopClipDurationMs
    var frameCount = defaultDevelopClipFrameCount
    var hasVideoTrack = false
    var loadedAsset: AVURLAsset?

    if FileManager.default.fileExists(atPath: sourceUrl.path) {
      let asset = AVURLAsset(url: sourceUrl)
      loadedAsset = asset
      let durationSec = CMTimeGetSeconds(asset.duration)
      if durationSec.isFinite && durationSec > 0.0 {
        durationMs = max(minRecordedDurationMs, Int((durationSec * millisPerSecond).rounded()))
      }
      if let track = asset.tracks(withMediaType: .video).first {
        hasVideoTrack = true
        let naturalSize = track.naturalSize.applying(track.preferredTransform)
        let w = Int(abs(naturalSize.width).rounded())
        let h = Int(abs(naturalSize.height).rounded())
        if w > 0 && h > 0 {
          width = w
          height = h
        }
        if track.nominalFrameRate > 0 {
          fps = max(1, Int(track.nominalFrameRate.rounded()))
        }
      } else if let data = try? Data(contentsOf: sourceUrl),
        let parsed = FilmicRustBridge.parseSyntheticMp4Header(data: data)
      {
        width = parsed.width
        height = parsed.height
        fps = parsed.fps
        durationMs = max(minRecordedDurationMs, parsed.durationMs)
      }
      frameCount = max(1, Int((Double(durationMs) / millisPerSecond * Double(fps)).rounded()))
    }
    return SourceClipMetadata(
      asset: loadedAsset,
      width: width,
      height: height,
      fps: fps,
      durationMs: durationMs,
      frameCount: frameCount,
      hasVideoTrack: hasVideoTrack
    )
  }

  private static func extractAndGradeFallbackPosterBmp(
    asset: AVURLAsset?,
    recipeJson: String,
    logSource: String
  ) -> Data {
    var posterW = defaultDevelopClipWidth
    var posterH = defaultDevelopClipHeight
    var posterRgb: [UInt8]?
    if let asset = asset {
      let generator = AVAssetImageGenerator(asset: asset)
      generator.appliesPreferredTrackTransform = true
      if let cgImage = try? generator.copyCGImage(at: .zero, actualTime: nil),
        let extracted = extractRgbBytes(from: cgImage, targetWidth: &posterW, targetHeight: &posterH)
      {
        posterRgb = extracted
      }
    }
    var resolvedRgb = posterRgb ?? FilmicRustBridge.fillSyntheticSceneRgb(width: posterW, height: posterH)
    FilmicRustBridge.gradeRgbWithRecipeJson(
      &resolvedRgb,
      width: posterW,
      height: posterH,
      recipeJson: recipeJson,
      isHlg: logSource == LogSourceWire.hlg10.rawValue
    )
    return encodeRgbToBmp(rgb: resolvedRgb, width: posterW, height: posterH)
  }

  static func developLogClip(
    sourceClipPath: String,
    outputClipPath: String,
    recipeJson: String,
    logSource: String
  ) throws -> [String: Any] {
    guard !sourceClipPath.isEmpty, !outputClipPath.isEmpty else {
      throw FilmicCameraError.invalidArgument(
        "developLogVideoClip requires non-empty sourceClipPath and outputClipPath"
      )
    }
    let sourceUrl = FilmicCaptureCache.resolveSandboxUrl(URL(fileURLWithPath: sourceClipPath))
    let outputUrl = FilmicCaptureCache.resolveSandboxUrl(URL(fileURLWithPath: outputClipPath))
    guard sourceUrl.standardizedFileURL != outputUrl.standardizedFileURL else {
      throw FilmicCameraError.invalidArgument(
        "outputClipPath must not overwrite the original Log negative"
      )
    }
    guard FileManager.default.fileExists(atPath: sourceUrl.path) else {
      throw FilmicCameraError.invalidArgument("Source clip does not exist: \(sourceClipPath)")
    }
    let parentDir = outputUrl.deletingLastPathComponent()
    try FileManager.default.createDirectory(at: parentDir, withIntermediateDirectories: true)
    try FilmicStorageGuard.ensureDevelopSpace(in: parentDir, sourceUrl: sourceUrl)

    let inspected = inspectSourceClipMetadata(sourceUrl: sourceUrl)
    guard inspected.hasVideoTrack else {
      throw FilmicCameraError.captureFailed(
        "Source clip contains no decodable video track: \(sourceUrl.lastPathComponent)"
      )
    }
    let developed: FilmicVideoDeveloper.Result
    do {
      developed = try FilmicVideoDeveloper.develop(
        sourceUrl: sourceUrl,
        outputUrl: outputUrl,
        recipeJson: recipeJson,
        logSource: logSource
      )
    } catch {
      Self.removeItemIfExists(at: outputUrl)
      throw FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)
    }
    let outputSize =
      ((try? FileManager.default.attributesOfItem(atPath: outputUrl.path))?[.size] as? NSNumber)?
      .int64Value ?? 0
    guard developed.frames > 0, FileManager.default.fileExists(atPath: outputUrl.path), outputSize > 0
    else {
      Self.removeItemIfExists(at: outputUrl)
      throw FilmicCameraError.captureFailed(
        "Video development produced no output frames for \(sourceUrl.lastPathComponent)"
      )
    }
    let frameCount = developed.frames
    let developedPosterBmp = (developed.posterBmp?.isEmpty == false) ? developed.posterBmp : nil

    let posterBmp =
      developedPosterBmp
      ?? extractAndGradeFallbackPosterBmp(
        asset: inspected.asset,
        recipeJson: recipeJson,
        logSource: logSource
      )
    let developedOutputMeta = inspectSourceClipMetadata(sourceUrl: outputUrl)
    let outputDurationMs =
      developedOutputMeta.hasVideoTrack ? developedOutputMeta.durationMs : inspected.durationMs
    let typedBmp = FlutterStandardTypedData(bytes: posterBmp)
    return [
      FilmicCameraKey.videoFilePath: outputUrl.path,
      FilmicCameraKey.posterBmpBytes: typedBmp,
      FilmicCameraKey.developedFrames: frameCount,
      FilmicCameraKey.durationMs: outputDurationMs,
      FilmicCameraKey.width: inspected.width,
      FilmicCameraKey.height: inspected.height,
      FilmicCameraKey.fps: inspected.fps,
      FilmicCameraKey.droppedFrames: 0,
      FilmicCameraKey.orientationDegrees: 0,
      FilmicCameraKey.is10BitLog: false,
      FilmicCameraKey.logSource: LogSourceWire.none.rawValue,
    ]
  }

  private static func extractRgbBytes(
    from cgImage: CGImage,
    targetWidth: inout Int,
    targetHeight: inout Int
  ) -> [UInt8]? {
    let srcW = max(1, cgImage.width)
    let srcH = max(1, cgImage.height)
    let (w, h) = FilmicRustBridge.fitDimensionsWithin(
      srcWidth: srcW,
      srcHeight: srcH,
      maxWidth: Self.maxExtractedPosterEdgeInt,
      maxHeight: Self.maxExtractedPosterEdgeInt
    )
    var rgba = [UInt8](repeating: 0, count: w * h * Self.rgbaChannels)
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    let rendered = rgba.withUnsafeMutableBytes { ptr -> Bool in
      guard let base = ptr.baseAddress,
        let ctx = CGContext(
          data: base,
          width: w,
          height: h,
          bitsPerComponent: Self.bitsPerComponent,
          bytesPerRow: w * Self.rgbaChannels,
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
    targetWidth = w
    targetHeight = h
    return FilmicRustBridge.unpackRgbaToRgb(rgba: rgba, width: w, height: h)
  }

  static func encodeRgbToBmp(rgb: [UInt8], width: Int, height: Int) -> Data {
    FilmicRustBridge.encodeRgbToBmp(rgb: rgb, width: width, height: height)
  }

  /// Poster of a finished recording: the first non-black frame among a few timestamps
  /// (`FilmicPosterQuality`), then the first rendered frame (first for Log clips:
  /// `preferFallback`), never a synthetic black image. A genuinely dark clip yields its own
  /// (dark) first frame. Empty only when nothing decodes.
  static func extractPosterBmp(
    from videoUrl: URL,
    fallbackBuffer: CVPixelBuffer?,
    preferFallback: Bool,
    context: CIContext
  ) -> Data {
    let asset = AVURLAsset(url: videoUrl)
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.requestedTimeToleranceBefore = posterTimeTolerance
    generator.requestedTimeToleranceAfter = posterTimeTolerance
    generator.maximumSize = CGSize(
      width: Self.maxExtractedPosterEdge,
      height: Self.maxExtractedPosterEdge
    )
    typealias Poster = (rgb: [UInt8], width: Int, height: Int)
    func poster(from cgImage: CGImage?) -> Poster? {
      guard let cgImage = cgImage else { return nil }
      var width = Self.defaultExtractedPosterWidth
      var height = Self.defaultExtractedPosterHeight
      guard let rgb = extractRgbBytes(from: cgImage, targetWidth: &width, targetHeight: &height)
      else { return nil }
      return (rgb, width, height)
    }
    var candidates: [() -> Poster?] = FilmicPosterQuality.candidateTimes(
      durationSeconds: CMTimeGetSeconds(asset.duration)
    ).map { seconds in
      {
        let time = CMTime(seconds: seconds, preferredTimescale: Self.posterTimescale)
        return poster(from: try? generator.copyCGImage(at: time, actualTime: nil))
      }
    }
    if let buffer = fallbackBuffer {
      let fallback: () -> Poster? = {
        let image = CIImage(cvPixelBuffer: buffer)
        return poster(from: context.createCGImage(image, from: image.extent))
      }
      // A Log clip decodes flat; its display-mapped first frame is the better poster.
      if preferFallback {
        candidates.insert(fallback, at: 0)
      } else {
        candidates.append(fallback)
      }
    }
    guard
      let chosen = FilmicPosterQuality.pick(
        candidates,
        isMostlyBlack: { candidate in
          FilmicPosterQuality.isMostlyBlack(
            rgb: candidate.rgb, width: candidate.width, height: candidate.height)
        })
    else {
      NSLog("FilmicVideoRecorder: no decodable poster frame in %@", videoUrl.path)
      return Data()
    }
    return encodeRgbToBmp(rgb: chosen.rgb, width: chosen.width, height: chosen.height)
  }
}
