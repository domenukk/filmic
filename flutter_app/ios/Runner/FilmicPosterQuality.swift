import Foundation

/// Pure poster-frame heuristics shared by the recorder and the developer.
///
/// The first decoded frame of a freshly started capture (or of a clip that begins with an
/// exposure ramp) can be black. A poster must show the clip, so extraction tries a few
/// timestamps and only accepts a black frame when every candidate is black (a genuinely dark
/// scene). A synthetic solid-black poster is never produced on iOS.
enum FilmicPosterQuality {
  /// 8-bit Rec.601 luma at or below which a pixel counts as black.
  static let blackLumaThreshold = 16
  /// Fraction of black pixels from which a frame counts as "mostly black".
  static let mostlyBlackFraction = 0.98
  /// Seconds into the clip of the second poster candidate.
  static let secondCandidateSeconds = 0.5
  /// Candidates closer together than this are deduplicated.
  static let candidateEpsilonSeconds = 0.001

  private static let rgbChannels = 3
  private static let lumaRedWeight = 299
  private static let lumaGreenWeight = 587
  private static let lumaBlueWeight = 114
  private static let lumaWeightSum = 1_000

  /// `true` when at least `mostlyBlackFraction` of the pixels of a packed RGB8 image are black.
  /// Empty or truncated buffers count as black (they cannot be a valid poster).
  static func isMostlyBlack(rgb: [UInt8], width: Int, height: Int) -> Bool {
    let pixelCount = width * height
    guard width > 0, height > 0, rgb.count >= pixelCount * rgbChannels else { return true }
    let threshold = blackLumaThreshold * lumaWeightSum
    var blackPixels = 0
    rgb.withUnsafeBufferPointer { pixels in
      var offset = 0
      for _ in 0..<pixelCount {
        let weighted =
          Int(pixels[offset]) * lumaRedWeight
          + Int(pixels[offset + 1]) * lumaGreenWeight
          + Int(pixels[offset + 2]) * lumaBlueWeight
        if weighted <= threshold {
          blackPixels += 1
        }
        offset += rgbChannels
      }
    }
    return Double(blackPixels) >= mostlyBlackFraction * Double(pixelCount)
  }

  /// Timestamps (seconds) to try, in order: the first frame, ~0.5 s in, and the middle.
  static func candidateTimes(durationSeconds: Double) -> [Double] {
    guard durationSeconds.isFinite, durationSeconds > 0 else { return [0.0] }
    let middle = durationSeconds / 2.0
    var times: [Double] = [0.0]
    for time in [min(secondCandidateSeconds, middle), middle]
    where !times.contains(where: { abs($0 - time) < candidateEpsilonSeconds }) {
      times.append(time)
    }
    return times
  }

  /// The first candidate that is not mostly black, else the first candidate that exists.
  static func pick<T>(_ candidates: [() -> T?], isMostlyBlack: (T) -> Bool) -> T? {
    var firstAvailable: T?
    for produce in candidates {
      guard let candidate = produce() else { continue }
      if !isMostlyBlack(candidate) {
        return candidate
      }
      if firstAvailable == nil {
        firstAvailable = candidate
      }
    }
    return firstAvailable
  }
}
