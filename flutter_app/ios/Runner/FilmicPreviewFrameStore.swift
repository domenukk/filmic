import CoreVideo
import Foundation
import ImageIO

#if os(iOS)
  import Flutter
  import Vision
#elseif os(macOS)
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Latest preview frame, fitted into the requested size, Display-P3 → sRGB color-matched (`A3`),
/// and converted BGRA → RGB in Rust (`filmic_bgra_to_rgb_and_publish`), plus Apple Vision /
/// AVFoundation face detection rects for S5 AF subject tracking.
///
/// ### Single-Mirror Front-Camera Invariant (`A2`)
/// 1. Every `AVCaptureConnection` (`AVCaptureVideoDataOutput` and `AVCapturePhotoOutput` on both
///    iOS and macOS) explicitly sets `automaticallyAdjustsVideoMirroring = false` and
///    `isVideoMirrored = false` so sensor buffers arrive unmirrored.
/// 2. Live camera plugins call `ingest(_:mirrorHorizontal: false, isFrontCamera: isFront)` so
///    `FilmicPreviewResampler` / `FilmicRustBridge` produce upright **unmirrored** RGB frames.
/// 3. Flutter's `ViewfinderBmpFrame` (`Key('viewfinder_selfie_mirror_flip')`) and
///    `livePreviewSurfaceWidget` (`Key('viewfinder_texture_selfie_mirror_flip')`) apply the
///    **single** horizontal selfie flip (`Transform.flip(flipX: true)`) on screen when
///    `lensFacing == CameraLensFacing.front`, eliminating any double-mirror (`flipX × flipX = I`).
/// 4. Face bounding boxes (`detectedFaces`) and `map_view_point_to_sensor` tap-AF coordinates use
///    `isFrontCamera` to project into the canonical selfie-mirrored screen-space `[0..1]` contract.
///
/// ### Apple-Log Zero-`zoom²` Invariant (`A4`)
/// - In Photo / SDR Video modes, `softwareCropFactor == reportedCropFactor == zoom` while hardware
///   `device.videoZoomFactor == 1.0`.
/// - In Apple Log mode (`zoomInCamera == true`), hardware `device.videoZoomFactor == clampedZoom`
///   zooms the untouched 10-bit camera buffer once, `softwareCropFactor` is `1.0` (preventing a
///   second crop in `FilmicPreviewResampler`), and `reportedCropFactor` publishes `clampedZoom`
///   to Dart (`FilmicCameraKey.cropFactor`) so `SmoothLensCropTransform` sees `bakedCrop == zoom`
///   and applies `1.0×` residual scale instead of `zoom²`.
/// Hysteresis-damped frame-time-adaptive resolution ladder (`1.0 -> 0.8 -> 2/3 -> 0.5`).
///
/// Tracks arriving vs. delivered preview frame cadence inside `PreviewFrameStore` (under `lock`)
/// so dark-room AE slowdowns (e.g. `15 fps` camera with `0` backpressure drops) never downscale
/// preview resolution, while sustained grading/recording backpressure (e.g. `~25 fps` delivered
/// against `29–30 fps` arriving at `fair` thermal) steps smoothly below the thermal ceiling to
/// hold 30 fps without oscillation.
struct PreviewAdaptiveResolutionLadder: Equatable {
  static let rungs: [Double] = [
    1.0,
    0.8,
    2.0 / 3.0,
    0.5,
  ]
  static let maxScale = 1.0
  static let minScale = 0.5
  static let scaleEpsilon = 0.001
  static let windowDurationNanos: UInt64 = 1_000_000_000
  static let maxWindowSpanNanos: UInt64 = 2_000_000_000
  static let minArrivedFramesPerWindow = 18
  static let minGradeSamplesPerWindow = 12
  static let minSlowGradeTotalMsPerWindow = 500.0
  static let downshiftMaxGradeMs = 29.0
  static let upshiftMaxGradeMs = 18.0
  static let maxTrackedGradeMs = 500.0
  static let downshiftDropRatioThreshold = 0.10
  static let downshiftMinDeliveredPeriodMs = 34.5
  static let downshiftConsecutiveWindowsRequired = 2
  static let upshiftMaxQueueWaitMs = 14.0
  static let upshiftConsecutiveWindowsRequired = 5
  static let maxTrackedSampleGapMs = 250.0
  private static let nanosPerMillisecond = 1_000_000.0

  private(set) var rungIndex: Int = 0
  private var windowStartNanos: UInt64 = 0
  private var arrivedInWindow: Int = 0
  private var droppedWhileBusyInWindow: Int = 0
  private var gradeTimeSumMs: Double = 0.0
  private var gradeTimeSamples: Int = 0
  private var hasObservedGradeTime: Bool = false
  private var deliveredPeriodSumMs: Double = 0.0
  private var deliveredPeriodSamples: Int = 0
  private var queueWaitSumMs: Double = 0.0
  private var queueWaitSamples: Int = 0
  private var lastDeliveredNanos: UInt64 = 0
  private var consecutiveSlowWindows: Int = 0
  private var consecutiveHeadroomWindows: Int = 0

  init() {}

  var currentScale: Double {
    Self.rungs[min(max(rungIndex, 0), Self.rungs.count - 1)]
  }

  mutating func reset() {
    self = PreviewAdaptiveResolutionLadder()
  }

  /// Clears in-progress window samples and hysteresis streaks while keeping
  /// the active rung and whether measured grade telemetry has been observed
  /// (used across thermal ceiling transitions, target resizes, and > 2 s gaps).
  mutating func resetTransientWindow(
    startingAt nowNanos: UInt64 = 0,
    preserveHeadroomStreak: Bool = false
  ) {
    resetWindow(startingAt: nowNanos)
    lastDeliveredNanos = 0
    consecutiveSlowWindows = 0
    if !preserveHeadroomStreak {
      consecutiveHeadroomWindows = 0
    }
  }

  /// Records a measured off-thread Rust live-preview grading time reported by Dart's
  /// `pollPreviewFrame` call (`FilmicCameraKey.measuredFrameMs`). Values above
  /// `maxTrackedGradeMs` are clamped rather than dropped so sustained `> 500 ms`
  /// stalls still trigger downshift after two consecutive slow windows while a
  /// single cold shader compile window never downshifts on its own.
  mutating func recordGradeTime(ms: Double, at nowNanos: UInt64, ceilingScale: Double) {
    guard ms.isFinite, ms > 0.0 else {
      return
    }
    if windowStartNanos == 0 {
      windowStartNanos = nowNanos
    }
    hasObservedGradeTime = true
    gradeTimeSumMs += min(ms, Self.maxTrackedGradeMs)
    gradeTimeSamples += 1
    evaluateWindowIfElapsed(at: nowNanos, ceilingScale: ceilingScale)
  }

  mutating func recordArrival(
    at nowNanos: UInt64,
    droppedWhileBusy: Bool,
    isOffscreenIdle: Bool,
    ceilingScale: Double
  ) {
    if isOffscreenIdle {
      resetTransientWindow()
      return
    }
    if windowStartNanos == 0 {
      windowStartNanos = nowNanos
    }
    arrivedInWindow += 1
    if droppedWhileBusy {
      droppedWhileBusyInWindow += 1
    }
    evaluateWindowIfElapsed(at: nowNanos, ceilingScale: ceilingScale)
  }

  mutating func recordDelivery(
    at nowNanos: UInt64,
    publishedAtNanos: UInt64,
    ceilingScale: Double
  ) {
    if windowStartNanos == 0 {
      windowStartNanos = nowNanos
    }
    if lastDeliveredNanos > 0, nowNanos >= lastDeliveredNanos {
      let periodMs = Double(nowNanos &- lastDeliveredNanos) / Self.nanosPerMillisecond
      if periodMs <= Self.maxTrackedSampleGapMs {
        deliveredPeriodSumMs += periodMs
        deliveredPeriodSamples += 1
      }
    }
    lastDeliveredNanos = nowNanos
    if !hasObservedGradeTime, publishedAtNanos > 0, nowNanos >= publishedAtNanos {
      let waitMs = Double(nowNanos &- publishedAtNanos) / Self.nanosPerMillisecond
      if waitMs <= Self.maxTrackedSampleGapMs {
        queueWaitSumMs += waitMs
        queueWaitSamples += 1
      }
    }
    evaluateWindowIfElapsed(at: nowNanos, ceilingScale: ceilingScale)
  }

  private mutating func evaluateWindowIfElapsed(at nowNanos: UInt64, ceilingScale: Double) {
    guard windowStartNanos > 0, nowNanos >= windowStartNanos else {
      return
    }
    let elapsedNanos = nowNanos &- windowStartNanos
    guard elapsedNanos >= Self.windowDurationNanos else {
      return
    }
    if elapsedNanos > Self.maxWindowSpanNanos {
      resetTransientWindow(startingAt: nowNanos)
      return
    }
    defer {
      resetWindow(startingAt: nowNanos)
    }
    let hasEnoughGradeForUpshift = gradeTimeSamples >= Self.minGradeSamplesPerWindow
    let hasEnoughGradeForDownshift =
      hasEnoughGradeForUpshift
      || gradeTimeSumMs >= Self.minSlowGradeTotalMsPerWindow
    let hasArrivalSamples = arrivedInWindow >= Self.minArrivedFramesPerWindow
    guard hasEnoughGradeForDownshift || hasArrivalSamples else {
      consecutiveSlowWindows = 0
      consecutiveHeadroomWindows = 0
      return
    }
    let clampedCeiling =
      ceilingScale.isFinite
      ? min(max(ceilingScale, Self.minScale), Self.maxScale)
      : Self.maxScale
    let avgGradeMs =
      gradeTimeSamples > 0 ? gradeTimeSumMs / Double(gradeTimeSamples) : 0.0
    let isSlowFromGrade = hasEnoughGradeForDownshift && avgGradeMs > Self.downshiftMaxGradeMs
    let isSlowFromDrops: Bool
    if !isSlowFromGrade, hasArrivalSamples {
      let dropRatio = Double(droppedWhileBusyInWindow) / Double(arrivedInWindow)
      isSlowFromDrops =
        dropRatio >= Self.downshiftDropRatioThreshold
        && (deliveredPeriodSamples == 0
          || (deliveredPeriodSumMs / Double(deliveredPeriodSamples))
            > Self.downshiftMinDeliveredPeriodMs)
    } else {
      isSlowFromDrops = false
    }
    if isSlowFromGrade || isSlowFromDrops {
      consecutiveSlowWindows += 1
      consecutiveHeadroomWindows = 0
      if consecutiveSlowWindows >= Self.downshiftConsecutiveWindowsRequired {
        let activeScale = min(currentScale, clampedCeiling)
        if let nextIndex = Self.rungs.firstIndex(where: { $0 < activeScale - Self.scaleEpsilon }) {
          rungIndex = nextIndex
        } else {
          rungIndex = Self.rungs.count - 1
        }
        consecutiveSlowWindows = 0
      }
      return
    }

    consecutiveSlowWindows = 0
    // Once Dart has reported measured grade times, never fall back to `queueWaitMs`
    // for upshift decisions: decoupled 10 ms polling yields low queue wait even while
    // the background grading isolate is severely backlogged.
    let hasHeadroom =
      droppedWhileBusyInWindow == 0
      && (hasObservedGradeTime
        ? (hasEnoughGradeForUpshift && avgGradeMs <= Self.upshiftMaxGradeMs)
        : (hasArrivalSamples && queueWaitSamples > 0
          && (queueWaitSumMs / Double(queueWaitSamples)) <= Self.upshiftMaxQueueWaitMs))
    if hasHeadroom {
      let ceilingIndex =
        Self.rungs.firstIndex(where: { $0 <= clampedCeiling + Self.scaleEpsilon }) ?? 0
      if rungIndex <= ceilingIndex {
        // Already at or above the active thermal ceiling: keep headroom saturated so
        // cooling back to a higher ceiling recovers on the very next smooth window.
        consecutiveHeadroomWindows = Self.upshiftConsecutiveWindowsRequired
      } else {
        consecutiveHeadroomWindows += 1
        if consecutiveHeadroomWindows >= Self.upshiftConsecutiveWindowsRequired {
          rungIndex = max(rungIndex - 1, ceilingIndex)
          consecutiveHeadroomWindows = 0
        }
      }
    } else {
      consecutiveHeadroomWindows = 0
    }
  }

  private mutating func resetWindow(startingAt nowNanos: UInt64) {
    windowStartNanos = nowNanos
    arrivedInWindow = 0
    droppedWhileBusyInWindow = 0
    gradeTimeSumMs = 0.0
    gradeTimeSamples = 0
    deliveredPeriodSumMs = 0.0
    deliveredPeriodSamples = 0
    queueWaitSumMs = 0.0
    queueWaitSamples = 0
  }
}

final class PreviewFrameStore {
  #if os(iOS)
    private static let visionFaceDetectionIntervalFrames = 3
    private static let defaultVisionConfidence = 0.85
  #endif
  private static let centerNormalized = 0.5
  private static let minFaceExtentNorm = 0.02
  private static let nanosPerSecond = 1_000_000_000.0
  private static let minThermalResolutionScale = PreviewAdaptiveResolutionLadder.minScale
  private static let maxThermalResolutionScale = PreviewAdaptiveResolutionLadder.maxScale
  private static let thermalScaleEpsilon = PreviewAdaptiveResolutionLadder.scaleEpsilon
  private static let minThermalScaledEdgePx = 240
  private static let emptyRgbSentinel = FlutterStandardTypedData(bytes: Data())

  /// How long a converted frame waits for `latestChannelMap` before a newer
  /// camera frame replaces it. Until then new camera frames are not converted:
  /// every conversion is read at most once, and while nobody polls (viewfinder
  /// off screen) conversions drop to this refresh rate instead of the camera's.
  static let defaultUndeliveredFrameRefreshSeconds = 0.1
  private static let offscreenIdleThresholdSeconds = 0.35

  private let undeliveredFrameRefreshSeconds: Double
  private let resampler = FilmicPreviewResampler()
  private let perf = FilmicPreviewConversionPerf()
  private let lock = NSLock()
  private var maxWidth = 0
  private var maxHeight = 0
  private var thermalResolutionScale = 1.0
  private var adaptiveLadder = PreviewAdaptiveResolutionLadder()
  /// Bumped on every (re)configuration so a frame converted for the previous
  /// stream is dropped instead of published.
  private var configurationGeneration = 0
  private var width = 0
  private var height = 0
  private var softwareCropFactor: Double = FilmicCaptureConstants.minCropFactor
  private var reportedCropFactor: Double = FilmicCaptureConstants.minCropFactor
  private var appliedSoftwareCropFactor: Double = FilmicCaptureConstants.minCropFactor
  private var appliedReportedCropFactor: Double = FilmicCaptureConstants.minCropFactor
  private var failure: String?
  private var detectedFaces: [DetectedFaceWire] = []
  private var hasMetadataFaceFeed = false
  private var frameCounter = 0
  private var hasUndeliveredFrame = false
  private var undeliveredSinceNanos: UInt64 = 0
  private var publishedAtNanos: UInt64 = 0
  private var lastPolledNanos: UInt64 = DispatchTime.now().uptimeNanoseconds

  init(
    undeliveredFrameRefreshSeconds: Double = PreviewFrameStore.defaultUndeliveredFrameRefreshSeconds
  ) {
    self.undeliveredFrameRefreshSeconds = undeliveredFrameRefreshSeconds
  }

  private func resetUnlockedState() {
    width = 0
    height = 0
    failure = nil
    detectedFaces = []
    hasMetadataFaceFeed = false
    frameCounter = 0
    hasUndeliveredFrame = false
    undeliveredSinceNanos = 0
    publishedAtNanos = 0
    adaptiveLadder.reset()
    configurationGeneration &+= 1
  }

  func configure(maxWidth: Int, maxHeight: Int) throws {
    guard maxWidth > 0, maxHeight > 0 else {
      throw FilmicCameraError.invalidArgument(
        "Preview size must be positive, got \(maxWidth)x\(maxHeight)")
    }
    lock.lock()
    self.maxWidth = maxWidth
    self.maxHeight = maxHeight
    lastPolledNanos = DispatchTime.now().uptimeNanoseconds
    resetUnlockedState()
    lock.unlock()
    // Reset Rust's closed-loop adaptive scale outside `lock` to avoid nesting with Rust's mutex.
    FilmicRustBridge.resetLivePreviewAdaptiveScale()
  }

  /// Updates target preview bounds in place without resetting crop factors or dropping face state
  /// when an already-running `AVCaptureSession` adapts to device rotation or window resize.
  func updateTargetDimensions(maxWidth: Int, maxHeight: Int) throws {
    guard maxWidth > 0, maxHeight > 0 else {
      throw FilmicCameraError.invalidArgument(
        "Preview size must be positive, got \(maxWidth)x\(maxHeight)")
    }
    lock.lock()
    defer { lock.unlock() }
    lastPolledNanos = DispatchTime.now().uptimeNanoseconds
    if self.maxWidth == maxWidth, self.maxHeight == maxHeight {
      return
    }
    self.maxWidth = maxWidth
    self.maxHeight = maxHeight
    hasUndeliveredFrame = false
    adaptiveLadder.resetTransientWindow(preserveHeadroomStreak: false)
    configurationGeneration &+= 1
  }

  /// Combines platform thermal preview scaling with Rust's closed-loop measured-frame-time
  /// adaptive resolution scale (`[0.5, 1.0]`), taking the stricter (smaller) factor.
  static func combinedPreviewScale(thermalScale: Double, adaptiveScale: Double) -> Double {
    let clampedThermal =
      thermalScale.isFinite
      ? min(max(thermalScale, minThermalResolutionScale), maxThermalResolutionScale)
      : maxThermalResolutionScale
    let clampedAdaptive =
      adaptiveScale.isFinite
      ? min(max(adaptiveScale, minThermalResolutionScale), maxThermalResolutionScale)
      : maxThermalResolutionScale
    return min(clampedThermal, clampedAdaptive)
  }

  /// Scales requested preview bounds smoothly under elevated thermal pressure without restarting
  /// `AVCaptureSession`, rounding down to even dimensions with a minimum floor of `240 px`.
  static func scaledDimensions(
    maxWidth: Int,
    maxHeight: Int,
    scale: Double
  ) -> (width: Int, height: Int) {
    guard maxWidth > 0, maxHeight > 0 else {
      return (maxWidth, maxHeight)
    }
    let clampedScale =
      scale.isFinite
      ? min(max(scale, minThermalResolutionScale), maxThermalResolutionScale)
      : maxThermalResolutionScale
    if clampedScale >= maxThermalResolutionScale - thermalScaleEpsilon {
      return (maxWidth, maxHeight)
    }
    func scaleEdge(_ edge: Int) -> Int {
      let floorEdge = min(edge, minThermalScaledEdgePx)
      let raw = Int((Double(edge) * clampedScale).rounded())
      let bounded = min(max(raw, floorEdge), edge)
      return max(2, bounded & ~1)
    }
    return (scaleEdge(maxWidth), scaleEdge(maxHeight))
  }

  /// Updates the live bitmap preview linear scale factor (`0.5...1.0`) in place for thermal step-down.
  func setThermalResolutionScale(_ scale: Double) {
    let clamped =
      scale.isFinite
      ? min(max(scale, Self.minThermalResolutionScale), Self.maxThermalResolutionScale)
      : Self.maxThermalResolutionScale
    lock.lock()
    defer { lock.unlock() }
    if abs(thermalResolutionScale - clamped) <= Self.thermalScaleEpsilon {
      return
    }
    let isCoolingBackUp = clamped > thermalResolutionScale
    thermalResolutionScale = clamped
    adaptiveLadder.resetTransientWindow(preserveHeadroomStreak: isCoolingBackUp)
  }

  /// Active linear preview scale combining the thermal ceiling, Swift frame-time ladder,
  /// and Rust's closed-loop measured-frame-time adaptive scale (strictly taking the minimum).
  var effectiveResolutionScale: Double {
    lock.lock()
    let localScale = min(thermalResolutionScale, adaptiveLadder.currentScale)
    lock.unlock()
    return Self.combinedPreviewScale(
      thermalScale: localScale,
      adaptiveScale: Double(FilmicRustBridge.livePreviewAdaptiveScale())
    )
  }

  func reset() {
    lock.lock()
    softwareCropFactor = FilmicCaptureConstants.minCropFactor
    reportedCropFactor = FilmicCaptureConstants.minCropFactor
    appliedSoftwareCropFactor = FilmicCaptureConstants.minCropFactor
    appliedReportedCropFactor = FilmicCaptureConstants.minCropFactor
    resetUnlockedState()
    lock.unlock()
    // Reset Rust's closed-loop adaptive scale outside `lock` to avoid nesting with Rust's mutex.
    FilmicRustBridge.resetLivePreviewAdaptiveScale()
  }

  private static func clampCropFactor(_ factor: Double) -> Double {
    guard factor.isFinite else {
      return FilmicCaptureConstants.minCropFactor
    }
    return min(
      max(factor, FilmicCaptureConstants.minCropFactor),
      FilmicCaptureConstants.maxCropFactor
    )
  }

  /// Updates both software and reported crop factor (`1.0...8.0`) for Photo / SDR modes where
  /// digital zoom is performed in software (`device.videoZoomFactor == 1.0`).
  func setCropFactor(_ factor: Double) {
    let clamped = Self.clampCropFactor(factor)
    lock.lock()
    defer { lock.unlock() }
    softwareCropFactor = clamped
    reportedCropFactor = clamped
  }

  /// Decouples `softwareCropFactor` (`1.0` when Apple Log zooms in hardware ISP via
  /// `device.videoZoomFactor`) from `reportedCropFactor` (the baked total zoom reported to Dart
  /// in `FilmicCameraKey.cropFactor`), preventing `zoom²` double-zoom (`A4`).
  func setZoomRouting(softwareCropFactor: Double, reportedCropFactor: Double) {
    let clampedSoftware = Self.clampCropFactor(softwareCropFactor)
    let clampedReported = Self.clampCropFactor(reportedCropFactor)
    lock.lock()
    defer { lock.unlock() }
    self.softwareCropFactor = clampedSoftware
    self.reportedCropFactor = clampedReported
  }

  /// Software crop factor applied to incoming `CVPixelBuffer`s (`1.0` during Apple Log ISP zoom).
  var currentSoftwareCropFactor: Double {
    lock.lock()
    defer { lock.unlock() }
    return softwareCropFactor
  }

  var currentCropFactor: Double {
    lock.lock()
    defer { lock.unlock() }
    return reportedCropFactor
  }

  /// Stores hardware face bounds reported by `AVCaptureMetadataOutput` (iOS).
  func updateMetadataFaces(_ faces: [DetectedFaceWire]) {
    lock.lock()
    defer { lock.unlock() }
    hasMetadataFaceFeed = true
    detectedFaces = faces
  }

  /// Extracts optional `FilmicCameraKey.measuredFrameMs` reported by `EngineFrameStreamPump`
  /// on `pollPreviewFrame` method-channel arguments.
  static func extractMeasuredGradeMs(from arguments: Any?) -> Double? {
    guard let map = arguments as? [String: Any],
      let raw = map[FilmicCameraKey.measuredFrameMs] as? NSNumber,
      CFGetTypeID(raw) != CFBooleanGetTypeID()
    else {
      return nil
    }
    let value = raw.doubleValue
    return value.isFinite && value > 0.0 ? value : nil
  }

  /// `nil` until the first frame arrives and between camera frames (each
  /// converted frame is delivered once); conversion failures surface here.
  /// Any [measuredGradeMs] reported by Dart is recorded before checking
  /// `hasUndeliveredFrame` so empty 10 ms poll retries never drop latency samples.
  func latestChannelMap(measuredGradeMs: Double? = nil) throws -> [String: Any]? {
    lock.lock()
    defer { lock.unlock() }
    let pollNanos = DispatchTime.now().uptimeNanoseconds
    lastPolledNanos = pollNanos
    if let gradeMs = measuredGradeMs {
      adaptiveLadder.recordGradeTime(
        ms: gradeMs,
        at: pollNanos,
        ceilingScale: thermalResolutionScale
      )
    }
    if let failure = failure {
      throw FilmicCameraError.previewFailed(failure)
    }
    guard width > 0, height > 0, hasUndeliveredFrame else {
      return nil
    }
    hasUndeliveredFrame = false
    adaptiveLadder.recordDelivery(
      at: pollNanos,
      publishedAtNanos: publishedAtNanos,
      ceilingScale: thermalResolutionScale
    )
    let faceCrop = appliedSoftwareCropFactor
    let bakedCrop = appliedReportedCropFactor
    let croppedFaces: [[String: Any]] = detectedFaces.compactMap { face in
      let cx = Self.centerNormalized + (face.centerXNorm - Self.centerNormalized) * faceCrop
      let cy = Self.centerNormalized + (face.centerYNorm - Self.centerNormalized) * faceCrop
      guard cx >= 0.0, cx <= 1.0, cy >= 0.0, cy <= 1.0 else {
        return nil
      }
      let w = min(max(face.widthNorm * faceCrop, Self.minFaceExtentNorm), 1.0)
      let h = min(max(face.heightNorm * faceCrop, Self.minFaceExtentNorm), 1.0)
      return DetectedFaceWire(
        centerXNorm: cx,
        centerYNorm: cy,
        widthNorm: w,
        heightNorm: h,
        confidence: face.confidence
      ).channelMap
    }
    return [
      FilmicCameraKey.width: width,
      FilmicCameraKey.height: height,
      FilmicCameraKey.rgbBytes: Self.emptyRgbSentinel,
      FilmicCameraKey.cropFactor: bakedCrop,
      FilmicCameraKey.detectedFaces: croppedFaces,
    ]
  }

  /// Converts a camera frame into the back buffer and publishes it.
  ///
  /// Runs on the capture queue only. The BGRA conversion and Vision face
  /// detection happen outside `lock`, so `latestChannelMap` (main thread) never
  /// waits on them; the lock only guards the cheap swap and bookkeeping.
  func ingest(
    _ imageBuffer: CVImageBuffer?,
    mirrorHorizontal: Bool = false,
    isFrontCamera: Bool? = nil
  ) {
    lock.lock()
    let nowNanos = DispatchTime.now().uptimeNanoseconds
    guard let pixelBuffer = imageBuffer else {
      failure = "Preview sample buffer carries no image"
      lock.unlock()
      return
    }
    let ceilingScale = thermalResolutionScale
    if hasUndeliveredFrame {
      let sincePollSec =
        nowNanos >= lastPolledNanos
        ? Double(nowNanos &- lastPolledNanos) / Self.nanosPerSecond
        : 0.0
      let isOffscreenIdle = sincePollSec > Self.offscreenIdleThresholdSeconds
      let sinceUndeliveredSec =
        nowNanos >= undeliveredSinceNanos
        ? Double(nowNanos &- undeliveredSinceNanos) / Self.nanosPerSecond
        : 0.0
      adaptiveLadder.recordArrival(
        at: nowNanos,
        droppedWhileBusy: !isOffscreenIdle,
        isOffscreenIdle: isOffscreenIdle,
        ceilingScale: ceilingScale
      )
      if isOffscreenIdle || sinceUndeliveredSec < undeliveredFrameRefreshSeconds {
        lock.unlock()
        return
      }
    } else {
      adaptiveLadder.recordArrival(
        at: nowNanos,
        droppedWhileBusy: false,
        isOffscreenIdle: false,
        ceilingScale: ceilingScale
      )
    }
    frameCounter += 1
    let generation = configurationGeneration
    let baseMaxWidth = maxWidth
    let baseMaxHeight = maxHeight
    let localPreviewScale = min(ceilingScale, adaptiveLadder.currentScale)
    let activeSoftwareCrop = Self.clampCropFactor(softwareCropFactor)
    let activeReportedCrop = Self.clampCropFactor(reportedCropFactor)
    #if os(iOS)
      let runVision =
        !hasMetadataFaceFeed
        && (frameCounter % Self.visionFaceDetectionIntervalFrames == 1)
    #endif
    lock.unlock()

    let effectiveScale = Self.combinedPreviewScale(
      thermalScale: localPreviewScale,
      adaptiveScale: Double(FilmicRustBridge.livePreviewAdaptiveScale())
    )
    let (targetMaxWidth, targetMaxHeight) = Self.scaledDimensions(
      maxWidth: baseMaxWidth,
      maxHeight: baseMaxHeight,
      scale: effectiveScale
    )

    let converted = convert(
      pixelBuffer,
      maxWidth: targetMaxWidth,
      maxHeight: targetMaxHeight,
      cropFactor: activeSoftwareCrop,
      mirrorHorizontal: mirrorHorizontal)
    #if os(iOS)
      let mirrorVisionFaces = isFrontCamera ?? mirrorHorizontal
      let faces: [DetectedFaceWire]? =
        converted.error == nil && runVision
        ? Self.detectFacesWithVision(
          pixelBuffer: pixelBuffer,
          mirrorScreenSpace: mirrorVisionFaces
        )
        : nil
    #else
      let faces: [DetectedFaceWire]? = nil
    #endif

    lock.lock()
    defer { lock.unlock() }
    guard generation == configurationGeneration else {
      return  // The stream was reconfigured while converting: drop the frame.
    }
    if let error = converted.error {
      failure = error
      return
    }
    width = converted.width
    height = converted.height
    appliedSoftwareCropFactor = activeSoftwareCrop
    appliedReportedCropFactor = activeReportedCrop
    failure = nil
    hasUndeliveredFrame = true
    undeliveredSinceNanos = nowNanos
    publishedAtNanos = DispatchTime.now().uptimeNanoseconds
    if let faces = faces, !hasMetadataFaceFeed {
      detectedFaces = faces
    }
  }

  /// Fits, crops, rotates, Display-P3 → sRGB converts, and publishes `pixelBuffer` (capture queue
  /// only). The GPU resampler performs orientation, crop, color-space conversion, and filtered
  /// downscale; the Rust path then repacks BGRA into RGB.
  private func convert(
    _ pixelBuffer: CVPixelBuffer,
    maxWidth: Int,
    maxHeight: Int,
    cropFactor: Double,
    mirrorHorizontal: Bool
  ) -> (width: Int, height: Int, error: String?) {
    let sourceWidth = CVPixelBufferGetWidth(pixelBuffer)
    let sourceHeight = CVPixelBufferGetHeight(pixelBuffer)
    #if os(iOS)
      let sensorOrientationDegrees = FilmicPreviewResampler.rotatedSensorOrientationDegrees
    #else
      let sensorOrientationDegrees = FilmicPreviewResampler.uprightSensorOrientationDegrees
    #endif
    let (outWidth, outHeight) = FilmicRustBridge.fitDimensionsWithin(
      srcWidth: sourceWidth,
      srcHeight: sourceHeight,
      maxWidth: maxWidth,
      maxHeight: maxHeight,
      sensorOrientationDegrees: sensorOrientationDegrees
    )
    let startNanos = DispatchTime.now().uptimeNanoseconds
    let converted: (width: Int, height: Int, error: String?)
    let resampledBuffer = resampler.render(
      pixelBuffer, width: outWidth, height: outHeight,
      sensorOrientationDegrees: sensorOrientationDegrees, mirrorHorizontal: mirrorHorizontal,
      cropFactor: cropFactor)
    if let resampled = resampledBuffer {
      converted = repackRgb(
        from: resampled, width: outWidth, height: outHeight,
        sensorOrientationDegrees: FilmicPreviewResampler.uprightSensorOrientationDegrees,
        mirrorHorizontal: false, cropFactor: FilmicCaptureConstants.minCropFactor)
    } else {
      converted = repackRgb(
        from: pixelBuffer, width: outWidth, height: outHeight,
        sensorOrientationDegrees: sensorOrientationDegrees, mirrorHorizontal: mirrorHorizontal,
        cropFactor: cropFactor)
    }
    perf.record(
      nanos: DispatchTime.now().uptimeNanoseconds &- startNanos,
      resampled: resampledBuffer != nil,
      source: (sourceWidth, sourceHeight), output: (outWidth, outHeight))
    return converted
  }

  /// Zero-copy Rust BGRA → RGB conversion directly into Rust's shared preview buffer pool.
  private func repackRgb(
    from buffer: CVPixelBuffer,
    width: Int,
    height: Int,
    sensorOrientationDegrees: Int32,
    mirrorHorizontal: Bool,
    cropFactor: Double
  ) -> (width: Int, height: Int, error: String?) {
    CVPixelBufferLockBaseAddress(buffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(buffer) else {
      return (0, 0, "Preview pixel buffer has no base address")
    }
    let sourceWidth = CVPixelBufferGetWidth(buffer)
    let sourceHeight = CVPixelBufferGetHeight(buffer)
    let srcRowBytes = CVPixelBufferGetBytesPerRow(buffer)
    let srcByteCount = max(srcRowBytes * sourceHeight, CVPixelBufferGetDataSize(buffer))
    guard FilmicRustBridge.bgraToRgbAndPublishDirect(
      srcBase: base.assumingMemoryBound(to: UInt8.self),
      srcByteCount: srcByteCount,
      srcWidth: sourceWidth,
      srcHeight: sourceHeight,
      srcRowStride: srcRowBytes,
      targetWidth: width,
      targetHeight: height,
      sensorOrientationDegrees: sensorOrientationDegrees,
      mirrorHorizontal: mirrorHorizontal,
      cropFactor: cropFactor
    ) else {
      return (0, 0, "Rust BGRA preview conversion failed for \(sourceWidth)x\(sourceHeight)")
    }
    return (width, height, nil)
  }

  #if os(iOS)
    private static func detectFacesWithVision(
      pixelBuffer: CVPixelBuffer,
      mirrorScreenSpace: Bool
    ) -> [DetectedFaceWire] {
      let request = VNDetectFaceRectanglesRequest()
      let handler = VNImageRequestHandler(
        cvPixelBuffer: pixelBuffer,
        orientation: .right,
        options: [:]
      )
      do {
        try handler.perform([request])
      } catch {
        NSLog("PreviewFrameStore: Vision face detection failed: %@", error.localizedDescription)
        return []
      }
      guard let results = request.results, !results.isEmpty else {
        return []
      }
      return results.map { obs in
        let box = obs.boundingBox
        let rawMidX = Double(box.midX)
        let midX = mirrorScreenSpace ? (1.0 - rawMidX) : rawMidX
        let midY = 1.0 - Double(box.midY)
        let w = min(max(Double(box.width), minFaceExtentNorm), 1.0)
        let h = min(max(Double(box.height), minFaceExtentNorm), 1.0)
        let conf = obs.confidence > 0 ? Double(obs.confidence) : defaultVisionConfidence
        return DetectedFaceWire(
          centerXNorm: min(max(midX, 0.0), 1.0),
          centerYNorm: min(max(midY, 0.0), 1.0),
          widthNorm: w,
          heightNorm: h,
          confidence: min(max(conf, 0.0), 1.0)
        )
      }
    }
  #endif
}
