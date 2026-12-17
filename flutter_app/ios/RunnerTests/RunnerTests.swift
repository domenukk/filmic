import AVFoundation
import CoreMedia
import Flutter
import UIKit
import XCTest

@testable import Runner

/// Camera Control overlay layout (`FilmicCameraControlsConfig`) and Dart video-stabilization
/// wire names (`FilmicVideoStabilizationWire`).
class RunnerTests: XCTestCase {

  private func makeControls(
    zoomMin: Double = 0.5,
    zoomMax: Double = 25.0,
    zoomStops: [Double] = [0.5, 1.0, 5.0],
    zoomValue: Double = 1.0,
    evValue: Double = 0.0,
    filmStockNames: [String] = ["Standard", "Chrome"],
    filmStockIndex: Int = 0
  ) -> FilmicCameraControlsConfig {
    FilmicCameraControlsConfig(
      zoomMin: zoomMin,
      zoomMax: zoomMax,
      zoomStops: zoomStops,
      zoomValue: zoomValue,
      evMin: -3.0,
      evMax: 3.0,
      evValue: evValue,
      filmStockNames: filmStockNames,
      filmStockIndex: filmStockIndex
    )
  }

  func testZoomSliderValuesAreSortedEvenInRatioSpaceAndContainEveryLensStop() {
    let values = makeControls().zoomSliderValues
    XCTAssertEqual(values.first ?? 0.0, 0.5, accuracy: 1e-6)
    XCTAssertEqual(values.last ?? 0.0, 25.0, accuracy: 1e-5)
    XCTAssertEqual(values, values.sorted())
    for stop: Float in [0.5, 1.0, 2.0, 5.0] {
      XCTAssertTrue(
        values.contains { abs($0 - stop) < 1e-5 }, "missing exact zoom value \(stop)")
    }
    // Neighbouring detents never differ by more than 1.5 slider steps or less than half one.
    let step = 1.0 / FilmicCameraControlConstants.zoomStepsPerDoubling
    for (lower, upper) in zip(values, values.dropFirst()) {
      let ratio = log2(Double(upper) / Double(lower))
      XCTAssertGreaterThanOrEqual(ratio, step * 0.5 - 1e-6)
      XCTAssertLessThanOrEqual(ratio, step * 1.5 + 1e-6)
    }
  }

  func testZoomSliderValuesRejectDegenerateRangesAndIgnoreOutOfRangeStops() {
    XCTAssertTrue(makeControls(zoomMin: 1.0, zoomMax: 1.0).zoomSliderValues.isEmpty)
    XCTAssertTrue(makeControls(zoomMin: 0.0, zoomMax: 4.0).zoomSliderValues.isEmpty)
    XCTAssertTrue(makeControls(zoomMin: .nan, zoomMax: 4.0).zoomSliderValues.isEmpty)
    let values = makeControls(zoomMin: 1.0, zoomMax: 4.0, zoomStops: [0.5, 1.0, 9.0])
      .zoomSliderValues
    XCTAssertEqual(values.first ?? 0.0, 1.0, accuracy: 1e-6)
    XCTAssertEqual(values.last ?? 0.0, 4.0, accuracy: 1e-6)
  }

  func testNearestZoomValueSnapsInRatioSpaceAndExposureSnapsToThirdStops() {
    let values = makeControls().zoomSliderValues
    XCTAssertEqual(
      FilmicCameraControlsConfig.nearestZoomValue(to: 5.02, in: values) ?? 0.0, 5.0,
      accuracy: 1e-5)
    XCTAssertEqual(
      FilmicCameraControlsConfig.nearestZoomValue(to: 0.1, in: values) ?? 0.0, 0.5,
      accuracy: 1e-6)
    XCTAssertEqual(
      FilmicCameraControlsConfig.nearestZoomValue(to: 900.0, in: values) ?? 0.0, 25.0,
      accuracy: 1e-5)
    XCTAssertEqual(
      FilmicCameraControlsConfig.nearestZoomValue(to: .nan, in: values), values.first)
    XCTAssertNil(FilmicCameraControlsConfig.nearestZoomValue(to: 1.0, in: []))

    XCTAssertEqual(makeControls(evValue: 0.3).snappedEvValue, 1.0 / 3.0, accuracy: 1e-6)
    XCTAssertEqual(makeControls(evValue: -1.7).snappedEvValue, -5.0 / 3.0, accuracy: 1e-6)
    XCTAssertEqual(makeControls(evValue: 9.0).snappedEvValue, 3.0, accuracy: 1e-6)
  }

  func testSameLayoutIgnoresCurrentValuesButNotRangesOrFilmTitles() {
    let base = makeControls()
    XCTAssertTrue(
      base.hasSameLayout(as: makeControls(zoomValue: 3.0, evValue: 1.0, filmStockIndex: 1)))
    XCTAssertFalse(base.hasSameLayout(as: makeControls(zoomMax: 10.0)))
    XCTAssertFalse(base.hasSameLayout(as: makeControls(zoomStops: [0.5, 1.0])))
    XCTAssertFalse(base.hasSameLayout(as: makeControls(filmStockNames: ["Standard"])))
  }

  func testDartStabilizationNamesMapWithoutUnrequestedElectronicCrop() {
    // Dart sends `VideoStabilizationMode.name`: optical stabilization must not turn on
    // electronic stabilization (which crops the frame when a recording starts).
    XCTAssertEqual(
      FilmicVideoStabilizationWire(wireOrDefault: "optical", fallback: .standard), .off)
    XCTAssertEqual(
      FilmicVideoStabilizationWire(wireOrDefault: "off", fallback: .standard), .off)
    XCTAssertEqual(
      FilmicVideoStabilizationWire(wireOrDefault: "electronic", fallback: .off), .standard)
    XCTAssertEqual(
      FilmicVideoStabilizationWire(wireOrDefault: "cinematic", fallback: .off), .cinematic)
    XCTAssertEqual(
      FilmicVideoStabilizationWire(wireOrDefault: nil, fallback: .standard), .standard)
    XCTAssertEqual(
      FilmicVideoStabilizationWire(wireOrDefault: "unknown", fallback: .auto), .auto)
  }

  func testShutterAngleResolutionHonorsAutoVsExplicitExposureNsAnd25pPal() {
    let autoConfig = FilmicSdrVideoConfig(targetFps: 25, lock180ShutterAngle: false)
    XCTAssertNil(autoConfig.resolvedLockedShutterDuration(clampedFps: 25))

    let lock180Pal = FilmicSdrVideoConfig(targetFps: 25, lock180ShutterAngle: true)
    let pal180 = lock180Pal.resolvedLockedShutterDuration(clampedFps: 25)
    XCTAssertNotNil(pal180)
    XCTAssertEqual(CMTimeGetSeconds(pal180 ?? .zero), 1.0 / 50.0, accuracy: 1e-6)

    let explicit90At24 = FilmicSdrVideoConfig(
      targetFps: 24,
      lock180ShutterAngle: false,
      lockedExposureTimeNs: 10_416_667
    )
    let dur90 = explicit90At24.resolvedLockedShutterDuration(clampedFps: 24)
    XCTAssertNotNil(dur90)
    XCTAssertEqual(CMTimeGetSeconds(dur90 ?? .zero), 0.010416667, accuracy: 1e-6)
  }

  func testVideoLocationMetadataIso6709AndRecipeStockFallback() throws {
    let zurich = FilmicVideoLocationMetadata(
      latitudeDeg: 47.3769,
      longitudeDeg: 8.5417,
      altitudeM: 408.2
    )
    XCTAssertEqual(zurich?.iso6709String, "+47.3769+008.5417+408.2/")

    let southWest = FilmicVideoLocationMetadata(
      latitudeDeg: -33.8688,
      longitudeDeg: -151.2093,
      altitudeM: .nan
    )
    XCTAssertEqual(southWest?.iso6709String, "-33.8688-151.2093/")

    let negZero = FilmicVideoLocationMetadata(latitudeDeg: -0.0, longitudeDeg: -0.0)
    XCTAssertEqual(negZero?.iso6709String, "+00.0000+000.0000/")

    XCTAssertNil(FilmicVideoLocationMetadata(latitudeDeg: nil, longitudeDeg: 8.0))
    XCTAssertNil(FilmicVideoLocationMetadata(latitudeDeg: 90.1, longitudeDeg: 8.0))
    XCTAssertNil(FilmicVideoLocationMetadata(latitudeDeg: 47.0, longitudeDeg: -180.1))
    XCTAssertNil(FilmicVideoLocationMetadata(latitudeDeg: .infinity, longitudeDeg: 8.0))

    let injectedEmpty = FilmicRecipeStockFallback.ensureFilmStock("{}", stockId: "golden200")
    let parsedEmpty =
      try XCTUnwrap(JSONSerialization.jsonObject(with: Data(injectedEmpty.utf8)) as? [String: Any])
    XCTAssertEqual(parsedEmpty["film_stock"] as? String, "Golden200")

    let injectedNull = FilmicRecipeStockFallback.ensureFilmStock(
      "{\"film_stock\":null,\"contrast\":1.1}",
      stockId: "chrome64"
    )
    let parsedNull =
      try XCTUnwrap(JSONSerialization.jsonObject(with: Data(injectedNull.utf8)) as? [String: Any])
    XCTAssertEqual(parsedNull["film_stock"] as? String, "Chrome64")

    let injectedTungsten = FilmicRecipeStockFallback.ensureFilmStock("{}", stockId: "tungsten800T")
    let parsedTungsten =
      try XCTUnwrap(
        JSONSerialization.jsonObject(with: Data(injectedTungsten.utf8)) as? [String: Any]
      )
    XCTAssertEqual(parsedTungsten["film_stock"] as? String, "Tungsten800T")

    let explicitJson = "{\"film_stock\":\"Tungsten800T\"}"
    XCTAssertEqual(
      FilmicRecipeStockFallback.ensureFilmStock(explicitJson, stockId: "golden200"),
      explicitJson
    )
    XCTAssertNil(
      FilmicRecipeStockFallback.resolveFallbackStockName(
        recipeJson: explicitJson,
        stockId: "golden200"
      )
    )
    XCTAssertEqual(
      FilmicRecipeStockFallback.resolveFallbackStockName(
        recipeJson: "{}",
        stockId: "streetNeg"
      ),
      "StreetNeg"
    )
  }

  func testVideoTimelineRangeClampingInvalidGuardrailsAndSpeedPtsScaling() {
    let ts: CMTimeScale = 600
    let eps = 1e-4
    let untrimmed = FilmicVideoTimelineRange.resolve(assetDurationSeconds: 10.0)
    XCTAssertFalse(untrimmed.hasTrim)
    XCTAssertNil(untrimmed.readerTimeRange)
    XCTAssertTrue(untrimmed.preservesAudioPassthrough)
    XCTAssertEqual(untrimmed.playbackSpeed, 1.0, accuracy: eps)
    XCTAssertEqual(untrimmed.trimmedDurationSeconds, 10.0, accuracy: eps)

    let trimmed = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 8.0,
      trimStartMs: 2_000,
      trimEndMs: 6_000,
      playbackSpeed: 1.0
    )
    XCTAssertTrue(trimmed.hasTrim)
    XCTAssertTrue(trimmed.preservesAudioPassthrough)
    XCTAssertEqual(trimmed.startSeconds, 2.0, accuracy: eps)
    XCTAssertEqual(trimmed.endSeconds, 6.0, accuracy: eps)
    XCTAssertEqual(trimmed.trimmedDurationSeconds, 4.0, accuracy: eps)
    XCTAssertNotNil(trimmed.readerTimeRange)
    XCTAssertEqual(
      CMTimeGetSeconds(
        trimmed.scaledPresentationTime(for: CMTime(seconds: 2.0, preferredTimescale: ts))),
      0.0,
      accuracy: eps
    )
    XCTAssertEqual(
      CMTimeGetSeconds(
        trimmed.scaledPresentationTime(for: CMTime(seconds: 4.0, preferredTimescale: ts))),
      2.0,
      accuracy: eps
    )
    XCTAssertEqual(
      trimmed.progressFraction(for: CMTime(seconds: 2.0, preferredTimescale: ts)),
      0.0,
      accuracy: eps
    )
    XCTAssertEqual(
      trimmed.progressFraction(for: CMTime(seconds: 4.0, preferredTimescale: ts)),
      0.5,
      accuracy: eps
    )
    XCTAssertEqual(
      trimmed.progressFraction(for: CMTime(seconds: 9.0, preferredTimescale: ts)),
      FilmicVideoTimelineRange.maxInFlightProgress,
      accuracy: eps
    )
    XCTAssertEqual(trimmed.rustFrameIndex(forTrimmedOutputOrdinal: 0), 0)
    XCTAssertEqual(trimmed.rustFrameIndex(forTrimmedOutputOrdinal: 47), 47)

    // Speed retiming across 0.5×, 1.0×, 1.5×, 2.0× and audio pass-through gating.
    let speedCases: [(Double, Double, Bool)] = [
      (0.5, 4.0, false),
      (1.0, 2.0, true),
      (1.5, 2.0 / 1.5, false),
      (2.0, 1.0, false),
    ]
    for (speed, expectedMidPts, expectedAudio) in speedCases {
      let range = FilmicVideoTimelineRange.resolve(
        assetDurationSeconds: 6.0,
        trimStartMs: 1_000,
        trimEndMs: 5_000,
        playbackSpeed: speed
      )
      XCTAssertEqual(range.preservesAudioPassthrough, expectedAudio)
      let startOut = range.scaledPresentationTime(
        for: CMTime(seconds: 1.0, preferredTimescale: ts))
      let midOut = range.scaledPresentationTime(
        for: CMTime(seconds: 3.0, preferredTimescale: ts),
        previousOutputPts: startOut
      )
      XCTAssertEqual(CMTimeGetSeconds(startOut), 0.0, accuracy: eps)
      XCTAssertEqual(CMTimeGetSeconds(midOut), expectedMidPts, accuracy: eps)
    }

    // Invalid, inverted, out-of-range, and NaN/infinity guardrails.
    let inverted = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 5.0,
      trimStartMs: 3_000,
      trimEndMs: 1_500,
      playbackSpeed: .nan
    )
    XCTAssertEqual(inverted.startSeconds, 3.0, accuracy: eps)
    XCTAssertEqual(inverted.endSeconds, 5.0, accuracy: eps)
    XCTAssertEqual(inverted.playbackSpeed, 1.0, accuracy: eps)
    XCTAssertTrue(inverted.preservesAudioPassthrough)

    let clampedLow = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 4.0,
      trimStartMs: -500,
      trimEndMs: 99_000,
      playbackSpeed: 0.05
    )
    XCTAssertFalse(clampedLow.hasTrim)
    XCTAssertEqual(clampedLow.playbackSpeed, FilmicVideoTimelineRange.minPlaybackSpeed, accuracy: eps)
    let clampedHigh = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: .infinity,
      playbackSpeed: 12.0
    )
    XCTAssertEqual(
      clampedHigh.playbackSpeed, FilmicVideoTimelineRange.maxPlaybackSpeed, accuracy: eps)
  }

  func testVideoTimelineEnvelopeParsingAndKeyframeJsonPreservation() throws {
    let envelopeJson = """
      {
        "film_stock": "Golden200",
        "horizon_roll_deg": 3.5,
        "video_total_frames": 90,
        "video_trim_start_ms": 1000,
        "video_trim_end_ms": 4000,
        "video_source_duration_ms": 6000,
        "video_playback_speed": 1.5,
        "video_grade_keyframes": [
          {"time_fraction": 0.0, "stock_id": "Golden200", "crop_zoom": 1.0, "recipe": {"horizon_roll_deg": 0.0}},
          {"time_fraction": 1.0, "stock_id": "Chrome64", "crop_zoom": 1.6, "pan_x": 0.25, "recipe": {"horizon_roll_deg": 3.5}}
        ]
      }
      """
    let resolved = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 6.0,
      recipeJson: envelopeJson
    )
    XCTAssertTrue(resolved.hasTrim)
    XCTAssertEqual(resolved.startSeconds, 1.0, accuracy: 1e-4)
    XCTAssertEqual(resolved.endSeconds, 4.0, accuracy: 1e-4)
    XCTAssertEqual(resolved.playbackSpeed, 1.5, accuracy: 1e-4)
    XCTAssertFalse(resolved.preservesAudioPassthrough)

    // Merging explicit channel trim/speed preserves all keyframe & perspective entries intact.
    let keyframesOnly = """
      {
        "film_stock": "Golden200",
        "video_grade_keyframes": [
          {"time_fraction": 0.0, "stock_id": "Golden200", "crop_zoom": 1.0, "recipe": {"horizon_roll_deg": -2.0}},
          {"time_fraction": 1.0, "stock_id": "Golden200", "crop_zoom": 1.5, "recipe": {"horizon_roll_deg": 4.0}}
        ]
      }
      """
    let explicitRange = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 5.0,
      trimStartMs: 500,
      trimEndMs: 3_500,
      playbackSpeed: 2.0,
      recipeJson: keyframesOnly
    )
    let merged = explicitRange.mergedRecipeJson(keyframesOnly, nominalFps: 30.0)
    let parsed = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(merged.utf8)) as? [String: Any]
    )
    XCTAssertEqual((parsed["video_trim_start_ms"] as? NSNumber)?.int64Value, 500)
    XCTAssertEqual((parsed["video_trim_end_ms"] as? NSNumber)?.int64Value, 3_500)
    XCTAssertEqual((parsed["video_source_duration_ms"] as? NSNumber)?.int64Value, 5_000)
    XCTAssertEqual((parsed["video_total_frames"] as? NSNumber)?.intValue, 90)
    XCTAssertEqual((parsed["video_playback_speed"] as? NSNumber)?.doubleValue ?? 0.0, 2.0, accuracy: 1e-4)
    let keyframes = try XCTUnwrap(parsed["video_grade_keyframes"] as? [[String: Any]])
    XCTAssertEqual(keyframes.count, 2)
    XCTAssertEqual((keyframes[1]["crop_zoom"] as? NSNumber)?.doubleValue ?? 0.0, 1.5, accuracy: 1e-4)

    // Explicit override precedence over stale envelope trim/speed + video_total_frames (10s @ 30fps).
    let staleEnvelope = """
      {
        "film_stock": "Golden200",
        "video_total_frames": 300,
        "video_trim_start_ms": 1000,
        "video_trim_end_ms": 9000,
        "video_source_duration_ms": 10000,
        "video_playback_speed": 1.5
      }
      """
    let overridden = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 10.0,
      trimStartMs: 2_000,
      trimEndMs: 6_000,
      playbackSpeed: 0.5,
      recipeJson: staleEnvelope
    )
    let overriddenJson = overridden.mergedRecipeJson(staleEnvelope, nominalFps: 30.0)
    let overriddenObj = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(overriddenJson.utf8)) as? [String: Any]
    )
    XCTAssertEqual((overriddenObj["video_trim_start_ms"] as? NSNumber)?.int64Value, 2_000)
    XCTAssertEqual((overriddenObj["video_trim_end_ms"] as? NSNumber)?.int64Value, 6_000)
    XCTAssertEqual((overriddenObj["video_source_duration_ms"] as? NSNumber)?.int64Value, 10_000)
    XCTAssertEqual((overriddenObj["video_total_frames"] as? NSNumber)?.intValue, 120)
    XCTAssertEqual(
      (overriddenObj["video_playback_speed"] as? NSNumber)?.doubleValue ?? 0.0, 0.5, accuracy: 1e-5)

    // Explicit reset to untrimmed 1.0× clears stale keys and updates total frames to full 300.
    let cleared = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 10.0,
      trimStartMs: 0,
      trimEndMs: 10_000,
      playbackSpeed: 1.0,
      recipeJson: overriddenJson
    )
    let clearedObj = try XCTUnwrap(
      JSONSerialization.jsonObject(
        with: Data(cleared.mergedRecipeJson(overriddenJson, nominalFps: 30.0).utf8)
      ) as? [String: Any]
    )
    XCTAssertNil(clearedObj["video_trim_start_ms"])
    XCTAssertNil(clearedObj["video_trim_end_ms"])
    XCTAssertNil(clearedObj["video_playback_speed"])
    XCTAssertEqual((clearedObj["video_total_frames"] as? NSNumber)?.intValue, 300)

    // Without explicit trim override, encodeVideoDevelopRecipeJson's exact frame count stays intact.
    let exactFrameJson =
      "{\"video_total_frames\":93,\"video_trim_start_ms\":1000,\"video_trim_end_ms\":4000,\"video_source_duration_ms\":6000}"
    let untouched = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 6.0, recipeJson: exactFrameJson
    ).mergedRecipeJson(exactFrameJson, nominalFps: 30.0)
    let untouchedObj = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(untouched.utf8)) as? [String: Any]
    )
    XCTAssertEqual((untouchedObj["video_total_frames"] as? NSNumber)?.intValue, 93)

    // 0.005 audio-passthrough speed tolerance & out-of-range finite Double (1e25) Int64 guard.
    XCTAssertEqual(FilmicVideoTimelineRange.audioPassthroughSpeedTolerance, 0.005, accuracy: 1e-9)
    XCTAssertTrue(
      FilmicVideoTimelineRange.resolve(assetDurationSeconds: 4.0, playbackSpeed: 1.004)
        .preservesAudioPassthrough
    )
    XCTAssertFalse(
      FilmicVideoTimelineRange.resolve(assetDurationSeconds: 4.0, playbackSpeed: 1.006)
        .preservesAudioPassthrough
    )
    XCTAssertEqual(FilmicVideoTimelineRange.clampedInt64(from: 1e25), Int64.max)
    XCTAssertEqual(FilmicVideoTimelineRange.clampedInt64(from: -1e25), Int64.min)
    let hugeJson =
      "{\"video_trim_start_ms\":-1e25,\"video_trim_end_ms\":1e25,\"video_playback_speed\":1e25}"
    let hugeResolved = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 5.0,
      recipeJson: hugeJson
    )
    XCTAssertEqual(hugeResolved.startSeconds, 0.0, accuracy: 1e-6)
    XCTAssertEqual(hugeResolved.endSeconds, 5.0, accuracy: 1e-6)
    XCTAssertEqual(
      hugeResolved.playbackSpeed, FilmicVideoTimelineRange.maxPlaybackSpeed, accuracy: 1e-6)
  }

  func testPreferredTransformD4TagsWireNameAndPreservesDisplayGeometry() throws {
    let eps = 1e-6
    let w = 1920
    let h = 1080
    let px = 0.40
    let py = -0.60
    let roll = 8.0
    let pitch = 0.35
    let yaw = -0.25

    let cases: [(FilmicImageOrientation, String?)] = [
      (.init(mirrored: false, turns: .deg0), nil),
      (.init(mirrored: false, turns: .deg90), "r90"),
      (.init(mirrored: false, turns: .deg180), "r180"),
      (.init(mirrored: false, turns: .deg270), "r270"),
      (.init(mirrored: true, turns: .deg0), "flip_r0"),
      (.init(mirrored: true, turns: .deg90), "flip_r90"),
      (.init(mirrored: true, turns: .deg180), "flip_r180"),
      (.init(mirrored: true, turns: .deg270), "flip_r270"),
    ]

    let payload = """
      {
        "video_crop_zoom": 1.5,
        "video_pan_x": \(px),
        "video_pan_y": \(py),
        "horizon_roll_deg": \(roll),
        "keystone_pitch": \(pitch),
        "keystone_yaw": \(yaw),
        "video_grade_keyframes": [
          {"time_fraction": 0.0, "crop_zoom": 1.4, "pan_x": 0.0, "pan_y": -1.0, "recipe": {"horizon_roll_deg": \(roll), "keystone_pitch": \(pitch)}},
          {"time_fraction": 1.0, "crop_zoom": 1.8, "pan_x": \(px), "pan_y": \(py), "recipe": {"keystone_yaw": \(yaw)}}
        ]
      }
      """
    let timeline = FilmicVideoTimelineRange.resolve(assetDurationSeconds: 4.0, recipeJson: payload)

    for (orientation, expectedWire) in cases {
      let transform = FilmicRecordingGeometry.trackTransform(for: orientation, width: w, height: h)
      XCTAssertEqual(FilmicVideoTimelineRange.trackTransformWireName(for: transform), expectedWire)
      let merged = timeline.mergedRecipeJson(payload, nominalFps: 30.0, trackTransform: transform)
      if expectedWire == nil {
        XCTAssertEqual(merged, payload)
        continue
      }
      let obj = try XCTUnwrap(
        JSONSerialization.jsonObject(with: Data(merged.utf8)) as? [String: Any]
      )
      XCTAssertEqual(obj["video_track_transform"] as? String, expectedWire)
      // Display-space pan, horizon, keystone, and keyframes remain unmodified for Rust SSOT.
      XCTAssertEqual((obj["video_pan_x"] as? NSNumber)?.doubleValue ?? .nan, px, accuracy: eps)
      XCTAssertEqual((obj["video_pan_y"] as? NSNumber)?.doubleValue ?? .nan, py, accuracy: eps)
      XCTAssertEqual(
        (obj["horizon_roll_deg"] as? NSNumber)?.doubleValue ?? .nan, roll, accuracy: eps)
      XCTAssertEqual(
        (obj["keystone_pitch"] as? NSNumber)?.doubleValue ?? .nan, pitch, accuracy: eps)
      XCTAssertEqual((obj["keystone_yaw"] as? NSNumber)?.doubleValue ?? .nan, yaw, accuracy: eps)
      let kfs = try XCTUnwrap(obj["video_grade_keyframes"] as? [[String: Any]])
      XCTAssertEqual(kfs.count, 2)
      let kf0Recipe = try XCTUnwrap(kfs[0]["recipe"] as? [String: Any])
      let kf1Recipe = try XCTUnwrap(kfs[1]["recipe"] as? [String: Any])
      XCTAssertEqual((kfs[0]["pan_y"] as? NSNumber)?.doubleValue ?? .nan, -1.0, accuracy: eps)
      XCTAssertEqual(
        (kf0Recipe["horizon_roll_deg"] as? NSNumber)?.doubleValue ?? .nan, roll, accuracy: eps)
      XCTAssertEqual(
        (kf0Recipe["keystone_pitch"] as? NSNumber)?.doubleValue ?? .nan, pitch, accuracy: eps)
      XCTAssertEqual((kfs[1]["pan_x"] as? NSNumber)?.doubleValue ?? .nan, px, accuracy: eps)
      XCTAssertEqual((kfs[1]["pan_y"] as? NSNumber)?.doubleValue ?? .nan, py, accuracy: eps)
      XCTAssertEqual(
        (kf1Recipe["keystone_yaw"] as? NSNumber)?.doubleValue ?? .nan, yaw, accuracy: eps)
    }

    // Floating-point trig residue tolerance (`CGAffineTransform(rotationAngle: ±π/2)`) & non-D4 nil.
    XCTAssertEqual(
      FilmicVideoTimelineRange.trackTransformWireName(
        for: CGAffineTransform(rotationAngle: .pi / 2.0)),
      "r90"
    )
    XCTAssertEqual(
      FilmicVideoTimelineRange.trackTransformWireName(
        for: CGAffineTransform(rotationAngle: -.pi / 2.0)),
      "r270"
    )
    XCTAssertNil(
      FilmicVideoTimelineRange.trackTransformWireName(
        for: CGAffineTransform(rotationAngle: .pi / 4.0))
    )

    // Passing `.identity` clears a stale `video_track_transform` without touching recipe fields.
    let staleTagged = timeline.mergedRecipeJson(
      payload, nominalFps: 30.0, trackTransform: CGAffineTransform(rotationAngle: .pi / 2.0))
    let cleared = timeline.mergedRecipeJson(
      staleTagged, nominalFps: 30.0, trackTransform: .identity)
    let clearedObj = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(cleared.utf8)) as? [String: Any]
    )
    XCTAssertNil(clearedObj["video_track_transform"])
    XCTAssertEqual((clearedObj["video_pan_x"] as? NSNumber)?.doubleValue ?? .nan, px, accuracy: eps)
  }

  func testVideoDeveloperPreservesLocationAndCreationDateMetadata() {
    let isoLocation = "+47.3769+008.5417+408.2/"
    let creationIso = "2026-12-03T02:00:00Z"

    let locItem = AVMutableMetadataItem()
    locItem.identifier = .commonIdentifierLocation
    locItem.value = isoLocation as NSString

    let dateItem = AVMutableMetadataItem()
    dateItem.identifier = .commonIdentifierCreationDate
    dateItem.value = creationIso as NSString

    let movItems = FilmicVideoDeveloper.preservedWriterMetadata(
      fromItems: [locItem, dateItem], outputFileType: .mov)
    XCTAssertEqual(movItems.count, 2)
    XCTAssertEqual(movItems[0].identifier, .quickTimeMetadataLocationISO6709)
    XCTAssertEqual(movItems[0].stringValue, isoLocation)
    XCTAssertEqual(movItems[1].identifier, .commonIdentifierCreationDate)
    XCTAssertEqual(movItems[1].stringValue, creationIso)

    let mp4Items = FilmicVideoDeveloper.preservedWriterMetadata(
      fromItems: [locItem, dateItem], outputFileType: .mp4)
    XCTAssertEqual(mp4Items.count, 2)
    XCTAssertEqual(mp4Items[0].identifier, .quickTimeUserDataLocationISO6709)
    XCTAssertEqual(mp4Items[0].stringValue, isoLocation)
    XCTAssertEqual(mp4Items[1].identifier, .commonIdentifierCreationDate)
    XCTAssertEqual(mp4Items[1].stringValue, creationIso)
  }

  func testVideoRecorderOptionalArgumentParsingRejectsMalformedTypes() throws {
    let badArgs = try FilmicChannelArgs(
      [
        FilmicCameraArg.orientationDegrees: "portrait",
        FilmicCameraArg.record10BitLog: "yes",
        FilmicCameraArg.logSource: 42,
      ],
      method: .startVideoRecording
    )
    XCTAssertThrowsError(try badArgs.optionalInt(FilmicCameraArg.orientationDegrees))
    XCTAssertThrowsError(try badArgs.optionalBool(FilmicCameraArg.record10BitLog))
    XCTAssertThrowsError(try badArgs.optionalString(FilmicCameraArg.logSource))
  }

  func testEnumeratePhysicalSpecsCalibratesUnopenedLensesFromFullPhotoFormat() throws {
    FilmicCameraDevices.invalidateCachedSpecs()
    let specs = FilmicCameraDevices.enumeratePhysicalSpecs(
      facing: .back,
      fallbackDimensions: CMVideoDimensions(width: 4032, height: 3024)
    )
    if specs.isEmpty {
      throw XCTSkip("No physical cameras available on this host (Simulator)")
    }
    for spec in specs {
      let aspect = Double(max(spec.pixelWidth, spec.pixelHeight))
        / Double(max(1, min(spec.pixelWidth, spec.pixelHeight)))
      let sensorAspect = max(spec.sensorWidthMm, spec.sensorHeightMm)
        / max(0.001, min(spec.sensorWidthMm, spec.sensorHeightMm))
      print(
        "CALIBRATED_SPEC id=\(spec.cameraId) facing=\(spec.lensFacing.rawValue) "
          + "equiv=\(spec.equivalentFocalMm)mm focal=\(String(format: "%.3f", spec.focalLengthMm))mm "
          + "sensor=\(String(format: "%.2fx%.2f", spec.sensorWidthMm, spec.sensorHeightMm))mm "
          + "px=\(spec.pixelWidth)x\(spec.pixelHeight) f/\(spec.apertureFNumber ?? 0)"
      )
      XCTAssertGreaterThanOrEqual(
        spec.pixelWidth * spec.pixelHeight,
        4_000_000,
        "Unopened lens \(spec.cameraId) must calibrate from its full photo format, not 1080p video"
      )
      XCTAssertLessThan(
        aspect,
        1.55,
        "Unopened lens \(spec.cameraId) must report native still-photo aspect (expected ~4:3), got \(spec.pixelWidth)x\(spec.pixelHeight)"
      )
      XCTAssertEqual(
        sensorAspect,
        aspect,
        accuracy: 0.05,
        "Sensor physical aspect ratio must match calibrated photo format aspect for \(spec.cameraId)"
      )
      let (resolvedDev, resolvedFacing) = try FilmicCameraDevices.findById(spec.cameraId)
      XCTAssertEqual(resolvedDev.uniqueID, spec.cameraId)
      XCTAssertEqual(resolvedFacing, spec.lensFacing)
    }

    let thermalWire = FilmicThermalTelemetryMonitor.wireThermalState(
      ProcessInfo.processInfo.thermalState
    )
    print("CALIBRATED_THERMAL state=\(thermalWire)")

    // When camera permission is granted on a physical device, verify that each
    // camera's actual `sessionPreset = .photo` activeFormat matches our cold
    // `stillPhotoCalibrationFormat` equivalent focal length so pinch/stop
    // handoffs have zero FoV jump when a lens is opened for the first time.
    if AVCaptureDevice.authorizationStatus(for: .video) == .authorized {
      let probeSession = AVCaptureSession()
      probeSession.sessionPreset = .photo
      for spec in specs {
        let (dev, _) = try FilmicCameraDevices.findById(spec.cameraId)
        let input = try AVCaptureDeviceInput(device: dev)
        probeSession.beginConfiguration()
        for existing in probeSession.inputs {
          probeSession.removeInput(existing)
        }
        guard probeSession.canAddInput(input) else {
          probeSession.commitConfiguration()
          continue
        }
        probeSession.addInput(input)
        probeSession.commitConfiguration()
        let liveDims = ConfiguredPhotoSession.bestDimensions(
          for: dev.activeFormat,
          fallback: CMVideoDimensions(width: 4032, height: 3024)
        )
        let liveEquiv = try XCTUnwrap(
          FilmicCameraDevices.calibratedEquivalentFocalMm(
            for: dev,
            activeDimensions: liveDims
          )
        )
        let rawFov = Double(dev.activeFormat.videoFieldOfView)
        let corrFov = Double(dev.activeFormat.geometricDistortionCorrectedVideoFieldOfView)
        print(
          "LIVE_PHOTO_PARITY id=\(spec.cameraId) cold=\(spec.equivalentFocalMm)mm "
            + "live=\(liveEquiv)mm dims=\(liveDims.width)x\(liveDims.height) "
            + "rawFov=\(String(format: "%.2f", rawFov)) corrFov=\(String(format: "%.2f", corrFov))"
        )
        XCTAssertEqual(
          spec.equivalentFocalMm,
          liveEquiv,
          accuracy: 0.2,
          "Cold stillPhotoCalibrationFormat must match live .photo activeFormat for \(spec.cameraId)"
        )
        XCTAssertEqual(spec.pixelWidth, Int(liveDims.width))
        XCTAssertEqual(spec.pixelHeight, Int(liveDims.height))
      }
      probeSession.beginConfiguration()
      for existing in probeSession.inputs {
        probeSession.removeInput(existing)
      }
      probeSession.commitConfiguration()
    }
  }
}
