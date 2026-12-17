import AVFoundation
import CoreImage
import Flutter
import Metal
import VideoToolbox

/// iOS `AVAssetWriter` video & 10-bit Log (`HEVC Main10` / `ProRes`) recorder (`S7` & `S7b`).
///
/// Features:
/// - AAC microphone audio from `FilmicRecordingAudioCapture` (only live while recording),
///   on the camera session's clock for A/V sync.
/// - Sensor-native orientation compensation producing upright MP4 output.
/// - Dynamic HEVC Main10 (10-bit Log) and standard H.264 / HEVC SDR codec paths.
final class FilmicVideoRecorder: NSObject {
  private struct ActiveRecording {
    let writer: AVAssetWriter
    let videoInput: AVAssetWriterInput
    /// `nil` for Apple Log clips, whose camera sample buffers are appended untouched.
    let adaptor: AVAssetWriterInputPixelBufferAdaptor?
    let audioInput: AVAssetWriterInput?
    weak var activeSession: ActiveCameraSession?
    let videoUrl: URL
    let xmpSidecarUrl: URL?
    let width: Int
    let height: Int
    let fps: Int
    let deviceRotationDegrees: Int
    let record10BitLog: Bool
    let logSource: String
    /// Sensor-native frames and their display orientation of an Apple Log passthrough clip.
    let passthroughOrientation: FilmicImageOrientation?
    let startedTime: CFAbsoluteTime
    let observers: [NSObjectProtocol]
    var sessionStarted: Bool = false
    var sessionStartPts: CMTime = .invalid
    var lastVideoPts: CMTime = .invalid
    var firstRenderedBuffer: CVPixelBuffer? = nil
    var droppedFrames: Int = 0
  }

  /// A recording finalized because the capture session was interrupted (app backgrounded,
  /// phone call, camera taken by another client) before Dart asked to stop. The result is
  /// delivered to the next `stopRecording` call.
  private final class PendingFinish {
    private let lock = NSLock()
    private var outcome: Result<[String: Any], FilmicCameraError>?
    private var waiters: [(Result<[String: Any], FilmicCameraError>) -> Void] = []

    func resolve(_ value: Result<[String: Any], FilmicCameraError>) {
      lock.lock()
      outcome = value
      let pending = waiters
      waiters.removeAll()
      lock.unlock()
      pending.forEach { $0(value) }
    }

    func whenResolved(_ completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void) {
      lock.lock()
      guard let value = outcome else {
        waiters.append(completion)
        lock.unlock()
        return
      }
      lock.unlock()
      completion(value)
    }
  }

  private static let aacMonoChannelCount = 1
  private static let aacBitRate = 128_000
  private static let prewarmWidth = 1_920
  private static let prewarmHeight = 1_080
  private static let prewarmFps = 30
  private static let prewarmLock = NSLock()
  private static var didPrewarmCodecs = false
  private static let minStopDurationMs = 33
  static let millisPerSecond = 1_000.0
  static let posterTimeTolerance = CMTime(value: 1, timescale: 10)
  static let posterTimescale: CMTimeScale = 600

  /// Pre-warms VideoToolbox HEVC Main10 and CoreAudio AAC encoder plugins once in the
  /// background when entering video mode so the first record press starts promptly without
  /// activating the microphone or blocking `sessionQueue`.
  static func prewarmCodecsIfNeeded() {
    prewarmLock.lock()
    if didPrewarmCodecs {
      prewarmLock.unlock()
      return
    }
    didPrewarmCodecs = true
    prewarmLock.unlock()

    DispatchQueue.global(qos: .utility).async {
      let tempUrl = FileManager.default.temporaryDirectory
        .appendingPathComponent("filmic_codec_prewarm_\(UUID().uuidString).mov")
      defer { removeItemIfExists(at: tempUrl) }
      let writer: AVAssetWriter
      do {
        (writer, _) = try FilmicLogRecording.makeWriter(
          videoUrl: tempUrl,
          width: prewarmWidth,
          height: prewarmHeight,
          fps: prewarmFps,
          transform: .identity)
      } catch {
        NSLog("FilmicVideoRecorder: codec prewarm skipped: %@", error.localizedDescription)
        return
      }
      let audioSettings: [String: Any] = [
        AVFormatIDKey: kAudioFormatMPEG4AAC,
        AVNumberOfChannelsKey: aacMonoChannelCount,
        AVSampleRateKey: FilmicRecordingAudioCapture.defaultSampleRate,
        AVEncoderBitRateKey: aacBitRate,
      ]
      let audioInput = AVAssetWriterInput(mediaType: .audio, outputSettings: audioSettings)
      audioInput.expectsMediaDataInRealTime = true
      if writer.canAdd(audioInput) {
        writer.add(audioInput)
      }
      if writer.startWriting() {
        writer.cancelWriting()
      }
    }
  }

  private var active: ActiveRecording?
  private var pendingFinish: PendingFinish?
  private let recorderLock = NSLock()
  /// Microphone for the active recording; started after the writer, stopped outside
  /// `recorderLock` (its tap appends under that lock).
  private let audioCapture = FilmicRecordingAudioCapture()
  /// One context for every recorded frame and the poster fallback (never per frame).
  private let ciContext: CIContext = {
    if let mtlDevice = MTLCreateSystemDefaultDevice() {
      return CIContext(mtlDevice: mtlDevice, options: [
        .workingColorSpace: NSNull(),
        .priorityRequestLow: false,
      ])
    } else {
      return CIContext(options: [
        .workingColorSpace: NSNull(),
        .useSoftwareRenderer: false,
        .priorityRequestLow: false,
      ])
    }
  }()
  private var currentCropFactor: Double = FilmicCaptureConstants.minCropFactor
  private var isFrontCamera: Bool = false

  func setCropFactor(_ factor: Double) {
    let clamped = factor.isFinite
      ? max(FilmicCaptureConstants.minCropFactor, factor)
      : FilmicCaptureConstants.minCropFactor
    recorderLock.lock()
    defer { recorderLock.unlock() }
    currentCropFactor = clamped
  }

  func setFrontCamera(_ isFront: Bool) {
    recorderLock.lock()
    defer { recorderLock.unlock() }
    isFrontCamera = isFront
  }

  var isRecording: Bool {
    recorderLock.lock()
    defer { recorderLock.unlock() }
    return active != nil
  }

  /// Latest live microphone `(rmsLinear, peakLinear)` in `0.0...1.0` while recording with audio.
  func latestLiveAudioAmplitude() -> (rms: Double, peak: Double)? {
    guard isRecording else { return nil }
    return audioCapture.latestLiveAmplitude()
  }

  func startRecording(
    args: FilmicChannelArgs,
    activeSession: ActiveCameraSession,
    locationOverride: FilmicVideoLocationMetadata? = nil
  ) throws -> [String: Any] {
    let width = try args.requireInt(FilmicCameraArg.width)
    let height = try args.requireInt(FilmicCameraArg.height)
    let requestedFps = try args.requireInt(FilmicCameraArg.fps)
    let orientationDegrees = (try args.optionalInt(FilmicCameraArg.orientationDegrees)) ?? 0
    let record10BitLog = (try args.optionalBool(FilmicCameraArg.record10BitLog)) ?? false
    let logSource =
      (try args.optionalString(FilmicCameraArg.logSource)) ?? LogSourceWire.none.rawValue
    let recipeJson = try args.optionalString(FilmicCameraArg.recipeJson)
    let enableAudio = (try args.optionalBool(FilmicCameraArg.enableAudio)) ?? true
    let audioInputModeWire = try args.optionalString(FilmicCameraArg.audioInputMode)
    let requestedExposureNs = try args.optionalInt64(FilmicCameraArg.exposureTimeNs)
    let lock180ShutterAngle =
      (try args.optionalBool(FilmicCameraArg.lock180ShutterAngle)) ?? false
    let stabilizationWire = try args.optionalString(FilmicCameraArg.videoStabilizationMode)
    let locationMetadata: FilmicVideoLocationMetadata?
    if let override = locationOverride {
      locationMetadata = override
    } else {
      locationMetadata = FilmicVideoLocationMetadata(
        latitudeDeg: try args.optionalDouble(FilmicCameraArg.gpsLatitude),
        longitudeDeg: try args.optionalDouble(FilmicCameraArg.gpsLongitude),
        altitudeM: try args.optionalDouble(FilmicCameraArg.gpsAltitude)
      )
    }
    let clipDirectory = try Self.clipDirectory(
      requested: args.optionalString(FilmicCameraArg.outputDirectory))
    try FilmicStorageGuard.ensureRecordingSpace(in: clipDirectory)

    if record10BitLog && (logSource == LogSourceWire.none.rawValue || logSource.isEmpty) {
      throw FilmicCameraError.invalidArgument(
        "S7b: 10-bit Log recording on iOS requires appleLog"
      )
    }
    // Real Log only: an Apple Log clip needs the session in Apple Log mode; anything else is
    // recorded (and reported) as an SDR negative, which is graded in post as well.
    let recordAppleLog =
      record10BitLog && logSource == LogSourceWire.appleLog.rawValue
      && activeSession.appleLogMode != nil
    if record10BitLog && !recordAppleLog {
      NSLog("FilmicVideoRecorder: Apple Log is not active on this camera; recording SDR")
    }

    stopSilently()

    let stabilization = FilmicVideoStabilizationWire(
      wireOrDefault: stabilizationWire,
      fallback: .standard
    )
    let fps: Int
    if recordAppleLog {
      activeSession.applyAppleLogRecordingControls(
        stabilizationMode: stabilization,
        lock180ShutterAngle: lock180ShutterAngle,
        lockedExposureTimeNs: requestedExposureNs
      )
      fps = requestedFps
    } else {
      let sdrConfig = FilmicSdrVideoConfig(
        targetFps: requestedFps,
        lock180ShutterAngle: lock180ShutterAngle,
        lockedExposureTimeNs: requestedExposureNs,
        stabilizationMode: stabilization
      )
      fps = activeSession.applySdrVideoControls(sdrConfig)
    }

    let timestamp = Int64(Date().timeIntervalSince1970 * Self.millisPerSecond)
    let suffix = recordAppleLog ? FilmicLogRecording.fileSuffix : "sdr"
    let fileExtension = recordAppleLog ? FilmicLogRecording.fileExtension : "mp4"
    let videoUrl = clipDirectory.appendingPathComponent(
      "filmic_ios_\(timestamp)_\(suffix).\(fileExtension)")
    let xmpUrl: URL? =
      (recordAppleLog || (recipeJson != nil && !(recipeJson?.isEmpty ?? true)))
      ? clipDirectory.appendingPathComponent("filmic_ios_\(timestamp)_\(suffix).xmp")
      : nil

    let rotation = FilmicQuarterTurn(normalizingDegrees: orientationDegrees)
    let writer: AVAssetWriter
    let videoInput: AVAssetWriterInput
    let adaptor: AVAssetWriterInputPixelBufferAdaptor?
    let target: (width: Int, height: Int)
    let passthroughOrientation: FilmicImageOrientation?
    do {
      if recordAppleLog {
        let isFront = activeSession.facing == .front
        let orientation = FilmicRecordingGeometry.recordingOrientation(
          sensorOrientationDegrees: isFront
            ? FilmicIosCaptureConstants.frontSensorOrientationDegrees
            : FilmicIosCaptureConstants.backSensorOrientationDegrees,
          mirrorHorizontally: isFront,
          deviceRotationDegrees: rotation.degrees)
        let sensor = CMVideoFormatDescriptionGetDimensions(
          activeSession.device.activeFormat.formatDescription)
        (writer, videoInput) = try FilmicLogRecording.makeWriter(
          videoUrl: videoUrl, width: Int(sensor.width), height: Int(sensor.height), fps: fps,
          transform: FilmicRecordingGeometry.trackTransform(
            for: orientation, width: Int(sensor.width), height: Int(sensor.height)))
        adaptor = nil
        target = orientation.outputSize(width: Int(sensor.width), height: Int(sensor.height))
        passthroughOrientation = orientation
      } else {
        target = FilmicRecordingGeometry.writerDimensions(
          requestedWidth: width, requestedHeight: height, deviceRotationDegrees: rotation.degrees)
        (writer, videoInput, adaptor) = try Self.makeVideoWriterAndInput(
          videoUrl: videoUrl,
          width: target.width,
          height: target.height,
          fps: fps
        )
        passthroughOrientation = nil
      }
    } catch {
      Self.clearRecordingControls(on: activeSession, recordAppleLog: recordAppleLog)
      throw error
    }

    // Honor `enableAudio == false` strictly: never touch AVAudioSession or attach an audio track.
    let micAuthorized = audioCapture.isMicrophoneAuthorized
    var audioInput: AVAssetWriterInput?
    if enableAudio && micAuthorized {
      let audioMode = FilmicRecordingAudioCapture.AudioCaptureMode.resolve(
        audioInputModeWire: audioInputModeWire
      )
      if let preparedAudio = audioCapture.prepareSync(mode: audioMode) {
        audioInput = makeAudioWriterInput(
          writer: writer,
          sampleRate: preparedAudio.sampleRate,
          channelCount: preparedAudio.channelCount
        )
        if audioInput == nil {
          audioCapture.stop()
        }
      }
    }

    locationMetadata?.attach(to: writer)
    guard writer.startWriting() else {
      if audioInput != nil {
        audioCapture.stop()
      }
      Self.clearRecordingControls(on: activeSession, recordAppleLog: recordAppleLog)
      throw FilmicCameraError.captureFailed(
        writer.error?.localizedDescription ?? "AVAssetWriter failed to start"
      )
    }

    let effectiveLogSource = recordAppleLog ? logSource : LogSourceWire.none.rawValue
    do {
      if let xmpUrl = xmpUrl,
        let xmpData = FilmicRustBridge.buildVideoXmpSidecar(
          recipeJson: recipeJson ?? "{}",
          logSource: effectiveLogSource,
          width: target.width,
          height: target.height,
          fps: fps
        )
      {
        try xmpData.write(to: xmpUrl, options: .atomic)
      }
    } catch {
      if audioInput != nil {
        audioCapture.stop()
      }
      writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: videoUrl, xmpSidecarUrl: xmpUrl)
      Self.clearRecordingControls(on: activeSession, recordAppleLog: recordAppleLog)
      throw FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)
    }

    recorderLock.lock()
    isFrontCamera = (activeSession.facing == .front)
    active = ActiveRecording(
      writer: writer,
      videoInput: videoInput,
      adaptor: adaptor,
      audioInput: audioInput,
      activeSession: activeSession,
      videoUrl: videoUrl,
      xmpSidecarUrl: xmpUrl,
      width: target.width,
      height: target.height,
      fps: fps,
      deviceRotationDegrees: rotation.degrees,
      record10BitLog: recordAppleLog,
      logSource: effectiveLogSource,
      passthroughOrientation: passthroughOrientation,
      startedTime: CFAbsoluteTimeGetCurrent(),
      observers: observeInterruptions(of: activeSession.configured.session, writer: writer)
    )
    pendingFinish = nil
    recorderLock.unlock()
    FilmicRustBridge.setVideoRecordingActive(true)
    if audioInput != nil {
      startPreparedAudioCapture(clock: Self.clock(of: activeSession.configured.session))
    }
    var response: [String: Any] = [
      FilmicCameraKey.started: true,
      FilmicCameraKey.audioPermissionDenied: enableAudio && !micAuthorized,
      FilmicCameraKey.videoFilePath: videoUrl.path,
      FilmicCameraKey.width: target.width,
      FilmicCameraKey.height: target.height,
      FilmicCameraKey.fps: fps,
      FilmicCameraKey.orientationDegrees: rotation.degrees,
      FilmicCameraKey.is10BitLog: recordAppleLog,
      FilmicCameraKey.logSource: effectiveLogSource,
    ]
    if let xmpPath = xmpUrl?.path {
      response[FilmicCameraKey.xmpSidecarPath] = xmpPath
    }
    return response
  }

  /// Folder a clip is written to: the persistent folder Dart asked for (it must lie inside
  /// the app sandbox), else the capture cache. Log originals are kept for grading in post, so
  /// they must not land in `Library/Caches`, which iOS may purge.
  static func clipDirectory(requested: String?) throws -> URL {
    try FilmicCaptureCache.clipDirectory(requested: requested)
  }

  /// The camera session's clock; video sample timestamps are expressed in it.
  private static func clock(of session: AVCaptureSession) -> CMClock {
    if #available(iOS 15.4, *), let clock = session.synchronizationClock {
      return clock
    }
    return session.masterClock ?? CMClockGetHostTimeClock()
  }

  private func startPreparedAudioCapture(clock: CMClock) {
    audioCapture.startPreparedAsync(clock: clock) { [weak self] sample in
      guard let self = self else { return }
      self.recorderLock.lock()
      defer { self.recorderLock.unlock() }
      guard let rec = self.active else { return }
      self.appendAudioIfValid(sample, to: rec)
    }
  }

  /// Finalizes the file as soon as the session stops delivering frames for good; an
  /// `AVAssetWriter` left open while the app is suspended fails and loses the whole clip.
  private func observeInterruptions(
    of session: AVCaptureSession,
    writer: AVAssetWriter
  ) -> [NSObjectProtocol] {
    let names: [Notification.Name] = [
      .AVCaptureSessionWasInterrupted,
      .AVCaptureSessionRuntimeError,
    ]
    return names.map { name in
      NotificationCenter.default.addObserver(forName: name, object: session, queue: nil) {
        [weak self, weak writer] _ in
        guard let writer = writer else { return }
        self?.finalizeInBackground(writer: writer, reason: name.rawValue)
      }
    }
  }

  /// Finalizes the active recording (if any, and if it still uses `writer` when given) without
  /// a Dart stop request; the next `stopRecording` receives the finished clip. Used when the
  /// capture session is interrupted or the live stream is torn down mid-recording, so the
  /// footage is kept instead of cancelled.
  func finalizeInBackground(writer: AVAssetWriter? = nil, reason: String) {
    recorderLock.lock()
    guard let rec = active, writer == nil || rec.writer === writer else {
      recorderLock.unlock()
      return
    }
    active = nil
    currentCropFactor = FilmicCaptureConstants.minCropFactor
    let pending = PendingFinish()
    pendingFinish = pending
    recorderLock.unlock()
    NSLog("FilmicVideoRecorder: %@; finalizing %@", reason, rec.videoUrl.path)
    finish(rec) { outcome in pending.resolve(outcome) }
  }

  /// Writer for SDR negatives: frames rendered upright into BGRA buffers of the writer's size.
  private static func makeVideoWriterAndInput(
    videoUrl: URL,
    width: Int,
    height: Int,
    fps: Int
  ) throws -> (AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor) {
    let writer = try AVAssetWriter(outputURL: videoUrl, fileType: .mp4)
    writer.movieFragmentInterval = FilmicVideoBitrate.movieFragmentInterval
    let hevcBitRate = FilmicVideoBitrate.targetBitsPerSecond(
      width: width,
      height: height,
      fps: fps,
      is10BitLog: false,
      codec: .hevc
    )
    let compressionProps: [String: Any] = [
      AVVideoAverageBitRateKey: hevcBitRate,
      AVVideoExpectedSourceFrameRateKey: fps,
    ]

    let bt709ColorProperties: [String: Any] = [
      AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
      AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
      AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
    ]
    var outputSettings: [String: Any] = [
      AVVideoCodecKey: AVVideoCodecType.hevc,
      AVVideoWidthKey: width,
      AVVideoHeightKey: height,
      AVVideoScalingModeKey: AVVideoScalingModeResizeAspectFill,
      AVVideoColorPropertiesKey: bt709ColorProperties,
      AVVideoCompressionPropertiesKey: compressionProps,
    ]

    // Rotation and mirroring are baked into the pixels (FilmicRecordingGeometry), so the
    // track is stored upright with an identity transform.
    var videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
    videoInput.expectsMediaDataInRealTime = true
    videoInput.transform = .identity

    if !writer.canAdd(videoInput) {
      let h264BitRate = FilmicVideoBitrate.targetBitsPerSecond(
        width: width,
        height: height,
        fps: fps,
        is10BitLog: false,
        codec: .h264
      )
      outputSettings[AVVideoCodecKey] = AVVideoCodecType.h264
      outputSettings[AVVideoCompressionPropertiesKey] = [
        AVVideoAverageBitRateKey: h264BitRate,
        AVVideoExpectedSourceFrameRateKey: fps,
      ]
      videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
      videoInput.expectsMediaDataInRealTime = true
      videoInput.transform = .identity
    }

    let sourceBufferAttributes: [String: Any] = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
      kCVPixelBufferWidthKey as String: width,
      kCVPixelBufferHeightKey as String: height,
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: sourceBufferAttributes
    )
    guard writer.canAdd(videoInput) else {
      throw FilmicCameraError.sessionConfigureFailed("AVAssetWriter rejected video input")
    }
    writer.add(videoInput)
    return (writer, videoInput, adaptor)
  }

  /// AAC track configured with the actual post-activation hardware `sampleRate` and `channelCount`
  /// reported by `AVAudioSession` / `AVAudioEngine` after session activation.
  private func makeAudioWriterInput(
    writer: AVAssetWriter,
    sampleRate: Double,
    channelCount: Int
  ) -> AVAssetWriterInput? {
    let clampedChannels = min(
      max(Self.aacMonoChannelCount, channelCount),
      FilmicRecordingAudioCapture.maxAacChannelCount
    )
    let resolvedRate =
      (sampleRate.isFinite && sampleRate > 0.0)
      ? sampleRate
      : FilmicRecordingAudioCapture.defaultSampleRate
    let audioSettings: [String: Any] = [
      AVFormatIDKey: kAudioFormatMPEG4AAC,
      AVNumberOfChannelsKey: clampedChannels,
      AVSampleRateKey: resolvedRate,
      AVEncoderBitRateKey: Self.aacBitRate,
    ]
    let aInput = AVAssetWriterInput(mediaType: .audio, outputSettings: audioSettings)
    aInput.expectsMediaDataInRealTime = true
    if writer.canAdd(aInput) {
      writer.add(aInput)
      return aInput
    }
    return nil
  }

  private func appendAudioIfValid(_ sampleBuffer: CMSampleBuffer, to rec: ActiveRecording) {
    guard rec.sessionStarted, rec.writer.status == .writing else { return }
    let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
    guard rec.sessionStartPts.isValid, pts >= rec.sessionStartPts,
      let audioInput = rec.audioInput, audioInput.isReadyForMoreMediaData
    else { return }
    if !audioInput.append(sampleBuffer) {
      NSLog(
        "FilmicVideoRecorder: audioInput.append failed: %@",
        rec.writer.error?.localizedDescription ?? "unknown"
      )
    }
  }

  /// Appends one camera frame. Runs on the capture queue; `recorderLock` serializes it with
  /// `stopRecording`, audio appends and the camera-facing flag, so a hot camera swap can never
  /// race the writer: frames of either camera are oriented with the facing current at append
  /// time and resized into the writer's fixed dimensions.
  func appendSampleBuffer(_ sampleBuffer: CMSampleBuffer) {
    recorderLock.lock()
    defer { recorderLock.unlock() }
    guard var rec = active else { return }
    guard rec.writer.status == .writing || (!rec.sessionStarted && rec.writer.status == .unknown) else {
      return
    }
    guard let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else {
      appendAudioIfValid(sampleBuffer, to: rec)
      return
    }
    guard CVPixelBufferGetWidth(imageBuffer) > 0 && CVPixelBufferGetHeight(imageBuffer) > 0 else {
      rec.droppedFrames += 1
      active = rec
      return
    }
    let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
    if let orientation = rec.passthroughOrientation {
      appendPassthrough(sampleBuffer, imageBuffer: imageBuffer, pts: pts, orientation: orientation, rec: &rec)
      active = rec
      return
    }
    if !rec.sessionStarted {
      rec.writer.startSession(atSourceTime: pts)
      rec.sessionStarted = true
      rec.sessionStartPts = pts
    }
    // Capture timestamps come from the session's master clock, which keeps running across an
    // input swap; frames must only be strictly increasing.
    guard rec.videoInput.isReadyForMoreMediaData,
      !rec.lastVideoPts.isValid || pts > rec.lastVideoPts
    else {
      rec.droppedFrames += 1
      active = rec
      return
    }

    let orientation = FilmicRecordingGeometry.recordingOrientation(
      sensorOrientationDegrees: isFrontCamera
        ? FilmicIosCaptureConstants.frontSensorOrientationDegrees
        : FilmicIosCaptureConstants.backSensorOrientationDegrees,
      mirrorHorizontally: isFrontCamera,
      deviceRotationDegrees: rec.deviceRotationDegrees
    )
    guard
      let rendered = renderUprightFrame(
        imageBuffer, for: rec, orientation: orientation, crop: currentCropFactor)
    else {
      rec.droppedFrames += 1
      active = rec
      return
    }
    if rec.adaptor?.append(rendered, withPresentationTime: pts) == true {
      rec.lastVideoPts = pts
      if rec.firstRenderedBuffer == nil {
        rec.firstRenderedBuffer = rendered
      }
    } else {
      rec.droppedFrames += 1
    }
    active = rec
  }

  /// Appends an Apple Log camera frame untouched. Only Apple Log frames join the clip (frames
  /// of a camera without Apple Log, or from before the mode switch, are dropped), so the
  /// session starts at the first Log frame.
  private func appendPassthrough(
    _ sampleBuffer: CMSampleBuffer,
    imageBuffer: CVPixelBuffer,
    pts: CMTime,
    orientation: FilmicImageOrientation,
    rec: inout ActiveRecording
  ) {
    guard FilmicLogDisplayCube.isAppleLog(imageBuffer) else {
      if rec.sessionStarted {
        rec.droppedFrames += 1
      }
      return
    }
    if !rec.sessionStarted {
      rec.writer.startSession(atSourceTime: pts)
      rec.sessionStarted = true
      rec.sessionStartPts = pts
    }
    guard rec.videoInput.isReadyForMoreMediaData,
      !rec.lastVideoPts.isValid || pts > rec.lastVideoPts
    else {
      rec.droppedFrames += 1
      return
    }
    guard rec.videoInput.append(sampleBuffer) else {
      rec.droppedFrames += 1
      return
    }
    rec.lastVideoPts = pts
    if rec.firstRenderedBuffer == nil {
      rec.firstRenderedBuffer = FilmicLogRecording.posterBuffer(
        from: imageBuffer, orientation: orientation, context: ciContext)
    }
  }

  /// Orients, aspect-fills and crops `imageBuffer` into a pooled writer-sized buffer; `nil`
  /// when the writer's pool cannot vend one (the frame is dropped rather than appended in the
  /// wrong orientation or size).
  private func renderUprightFrame(
    _ imageBuffer: CVPixelBuffer,
    for rec: ActiveRecording,
    orientation: FilmicImageOrientation,
    crop: Double
  ) -> CVPixelBuffer? {
    var destBuffer: CVPixelBuffer?
    guard let pool = rec.adaptor?.pixelBufferPool,
      CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &destBuffer) == kCVReturnSuccess,
      let dest = destBuffer
    else {
      return nil
    }
    Self.renderUprightFrame(
      source: imageBuffer, into: dest, orientation: orientation, cropFactor: crop,
      context: ciContext)
    return dest
  }

  /// Renders `source` (sensor-native camera buffer of any size) upright into `dest`: one
  /// `CIImage.oriented` step for rotation + mirror, then a centered aspect-fill crop scaled to
  /// `dest`'s exact size. Allocation-free apart from the lightweight `CIImage` recipe.
  static func renderUprightFrame(
    source: CVPixelBuffer,
    into dest: CVPixelBuffer,
    orientation: FilmicImageOrientation,
    cropFactor: Double,
    context: CIContext
  ) {
    // Apple Log frames (an SDR clip while the session runs Apple Log) are mapped to the display
    // negative, so they must not carry the camera's Log color tags.
    let logCube = FilmicLogDisplayCube.cube(for: source)
    if logCube == nil {
      CVBufferPropagateAttachments(source, dest)
    }
    let width = CVPixelBufferGetWidth(dest)
    let height = CVPixelBufferGetHeight(dest)
    var image = CIImage(cvPixelBuffer: source)
    if let cube = logCube {
      image = FilmicLogDisplayCube.apply(cube, to: image)
    }
    let oriented = image.oriented(orientation.cgOrientation)
    let cropRect = FilmicRecordingGeometry.aspectFillCropRect(
      sourceExtent: oriented.extent,
      targetWidth: width,
      targetHeight: height,
      cropFactor: cropFactor
    )
    let transform = FilmicRecordingGeometry.cropToTargetTransform(
      cropRect: cropRect, targetWidth: width, targetHeight: height)
    context.render(
      // Clamp so bilinear scaling samples edge pixels, not transparent black, at the border.
      oriented.cropped(to: cropRect).clampedToExtent().transformed(by: transform),
      to: dest,
      bounds: CGRect(x: 0, y: 0, width: width, height: height),
      colorSpace: nil
    )
  }

  func stopRecording(completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void) {
    recorderLock.lock()
    guard let rec = active else {
      let pending = pendingFinish
      pendingFinish = nil
      recorderLock.unlock()
      guard let pending = pending else {
        completion(.failure(.notActive))
        return
      }
      pending.whenResolved(completion)
      return
    }
    active = nil
    pendingFinish = nil
    currentCropFactor = FilmicCaptureConstants.minCropFactor
    recorderLock.unlock()
    finish(rec, completion: completion)
  }

  /// Closes the writer and reports the clip. Fails (and removes the file) when no frame was
  /// ever written or the writer did not complete, instead of returning a broken clip.
  private func finish(
    _ rec: ActiveRecording,
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    rec.observers.forEach { NotificationCenter.default.removeObserver($0) }
    if rec.audioInput != nil {
      audioCapture.stop()
    }
    Self.clearRecordingControls(on: rec.activeSession, recordAppleLog: rec.record10BitLog)
    guard rec.sessionStarted, rec.lastVideoPts.isValid else {
      rec.writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
      FilmicRustBridge.setVideoRecordingActive(false)
      completion(.failure(.captureFailed("Recording stopped before any video frame was written")))
      return
    }
    let ptsDurationSec =
      FilmicRecordingGeometry.recordedDurationSeconds(
        firstPts: CMTimeGetSeconds(rec.sessionStartPts),
        lastPts: CMTimeGetSeconds(rec.lastVideoPts),
        fps: rec.fps
      ) ?? (CFAbsoluteTimeGetCurrent() - rec.startedTime)
    let durationMs = max(
      Self.minStopDurationMs,
      Int((ptsDurationSec * Self.millisPerSecond).rounded())
    )
    if rec.writer.status == .writing {
      rec.audioInput?.markAsFinished()
      rec.videoInput.markAsFinished()
      // Give the last frame its full duration so the clip is not one frame short.
      let framePeriod = CMTime(value: 1, timescale: CMTimeScale(max(1, rec.fps)))
      rec.writer.endSession(atSourceTime: rec.lastVideoPts + framePeriod)
    }
    let context = ciContext
    rec.writer.finishWriting {
      defer { FilmicRustBridge.setVideoRecordingActive(false) }
      guard rec.writer.status == .completed else {
        let reason = rec.writer.error?.localizedDescription ?? "status \(rec.writer.status.rawValue)"
        Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
        completion(.failure(.captureFailed("AVAssetWriter did not complete: \(reason)")))
        return
      }
      let posterBmp = Self.extractPosterBmp(
        from: rec.videoUrl,
        fallbackBuffer: rec.firstRenderedBuffer,
        preferFallback: rec.passthroughOrientation != nil,
        context: context
      )
      var map: [String: Any] = [
        FilmicCameraKey.videoFilePath: rec.videoUrl.path,
        FilmicCameraKey.posterBmpBytes: FlutterStandardTypedData(bytes: posterBmp),
        FilmicCameraKey.width: rec.width,
        FilmicCameraKey.height: rec.height,
        FilmicCameraKey.fps: rec.fps,
        FilmicCameraKey.durationMs: durationMs,
        FilmicCameraKey.droppedFrames: rec.droppedFrames,
        // Pixels are stored upright; no further rotation is needed downstream.
        FilmicCameraKey.orientationDegrees: 0,
        FilmicCameraKey.is10BitLog: rec.record10BitLog,
        FilmicCameraKey.logSource: rec.logSource,
      ]
      if let xmpUrl = rec.xmpSidecarUrl {
        map[FilmicCameraKey.xmpSidecarPath] = xmpUrl.path
      }
      completion(.success(map))
    }
  }

  private static func clearRecordingControls(
    on session: ActiveCameraSession?,
    recordAppleLog: Bool
  ) {
    if recordAppleLog {
      session?.clearAppleLogRecordingControls()
    } else {
      session?.clearSdrVideoControls()
    }
  }

  private static func removeRecordingArtifacts(videoUrl: URL, xmpSidecarUrl: URL?) {
    removeItemIfExists(at: videoUrl)
    if let xmpUrl = xmpSidecarUrl {
      removeItemIfExists(at: xmpUrl)
    }
  }

  /// Shared with `FilmicVideoRecorder+DevelopAndPoster.swift`, hence module-internal.
  static func removeItemIfExists(at url: URL) {
    guard FileManager.default.fileExists(atPath: url.path) else { return }
    do {
      try FileManager.default.removeItem(at: url)
    } catch {
      NSLog("FilmicVideoRecorder: failed to remove %@: %@", url.path, error.localizedDescription)
    }
  }

  func stopSilently() {
    recorderLock.lock()
    let rec = active
    active = nil
    pendingFinish = nil
    currentCropFactor = FilmicCaptureConstants.minCropFactor
    recorderLock.unlock()
    FilmicRustBridge.setVideoRecordingActive(false)
    if let rec = rec {
      rec.observers.forEach { NotificationCenter.default.removeObserver($0) }
      if rec.audioInput != nil {
        audioCapture.stop()
      }
      Self.clearRecordingControls(on: rec.activeSession, recordAppleLog: rec.record10BitLog)
      rec.writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
    }
  }
}
