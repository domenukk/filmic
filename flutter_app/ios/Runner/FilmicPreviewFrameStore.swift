import Accelerate
import CoreVideo

#if os(iOS)
  import Flutter
#elseif os(macOS)
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Latest preview frame, fitted into the requested size and converted
/// BGRA → RGB with vImage into buffers reused across frames.
final class PreviewFrameStore {
  private static let bgraChannels = 4
  private static let rgbChannels = 3

  private let lock = NSLock()
  private var maxWidth = 0
  private var maxHeight = 0
  private var scaled: [UInt8] = []
  private var scaleTemp: [UInt8] = []
  private var rgb: [UInt8] = []
  private var width = 0
  private var height = 0
  private var failure: String?

  func configure(maxWidth: Int, maxHeight: Int) throws {
    guard maxWidth > 0, maxHeight > 0 else {
      throw FilmicCameraError.invalidArgument(
        "Preview size must be positive, got \(maxWidth)x\(maxHeight)")
    }
    lock.lock()
    defer { lock.unlock() }
    self.maxWidth = maxWidth
    self.maxHeight = maxHeight
    width = 0
    height = 0
    failure = nil
  }

  func reset() {
    lock.lock()
    defer { lock.unlock() }
    width = 0
    height = 0
    failure = nil
  }

  /// `nil` until the first frame arrives; conversion failures surface here.
  func latestChannelMap() throws -> [String: Any]? {
    lock.lock()
    defer { lock.unlock() }
    if let failure = failure {
      throw FilmicCameraError.previewFailed(failure)
    }
    guard width > 0, height > 0 else {
      return nil
    }
    return [
      FilmicCameraKey.width: width,
      FilmicCameraKey.height: height,
      FilmicCameraKey.rgbBytes: FlutterStandardTypedData(
        bytes: Data(rgb[0..<(width * height * Self.rgbChannels)])),
    ]
  }

  func ingest(_ imageBuffer: CVImageBuffer?) {
    lock.lock()
    defer { lock.unlock() }
    guard let pixelBuffer = imageBuffer else {
      failure = "Preview sample buffer carries no image"
      return
    }
    CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(pixelBuffer) else {
      failure = "Preview pixel buffer has no base address"
      return
    }
    let sourceWidth = CVPixelBufferGetWidth(pixelBuffer)
    let sourceHeight = CVPixelBufferGetHeight(pixelBuffer)
    let fit = min(
      1.0, Double(maxWidth) / Double(sourceWidth), Double(maxHeight) / Double(sourceHeight))
    let outWidth = max(1, Int(Double(sourceWidth) * fit))
    let outHeight = max(1, Int(Double(sourceHeight) * fit))
    var source = vImage_Buffer(
      data: base, height: vImagePixelCount(sourceHeight), width: vImagePixelCount(sourceWidth),
      rowBytes: CVPixelBufferGetBytesPerRow(pixelBuffer))
    growIfNeeded(&scaled, to: outWidth * outHeight * Self.bgraChannels)
    growIfNeeded(&rgb, to: outWidth * outHeight * Self.rgbChannels)
    let status = scaled.withUnsafeMutableBytes { scaledBytes -> vImage_Error in
      var scaledBuffer = vImage_Buffer(
        data: scaledBytes.baseAddress, height: vImagePixelCount(outHeight),
        width: vImagePixelCount(outWidth), rowBytes: outWidth * Self.bgraChannels)
      let tempSize = vImageScale_ARGB8888(
        &source, &scaledBuffer, nil, vImage_Flags(kvImageGetTempBufferSize))
      guard tempSize >= 0 else {
        return tempSize
      }
      growIfNeeded(&scaleTemp, to: tempSize)
      let scaleStatus = scaleTemp.withUnsafeMutableBytes { temp in
        vImageScale_ARGB8888(&source, &scaledBuffer, temp.baseAddress, vImage_Flags(kvImageNoFlags))
      }
      guard scaleStatus == kvImageNoError else {
        return scaleStatus
      }
      return rgb.withUnsafeMutableBytes { rgbBytes in
        var rgbBuffer = vImage_Buffer(
          data: rgbBytes.baseAddress, height: vImagePixelCount(outHeight),
          width: vImagePixelCount(outWidth), rowBytes: outWidth * Self.rgbChannels)
        return vImageConvert_BGRA8888toRGB888(&scaledBuffer, &rgbBuffer, vImage_Flags(kvImageNoFlags))
      }
    }
    guard status == kvImageNoError else {
      failure = "vImage preview conversion failed with status \(status)"
      return
    }
    width = outWidth
    height = outHeight
    failure = nil
  }

  private func growIfNeeded(_ buffer: inout [UInt8], to count: Int) {
    if buffer.count < count {
      buffer = [UInt8](repeating: 0, count: count)
    }
  }
}
