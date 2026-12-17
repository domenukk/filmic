import AVFoundation
import CoreImage
import VideoToolbox

/// Apple Log clips (`S7b`): the camera's 10-bit Apple Log frames go to the hardware HEVC
/// encoder untouched — no per-frame rendering, the fastest path and the full Log latitude kept
/// for grading in post. Orientation is stored as the track transform instead of being baked
/// into the pixels, and digital zoom happens in the camera (`FilmicAppleLogMode`).
enum FilmicLogRecording {
  /// QuickTime keeps the Log color tags of the camera's sample buffers.
  static let fileType = AVFileType.mov
  static let fileExtension = "mov"
  static let fileSuffix = "applelog"
  /// Longest edge of the ungraded poster rendered from the first frame.
  static let posterMaxEdge = 640.0

  /// Writer and video input for a Log clip of `width`×`height` sensor-native frames shown
  /// through `transform`.
  static func makeWriter(
    videoUrl: URL,
    width: Int,
    height: Int,
    fps: Int,
    transform: CGAffineTransform
  ) throws -> (AVAssetWriter, AVAssetWriterInput) {
    let writer = try AVAssetWriter(outputURL: videoUrl, fileType: fileType)
    writer.movieFragmentInterval = FilmicVideoBitrate.movieFragmentInterval
    let targetBitRate = FilmicVideoBitrate.targetBitsPerSecond(
      width: width,
      height: height,
      fps: fps,
      is10BitLog: true,
      codec: .hevc
    )
    let compression: [String: Any] = [
      AVVideoAverageBitRateKey: targetBitRate,
      AVVideoExpectedSourceFrameRateKey: fps,
      AVVideoProfileLevelKey: kVTProfileLevel_HEVC_Main10_AutoLevel,
    ]
    // No color properties: the encoder carries over the camera buffers' BT.2020 / Apple Log
    // attachments.
    let settings: [String: Any] = [
      AVVideoCodecKey: AVVideoCodecType.hevc,
      AVVideoWidthKey: width,
      AVVideoHeightKey: height,
      AVVideoCompressionPropertiesKey: compression,
    ]
    let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
    input.expectsMediaDataInRealTime = true
    input.transform = transform
    guard writer.canAdd(input) else {
      throw FilmicCameraError.sessionConfigureFailed("AVAssetWriter rejected the Apple Log input")
    }
    writer.add(input)
    return (writer, input)
  }

  /// Upright, display-mapped copy of a Log frame for the clip's poster (the encoded frames stay
  /// Log, which would look flat); `nil` when no buffer can be created.
  static func posterBuffer(
    from source: CVPixelBuffer,
    orientation: FilmicImageOrientation,
    context: CIContext
  ) -> CVPixelBuffer? {
    var image = CIImage(cvPixelBuffer: source).oriented(orientation.cgOrientation)
    if let cube = FilmicLogDisplayCube.cube(for: source) {
      image = FilmicLogDisplayCube.apply(cube, to: image)
    }
    let extent = image.extent
    let longEdge = max(Double(extent.width), Double(extent.height), 1.0)
    let scale = min(1.0, posterMaxEdge / longEdge)
    let width = max(1, Int((Double(extent.width) * scale).rounded()))
    let height = max(1, Int((Double(extent.height) * scale).rounded()))
    let attributes: [String: Any] = [
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    var poster: CVPixelBuffer?
    guard
      CVPixelBufferCreate(
        kCFAllocatorDefault, width, height, kCVPixelFormatType_32BGRA,
        attributes as CFDictionary, &poster) == kCVReturnSuccess,
      let dest = poster
    else {
      return nil
    }
    let placed = image.transformed(
      by: CGAffineTransform(translationX: -extent.origin.x, y: -extent.origin.y)
        .concatenating(CGAffineTransform(scaleX: scale, y: scale)))
    FilmicLogDisplayCube.unmanagedContext.render(
      placed, to: dest, bounds: CGRect(x: 0, y: 0, width: width, height: height), colorSpace: nil)
    return dest
  }
}
