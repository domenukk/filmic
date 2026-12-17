import AVFoundation
import CoreGraphics
import CoreMedia
import Foundation

#if os(iOS)
  import Flutter
#elseif os(macOS)
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Develops a recorded negative into a graded clip (`S7`, `S7b`), shared by iOS and macOS.
///
/// The negative (clean SDR or 10-bit Log) is decoded with `AVAssetReader`, each frame is graded
/// by the Rust engine's `VideoDevelopSession` (the same film-stock core as photos and the live
/// viewfinder) into 8-bit `32BGRA` SDR buffers, and re-encoded with `AVAssetWriter` carrying
/// explicit BT.709 (SDR) color tags; the original audio is passed through untouched.
final class FilmicVideoDeveloper {
  /// Log curve of the negative; raw values match the Rust C ABI `transfer` codes.
  enum Transfer: UInt32 {
    case sdr = 0
    case acesCct = 1
    case hlg10 = 2
    case appleLog = 3

    /// Maps the Dart `HardwareLogSource` wire name (`none`, `filmicLogFromRaw`, `hlg10`,
    /// `appleLog`).
    init(logSourceWire: String?) {
      switch logSourceWire {
      case LogSourceWire.filmicLogFromRaw.rawValue: self = .acesCct
      case LogSourceWire.hlg10.rawValue: self = .hlg10
      case LogSourceWire.appleLog.rawValue: self = .appleLog
      default: self = .sdr
      }
    }
  }

  /// Actual color profile of the developed output clip.
  ///
  /// Rust `VideoDevelopSession` (`filmic_video_develop_{bgra,p010}`) currently outputs 8-bit
  /// `32BGRA` SDR BT.709 frames, so graded clips emit `.sdrBt709` until 10-bit P010/RGB10A2 HLG
  /// buffers are emitted natively by the engine.
  enum OutputColorProfile: String, Equatable {
    case sdrBt709

    var isHdr10Bit: Bool {
      switch self {
      case .sdrBt709:
        return false
      }
    }
  }

  /// Resolves the honest output color profile supported by the current Rust `VideoDevelopSession`.
  ///
  /// When `hdrOutputRequested` is `true`, logs that graded output remains 8-bit SDR BT.709 until
  /// native 10-bit output buffers are implemented in Rust.
  static func resolveEffectiveOutputColorProfile(hdrOutputRequested: Bool) -> OutputColorProfile {
    if hdrOutputRequested {
      NSLog(
        "FilmicVideoDeveloper: hdrOutput=true requested, but graded output is 8-bit SDR BT.709 pending 10-bit Rust VideoDevelopSession output"
      )
    }
    return .sdrBt709
  }

  struct Request {
    let jobId: String
    let sourceUrl: URL
    let outputUrl: URL
    let recipeJson: String
    let stockName: String?
    let transfer: Transfer
    let outputColorProfile: OutputColorProfile
    let trimStartMs: Int64?
    let trimEndMs: Int64?
    let playbackSpeed: Double?

    init(
      jobId: String,
      sourceUrl: URL,
      outputUrl: URL,
      recipeJson: String,
      stockName: String?,
      transfer: Transfer,
      outputColorProfile: OutputColorProfile = .sdrBt709,
      trimStartMs: Int64? = nil,
      trimEndMs: Int64? = nil,
      playbackSpeed: Double? = nil
    ) {
      self.jobId = jobId
      self.sourceUrl = sourceUrl
      self.outputUrl = outputUrl
      self.recipeJson = recipeJson
      self.stockName = stockName
      self.transfer = transfer
      self.outputColorProfile = outputColorProfile
      self.trimStartMs = trimStartMs
      self.trimEndMs = trimEndMs
      self.playbackSpeed = playbackSpeed
    }
  }

  struct Result {
    let outputUrl: URL
    let frames: Int
    let elapsedSeconds: Double
    let posterBmp: Data?
    let outputColorProfile: OutputColorProfile
  }

  private final class VideoPumpStats {
    var frames: Int = 0
    var gradeSeconds: Double = 0.0
    var firstGradedBuffer: CVPixelBuffer?
    var lastOutputPts: CMTime?
  }

  /// Guarantees every `DispatchGroup.enter()` has an exact single balanced `group.leave()`
  /// across normal completion, mid-stream failure, cancellation, and late AVFoundation callbacks.
  private final class OnceGroupLeave {
    private let lock = NSLock()
    private let group: DispatchGroup
    private var left = false

    init(group: DispatchGroup) {
      self.group = group
      group.enter()
    }

    var hasLeft: Bool {
      lock.lock()
      defer { lock.unlock() }
      return left
    }

    func leaveOnce() {
      lock.lock()
      guard !left else {
        lock.unlock()
        return
      }
      left = true
      lock.unlock()
      group.leave()
    }
  }

  private static let queueLabel = "co.dmnk.filmic.video_developer"
  private static let minVideoBitRate = 8_000_000.0
  static let millisPerSecond = 1_000.0
  private static let minDurationSeconds = 0.001
  private static let maxPosterEdge = 640
  private static let posterTimeTolerance = CMTime(value: 1, timescale: 10)
  private static let posterTimescale: CMTimeScale = 600
  private static let rgbaChannels = 4
  private static let rgbChannels = 3
  private static let bitsPerComponent = 8
  private static let workloadPauseTimeoutMs: UInt32 = 250
  private static let pumpWatchdogIntervalMs = 100
  private static let mp4Extension = "mp4"

  private let queue = DispatchQueue(label: queueLabel, qos: .utility)
  private let lock = NSLock()
  private var progressByJob: [String: Double] = [:]
  private var cancelledJobs = Set<String>()

  /// Fraction of `jobId` developed so far (`0...1`), or `nil` for an unknown/finished job.
  func progress(jobId: String) -> Double? {
    lock.lock()
    defer { lock.unlock() }
    return progressByJob[jobId]
  }

  /// Asks a running job to stop; it finishes with an error and leaves no output file.
  func cancel(jobId: String) {
    lock.lock()
    cancelledJobs.insert(jobId)
    lock.unlock()
  }

  /// Synchronously develops `sourceUrl` into `outputUrl` through the Rust grading pipeline.
  @discardableResult
  static func develop(
    sourceUrl: URL,
    outputUrl: URL,
    recipeJson: String,
    stockName: String? = nil,
    logSource: String? = nil,
    outputColorProfile: OutputColorProfile = .sdrBt709,
    trimStartMs: Int64? = nil,
    trimEndMs: Int64? = nil,
    playbackSpeed: Double? = nil
  ) throws -> Result {
    let developer = FilmicVideoDeveloper()
    let request = Request(
      jobId: "sync_\(UUID().uuidString)",
      sourceUrl: sourceUrl,
      outputUrl: outputUrl,
      recipeJson: recipeJson,
      stockName: stockName,
      transfer: Transfer(logSourceWire: logSource),
      outputColorProfile: outputColorProfile,
      trimStartMs: trimStartMs,
      trimEndMs: trimEndMs,
      playbackSpeed: playbackSpeed
    )
    do {
      return try developer.run(request)
    } catch {
      throw FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)
    }
  }

  /// Develops `request` asynchronously and calls `completion` on the developer queue.
  func develop(
    _ request: Request,
    completion: @escaping (Swift.Result<Result, FilmicCameraError>) -> Void
  ) {
    setProgress(request.jobId, 0)
    queue.async {
      let outcome: Swift.Result<Result, FilmicCameraError>
      do {
        outcome = .success(try self.run(request))
      } catch {
        outcome = .failure(FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed))
      }
      self.lock.lock()
      self.progressByJob[request.jobId] = nil
      self.cancelledJobs.remove(request.jobId)
      self.lock.unlock()
      completion(outcome)
    }
  }

  private func setProgress(_ jobId: String, _ value: Double) {
    lock.lock()
    progressByJob[jobId] = value
    lock.unlock()
  }

  private func isCancelled(_ jobId: String) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    return cancelledJobs.contains(jobId)
  }

  /// Blocks on the shared Rust workload priority `Condvar` while foreground recording,
  /// foreground still capture, or queued photo development is active. Returns `false` if the
  /// job was cancelled or failed while waiting.
  private func waitForVideoDevelopmentSlot(jobId: String, failure: FailureBox? = nil) -> Bool {
    while FilmicRustBridge.shouldPauseVideoDevelopment() {
      if isCancelled(jobId) || failure?.value != nil {
        return false
      }
      _ = FilmicRustBridge.waitUntilVideoDevelopmentAllowed(timeoutMs: Self.workloadPauseTimeoutMs)
    }
    return !isCancelled(jobId) && failure?.value == nil
  }

  // MARK: - Pipeline

  private func run(_ request: Request) throws -> Result {
    guard let engine = FilmicRustVideoDevelopBridge.shared else {
      throw FilmicCameraError.captureFailed("Filmic engine video develop entry points not found")
    }
    guard waitForVideoDevelopmentSlot(jobId: request.jobId) else {
      throw FilmicCameraError.captureFailed("Development cancelled")
    }
    let started = CFAbsoluteTimeGetCurrent()
    let resolvedSourceUrl = FilmicCaptureCache.resolveSandboxUrl(request.sourceUrl)
    let resolvedOutputUrl = FilmicCaptureCache.resolveSandboxUrl(request.outputUrl)
    guard resolvedSourceUrl.standardizedFileURL != resolvedOutputUrl.standardizedFileURL else {
      throw FilmicCameraError.invalidArgument(
        "Output clip path must differ from source negative path: \(resolvedOutputUrl.path)")
    }
    let outputDir = resolvedOutputUrl.deletingLastPathComponent()
    try FileManager.default.createDirectory(at: outputDir, withIntermediateDirectories: true)
    try FilmicStorageGuard.ensureDevelopSpace(in: outputDir, sourceUrl: resolvedSourceUrl)
    let ext =
      resolvedOutputUrl.pathExtension.isEmpty ? Self.mp4Extension : resolvedOutputUrl.pathExtension
    let stagingUrl = outputDir.appendingPathComponent(
      "\(resolvedOutputUrl.lastPathComponent).part.\(ext)")
    let asset = AVURLAsset(url: resolvedSourceUrl)
    guard let videoTrack = asset.tracks(withMediaType: .video).first else {
      throw FilmicCameraError.invalidArgument(
        "Negative has no video track: \(resolvedSourceUrl.path)")
    }
    let audioTrack = asset.tracks(withMediaType: .audio).first
    let size = videoTrack.naturalSize
    let width = Int(size.width.rounded())
    let height = Int(size.height.rounded())
    guard width > 0, height > 0 else {
      throw FilmicCameraError.invalidArgument("Negative has no frame size")
    }

    let timeline = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: CMTimeGetSeconds(asset.duration),
      trimStartMs: request.trimStartMs,
      trimEndMs: request.trimEndMs,
      playbackSpeed: request.playbackSpeed,
      recipeJson: request.recipeJson
    )
    let effectiveRecipeJson = timeline.mergedRecipeJson(
      request.recipeJson,
      nominalFps: Double(videoTrack.nominalFrameRate),
      trackTransform: videoTrack.preferredTransform
    )
    let effectiveTransfer = Self.resolveTrackTransfer(
      track: videoTrack,
      requested: request.transfer
    )
    let session = try engine.begin(
      recipeJson: effectiveRecipeJson, stockName: request.stockName,
      transfer: effectiveTransfer, width: width, height: height)
    defer { engine.end(session) }

    do {
      let (reader, videoOutput, passthroughAudioOutput) = try Self.makeReader(
        asset: asset, videoTrack: videoTrack, audioTrack: audioTrack,
        transfer: effectiveTransfer, timeline: timeline)
      let retimedAudio = timeline.hasCustomSpeed
        ? Self.makeRetimedAudioReader(asset: asset, audioTrack: audioTrack, timeline: timeline)
        : nil
      let activeAudioReader = retimedAudio?.reader ?? reader
      let activeAudioOutput: AVAssetReaderOutput? = retimedAudio?.output ?? passthroughAudioOutput
      let isAudioRetimed = retimedAudio != nil
      let (writer, videoInput, adaptor, audioInput) = try Self.makeWriter(
        outputUrl: stagingUrl, sourceAsset: asset, videoTrack: videoTrack, audioTrack: audioTrack,
        hasAudioReader: activeAudioOutput != nil, retimeAudioToAac: isAudioRetimed,
        width: width, height: height, outputColorProfile: request.outputColorProfile)

      guard reader.startReading() else {
        throw FilmicCameraError.captureFailed(
          "Cannot read negative: \(reader.error?.localizedDescription ?? "unknown error")")
      }
      if let retimedReader = retimedAudio?.reader, !retimedReader.startReading() {
        retimedAudio?.stretcher.close()
        NSLog(
          "FilmicVideoDeveloper: retimed audio reader failed (%@); continuing video-only",
          retimedReader.error?.localizedDescription ?? "unknown")
      }
      guard writer.startWriting() else {
        reader.cancelReading()
        retimedAudio?.reader.cancelReading()
        retimedAudio?.stretcher.close()
        throw FilmicCameraError.captureFailed(
          "Cannot write positive: \(writer.error?.localizedDescription ?? "unknown error")")
      }
      writer.startSession(atSourceTime: .zero)

      let stats = VideoPumpStats()
      let failure = FailureBox()
      let group = DispatchGroup()

      let videoQueue = DispatchQueue(label: "\(Self.queueLabel).video", qos: .utility)
      let leaveVideo = OnceGroupLeave(group: group)
      pumpVideoSamples(
        request: request, engine: engine, session: session, transfer: effectiveTransfer,
        timeline: timeline, reader: reader, videoOutput: videoOutput,
        videoInput: videoInput, adaptor: adaptor, writer: writer, stats: stats,
        failure: failure, videoQueue: videoQueue, leaveGuard: leaveVideo)

      var audioQueue: DispatchQueue?
      var leaveAudio: OnceGroupLeave?
      if let audioInput = audioInput, let audioOutput = activeAudioOutput {
        let aQueue = DispatchQueue(label: "\(Self.queueLabel).audio", qos: .utility)
        let aLeave = OnceGroupLeave(group: group)
        audioQueue = aQueue
        leaveAudio = aLeave
        pumpAudioSamples(
          jobId: request.jobId, timeline: timeline, reader: activeAudioReader, audioInput: audioInput,
          audioOutput: audioOutput, tonbandStretcher: retimedAudio?.stretcher, writer: writer,
          failure: failure, audioQueue: aQueue, leaveGuard: aLeave)
      }

      waitForPumpsWithAbortWatchdog(
        jobId: request.jobId,
        reader: reader,
        writer: writer,
        failure: failure,
        group: group,
        videoQueue: videoQueue,
        leaveVideo: leaveVideo,
        audioQueue: audioQueue,
        leaveAudio: leaveAudio
      )
      retimedAudio?.reader.cancelReading()
      retimedAudio?.stretcher.close()

      try Self.finalizeReadingAndWriting(reader: reader, writer: writer, failure: failure)
      guard stats.frames > 0 else {
        throw FilmicCameraError.captureFailed("Video development decoded 0 frames")
      }
      let attrs = try FileManager.default.attributesOfItem(atPath: stagingUrl.path)
      let byteCount = (attrs[.size] as? NSNumber)?.int64Value ?? 0
      guard byteCount > 0 else {
        throw FilmicCameraError.captureFailed("Video development produced 0 bytes")
      }
      let fm = FileManager.default
      let committedUrl: URL
      if fm.fileExists(atPath: resolvedOutputUrl.path) {
        committedUrl = try fm.replaceItemAt(resolvedOutputUrl, withItemAt: stagingUrl) ?? resolvedOutputUrl
      } else {
        try fm.moveItem(at: stagingUrl, to: resolvedOutputUrl)
        committedUrl = resolvedOutputUrl
      }
      let posterBmp = Self.extractPosterBmp(
        from: committedUrl,
        fallbackBuffer: stats.firstGradedBuffer
      )
      let elapsed = CFAbsoluteTimeGetCurrent() - started
      NSLog(
        "FilmicVideoDeveloper: %d frames %dx%d (%@) in %.1fs (%.1f fps, grade %.0f ms/frame)",
        stats.frames, width, height, request.outputColorProfile.rawValue, elapsed,
        Double(stats.frames) / max(elapsed, Self.minDurationSeconds),
        stats.gradeSeconds * Self.millisPerSecond / Double(max(stats.frames, 1)))
      return Result(
        outputUrl: committedUrl,
        frames: stats.frames,
        elapsedSeconds: elapsed,
        posterBmp: posterBmp,
        outputColorProfile: request.outputColorProfile
      )
    } catch {
      Self.removeItemIfExists(at: stagingUrl)
      throw error
    }
  }

  /// Waits for both reader/writer pumps without ever deadlocking if either `AVAssetReader` or
  /// `AVAssetWriter` fails, stalls on error, or is cancelled mid-stream. Serializes forced
  /// `leaveOnce()` calls onto each pump's serial queue so `engine.end(session)` cannot race
  /// an in-flight grading call.
  private func waitForPumpsWithAbortWatchdog(
    jobId: String,
    reader: AVAssetReader,
    writer: AVAssetWriter,
    failure: FailureBox,
    group: DispatchGroup,
    videoQueue: DispatchQueue,
    leaveVideo: OnceGroupLeave,
    audioQueue: DispatchQueue?,
    leaveAudio: OnceGroupLeave?
  ) {
    var didSignalAbort = false
    while group.wait(timeout: .now() + .milliseconds(Self.pumpWatchdogIntervalMs)) == .timedOut {
      let aborted =
        failure.value != nil
        || isCancelled(jobId)
        || reader.status == .failed
        || reader.status == .cancelled
        || writer.status == .failed
        || writer.status == .cancelled
      guard aborted, !didSignalAbort else { continue }
      didSignalAbort = true
      if isCancelled(jobId) {
        failure.setIfEmpty(FilmicCameraError.captureFailed("Development cancelled"))
      } else if reader.status == .failed {
        failure.setIfEmpty(
          FilmicCameraError.captureFailed(
            "Decoding failed: \(reader.error?.localizedDescription ?? "unknown error")"))
      } else if writer.status == .failed {
        failure.setIfEmpty(
          FilmicCameraError.captureFailed(
            "Encoding failed: \(writer.error?.localizedDescription ?? "unknown error")"))
      } else {
        failure.setIfEmpty(FilmicCameraError.captureFailed("Video development aborted"))
      }
      reader.cancelReading()
      writer.cancelWriting()
      videoQueue.async {
        leaveVideo.leaveOnce()
      }
      if let audioQueue = audioQueue, let leaveAudio = leaveAudio {
        audioQueue.async {
          leaveAudio.leaveOnce()
        }
      }
    }
  }

  private func pumpVideoSamples(
    request: Request,
    engine: FilmicRustVideoDevelopBridge,
    session: OpaquePointer,
    transfer: Transfer,
    timeline: FilmicVideoTimelineRange,
    reader: AVAssetReader,
    videoOutput: AVAssetReaderTrackOutput,
    videoInput: AVAssetWriterInput,
    adaptor: AVAssetWriterInputPixelBufferAdaptor,
    writer: AVAssetWriter,
    stats: VideoPumpStats,
    failure: FailureBox,
    videoQueue: DispatchQueue,
    leaveGuard: OnceGroupLeave
  ) {
    videoInput.requestMediaDataWhenReady(on: videoQueue) {
      guard !leaveGuard.hasLeft else { return }
      while videoInput.isReadyForMoreMediaData {
        if !self.waitForVideoDevelopmentSlot(jobId: request.jobId, failure: failure) {
          failure.setIfEmpty(FilmicCameraError.captureFailed("Development cancelled"))
          Self.finishInputIfWriting(videoInput, writer: writer)
          leaveGuard.leaveOnce()
          return
        }
        if failure.value != nil || self.isCancelled(request.jobId) {
          failure.setIfEmpty(FilmicCameraError.captureFailed("Development cancelled"))
          Self.finishInputIfWriting(videoInput, writer: writer)
          leaveGuard.leaveOnce()
          return
        }
        if reader.status == .failed {
          failure.setIfEmpty(
            FilmicCameraError.captureFailed(
              "Decoding failed: \(reader.error?.localizedDescription ?? "unknown error")"))
          Self.finishInputIfWriting(videoInput, writer: writer)
          leaveGuard.leaveOnce()
          return
        }
        if writer.status != .writing {
          failure.setIfEmpty(
            FilmicCameraError.captureFailed(
              "Encoding stopped: \(writer.error?.localizedDescription ?? "status \(writer.status.rawValue)")"))
          leaveGuard.leaveOnce()
          return
        }
        guard let sample = videoOutput.copyNextSampleBuffer(),
          let source = CMSampleBufferGetImageBuffer(sample)
        else {
          if reader.status == .failed {
            failure.setIfEmpty(
              FilmicCameraError.captureFailed(
                "Decoding failed: \(reader.error?.localizedDescription ?? "unknown error")"))
          }
          Self.finishInputIfWriting(videoInput, writer: writer)
          leaveGuard.leaveOnce()
          return
        }
        let pts = CMSampleBufferGetPresentationTimeStamp(sample)
        do {
          guard let pool = adaptor.pixelBufferPool else {
            throw FilmicCameraError.captureFailed("Writer has no pixel buffer pool")
          }
          var output: CVPixelBuffer?
          let poolStatus = CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &output)
          guard poolStatus == kCVReturnSuccess, let graded = output else {
            throw FilmicCameraError.captureFailed(
              "Cannot allocate a graded frame (CVReturn \(poolStatus))")
          }
          let frameIndex = timeline.rustFrameIndex(forTrimmedOutputOrdinal: stats.frames)
          let gradeStart = CFAbsoluteTimeGetCurrent()
          try engine.develop(
            session: session, source: source, transfer: transfer,
            into: graded, frameIndex: frameIndex)
          stats.gradeSeconds += CFAbsoluteTimeGetCurrent() - gradeStart
          Self.attachColorTags(for: request.outputColorProfile, to: graded)
          if stats.firstGradedBuffer == nil {
            stats.firstGradedBuffer = graded
          }
          let outputPts = timeline.scaledPresentationTime(
            for: pts,
            previousOutputPts: stats.lastOutputPts
          )
          guard adaptor.append(graded, withPresentationTime: outputPts) else {
            throw FilmicCameraError.captureFailed(
              "Encoder rejected frame \(stats.frames): \(writer.error?.localizedDescription ?? "unknown")")
          }
          stats.lastOutputPts = outputPts
          stats.frames += 1
          self.setProgress(request.jobId, timeline.progressFraction(for: pts))
        } catch {
          failure.setIfEmpty(error)
          Self.finishInputIfWriting(videoInput, writer: writer)
          leaveGuard.leaveOnce()
          return
        }
      }
      if failure.value != nil || self.isCancelled(request.jobId)
        || reader.status == .failed || writer.status == .failed || writer.status == .cancelled
      {
        Self.finishInputIfWriting(videoInput, writer: writer)
        leaveGuard.leaveOnce()
      }
    }
  }

  private static func finishInputIfWriting(_ input: AVAssetWriterInput, writer: AVAssetWriter) {
    if writer.status == .writing {
      input.markAsFinished()
    }
  }

  private static func attachColorTags(
    for profile: OutputColorProfile,
    to pixelBuffer: CVPixelBuffer
  ) {
    switch profile {
    case .sdrBt709:
      CVBufferSetAttachment(
        pixelBuffer,
        kCVImageBufferColorPrimariesKey,
        kCVImageBufferColorPrimaries_ITU_R_709_2,
        .shouldPropagate
      )
      CVBufferSetAttachment(
        pixelBuffer,
        kCVImageBufferTransferFunctionKey,
        kCVImageBufferTransferFunction_ITU_R_709_2,
        .shouldPropagate
      )
      CVBufferSetAttachment(
        pixelBuffer,
        kCVImageBufferYCbCrMatrixKey,
        kCVImageBufferYCbCrMatrix_ITU_R_709_2,
        .shouldPropagate
      )
    }
  }

  private static func finalizeReadingAndWriting(
    reader: AVAssetReader,
    writer: AVAssetWriter,
    failure: FailureBox
  ) throws {
    if let failure = failure.value {
      reader.cancelReading()
      writer.cancelWriting()
      throw failure
    }
    if reader.status == .failed {
      writer.cancelWriting()
      throw FilmicCameraError.captureFailed(
        "Decoding failed: \(reader.error?.localizedDescription ?? "unknown error")")
    }
    switch writer.status {
    case .writing:
      break
    case .completed:
      return
    case .failed:
      reader.cancelReading()
      throw writer.error
        ?? FilmicCameraError.captureFailed("Encoding failed: unknown AVAssetWriter error")
    case .cancelled:
      reader.cancelReading()
      throw writer.error ?? FilmicCameraError.captureFailed("Encoding cancelled")
    case .unknown:
      reader.cancelReading()
      writer.cancelWriting()
      throw FilmicCameraError.captureFailed("Encoding did not start")
    @unknown default:
      reader.cancelReading()
      writer.cancelWriting()
      throw writer.error
        ?? FilmicCameraError.captureFailed(
          "Encoding failed with unexpected writer status \(writer.status.rawValue)")
    }
    let finished = DispatchSemaphore(value: 0)
    writer.finishWriting { finished.signal() }
    finished.wait()
    guard writer.status == .completed else {
      throw writer.error
        ?? FilmicCameraError.captureFailed("Encoding failed: unknown AVAssetWriter error")
    }
  }

  private static func extractPosterBmp(
    from videoUrl: URL,
    fallbackBuffer: CVPixelBuffer?
  ) -> Data? {
    let asset = AVURLAsset(url: videoUrl)
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.requestedTimeToleranceBefore = posterTimeTolerance
    generator.requestedTimeToleranceAfter = posterTimeTolerance
    generator.maximumSize = CGSize(
      width: Double(maxPosterEdge),
      height: Double(maxPosterEdge)
    )
    typealias Poster = (rgb: [UInt8], width: Int, height: Int)
    var candidates: [() -> Poster?] = FilmicPosterQuality.candidateTimes(
      durationSeconds: CMTimeGetSeconds(asset.duration)
    ).map { seconds in
      {
        let time = CMTime(seconds: seconds, preferredTimescale: posterTimescale)
        guard let cgImage = try? generator.copyCGImage(at: time, actualTime: nil) else {
          return nil
        }
        return extractCgImageRgb(cgImage)
      }
    }
    if let buffer = fallbackBuffer {
      candidates.append {
        extractPixelBufferRgb(buffer)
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
      return nil
    }
    return FilmicRustBridge.encodeRgbToBmp(
      rgb: chosen.rgb, width: chosen.width, height: chosen.height)
  }

  private static func extractCgImageRgb(_ cgImage: CGImage) -> (rgb: [UInt8], width: Int, height: Int)? {
    let (w, h) = FilmicRustBridge.fitDimensionsWithin(
      srcWidth: max(1, cgImage.width),
      srcHeight: max(1, cgImage.height),
      maxWidth: maxPosterEdge,
      maxHeight: maxPosterEdge
    )
    var rgba = [UInt8](repeating: 0, count: w * h * rgbaChannels)
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    let rendered = rgba.withUnsafeMutableBytes { ptr -> Bool in
      guard let base = ptr.baseAddress,
        let ctx = CGContext(
          data: base,
          width: w,
          height: h,
          bitsPerComponent: bitsPerComponent,
          bytesPerRow: w * rgbaChannels,
          space: colorSpace,
          bitmapInfo: bitmapInfo
        )
      else { return false }
      ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: w, height: h))
      return true
    }
    guard rendered else { return nil }
    let rgb = FilmicRustBridge.unpackRgbaToRgb(rgba: rgba, width: w, height: h)
    return (rgb, w, h)
  }

  private static func extractPixelBufferRgb(
    _ pixelBuffer: CVPixelBuffer
  ) -> (rgb: [UInt8], width: Int, height: Int)? {
    let srcW = CVPixelBufferGetWidth(pixelBuffer)
    let srcH = CVPixelBufferGetHeight(pixelBuffer)
    guard srcW > 0, srcH > 0 else { return nil }
    let (w, h) = FilmicRustBridge.fitDimensionsWithin(
      srcWidth: srcW,
      srcHeight: srcH,
      maxWidth: maxPosterEdge,
      maxHeight: maxPosterEdge
    )
    CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(pixelBuffer)?.assumingMemoryBound(to: UInt8.self)
    else { return nil }
    let stride = CVPixelBufferGetBytesPerRow(pixelBuffer)
    let byteCount = max(stride * srcH, CVPixelBufferGetDataSize(pixelBuffer))
    var rgb = [UInt8](repeating: 0, count: w * h * rgbChannels)
    guard FilmicRustBridge.bgraToRgbAndPublish(
      srcBase: base,
      srcByteCount: byteCount,
      srcWidth: srcW,
      srcHeight: srcH,
      srcRowStride: stride,
      dstRgb: &rgb,
      targetWidth: w,
      targetHeight: h,
      sensorOrientationDegrees: 0,
      mirrorHorizontal: false,
      cropFactor: FilmicCaptureConstants.minCropFactor
    ) else { return nil }
    return (rgb, w, h)
  }

  private static func makeReader(
    asset: AVAsset,
    videoTrack: AVAssetTrack,
    audioTrack: AVAssetTrack?,
    transfer: Transfer,
    timeline: FilmicVideoTimelineRange
  ) throws -> (AVAssetReader, AVAssetReaderTrackOutput, AVAssetReaderTrackOutput?) {
    let reader = try AVAssetReader(asset: asset)
    if let trimRange = timeline.readerTimeRange {
      reader.timeRange = trimRange
    }
    let inputFormat =
      transfer == .sdr
      ? kCVPixelFormatType_32BGRA : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
    let videoOutput = AVAssetReaderTrackOutput(
      track: videoTrack,
      outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: Int(inputFormat)])
    videoOutput.alwaysCopiesSampleData = false
    guard reader.canAdd(videoOutput) else {
      throw FilmicCameraError.sessionConfigureFailed("Reader rejected the negative's video track")
    }
    reader.add(videoOutput)
    var audioOutput: AVAssetReaderTrackOutput?
    if timeline.preservesAudioPassthrough, let audioTrack = audioTrack {
      let output = AVAssetReaderTrackOutput(track: audioTrack, outputSettings: nil)
      if reader.canAdd(output) {
        reader.add(output)
        audioOutput = output
      }
    }
    return (reader, videoOutput, audioOutput)
  }

  private static func makeRetimedAudioReader(
    asset: AVAsset,
    audioTrack: AVAssetTrack?,
    timeline: FilmicVideoTimelineRange
  ) -> (reader: AVAssetReader, output: AVAssetReaderTrackOutput, stretcher: FilmicTonbandAudioStretcher)? {
    guard let audioTrack = audioTrack else { return nil }
    let sourceRange = timeline.readerTimeRange ?? CMTimeRange(start: .zero, duration: asset.duration)
    guard sourceRange.duration.isValid, sourceRange.duration.seconds > 0 else { return nil }
    guard
      let stretcher = FilmicTonbandAudioStretcher(
        playbackSpeed: timeline.playbackSpeed,
        maxOutputDurationSeconds: timeline.scaledOutputDurationSeconds
      )
    else {
      return nil
    }
    do {
      let reader = try AVAssetReader(asset: asset)
      if let range = timeline.readerTimeRange {
        reader.timeRange = range
      }
      let output = AVAssetReaderTrackOutput(
        track: audioTrack,
        outputSettings: FilmicTonbandAudioStretcher.readerOutputSettings
      )
      output.alwaysCopiesSampleData = false
      guard reader.canAdd(output) else {
        stretcher.close()
        return nil
      }
      reader.add(output)
      return (reader, output, stretcher)
    } catch {
      stretcher.close()
      NSLog("FilmicVideoDeveloper: failed creating tonband audio reader: %@", error.localizedDescription)
      return nil
    }
  }

  private static func colorProperties(for profile: OutputColorProfile) -> [String: Any] {
    switch profile {
    case .sdrBt709:
      return [
        AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
        AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
      ]
    }
  }

  static func preservedWriterMetadata(
    fromItems sourceItems: [AVMetadataItem],
    outputFileType: AVFileType
  ) -> [AVMetadataItem] {
    var items: [AVMetadataItem] = []
    for source in sourceItems {
      guard let commonKey = source.commonKey else { continue }
      switch commonKey {
      case .commonKeyLocation:
        guard
          let locationStr = source.stringValue?.trimmingCharacters(in: .whitespacesAndNewlines),
          !locationStr.isEmpty
        else { continue }
        let item = AVMutableMetadataItem()
        if outputFileType == .mov {
          item.identifier = .quickTimeMetadataLocationISO6709
          item.dataType = kCMMetadataDataType_QuickTimeMetadataLocation_ISO6709 as String
        } else {
          item.identifier = .quickTimeUserDataLocationISO6709
          item.dataType = kCMMetadataBaseDataType_UTF8 as String
        }
        item.value = locationStr as NSString
        items.append(item)
      case .commonKeyCreationDate:
        guard let value = source.value else { continue }
        let item = AVMutableMetadataItem()
        item.identifier = .commonIdentifierCreationDate
        item.value = value
        items.append(item)
      default:
        continue
      }
    }
    return items
  }

  static func preservedWriterMetadata(
    from asset: AVAsset,
    outputFileType: AVFileType
  ) -> [AVMetadataItem] {
    preservedWriterMetadata(fromItems: asset.commonMetadata, outputFileType: outputFileType)
  }

  private static func makeWriter(
    outputUrl: URL,
    sourceAsset: AVAsset,
    videoTrack: AVAssetTrack,
    audioTrack: AVAssetTrack?,
    hasAudioReader: Bool,
    retimeAudioToAac: Bool = false,
    width: Int,
    height: Int,
    outputColorProfile: OutputColorProfile
  ) throws -> (AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterInput?) {
    removeItemIfExists(at: outputUrl)
    let outputFileType: AVFileType =
      outputUrl.pathExtension.lowercased() == mp4Extension ? .mp4 : .mov
    let writer = try AVAssetWriter(outputURL: outputUrl, fileType: outputFileType)
    let preservedMetadata = preservedWriterMetadata(
      from: sourceAsset, outputFileType: outputFileType)
    if !preservedMetadata.isEmpty {
      writer.metadata = writer.metadata + preservedMetadata
    }
    writer.movieFragmentInterval = FilmicVideoBitrate.movieFragmentInterval
    let codec: AVVideoCodecType = supportsHevc ? .hevc : .h264
    let nominalFps = max(1, Int(videoTrack.nominalFrameRate.rounded()))
    let scaledBitRate = Double(
      FilmicVideoBitrate.targetBitsPerSecond(
        width: width,
        height: height,
        fps: nominalFps,
        is10BitLog: outputColorProfile.isHdr10Bit,
        codec: codec
      ))
    let bitRate = max(Double(videoTrack.estimatedDataRate), max(scaledBitRate, minVideoBitRate))
    let compressionProps: [String: Any] = [AVVideoAverageBitRateKey: bitRate]
    let videoInput = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: codec,
        AVVideoWidthKey: width,
        AVVideoHeightKey: height,
        AVVideoColorPropertiesKey: colorProperties(for: outputColorProfile),
        AVVideoCompressionPropertiesKey: compressionProps,
      ])
    videoInput.transform = videoTrack.preferredTransform
    videoInput.expectsMediaDataInRealTime = false
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
        kCVPixelBufferWidthKey as String: width,
        kCVPixelBufferHeightKey as String: height,
        kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      ])
    guard writer.canAdd(videoInput) else {
      throw FilmicCameraError.sessionConfigureFailed("Writer rejected the graded video track")
    }
    writer.add(videoInput)
    var audioInput: AVAssetWriterInput?
    if hasAudioReader, let audioTrack = audioTrack {
      let input: AVAssetWriterInput
      if retimeAudioToAac {
        input = AVAssetWriterInput(
          mediaType: .audio,
          outputSettings: FilmicTonbandAudioStretcher.writerAacSettings
        )
      } else {
        let hint = audioTrack.formatDescriptions.first.map { $0 as! CMFormatDescription }
        input = AVAssetWriterInput(mediaType: .audio, outputSettings: nil, sourceFormatHint: hint)
      }
      input.expectsMediaDataInRealTime = false
      if writer.canAdd(input) {
        writer.add(input)
        audioInput = input
      }
    }
    return (writer, videoInput, adaptor, audioInput)
  }

  private func pumpAudioSamples(
    jobId: String,
    timeline: FilmicVideoTimelineRange,
    reader: AVAssetReader,
    audioInput: AVAssetWriterInput,
    audioOutput: AVAssetReaderOutput,
    tonbandStretcher: FilmicTonbandAudioStretcher?,
    writer: AVAssetWriter,
    failure: FailureBox,
    audioQueue: DispatchQueue,
    leaveGuard: OnceGroupLeave
  ) {
    func stopPump() {
      tonbandStretcher?.close()
      Self.finishInputIfWriting(audioInput, writer: writer)
      leaveGuard.leaveOnce()
    }
    audioInput.requestMediaDataWhenReady(on: audioQueue) {
      guard !leaveGuard.hasLeft else { return }
      while audioInput.isReadyForMoreMediaData {
        if failure.value != nil || self.isCancelled(jobId) {
          stopPump()
          return
        }
        if reader.status == .failed || writer.status != .writing {
          if reader.status == .failed {
            failure.setIfEmpty(
              FilmicCameraError.captureFailed(
                "Audio decode failed: \(reader.error?.localizedDescription ?? "unknown")"))
          }
          stopPump()
          return
        }
        guard let sample = audioOutput.copyNextSampleBuffer() else {
          if let stretcher = tonbandStretcher {
            switch stretcher.flush() {
            case .sample(let tail):
              if !audioInput.append(tail), writer.status == .failed {
                failure.setIfEmpty(
                  FilmicCameraError.captureFailed(
                    "Audio tail append failed: \(writer.error?.localizedDescription ?? "unknown")"))
              }
            case .buffering:
              break
            case .failed(let message):
              failure.setIfEmpty(FilmicCameraError.captureFailed(message))
            }
          }
          stopPump()
          return
        }
        let outSample: CMSampleBuffer
        if let stretcher = tonbandStretcher {
          switch stretcher.process(sampleBuffer: sample) {
          case .sample(let stretched):
            outSample = stretched
          case .buffering:
            continue
          case .failed(let message):
            failure.setIfEmpty(FilmicCameraError.captureFailed(message))
            stopPump()
            return
          }
        } else {
          outSample = timeline.rebaseAudioSampleBuffer(sample)
        }
        if !audioInput.append(outSample) {
          if writer.status == .failed {
            failure.setIfEmpty(
              FilmicCameraError.captureFailed(
                "Audio append failed: \(writer.error?.localizedDescription ?? "unknown")"))
          }
          stopPump()
          return
        }
      }
      if failure.value != nil || self.isCancelled(jobId)
        || reader.status == .failed || writer.status == .failed || writer.status == .cancelled
      {
        stopPump()
      }
    }
  }

  private static var supportsHevc: Bool {
    AVAssetExportSession.allExportPresets().contains(AVAssetExportPresetHEVCHighestQuality)
  }

  private static func removeItemIfExists(at url: URL) {
    guard FileManager.default.fileExists(atPath: url.path) else { return }
    do {
      try FileManager.default.removeItem(at: url)
    } catch {
      NSLog("FilmicVideoDeveloper: failed to remove %@: %@", url.path, error.localizedDescription)
    }
  }

  /// Inspects the source video track's `CMFormatDescription` color tags so that camera
  /// negatives recorded from 8-bit `32BGRA` sRGB buffers are decoded and graded via `.sdr`
  /// (`grade_video_frame_rgb`, matching live viewfinder and still photos) instead of running an
  /// inverse Log curve on standard gamma data. Apple Log clips are recognized by their Log
  /// transfer tag or, when an encoder dropped that tag, by their BT.2020 primaries (which an
  /// sRGB negative never carries).
  static func resolveTrackTransfer(
    track: AVAssetTrack,
    requested: Transfer
  ) -> Transfer {
    guard requested != .sdr else { return .sdr }
    for rawDesc in track.formatDescriptions {
      let desc = rawDesc as! CMFormatDescription
      let transferTag =
        CMFormatDescriptionGetExtension(
          desc, extensionKey: kCMFormatDescriptionExtension_TransferFunction) as? String
      let primariesTag =
        CMFormatDescriptionGetExtension(
          desc, extensionKey: kCMFormatDescriptionExtension_ColorPrimaries) as? String
      var logTag: String?
      if #available(iOS 17.2, macOS 14.2, *) {
        logTag =
          CMFormatDescriptionGetExtension(
            desc, extensionKey: kCMFormatDescriptionExtension_LogTransferFunction) as? String
      }
      NSLog(
        "FilmicVideoDeveloper: negative tags transfer=%@ primaries=%@ log=%@ (requested %d)",
        transferTag ?? "-", primariesTag ?? "-", logTag ?? "-", Int(requested.rawValue))
      if #available(iOS 17.2, macOS 14.2, *),
        logTag == (kCMFormatDescriptionLogTransferFunction_AppleLog as String)
      {
        return .appleLog
      }
      if transferTag == (kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG as String) {
        return requested == .appleLog ? .appleLog : .hlg10
      }
      if requested == .appleLog,
        primariesTag == (kCMFormatDescriptionColorPrimaries_ITU_R_2020 as String)
      {
        return .appleLog
      }
    }
    return .sdr
  }
}

/// First error raised by either the video or the audio pump (they run on separate queues).
private final class FailureBox {
  private let lock = NSLock()
  private var error: Error?

  var value: Error? {
    lock.lock()
    defer { lock.unlock() }
    return error
  }

  func setIfEmpty(_ newError: Error) {
    lock.lock()
    if error == nil { error = newError }
    lock.unlock()
  }
}
