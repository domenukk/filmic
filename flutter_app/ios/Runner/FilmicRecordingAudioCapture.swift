import AVFoundation
import CoreMedia

/// Microphone audio for one video recording, captured with `AVAudioEngine` instead of an
/// `AVCaptureSession` input.
///
/// Keeping the microphone out of the camera session means:
/// - the mic (and the orange privacy indicator) is only live while a clip records with
///   `enableAudio == true`, never in photo mode or muted video recording;
/// - other apps' audio keeps playing (`.mixWithOthers`) and is not stopped by opening
///   the camera;
/// - Bluetooth HFP headsets (`.allowBluetoothHFP`/`.allowBluetooth`) and external USB / wired
///   microphones route cleanly, and `.measurement` mode disables AGC/DSP when unprocessed
///   recording is requested;
/// - `AVAudioSession.sharedInstance().sampleRate` is queried strictly AFTER session activation
///   so `AVAssetWriterInput` matches the true post-activation hardware sample rate.
final class FilmicRecordingAudioCapture {
  typealias SampleHandler = (CMSampleBuffer) -> Void

  enum AudioCaptureMode: String {
    case videoRecording
    case measurement

    var sessionMode: AVAudioSession.Mode {
      switch self {
      case .videoRecording:
        return .videoRecording
      case .measurement:
        return .measurement
      }
    }

    static func resolve(audioInputModeWire: String?) -> AudioCaptureMode {
      if AudioInputModeWire(wireOrDefault: audioInputModeWire) == .unprocessed
        || audioInputModeWire == AudioCaptureMode.measurement.rawValue
      {
        return .measurement
      }
      return .videoRecording
    }
  }

  /// Tap size in frames (~21 ms at 48 kHz): small enough for tight A/V sync.
  static let tapBufferFrames: AVAudioFrameCount = 1_024
  /// Fallback AAC sample rate when the hardware reports no rate (never used over a live rate).
  static let defaultSampleRate: Double = 48_000.0
  static let defaultChannelCount: Int = 1
  static let maxAacChannelCount: Int = 2
  private static let pcm16FullScale: Double = 32_768.0
  private static let inputBus: AVAudioNodeBus = 0
  private static let queueKey = DispatchSpecificKey<UInt8>()
  private static let audioQueueLabel = "co.dmnk.filmic.audio-capture"

  private static var bluetoothHfpCategoryOption: AVAudioSession.CategoryOptions {
    #if compiler(>=6.2)
      return .allowBluetoothHFP
    #else
      return .allowBluetooth
    #endif
  }

  private static var recordingCategoryOptions: AVAudioSession.CategoryOptions {
    [.mixWithOthers, .defaultToSpeaker, .allowBluetoothA2DP, bluetoothHfpCategoryOption]
  }

  private let engine = AVAudioEngine()
  private let audioQueue: DispatchQueue = {
    let queue = DispatchQueue(label: audioQueueLabel, qos: .userInitiated)
    queue.setSpecific(key: queueKey, value: 1)
    return queue
  }()
  /// Serializes start/stop and generation cancellation across `sessionQueue`, `audioQueue`,
  /// and session-interruption notifications.
  private let stateLock = NSLock()
  private let amplitudeLock = NSLock()
  private var liveRmsLinear: Double = 0.0
  private var livePeakLinear: Double = 0.0
  private var running = false
  private var generation: UInt64 = 0
  private var postActivationSampleRate: Double = defaultSampleRate
  private var postActivationChannelCount: Int = defaultChannelCount

  /// Format the microphone delivers (valid after `prepare(mode:)`).
  private(set) var inputFormat: AVAudioFormat?

  /// True when microphone capture permission is currently granted.
  var isMicrophoneAuthorized: Bool {
    AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
  }

  /// Post-activation hardware sample rate reported by `AVAudioSession` after `setActive(true)`.
  var activeSampleRate: Double {
    stateLock.lock()
    defer { stateLock.unlock() }
    return postActivationSampleRate
  }

  /// Clamped AAC-compatible channel count matching the activated microphone input.
  var activeChannelCount: Int {
    stateLock.lock()
    defer { stateLock.unlock() }
    return min(max(Self.defaultChannelCount, postActivationChannelCount), Self.maxAacChannelCount)
  }

  /// Synchronously activates the recording audio session on `audioQueue` and queries the actual
  /// post-activation hardware sample rate & channel count so `AVAssetWriterInput` is configured
  /// to match the real active route (built-in mic, Bluetooth HFP, or external USB-C audio).
  func prepareSync(
    mode: AudioCaptureMode = .videoRecording
  ) -> (sampleRate: Double, channelCount: Int)? {
    let work: () -> (sampleRate: Double, channelCount: Int)? = {
      guard self.prepare(mode: mode) != nil else { return nil }
      return (sampleRate: self.activeSampleRate, channelCount: self.activeChannelCount)
    }
    if DispatchQueue.getSpecific(key: Self.queueKey) != nil {
      return work()
    }
    return audioQueue.sync(execute: work)
  }

  /// Starts delivering microphone buffers from an already-prepared (`prepareSync`) audio session
  /// on `audioQueue` without stalling `sessionQueue`.
  func startPreparedAsync(clock: CMClock, onSample: @escaping SampleHandler) {
    stateLock.lock()
    generation &+= 1
    let expectedGeneration = generation
    stateLock.unlock()

    audioQueue.async { [weak self] in
      guard let self = self else { return }
      self.stateLock.lock()
      let stale = self.generation != expectedGeneration
      self.stateLock.unlock()
      if stale { return }
      if !self.start(clock: clock, onSample: onSample) {
        NSLog("FilmicRecordingAudioCapture: prepared engine start failed; recording continues silent")
      }
    }
  }

  /// Returns the latest live microphone `(rmsLinear, peakLinear)` in `0.0...1.0` while running.
  func latestLiveAmplitude() -> (rms: Double, peak: Double)? {
    stateLock.lock()
    let isActive = running
    stateLock.unlock()
    guard isActive else { return nil }
    amplitudeLock.lock()
    let levels = (rms: liveRmsLinear, peak: livePeakLinear)
    amplitudeLock.unlock()
    return levels
  }

  /// Activates the recording audio session, resets `AVAudioEngine` so its input node adopts the
  /// active route, and reads the true post-activation hardware sample rate & microphone format.
  /// Returns `nil` (record without audio) when the mic is not authorized or unavailable.
  func prepare(mode: AudioCaptureMode = .videoRecording) -> AVAudioFormat? {
    guard isMicrophoneAuthorized else { return nil }
    let session = AVAudioSession.sharedInstance()
    do {
      try session.setCategory(
        .playAndRecord,
        mode: mode.sessionMode,
        options: Self.recordingCategoryOptions
      )
      try session.setActive(true)
      // Reset after activation so AVAudioInputNode re-queries the activated route (e.g., USB-C
      // interface or Bluetooth HFP mic) before reading outputFormat(forBus: 0).
      engine.reset()
      let sessionRate = session.sampleRate
      let format = engine.inputNode.outputFormat(forBus: Self.inputBus)
      guard format.sampleRate > 0, format.channelCount > 0 else {
        NSLog("FilmicRecordingAudioCapture: no microphone input format after session activation")
        deactivateSession()
        return nil
      }
      let resolvedRate =
        (sessionRate.isFinite && sessionRate > 0.0) ? sessionRate : format.sampleRate
      let resolvedChannels = min(
        max(Self.defaultChannelCount, Int(format.channelCount)),
        Self.maxAacChannelCount
      )
      stateLock.lock()
      inputFormat = format
      postActivationSampleRate = resolvedRate > 0.0 ? resolvedRate : Self.defaultSampleRate
      postActivationChannelCount = resolvedChannels
      stateLock.unlock()
      return format
    } catch {
      NSLog("FilmicRecordingAudioCapture: audio session failed: %@", error.localizedDescription)
      return nil
    }
  }

  /// Starts delivering microphone buffers (already in `clock` time) to `onSample`.
  func start(clock: CMClock, onSample: @escaping SampleHandler) -> Bool {
    stateLock.lock()
    defer { stateLock.unlock() }
    guard !running, let format = inputFormat,
      let formatDescription = Self.formatDescription(for: format)
    else { return false }
    let input = engine.inputNode
    input.installTap(onBus: Self.inputBus, bufferSize: Self.tapBufferFrames, format: format) {
      [weak self] buffer, time in
      if let self = self {
        let levels = Self.computePcmBufferAmplitude(buffer)
        self.amplitudeLock.lock()
        self.liveRmsLinear = levels.rms
        self.livePeakLinear = levels.peak
        self.amplitudeLock.unlock()
      }
      guard
        let pts = Self.presentationTime(of: time, in: clock),
        let sample = Self.makeSampleBuffer(
          from: buffer, presentationTime: pts, formatDescription: formatDescription)
      else { return }
      onSample(sample)
    }
    do {
      try engine.start()
    } catch {
      NSLog("FilmicRecordingAudioCapture: engine start failed: %@", error.localizedDescription)
      input.removeTap(onBus: Self.inputBus)
      inputFormat = nil
      deactivateSession()
      return false
    }
    running = true
    return true
  }

  /// Stops the microphone and hands the audio session back to other apps.
  func stop() {
    stateLock.lock()
    generation &+= 1
    stateLock.unlock()
    if DispatchQueue.getSpecific(key: Self.queueKey) != nil {
      stopNow()
    } else {
      audioQueue.sync { self.stopNow() }
    }
  }

  private func stopNow() {
    stateLock.lock()
    let wasRunning = running
    let hadFormat = inputFormat != nil
    running = false
    inputFormat = nil
    postActivationSampleRate = Self.defaultSampleRate
    postActivationChannelCount = Self.defaultChannelCount
    stateLock.unlock()
    amplitudeLock.lock()
    liveRmsLinear = 0.0
    livePeakLinear = 0.0
    amplitudeLock.unlock()
    if wasRunning {
      engine.inputNode.removeTap(onBus: Self.inputBus)
      engine.stop()
    }
    if wasRunning || hadFormat {
      deactivateSession()
    }
  }

  private func deactivateSession() {
    do {
      try AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    } catch {
      NSLog(
        "FilmicRecordingAudioCapture: audio session deactivation failed: %@",
        error.localizedDescription)
    }
  }

  // MARK: - Pure helpers (unit tested)

  static func formatDescription(for format: AVAudioFormat) -> CMAudioFormatDescription? {
    var description: CMAudioFormatDescription?
    let status = CMAudioFormatDescriptionCreate(
      allocator: kCFAllocatorDefault,
      asbd: format.streamDescription,
      layoutSize: 0,
      layout: nil,
      magicCookieSize: 0,
      magicCookie: nil,
      extensions: nil,
      formatDescriptionOut: &description)
    return status == noErr ? description : nil
  }

  /// Host time of `time` expressed in `clock` (the camera session's clock).
  static func presentationTime(of time: AVAudioTime, in clock: CMClock) -> CMTime? {
    guard time.isHostTimeValid else { return nil }
    let hostTime = CMClockMakeHostTimeFromSystemUnits(time.hostTime)
    let hostClock = CMClockGetHostTimeClock()
    if CFEqual(clock, hostClock) {
      return hostTime
    }
    let converted = CMSyncConvertTime(hostTime, from: hostClock, to: clock)
    return converted.isValid ? converted : nil
  }

  /// Wraps `buffer` (PCM) in a `CMSampleBuffer` stamped `presentationTime`.
  static func makeSampleBuffer(
    from buffer: AVAudioPCMBuffer,
    presentationTime: CMTime,
    formatDescription: CMAudioFormatDescription
  ) -> CMSampleBuffer? {
    let frames = CMItemCount(buffer.frameLength)
    let sampleRate = buffer.format.sampleRate
    guard frames > 0, sampleRate > 0 else { return nil }
    var timing = CMSampleTimingInfo(
      duration: CMTime(value: 1, timescale: CMTimeScale(sampleRate.rounded())),
      presentationTimeStamp: presentationTime,
      decodeTimeStamp: .invalid)
    var sample: CMSampleBuffer?
    var status = CMSampleBufferCreate(
      allocator: kCFAllocatorDefault,
      dataBuffer: nil,
      dataReady: false,
      makeDataReadyCallback: nil,
      refcon: nil,
      formatDescription: formatDescription,
      sampleCount: frames,
      sampleTimingEntryCount: 1,
      sampleTimingArray: &timing,
      sampleSizeEntryCount: 0,
      sampleSizeArray: nil,
      sampleBufferOut: &sample)
    guard status == noErr, let sampleBuffer = sample else { return nil }
    status = CMSampleBufferSetDataBufferFromAudioBufferList(
      sampleBuffer,
      blockBufferAllocator: kCFAllocatorDefault,
      blockBufferMemoryAllocator: kCFAllocatorDefault,
      flags: 0,
      bufferList: buffer.audioBufferList)
    return status == noErr ? sampleBuffer : nil
  }

  /// Computes zero-allocation `(rms, peak)` linear amplitude in `0.0...1.0` from `buffer`.
  static func computePcmBufferAmplitude(_ buffer: AVAudioPCMBuffer) -> (rms: Double, peak: Double) {
    let frameCount = Int(buffer.frameLength)
    let channels = Int(buffer.format.channelCount)
    guard frameCount > 0, channels > 0 else { return (0.0, 0.0) }
    var sumSq = 0.0
    var peakAbs = 0.0
    var totalSamples = 0
    if let floatChannels = buffer.floatChannelData {
      for ch in 0..<channels {
        let ptr = floatChannels[ch]
        for i in 0..<frameCount {
          let s = Double(ptr[i])
          guard s.isFinite else { continue }
          let mag = abs(s)
          if mag > peakAbs { peakAbs = mag }
          sumSq += s * s
          totalSamples += 1
        }
      }
    } else if let int16Channels = buffer.int16ChannelData {
      for ch in 0..<channels {
        let ptr = int16Channels[ch]
        for i in 0..<frameCount {
          let s = Double(ptr[i]) / pcm16FullScale
          let mag = abs(s)
          if mag > peakAbs { peakAbs = mag }
          sumSq += s * s
          totalSamples += 1
        }
      }
    }
    guard totalSamples > 0 else { return (0.0, 0.0) }
    let rms = min(max((sumSq / Double(totalSamples)).squareRoot(), 0.0), 1.0)
    let peak = min(max(peakAbs, 0.0), 1.0)
    return (rms, peak)
  }
}
