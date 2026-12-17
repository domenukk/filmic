import CoreImage
import CoreVideo
import XCTest

@testable import Runner

/// Shared pixel helpers: tiny BGRA buffers whose pixels carry unique gray levels, rendered
/// through Core Image without color management so values survive exactly.
enum PixelTestSupport {
  /// Gray level step between neighbouring pixels of a test grid.
  static let levelStep = 20
  static let opaqueAlpha: UInt8 = 255
  static let bytesPerPixel = 4
  static let blueChannel = 0
  static let greenChannel = 1
  static let redChannel = 2
  static let alphaChannel = 3

  static let context = CIContext(options: [
    .workingColorSpace: NSNull(),
    .outputColorSpace: NSNull(),
    .cacheIntermediates: false,
  ])

  /// Grid of unique levels (`levelStep`, `2 * levelStep`, …), row-major, top row first.
  static func uniqueGrid(width: Int, height: Int) -> [[UInt8]] {
    (0..<height).map { y in
      (0..<width).map { x in UInt8((y * width + x + 1) * levelStep) }
    }
  }

  static func makeBuffer(width: Int, height: Int) -> CVPixelBuffer? {
    let attributes: [String: Any] = [
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    var buffer: CVPixelBuffer?
    let status = CVPixelBufferCreate(
      kCFAllocatorDefault, width, height, kCVPixelFormatType_32BGRA,
      attributes as CFDictionary, &buffer)
    return status == kCVReturnSuccess ? buffer : nil
  }

  static func makeBuffer(grid: [[UInt8]]) -> CVPixelBuffer? {
    guard let width = grid.first?.count, width > 0,
      let buffer = makeBuffer(width: width, height: grid.count)
    else { return nil }
    fill(buffer) { x, y in (grid[y][x], grid[y][x], grid[y][x]) }
    return buffer
  }

  /// Writes `(r, g, b)` from `pixel(x, y)` into every pixel of `buffer`.
  static func fill(_ buffer: CVPixelBuffer, pixel: (Int, Int) -> (UInt8, UInt8, UInt8)) {
    CVPixelBufferLockBaseAddress(buffer, [])
    defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
    guard let base = CVPixelBufferGetBaseAddress(buffer)?.assumingMemoryBound(to: UInt8.self)
    else { return }
    let stride = CVPixelBufferGetBytesPerRow(buffer)
    for y in 0..<CVPixelBufferGetHeight(buffer) {
      for x in 0..<CVPixelBufferGetWidth(buffer) {
        let (r, g, b) = pixel(x, y)
        let offset = y * stride + x * bytesPerPixel
        base[offset + blueChannel] = b
        base[offset + greenChannel] = g
        base[offset + redChannel] = r
        base[offset + alphaChannel] = opaqueAlpha
      }
    }
  }

  /// `(r, g, b)` of every pixel, row-major.
  static func read(_ buffer: CVPixelBuffer) -> [[(r: UInt8, g: UInt8, b: UInt8)]] {
    CVPixelBufferLockBaseAddress(buffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(buffer)?.assumingMemoryBound(to: UInt8.self)
    else { return [] }
    let stride = CVPixelBufferGetBytesPerRow(buffer)
    return (0..<CVPixelBufferGetHeight(buffer)).map { y in
      (0..<CVPixelBufferGetWidth(buffer)).map { x in
        let offset = y * stride + x * bytesPerPixel
        return (base[offset + redChannel], base[offset + greenChannel], base[offset + blueChannel])
      }
    }
  }

  static func readGray(_ buffer: CVPixelBuffer) -> [[UInt8]] {
    read(buffer).map { row in row.map { $0.g } }
  }

  /// Renders `image` (any extent origin) into a fresh buffer of its size.
  static func render(_ image: CIImage) -> CVPixelBuffer? {
    let extent = image.extent
    guard let buffer = makeBuffer(width: Int(extent.width), height: Int(extent.height)) else {
      return nil
    }
    let moved = image.transformed(
      by: CGAffineTransform(translationX: -extent.origin.x, y: -extent.origin.y))
    context.render(
      moved, to: buffer, bounds: CGRect(origin: .zero, size: extent.size), colorSpace: nil)
    return buffer
  }

  // Independent reference transforms on grids (top-left origin).

  static func rotateClockwise(_ grid: [[UInt8]]) -> [[UInt8]] {
    let height = grid.count
    let width = grid.first?.count ?? 0
    return (0..<width).map { newY in
      (0..<height).map { newX in grid[height - 1 - newX][newY] }
    }
  }

  static func rotateClockwise(_ grid: [[UInt8]], turns: Int) -> [[UInt8]] {
    let normalized = ((turns % FilmicQuarterTurn.turnsPerRevolution)
      + FilmicQuarterTurn.turnsPerRevolution) % FilmicQuarterTurn.turnsPerRevolution
    var result = grid
    for _ in 0..<normalized {
      result = rotateClockwise(result)
    }
    return result
  }

  static func mirrorHorizontally(_ grid: [[UInt8]]) -> [[UInt8]] {
    grid.map { Array($0.reversed()) }
  }
}

final class FilmicVideoGeometryTests: XCTestCase {
  private static let allCgOrientations: [CGImagePropertyOrientation] = [
    .up, .upMirrored, .down, .downMirrored, .left, .leftMirrored, .right, .rightMirrored,
  ]
  private static let allElements: [FilmicImageOrientation] = allCgOrientations.map {
    FilmicImageOrientation($0)
  }
  private static let gridWidth = 3
  private static let gridHeight = 2
  private static let deviceRotations = [0, 90, 180, 270]
  private static let accuracy = 1e-9

  // MARK: - Quarter turns

  func testQuarterTurnNormalizesAnyMultipleOf90() {
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 0), .deg0)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 90), .deg90)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 180), .deg180)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 270), .deg270)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 360), .deg0)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 450), .deg90)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: -90), .deg270)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: -180), .deg180)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 89), .deg90)
    XCTAssertEqual(FilmicQuarterTurn(normalizingDegrees: 44), .deg0)
  }

  // MARK: - D4 algebra

  func testCgOrientationRoundTripsForAllEight() {
    for orientation in Self.allCgOrientations {
      XCTAssertEqual(FilmicImageOrientation(orientation).cgOrientation, orientation)
    }
    XCTAssertEqual(Set(Self.allElements.map { $0.description }).count, Self.allCgOrientations.count)
  }

  func testCompositionMatchesSequentialPixelMapping() {
    let w = Self.gridWidth
    let h = Self.gridHeight
    for first in Self.allElements {
      for second in Self.allElements {
        let composed = first.then(second)
        let (midW, midH) = first.outputSize(width: w, height: h)
        for y in 0..<h {
          for x in 0..<w {
            let mid = first.map(x: x, y: y, width: w, height: h)
            let sequential = second.map(x: mid.x, y: mid.y, width: midW, height: midH)
            let direct = composed.map(x: x, y: y, width: w, height: h)
            XCTAssertTrue(
              sequential == direct, "\(first) then \(second) = \(composed) at (\(x), \(y))")
          }
        }
      }
    }
  }

  func testInverseUndoesEveryElement() {
    for element in Self.allElements {
      XCTAssertEqual(element.then(element.inverse), .identity, "\(element)")
      XCTAssertEqual(element.inverse.then(element), .identity, "\(element)")
    }
  }

  /// Ground truth: the D4 table must agree pixel-for-pixel with `CIImage.oriented(_:)`, which
  /// is what the recorder actually executes.
  func testMappingMatchesCoreImageOrientedPixelForPixel() throws {
    let grid = PixelTestSupport.uniqueGrid(width: Self.gridWidth, height: Self.gridHeight)
    let source = try XCTUnwrap(PixelTestSupport.makeBuffer(grid: grid))
    for element in Self.allElements {
      let rendered = try XCTUnwrap(
        PixelTestSupport.render(CIImage(cvPixelBuffer: source).oriented(element.cgOrientation)))
      let (outW, outH) = element.outputSize(width: Self.gridWidth, height: Self.gridHeight)
      XCTAssertEqual(CVPixelBufferGetWidth(rendered), outW, "\(element)")
      XCTAssertEqual(CVPixelBufferGetHeight(rendered), outH, "\(element)")
      var expected = [[UInt8]](
        repeating: [UInt8](repeating: 0, count: outW), count: outH)
      for y in 0..<Self.gridHeight {
        for x in 0..<Self.gridWidth {
          let target = element.map(x: x, y: y, width: Self.gridWidth, height: Self.gridHeight)
          expected[target.y][target.x] = grid[y][x]
        }
      }
      XCTAssertEqual(PixelTestSupport.readGray(rendered), expected, "\(element)")
    }
  }

  // MARK: - Recording orientation × facing

  func testSensorOrientationConstantsMatchLandscapeRightBuffers() {
    XCTAssertEqual(LensFacingWire.back.sensorOrientationDegrees, 90)
    XCTAssertEqual(LensFacingWire.front.sensorOrientationDegrees, 90)
    XCTAssertEqual(LensFacingWire.external.sensorOrientationDegrees, 90)
  }

  /// Physical model, independent of the implementation (it reproduces Apple's "Tracking the
  /// User's Face in Real Time" sample: front portrait = `.leftMirrored`, home-left landscape =
  /// `.upMirrored`, home-right = `.downMirrored`, upside down = `.rightMirrored`).
  ///
  /// With mirroring disabled the back camera's buffer shows the scene upright when the device
  /// is at 270° (home button right, `AVCaptureVideoOrientation.landscapeRight`); the front
  /// camera's (unmirrored) buffer is upright at 90°. Turning the device clockwise by Δ turns the
  /// back camera's picture counter-clockwise by Δ and the front camera's clockwise by Δ (it
  /// looks the other way).
  private func capturedContentTurns(front: Bool, deviceDegrees: Int) -> Int {
    let back = (270 - deviceDegrees) / FilmicQuarterTurn.degreesPerTurn
    let selfie = (deviceDegrees - 90) / FilmicQuarterTurn.degreesPerTurn
    return front ? selfie : back
  }

  func testEveryRotationAndFacingProducesUprightFrame() throws {
    // Asymmetric 3 × 2 scene: any wrong rotation or mirror changes the pixel layout.
    let scene = PixelTestSupport.uniqueGrid(width: Self.gridWidth, height: Self.gridHeight)
    for front in [false, true] {
      for degrees in Self.deviceRotations {
        let captured = PixelTestSupport.rotateClockwise(
          scene, turns: capturedContentTurns(front: front, deviceDegrees: degrees))
        let buffer = try XCTUnwrap(PixelTestSupport.makeBuffer(grid: captured))
        let orientation = FilmicRecordingGeometry.recordingOrientation(
          sensorOrientationDegrees: front
            ? FilmicIosCaptureConstants.frontSensorOrientationDegrees
            : FilmicIosCaptureConstants.backSensorOrientationDegrees,
          mirrorHorizontally: front,
          deviceRotationDegrees: degrees)
        let rendered = try XCTUnwrap(
          PixelTestSupport.render(CIImage(cvPixelBuffer: buffer).oriented(orientation.cgOrientation)))
        // Selfies are stored mirrored so the clip matches the live viewfinder.
        let expected = front ? PixelTestSupport.mirrorHorizontally(scene) : scene
        XCTAssertEqual(
          PixelTestSupport.readGray(rendered), expected,
          "front=\(front) device=\(degrees)° orientation=\(orientation)")
      }
    }
  }

  func testRecordingOrientationTableMatchesAppleConventions() {
    func orientation(front: Bool, _ degrees: Int) -> CGImagePropertyOrientation {
      FilmicRecordingGeometry.recordingOrientation(
        sensorOrientationDegrees: FilmicQuarterTurn.degreesPerTurn,
        mirrorHorizontally: front,
        deviceRotationDegrees: degrees
      ).cgOrientation
    }
    XCTAssertEqual(orientation(front: false, 0), .right)
    XCTAssertEqual(orientation(front: false, 90), .down)
    XCTAssertEqual(orientation(front: false, 180), .left)
    XCTAssertEqual(orientation(front: false, 270), .up)
    XCTAssertEqual(orientation(front: true, 0), .leftMirrored)
    XCTAssertEqual(orientation(front: true, 90), .upMirrored)
    XCTAssertEqual(orientation(front: true, 180), .rightMirrored)
    XCTAssertEqual(orientation(front: true, 270), .downMirrored)
  }

  func testUprightDimensionsArePortraitOrLandscapePerRotation() {
    let sensorWidth = 1920
    let sensorHeight = 1080
    for front in [false, true] {
      for degrees in Self.deviceRotations {
        let orientation = FilmicRecordingGeometry.recordingOrientation(
          sensorOrientationDegrees: FilmicQuarterTurn.degreesPerTurn,
          mirrorHorizontally: front,
          deviceRotationDegrees: degrees)
        let size = orientation.outputSize(width: sensorWidth, height: sensorHeight)
        let portrait = degrees == 0 || degrees == 180
        XCTAssertEqual(size.width < size.height, portrait, "front=\(front) \(degrees)°")
        let writer = FilmicRecordingGeometry.writerDimensions(
          requestedWidth: sensorWidth, requestedHeight: sensorHeight,
          deviceRotationDegrees: degrees)
        XCTAssertEqual(writer.width < writer.height, portrait, "writer \(degrees)°")
      }
    }
  }

  // MARK: - Writer dimensions and resize math

  func testWriterDimensionsIgnoreArgumentOrder() {
    for (w, h) in [(1920, 1080), (1080, 1920)] {
      XCTAssertTrue(
        FilmicRecordingGeometry.writerDimensions(
          requestedWidth: w, requestedHeight: h, deviceRotationDegrees: 0) == (1080, 1920))
      XCTAssertTrue(
        FilmicRecordingGeometry.writerDimensions(
          requestedWidth: w, requestedHeight: h, deviceRotationDegrees: 180) == (1080, 1920))
      XCTAssertTrue(
        FilmicRecordingGeometry.writerDimensions(
          requestedWidth: w, requestedHeight: h, deviceRotationDegrees: 90) == (1920, 1080))
      XCTAssertTrue(
        FilmicRecordingGeometry.writerDimensions(
          requestedWidth: w, requestedHeight: h, deviceRotationDegrees: -90) == (1920, 1080))
    }
    XCTAssertTrue(
      FilmicRecordingGeometry.writerDimensions(
        requestedWidth: 0, requestedHeight: -5, deviceRotationDegrees: 0) == (1, 1))
  }

  func testAspectFillCropOfLandscapeSourceIntoPortraitWriter() {
    let rect = FilmicRecordingGeometry.aspectFillCropRect(
      sourceExtent: CGRect(x: 0, y: 0, width: 1920, height: 1080),
      targetWidth: 1080, targetHeight: 1920, cropFactor: 1.0)
    XCTAssertEqual(rect.height, 1080, accuracy: Self.accuracy)
    XCTAssertEqual(rect.width, 1080.0 * 1080.0 / 1920.0, accuracy: Self.accuracy)
    XCTAssertEqual(rect.midX, 960, accuracy: Self.accuracy)
    XCTAssertEqual(rect.midY, 540, accuracy: Self.accuracy)
  }

  func testAspectFillOfFlippedCameraBufferFillsSameWriter() {
    // Back camera 1920 × 1440 (4:3) upright → 1440 × 1920; front camera 1280 × 720 upright →
    // 720 × 1280. Both must fill a 1080 × 1920 writer exactly with the writer's aspect.
    let target = (width: 1080, height: 1920)
    let targetAspect = Double(target.width) / Double(target.height)
    for upright in [CGSize(width: 1440, height: 1920), CGSize(width: 720, height: 1280)] {
      let rect = FilmicRecordingGeometry.aspectFillCropRect(
        sourceExtent: CGRect(origin: .zero, size: upright),
        targetWidth: target.width, targetHeight: target.height, cropFactor: 1.0)
      XCTAssertEqual(Double(rect.width / rect.height), targetAspect, accuracy: 1e-6, "\(upright)")
      XCTAssertLessThanOrEqual(rect.width, upright.width)
      XCTAssertLessThanOrEqual(rect.height, upright.height)
      XCTAssertTrue(
        rect.width == upright.width || rect.height == upright.height,
        "aspect fill must touch two edges: \(rect) in \(upright)")
      let transform = FilmicRecordingGeometry.cropToTargetTransform(
        cropRect: rect, targetWidth: target.width, targetHeight: target.height)
      let mapped = rect.applying(transform)
      XCTAssertEqual(mapped.minX, 0, accuracy: 1e-6)
      XCTAssertEqual(mapped.minY, 0, accuracy: 1e-6)
      XCTAssertEqual(mapped.width, CGFloat(target.width), accuracy: 1e-6)
      XCTAssertEqual(mapped.height, CGFloat(target.height), accuracy: 1e-6)
    }
  }

  func testAspectFillHonoursCropFactorAndExtentOrigin() {
    let extent = CGRect(x: -100, y: 50, width: 1000, height: 1000)
    let rect = FilmicRecordingGeometry.aspectFillCropRect(
      sourceExtent: extent, targetWidth: 500, targetHeight: 500, cropFactor: 2.0)
    XCTAssertEqual(rect, CGRect(x: 150, y: 300, width: 500, height: 500))
  }

  func testAspectFillTreatsInvalidCropFactorAsNeutral() {
    let extent = CGRect(x: 0, y: 0, width: 800, height: 600)
    for crop in [Double.nan, .infinity, 0.0, 0.5, -3.0] {
      let rect = FilmicRecordingGeometry.aspectFillCropRect(
        sourceExtent: extent, targetWidth: 800, targetHeight: 600, cropFactor: crop)
      XCTAssertEqual(rect, extent, "crop \(crop)")
    }
  }

  // MARK: - Developer geometry (double rotation prevention)

  func testDisplaySizeAppliesTrackTransformOnce() {
    let natural = CGSize(width: 1920, height: 1080)
    let rotated = FilmicRecordingGeometry.displaySize(
      naturalSize: natural, preferredTransform: CGAffineTransform(rotationAngle: .pi / 2))
    XCTAssertEqual(rotated.width, 1080, accuracy: 1e-6)
    XCTAssertEqual(rotated.height, 1920, accuracy: 1e-6)
    let upright = FilmicRecordingGeometry.displaySize(
      naturalSize: natural, preferredTransform: .identity)
    XCTAssertEqual(upright, natural)
  }

  func testRecordedDurationCoversLastFramePeriod() {
    let fps = 30
    let first = 1_000.0
    let last = first + 29.0 / Double(fps)
    let duration = FilmicRecordingGeometry.recordedDurationSeconds(
      firstPts: first, lastPts: last, fps: fps)
    XCTAssertEqual(try XCTUnwrap(duration), 1.0, accuracy: 1e-9)
    XCTAssertNil(
      FilmicRecordingGeometry.recordedDurationSeconds(firstPts: 2, lastPts: 1, fps: fps))
    XCTAssertNil(
      FilmicRecordingGeometry.recordedDurationSeconds(firstPts: .nan, lastPts: 1, fps: fps))
  }

  // MARK: - Recorder frame rendering (rotation + mirror + resize in one CI pass)

  func testRecorderRendersSensorBufferUprightIntoWriterSize() throws {
    // Landscape "sensor" buffer: left half red, right half blue. Back camera, portrait device:
    // rotating 90° CW puts the sensor's left half at the top of the upright frame.
    let sensorW = 64
    let sensorH = 48
    let source = try XCTUnwrap(PixelTestSupport.makeBuffer(width: sensorW, height: sensorH))
    PixelTestSupport.fill(source) { x, _ in x < sensorW / 2 ? (255, 0, 0) : (0, 0, 255) }
    let writerW = 36
    let writerH = 64
    let dest = try XCTUnwrap(PixelTestSupport.makeBuffer(width: writerW, height: writerH))
    let orientation = FilmicRecordingGeometry.recordingOrientation(
      sensorOrientationDegrees: FilmicIosCaptureConstants.backSensorOrientationDegrees,
      mirrorHorizontally: false, deviceRotationDegrees: 0)
    FilmicVideoRecorder.renderUprightFrame(
      source: source, into: dest, orientation: orientation, cropFactor: 1.0,
      context: PixelTestSupport.context)
    let pixels = PixelTestSupport.read(dest)
    let top = pixels[writerH / 8][writerW / 2]
    let bottom = pixels[writerH * 7 / 8][writerW / 2]
    XCTAssertGreaterThan(top.r, 200)
    XCTAssertLessThan(top.b, 50)
    XCTAssertGreaterThan(bottom.b, 200)
    XCTAssertLessThan(bottom.r, 50)
  }

  func testRecorderMirrorsFrontCameraAndResizesDifferentBufferSize() throws {
    // Front "sensor" buffer with a different size than the writer expects (camera flipped
    // mid-recording): top half red, bottom half green. Rotating 90° CW maps the sensor's top
    // rows to the right column; the selfie mirror moves them to the left.
    let sensorW = 40
    let sensorH = 30
    let source = try XCTUnwrap(PixelTestSupport.makeBuffer(width: sensorW, height: sensorH))
    PixelTestSupport.fill(source) { _, y in y < sensorH / 2 ? (255, 0, 0) : (0, 255, 0) }
    let writerW = 36
    let writerH = 64
    let dest = try XCTUnwrap(PixelTestSupport.makeBuffer(width: writerW, height: writerH))
    let orientation = FilmicRecordingGeometry.recordingOrientation(
      sensorOrientationDegrees: FilmicIosCaptureConstants.frontSensorOrientationDegrees,
      mirrorHorizontally: true, deviceRotationDegrees: 0)
    FilmicVideoRecorder.renderUprightFrame(
      source: source, into: dest, orientation: orientation, cropFactor: 1.0,
      context: PixelTestSupport.context)
    XCTAssertEqual(CVPixelBufferGetWidth(dest), writerW)
    XCTAssertEqual(CVPixelBufferGetHeight(dest), writerH)
    let pixels = PixelTestSupport.read(dest)
    let left = pixels[writerH / 2][writerW / 8]
    let right = pixels[writerH / 2][writerW * 7 / 8]
    XCTAssertGreaterThan(left.r, 200, "sensor top rows must land on the left after mirroring")
    XCTAssertLessThan(left.g, 50)
    XCTAssertGreaterThan(right.g, 200)
    XCTAssertLessThan(right.r, 50)
    // Aspect fill leaves no unrendered (black) border.
    for corner in [pixels[0][0], pixels[0][writerW - 1], pixels[writerH - 1][0],
      pixels[writerH - 1][writerW - 1]]
    {
      XCTAssertGreaterThan(Int(corner.r) + Int(corner.g) + Int(corner.b), 200)
    }
  }
}
