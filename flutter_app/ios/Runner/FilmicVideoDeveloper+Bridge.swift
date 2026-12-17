import AVFoundation
import CoreFoundation
import CoreGraphics
import CoreMedia
import CoreVideo
import Darwin
import Foundation

#if os(iOS)
  import Flutter
#elseif os(macOS)
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Late-bound entry points of the Rust engine's `VideoDevelopSession` C ABI.
///
/// Symbols resolve from the already-loaded process image (`RTLD_DEFAULT`) or from the
/// bundle-anchored engine binary via `FilmicRustBridge.openAnchoredEngineLibrary`.
final class FilmicRustVideoDevelopBridge {
  typealias Begin = @convention(c) (
    UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int, UInt32, UInt32, UInt32
  ) -> OpaquePointer?
  typealias DevelopBgra = @convention(c) (
    OpaquePointer?, UnsafePointer<UInt8>?, Int, Int, UnsafeMutablePointer<UInt8>?, Int, Int, UInt64
  ) -> Bool
  typealias DevelopP010 = @convention(c) (
    OpaquePointer?, UnsafePointer<UInt8>?, Int, Int, UnsafePointer<UInt8>?, Int, Int,
    UnsafeMutablePointer<UInt8>?, Int, Int, UInt64
  ) -> Bool
  typealias LastError = @convention(c) (OpaquePointer?, UnsafeMutablePointer<UInt8>?, Int) -> Int
  typealias End = @convention(c) (OpaquePointer?) -> Void

  private static let errorBufferBytes = 512
  private static let rtldDefaultHandle = UnsafeMutableRawPointer(bitPattern: -2)
  private static let beginSymbolName = "filmic_video_develop_begin"
  private static let bgraSymbolName = "filmic_video_develop_bgra"
  private static let p010SymbolName = "filmic_video_develop_p010"
  private static let lastErrorSymbolName = "filmic_video_develop_last_error"
  private static let endSymbolName = "filmic_video_develop_end"

  static let shared: FilmicRustVideoDevelopBridge? = FilmicRustVideoDevelopBridge()

  private let beginFn: Begin
  private let bgraFn: DevelopBgra
  private let p010Fn: DevelopP010
  private let lastErrorFn: LastError
  private let endFn: End

  private init?() {
    let anchoredHandle = FilmicRustBridge.openAnchoredEngineLibrary(flags: RTLD_NOW | RTLD_LOCAL)
    func resolve<T>(_ name: String, _: T.Type) -> T? {
      if let ptr = dlsym(Self.rtldDefaultHandle, name) {
        return unsafeBitCast(ptr, to: T.self)
      }
      if let handle = anchoredHandle, let ptr = dlsym(handle, name) {
        return unsafeBitCast(ptr, to: T.self)
      }
      return nil
    }
    guard let begin = resolve(Self.beginSymbolName, Begin.self),
      let bgra = resolve(Self.bgraSymbolName, DevelopBgra.self),
      let p010 = resolve(Self.p010SymbolName, DevelopP010.self),
      let lastError = resolve(Self.lastErrorSymbolName, LastError.self),
      let end = resolve(Self.endSymbolName, End.self)
    else {
      NSLog("FilmicVideoDeveloper: filmic_video_develop_* symbols not found in the engine")
      return nil
    }
    beginFn = begin
    bgraFn = bgra
    p010Fn = p010
    lastErrorFn = lastError
    endFn = end
  }

  func begin(
    recipeJson: String,
    stockName: String?,
    transfer: FilmicVideoDeveloper.Transfer,
    width: Int,
    height: Int
  ) throws -> OpaquePointer {
    let recipe = Array(recipeJson.utf8)
    let stock = Array((stockName ?? "").utf8)
    let session = recipe.withUnsafeBufferPointer { r in
      stock.withUnsafeBufferPointer { s in
        beginFn(
          r.baseAddress, r.count, s.count > 0 ? s.baseAddress : nil, s.count,
          transfer.rawValue, UInt32(width), UInt32(height))
      }
    }
    guard let session = session else {
      throw FilmicCameraError.invalidArgument(
        "Engine rejected the develop request (recipe, stock '\(stockName ?? "")' or size)")
    }
    return session
  }

  func develop(
    session: OpaquePointer,
    source: CVPixelBuffer,
    transfer: FilmicVideoDeveloper.Transfer,
    into output: CVPixelBuffer,
    frameIndex: UInt64
  ) throws {
    CVPixelBufferLockBaseAddress(source, .readOnly)
    CVPixelBufferLockBaseAddress(output, [])
    defer {
      CVPixelBufferUnlockBaseAddress(output, [])
      CVPixelBufferUnlockBaseAddress(source, .readOnly)
    }
    guard let dst = CVPixelBufferGetBaseAddress(output)?.assumingMemoryBound(to: UInt8.self) else {
      throw FilmicCameraError.captureFailed("Graded frame has no memory")
    }
    let dstStride = CVPixelBufferGetBytesPerRow(output)
    let dstLen = dstStride * CVPixelBufferGetHeight(output)
    let ok: Bool
    if transfer == .sdr {
      guard let src = CVPixelBufferGetBaseAddress(source)?.assumingMemoryBound(to: UInt8.self)
      else { throw FilmicCameraError.captureFailed("Decoded frame has no memory") }
      let srcStride = CVPixelBufferGetBytesPerRow(source)
      ok = bgraFn(
        session, src, srcStride * CVPixelBufferGetHeight(source), srcStride,
        dst, dstLen, dstStride, frameIndex)
    } else {
      guard CVPixelBufferGetPlaneCount(source) >= 2,
        let y = CVPixelBufferGetBaseAddressOfPlane(source, 0)?.assumingMemoryBound(to: UInt8.self),
        let uv = CVPixelBufferGetBaseAddressOfPlane(source, 1)?.assumingMemoryBound(to: UInt8.self)
      else { throw FilmicCameraError.captureFailed("Decoded Log frame is not two-plane P010") }
      let yStride = CVPixelBufferGetBytesPerRowOfPlane(source, 0)
      let uvStride = CVPixelBufferGetBytesPerRowOfPlane(source, 1)
      ok = p010Fn(
        session,
        y, yStride * CVPixelBufferGetHeightOfPlane(source, 0), yStride,
        uv, uvStride * CVPixelBufferGetHeightOfPlane(source, 1), uvStride,
        dst, dstLen, dstStride, frameIndex)
    }
    if !ok {
      throw FilmicCameraError.captureFailed("Grading frame \(frameIndex) failed: \(lastError(session))")
    }
  }

  private func lastError(_ session: OpaquePointer) -> String {
    var buffer = [UInt8](repeating: 0, count: Self.errorBufferBytes)
    let n = buffer.withUnsafeMutableBufferPointer { lastErrorFn(session, $0.baseAddress, $0.count) }
    return String(decoding: buffer.prefix(n), as: UTF8.self)
  }

  func end(_ session: OpaquePointer) {
    endFn(session)
  }
}

extension FilmicVideoDeveloper {
  /// Handles `developVideoClip`, `videoDevelopProgress` and `cancelVideoDevelop` for the iOS
  /// and macOS plugins. Returns `false` for any other method.
  func handle(
    method: FilmicCameraMethod, arguments: Any?, result: @escaping FlutterResult
  ) -> Bool {
    guard
      method == .developVideoClip || method == .videoDevelopProgress
        || method == .cancelVideoDevelop
    else {
      return false
    }
    let reply: (Any) -> Void = { value in DispatchQueue.main.async { result(value) } }
    do {
      let args = try FilmicChannelArgs(arguments, method: method)
      let jobId = try args.requireString(FilmicCameraArg.developJobId)
      switch method {
      case .developVideoClip:
        let requestedHdrOutput = (try args.optionalBool(FilmicCameraArg.hdrOutput)) ?? false
        let outputProfile = Self.resolveEffectiveOutputColorProfile(
          hdrOutputRequested: requestedHdrOutput
        )
        let recipeJson = (try args.optionalString(FilmicCameraArg.recipeJson)) ?? "{}"
        let fallbackStockName = FilmicRecipeStockFallback.resolveFallbackStockName(
          recipeJson: recipeJson,
          stockId: try args.optionalString(FilmicCameraArg.stockId)
        )
        let request = Request(
          jobId: jobId,
          sourceUrl: URL(fileURLWithPath: try args.requireString(FilmicCameraArg.sourceClipPath)),
          outputUrl: URL(fileURLWithPath: try args.requireString(FilmicCameraArg.outputClipPath)),
          recipeJson: recipeJson,
          stockName: fallbackStockName,
          transfer: Transfer(logSourceWire: try args.optionalString(FilmicCameraArg.logSource)),
          outputColorProfile: outputProfile
        )
        develop(request) { outcome in
          switch outcome {
          case .success(let done):
            var payload: [String: Any] = [
              FilmicCameraKey.videoFilePath: done.outputUrl.path,
              FilmicCameraKey.developedFrames: done.frames,
              FilmicCameraKey.developElapsedMs: Int(done.elapsedSeconds * Self.millisPerSecond),
              FilmicCameraKey.isHdr10BitOutput: done.outputColorProfile.isHdr10Bit,
            ]
            if let posterBmp = done.posterBmp, !posterBmp.isEmpty {
              payload[FilmicCameraKey.posterBmpBytes] = FlutterStandardTypedData(bytes: posterBmp)
            }
            reply(payload)
          case .failure(let error):
            reply(error.flutterError)
          }
        }
      case .videoDevelopProgress:
        reply([FilmicCameraKey.developProgress: self.progress(jobId: jobId) ?? -1.0])
      case .cancelVideoDevelop:
        cancel(jobId: jobId)
        reply(true)
      default:
        return false
      }
    } catch {
      reply(FilmicCameraError.wrap(error, as: FilmicCameraError.invalidArgument).flutterError)
    }
    return true
  }
}

/// Pure non-destructive trim, speed retiming, PTS rebasing, audio pass-through gating, and
/// Rust `VideoGradeTimelineEnvelope` `frameIndex` mapper shared across iOS and macOS
/// (`1:1` parity with Android `VideoClipDeveloper.VideoTrimRangeUs` and Rust `keyframes.rs`).
struct FilmicVideoTimelineRange: Equatable {
  static let defaultPlaybackSpeed: Double = 1.0
  static let minPlaybackSpeed: Double = 0.25
  static let maxPlaybackSpeed: Double = 4.0
  static let audioPassthroughSpeedTolerance: Double = 0.005
  static let millisPerSecond: Double = 1_000.0
  static let minDurationSeconds: Double = 0.001
  static let trimBoundaryEpsilonSeconds: Double = 1e-6
  private static let spanChangeEpsilonSeconds: Double = 5e-4
  static let maxInFlightProgress: Double = 0.999
  static let readerRangeTimescale: CMTimeScale = 600
  static let scaledPtsTimescale: CMTimeScale = 60_000
  static let fallbackNominalFps: Double = 30.0
  static let minEstimatedFrames: Int = 2

  private static let int64SafeBoundMargin: Double = 1_024.0
  private static let minSafeInt64Double: Double = Double(Int64.min) + int64SafeBoundMargin
  private static let maxSafeInt64Double: Double = Double(Int64.max) - int64SafeBoundMargin

  private static let basisZeroEpsilon: Double = 1e-5
  private static let basisUnitTolerance: Double = 1e-3
  private static let speedComparisonEpsilon: Double = 1e-6

  static let jsonKeyTrimStartMs = "video_trim_start_ms"
  static let jsonKeyTrimEndMs = "video_trim_end_ms"
  static let jsonKeySourceDurationMs = "video_source_duration_ms"
  static let jsonKeyPlaybackSpeed = "video_playback_speed"
  static let jsonKeyTotalFrames = "video_total_frames"
  static let jsonKeyTrackTransform = "video_track_transform"

  static let trackTransformWireR90 = "r90"
  static let trackTransformWireR180 = "r180"
  static let trackTransformWireR270 = "r270"
  static let trackTransformWireFlipR0 = "flip_r0"
  static let trackTransformWireFlipR90 = "flip_r90"
  static let trackTransformWireFlipR180 = "flip_r180"
  static let trackTransformWireFlipR270 = "flip_r270"

  let assetDurationSeconds: Double
  let startSeconds: Double
  let endSeconds: Double
  let playbackSpeed: Double
  let hasTrim: Bool
  let hasExplicitTrimOverride: Bool
  let hasExplicitSpeedOverride: Bool

  init(
    assetDurationSeconds: Double,
    startSeconds: Double,
    endSeconds: Double,
    playbackSpeed: Double,
    hasTrim: Bool,
    hasExplicitTrimOverride: Bool = false,
    hasExplicitSpeedOverride: Bool = false
  ) {
    self.assetDurationSeconds = assetDurationSeconds
    self.startSeconds = startSeconds
    self.endSeconds = endSeconds
    self.playbackSpeed = playbackSpeed
    self.hasTrim = hasTrim
    self.hasExplicitTrimOverride = hasExplicitTrimOverride
    self.hasExplicitSpeedOverride = hasExplicitSpeedOverride
  }

  var trimmedDurationSeconds: Double {
    max(Self.minDurationSeconds, endSeconds - startSeconds)
  }

  var scaledOutputDurationSeconds: Double {
    max(Self.minDurationSeconds, trimmedDurationSeconds / playbackSpeed)
  }

  /// Audio pass-through is preserved (with trimmed `reader.timeRange` and rebased PTS) at `1.0×`,
  /// and omitted cleanly when custom retiming (`0.25×..<1.0×` or `1.0×<..4.0×`) is active.
  var preservesAudioPassthrough: Bool {
    abs(playbackSpeed - Self.defaultPlaybackSpeed) <= Self.audioPassthroughSpeedTolerance
  }

  var hasCustomSpeed: Bool { !preservesAudioPassthrough }

  var startTime: CMTime {
    CMTime(seconds: startSeconds, preferredTimescale: Self.readerRangeTimescale)
  }

  var readerTimeRange: CMTimeRange? {
    guard hasTrim else { return nil }
    return CMTimeRange(
      start: startTime,
      duration: CMTime(
        seconds: trimmedDurationSeconds,
        preferredTimescale: Self.readerRangeTimescale
      )
    )
  }

  /// Sanitizes an optional speed multiplier into `[0.25, 4.0]`, defaulting non-finite or
  /// non-positive inputs to `1.0`.
  static func sanitizePlaybackSpeed(_ raw: Double?) -> Double {
    guard let raw = raw, raw.isFinite, raw > 0.0 else {
      return defaultPlaybackSpeed
    }
    return min(max(raw, minPlaybackSpeed), maxPlaybackSpeed)
  }

  private static func numericValue(_ raw: Any?) -> NSNumber? {
    guard let number = raw as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID() else {
      return nil
    }
    return number
  }

  /// Converts any finite `Double` into a clamped `Int64` without trapping on overflow
  /// (e.g. `1e25`, `-1e25`, or `Double(Int64.max)` rounding to `2^63`).
  static func clampedInt64(from raw: Double) -> Int64? {
    guard raw.isFinite else { return nil }
    let rounded = raw.rounded()
    if rounded > minSafeInt64Double && rounded < maxSafeInt64Double {
      return Int64(rounded)
    }
    return rounded >= 0.0 ? Int64.max : Int64.min
  }

  private static func finiteDoubleValue(_ raw: Any?) -> Double? {
    guard let number = numericValue(raw) else { return nil }
    let dbl = number.doubleValue
    return dbl.isFinite ? dbl : nil
  }

  /// Extracts top-level timeline trim/speed keys from a `VideoGradeTimelineEnvelope` JSON payload.
  static func parseEnvelopeOverrides(
    recipeJson: String
  ) -> (trimStartMs: Int64?, trimEndMs: Int64?, playbackSpeed: Double?) {
    let mentionsTrim =
      recipeJson.contains(jsonKeyTrimStartMs) || recipeJson.contains(jsonKeyTrimEndMs)
    let mentionsSpeed = recipeJson.contains(jsonKeyPlaybackSpeed)
    guard mentionsTrim || mentionsSpeed,
      let data = recipeJson.data(using: .utf8),
      let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    else {
      return (nil, nil, nil)
    }
    let startMs: Int64? = finiteDoubleValue(object[jsonKeyTrimStartMs]).flatMap { dbl in
      clampedInt64(from: dbl).map { max(Int64(0), $0) }
    }
    let endMs: Int64? = finiteDoubleValue(object[jsonKeyTrimEndMs]).flatMap { dbl in
      guard dbl > 0.0 else { return nil }
      return clampedInt64(from: dbl)
    }
    let speed: Double? = finiteDoubleValue(object[jsonKeyPlaybackSpeed]).flatMap { dbl in
      guard dbl > 0.0 else { return nil }
      return sanitizePlaybackSpeed(dbl)
    }
    return (startMs, endMs, speed)
  }

  /// Resolves clamped `[startSeconds, endSeconds]` and `playbackSpeed` against `assetDurationSeconds`,
  /// preferring explicit arguments and falling back to `recipeJson` envelope keys.
  static func resolve(
    assetDurationSeconds: Double,
    trimStartMs: Int64? = nil,
    trimEndMs: Int64? = nil,
    playbackSpeed: Double? = nil,
    recipeJson: String? = nil
  ) -> FilmicVideoTimelineRange {
    let safeDuration =
      (assetDurationSeconds.isFinite && assetDurationSeconds > 0.0)
      ? max(assetDurationSeconds, minDurationSeconds)
      : minDurationSeconds
    let envelope =
      recipeJson.map(parseEnvelopeOverrides)
      ?? (trimStartMs: nil, trimEndMs: nil, playbackSpeed: nil)
    let effectiveStartMs = trimStartMs ?? envelope.trimStartMs
    let effectiveEndMs = trimEndMs ?? envelope.trimEndMs
    let resolvedSpeed = sanitizePlaybackSpeed(playbackSpeed ?? envelope.playbackSpeed)

    let startSec: Double
    if let rawStart = effectiveStartMs {
      let clampedPositive = max(0.0, Double(rawStart) / millisPerSecond)
      let maxStart = max(0.0, safeDuration - minDurationSeconds)
      startSec = min(clampedPositive, maxStart)
    } else {
      startSec = 0.0
    }

    let endSec: Double
    if let rawEnd = effectiveEndMs, rawEnd > 0 {
      let candidateEnd = Double(rawEnd) / millisPerSecond
      if candidateEnd > startSec + trimBoundaryEpsilonSeconds {
        let minEnd = min(safeDuration, startSec + minDurationSeconds)
        endSec = min(safeDuration, max(minEnd, candidateEnd))
      } else {
        endSec = safeDuration
      }
    } else {
      endSec = safeDuration
    }

    let trimmed =
      startSec > trimBoundaryEpsilonSeconds
      || endSec < safeDuration - trimBoundaryEpsilonSeconds
    return FilmicVideoTimelineRange(
      assetDurationSeconds: safeDuration,
      startSeconds: startSec,
      endSeconds: endSec,
      playbackSpeed: resolvedSpeed,
      hasTrim: trimmed,
      hasExplicitTrimOverride: trimStartMs != nil || trimEndMs != nil,
      hasExplicitSpeedOverride: playbackSpeed != nil
    )
  }

  /// Maps a source sample PTS to a zero-based output PTS `(pts - startPts) / playbackSpeed`,
  /// enforcing strict monotonic growth when `previousOutputPts` is supplied.
  func scaledPresentationTime(
    for sourcePts: CMTime,
    previousOutputPts: CMTime? = nil
  ) -> CMTime {
    let rawSeconds = sourcePts.isValid ? CMTimeGetSeconds(sourcePts) : .nan
    let rebasedSeconds = rawSeconds.isFinite ? max(0.0, rawSeconds - startSeconds) : 0.0
    let scaledSeconds = hasCustomSpeed ? (rebasedSeconds / playbackSpeed) : rebasedSeconds
    let timescale = max(
      sourcePts.timescale > 0 ? sourcePts.timescale : Self.scaledPtsTimescale,
      Self.scaledPtsTimescale
    )
    var outputTime =
      scaledSeconds <= Self.trimBoundaryEpsilonSeconds
      ? CMTime(value: 0, timescale: timescale)
      : CMTime(seconds: scaledSeconds, preferredTimescale: timescale)
    if let prev = previousOutputPts, prev.isNumeric, CMTimeCompare(outputTime, prev) <= 0 {
      outputTime = CMTimeAdd(prev, CMTime(value: 1, timescale: timescale))
    }
    return outputTime
  }

  /// Normalized in-flight progress fraction `(pts - startPts) / trimmedDuration` in `[0, 0.999]`.
  func progressFraction(for sourcePts: CMTime) -> Double {
    guard sourcePts.isValid else { return 0.0 }
    let rawSeconds = CMTimeGetSeconds(sourcePts)
    guard rawSeconds.isFinite else { return 0.0 }
    let elapsed = max(0.0, rawSeconds - startSeconds)
    return min(max(elapsed / trimmedDurationSeconds, 0.0), Self.maxInFlightProgress)
  }

  /// Zero-based trimmed output frame index passed to Rust `filmic_video_develop_{bgra,p010}`,
  /// matching `keyframes::resolve_source_fraction` (`evaluate_video_timeline_for_frame` &
  /// `evaluate_video_reframe_for_frame`).
  func rustFrameIndex(forTrimmedOutputOrdinal ordinal: Int) -> UInt64 {
    UInt64(max(0, ordinal))
  }

  /// Estimated decoded frame count across the trimmed source span at `nominalFps`.
  func estimatedTrimmedFrameCount(nominalFps: Double) -> Int {
    let safeFps =
      (nominalFps.isFinite && nominalFps >= 1.0) ? nominalFps : Self.fallbackNominalFps
    let clamped = Self.clampedInt64(from: trimmedDurationSeconds * safeFps)
      ?? Int64(Self.minEstimatedFrames)
    let bounded = min(max(clamped, Int64(Self.minEstimatedFrames)), Int64(Int.max))
    return Int(bounded)
  }

  private static func quantizedUnitAxis(_ raw: Double) -> Int? {
    if abs(raw) < basisUnitTolerance { return 0 }
    if abs(raw - 1.0) < basisUnitTolerance { return 1 }
    if abs(raw + 1.0) < basisUnitTolerance { return -1 }
    return nil
  }

  /// Classifies an AVFoundation `videoTrack.preferredTransform` row-vector matrix `(a, b, c, d)`
  /// into the Rust `VideoTrackTransform` snake_case wire name (`r90`, `r180`, `r270`, `flip_r0`,
  /// `flip_r90`, `flip_r180`, `flip_r270`), or `nil` for identity (`R0`) or non-`D4` transforms.
  static func trackTransformWireName(for transform: CGAffineTransform) -> String? {
    let rawA = Double(transform.a)
    let rawB = Double(transform.b)
    let rawC = Double(transform.c)
    let rawD = Double(transform.d)
    guard rawA.isFinite, rawB.isFinite, rawC.isFinite, rawD.isFinite else { return nil }
    let norm0 = hypot(rawA, rawB)
    let norm1 = hypot(rawC, rawD)
    guard norm0 > basisZeroEpsilon, norm1 > basisZeroEpsilon else { return nil }
    guard
      let qa = quantizedUnitAxis(rawA / norm0),
      let qb = quantizedUnitAxis(rawB / norm0),
      let qc = quantizedUnitAxis(rawC / norm1),
      let qd = quantizedUnitAxis(rawD / norm1)
    else {
      return nil
    }
    switch (qa, qb, qc, qd) {
    case (1, 0, 0, 1): return nil
    case (0, 1, -1, 0): return trackTransformWireR90
    case (-1, 0, 0, -1): return trackTransformWireR180
    case (0, -1, 1, 0): return trackTransformWireR270
    case (-1, 0, 0, 1): return trackTransformWireFlipR0
    case (0, -1, -1, 0): return trackTransformWireFlipR90
    case (1, 0, 0, -1): return trackTransformWireFlipR180
    case (0, 1, 1, 0): return trackTransformWireFlipR270
    default: return nil
    }
  }

  /// Synchronizes `recipeJson` with resolved trim/speed overrides and tags the container's `D4`
  /// `video_track_transform` wire name (removing any stale tag on identity) so Rust `VideoDevelopSession`
  /// evaluates display-space pan, horizon/keystone, local masks, and spot heals in exact upright space.
  func mergedRecipeJson(
    _ recipeJson: String,
    nominalFps: Double,
    trackTransform: CGAffineTransform = .identity
  ) -> String {
    let trackTransformWire = Self.trackTransformWireName(for: trackTransform)
    let hasStaleTrackTransform =
      trackTransformWire == nil && recipeJson.contains(Self.jsonKeyTrackTransform)
    let needsTimelineSync =
      hasTrim || hasCustomSpeed || hasExplicitTrimOverride || hasExplicitSpeedOverride
    guard needsTimelineSync || trackTransformWire != nil || hasStaleTrackTransform else {
      return recipeJson
    }
    guard let data = recipeJson.data(using: .utf8),
      var object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    else {
      return recipeJson
    }
    var mutated = false
    if hasExplicitTrimOverride {
      let previousRange = Self.resolve(
        assetDurationSeconds: assetDurationSeconds,
        recipeJson: recipeJson
      )
      let startMs = max(
        Int64(0),
        Self.clampedInt64(from: startSeconds * Self.millisPerSecond) ?? Int64(0)
      )
      if startMs > 0 {
        if Self.finiteDoubleValue(object[Self.jsonKeyTrimStartMs]).flatMap(Self.clampedInt64)
          != startMs
        {
          object[Self.jsonKeyTrimStartMs] = startMs
          mutated = true
        }
      } else if object.removeValue(forKey: Self.jsonKeyTrimStartMs) != nil {
        mutated = true
      }

      let hasTrimEnd = endSeconds < assetDurationSeconds - Self.trimBoundaryEpsilonSeconds
      if hasTrimEnd {
        let endMs = max(
          Int64(1),
          Self.clampedInt64(from: endSeconds * Self.millisPerSecond) ?? Int64.max
        )
        if Self.finiteDoubleValue(object[Self.jsonKeyTrimEndMs]).flatMap(Self.clampedInt64) != endMs
        {
          object[Self.jsonKeyTrimEndMs] = endMs
          mutated = true
        }
      } else if object.removeValue(forKey: Self.jsonKeyTrimEndMs) != nil {
        mutated = true
      }

      if hasTrim {
        let sourceMs = max(
          Int64(1),
          Self.clampedInt64(from: assetDurationSeconds * Self.millisPerSecond) ?? Int64.max
        )
        if Self.finiteDoubleValue(object[Self.jsonKeySourceDurationMs]).flatMap(Self.clampedInt64)
          != sourceMs
        {
          object[Self.jsonKeySourceDurationMs] = sourceMs
          mutated = true
        }
      } else if object.removeValue(forKey: Self.jsonKeySourceDurationMs) != nil {
        mutated = true
      }

      let spanChanged =
        abs(startSeconds - previousRange.startSeconds) > Self.spanChangeEpsilonSeconds
        || abs(endSeconds - previousRange.endSeconds) > Self.spanChangeEpsilonSeconds
      if (spanChanged && (hasTrim || object[Self.jsonKeyTotalFrames] != nil))
        || (hasTrim && object[Self.jsonKeyTotalFrames] == nil)
      {
        let estimatedFrames = estimatedTrimmedFrameCount(nominalFps: nominalFps)
        if Self.finiteDoubleValue(object[Self.jsonKeyTotalFrames]).flatMap(Self.clampedInt64)
          != Int64(estimatedFrames)
        {
          object[Self.jsonKeyTotalFrames] = estimatedFrames
          mutated = true
        }
      }
    } else if hasTrim {
      let startMs = max(
        Int64(0),
        Self.clampedInt64(from: startSeconds * Self.millisPerSecond) ?? Int64(0)
      )
      if startMs > 0 && object[Self.jsonKeyTrimStartMs] == nil {
        object[Self.jsonKeyTrimStartMs] = startMs
        mutated = true
      }
      if endSeconds < assetDurationSeconds - Self.trimBoundaryEpsilonSeconds
        && object[Self.jsonKeyTrimEndMs] == nil
      {
        object[Self.jsonKeyTrimEndMs] = max(
          Int64(1),
          Self.clampedInt64(from: endSeconds * Self.millisPerSecond) ?? Int64.max
        )
        mutated = true
      }
      if object[Self.jsonKeySourceDurationMs] == nil {
        object[Self.jsonKeySourceDurationMs] = max(
          Int64(1),
          Self.clampedInt64(from: assetDurationSeconds * Self.millisPerSecond) ?? Int64.max
        )
        mutated = true
      }
      if object[Self.jsonKeyTotalFrames] == nil {
        object[Self.jsonKeyTotalFrames] = estimatedTrimmedFrameCount(nominalFps: nominalFps)
        mutated = true
      }
    }

    if hasExplicitSpeedOverride {
      if hasCustomSpeed {
        let existing = Self.finiteDoubleValue(object[Self.jsonKeyPlaybackSpeed])
        if existing == nil || abs((existing ?? 0.0) - playbackSpeed) > Self.speedComparisonEpsilon {
          object[Self.jsonKeyPlaybackSpeed] = playbackSpeed
          mutated = true
        }
      } else if object.removeValue(forKey: Self.jsonKeyPlaybackSpeed) != nil {
        mutated = true
      }
    } else if hasCustomSpeed && object[Self.jsonKeyPlaybackSpeed] == nil {
      object[Self.jsonKeyPlaybackSpeed] = playbackSpeed
      mutated = true
    }

    if let wireName = trackTransformWire {
      if object[Self.jsonKeyTrackTransform] as? String != wireName {
        object[Self.jsonKeyTrackTransform] = wireName
        mutated = true
      }
    } else if object.removeValue(forKey: Self.jsonKeyTrackTransform) != nil {
      mutated = true
    }
    guard mutated,
      let encoded = try? JSONSerialization.data(withJSONObject: object),
      let encodedString = String(data: encoded, encoding: .utf8)
    else {
      return recipeJson
    }
    return encodedString
  }

  /// Rebases an audio `CMSampleBuffer` by `-startSeconds` so trimmed `1.0×` audio starts at `.zero`.
  func rebaseAudioSampleBuffer(_ sample: CMSampleBuffer) -> CMSampleBuffer {
    guard hasTrim, startSeconds > Self.trimBoundaryEpsilonSeconds else { return sample }
    var timingCount: CMItemCount = 0
    let countStatus = CMSampleBufferGetSampleTimingInfoArray(
      sample, entryCount: 0, arrayToFill: nil, entriesNeededOut: &timingCount
    )
    guard countStatus == noErr, timingCount > 0 else { return sample }
    var timings = [CMSampleTimingInfo](repeating: .invalid, count: timingCount)
    let fillStatus = timings.withUnsafeMutableBufferPointer { buf in
      CMSampleBufferGetSampleTimingInfoArray(
        sample, entryCount: timingCount, arrayToFill: buf.baseAddress, entriesNeededOut: nil
      )
    }
    guard fillStatus == noErr else { return sample }
    let offset = CMTime(seconds: startSeconds, preferredTimescale: Self.scaledPtsTimescale)
    for idx in timings.indices {
      if timings[idx].presentationTimeStamp.isNumeric {
        let shifted = CMTimeSubtract(timings[idx].presentationTimeStamp, offset)
        timings[idx].presentationTimeStamp = CMTimeCompare(shifted, .zero) < 0 ? .zero : shifted
      }
      if timings[idx].decodeTimeStamp.isNumeric {
        let shiftedDecode = CMTimeSubtract(timings[idx].decodeTimeStamp, offset)
        timings[idx].decodeTimeStamp =
          CMTimeCompare(shiftedDecode, .zero) < 0 ? .zero : shiftedDecode
      }
    }
    var copied: CMSampleBuffer?
    let copyStatus = timings.withUnsafeBufferPointer { buf in
      CMSampleBufferCreateCopyWithNewTiming(
        allocator: kCFAllocatorDefault,
        sampleBuffer: sample,
        sampleTimingEntryCount: timingCount,
        sampleTimingArray: buf.baseAddress,
        sampleBufferOut: &copied
      )
    }
    return (copyStatus == noErr ? copied : nil) ?? sample
  }
}

/// Stateful zero-seam `tonband` PCM16 audio time-stretcher shared by iOS and macOS
/// `FilmicVideoDeveloper` (3-band `MultiResHpss` + zero-phase trapezoidal PGHI via C ABI),
/// clamping trailing samples to the scaled video duration to prevent slow-motion tail overhang.
final class FilmicTonbandAudioStretcher {
  enum StepResult {
    case sample(CMSampleBuffer)
    case buffering
    case failed(String)
  }

  static let outputSampleRateHz = 48_000
  static let outputChannelCount = 2
  static let outputBitRateBps = 192_000
  private static let bitsPerChannel = 16
  private static let bytesPerSample = MemoryLayout<Int16>.size
  private static let bytesPerFrame = outputChannelCount * bytesPerSample

  static var readerOutputSettings: [String: Any] {
    [
      AVFormatIDKey: kAudioFormatLinearPCM,
      AVSampleRateKey: outputSampleRateHz,
      AVNumberOfChannelsKey: outputChannelCount,
      AVLinearPCMBitDepthKey: bitsPerChannel,
      AVLinearPCMIsBigEndianKey: false,
      AVLinearPCMIsFloatKey: false,
      AVLinearPCMIsNonInterleaved: false,
    ]
  }

  static var writerAacSettings: [String: Any] {
    [
      AVFormatIDKey: kAudioFormatMPEG4AAC,
      AVEncoderBitRateKey: outputBitRateBps,
      AVSampleRateKey: outputSampleRateHz,
      AVNumberOfChannelsKey: outputChannelCount,
    ]
  }

  private var handle: UInt64
  private let formatDesc: CMAudioFormatDescription
  private let maxOutputFrames: Int64
  private var emittedFrames: Int64 = 0

  init?(playbackSpeed: Double, maxOutputDurationSeconds: Double) {
    var asbd = AudioStreamBasicDescription(
      mSampleRate: Float64(Self.outputSampleRateHz),
      mFormatID: kAudioFormatLinearPCM,
      mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
      mBytesPerPacket: UInt32(Self.bytesPerFrame),
      mFramesPerPacket: 1,
      mBytesPerFrame: UInt32(Self.bytesPerFrame),
      mChannelsPerFrame: UInt32(Self.outputChannelCount),
      mBitsPerChannel: UInt32(Self.bitsPerChannel),
      mReserved: 0
    )
    var createdDesc: CMAudioFormatDescription?
    let descStatus = CMAudioFormatDescriptionCreate(
      allocator: kCFAllocatorDefault,
      asbd: &asbd,
      layoutSize: 0,
      layout: nil,
      magicCookieSize: 0,
      magicCookie: nil,
      extensions: nil,
      formatDescriptionOut: &createdDesc
    )
    guard descStatus == noErr, let desc = createdDesc else {
      NSLog("FilmicTonbandAudioStretcher: CMAudioFormatDescriptionCreate failed (%d)", descStatus)
      return nil
    }
    let sessionHandle = FilmicRustBridge.createAudioStretchSession(
      sampleRateHz: Self.outputSampleRateHz,
      channels: Self.outputChannelCount,
      speed: playbackSpeed
    )
    guard sessionHandle != 0 else {
      NSLog(
        "FilmicTonbandAudioStretcher: failed creating Rust stretch session (speed=%.3f)",
        playbackSpeed)
      return nil
    }
    self.handle = sessionHandle
    self.formatDesc = desc
    if maxOutputDurationSeconds.isFinite, maxOutputDurationSeconds > 0.0 {
      self.maxOutputFrames = Int64(
        (maxOutputDurationSeconds * Double(Self.outputSampleRateHz)).rounded(.up))
    } else {
      self.maxOutputFrames = Int64.max
    }
  }

  deinit {
    close()
  }

  func close() {
    guard handle != 0 else { return }
    FilmicRustBridge.destroyAudioStretchSession(handle: handle)
    handle = 0
  }

  func process(sampleBuffer: CMSampleBuffer) -> StepResult {
    guard handle != 0 else { return .failed("Tonband audio stretch session is closed") }
    guard let dataBuffer = CMSampleBufferGetDataBuffer(sampleBuffer) else { return .buffering }
    let rawBytes = CMBlockBufferGetDataLength(dataBuffer)
    let alignedBytes = (rawBytes / Self.bytesPerFrame) * Self.bytesPerFrame
    guard alignedBytes > 0 else { return .buffering }
    let sampleCount = alignedBytes / Self.bytesPerSample
    var input = [Int16](repeating: 0, count: sampleCount)
    let copyStatus = input.withUnsafeMutableBytes { rawBuf -> OSStatus in
      guard let base = rawBuf.baseAddress else { return kCMBlockBufferBadPointerParameterErr }
      return CMBlockBufferCopyDataBytes(
        dataBuffer, atOffset: 0, dataLength: alignedBytes, destination: base)
    }
    guard copyStatus == kCMBlockBufferNoErr else {
      return .failed("Failed reading decoded audio PCM buffer (\(copyStatus))")
    }
    guard let stretched = FilmicRustBridge.audioStretchPushPcm16(handle: handle, samples: input)
    else {
      return .failed("Tonband audio stretch push failed")
    }
    return wrapPcm16(stretched)
  }

  func flush() -> StepResult {
    guard handle != 0 else { return .buffering }
    defer { close() }
    guard let tail = FilmicRustBridge.audioStretchFlushPcm16(handle: handle) else {
      return .failed("Tonband audio stretch flush failed")
    }
    return wrapPcm16(tail)
  }

  private func wrapPcm16(_ samples: [Int16]) -> StepResult {
    let rawFrames = samples.count / Self.outputChannelCount
    let remaining = maxOutputFrames - emittedFrames
    guard rawFrames > 0, remaining > 0 else { return .buffering }
    let frameCount = Int(min(Int64(rawFrames), remaining))
    let byteCount = frameCount * Self.bytesPerFrame
    var block: CMBlockBuffer?
    let allocStatus = CMBlockBufferCreateWithMemoryBlock(
      allocator: kCFAllocatorDefault,
      memoryBlock: nil,
      blockLength: byteCount,
      blockAllocator: kCFAllocatorDefault,
      customBlockSource: nil,
      offsetToData: 0,
      dataLength: byteCount,
      flags: kCMBlockBufferAssureMemoryNowFlag,
      blockBufferOut: &block
    )
    guard allocStatus == kCMBlockBufferNoErr, let ownedBlock = block else {
      return .failed("Failed allocating retimed audio CMBlockBuffer (\(allocStatus))")
    }
    let writeStatus = samples.withUnsafeBytes { rawBuf -> OSStatus in
      guard let base = rawBuf.baseAddress else { return kCMBlockBufferBadPointerParameterErr }
      return CMBlockBufferReplaceDataBytes(
        with: base, blockBuffer: ownedBlock, offsetIntoDestination: 0, dataLength: byteCount)
    }
    guard writeStatus == kCMBlockBufferNoErr else {
      return .failed("Failed writing retimed audio CMBlockBuffer (\(writeStatus))")
    }
    let timescale = CMTimeScale(Self.outputSampleRateHz)
    var timing = CMSampleTimingInfo(
      duration: CMTime(value: 1, timescale: timescale),
      presentationTimeStamp: CMTime(value: CMTimeValue(emittedFrames), timescale: timescale),
      decodeTimeStamp: .invalid
    )
    var sampleSize = Self.bytesPerFrame
    var outputBuffer: CMSampleBuffer?
    let createStatus = CMSampleBufferCreateReady(
      allocator: kCFAllocatorDefault,
      dataBuffer: ownedBlock,
      formatDescription: formatDesc,
      sampleCount: frameCount,
      sampleTimingEntryCount: 1,
      sampleTimingArray: &timing,
      sampleSizeEntryCount: 1,
      sampleSizeArray: &sampleSize,
      sampleBufferOut: &outputBuffer
    )
    guard createStatus == noErr, let readyBuffer = outputBuffer else {
      return .failed("Failed creating retimed audio CMSampleBuffer (\(createStatus))")
    }
    emittedFrames += Int64(frameCount)
    return .sample(readyBuffer)
  }
}
