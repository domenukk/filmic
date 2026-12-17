import CoreGraphics
import ImageIO

/// A clockwise rotation by a whole number of quarter turns.
enum FilmicQuarterTurn: Int, CaseIterable {
  case deg0 = 0
  case deg90 = 1
  case deg180 = 2
  case deg270 = 3

  static let degreesPerTurn = 90
  static let turnsPerRevolution = 4

  /// Snaps any (possibly negative) multiple of 90° onto `0..<360`; other angles round to the
  /// nearest quarter turn.
  init(normalizingDegrees degrees: Int) {
    let turns = (Double(degrees) / Double(Self.degreesPerTurn)).rounded(.toNearestOrAwayFromZero)
    self.init(normalizingTurns: Int(turns))
  }

  init(normalizingTurns turns: Int) {
    let wrapped = ((turns % Self.turnsPerRevolution) + Self.turnsPerRevolution) % Self.turnsPerRevolution
    self = FilmicQuarterTurn(rawValue: wrapped) ?? .deg0
  }

  var degrees: Int { rawValue * Self.degreesPerTurn }

  /// `true` for 90° and 270°, which swap width and height.
  var swapsAxes: Bool { rawValue % 2 == 1 }

  static func + (lhs: FilmicQuarterTurn, rhs: FilmicQuarterTurn) -> FilmicQuarterTurn {
    FilmicQuarterTurn(normalizingTurns: lhs.rawValue + rhs.rawValue)
  }

  static prefix func - (turn: FilmicQuarterTurn) -> FilmicQuarterTurn {
    FilmicQuarterTurn(normalizingTurns: -turn.rawValue)
  }
}

/// One of the eight pixel-exact image orientations (the dihedral group D4): an optional
/// horizontal mirror applied first, followed by clockwise quarter turns.
///
/// `cgOrientation` is the `CGImagePropertyOrientation` whose `CIImage.oriented(_:)` performs
/// exactly this mapping, so the recorder can apply the whole chain in a single Core Image step.
struct FilmicImageOrientation: Equatable, CustomStringConvertible {
  let mirrored: Bool
  let turns: FilmicQuarterTurn

  static let identity = FilmicImageOrientation(mirrored: false, turns: .deg0)
  static let mirror = FilmicImageOrientation(mirrored: true, turns: .deg0)

  static func rotation(_ turns: FilmicQuarterTurn) -> FilmicImageOrientation {
    FilmicImageOrientation(mirrored: false, turns: turns)
  }

  /// Applies `self` first, then `next`.
  ///
  /// Uses `R^b · F^n · R^a · F^m = R^(b ± a) · F^(m ⊕ n)` with `F · R^a = R^-a · F`.
  func then(_ next: FilmicImageOrientation) -> FilmicImageOrientation {
    let carried = next.mirrored ? -turns : turns
    return FilmicImageOrientation(mirrored: mirrored != next.mirrored, turns: carried + next.turns)
  }

  var inverse: FilmicImageOrientation {
    // A mirrored element is its own inverse; a pure rotation inverts its angle.
    mirrored ? self : FilmicImageOrientation(mirrored: false, turns: -turns)
  }

  var cgOrientation: CGImagePropertyOrientation {
    switch (mirrored, turns) {
    case (false, .deg0): return .up
    case (false, .deg90): return .right
    case (false, .deg180): return .down
    case (false, .deg270): return .left
    case (true, .deg0): return .upMirrored
    case (true, .deg90): return .rightMirrored
    case (true, .deg180): return .downMirrored
    case (true, .deg270): return .leftMirrored
    }
  }

  init(mirrored: Bool, turns: FilmicQuarterTurn) {
    self.mirrored = mirrored
    self.turns = turns
  }

  init(_ orientation: CGImagePropertyOrientation) {
    switch orientation {
    case .up: self.init(mirrored: false, turns: .deg0)
    case .right: self.init(mirrored: false, turns: .deg90)
    case .down: self.init(mirrored: false, turns: .deg180)
    case .left: self.init(mirrored: false, turns: .deg270)
    case .upMirrored: self.init(mirrored: true, turns: .deg0)
    case .rightMirrored: self.init(mirrored: true, turns: .deg90)
    case .downMirrored: self.init(mirrored: true, turns: .deg180)
    case .leftMirrored: self.init(mirrored: true, turns: .deg270)
    @unknown default: self.init(mirrored: false, turns: .deg0)
    }
  }

  /// Size of a `width` × `height` image after this orientation.
  func outputSize(width: Int, height: Int) -> (width: Int, height: Int) {
    turns.swapsAxes ? (height, width) : (width, height)
  }

  /// Where source pixel (`x`, `y`) (top-left origin) lands in the oriented image.
  func map(x: Int, y: Int, width: Int, height: Int) -> (x: Int, y: Int) {
    var px = mirrored ? width - 1 - x : x
    var py = y
    var w = width
    var h = height
    for _ in 0..<turns.rawValue {
      // One clockwise quarter turn of a w × h image: (x, y) → (h - 1 - y, x).
      (px, py) = (h - 1 - py, px)
      (w, h) = (h, w)
    }
    return (px, py)
  }

  var description: String { "\(mirrored ? "F·" : "")R\(turns.degrees)" }
}

/// Pure geometry of the iOS recording pipeline (no `AVCaptureSession` dependency).
///
/// Capture buffers arrive in the sensor's landscape orientation and unmirrored (mirroring is
/// disabled on every connection). The recorder bakes the upright rotation and the selfie mirror
/// into the pixels and writes an identity track transform, so every player, the developer and
/// the poster extractor see an upright clip without relying on `preferredTransform`.
enum FilmicRecordingGeometry {
  /// Full orientation chain for one recorded frame: sensor → portrait, optional selfie mirror
  /// (applied in portrait so it is a horizontal flip of the viewfinder image), then the device
  /// rotation (`CaptureOrientation`, clockwise from upright portrait).
  ///
  /// Mirroring before the device rotation is what makes the front camera correct: for a
  /// mirrored image a clockwise device turn needs the same correction as the back camera, while
  /// the unmirrored front image would need the opposite one (`F · R^d = R^-d · F`).
  static func recordingOrientation(
    sensorOrientationDegrees: Int,
    mirrorHorizontally: Bool,
    deviceRotationDegrees: Int
  ) -> FilmicImageOrientation {
    let sensor = FilmicImageOrientation.rotation(
      FilmicQuarterTurn(normalizingDegrees: sensorOrientationDegrees))
    let mirror = mirrorHorizontally ? FilmicImageOrientation.mirror : .identity
    let device = FilmicImageOrientation.rotation(
      FilmicQuarterTurn(normalizingDegrees: deviceRotationDegrees))
    return sensor.then(mirror).then(device)
  }

  /// Upright writer dimensions: portrait (`w < h`) for 0°/180°, landscape for 90°/270°,
  /// independent of the order Dart passed `width` and `height` in.
  static func writerDimensions(
    requestedWidth: Int,
    requestedHeight: Int,
    deviceRotationDegrees: Int
  ) -> (width: Int, height: Int) {
    let shortEdge = max(1, min(requestedWidth, requestedHeight))
    let longEdge = max(1, max(requestedWidth, requestedHeight))
    let landscape = FilmicQuarterTurn(normalizingDegrees: deviceRotationDegrees).swapsAxes
    return landscape ? (longEdge, shortEdge) : (shortEdge, longEdge)
  }

  /// Centered aspect-fill crop of `sourceExtent` matching `targetWidth : targetHeight`,
  /// further narrowed by the digital `cropFactor` (≥ 1). Works for any source size, so a
  /// camera flip that changes the buffer size mid-recording still fills the writer exactly.
  static func aspectFillCropRect(
    sourceExtent: CGRect,
    targetWidth: Int,
    targetHeight: Int,
    cropFactor: Double
  ) -> CGRect {
    let srcW = max(1.0, Double(sourceExtent.width))
    let srcH = max(1.0, Double(sourceExtent.height))
    let targetAspect = Double(max(1, targetWidth)) / Double(max(1, targetHeight))
    let srcAspect = srcW / srcH
    let crop = cropFactor.isFinite ? max(FilmicCaptureConstants.minCropFactor, cropFactor)
      : FilmicCaptureConstants.minCropFactor
    let visibleW = srcAspect > targetAspect ? srcH * targetAspect : srcW
    let visibleH = srcAspect > targetAspect ? srcH : srcW / targetAspect
    let cropW = min(srcW, max(1.0, visibleW / crop))
    let cropH = min(srcH, max(1.0, visibleH / crop))
    return CGRect(
      x: Double(sourceExtent.origin.x) + (srcW - cropW) / 2.0,
      y: Double(sourceExtent.origin.y) + (srcH - cropH) / 2.0,
      width: cropW,
      height: cropH
    )
  }

  /// Maps `cropRect` onto `(0, 0, targetWidth, targetHeight)`.
  static func cropToTargetTransform(
    cropRect: CGRect,
    targetWidth: Int,
    targetHeight: Int
  ) -> CGAffineTransform {
    let width = max(cropRect.width, CGFloat.leastNonzeroMagnitude)
    let height = max(cropRect.height, CGFloat.leastNonzeroMagnitude)
    return CGAffineTransform(translationX: -cropRect.origin.x, y: -cropRect.origin.y)
      .concatenating(
        CGAffineTransform(
          scaleX: CGFloat(targetWidth) / width,
          y: CGFloat(targetHeight) / height))
  }

  /// Size a track displays at once its `preferredTransform` is applied.
  static func displaySize(naturalSize: CGSize, preferredTransform: CGAffineTransform) -> CGSize {
    let applied = naturalSize.applying(preferredTransform)
    return CGSize(width: abs(applied.width), height: abs(applied.height))
  }

  /// Track transform that shows a `width` × `height` frame with `orientation` applied, mapping
  /// the frame onto `(0, 0)…(displayWidth, displayHeight)` like
  /// `FilmicImageOrientation.map` (used when pixels are stored sensor-native, e.g. Apple Log).
  static func trackTransform(
    for orientation: FilmicImageOrientation,
    width: Int,
    height: Int
  ) -> CGAffineTransform {
    var transform = CGAffineTransform.identity
    var currentWidth = CGFloat(width)
    var currentHeight = CGFloat(height)
    if orientation.mirrored {
      transform = transform.concatenating(
        CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: currentWidth, ty: 0))
    }
    for _ in 0..<orientation.turns.rawValue {
      // One clockwise quarter turn of a w × h frame: (x, y) → (h - y, x).
      transform = transform.concatenating(
        CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: currentHeight, ty: 0))
      swap(&currentWidth, &currentHeight)
    }
    return transform
  }

  /// Seconds covered by a recording whose first and last appended frames carry `firstPts` and
  /// `lastPts` (the last frame lasts one frame period); `nil` when no frame was appended.
  static func recordedDurationSeconds(firstPts: Double, lastPts: Double, fps: Int) -> Double? {
    guard firstPts.isFinite, lastPts.isFinite, lastPts >= firstPts else { return nil }
    return lastPts - firstPts + 1.0 / Double(max(1, fps))
  }
}
