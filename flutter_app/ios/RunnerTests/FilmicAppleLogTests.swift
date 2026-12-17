import AVFoundation
import CoreImage
import CoreVideo
import ImageIO
import XCTest

@testable import Runner

/// 10-bit `x420` buffers like the camera delivers in Apple Log mode (BT.2020, video range).
enum LogPixelSupport {
  /// 10-bit samples sit in the high bits of each little-endian 16-bit word.
  static let sampleShift: UInt16 = 6
  static let chromaPairSamples = 2

  static func makeX420(
    width: Int, height: Int, luma: UInt16, cb: UInt16, cr: UInt16, appleLog: Bool
  ) -> CVPixelBuffer? {
    let attributes: [String: Any] = [
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    var created: CVPixelBuffer?
    guard
      CVPixelBufferCreate(
        kCFAllocatorDefault, width, height, FilmicAppleLogMode.logPixelFormat,
        attributes as CFDictionary, &created) == kCVReturnSuccess,
      let buffer = created
    else {
      return nil
    }
    CVPixelBufferLockBaseAddress(buffer, [])
    fill(plane: 0, of: buffer, pattern: [luma << sampleShift])
    fill(plane: 1, of: buffer, pattern: [cb << sampleShift, cr << sampleShift])
    CVPixelBufferUnlockBaseAddress(buffer, [])
    CVBufferSetAttachment(
      buffer, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_2020, .shouldPropagate)
    CVBufferSetAttachment(
      buffer, kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_2020,
      .shouldPropagate)
    if appleLog, #available(iOS 17.2, *) {
      CVBufferSetAttachment(
        buffer, kCVImageBufferLogTransferFunctionKey, kCVImageBufferLogTransferFunction_AppleLog,
        .shouldPropagate)
    }
    return buffer
  }

  private static func fill(plane: Int, of buffer: CVPixelBuffer, pattern: [UInt16]) {
    guard let base = CVPixelBufferGetBaseAddressOfPlane(buffer, plane) else { return }
    let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, plane)
    let samplesPerRow = CVPixelBufferGetWidthOfPlane(buffer, plane) * pattern.count
    for row in 0..<CVPixelBufferGetHeightOfPlane(buffer, plane) {
      let words = (base + row * stride).assumingMemoryBound(to: UInt16.self)
      for index in 0..<samplesPerRow {
        words[index] = pattern[index % pattern.count].littleEndian
      }
    }
  }
}

/// Apple Log mode: format choice, track orientation, the Rust display cube applied to Log
/// frames (preview, stills), and untouched Log frames written and recognized for grading.
final class FilmicAppleLogTests: XCTestCase {
  private typealias Candidate = FilmicLogFormatCandidate

  // Format picker fixtures (an iPhone 15 Pro-like format list).
  private static let photoFormat = Candidate(
    width: 4032, height: 3024, maxFrameRate: 30, supportsAppleLog: false, isTenBit: false)
  private static let log1080p60 = Candidate(
    width: 1920, height: 1080, maxFrameRate: 60, supportsAppleLog: true, isTenBit: true)
  private static let log1080p30 = Candidate(
    width: 1920, height: 1080, maxFrameRate: 30, supportsAppleLog: true, isTenBit: true)
  private static let log4k30 = Candidate(
    width: 3840, height: 2160, maxFrameRate: 30, supportsAppleLog: true, isTenBit: true)
  private static let logFourThree = Candidate(
    width: 1920, height: 1440, maxFrameRate: 30, supportsAppleLog: true, isTenBit: true)
  private static let eightBit1080p = Candidate(
    width: 1920, height: 1080, maxFrameRate: 30, supportsAppleLog: true, isTenBit: false)
  private static let clipWidth = 1920
  private static let clipHeight = 1080
  private static let uhdWidth = 3840
  private static let uhdHeight = 2160
  private static let fps = 30
  private static let highSpeedFps = 240

  // Pixel fixtures.
  private static let frameWidth = 64
  private static let frameHeight = 48
  private static let neutralChroma: UInt16 = 512
  private static let lumaBlack: UInt16 = 64
  private static let lumaRange = 876.0
  private static let chromaRange = 896.0
  /// Neutral Log level on an exact lattice node of the 33³ cube (node 8 of 32 = 0.25).
  private static let latticeNode = 8
  private static let latticeLevel = 0.25
  private static let midLuma: UInt16 = 502
  private static let redChroma: UInt16 = 700
  private static let byteScale = 255.0
  private static let channelTolerance = 2.0
  private static let jpegTolerance = 4.0
  // BT.2020 non-constant-luminance Y'CbCr → R'G'B'.
  private static let bt2020RedCr = 1.4746
  private static let bt2020GreenCb = 0.164_553
  private static let bt2020GreenCr = 0.571_353
  private static let bt2020BlueCb = 1.8814

  // Writer fixtures.
  private static let clipFrameWidth = 192
  private static let clipFrameHeight = 128
  private static let clipFrames = 15
  private static let waitSeconds: TimeInterval = 60
  private static let durationTolerance = 0.05
  private static let geometryAccuracy = 1e-9
  /// Pixel centers sit half a pixel inside their pixel.
  private static let pixelCenterOffset = 0.5

  private var workDirectory: URL!

  override func setUpWithError() throws {
    workDirectory = FileManager.default.temporaryDirectory
      .appendingPathComponent("filmic_apple_log_tests_\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: workDirectory, withIntermediateDirectories: true)
  }

  override func tearDownWithError() throws {
    if let directory = workDirectory, FileManager.default.fileExists(atPath: directory.path) {
      try FileManager.default.removeItem(at: directory)
    }
  }

  // MARK: - Format picker

  func testPicksTheSmallestTenBitAppleLogFormatCoveringTheClip() {
    let log1080p30ProRes422 = Candidate(
      width: 1920, height: 1080, maxFrameRate: 30, supportsAppleLog: true, isTenBit: true,
      prefersChroma420: false)
    let formats = [
      Self.photoFormat, Self.log4k30, Self.log1080p60, log1080p30ProRes422, Self.eightBit1080p,
      Self.log1080p30, Self.logFourThree,
    ]
    let picked = FilmicAppleLogFormatPicker.pick(
      formats, width: Self.clipWidth, height: Self.clipHeight, fps: Self.fps)
    XCTAssertEqual(picked, formats.firstIndex(of: Self.log1080p30))
    let portrait = FilmicAppleLogFormatPicker.pick(
      formats, width: Self.clipHeight, height: Self.clipWidth, fps: Self.fps)
    XCTAssertEqual(portrait, picked, "portrait requests pick the same landscape sensor format")
    let only422 = [Self.photoFormat, log1080p30ProRes422]
    XCTAssertEqual(
      FilmicAppleLogFormatPicker.pick(
        only422, width: Self.clipWidth, height: Self.clipHeight, fps: Self.fps),
      only422.firstIndex(of: log1080p30ProRes422),
      "4:2:2 Apple Log formats still qualify when no 4:2:0 Apple Log format is offered")
  }

  func testFallsBackToTheLargestFormatOrNone() {
    let only1080p = [Self.photoFormat, Self.log1080p30]
    XCTAssertEqual(
      FilmicAppleLogFormatPicker.pick(
        only1080p, width: Self.uhdWidth, height: Self.uhdHeight, fps: Self.fps),
      only1080p.firstIndex(of: Self.log1080p30))
    let onlyFourThree = [Self.photoFormat, Self.logFourThree]
    XCTAssertEqual(
      FilmicAppleLogFormatPicker.pick(
        onlyFourThree, width: Self.clipWidth, height: Self.clipHeight, fps: Self.fps),
      onlyFourThree.firstIndex(of: Self.logFourThree),
      "another aspect ratio still beats no Log at all")
    XCTAssertNil(
      FilmicAppleLogFormatPicker.pick(
        [Self.photoFormat, Self.eightBit1080p], width: Self.clipWidth, height: Self.clipHeight,
        fps: Self.fps))
    XCTAssertNil(
      FilmicAppleLogFormatPicker.pick(
        [Self.log1080p60], width: Self.clipWidth, height: Self.clipHeight,
        fps: Self.highSpeedFps))
  }

  // MARK: - Track orientation

  func testTrackTransformShowsEveryOrientationLikeThePixelMapping() {
    let width = Self.frameWidth
    let height = Self.frameHeight
    let half = Self.pixelCenterOffset
    for mirrored in [false, true] {
      for turns in FilmicQuarterTurn.allCases {
        let orientation = FilmicImageOrientation(mirrored: mirrored, turns: turns)
        let transform = FilmicRecordingGeometry.trackTransform(
          for: orientation, width: width, height: height)
        for (x, y) in [(0, 0), (width - 1, 0), (0, height - 1), (width / 3, height / 4)] {
          let shown = CGPoint(x: Double(x) + half, y: Double(y) + half).applying(transform)
          let expected = orientation.map(x: x, y: y, width: width, height: height)
          XCTAssertEqual(
            shown.x, Double(expected.x) + half, accuracy: Self.geometryAccuracy, "\(orientation)")
          XCTAssertEqual(
            shown.y, Double(expected.y) + half, accuracy: Self.geometryAccuracy, "\(orientation)")
        }
        let display = FilmicRecordingGeometry.displaySize(
          naturalSize: CGSize(width: width, height: height), preferredTransform: transform)
        let size = orientation.outputSize(width: width, height: height)
        XCTAssertEqual(display, CGSize(width: size.width, height: size.height), "\(orientation)")
      }
    }
  }

  // MARK: - Display cube on Log frames

  private func centerPixel(_ buffer: CVPixelBuffer) -> (r: UInt8, g: UInt8, b: UInt8) {
    let pixels = PixelTestSupport.read(buffer)
    return pixels[pixels.count / 2][pixels[0].count / 2]
  }

  private static func lattice(_ cube: Data, node: Int) -> Double {
    let edge = FilmicLogDisplayCube.edge
    let index = (node + node * edge + node * edge * edge) * FilmicLogDisplayCube.channels
    return cube.withUnsafeBytes {
      Double($0.load(fromByteOffset: index * MemoryLayout<Float>.size, as: Float.self))
    }
  }

  private static func luma(for level: Double) -> UInt16 {
    UInt16((Double(lumaBlack) + level * lumaRange).rounded())
  }

  /// Assumption check: Core Image decodes 10-bit video-range `x420` with the BT.2020 matrix
  /// the camera attaches, so the cube receives the same `R'G'B'` the Rust developer decodes.
  func testCoreImageDecodesTenBitVideoRangeWithTheBt2020Matrix() throws {
    let source = try XCTUnwrap(
      LogPixelSupport.makeX420(
        width: Self.frameWidth, height: Self.frameHeight, luma: Self.midLuma,
        cb: Self.neutralChroma, cr: Self.redChroma, appleLog: false))
    let rendered = try XCTUnwrap(PixelTestSupport.render(CIImage(cvPixelBuffer: source)))
    let pixel = centerPixel(rendered)
    let y = (Double(Self.midLuma) - Double(Self.lumaBlack)) / Self.lumaRange
    let cr = (Double(Self.redChroma) - Double(Self.neutralChroma)) / Self.chromaRange
    XCTAssertEqual(Double(pixel.r), (y + Self.bt2020RedCr * cr) * Self.byteScale,
      accuracy: Self.channelTolerance)
    XCTAssertEqual(Double(pixel.g), (y - Self.bt2020GreenCr * cr) * Self.byteScale,
      accuracy: Self.channelTolerance)
    XCTAssertEqual(Double(pixel.b), y * Self.byteScale, accuracy: Self.channelTolerance)
  }

  func testAppleLogFramesPreviewThroughTheRustCubeAndSdrFramesDoNot() throws {
    let cube = try XCTUnwrap(FilmicLogDisplayCube.appleLog, "engine cube symbol")
    let expected = Self.lattice(cube, node: Self.latticeNode) * Self.byteScale
    let luma = Self.luma(for: Self.latticeLevel)
    let resampler = FilmicPreviewResampler()
    for appleLog in [true, false] {
      let source = try XCTUnwrap(
        LogPixelSupport.makeX420(
          width: Self.frameWidth, height: Self.frameHeight, luma: luma, cb: Self.neutralChroma,
          cr: Self.neutralChroma, appleLog: appleLog))
      XCTAssertEqual(FilmicLogDisplayCube.isAppleLog(source), appleLog)
      let output = try XCTUnwrap(
        resampler.render(
          source, width: Self.frameHeight / 2, height: Self.frameWidth / 2,
          sensorOrientationDegrees: FilmicPreviewResampler.rotatedSensorOrientationDegrees,
          mirrorHorizontal: false, cropFactor: FilmicCaptureConstants.minCropFactor))
      let pixel = centerPixel(output)
      let level = appleLog ? expected : Self.latticeLevel * Self.byteScale
      for channel in [pixel.r, pixel.g, pixel.b] {
        XCTAssertEqual(Double(channel), level, accuracy: Self.channelTolerance, "Log \(appleLog)")
      }
    }
  }

  func testStillsOfAppleLogFramesAreDisplayMapped() throws {
    let cube = try XCTUnwrap(FilmicLogDisplayCube.appleLog, "engine cube symbol")
    let expected = Self.lattice(cube, node: Self.latticeNode) * Self.byteScale
    let source = try XCTUnwrap(
      LogPixelSupport.makeX420(
        width: Self.frameWidth, height: Self.frameHeight,
        luma: Self.luma(for: Self.latticeLevel), cb: Self.neutralChroma, cr: Self.neutralChroma,
        appleLog: true))
    let jpeg = try XCTUnwrap(
      FilmicRecordingStillCapture.jpegData(
        from: source, context: CIContext(), quality: FilmicRecordingStillCapture.jpegQuality))
    let image = try XCTUnwrap(
      CGImageSourceCreateWithData(jpeg as CFData, nil).flatMap {
        CGImageSourceCreateImageAtIndex($0, 0, nil)
      })
    XCTAssertEqual(image.width, Self.frameWidth, "stills stay sensor-native")
    let decoded = try XCTUnwrap(PixelTestSupport.render(CIImage(cgImage: image)))
    let pixel = centerPixel(decoded)
    XCTAssertEqual(Double(pixel.g), expected, accuracy: Self.jpegTolerance)
  }

  // MARK: - Clip folder

  func testClipsGoToTheRequestedFolderInsideTheSandboxOnly() throws {
    let inside = URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true)
      .appendingPathComponent("filmic_clips_\(UUID().uuidString)", isDirectory: true)
    let symlinkRoot = workDirectory.appendingPathComponent("sandbox_link", isDirectory: true)
    let realRoot = workDirectory.appendingPathComponent("sandbox_real", isDirectory: true)
    try FileManager.default.createDirectory(at: realRoot, withIntermediateDirectories: true)
    try FileManager.default.createSymbolicLink(at: symlinkRoot, withDestinationURL: realRoot)
    defer {
      if FileManager.default.fileExists(atPath: inside.path) {
        XCTAssertNoThrow(try FileManager.default.removeItem(at: inside))
      }
    }
    let resolved = try FilmicVideoRecorder.clipDirectory(requested: inside.path)
    XCTAssertEqual(resolved.standardizedFileURL.path, inside.standardizedFileURL.path)
    XCTAssertTrue(FileManager.default.fileExists(atPath: resolved.path), "created on demand")
    // Simulates iOS `/private/var/mobile/...` requested path vs `/var/mobile/...` NSHomeDirectory.
    let nestedUnderReal = realRoot.appendingPathComponent("roll/videos", isDirectory: true)
    let resolvedViaSymlinkRoot = try FilmicCaptureCache.clipDirectory(
      requested: nestedUnderReal.path,
      allowedRoots: [symlinkRoot.path]
    )
    XCTAssertEqual(resolvedViaSymlinkRoot.path, nestedUnderReal.path)
    XCTAssertTrue(FileManager.default.fileExists(atPath: resolvedViaSymlinkRoot.path))
    let resolvedExisting = try FilmicCaptureCache.clipDirectory(
      requested: nestedUnderReal.path,
      allowedRoots: [symlinkRoot.path]
    )
    XCTAssertEqual(resolvedExisting.path, nestedUnderReal.path)
    XCTAssertEqual(
      try FilmicVideoRecorder.clipDirectory(requested: nil),
      try FilmicCaptureCache.appDefault().directory, "no folder keeps the capture cache")
    let escaping = inside.appendingPathComponent("../../../../outside", isDirectory: true)
    XCTAssertThrowsError(try FilmicVideoRecorder.clipDirectory(requested: escaping.path))
  }

  // MARK: - Untouched Log clip

  private func sampleBuffer(_ pixels: CVPixelBuffer, frame: Int) throws -> CMSampleBuffer {
    var format: CMVideoFormatDescription?
    XCTAssertEqual(
      CMVideoFormatDescriptionCreateForImageBuffer(
        allocator: kCFAllocatorDefault, imageBuffer: pixels, formatDescriptionOut: &format),
      noErr)
    var timing = CMSampleTimingInfo(
      duration: CMTime(value: 1, timescale: CMTimeScale(Self.fps)),
      presentationTimeStamp: CMTime(value: CMTimeValue(frame), timescale: CMTimeScale(Self.fps)),
      decodeTimeStamp: .invalid)
    var sample: CMSampleBuffer?
    XCTAssertEqual(
      CMSampleBufferCreateReadyWithImageBuffer(
        allocator: kCFAllocatorDefault, imageBuffer: pixels,
        formatDescription: try XCTUnwrap(format), sampleTiming: &timing,
        sampleBufferOut: &sample),
      noErr)
    return try XCTUnwrap(sample)
  }

  func testLogFramesAreWrittenUntouchedAndRecognizedAsAppleLog() throws {
    let url = workDirectory.appendingPathComponent("clip.\(FilmicLogRecording.fileExtension)")
    let orientation = FilmicRecordingGeometry.recordingOrientation(
      sensorOrientationDegrees: FilmicIosCaptureConstants.backSensorOrientationDegrees,
      mirrorHorizontally: false, deviceRotationDegrees: 0)
    let transform = FilmicRecordingGeometry.trackTransform(
      for: orientation, width: Self.clipFrameWidth, height: Self.clipFrameHeight)
    let (writer, input) = try FilmicLogRecording.makeWriter(
      videoUrl: url, width: Self.clipFrameWidth, height: Self.clipFrameHeight, fps: Self.fps,
      transform: transform)
    input.expectsMediaDataInRealTime = false
    XCTAssertTrue(writer.startWriting(), "\(String(describing: writer.error))")
    writer.startSession(atSourceTime: .zero)
    let frame = try XCTUnwrap(
      LogPixelSupport.makeX420(
        width: Self.clipFrameWidth, height: Self.clipFrameHeight,
        luma: Self.luma(for: Self.latticeLevel), cb: Self.neutralChroma, cr: Self.neutralChroma,
        appleLog: true))
    let samples = try (0..<Self.clipFrames).map { try sampleBuffer(frame, frame: $0) }
    let done = expectation(description: "frames appended")
    var next = 0
    input.requestMediaDataWhenReady(on: DispatchQueue(label: "apple_log.writer")) {
      while input.isReadyForMoreMediaData && next < samples.count {
        XCTAssertTrue(input.append(samples[next]), "\(String(describing: writer.error))")
        next += 1
      }
      if next >= samples.count {
        input.markAsFinished()
        done.fulfill()
      }
    }
    wait(for: [done], timeout: Self.waitSeconds)
    let finished = expectation(description: "finished")
    writer.finishWriting { finished.fulfill() }
    wait(for: [finished], timeout: Self.waitSeconds)
    XCTAssertEqual(writer.status, .completed, "\(String(describing: writer.error))")

    let asset = AVURLAsset(url: url)
    let track = try XCTUnwrap(asset.tracks(withMediaType: .video).first)
    XCTAssertEqual(
      track.naturalSize, CGSize(width: Self.clipFrameWidth, height: Self.clipFrameHeight))
    XCTAssertEqual(track.preferredTransform, transform, "orientation lives in the track")
    XCTAssertEqual(
      CMTimeGetSeconds(asset.duration), Double(Self.clipFrames) / Double(Self.fps),
      accuracy: Self.durationTolerance)
    XCTAssertEqual(
      FilmicVideoDeveloper.resolveTrackTransfer(track: track, requested: .appleLog), .appleLog)
    XCTAssertEqual(
      FilmicVideoDeveloper.resolveTrackTransfer(track: track, requested: .sdr), .sdr)
  }
}
