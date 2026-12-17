import CoreImage
import CoreVideo
import XCTest

@testable import Runner

/// The Core Image preview resampler orients, mirrors, and crops exactly like the Rust
/// nearest-neighbour preview mapping it replaces, and low-passes detail instead of aliasing.
final class FilmicPreviewResamplerTests: XCTestCase {
  private typealias Rgb = (r: UInt8, g: UInt8, b: UInt8)

  private static let rgbChannels = 3
  private static let redOffset = 0
  private static let greenOffset = 1
  private static let blueOffset = 2
  /// Landscape "sensor" buffer made of `blocksAcross`×`blocksDown` flat color blocks.
  private static let blocksAcross = 4
  private static let blocksDown = 4
  private static let blockWidth = 32
  private static let blockHeight = 24
  private static let sourceWidth = blocksAcross * blockWidth
  private static let sourceHeight = blocksDown * blockHeight
  /// Output is the source size divided by this (a real downscale through the filter).
  private static let downscaleDivisor = 2
  private static let noCrop = 1.0
  /// Center crop that exactly cancels `downscaleDivisor`: the output is an unscaled cut-out.
  private static let unscaledCrop = 2.0
  /// Lanczos-3 support in output pixels: pixels farther than this from any block edge are
  /// untouched by filtering, so both paths must agree there.
  private static let filterRadius = 3
  private static let flatTolerance = 2
  private static let unscaledTolerance = 1
  /// Each flat region of the test chart yields many comparable pixels; fewer means the
  /// comparison silently skipped the chart.
  private static let minComparedPixels = 64
  private static let levelBase = 40
  private static let levelStep = 39
  private static let blueStep = 13
  /// One-pixel checkerboard reduced by `checkerDivisor` must come out as flat mid-gray.
  private static let checkerDivisor = 4
  private static let checkerDark: UInt8 = 0
  private static let checkerLight: UInt8 = 255
  private static let checkerMid = 127.5
  private static let checkerTolerance = 16.0
  /// A 9:16 camera frame previewed at 3:4.
  private static let portraitExtent = CGRect(x: 0, y: 0, width: 1080, height: 1920)
  private static let previewWidth = 720
  private static let previewHeight = 960
  /// Aspect fill keeps the full width and a centered band of the height.
  private static let expectedFullCrop = CGRect(x: 0, y: 240, width: 1080, height: 1440)
  private static let expectedZoomedCrop = CGRect(x: 270, y: 600, width: 540, height: 720)

  private struct Mapping {
    let sensorOrientationDegrees: Int32
    let mirror: Bool
    /// Source block shown in the output's top-left corner (independent expectation).
    let topLeftBlock: (x: Int, y: Int)
  }

  private static let mappings: [Mapping] = [
    // iOS back camera: landscape-right buffer turned clockwise.
    Mapping(
      sensorOrientationDegrees: FilmicPreviewResampler.rotatedSensorOrientationDegrees,
      mirror: false, topLeftBlock: (0, blocksDown - 1)),
    // iOS front camera: turned and mirrored, i.e. transposed.
    Mapping(
      sensorOrientationDegrees: FilmicPreviewResampler.rotatedSensorOrientationDegrees,
      mirror: true, topLeftBlock: (0, 0)),
    // macOS: upright buffers.
    Mapping(
      sensorOrientationDegrees: FilmicPreviewResampler.uprightSensorOrientationDegrees,
      mirror: false, topLeftBlock: (0, 0)),
    Mapping(
      sensorOrientationDegrees: FilmicPreviewResampler.uprightSensorOrientationDegrees,
      mirror: true, topLeftBlock: (blocksAcross - 1, 0)),
  ]

  private static func blockColor(_ bx: Int, _ by: Int) -> Rgb {
    (
      UInt8(levelBase + bx * levelStep), UInt8(levelBase + by * levelStep),
      UInt8(levelBase + (bx + by) * blueStep)
    )
  }

  private func chart() throws -> CVPixelBuffer {
    let buffer = try XCTUnwrap(
      PixelTestSupport.makeBuffer(width: Self.sourceWidth, height: Self.sourceHeight))
    PixelTestSupport.fill(buffer) { x, y in
      Self.blockColor(x / Self.blockWidth, y / Self.blockHeight)
    }
    return buffer
  }

  private func outputSize(for mapping: Mapping, divisor: Int) -> (width: Int, height: Int) {
    let rotated =
      mapping.sensorOrientationDegrees == FilmicPreviewResampler.rotatedSensorOrientationDegrees
    let width = (rotated ? Self.sourceHeight : Self.sourceWidth) / divisor
    let height = (rotated ? Self.sourceWidth : Self.sourceHeight) / divisor
    return (width, height)
  }

  private func resampled(
    _ source: CVPixelBuffer, mapping: Mapping, size: (width: Int, height: Int), crop: Double
  ) throws -> [[Rgb]] {
    let output = try XCTUnwrap(
      FilmicPreviewResampler().render(
        source, width: size.width, height: size.height,
        sensorOrientationDegrees: mapping.sensorOrientationDegrees,
        mirrorHorizontal: mapping.mirror, cropFactor: crop))
    XCTAssertEqual(CVPixelBufferGetWidth(output), size.width)
    XCTAssertEqual(CVPixelBufferGetHeight(output), size.height)
    return PixelTestSupport.read(output)
  }

  /// The Rust nearest-neighbour mapping of `source`, as rows of pixels.
  private func rustMapped(
    _ source: CVPixelBuffer, mapping: Mapping, size: (width: Int, height: Int), crop: Double
  ) throws -> [[Rgb]] {
    var rgb = [UInt8](repeating: 0, count: size.width * size.height * Self.rgbChannels)
    CVPixelBufferLockBaseAddress(source, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(source, .readOnly) }
    let base = try XCTUnwrap(CVPixelBufferGetBaseAddress(source))
    let stride = CVPixelBufferGetBytesPerRow(source)
    XCTAssertTrue(
      FilmicRustBridge.bgraToRgbAndPublish(
        srcBase: base.assumingMemoryBound(to: UInt8.self),
        srcByteCount: stride * CVPixelBufferGetHeight(source),
        srcWidth: CVPixelBufferGetWidth(source), srcHeight: CVPixelBufferGetHeight(source),
        srcRowStride: stride, dstRgb: &rgb, targetWidth: size.width, targetHeight: size.height,
        sensorOrientationDegrees: mapping.sensorOrientationDegrees,
        mirrorHorizontal: mapping.mirror, cropFactor: crop))
    return (0..<size.height).map { y in
      (0..<size.width).map { x in
        let offset = (y * size.width + x) * Self.rgbChannels
        return (
          rgb[offset + Self.redOffset], rgb[offset + Self.greenOffset],
          rgb[offset + Self.blueOffset]
        )
      }
    }
  }

  private static func distance(_ a: Rgb, _ b: Rgb) -> Int {
    max(abs(Int(a.r) - Int(b.r)), abs(Int(a.g) - Int(b.g)), abs(Int(a.b) - Int(b.b)))
  }

  /// True when every pixel within `radius` of (x, y) equals the center pixel.
  private static func isFlat(_ image: [[Rgb]], x: Int, y: Int, radius: Int) -> Bool {
    guard y >= radius, y + radius < image.count, x >= radius, x + radius < image[y].count
    else {
      return false
    }
    let center = image[y][x]
    for ny in (y - radius)...(y + radius) {
      for nx in (x - radius)...(x + radius) where distance(image[ny][nx], center) != 0 {
        return false
      }
    }
    return true
  }

  func testOrientationMirrorAndCropMatchTheRustMappingInFlatRegions() throws {
    let source = try chart()
    for mapping in Self.mappings {
      let size = outputSize(for: mapping, divisor: Self.downscaleDivisor)
      let expected = try rustMapped(source, mapping: mapping, size: size, crop: Self.noCrop)
      let actual = try resampled(source, mapping: mapping, size: size, crop: Self.noCrop)
      var compared = 0
      for y in 0..<size.height {
        for x in 0..<size.width
        where Self.isFlat(expected, x: x, y: y, radius: Self.filterRadius) {
          compared += 1
          XCTAssertLessThanOrEqual(
            Self.distance(actual[y][x], expected[y][x]), Self.flatTolerance,
            "\(mapping) differs at (\(x), \(y))")
        }
      }
      XCTAssertGreaterThanOrEqual(compared, Self.minComparedPixels, "\(mapping)")
      let corner = Self.blockColor(mapping.topLeftBlock.x, mapping.topLeftBlock.y)
      XCTAssertLessThanOrEqual(
        Self.distance(actual[0][0], corner), Self.flatTolerance, "\(mapping) top-left block")
    }
  }

  func testUnscaledCenterCropMatchesTheRustMappingPixelForPixel() throws {
    let source = try chart()
    for mapping in Self.mappings {
      let size = outputSize(for: mapping, divisor: Self.downscaleDivisor)
      let expected = try rustMapped(source, mapping: mapping, size: size, crop: Self.unscaledCrop)
      let actual = try resampled(source, mapping: mapping, size: size, crop: Self.unscaledCrop)
      for y in 0..<size.height {
        for x in 0..<size.width {
          XCTAssertLessThanOrEqual(
            Self.distance(actual[y][x], expected[y][x]), Self.unscaledTolerance,
            "\(mapping) crop differs at (\(x), \(y))")
        }
      }
    }
  }

  func testFineDetailIsLowPassedInsteadOfAliased() throws {
    let source = try XCTUnwrap(
      PixelTestSupport.makeBuffer(width: Self.sourceWidth, height: Self.sourceHeight))
    PixelTestSupport.fill(source) { x, y in
      let level = (x + y).isMultiple(of: 2) ? Self.checkerDark : Self.checkerLight
      return (level, level, level)
    }
    let mapping = Self.mappings[0]
    let size = outputSize(for: mapping, divisor: Self.checkerDivisor)
    let actual = try resampled(source, mapping: mapping, size: size, crop: Self.noCrop)
    for row in actual {
      for pixel in row {
        XCTAssertEqual(Double(pixel.g), Self.checkerMid, accuracy: Self.checkerTolerance)
      }
    }
  }

  func testCropRectIsCenteredAspectFillNarrowedByTheCropFactor() {
    func crop(_ factor: Double) -> CGRect {
      FilmicPreviewResampler.cropRect(
        extent: Self.portraitExtent, width: Self.previewWidth, height: Self.previewHeight,
        cropFactor: factor)
    }
    XCTAssertEqual(crop(Self.noCrop), Self.expectedFullCrop)
    XCTAssertEqual(crop(Self.unscaledCrop), Self.expectedZoomedCrop)
    XCTAssertEqual(crop(.nan), Self.expectedFullCrop, "a non-finite crop falls back to no crop")
  }
}
