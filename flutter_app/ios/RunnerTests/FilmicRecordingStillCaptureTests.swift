import CoreVideo
import ImageIO
import XCTest

@testable import Runner

final class FilmicRecordingStillCaptureTests: XCTestCase {
  private static let waitSeconds: TimeInterval = 5
  private static let shortTimeoutSeconds: TimeInterval = 0.05
  private static let frameWidth = 64
  private static let frameHeight = 48
  private static let iso = 100
  private static let shutterSpeedS = 0.01
  private static let uprightTiffCode = 1

  private var cacheDirectory: URL!

  override func setUpWithError() throws {
    cacheDirectory = FileManager.default.temporaryDirectory
      .appendingPathComponent("filmic_still_tests_\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: cacheDirectory, withIntermediateDirectories: true)
  }

  override func tearDownWithError() throws {
    if let directory = cacheDirectory, FileManager.default.fileExists(atPath: directory.path) {
      try FileManager.default.removeItem(at: directory)
    }
  }

  private func gradientFrame() throws -> CVPixelBuffer {
    let buffer = try XCTUnwrap(
      PixelTestSupport.makeBuffer(width: Self.frameWidth, height: Self.frameHeight))
    PixelTestSupport.fill(buffer) { x, y in
      (UInt8(x * 255 / Self.frameWidth), UInt8(y * 255 / Self.frameHeight), 128)
    }
    return buffer
  }

  private func request(mode: CaptureModeWire) throws -> StillRequest {
    try StillRequest(
      args: FilmicChannelArgs(
        [
          FilmicCameraArg.captureMode: mode.rawValue,
          FilmicCameraArg.iso: Self.iso,
          FilmicCameraArg.shutterSpeedS: Self.shutterSpeedS,
          FilmicCameraArg.tiffOrientation: Self.uprightTiffCode,
        ] as [String: Any],
        method: .captureStillPhoto))
  }

  // MARK: - Frame tap

  func testOfferWithoutWaitersIsANoOp() throws {
    let tap = FilmicVideoFrameTap()
    tap.offer(try gradientFrame())
    tap.offer(nil)
    XCTAssertEqual(tap.pendingCount, 0)
  }

  func testEveryWaiterGetsExactlyTheNextFrameOnce() throws {
    let tap = FilmicVideoFrameTap()
    let queue = DispatchQueue(label: "tap.test")
    let frame = try gradientFrame()
    let delivered = expectation(description: "delivered")
    delivered.expectedFulfillmentCount = 2
    delivered.assertForOverFulfill = true
    for _ in 0..<2 {
      tap.requestNextFrame(timeoutSeconds: Self.waitSeconds, timeoutQueue: queue) { buffer in
        XCTAssertTrue(buffer === frame)
        delivered.fulfill()
      }
    }
    XCTAssertEqual(tap.pendingCount, 2)
    tap.offer(nil)  // a sample without image data must not consume waiters
    XCTAssertEqual(tap.pendingCount, 2)
    tap.offer(frame)
    tap.offer(frame)  // later frames do not re-deliver
    wait(for: [delivered], timeout: Self.waitSeconds)
    XCTAssertEqual(tap.pendingCount, 0)
  }

  func testTimeoutDeliversNilOnceAndLaterFramesAreIgnored() throws {
    let tap = FilmicVideoFrameTap()
    let queue = DispatchQueue(label: "tap.timeout.test")
    let timedOut = expectation(description: "timed out")
    timedOut.assertForOverFulfill = true
    tap.requestNextFrame(timeoutSeconds: Self.shortTimeoutSeconds, timeoutQueue: queue) {
      buffer in
      XCTAssertNil(buffer)
      timedOut.fulfill()
    }
    wait(for: [timedOut], timeout: Self.waitSeconds)
    tap.offer(try gradientFrame())
    XCTAssertEqual(tap.pendingCount, 0)
  }

  // MARK: - JPEG encoding and payload

  func testJpegKeepsSensorNativeSizeWithoutOrientationTag() throws {
    let frame = try gradientFrame()
    let jpeg = try XCTUnwrap(
      FilmicRecordingStillCapture.jpegData(
        from: frame, context: PixelTestSupport.context,
        quality: FilmicRecordingStillCapture.jpegQuality))
    let source = try XCTUnwrap(CGImageSourceCreateWithData(jpeg as CFData, nil))
    let properties = try XCTUnwrap(
      CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any])
    XCTAssertEqual(properties[kCGImagePropertyPixelWidth] as? Int, Self.frameWidth)
    XCTAssertEqual(properties[kCGImagePropertyPixelHeight] as? Int, Self.frameHeight)
    let orientation = (properties[kCGImagePropertyOrientation] as? Int) ?? Self.uprightTiffCode
    XCTAssertEqual(orientation, Self.uprightTiffCode, "stored sensor-native, like the JPEG tier")
    let image = try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
    XCTAssertEqual(image.width, Self.frameWidth)
  }

  func testCaptureProducesHardwareJpegPayloadFromNextFrame() throws {
    let capture = FilmicRecordingStillCapture()
    let queue = DispatchQueue(label: "still.test")
    let cache = FilmicCaptureCache(directory: cacheDirectory)
    let done = expectation(description: "captured")
    var outcome: Result<CapturePayload, FilmicCameraError>?
    capture.capture(
      request: try request(mode: .singleRawDng), lensFacing: .front, deviceModel: "Test",
      cache: cache, queue: queue
    ) { result in
      outcome = result
      done.fulfill()
    }
    capture.tap.offer(try gradientFrame())
    wait(for: [done], timeout: Self.waitSeconds)

    let payload = try XCTUnwrap(outcome).get()
    XCTAssertEqual(payload.tier, .hardwareJpegFallback)
    XCTAssertEqual(payload.width, Self.frameWidth)
    XCTAssertEqual(payload.height, Self.frameHeight)
    XCTAssertEqual(payload.lensFacing, .front)
    XCTAssertEqual(payload.sensorOrientationDegrees, LensFacingWire.front.sensorOrientationDegrees)
    XCTAssertEqual(payload.fallbackReason, FilmicRecordingStillCapture.rawUnavailableReason)
    XCTAssertEqual(payload.negatives.count, 1)
    let negative = try XCTUnwrap(payload.negatives.first)
    XCTAssertEqual(negative.kind, .jpeg)
    XCTAssertTrue(FileManager.default.fileExists(atPath: negative.url.path))
    XCTAssertGreaterThan(try Data(contentsOf: negative.url).count, 0)

    let map = payload.channelMap
    XCTAssertEqual(map[FilmicCameraKey.tier] as? String, CaptureTier.hardwareJpegFallback.rawValue)
    XCTAssertEqual(map[FilmicCameraKey.lensFacing] as? String, LensFacingWire.front.rawValue)
    XCTAssertEqual((map[FilmicCameraKey.negatives] as? [[String: Any]])?.count, 1)
  }

  func testJpegModeCaptureHasNoFallbackReason() throws {
    let capture = FilmicRecordingStillCapture()
    let queue = DispatchQueue(label: "still.jpeg.test")
    let done = expectation(description: "captured")
    var outcome: Result<CapturePayload, FilmicCameraError>?
    capture.capture(
      request: try request(mode: .singleFilmJpeg), lensFacing: .back, deviceModel: "Test",
      cache: FilmicCaptureCache(directory: cacheDirectory), queue: queue
    ) { result in
      outcome = result
      done.fulfill()
    }
    capture.tap.offer(try gradientFrame())
    wait(for: [done], timeout: Self.waitSeconds)
    let payload = try XCTUnwrap(outcome).get()
    XCTAssertNil(payload.fallbackReason)
    XCTAssertEqual(payload.lensFacing, .back)
  }

  func testCancelPendingCompletesAllWaitersExactlyOnce() throws {
    let capture = FilmicRecordingStillCapture()
    let queue = DispatchQueue(label: "still.cancel.test")
    let cache = FilmicCaptureCache(directory: cacheDirectory)
    let cancelled = expectation(description: "cancelled")
    cancelled.expectedFulfillmentCount = 2
    cancelled.assertForOverFulfill = true
    for _ in 0..<2 {
      capture.capture(
        request: try request(mode: .singleFilmJpeg), lensFacing: .back, deviceModel: "Test",
        cache: cache, queue: queue
      ) { result in
        if case .failure = result {
          cancelled.fulfill()
        } else {
          XCTFail("Expected cancellation failure")
        }
      }
    }
    capture.cancelPending()
    capture.tap.offer(try gradientFrame())
    wait(for: [cancelled], timeout: Self.waitSeconds)
    XCTAssertEqual(capture.tap.pendingCount, 0)
  }

  func testPhotoContainerInspectorSniffsJxlCodestreamAndIsobmff() {
    XCTAssertEqual(
      FilmicPhotoContainerInspector.sniffKind(headerBytes: [0xFF, 0x0A, 0x00], pathExtension: "jpg"),
      .jxl
    )
    XCTAssertEqual(
      FilmicPhotoContainerInspector.sniffKind(
        headerBytes: [0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A],
        pathExtension: "bin"
      ),
      .jxl
    )
    XCTAssertEqual(
      FilmicPhotoContainerInspector.sniffKind(headerBytes: [0xFF, 0xD8, 0xFF], pathExtension: "jxl"),
      .jpeg
    )
    let (ext, _) = FilmicPhotoContainerInspector.extensionAndUti(for: .jxl)
    XCTAssertEqual(ext, FilmicPhotoContainerInspector.jxlExtension)
    XCTAssertEqual(FilmicPhotoContainerInspector.sanitizeStem("capture_001.jxl"), "capture_001")
  }
}
