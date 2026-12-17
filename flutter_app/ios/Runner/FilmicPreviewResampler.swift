import CoreGraphics
import CoreImage
import CoreVideo
import Foundation
import ImageIO
import Metal

// Shared by the iOS and macOS Runner targets.

/// GPU (Core Image) resampler for the live viewfinder.
///
/// Orients a camera buffer upright, center-crops it to the target aspect and digital zoom,
/// converts Display-P3 / wide-gamut camera buffers (`kCVImageBufferColorPrimaries_P3_D65` /
/// `CGColorSpace.displayP3`) accurately into standard sRGB (`A3`), and downsamples with a
/// Lanczos filter into a pooled BGRA buffer of exactly the preview size.
/// Replaces nearest-neighbour decimation, which aliases fine detail (shimmer, jagged edges)
/// when a multi-megapixel camera buffer is reduced to viewfinder size. The camera buffer is
/// read in place (IOSurface-backed), so nothing large is copied on the CPU.
final class FilmicPreviewResampler {
  /// Rotation the Rust preview mapping applies to iOS camera buffers (landscape-right sensor).
  static let rotatedSensorOrientationDegrees: Int32 = 90
  /// Orientation of an already-resampled (upright) buffer.
  static let uprightSensorOrientationDegrees: Int32 = 0
  private static let contextNameUnmanaged = "FilmicPreviewResampler"
  private static let contextNameSrgb = "FilmicPreviewResamplerSrgb"
  private static let lanczosFilterName = "CILanczosScaleTransform"
  private static let unitAspectRatio = 1.0
  private static let srgbColorSpace = CGColorSpace(name: CGColorSpace.sRGB)
  private static let displayP3ColorSpace = CGColorSpace(name: CGColorSpace.displayP3)
  private static let linearSrgbWorkingSpace =
    CGColorSpace(name: CGColorSpace.extendedLinearSRGB)
    ?? CGColorSpace(name: CGColorSpace.linearSRGB)

  private let unmanagedContext: CIContext
  private let srgbColorContext: CIContext
  private var pool: CVPixelBufferPool?
  private var poolWidth = 0
  private var poolHeight = 0

  init() {
    let unmanagedOptions: [CIContextOption: Any] = [
      .workingColorSpace: NSNull(),
      .outputColorSpace: NSNull(),
      .cacheIntermediates: false,
      .priorityRequestLow: false,
      .name: Self.contextNameUnmanaged,
    ]
    var managedOptions: [CIContextOption: Any] = [
      .cacheIntermediates: false,
      .priorityRequestLow: false,
      .name: Self.contextNameSrgb,
    ]
    if let working = Self.linearSrgbWorkingSpace {
      managedOptions[.workingColorSpace] = working
    }
    if let outSpace = Self.srgbColorSpace {
      managedOptions[.outputColorSpace] = outSpace
    }
    if let mtlDevice = MTLCreateSystemDefaultDevice() {
      unmanagedContext = CIContext(mtlDevice: mtlDevice, options: unmanagedOptions)
      srgbColorContext = CIContext(mtlDevice: mtlDevice, options: managedOptions)
    } else {
      unmanagedContext = CIContext(options: unmanagedOptions)
      srgbColorContext = CIContext(options: managedOptions)
    }
  }

  /// `CIImage.oriented` value matching the Rust preview mapping: a 90° sensor turns clockwise,
  /// and mirrored frames are additionally flipped horizontally.
  static func orientation(
    sensorOrientationDegrees: Int32,
    mirrorHorizontal: Bool
  ) -> CGImagePropertyOrientation {
    if sensorOrientationDegrees == rotatedSensorOrientationDegrees {
      return mirrorHorizontal ? .leftMirrored : .right
    }
    return mirrorHorizontal ? .upMirrored : .up
  }

  /// Centered aspect-fill crop of `extent` for a `width`×`height` target, narrowed by
  /// `cropFactor` (digital zoom ≥ 1).
  static func cropRect(extent: CGRect, width: Int, height: Int, cropFactor: Double) -> CGRect {
    let srcW = max(1.0, Double(extent.width))
    let srcH = max(1.0, Double(extent.height))
    let targetAspect = Double(max(1, width)) / Double(max(1, height))
    let crop =
      cropFactor.isFinite
      ? max(FilmicCaptureConstants.minCropFactor, cropFactor) : FilmicCaptureConstants.minCropFactor
    let visibleW = srcW / srcH > targetAspect ? srcH * targetAspect : srcW
    let visibleH = srcW / srcH > targetAspect ? srcH : srcW / targetAspect
    let cropW = min(srcW, max(1.0, visibleW / crop))
    let cropH = min(srcH, max(1.0, visibleH / crop))
    return CGRect(
      x: Double(extent.origin.x) + (srcW - cropW) / 2.0,
      y: Double(extent.origin.y) + (srcH - cropH) / 2.0,
      width: cropW,
      height: cropH)
  }

  /// Resolves the wide-gamut (`Display P3` / `DCI-P3` / wide-RGB) source `CGColorSpace` when
  /// `source` carries wide-color attachments (`A3`), or `nil` for sRGB, untagged, or Apple Log
  /// buffers (Apple Log maps through `FilmicLogDisplayCube` on `unmanagedContext`).
  static func wideGamutSourceColorSpace(for source: CVPixelBuffer) -> CGColorSpace? {
    guard !FilmicLogDisplayCube.isAppleLog(source) else {
      return nil
    }
    if let primaries = copyAttachment(from: source, key: kCVImageBufferColorPrimariesKey)
      as? String
    {
      if primaries == (kCVImageBufferColorPrimaries_P3_D65 as String)
        || primaries == (kCVImageBufferColorPrimaries_DCI_P3 as String)
      {
        if let attached = CVImageBufferGetColorSpace(source)?.takeUnretainedValue(),
          attached.isWideGamutRGB
        {
          return attached
        }
        return displayP3ColorSpace
      }
      if primaries == (kCVImageBufferColorPrimaries_ITU_R_709_2 as String) {
        return nil
      }
      if primaries == (kCVImageBufferColorPrimaries_ITU_R_2020 as String) {
        return nil
      }
    }
    if let attached = CVImageBufferGetColorSpace(source)?.takeUnretainedValue(),
      isWideColorSpace(attached)
    {
      return attached
    }
    return nil
  }

  private static func isWideColorSpace(_ space: CGColorSpace) -> Bool {
    if space.isWideGamutRGB {
      return true
    }
    guard let name = space.name else {
      return false
    }
    return name == CGColorSpace.displayP3
      || name == CGColorSpace.dcip3
      || name == CGColorSpace.extendedSRGB
      || name == CGColorSpace.extendedLinearSRGB
  }

  private static func copyAttachment(from buffer: CVPixelBuffer, key: CFString) -> AnyObject? {
    return CVBufferCopyAttachment(buffer, key, nil)
  }

  /// Renders `source` upright, cropped, and Lanczos-scaled into a pooled `width`×`height` sRGB
  /// BGRA buffer; `nil` when no buffer can be vended (callers fall back to the Rust path).
  ///
  /// - Display-P3 / wide-color camera frames (`wideGamutSourceColorSpace(for:) != nil`) are
  ///   converted colorimetrically into `CGColorSpace.sRGB` via `srgbColorContext` (`A3`) rather
  ///   than reinterpreting Display-P3 code values raw as sRGB.
  /// - Apple Log frames are mapped to the display-referred sRGB negative (`FilmicLogDisplayCube`)
  ///   on `unmanagedContext`.
  func render(
    _ source: CVPixelBuffer,
    width: Int,
    height: Int,
    sensorOrientationDegrees: Int32,
    mirrorHorizontal: Bool,
    cropFactor: Double
  ) -> CVPixelBuffer? {
    guard width > 0, height > 0, let pool = pool(width: width, height: height) else {
      return nil
    }
    var vended: CVPixelBuffer?
    guard CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &vended) == kCVReturnSuccess,
      let dest = vended
    else {
      return nil
    }
    let wideSourceSpace = Self.wideGamutSourceColorSpace(for: source)
    let baseImage: CIImage
    if let wideSpace = wideSourceSpace {
      baseImage = CIImage(cvPixelBuffer: source, options: [.colorSpace: wideSpace])
    } else {
      baseImage = CIImage(cvPixelBuffer: source)
    }
    let oriented = baseImage.oriented(
      Self.orientation(
        sensorOrientationDegrees: sensorOrientationDegrees, mirrorHorizontal: mirrorHorizontal))
    let crop = Self.cropRect(
      extent: oriented.extent, width: width, height: height, cropFactor: cropFactor)
    let scale = Double(width) / max(Double(crop.width), Double.leastNonzeroMagnitude)
    // Clamp before filtering: the Lanczos kernel then reads replicated edge pixels instead of
    // the transparent black outside the crop, which would darken every border.
    var scaled = oriented.cropped(to: crop).clampedToExtent().applyingFilter(
      Self.lanczosFilterName,
      parameters: [kCIInputScaleKey: scale, kCIInputAspectRatioKey: Self.unitAspectRatio])
    if let cube = FilmicLogDisplayCube.cube(for: source) {
      scaled = FilmicLogDisplayCube.apply(cube, to: scaled)
    }
    // The transform scales about the origin, so the crop's corner lands at `origin × scale`.
    let placed = scaled.transformed(
      by: CGAffineTransform(
        translationX: -Double(crop.origin.x) * scale, y: -Double(crop.origin.y) * scale))
    let outputBounds = CGRect(x: 0, y: 0, width: width, height: height)
    if wideSourceSpace != nil, let srgb = Self.srgbColorSpace {
      srgbColorContext.render(placed, to: dest, bounds: outputBounds, colorSpace: srgb)
      CVBufferSetAttachment(dest, kCVImageBufferCGColorSpaceKey, srgb, .shouldPropagate)
    } else {
      unmanagedContext.render(placed, to: dest, bounds: outputBounds, colorSpace: nil)
    }
    return dest
  }

  private func pool(width: Int, height: Int) -> CVPixelBufferPool? {
    if let pool = pool, poolWidth == width, poolHeight == height {
      return pool
    }
    let attributes: [String: Any] = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
      kCVPixelBufferWidthKey as String: width,
      kCVPixelBufferHeightKey as String: height,
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    var created: CVPixelBufferPool?
    guard
      CVPixelBufferPoolCreate(kCFAllocatorDefault, nil, attributes as CFDictionary, &created)
        == kCVReturnSuccess
    else {
      return nil
    }
    pool = created
    poolWidth = width
    poolHeight = height
    return created
  }
}

/// Periodic `NSLog` of the live-preview conversion cost (capture queue only).
final class FilmicPreviewConversionPerf {
  /// Conversions per report (about 10 s of a 30 fps viewfinder).
  static let reportIntervalFrames = 300
  private static let nanosPerMillisecond = 1_000_000.0

  private var frames = 0
  private var fallbackFrames = 0
  private var totalNanos: UInt64 = 0
  private var maxNanos: UInt64 = 0

  /// Records one conversion; `resampled` is false when the GPU resampler was unavailable and
  /// the nearest-neighbour Rust path ran instead.
  func record(
    nanos: UInt64,
    resampled: Bool,
    source: (width: Int, height: Int),
    output: (width: Int, height: Int)
  ) {
    frames += 1
    if !resampled {
      fallbackFrames += 1
    }
    totalNanos &+= nanos
    maxNanos = max(maxNanos, nanos)
    guard frames >= Self.reportIntervalFrames else {
      return
    }
    NSLog(
      "FilmicPreviewPerf: %ldx%ld -> %ldx%ld avg %.2f ms max %.2f ms (%ld/%ld nearest fallbacks)",
      source.width, source.height, output.width, output.height,
      Double(totalNanos) / Double(frames) / Self.nanosPerMillisecond,
      Double(maxNanos) / Self.nanosPerMillisecond, fallbackFrames, frames)
    frames = 0
    fallbackFrames = 0
    totalNanos = 0
    maxNanos = 0
  }
}
