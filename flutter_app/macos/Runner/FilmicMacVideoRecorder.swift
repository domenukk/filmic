import AVFoundation
import FlutterMacOS

/// macOS video recorder (`S7` & `S7b`) built on `AVAssetWriter` + Rust `crop_scale_bgra`.
///
/// The microphone input/output is attached lazily ONLY when video recording starts with
/// `enableAudio == true` and detached immediately on stop/teardown so photo mode never lights
/// the macOS orange microphone privacy indicator. Because macOS capture delivers 8-bit `32BGRA`
/// sRGB frames, clips are honestly encoded and reported as 8-bit BT.709 SDR unless a true 10-bit
/// pixel format is active. Each video frame is center-cropped and bilinearly scaled by
/// `currentCropFactor` in Rust (`rayon`) before appending to `AVAssetWriterInputPixelBufferAdaptor`.
@available(macOS 10.15, *)
final class FilmicMacVideoRecorder: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate {
  private static let audioQueueLabel = "co.dmnk.filmic.macos.video_audio"
  private static let aacChannelCount = 2
  private static let aacSampleRate = 48_000.0
  private static let aacBitRate = 128_000
  private static let aacUnprocessedBitRate = 256_000
  private static let pcmBitDepth = 16
  private static let neutralCropThreshold = 1.0001
  private static let sdrFileSuffix = "sdr"
  private static let defaultRecipeJson = "{}"
  private static let quarterTurnDegrees = 90
  private static let turnsPerCircle = 4

  /// Normalizes `orientationDegrees` onto clockwise quarter turns (`0`, `90`, `180`, `270`).
  static func normalizeQuarterTurnDegrees(_ orientationDegrees: Int) -> Int {
    let rawTurns = Int(
      (Double(orientationDegrees) / Double(quarterTurnDegrees)).rounded(.toNearestOrAwayFromZero)
    )
    let turns = ((rawTurns % turnsPerCircle) + turnsPerCircle) % turnsPerCircle
    return turns * quarterTurnDegrees
  }

  /// QuickTime `AVAssetWriterInput.transform` rotating a `width × height` frame clockwise by
  /// `orientationDegrees` (`0`, `90`, `180`, `270`) onto positive display bounds.
  static func videoTrackTransform(
    orientationDegrees: Int,
    width: Int,
    height: Int
  ) -> CGAffineTransform {
    let normalized = normalizeQuarterTurnDegrees(orientationDegrees)
    let w = CGFloat(max(0, width))
    let h = CGFloat(max(0, height))
    switch normalized {
    case 90:
      return CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: h, ty: 0)
    case 180:
      return CGAffineTransform(a: -1, b: 0, c: 0, d: -1, tx: w, ty: h)
    case 270:
      return CGAffineTransform(a: 0, b: -1, c: 1, d: 0, tx: 0, ty: w)
    default:
      return .identity
    }
  }

  /// Resolved audio conditioning settings for macOS video recording (`standard` vs `unprocessed`).
  struct AudioCaptureConfig: Equatable {
    let mode: AudioInputModeWire
    let aacBitRate: Int
    let useUncompressedPcmCapture: Bool
  }

  static func resolveAudioConfig(audioInputModeWire: String?) -> AudioCaptureConfig {
    let mode = AudioInputModeWire(wireOrDefault: audioInputModeWire)
    switch mode {
    case .unprocessed:
      return AudioCaptureConfig(
        mode: .unprocessed,
        aacBitRate: aacUnprocessedBitRate,
        useUncompressedPcmCapture: true
      )
    case .standard:
      return AudioCaptureConfig(
        mode: .standard,
        aacBitRate: aacBitRate,
        useUncompressedPcmCapture: false
      )
    }
  }

  private struct ActiveRecording {
    let writer: AVAssetWriter
    let videoInput: AVAssetWriterInput
    let adaptor: AVAssetWriterInputPixelBufferAdaptor
    let audioInput: AVAssetWriterInput?
    weak var activeSession: MacCameraSession?
    let enableAudio: Bool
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
    var sessionStartPts: CMTime = .invalid
    var droppedFrames: Int = 0
  }

  private let lock = NSLock()
  /// Serializes `AVCaptureSession` microphone configuration outside `lock` so audio/video
  /// sample-buffer callbacks can never AB-BA deadlock with `beginConfiguration`/`commitConfiguration`.
  private let micConfigLock = NSLock()
  private let audioQueue = DispatchQueue(label: audioQueueLabel, qos: .userInitiated)
  private weak var session: AVCaptureSession?
  private var micInput: AVCaptureDeviceInput?
  private var audioOutput: AVCaptureAudioDataOutput?
  private var active: ActiveRecording?
  private var currentCropFactor: Double = FilmicCaptureConstants.minCropFactor
  private var recordingGeneration: UInt64 = 0

  deinit {
    lock.lock()
    let rec = active
    active = nil
    let existingSession = session
    let existingInput = micInput
    let existingOutput = audioOutput
    micInput = nil
    audioOutput = nil
    recordingGeneration &+= 1
    lock.unlock()

    Self.teardownMicrophone(
      session: existingSession,
      input: existingInput,
      output: existingOutput
    )
    if let rec = rec {
      rec.activeSession?.clearVideoRecordingControls()
      rec.writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
      FilmicRustBridge.setVideoRecordingActive(false)
    }
  }

  static func bgraPixelBufferAttributes(width: Int, height: Int) -> [String: Any] {
    [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
      kCVPixelBufferWidthKey as String: width,
      kCVPixelBufferHeightKey as String: height,
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
  }

  var isRecording: Bool {
    lock.lock()
    defer { lock.unlock() }
    return active != nil
  }

  func setCropFactor(_ factor: Double) {
    let clamped = factor.isFinite
      ? min(max(factor, FilmicCaptureConstants.minCropFactor), FilmicCaptureConstants.maxCropFactor)
      : FilmicCaptureConstants.minCropFactor
    lock.lock()
    defer { lock.unlock() }
    currentCropFactor = clamped
  }

  /// Stores [session] for video recording WITHOUT attaching any microphone input at photo-mode
  /// startup so the macOS orange privacy indicator stays off until video recording begins with
  /// `enableAudio == true`.
  ///
  /// Always detaches any previously attached microphone input/output outside `lock` — even when
  /// re-attaching the same `AVCaptureSession` — so orphan inputs/outputs never leak.
  func attach(to session: AVCaptureSession) {
    micConfigLock.lock()
    defer { micConfigLock.unlock() }

    lock.lock()
    let existingSession = self.session
    let existingInput = micInput
    let existingOutput = audioOutput
    micInput = nil
    audioOutput = nil
    recordingGeneration &+= 1
    self.session = session
    lock.unlock()

    Self.teardownMicrophone(
      session: existingSession,
      input: existingInput,
      output: existingOutput
    )
  }

  private func attachAuthorizedMicrophone(
    to targetSession: AVCaptureSession,
    expectedGeneration: UInt64,
    audioConfig: AudioCaptureConfig
  ) -> Bool {
    micConfigLock.lock()
    defer { micConfigLock.unlock() }

    lock.lock()
    if recordingGeneration != expectedGeneration || session !== targetSession {
      lock.unlock()
      return false
    }
    let alreadyAttached = (micInput != nil && audioOutput != nil)
    let staleInput = alreadyAttached ? nil : micInput
    let staleOutput = alreadyAttached ? nil : audioOutput
    if !alreadyAttached {
      micInput = nil
      audioOutput = nil
    }
    lock.unlock()

    if alreadyAttached {
      if let existingOut = audioOutput {
        Self.applyAudioOutputSettings(existingOut, audioConfig: audioConfig)
      }
      return true
    }
    if staleInput != nil || staleOutput != nil {
      Self.teardownMicrophone(session: targetSession, input: staleInput, output: staleOutput)
    }

    let attached = Self.configureSessionWithMicrophone(
      session: targetSession,
      delegate: self,
      queue: audioQueue,
      audioConfig: audioConfig
    )
    guard let newInput = attached.input, let newOutput = attached.output else {
      return false
    }

    var shouldTeardown = false
    lock.lock()
    if recordingGeneration == expectedGeneration, session === targetSession,
      micInput == nil, audioOutput == nil
    {
      micInput = newInput
      audioOutput = newOutput
    } else {
      shouldTeardown = true
    }
    lock.unlock()

    if shouldTeardown {
      Self.teardownMicrophone(session: targetSession, input: newInput, output: newOutput)
      return false
    }
    return true
  }

  /// Snapshots and clears attached microphone state under `lock`, then clears the sample-buffer
  /// delegate and removes inputs/outputs from `AVCaptureSession` outside `lock`.
  private func detachMicrophone(onlyIfGeneration expectedGeneration: UInt64? = nil) {
    micConfigLock.lock()
    defer { micConfigLock.unlock() }

    lock.lock()
    if let expected = expectedGeneration, recordingGeneration != expected {
      lock.unlock()
      return
    }
    let existingSession = session
    let existingInput = micInput
    let existingOutput = audioOutput
    micInput = nil
    audioOutput = nil
    lock.unlock()

    Self.teardownMicrophone(
      session: existingSession,
      input: existingInput,
      output: existingOutput
    )
  }

  private static func teardownMicrophone(
    session: AVCaptureSession?,
    input: AVCaptureDeviceInput?,
    output: AVCaptureAudioDataOutput?
  ) {
    guard input != nil || output != nil else { return }
    output?.setSampleBufferDelegate(nil, queue: nil)
    guard let session = session else { return }
    session.beginConfiguration()
    defer { session.commitConfiguration() }
    if let output = output, session.outputs.contains(output) {
      session.removeOutput(output)
    }
    if let input = input, session.inputs.contains(input) {
      session.removeInput(input)
    }
  }

  private static func applyAudioOutputSettings(
    _ out: AVCaptureAudioDataOutput,
    audioConfig: AudioCaptureConfig
  ) {
    if audioConfig.useUncompressedPcmCapture {
      out.audioSettings = [
        AVFormatIDKey: kAudioFormatLinearPCM,
        AVSampleRateKey: aacSampleRate,
        AVLinearPCMBitDepthKey: pcmBitDepth,
        AVLinearPCMIsFloatKey: false,
        AVLinearPCMIsBigEndianKey: false,
        AVLinearPCMIsNonInterleaved: false,
      ]
    } else {
      out.audioSettings = nil
    }
  }

  private static func configureSessionWithMicrophone(
    session: AVCaptureSession,
    delegate: AVCaptureAudioDataOutputSampleBufferDelegate,
    queue: DispatchQueue,
    audioConfig: AudioCaptureConfig
  ) -> (input: AVCaptureDeviceInput?, output: AVCaptureAudioDataOutput?) {
    guard let mic = AVCaptureDevice.default(for: .audio) else {
      NSLog("FilmicMacVideoRecorder: no default microphone; clips will be silent")
      return (nil, nil)
    }
    let input: AVCaptureDeviceInput
    do {
      input = try AVCaptureDeviceInput(device: mic)
    } catch {
      NSLog(
        "FilmicMacVideoRecorder: could not open microphone %@: %@",
        mic.localizedName,
        error.localizedDescription
      )
      return (nil, nil)
    }
    let out = AVCaptureAudioDataOutput()
    applyAudioOutputSettings(out, audioConfig: audioConfig)
    out.setSampleBufferDelegate(delegate, queue: queue)

    session.beginConfiguration()
    defer { session.commitConfiguration() }
    guard session.canAddInput(input) else {
      out.setSampleBufferDelegate(nil, queue: nil)
      NSLog("FilmicMacVideoRecorder: capture session rejected microphone input; clips will be silent")
      return (nil, nil)
    }
    session.addInput(input)
    guard session.canAddOutput(out) else {
      out.setSampleBufferDelegate(nil, queue: nil)
      session.removeInput(input)
      NSLog("FilmicMacVideoRecorder: capture session rejected audio output; clips will be silent")
      return (nil, nil)
    }
    session.addOutput(out)
    return (input, out)
  }

  func startRecording(
    args: FilmicChannelArgs,
    activeSession: MacCameraSession? = nil,
    locationOverride: FilmicVideoLocationMetadata? = nil
  ) throws -> [String: Any] {
    let width = try args.requireInt(FilmicCameraArg.width)
    let height = try args.requireInt(FilmicCameraArg.height)
    let requestedFps = try args.requireInt(FilmicCameraArg.fps)
    let rawOrientation = (try args.optionalInt(FilmicCameraArg.orientationDegrees)) ?? 0
    let orientationDegrees = Self.normalizeQuarterTurnDegrees(rawOrientation)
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
    let requested10BitLog = (try args.optionalBool(FilmicCameraArg.record10BitLog)) ?? false
    let requestedExposureNs = try args.optionalInt64(FilmicCameraArg.exposureTimeNs)
    let lock180ShutterAngle =
      (try args.optionalBool(FilmicCameraArg.lock180ShutterAngle)) ?? false
    let audioInputModeWire = try args.optionalString(FilmicCameraArg.audioInputMode)
    let audioConfig = Self.resolveAudioConfig(audioInputModeWire: audioInputModeWire)
    // Honest capability reporting: macOS video capture runs 8-bit 32BGRA sRGB buffers; never
    // claim 10-bit Log or wrap 8-bit frames in HEVC Main10 unless a true 10-bit capture format
    // is active.
    if requested10BitLog {
      NSLog(
        "FilmicMacVideoRecorder: macOS 8-bit BGRA capture cannot record true 10-bit Log; recording honest 8-bit BT.709 SDR"
      )
    }
    let effectiveRecord10BitLog = false
    let effectiveLogSource = LogSourceWire.none.rawValue
    let recipeJson = (try args.optionalString(FilmicCameraArg.recipeJson)) ?? Self.defaultRecipeJson
    let enableAudio = (try args.optionalBool(FilmicCameraArg.enableAudio)) ?? true
    let requestedDirectory = try args.optionalString(FilmicCameraArg.outputDirectory)

    stopSilently()

    let videoControls = FilmicMacVideoRecordingControls(
      targetFps: requestedFps,
      exposureTimeNs: requestedExposureNs,
      lock180ShutterAngle: lock180ShutterAngle
    )
    let fps = activeSession?.applyVideoRecordingControls(videoControls) ?? videoControls.targetFps

    lock.lock()
    recordingGeneration &+= 1
    let generation = recordingGeneration
    let targetSession = self.session
    lock.unlock()

    let micAuthorized = AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
    let hasAudioCapture: Bool
    if enableAudio, let targetSession = targetSession, micAuthorized {
      hasAudioCapture = attachAuthorizedMicrophone(
        to: targetSession,
        expectedGeneration: generation,
        audioConfig: audioConfig
      )
    } else {
      detachMicrophone(onlyIfGeneration: generation)
      hasAudioCapture = false
    }

    var createdVideoUrl: URL?
    var createdXmpUrl: URL?
    do {
      let clipDir = try Self.clipDirectory(requested: requestedDirectory)
      try FilmicStorageGuard.ensureRecordingSpace(in: clipDir)
      let timestamp = Int64(Date().timeIntervalSince1970 * FilmicMacCaptureConstants.millisPerSecond)
      let stem = "filmic_macos_\(timestamp)_\(Self.sdrFileSuffix)"
      let videoUrl = clipDir.appendingPathComponent("\(stem).mov")
      createdVideoUrl = videoUrl
      let xmpSidecarUrl = Self.writeXmpSidecar(
        url: clipDir.appendingPathComponent("\(stem).xmp"),
        record10BitLog: effectiveRecord10BitLog,
        logSource: effectiveLogSource,
        recipeJson: recipeJson,
        width: width,
        height: height,
        fps: fps
      )
      createdXmpUrl = xmpSidecarUrl

      let (writer, videoInput, adaptor, audioInput) = try Self.makeMovWriter(
        videoUrl: videoUrl,
        width: width,
        height: height,
        fps: fps,
        orientationDegrees: orientationDegrees,
        locationMetadata: locationMetadata,
        includeAudio: enableAudio && hasAudioCapture,
        audioBitRate: audioConfig.aacBitRate
      )

      guard writer.startWriting() else {
        throw FilmicCameraError.captureFailed(
          writer.error?.localizedDescription ?? "AVAssetWriter failed to start on macOS"
        )
      }

      var abortedConcurrently = false
      lock.lock()
      if recordingGeneration == generation {
        active = ActiveRecording(
          writer: writer,
          videoInput: videoInput,
          adaptor: adaptor,
          audioInput: audioInput,
          activeSession: activeSession,
          enableAudio: enableAudio && audioInput != nil && audioOutput != nil,
          videoUrl: videoUrl,
          xmpSidecarUrl: xmpSidecarUrl,
          width: width,
          height: height,
          fps: fps,
          orientationDegrees: orientationDegrees,
          record10BitLog: effectiveRecord10BitLog,
          logSource: effectiveLogSource,
          startedTime: CFAbsoluteTimeGetCurrent()
        )
      } else {
        abortedConcurrently = true
      }
      lock.unlock()

      if abortedConcurrently {
        writer.cancelWriting()
        throw FilmicCameraError.captureFailed("Recording startup was aborted concurrently")
      }
      FilmicRustBridge.setVideoRecordingActive(true)
      var response: [String: Any] = [
        FilmicCameraKey.started: true,
        FilmicCameraKey.audioPermissionDenied: enableAudio && !micAuthorized,
        FilmicCameraKey.videoFilePath: videoUrl.path,
        FilmicCameraKey.width: width,
        FilmicCameraKey.height: height,
        FilmicCameraKey.fps: fps,
        FilmicCameraKey.orientationDegrees: orientationDegrees,
        FilmicCameraKey.is10BitLog: effectiveRecord10BitLog,
        FilmicCameraKey.logSource: effectiveLogSource,
      ]
      if let xmpPath = xmpSidecarUrl?.path {
        response[FilmicCameraKey.xmpSidecarPath] = xmpPath
      }
      return response
    } catch {
      if let videoUrl = createdVideoUrl {
        Self.removeRecordingArtifacts(videoUrl: videoUrl, xmpSidecarUrl: createdXmpUrl)
      } else if let xmpUrl = createdXmpUrl {
        Self.removeFileIfExists(at: xmpUrl)
      }
      activeSession?.clearVideoRecordingControls()
      detachMicrophone(onlyIfGeneration: generation)
      throw error
    }
  }

  /// Persistent clip folder inside the user's home or temporary directory (`S7b`), falling
  /// back to the capture cache when omitted.
  static func clipDirectory(requested: String?) throws -> URL {
    try FilmicCaptureCache.clipDirectory(requested: requested)
  }

  private static func makeMovWriter(
    videoUrl: URL,
    width: Int,
    height: Int,
    fps: Int,
    orientationDegrees: Int,
    locationMetadata: FilmicVideoLocationMetadata?,
    includeAudio: Bool,
    audioBitRate: Int
  ) throws -> (
    AVAssetWriter,
    AVAssetWriterInput,
    AVAssetWriterInputPixelBufferAdaptor,
    AVAssetWriterInput?
  ) {
    let writer = try AVAssetWriter(outputURL: videoUrl, fileType: .mov)
    writer.movieFragmentInterval = FilmicVideoBitrate.movieFragmentInterval
    locationMetadata?.attach(to: writer)
    let trackTransform = videoTrackTransform(
      orientationDegrees: orientationDegrees,
      width: width,
      height: height
    )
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
    var videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: outputSettings)
    videoInput.expectsMediaDataInRealTime = true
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
    }
    videoInput.transform = trackTransform
    guard writer.canAdd(videoInput) else {
      throw FilmicCameraError.sessionConfigureFailed("AVAssetWriter rejected video input on macOS")
    }
    writer.add(videoInput)

    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: bgraPixelBufferAttributes(width: width, height: height)
    )

    var audioInput: AVAssetWriterInput?
    if includeAudio {
      let audioSettings: [String: Any] = [
        AVFormatIDKey: kAudioFormatMPEG4AAC,
        AVNumberOfChannelsKey: aacChannelCount,
        AVSampleRateKey: aacSampleRate,
        AVEncoderBitRateKey: audioBitRate,
      ]
      let aInput = AVAssetWriterInput(mediaType: .audio, outputSettings: audioSettings)
      aInput.expectsMediaDataInRealTime = true
      if writer.canAdd(aInput) {
        writer.add(aInput)
        audioInput = aInput
      }
    }
    return (writer, videoInput, adaptor, audioInput)
  }

  private static func writeXmpSidecar(
    url: URL, record10BitLog: Bool, logSource: String, recipeJson: String,
    width: Int, height: Int, fps: Int
  ) -> URL? {
    guard record10BitLog || !recipeJson.isEmpty else { return nil }
    let wireLog = record10BitLog ? logSource : LogSourceWire.none.rawValue
    guard let xmpData = FilmicRustBridge.buildVideoXmpSidecar(
      recipeJson: recipeJson,
      logSource: wireLog,
      width: width,
      height: height,
      fps: fps
    ) else {
      return nil
    }
    do {
      try xmpData.write(to: url, options: .atomic)
      return url
    } catch {
      NSLog(
        "FilmicMacVideoRecorder: failed to write XMP sidecar at %@: %@",
        url.path,
        error.localizedDescription
      )
      return nil
    }
  }

  func appendVideoSampleBuffer(_ sampleBuffer: CMSampleBuffer) {
    lock.lock()
    defer { lock.unlock() }
    guard var rec = active else { return }
    guard rec.writer.status == .writing || (!rec.sessionStarted && rec.writer.status == .unknown) else {
      return
    }
    guard let imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
    let bufWidth = CVPixelBufferGetWidth(imageBuffer)
    let bufHeight = CVPixelBufferGetHeight(imageBuffer)
    guard bufWidth > 0 && bufHeight > 0 else { return }
    let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
    if !rec.sessionStarted {
      rec.writer.startSession(atSourceTime: pts)
      rec.sessionStarted = true
      rec.sessionStartPts = pts
    }
    guard rec.videoInput.isReadyForMoreMediaData else {
      rec.droppedFrames += 1
      active = rec
      return
    }
    let crop = max(FilmicCaptureConstants.minCropFactor, currentCropFactor)
    let bufferToAppend: CVPixelBuffer = {
      if crop <= Self.neutralCropThreshold && bufWidth == rec.width && bufHeight == rec.height {
        return imageBuffer
      }
      var destBuffer: CVPixelBuffer?
      if let pool = rec.adaptor.pixelBufferPool,
        CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &destBuffer) == kCVReturnSuccess,
        let dest = destBuffer,
        FilmicRustBridge.cropScaleBgra(
          sourceBuffer: imageBuffer,
          destBuffer: dest,
          cropFactor: crop
        )
      {
        CVBufferPropagateAttachments(imageBuffer, dest)
        return dest
      }
      return imageBuffer
    }()
    if !rec.adaptor.append(bufferToAppend, withPresentationTime: pts) {
      rec.droppedFrames += 1
    }
    active = rec
  }

  func captureOutput(
    _ output: AVCaptureOutput,
    didOutput sampleBuffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    lock.lock()
    defer { lock.unlock() }
    guard let rec = active, rec.enableAudio, rec.sessionStarted else { return }
    guard rec.writer.status == .writing else { return }
    let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
    guard rec.sessionStartPts.isValid && pts >= rec.sessionStartPts else { return }
    guard let audioInput = rec.audioInput, audioInput.isReadyForMoreMediaData else { return }
    if !audioInput.append(sampleBuffer) {
      NSLog(
        "FilmicMacVideoRecorder: audioInput.append failed: %@",
        rec.writer.error?.localizedDescription ?? "unknown error"
      )
    }
  }

  static func removeRecordingArtifacts(videoUrl: URL, xmpSidecarUrl: URL?) {
    removeFileIfExists(at: videoUrl)
    if let xmpUrl = xmpSidecarUrl {
      removeFileIfExists(at: xmpUrl)
    }
  }

  private static func removeFileIfExists(at url: URL) {
    guard FileManager.default.fileExists(atPath: url.path) else { return }
    do {
      try FileManager.default.removeItem(at: url)
    } catch {
      NSLog(
        "FilmicMacVideoRecorder: failed to remove file at %@: %@",
        url.path,
        error.localizedDescription
      )
    }
  }

  func stopRecording(completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void) {
    lock.lock()
    guard let rec = active else {
      recordingGeneration &+= 1
      lock.unlock()
      detachMicrophone()
      completion(.failure(.notActive))
      return
    }
    active = nil
    recordingGeneration &+= 1
    lock.unlock()

    rec.activeSession?.clearVideoRecordingControls()
    detachMicrophone()

    let elapsedMs = max(
      FilmicMacCaptureConstants.minVideoDurationMs,
      Int((CFAbsoluteTimeGetCurrent() - rec.startedTime) * FilmicMacCaptureConstants.millisPerSecond)
    )
    if !rec.sessionStarted {
      rec.writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
      FilmicRustBridge.setVideoRecordingActive(false)
      completion(.failure(.captureFailed("No video frames arrived before stopVideoRecording")))
      return
    }
    if rec.writer.status != .writing {
      let errMsg = rec.writer.error?.localizedDescription ?? "AVAssetWriter failed during recording"
      rec.writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
      FilmicRustBridge.setVideoRecordingActive(false)
      completion(.failure(.captureFailed(errMsg)))
      return
    }
    rec.videoInput.markAsFinished()
    rec.audioInput?.markAsFinished()
    rec.writer.finishWriting {
      defer { FilmicRustBridge.setVideoRecordingActive(false) }
      guard rec.writer.status == .completed else {
        Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
        let reason =
          rec.writer.error?.localizedDescription
          ?? "AVAssetWriter did not complete (status \(rec.writer.status.rawValue))"
        completion(.failure(.captureFailed(reason)))
        return
      }
      let bytes = Self.extractPosterBmp(from: rec.videoUrl)
      var map: [String: Any] = [
        FilmicCameraKey.videoFilePath: rec.videoUrl.path,
        FilmicCameraKey.posterBmpBytes: FlutterStandardTypedData(bytes: bytes),
        FilmicCameraKey.width: rec.width,
        FilmicCameraKey.height: rec.height,
        FilmicCameraKey.fps: rec.fps,
        FilmicCameraKey.durationMs: elapsedMs,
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
    lock.lock()
    let rec = active
    active = nil
    recordingGeneration &+= 1
    currentCropFactor = FilmicCaptureConstants.minCropFactor
    lock.unlock()

    detachMicrophone()
    FilmicRustBridge.setVideoRecordingActive(false)
    if let rec = rec {
      rec.activeSession?.clearVideoRecordingControls()
      rec.writer.cancelWriting()
      Self.removeRecordingArtifacts(videoUrl: rec.videoUrl, xmpSidecarUrl: rec.xmpSidecarUrl)
    }
  }

  private static func extractPosterRgbOrSynthetic(
    from asset: AVURLAsset
  ) -> (width: Int, height: Int, rgbBytes: [UInt8]) {
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(
      width: FilmicMacCaptureConstants.maxExtractedPosterWidth,
      height: FilmicMacCaptureConstants.maxExtractedPosterHeight
    )
    if let cgImage = try? generator.copyCGImage(at: .zero, actualTime: nil),
      let extracted = extractRgbBytes(from: cgImage)
    {
      return extracted
    }
    let fallbackW = FilmicMacCaptureConstants.defaultPosterWidth
    let fallbackH = FilmicMacCaptureConstants.defaultPosterHeight
    return (fallbackW, fallbackH, makeSyntheticSceneRgb(width: fallbackW, height: fallbackH))
  }

  private static func extractPosterBmp(from videoUrl: URL) -> Data {
    let poster = extractPosterRgbOrSynthetic(from: AVURLAsset(url: videoUrl))
    return encodeRgbToBmp(width: poster.width, height: poster.height, rgbBytes: poster.rgbBytes)
  }

  /// Queries hardware formats from `activeDevice` and runs the real Rust video grading benchmark
  /// across the planned video modes (`filmic_plan_and_benchmark_video_modes`).
  static func benchmarkVideoModes(activeDevice: AVCaptureDevice? = nil) -> [[String: Any]] {
    let exportPresets = Set(AVAssetExportSession.allExportPresets())
    let hasHighest = exportPresets.contains(AVAssetExportPresetHighestQuality)
    let canExport4k = exportPresets.contains(AVAssetExportPreset3840x2160) || hasHighest
    let canExport1080p = exportPresets.contains(AVAssetExportPreset1920x1080) || hasHighest
    let canExport720p = exportPresets.contains(AVAssetExportPreset1280x720) || hasHighest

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
    let width: Int
    let height: Int
    let fps: Int
    let durationMs: Int
    let orientationDegrees: Int
    let frameCount: Int
    let hasVideoTrack: Bool
  }

  private static func inspectSourceClipMetadata(
    at srcUrl: URL,
    asset: AVURLAsset
  ) -> SourceClipMetadata {
    var width = FilmicMacCaptureConstants.defaultVideoWidth
    var height = FilmicMacCaptureConstants.defaultVideoHeight
    var fps = FilmicMacCaptureConstants.defaultVideoFps
    var durationMs = FilmicMacCaptureConstants.defaultVideoDurationMs
    var orientationDegrees = 0
    var hasVideoTrack = false

    if let track = asset.tracks(withMediaType: .video).first {
      hasVideoTrack = true
      let transformedSize = track.naturalSize.applying(track.preferredTransform)
      let w = Int(abs(transformedSize.width).rounded())
      let h = Int(abs(transformedSize.height).rounded())
      if w > 0 && h > 0 {
        width = w
        height = h
      }
      if track.nominalFrameRate > 0 {
        fps = max(1, Int(track.nominalFrameRate.rounded()))
      }
    } else if let data = try? Data(contentsOf: srcUrl),
      let parsed = FilmicRustBridge.parseSyntheticMp4Header(data: data)
    {
      width = parsed.width
      height = parsed.height
      fps = parsed.fps
      durationMs = max(FilmicMacCaptureConstants.minVideoDurationMs, parsed.durationMs)
      orientationDegrees = parsed.orientationDegrees
    }

    let durationSeconds = CMTimeGetSeconds(asset.duration)
    if durationSeconds.isFinite && durationSeconds > 0 {
      durationMs = max(
        FilmicMacCaptureConstants.minVideoDurationMs,
        Int((durationSeconds * FilmicMacCaptureConstants.millisPerSecond).rounded())
      )
    }
    let frameCount = max(
      1,
      Int((Double(durationMs) / FilmicMacCaptureConstants.millisPerSecond * Double(fps)).rounded())
    )
    return SourceClipMetadata(
      width: width,
      height: height,
      fps: fps,
      durationMs: durationMs,
      orientationDegrees: orientationDegrees,
      frameCount: frameCount,
      hasVideoTrack: hasVideoTrack
    )
  }

  /// Inspects `sourceClipPath` via `AVURLAsset` / `AVAssetImageGenerator`, develops the clip
  /// through `FilmicVideoDeveloper.develop` in Rust, and returns graded clip metadata and poster BMP.
  static func developLogVideoClip(
    sourceClipPath: String,
    outputClipPath: String,
    recipeJson: String,
    logSource: String
  ) throws -> [String: Any] {
    let cleanSrc = sourceClipPath.trimmingCharacters(in: .whitespacesAndNewlines)
    let cleanDst = outputClipPath.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !cleanSrc.isEmpty, !cleanDst.isEmpty else {
      throw FilmicCameraError.invalidArgument("sourceClipPath and outputClipPath must not be empty")
    }
    let srcUrl = URL(fileURLWithPath: cleanSrc).standardizedFileURL
    let dstUrl = URL(fileURLWithPath: cleanDst).standardizedFileURL
    guard srcUrl != dstUrl else {
      throw FilmicCameraError.invalidArgument(
        "outputClipPath must not overwrite the original Log negative"
      )
    }
    guard FileManager.default.fileExists(atPath: srcUrl.path) else {
      throw FilmicCameraError.invalidArgument("Source clip does not exist: \(cleanSrc)")
    }

    let asset = AVURLAsset(url: srcUrl)
    let metadata = inspectSourceClipMetadata(at: srcUrl, asset: asset)
    guard metadata.hasVideoTrack else {
      throw FilmicCameraError.captureFailed(
        "Source clip contains no decodable video track: \(srcUrl.lastPathComponent)"
      )
    }

    let dstDir = dstUrl.deletingLastPathComponent()
    try FileManager.default.createDirectory(at: dstDir, withIntermediateDirectories: true)
    try FilmicStorageGuard.ensureDevelopSpace(in: dstDir, sourceUrl: srcUrl)

    let developed: FilmicVideoDeveloper.Result
    do {
      developed = try FilmicVideoDeveloper.develop(
        sourceUrl: srcUrl,
        outputUrl: dstUrl,
        recipeJson: recipeJson,
        logSource: logSource
      )
    } catch {
      removeFileIfExists(at: dstUrl)
      throw FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)
    }
    let outputSize =
      ((try? FileManager.default.attributesOfItem(atPath: dstUrl.path))?[.size] as? NSNumber)?
      .int64Value ?? 0
    guard developed.frames > 0, FileManager.default.fileExists(atPath: dstUrl.path), outputSize > 0
    else {
      removeFileIfExists(at: dstUrl)
      throw FilmicCameraError.captureFailed(
        "Video development produced no output frames for \(srcUrl.lastPathComponent)"
      )
    }
    let frameCount = developed.frames
    let developedPosterBmp = (developed.posterBmp?.isEmpty == false) ? developed.posterBmp : nil

    let posterBmpData: Data
    if let devPoster = developedPosterBmp {
      posterBmpData = devPoster
    } else {
      let extractedPoster = extractPosterRgbOrSynthetic(from: asset)
      var posterRgb = extractedPoster.rgbBytes
      FilmicRustBridge.gradeRgbWithRecipeJson(
        &posterRgb,
        width: extractedPoster.width,
        height: extractedPoster.height,
        recipeJson: recipeJson,
        isHlg: logSource == LogSourceWire.hlg10.rawValue
      )
      posterBmpData = encodeRgbToBmp(
        width: extractedPoster.width,
        height: extractedPoster.height,
        rgbBytes: posterRgb
      )
    }

    let typedBmp = FlutterStandardTypedData(bytes: posterBmpData)
    return [
      FilmicCameraKey.videoFilePath: dstUrl.path,
      FilmicCameraKey.posterBmpBytes: typedBmp,
      FilmicCameraKey.developedFrames: frameCount,
      FilmicCameraKey.width: metadata.width,
      FilmicCameraKey.height: metadata.height,
      FilmicCameraKey.fps: metadata.fps,
      FilmicCameraKey.durationMs: metadata.durationMs,
      FilmicCameraKey.droppedFrames: 0,
      FilmicCameraKey.orientationDegrees: metadata.orientationDegrees,
      FilmicCameraKey.is10BitLog: false,
      FilmicCameraKey.logSource: LogSourceWire.none.rawValue,
    ]
  }

  static func extractRgbBytes(
    from cgImage: CGImage
  ) -> (width: Int, height: Int, rgbBytes: [UInt8])? {
    let width = max(1, cgImage.width)
    let height = max(1, cgImage.height)
    let bytesPerRow = width * FilmicMacCaptureConstants.rgbaChannels
    var rgba = [UInt8](repeating: 0, count: height * bytesPerRow)
    let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
    let rendered = rgba.withUnsafeMutableBytes { ptr -> Bool in
      guard let base = ptr.baseAddress,
        let ctx = CGContext(
          data: base,
          width: width,
          height: height,
          bitsPerComponent: FilmicMacCaptureConstants.bitsPerComponent,
          bytesPerRow: bytesPerRow,
          space: colorSpace,
          bitmapInfo: bitmapInfo
        )
      else {
        return false
      }
      ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))
      return true
    }
    guard rendered else { return nil }
    let rgb = FilmicRustBridge.unpackRgbaToRgb(rgba: rgba, width: width, height: height)
    return (width, height, rgb)
  }

  static func makeSyntheticSceneRgb(width: Int, height: Int) -> [UInt8] {
    FilmicRustBridge.fillSyntheticSceneRgb(width: width, height: height)
  }

  /// Encodes an 8-bit RGB buffer into a valid 24-bit uncompressed BMP image (`Data`) in Rust.
  static func encodeRgbToBmp(width: Int, height: Int, rgbBytes: [UInt8]) -> Data {
    FilmicRustBridge.encodeRgbToBmp(rgb: rgbBytes, width: width, height: height)
  }
}
