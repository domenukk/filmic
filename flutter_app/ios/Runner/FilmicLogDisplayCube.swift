import CoreImage
import CoreVideo
import Foundation

// Shared by the iOS and macOS Runner targets.

/// Log → display `CIColorCube` for camera frames captured in a Log color space.
///
/// The lattice comes from Rust (`filmic_build_log_display_cube`): it maps Log-encoded `R'G'B'`
/// to the display-referred sRGB negative that `FilmicVideoDeveloper` grades, so live previews,
/// posters and stills of Log frames look like the developed clip's starting point instead of
/// flat Log. Apply it in unmanaged contexts (`NSNull` color spaces) so Core Image hands the
/// cube the raw Log values.
enum FilmicLogDisplayCube {
  /// Lattice edge: 33³ entries, the usual precision for 10-bit Log → 8-bit display cubes.
  static let edge = 33
  static let channels = 4
  private static let cubeDimensionKey = "inputCubeDimension"
  private static let cubeDataKey = "inputCubeData"

  /// Built on first use; `nil` (frames stay Log) when the engine lacks the entry point.
  static let appleLog: Data? = build(transfer: .appleLog)

  /// Raw values in, raw values out: for rendering Log frames through the cube.
  static let unmanagedContext = CIContext(options: [
    .workingColorSpace: NSNull(),
    .outputColorSpace: NSNull(),
    .cacheIntermediates: false,
    .name: "FilmicLogDisplayCube",
  ])

  /// The cube for `buffer`'s Log curve, or `nil` for SDR frames.
  static func cube(for buffer: CVPixelBuffer) -> Data? {
    isAppleLog(buffer) ? appleLog : nil
  }

  /// `true` when the camera tagged `buffer` as Apple Log.
  static func isAppleLog(_ buffer: CVPixelBuffer) -> Bool {
    guard #available(iOS 17.2, macOS 14.2, *),
      let value = CVBufferCopyAttachment(buffer, kCVImageBufferLogTransferFunctionKey, nil)
    else {
      return false
    }
    return (value as? String) == (kCVImageBufferLogTransferFunction_AppleLog as String)
  }

  /// `image` (raw Log `R'G'B'`) mapped to the display-referred negative.
  static func apply(_ cube: Data, to image: CIImage) -> CIImage {
    image.applyingFilter(
      "CIColorCube", parameters: [cubeDimensionKey: edge, cubeDataKey: cube])
  }

  private static func build(transfer: FilmicVideoDeveloper.Transfer) -> Data? {
    var floats = [Float](repeating: 0, count: edge * edge * edge * channels)
    guard FilmicRustBridge.buildLogDisplayCube(
      transfer: transfer.rawValue, edge: edge, into: &floats)
    else {
      NSLog("FilmicLogDisplayCube: the engine could not build the Log display cube")
      return nil
    }
    return floats.withUnsafeBufferPointer { Data(buffer: $0) }
  }
}
