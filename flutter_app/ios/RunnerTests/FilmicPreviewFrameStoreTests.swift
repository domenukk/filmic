import CoreMedia
import CoreVideo
import XCTest

@testable import Runner

/// `PreviewFrameStore` hands each converted preview frame to the Dart pump at
/// most once, and does not convert new camera frames while a fresh converted
/// frame still waits to be read (but refreshes one that went stale).
final class FilmicPreviewFrameStoreTests: XCTestCase {
  private static let largeWidth = 64
  private static let largeHeight = 48
  private static let smallWidth = 32
  private static let smallHeight = 24
  /// Long enough that a test never sees an undelivered frame go stale.
  private static let neverStaleSeconds = 3_600.0
  /// Every undelivered frame is already stale.
  private static let alwaysStaleSeconds = 0.0
  private static let gray: (UInt8, UInt8, UInt8) = (128, 128, 128)

  private func frame(width: Int, height: Int) throws -> CVPixelBuffer {
    let buffer = try XCTUnwrap(PixelTestSupport.makeBuffer(width: width, height: height))
    PixelTestSupport.fill(buffer) { _, _ in Self.gray }
    return buffer
  }

  private func makeStore(refreshSeconds: Double) throws -> PreviewFrameStore {
    let store = PreviewFrameStore(undeliveredFrameRefreshSeconds: refreshSeconds)
    // Portrait output of the landscape sensor frames.
    try store.configure(maxWidth: Self.largeHeight, maxHeight: Self.largeWidth)
    return store
  }

  /// Output width of a delivered map (the frames differ in size).
  private func deliveredWidth(_ map: [String: Any]?) throws -> Int {
    try XCTUnwrap(map?[FilmicCameraKey.width] as? Int)
  }

  func testEachConvertedFrameIsDeliveredOnce() throws {
    let store = try makeStore(refreshSeconds: Self.neverStaleSeconds)
    XCTAssertNil(try store.latestChannelMap(), "nothing before the first frame")
    store.ingest(try frame(width: Self.largeWidth, height: Self.largeHeight))
    XCTAssertNotNil(try store.latestChannelMap())
    XCTAssertNil(try store.latestChannelMap(), "a frame is never delivered twice")
    store.ingest(try frame(width: Self.smallWidth, height: Self.smallHeight))
    XCTAssertEqual(try deliveredWidth(store.latestChannelMap()), Self.smallHeight)
  }

  func testFreshUndeliveredFrameIsNotReconverted() throws {
    let store = try makeStore(refreshSeconds: Self.neverStaleSeconds)
    store.ingest(try frame(width: Self.largeWidth, height: Self.largeHeight))
    // Not converted: the large frame was not read yet and is still fresh.
    store.ingest(try frame(width: Self.smallWidth, height: Self.smallHeight))
    XCTAssertEqual(try deliveredWidth(store.latestChannelMap()), Self.largeHeight)
    XCTAssertNil(try store.latestChannelMap())
  }

  func testStaleUndeliveredFrameIsReplaced() throws {
    let store = try makeStore(refreshSeconds: Self.alwaysStaleSeconds)
    store.ingest(try frame(width: Self.largeWidth, height: Self.largeHeight))
    store.ingest(try frame(width: Self.smallWidth, height: Self.smallHeight))
    XCTAssertEqual(try deliveredWidth(store.latestChannelMap()), Self.smallHeight)
  }

  func testReconfigureDropsTheUndeliveredFrame() throws {
    let store = try makeStore(refreshSeconds: Self.neverStaleSeconds)
    store.ingest(try frame(width: Self.largeWidth, height: Self.largeHeight))
    try store.configure(maxWidth: Self.largeHeight, maxHeight: Self.largeWidth)
    XCTAssertNil(try store.latestChannelMap(), "a restarted stream starts empty")
  }

  /// Smoke-checks `configure()`/`reset()` adaptive-scale reset wiring and verifies the thermal
  /// ceiling is preserved across restarts. The stepped-down -> 1.0 transition itself is exercised
  /// in Rust (`workload_priority::tests::c_abi_reset_live_preview_adaptive_scale`) because the
  /// Swift bridge does not expose a synthetic slow-frame injection hook.
  func testConfigureAndResetKeepNominalRustAdaptiveScaleAndPreserveThermalCeiling() throws {
    let store = try makeStore(refreshSeconds: Self.neverStaleSeconds)
    XCTAssertEqual(Double(FilmicRustBridge.livePreviewAdaptiveScale()), 1.0, accuracy: 1e-5)
    XCTAssertEqual(store.effectiveResolutionScale, 1.0, accuracy: 1e-5)

    store.setThermalResolutionScale(FilmicThermalPressureSnapshot.fairPreviewScale)
    try store.configure(maxWidth: Self.largeHeight, maxHeight: Self.largeWidth)
    XCTAssertEqual(Double(FilmicRustBridge.livePreviewAdaptiveScale()), 1.0, accuracy: 1e-5)
    XCTAssertEqual(
      store.effectiveResolutionScale,
      FilmicThermalPressureSnapshot.fairPreviewScale,
      accuracy: 1e-5
    )

    store.reset()
    XCTAssertEqual(Double(FilmicRustBridge.livePreviewAdaptiveScale()), 1.0, accuracy: 1e-5)
    XCTAssertEqual(
      store.effectiveResolutionScale,
      FilmicThermalPressureSnapshot.fairPreviewScale,
      accuracy: 1e-5
    )

    store.setThermalResolutionScale(FilmicThermalPressureSnapshot.nominalPreviewScale)
    XCTAssertEqual(store.effectiveResolutionScale, 1.0, accuracy: 1e-5)
  }

  func testThermalScaledDimensionsAndSnapshotThresholds() {
    let nominal = PreviewFrameStore.scaledDimensions(
      maxWidth: 720,
      maxHeight: 960,
      scale: FilmicThermalPressureSnapshot.nominalPreviewScale
    )
    XCTAssertEqual(nominal.width, 720)
    XCTAssertEqual(nominal.height, 960)

    let fair = PreviewFrameStore.scaledDimensions(
      maxWidth: 720,
      maxHeight: 960,
      scale: FilmicThermalPressureSnapshot.fairPreviewScale
    )
    XCTAssertEqual(fair.width, 576)
    XCTAssertEqual(fair.height, 768)

    let elevated = PreviewFrameStore.scaledDimensions(
      maxWidth: 720,
      maxHeight: 960,
      scale: FilmicThermalPressureSnapshot.elevatedPreviewScale
    )
    XCTAssertEqual(elevated.width, 480)
    XCTAssertEqual(elevated.height, 640)

    let floored = PreviewFrameStore.scaledDimensions(maxWidth: 300, maxHeight: 400, scale: 0.5)
    XCTAssertEqual(floored.width, 240)
    XCTAssertEqual(floored.height, 240)
    XCTAssertEqual(floored.width % 2, 0)
    XCTAssertEqual(floored.height % 2, 0)

    let nanScale = PreviewFrameStore.scaledDimensions(maxWidth: 720, maxHeight: 960, scale: .nan)
    XCTAssertEqual(nanScale.width, 720)
    XCTAssertEqual(nanScale.height, 960)

    let coolSnap = FilmicThermalPressureSnapshot(
      thermalState: "nominal",
      systemPressureLevel: "nominal",
      systemPressureFactors: []
    )
    XCTAssertEqual(coolSnap.effectivePreviewScale, FilmicThermalPressureSnapshot.nominalPreviewScale)
    XCTAssertFalse(coolSnap.shouldThrottlePreviewPasses)

    let fairSnap = FilmicThermalPressureSnapshot(
      thermalState: "nominal",
      systemPressureLevel: "fair",
      systemPressureFactors: ["systemTemperature"]
    )
    XCTAssertEqual(fairSnap.effectivePreviewScale, FilmicThermalPressureSnapshot.fairPreviewScale)
    XCTAssertTrue(fairSnap.shouldThrottlePreviewPasses)

    let seriousSnap = FilmicThermalPressureSnapshot(
      thermalState: "serious",
      systemPressureLevel: "fair",
      systemPressureFactors: ["systemTemperature"]
    )
    XCTAssertEqual(
      seriousSnap.effectivePreviewScale,
      FilmicThermalPressureSnapshot.elevatedPreviewScale
    )
    XCTAssertTrue(seriousSnap.shouldThrottlePreviewPasses)

    // Combined scale takes the stricter (smaller) of thermal and adaptive Rust scales.
    XCTAssertEqual(PreviewFrameStore.combinedPreviewScale(thermalScale: 1.0, adaptiveScale: 0.8), 0.8, accuracy: 1e-6)
    XCTAssertEqual(PreviewFrameStore.combinedPreviewScale(thermalScale: 0.75, adaptiveScale: 1.0), 0.75, accuracy: 1e-6)
    XCTAssertEqual(PreviewFrameStore.combinedPreviewScale(thermalScale: 0.75, adaptiveScale: 0.5), 0.5, accuracy: 1e-6)
    XCTAssertEqual(PreviewFrameStore.combinedPreviewScale(thermalScale: 1.0, adaptiveScale: .nan), 1.0, accuracy: 1e-6)
    XCTAssertEqual(PreviewFrameStore.combinedPreviewScale(thermalScale: 0.2, adaptiveScale: 0.9), 0.5, accuracy: 1e-6)
  }

  func testPhotoPreviewFrameRateFloorResolvesWithinFormatRanges() {
    // Standard 1..30 fps photo format resolves to [1/30s, 1/20s] (20..30 fps).
    let standard = [
      FilmicFrameRateRangeDescriptor(
        minFrameRate: 1.0,
        maxFrameRate: 30.0,
        minFrameDuration: CMTime(value: 1, timescale: 30),
        maxFrameDuration: CMTime(value: 1, timescale: 1)
      )
    ]
    let resolvedStd = ActiveCameraSession.resolvePhotoPreviewFrameDurations(ranges: standard)
    XCTAssertNotNil(resolvedStd)
    XCTAssertEqual(CMTimeGetSeconds(resolvedStd!.min), 1.0 / 30.0, accuracy: 1e-6)
    XCTAssertEqual(CMTimeGetSeconds(resolvedStd!.max), 1.0 / 20.0, accuracy: 1e-6)

    // 2..24 fps format clamps minDuration to 1/24s while keeping maxDuration at 1/20s.
    let cinema = [
      FilmicFrameRateRangeDescriptor(
        minFrameRate: 2.0,
        maxFrameRate: 24.0,
        minFrameDuration: CMTime(value: 1, timescale: 24),
        maxFrameDuration: CMTime(value: 1, timescale: 2)
      )
    ]
    let resolvedCinema = ActiveCameraSession.resolvePhotoPreviewFrameDurations(ranges: cinema)
    XCTAssertNotNil(resolvedCinema)
    XCTAssertEqual(CMTimeGetSeconds(resolvedCinema!.min), 1.0 / 24.0, accuracy: 1e-6)
    XCTAssertEqual(CMTimeGetSeconds(resolvedCinema!.max), 1.0 / 20.0, accuracy: 1e-6)

    // 3..60 fps format still caps photo preview at 30 fps (1/30s) with 20 fps floor (1/20s).
    let highFps = [
      FilmicFrameRateRangeDescriptor(
        minFrameRate: 3.0,
        maxFrameRate: 60.0,
        minFrameDuration: CMTime(value: 1, timescale: 60),
        maxFrameDuration: CMTime(value: 1, timescale: 3)
      )
    ]
    let resolvedHigh = ActiveCameraSession.resolvePhotoPreviewFrameDurations(ranges: highFps)
    XCTAssertNotNil(resolvedHigh)
    XCTAssertEqual(CMTimeGetSeconds(resolvedHigh!.min), 1.0 / 30.0, accuracy: 1e-6)
    XCTAssertEqual(CMTimeGetSeconds(resolvedHigh!.max), 1.0 / 20.0, accuracy: 1e-6)

    // Slow format capped at 15 fps cannot sustain 20 fps -> returns nil (leaves .invalid).
    let slowOnly = [
      FilmicFrameRateRangeDescriptor(
        minFrameRate: 1.0,
        maxFrameRate: 15.0,
        minFrameDuration: CMTime(value: 1, timescale: 15),
        maxFrameDuration: CMTime(value: 1, timescale: 1)
      )
    ]
    XCTAssertNil(ActiveCameraSession.resolvePhotoPreviewFrameDurations(ranges: slowOnly))
  }

  private func advanceFrames(
    _ ladder: inout PreviewAdaptiveResolutionLadder,
    nowNanos: inout UInt64,
    count: Int,
    stepMs: UInt64,
    deliveryDelayMs: UInt64 = 4,
    ceilingScale: Double = FilmicThermalPressureSnapshot.nominalPreviewScale,
    droppedWhileBusy: Bool = false,
    gradeMs: ((Int) -> Double?)? = nil
  ) {
    let ms: UInt64 = 1_000_000
    for idx in 0..<count {
      ladder.recordArrival(
        at: nowNanos,
        droppedWhileBusy: droppedWhileBusy,
        isOffscreenIdle: false,
        ceilingScale: ceilingScale
      )
      ladder.recordDelivery(
        at: nowNanos + deliveryDelayMs * ms,
        publishedAtNanos: nowNanos,
        ceilingScale: ceilingScale
      )
      if let measured = gradeMs?(idx) {
        ladder.recordGradeTime(
          ms: measured,
          at: nowNanos + (deliveryDelayMs + 4) * ms,
          ceilingScale: ceilingScale
        )
      }
      nowNanos += stepMs * ms
    }
  }

  func testAdaptiveResolutionLadderStepsDownFromFairThermalAndIgnoresDarkRoomSlowAe() {
    var ladder = PreviewAdaptiveResolutionLadder()
    var nowNanos: UInt64 = 1_000_000_000
    let fairCeiling = FilmicThermalPressureSnapshot.fairPreviewScale

    // 1. Dark-room 15 fps camera cadence with 0 drops and fast 13 ms grading never downscales.
    advanceFrames(
      &ladder,
      nowNanos: &nowNanos,
      count: 45,
      stepMs: 67,
      deliveryDelayMs: 6,
      gradeMs: { _ in 13.0 }
    )
    XCTAssertEqual(ladder.currentScale, 1.0, accuracy: 0.0001)

    // 2. Warm `fair` thermal (0.8 ceiling) with decoupled 10 ms polling (`droppedWhileBusy: false`)
    //    while Rust grading takes 34.5 ms: steps straight below 0.8 to 2/3 after 2 slow windows.
    advanceFrames(
      &ladder,
      nowNanos: &nowNanos,
      count: 64,
      stepMs: 35,
      ceilingScale: fairCeiling,
      gradeMs: { _ in 34.5 }
    )
    XCTAssertEqual(
      ladder.currentScale,
      FilmicThermalPressureSnapshot.elevatedPreviewScale,
      accuracy: 0.0001
    )

    // 3. Sustained smooth headroom (14 ms <= 18 ms across 5+ windows) recovers capped at `0.8`,
    //    and once headroom saturates at `0.8`, cooling to `1.0` climbs back on the very next window.
    advanceFrames(
      &ladder,
      nowNanos: &nowNanos,
      count: 220,
      stepMs: 33,
      ceilingScale: fairCeiling,
      gradeMs: { _ in 14.0 }
    )
    XCTAssertEqual(ladder.currentScale, fairCeiling, accuracy: 0.0001)
    advanceFrames(
      &ladder,
      nowNanos: &nowNanos,
      count: 35,
      stepMs: 33,
      ceilingScale: 1.0,
      gradeMs: { _ in 14.0 }
    )
    XCTAssertEqual(ladder.currentScale, 1.0, accuracy: 0.0001)
  }

  func testAdaptiveResolutionLadderHandlesSevereAndExtremeStallsAndSparseResume() {
    var ladder = PreviewAdaptiveResolutionLadder()
    var nowNanos: UInt64 = 1_000_000_000

    // Severe ~11 fps slowdown (90 ms/frame, 10-11 samples/s) steps down across rungs.
    advanceFrames(
      &ladder,
      nowNanos: &nowNanos,
      count: 190,
      stepMs: 33,
      gradeMs: { idx in idx % 3 == 0 ? 90.0 : nil }
    )
    XCTAssertEqual(ladder.currentScale, 0.5, accuracy: 0.0001)

    // Sparse post-resume fast samples (< minGradeSamplesPerWindow) must NOT upshift via queue wait.
    for _ in 0..<6 {
      advanceFrames(
        &ladder,
        nowNanos: &nowNanos,
        count: 31,
        stepMs: 33,
        gradeMs: { idx in idx < 2 ? 12.0 : nil }
      )
    }
    XCTAssertEqual(ladder.currentScale, 0.5, accuracy: 0.0001)

    // Extreme 300 ms/frame (~3.3 fps, only 3 samples/s) and clamped 650 ms/frame stalls both downshift.
    var extremeLadder = PreviewAdaptiveResolutionLadder()
    var t: UInt64 = 1_000_000_000
    advanceFrames(
      &extremeLadder,
      nowNanos: &t,
      count: 68,
      stepMs: 33,
      gradeMs: { idx in idx % 10 == 0 ? 300.0 : nil }
    )
    XCTAssertEqual(extremeLadder.currentScale, 0.8, accuracy: 0.0001)
    advanceFrames(
      &extremeLadder,
      nowNanos: &t,
      count: 68,
      stepMs: 33,
      gradeMs: { idx in idx % 20 == 0 ? 650.0 : nil }
    )
    XCTAssertEqual(extremeLadder.currentScale, 2.0 / 3.0, accuracy: 0.0001)

    // Single cold shader compile window (800 ms) followed by smooth frames never downshifts.
    var coldLadder = PreviewAdaptiveResolutionLadder()
    var ct: UInt64 = 1_000_000_000
    advanceFrames(
      &coldLadder,
      nowNanos: &ct,
      count: 32,
      stepMs: 33,
      gradeMs: { idx in idx == 0 ? 800.0 : nil }
    )
    advanceFrames(
      &coldLadder,
      nowNanos: &ct,
      count: 35,
      stepMs: 33,
      gradeMs: { _ in 12.0 }
    )
    XCTAssertEqual(coldLadder.currentScale, 1.0, accuracy: 0.0001)
  }

  func testAdaptiveResolutionLadderResetsAcrossIdleGapsAndThermalTransitions() {
    var ladder = PreviewAdaptiveResolutionLadder()
    var nowNanos: UInt64 = 1_000_000_000

    // 1 slow window at 1.0, then a 10 s background gap: stale slow streak is discarded.
    advanceFrames(&ladder, nowNanos: &nowNanos, count: 32, stepMs: 35, gradeMs: { _ in 35.0 })
    nowNanos += 10_000_000_000
    advanceFrames(&ladder, nowNanos: &nowNanos, count: 32, stepMs: 35, gradeMs: { _ in 35.0 })
    XCTAssertEqual(ladder.currentScale, 1.0, accuracy: 0.0001)

    // Thermal drop resets transient slow streak so 1.0-scale samples cannot double-downshift 0.8 -> 2/3.
    ladder.resetTransientWindow(preserveHeadroomStreak: false)
    advanceFrames(
      &ladder,
      nowNanos: &nowNanos,
      count: 32,
      stepMs: 35,
      ceilingScale: FilmicThermalPressureSnapshot.fairPreviewScale,
      gradeMs: { _ in 35.0 }
    )
    XCTAssertEqual(ladder.currentScale, 1.0, accuracy: 0.0001)

    // `extractMeasuredGradeMs` parses positive finite values and rejects invalid/Bool entries.
    XCTAssertEqual(
      PreviewFrameStore.extractMeasuredGradeMs(from: [FilmicCameraKey.measuredFrameMs: 34.25]) ?? 0,
      34.25,
      accuracy: 0.0001
    )
    XCTAssertNil(PreviewFrameStore.extractMeasuredGradeMs(from: [FilmicCameraKey.measuredFrameMs: 0]))
    XCTAssertNil(
      PreviewFrameStore.extractMeasuredGradeMs(from: [FilmicCameraKey.measuredFrameMs: true])
    )
    XCTAssertNil(PreviewFrameStore.extractMeasuredGradeMs(from: nil))
  }
}

/// `FilmicSensorLimitShortfallTracker` reports a shortfall only once the
/// sensor's exposure has stood still below its target.
final class FilmicSensorLimitShortfallTrackerTests: XCTestCase {
  private static let peggedExposureNs = 66_570_000
  private static let peggedIso = 12_096
  private static let underTargetEv = -1.5
  private static let accuracy = 1e-9

  private func feed(
    _ tracker: inout FilmicSensorLimitShortfallTracker, frames: Int, offsetEv: Double,
    iso: Int = FilmicSensorLimitShortfallTrackerTests.peggedIso
  ) -> Double {
    var last = 0.0
    for _ in 0..<frames {
      last = tracker.update(
        exposureTimeNs: Self.peggedExposureNs, iso: iso, targetOffsetEv: offsetEv)
    }
    return last
  }

  func testReportsShortfallOnlyAfterExposureStandsStillBelowTarget() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let settled = FilmicSensorLimitShortfallTracker.settledFrameCount
    // The first frame only records the exposure; the next `settled - 1` still wait.
    XCTAssertEqual(feed(&tracker, frames: settled, offsetEv: Self.underTargetEv), 0.0)
    XCTAssertEqual(
      feed(&tracker, frames: 1, offsetEv: Self.underTargetEv), -Self.underTargetEv,
      accuracy: Self.accuracy)
  }

  func testOnTargetOrMovingExposureReportsNothing() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    XCTAssertEqual(feed(&tracker, frames: many, offsetEv: 0.0), 0.0)
    XCTAssertEqual(
      feed(&tracker, frames: many, offsetEv: -FilmicSensorLimitShortfallTracker.offsetDeadbandEv),
      0.0)
    // Auto exposure still moving: ISO changes every frame.
    var moving = FilmicSensorLimitShortfallTracker()
    var last = 0.0
    for step in 0..<many {
      last = moving.update(
        exposureTimeNs: Self.peggedExposureNs, iso: Self.peggedIso / (step + 2),
        targetOffsetEv: Self.underTargetEv)
    }
    XCTAssertEqual(last, 0.0)
  }

  func testExposureChangeAndResetClearTheShortfall() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    XCTAssertGreaterThan(feed(&tracker, frames: many, offsetEv: Self.underTargetEv), 0.0)
    XCTAssertEqual(
      feed(&tracker, frames: 1, offsetEv: Self.underTargetEv, iso: Self.peggedIso / 2), 0.0)
    XCTAssertGreaterThan(
      feed(&tracker, frames: many, offsetEv: Self.underTargetEv, iso: Self.peggedIso / 2), 0.0)
    tracker.reset()
    XCTAssertEqual(feed(&tracker, frames: 1, offsetEv: Self.underTargetEv), 0.0)
    XCTAssertEqual(
      tracker.update(exposureTimeNs: nil, iso: nil, targetOffsetEv: Self.underTargetEv), 0.0)
  }

  func testHeldExposureReportsWhatACompensationChangeCouldNotDeliver() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    // Running auto exposure, on target at EV 0, then the exposure is held.
    XCTAssertEqual(feed(&tracker, frames: many, offsetEv: 0.0), 0.0)
    func held(_ biasEv: Double, iso: Int = Self.peggedIso, frames: Int) -> Double {
      var last = 0.0
      for _ in 0..<frames {
        last = tracker.update(
          exposureTimeNs: Self.peggedExposureNs, iso: iso, targetOffsetEv: 0.0,
          isExposureHeld: true, biasEv: biasEv)
      }
      return last
    }
    XCTAssertEqual(held(0.0, frames: many), 0.0)
    // +1 EV asked, the sensor does not move: nothing at first, then the full stop.
    XCTAssertEqual(held(1.0, frames: 1), 0.0)
    XCTAssertEqual(held(1.0, frames: many), 1.0, accuracy: Self.accuracy)
    // The sensor delivers the stop after all (ISO doubles): no shortfall.
    XCTAssertEqual(held(1.0, iso: Self.peggedIso * 2, frames: many), 0.0)
    // Back to EV 0 with the sensor back where it was: nothing.
    XCTAssertEqual(held(0.0, frames: many), 0.0)
  }

  func testHoldKeepsTheShortfallItStartedWith() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    XCTAssertEqual(
      feed(&tracker, frames: many, offsetEv: Self.underTargetEv), -Self.underTargetEv,
      accuracy: Self.accuracy)
    let held = tracker.update(
      exposureTimeNs: Self.peggedExposureNs, iso: Self.peggedIso, targetOffsetEv: 0.0,
      isExposureHeld: true, biasEv: 0.0)
    XCTAssertEqual(held, -Self.underTargetEv, accuracy: Self.accuracy)
  }

  func testShortfallIsCapped() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    XCTAssertEqual(
      feed(&tracker, frames: many, offsetEv: -FilmicSensorLimitShortfallTracker.maxShortfallEv * 2),
      FilmicSensorLimitShortfallTracker.maxShortfallEv, accuracy: Self.accuracy)
  }

  func testTapHoldWaitsForInitialMeteringSlewBeforeLatchingBaseline() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    let midSlewIso = 9_600  // ~0.33 EV below peggedIso (12,096)

    // User swiped -1 -> 0 EV and tapped to focus while sensor was still at ISO 9,600.
    tracker.notifyNewExposureHold()
    for iso in [midSlewIso, 10_800, Self.peggedIso] {
      XCTAssertEqual(
        tracker.update(
          exposureTimeNs: Self.peggedExposureNs,
          iso: iso,
          targetOffsetEv: 0.0,
          isExposureHeld: true,
          isAdjustingExposure: true,
          biasEv: 0.0
        ),
        0.0
      )
    }
    // Single-shot `.autoExpose` settles at peggedIso / 0 EV.
    XCTAssertEqual(
      tracker.update(
        exposureTimeNs: Self.peggedExposureNs,
        iso: Self.peggedIso,
        targetOffsetEv: 0.0,
        isExposureHeld: true,
        isAdjustingExposure: false,
        biasEv: 0.0
      ),
      0.0
    )
    // Subsequent +1.0 EV swipe delivers the full 1.00 EV (never 0.67 EV), even if
    // `isAdjustingExposure` briefly pulses true on the first bias-change frame.
    var last = 0.0
    for idx in 0..<many {
      last = tracker.update(
        exposureTimeNs: Self.peggedExposureNs,
        iso: Self.peggedIso,
        targetOffsetEv: 0.0,
        isExposureHeld: true,
        isAdjustingExposure: idx == 0,
        biasEv: 1.0
      )
    }
    XCTAssertEqual(last, 1.0, accuracy: Self.accuracy)
  }

  func testDarkToBrightTapClearsPriorShortfallAndRetapUsesFreshBiasAndEpoch() {
    var tracker = FilmicSensorLimitShortfallTracker()
    let many = FilmicSensorLimitShortfallTracker.settledFrameCount * 2
    let brightIso = 100

    // 1. Continuous AE in dark room at +1.0 EV latches 1.5 EV running shortfall.
    var darkShortfall = 0.0
    for _ in 0..<many {
      darkShortfall = tracker.update(
        exposureTimeNs: Self.peggedExposureNs,
        iso: Self.peggedIso,
        targetOffsetEv: Self.underTargetEv,
        isExposureHeld: false,
        biasEv: 1.0
      )
    }
    XCTAssertEqual(darkShortfall, -Self.underTargetEv, accuracy: Self.accuracy)

    // 2. Tap on bright subject (ISO 100, targetOffset 0.0): epoch blocks pre-KVO frames,
    //    and settling at ISO 100 reports 0.0 EV (never carries stale 1.5 EV dark shortfall).
    let epoch1 = tracker.beginTapMetering()
    XCTAssertEqual(
      tracker.update(
        exposureTimeNs: Self.peggedExposureNs,
        iso: Self.peggedIso,
        targetOffsetEv: 0.0,
        isExposureHeld: true,
        isAdjustingExposure: false,
        biasEv: 1.0
      ),
      0.0
    )
    tracker.finishTapMetering(epoch: epoch1)
    var brightShortfall = 0.0
    for _ in 0..<many {
      brightShortfall = tracker.update(
        exposureTimeNs: Self.peggedExposureNs,
        iso: brightIso,
        targetOffsetEv: 0.0,
        isExposureHeld: true,
        isAdjustingExposure: false,
        biasEv: 1.0
      )
    }
    XCTAssertEqual(brightShortfall, 0.0)

    // 3. Re-tap while held after changing bias (-1.0 -> tap A -> +1.0 -> tap B same luminance
    //    with `isAdjustingExposure == false`): latches fresh +1.0 bias, never stale -1.0.
    tracker.reset()
    _ = tracker.update(
      exposureTimeNs: Self.peggedExposureNs,
      iso: brightIso,
      targetOffsetEv: 0.0,
      isExposureHeld: false,
      biasEv: -1.0
    )
    tracker.notifyNewExposureHold()
    _ = tracker.update(
      exposureTimeNs: Self.peggedExposureNs,
      iso: brightIso,
      targetOffsetEv: 0.0,
      isExposureHeld: true,
      biasEv: -1.0
    )
    // User swipes bias to +1.0 while held, then taps point B at same brightness.
    _ = tracker.update(
      exposureTimeNs: Self.peggedExposureNs,
      iso: brightIso * 4,
      targetOffsetEv: 0.0,
      isExposureHeld: true,
      biasEv: 1.0
    )
    let epoch2 = tracker.beginTapMetering()
    tracker.finishTapMetering(epoch: epoch2)
    var retapShortfall = 0.0
    for _ in 0..<many {
      retapShortfall = tracker.update(
        exposureTimeNs: Self.peggedExposureNs,
        iso: brightIso * 4,
        targetOffsetEv: 0.0,
        isExposureHeld: true,
        isAdjustingExposure: false,
        biasEv: 1.0
      )
    }
    XCTAssertEqual(retapShortfall, 0.0)
  }
}
