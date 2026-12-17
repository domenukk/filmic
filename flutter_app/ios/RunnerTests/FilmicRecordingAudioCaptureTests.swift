import AVFoundation
import CoreMedia
import XCTest

@testable import Runner

/// `FilmicRecordingAudioCapture` helpers: PCM buffers become correctly stamped
/// `CMSampleBuffer`s on the camera clock, and an AAC writer track fed with them muxes
/// next to video into a clip of the right length (tiny synthetic data, no microphone).
final class FilmicRecordingAudioCaptureTests: XCTestCase {
  private static let sampleRate = 48_000.0
  private static let frames: AVAudioFrameCount = 1_024
  private static let captureTimescale: CMTimeScale = 48_000
  private static let firstHostSeconds = 2_000.0
  private static let toneAmplitude: Float = 0.25
  private static let toneCyclesPerBuffer: Float = 8
  private static let videoFps: Int32 = 30
  private static let videoSide = 64
  private static let clipSeconds = 1.0
  private static let durationTolerance = 0.1
  private static let aacBitRate = 64_000

  private func monoFormat() throws -> AVAudioFormat {
    try XCTUnwrap(
      AVAudioFormat(
        commonFormat: .pcmFormatFloat32, sampleRate: Self.sampleRate, channels: 1,
        interleaved: false))
  }

  private func toneBuffer(format: AVAudioFormat) throws -> AVAudioPCMBuffer {
    let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: Self.frames))
    buffer.frameLength = Self.frames
    let samples = try XCTUnwrap(buffer.floatChannelData?[0])
    for i in 0..<Int(Self.frames) {
      let phase = Float(i) / Float(Self.frames) * Self.toneCyclesPerBuffer * 2 * .pi
      samples[i] = Self.toneAmplitude * sin(phase)
    }
    return buffer
  }

  func testFormatDescriptionMatchesTheMicrophoneFormat() throws {
    let format = try monoFormat()
    let description = try XCTUnwrap(FilmicRecordingAudioCapture.formatDescription(for: format))
    let asbd = try XCTUnwrap(CMAudioFormatDescriptionGetStreamBasicDescription(description))
    XCTAssertEqual(asbd.pointee.mSampleRate, Self.sampleRate)
    XCTAssertEqual(asbd.pointee.mChannelsPerFrame, 1)
    XCTAssertEqual(asbd.pointee.mFormatID, kAudioFormatLinearPCM)
  }

  func testSampleBufferCarriesEveryFrameAndThePresentationTime() throws {
    let format = try monoFormat()
    let description = try XCTUnwrap(FilmicRecordingAudioCapture.formatDescription(for: format))
    let pts = CMTime(seconds: Self.firstHostSeconds, preferredTimescale: Self.captureTimescale)
    let sample = try XCTUnwrap(
      FilmicRecordingAudioCapture.makeSampleBuffer(
        from: try toneBuffer(format: format), presentationTime: pts,
        formatDescription: description))
    XCTAssertEqual(CMSampleBufferGetNumSamples(sample), CMItemCount(Self.frames))
    XCTAssertEqual(CMSampleBufferGetPresentationTimeStamp(sample), pts)
    XCTAssertTrue(CMSampleBufferDataIsReady(sample))
    let expectedDuration = Double(Self.frames) / Self.sampleRate
    XCTAssertEqual(CMTimeGetSeconds(CMSampleBufferGetDuration(sample)), expectedDuration, accuracy: 1e-6)
  }

  func testEmptyBufferIsRejected() throws {
    let format = try monoFormat()
    let description = try XCTUnwrap(FilmicRecordingAudioCapture.formatDescription(for: format))
    let empty = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: Self.frames))
    empty.frameLength = 0
    XCTAssertNil(
      FilmicRecordingAudioCapture.makeSampleBuffer(
        from: empty, presentationTime: .zero, formatDescription: description))
  }

  func testHostTimeMapsOntoTheHostClockUnchanged() throws {
    let hostTicks = mach_absolute_time()
    let time = AVAudioTime(hostTime: hostTicks)
    let pts = try XCTUnwrap(
      FilmicRecordingAudioCapture.presentationTime(of: time, in: CMClockGetHostTimeClock()))
    XCTAssertEqual(pts, CMClockMakeHostTimeFromSystemUnits(hostTicks))
  }

  func testTimeWithoutHostTimeIsDropped() {
    let time = AVAudioTime(sampleTime: 0, atRate: Self.sampleRate)
    XCTAssertNil(
      FilmicRecordingAudioCapture.presentationTime(of: time, in: CMClockGetHostTimeClock()))
  }

  func testAudioInputModeWireResolvesUnprocessedToMeasurementAndComputesPcmAmplitude() throws {
    XCTAssertEqual(FilmicCameraArg.audioInputMode, "audioInputMode")
    XCTAssertEqual(
      FilmicRecordingAudioCapture.AudioCaptureMode.resolve(audioInputModeWire: nil),
      .videoRecording
    )
    XCTAssertEqual(
      FilmicRecordingAudioCapture.AudioCaptureMode.resolve(audioInputModeWire: "standard"),
      .videoRecording
    )
    XCTAssertEqual(
      FilmicRecordingAudioCapture.AudioCaptureMode.resolve(audioInputModeWire: "unprocessed"),
      .measurement
    )

    let format = try monoFormat()
    let buffer = try toneBuffer(format: format)
    let levels = FilmicRecordingAudioCapture.computePcmBufferAmplitude(buffer)
    let expectedRms = Double(Self.toneAmplitude) / 2.0.squareRoot()
    XCTAssertEqual(levels.rms, expectedRms, accuracy: 0.01)
    XCTAssertEqual(levels.peak, Double(Self.toneAmplitude), accuracy: 0.01)
  }

  /// Video frames plus engine-style audio buffers on one host-time timeline mux into a clip
  /// with an AAC track of the recorded length.
  func testAudioSamplesMuxWithVideoIntoAFullLengthClip() throws {
    let url = FileManager.default.temporaryDirectory
      .appendingPathComponent("filmic_audio_mux_\(UUID().uuidString).mp4")
    defer {
      do { try FileManager.default.removeItem(at: url) } catch {}
    }
    let writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
    let video = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: AVVideoCodecType.h264,
        AVVideoWidthKey: Self.videoSide,
        AVVideoHeightKey: Self.videoSide,
      ])
    video.expectsMediaDataInRealTime = true
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: video,
      sourcePixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
        kCVPixelBufferWidthKey as String: Self.videoSide,
        kCVPixelBufferHeightKey as String: Self.videoSide,
      ])
    let format = try monoFormat()
    let audio = AVAssetWriterInput(
      mediaType: .audio,
      outputSettings: [
        AVFormatIDKey: kAudioFormatMPEG4AAC,
        AVNumberOfChannelsKey: 1,
        AVSampleRateKey: Self.sampleRate,
        AVEncoderBitRateKey: Self.aacBitRate,
      ])
    audio.expectsMediaDataInRealTime = true
    writer.add(video)
    writer.add(audio)
    XCTAssertTrue(writer.startWriting())
    let start = CMTime(seconds: Self.firstHostSeconds, preferredTimescale: Self.captureTimescale)
    writer.startSession(atSourceTime: start)

    let description = try XCTUnwrap(FilmicRecordingAudioCapture.formatDescription(for: format))
    let buffer = try toneBuffer(format: format)
    let videoFrames = Int(Self.clipSeconds * Double(Self.videoFps))
    let audioBuffers = Int((Self.clipSeconds * Self.sampleRate / Double(Self.frames)).rounded(.up))
    var nextAudio = 0
    for frame in 0..<videoFrames {
      let videoPts = start + CMTime(value: CMTimeValue(frame), timescale: Self.videoFps)
      // Interleave like real capture: audio up to the current video time first.
      while nextAudio < audioBuffers {
        let audioPts =
          start
          + CMTime(
            value: CMTimeValue(nextAudio) * CMTimeValue(Self.frames),
            timescale: Self.captureTimescale)
        guard audioPts <= videoPts else { break }
        while !audio.isReadyForMoreMediaData { usleep(1_000) }
        let sample = try XCTUnwrap(
          FilmicRecordingAudioCapture.makeSampleBuffer(
            from: buffer, presentationTime: audioPts, formatDescription: description))
        XCTAssertTrue(audio.append(sample))
        nextAudio += 1
      }
      var pixelBuffer: CVPixelBuffer?
      CVPixelBufferPoolCreatePixelBuffer(nil, try XCTUnwrap(adaptor.pixelBufferPool), &pixelBuffer)
      while !video.isReadyForMoreMediaData { usleep(1_000) }
      XCTAssertTrue(adaptor.append(try XCTUnwrap(pixelBuffer), withPresentationTime: videoPts))
    }
    audio.markAsFinished()
    video.markAsFinished()
    writer.endSession(
      atSourceTime: start + CMTime(seconds: Self.clipSeconds, preferredTimescale: Self.captureTimescale))
    let done = expectation(description: "finish")
    writer.finishWriting { done.fulfill() }
    wait(for: [done], timeout: 10)
    XCTAssertEqual(writer.status, .completed, writer.error?.localizedDescription ?? "")

    let asset = AVURLAsset(url: url)
    let audioTrack = try XCTUnwrap(asset.tracks(withMediaType: .audio).first)
    XCTAssertEqual(CMTimeGetSeconds(asset.duration), Self.clipSeconds, accuracy: Self.durationTolerance)
    XCTAssertEqual(
      CMTimeGetSeconds(audioTrack.timeRange.start), 0, accuracy: Self.durationTolerance,
      "audio must start with the video, not at host time")
  }
}
