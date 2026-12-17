import AVFoundation
import Cocoa
import CoreMedia
import CoreVideo
import FlutterMacOS
import VideoToolbox
import XCTest

@testable import Filmic

final class RunnerTests: XCTestCase {
  func testChannelNamesMatchCanonicalContracts() {
    XCTAssertEqual(FilmicCameraChannel.methods, "co.dmnk.filmic.camera/hardware_camera")
    XCTAssertEqual(FilmicCameraChannel.control, "co.dmnk.filmic.camera/control")
    XCTAssertEqual(FilmicCameraChannel.orientation, "co.dmnk.filmic.camera/orientation")
    XCTAssertEqual(FilmicCameraChannel.telemetry, "co.dmnk.filmic.camera/telemetry")
    XCTAssertEqual(FilmicCameraChannel.share, "co.dmnk.filmic/camera")
    XCTAssertEqual(FilmicCameraChannel.externalImport, "co.dmnk.filmic/external_import")
  }

  func testMetalPreviewTextureKeepsGradedCapabilityGateFalseUntilShaderWired() {
    if #available(macOS 10.15, *) {
      XCTAssertFalse(FilmicMetalPreviewTexture.supportsGradedFilmSimOutput)
      let texture = FilmicMetalPreviewTexture()
      XCTAssertNil(texture.register(with: nil))
      XCTAssertNil(texture.textureId)
      XCTAssertFalse(texture.isRegistered)
    }
  }

  func testExternalImportStagesDeepLinksAndSupportedFiles() throws {
    let base = FileManager.default.temporaryDirectory.appendingPathComponent(
      "filmic_macos_import_tests_\(UUID().uuidString)",
      isDirectory: true
    )
    let stagingDir = base.appendingPathComponent("incoming_imports", isDirectory: true)
    let sourceDir = base.appendingPathComponent("src", isDirectory: true)
    try FileManager.default.createDirectory(at: sourceDir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: base) }

    let plugin = FilmicExternalImportPlugin(stagingDirectoryOverride: stagingDir)
    let link = try XCTUnwrap(URL(string: "filmic://recipe?json=%7B%22filmStock%22%3A%22Standard%22%7D"))
    let cr2 = sourceDir.appendingPathComponent("sample.cr2")
    let rawBytes = Data([0x49, 0x49, 0x2A, 0x00, 0x10, 0x00, 0x43, 0x52])
    try rawBytes.write(to: cr2)
    let rejected = sourceDir.appendingPathComponent("notes.txt")
    try Data("ignore".utf8).write(to: rejected)

    XCTAssertEqual(plugin.enqueue(urls: [link, cr2, rejected]), 2)
    let drained = plugin.drainPendingPayloads(markDartReady: false)
    XCTAssertEqual(drained.count, 2)
    XCTAssertTrue(
      drained[0][FilmicExternalImportContract.keyFileName]?.hasSuffix(".filmic") == true
    )
    XCTAssertEqual(drained[1][FilmicExternalImportContract.keyFileName], "sample.cr2")
    XCTAssertTrue(plugin.drainPendingPayloads(markDartReady: false).isEmpty)
  }

  func testSamplePixelBufferLumaYMatchesRec709() throws {
    guard #available(macOS 10.15, *) else { return }
    XCTAssertNil(MacCameraSession.samplePixelBufferLumaY(nil))

    let width = 32
    let height = 32
    var pixelBuffer: CVPixelBuffer?
    let attrs: [String: Any] = [
      kCVPixelBufferCGImageCompatibilityKey as String: true,
      kCVPixelBufferCGBitmapContextCompatibilityKey as String: true,
    ]
    let status = CVPixelBufferCreate(
      kCFAllocatorDefault,
      width,
      height,
      kCVPixelFormatType_32BGRA,
      attrs as CFDictionary,
      &pixelBuffer
    )
    XCTAssertEqual(status, kCVReturnSuccess)
    let buf = try XCTUnwrap(pixelBuffer)

    CVPixelBufferLockBaseAddress(buf, [])
    let bytesPerRow = CVPixelBufferGetBytesPerRow(buf)
    let ptr = try XCTUnwrap(CVPixelBufferGetBaseAddress(buf)).assumingMemoryBound(to: UInt8.self)
    for y in 0..<height {
      for x in 0..<width {
        let off = y * bytesPerRow + x * 4
        ptr[off] = 100      // B
        ptr[off + 1] = 150  // G
        ptr[off + 2] = 200  // R
        ptr[off + 3] = 255  // A
      }
    }
    CVPixelBufferUnlockBaseAddress(buf, [])

    let luma = try XCTUnwrap(MacCameraSession.samplePixelBufferLumaY(buf))
    let expected = 0.2126 * 200.0 + 0.7152 * 150.0 + 0.0722 * 100.0
    XCTAssertEqual(luma, expected, accuracy: 0.5)
  }

  func testSanitizeFilenameBlocksTraversal() {
    XCTAssertEqual(
      FilmicExternalImportPlugin.sanitizeFilename("../../bad/file.dng"),
      "file.dng"
    )
    XCTAssertEqual(
      FilmicExternalImportPlugin.sanitizeFilename(".dotfile.cube"),
      "dotfile.cube"
    )
    XCTAssertEqual(FilmicCameraArg.audioInputMode, "audioInputMode")
    XCTAssertEqual(FilmicShareArg.displayNames, "displayNames")
    XCTAssertEqual(FilmicCameraKey.maxVideoFps, "maxVideoFps")
    XCTAssertEqual(FilmicCameraKey.supportsOpticalStabilization, "supportsOpticalStabilization")
    XCTAssertEqual(FilmicCameraKey.supportsVideoStabilization, "supportsVideoStabilization")
  }

  func testInfoPlistDeclaresAlternateHandlerDocumentTypesAndImportedUtis() {
    guard
      let docTypes = Bundle.main.object(forInfoDictionaryKey: "CFBundleDocumentTypes")
        as? [[String: Any]]
    else {
      XCTFail("Expected CFBundleDocumentTypes in macOS Info.plist")
      return
    }
    XCTAssertFalse(docTypes.isEmpty)
    var contentTypes = Set<String>()
    for entry in docTypes {
      XCTAssertEqual(entry["LSHandlerRank"] as? String, "Alternate")
      if let items = entry["LSItemContentTypes"] as? [String] {
        contentTypes.formUnion(items)
      }
    }
    for requiredUti in [
      "public.camera-raw-image",
      "com.adobe.raw-image",
      "com.canon.cr2-raw-image",
      "com.nikon.raw-image",
      "com.sony.arw-raw-image",
      "com.olympus.raw-image",
      "com.panasonic.rw2-raw-image",
      "public.jpeg",
      "public.png",
      "public.heic",
      "public.tiff",
      "org.webmproject.webp",
      "co.dmnk.filmic.recipe-document",
      "co.dmnk.filmic.cube-lut",
    ] {
      XCTAssertTrue(contentTypes.contains(requiredUti), "Missing UTI \(requiredUti)")
    }
  }

  func testMacVideoRecordingControlsAudioConfigAndXmpSidecarCleanup() throws {
    guard #available(macOS 10.15, *) else { return }
    let autoControls = FilmicMacVideoRecordingControls(
      targetFps: 25,
      exposureTimeNs: nil,
      lock180ShutterAngle: false
    )
    XCTAssertEqual(autoControls.targetFps, 25)
    XCTAssertNil(autoControls.lockedExposureTimeNs)

    let pal180Controls = FilmicMacVideoRecordingControls(
      targetFps: 25,
      exposureTimeNs: nil,
      lock180ShutterAngle: true
    )
    XCTAssertEqual(pal180Controls.lockedExposureTimeNs, 20_000_000)

    let explicit90Controls = FilmicMacVideoRecordingControls(
      targetFps: 24,
      exposureTimeNs: 10_416_667,
      lock180ShutterAngle: false
    )
    XCTAssertEqual(explicit90Controls.lockedExposureTimeNs, 10_416_667)

    let stdAudio = FilmicMacVideoRecorder.resolveAudioConfig(audioInputModeWire: nil)
    XCTAssertEqual(stdAudio.mode, .standard)
    XCTAssertFalse(stdAudio.useUncompressedPcmCapture)
    let rawAudio = FilmicMacVideoRecorder.resolveAudioConfig(audioInputModeWire: "unprocessed")
    XCTAssertEqual(rawAudio.mode, .unprocessed)
    XCTAssertTrue(rawAudio.useUncompressedPcmCapture)
    XCTAssertGreaterThan(rawAudio.aacBitRate, stdAudio.aacBitRate)

    let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent(
      "filmic_macos_xmp_cleanup_\(UUID().uuidString)",
      isDirectory: true
    )
    try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: tmpDir) }
    let movUrl = tmpDir.appendingPathComponent("failed_clip.mov")
    let xmpUrl = tmpDir.appendingPathComponent("failed_clip.xmp")
    try Data([0x00, 0x01]).write(to: movUrl)
    try Data("<x:xmpmeta/>".utf8).write(to: xmpUrl)
    XCTAssertTrue(FileManager.default.fileExists(atPath: movUrl.path))
    XCTAssertTrue(FileManager.default.fileExists(atPath: xmpUrl.path))

    FilmicMacVideoRecorder.removeRecordingArtifacts(videoUrl: movUrl, xmpSidecarUrl: xmpUrl)
    XCTAssertFalse(FileManager.default.fileExists(atPath: movUrl.path))
    XCTAssertFalse(FileManager.default.fileExists(atPath: xmpUrl.path))
  }

  func testMacVideoTrackTransformLocationAndStockFallback() {
    XCTAssertEqual(
      FilmicMacVideoRecorder.videoTrackTransform(
        orientationDegrees: 0, width: 1920, height: 1080),
      .identity
    )
    XCTAssertEqual(
      FilmicMacVideoRecorder.videoTrackTransform(
        orientationDegrees: 90, width: 1920, height: 1080),
      CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: 1080, ty: 0)
    )
    XCTAssertEqual(
      FilmicMacVideoRecorder.videoTrackTransform(
        orientationDegrees: 180, width: 1920, height: 1080),
      CGAffineTransform(a: -1, b: 0, c: 0, d: -1, tx: 1920, ty: 1080)
    )
    XCTAssertEqual(
      FilmicMacVideoRecorder.videoTrackTransform(
        orientationDegrees: 270, width: 1920, height: 1080),
      CGAffineTransform(a: 0, b: -1, c: 1, d: 0, tx: 0, ty: 1920)
    )
    XCTAssertEqual(FilmicMacVideoRecorder.normalizeQuarterTurnDegrees(-90), 270)
    XCTAssertEqual(FilmicMacVideoRecorder.normalizeQuarterTurnDegrees(450), 90)

    let loc = FilmicVideoLocationMetadata(latitudeDeg: 47.3769, longitudeDeg: 8.5417)
    XCTAssertEqual(loc?.iso6709String, "+47.3769+008.5417/")
    let negSmall = FilmicVideoLocationMetadata(
      latitudeDeg: -4.05, longitudeDeg: -8.005, altitudeM: 408.5)
    XCTAssertEqual(negSmall?.iso6709String, "-04.0500-008.0050+408.5/")
    let zeroLoc = FilmicVideoLocationMetadata(latitudeDeg: -0.0, longitudeDeg: 0.0)
    XCTAssertEqual(zeroLoc?.iso6709String, "+00.0000+000.0000/")
    let carryLoc = FilmicVideoLocationMetadata(latitudeDeg: 9.99999, longitudeDeg: 99.99999)
    XCTAssertEqual(carryLoc?.iso6709String, "+10.0000+100.0000/")
    let allTwelveStocks: [(String, String)] = [
      ("standard", "Standard"),
      ("nostalgicSun", "NostalgicSun"),
      ("golden200", "Golden200"),
      ("streetNeg", "StreetNeg"),
      ("vivid400", "Vivid400"),
      ("chrome64", "Chrome64"),
      ("sundayMorning", "SundayMorning"),
      ("tungsten800T", "Tungsten800T"),
      ("compactCcd", "CompactCcd"),
      ("ironAndSilver", "IronAndSilver"),
      ("classicBw", "ClassicBw"),
      ("fadedNewsprint", "FadedNewsprint"),
    ]
    for (camel, pascal) in allTwelveStocks {
      XCTAssertEqual(FilmicRecipeStockFallback.normalizeToPascalCase(camel), pascal)
    }
    let fallback = FilmicRecipeStockFallback.ensureFilmStock(
      "{\"recipe\":{\"film_stock\":null}}",
      stockId: "streetNeg"
    )
    XCTAssertTrue(fallback.contains("\"StreetNeg\""))
    XCTAssertEqual(
      FilmicRecipeStockFallback.resolveFallbackStockName(
        recipeJson: "{}",
        stockId: "tungsten800T"
      ),
      "Tungsten800T"
    )
    XCTAssertNil(
      FilmicRecipeStockFallback.resolveFallbackStockName(
        recipeJson: "{\"film_stock\":\"Golden200\"}",
        stockId: "streetNeg"
      )
    )
  }

  func testMacVideoTimelineRangeTrimSpeedPtsAudioGateAndKeyframeEnvelope() throws {
    let ts: CMTimeScale = 600
    let eps = 1e-4
    XCTAssertEqual(
      FilmicVideoTimelineRange.audioPassthroughSpeedTolerance,
      0.005,
      accuracy: 1e-9
    )

    // Clamping, invalid/inverted/NaN guardrails, and audio pass-through gating.
    let invertedNan = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 6.0,
      trimStartMs: 2_500,
      trimEndMs: 1_000,
      playbackSpeed: .nan
    )
    XCTAssertTrue(invertedNan.hasTrim)
    XCTAssertEqual(invertedNan.startSeconds, 2.5, accuracy: eps)
    XCTAssertEqual(invertedNan.endSeconds, 6.0, accuracy: eps)
    XCTAssertEqual(invertedNan.playbackSpeed, 1.0, accuracy: eps)
    XCTAssertTrue(invertedNan.preservesAudioPassthrough)
    XCTAssertNotNil(invertedNan.readerTimeRange)

    let clampedBounds = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 4.0,
      trimStartMs: -200,
      trimEndMs: 40_000,
      playbackSpeed: 0.1
    )
    XCTAssertFalse(clampedBounds.hasTrim)
    XCTAssertEqual(
      clampedBounds.playbackSpeed, FilmicVideoTimelineRange.minPlaybackSpeed, accuracy: eps)
    XCTAssertEqual(
      FilmicVideoTimelineRange.sanitizePlaybackSpeed(9.5),
      FilmicVideoTimelineRange.maxPlaybackSpeed,
      accuracy: eps
    )

    // PTS scaling across 0.5×, 1.0×, 1.5×, 2.0× + progress fraction + 0-based Rust frameIndex.
    let speedMatrix: [(Double, Double, Bool)] = [
      (0.5, 4.0, false),
      (1.0, 2.0, true),
      (1.5, 2.0 / 1.5, false),
      (2.0, 1.0, false),
    ]
    for (speed, expectedOutSec, expectAudio) in speedMatrix {
      let range = FilmicVideoTimelineRange.resolve(
        assetDurationSeconds: 8.0,
        trimStartMs: 1_000,
        trimEndMs: 5_000,
        playbackSpeed: speed
      )
      XCTAssertEqual(range.preservesAudioPassthrough, expectAudio)
      let t0 = range.scaledPresentationTime(for: CMTime(seconds: 1.0, preferredTimescale: ts))
      let tMid = range.scaledPresentationTime(
        for: CMTime(seconds: 3.0, preferredTimescale: ts),
        previousOutputPts: t0
      )
      XCTAssertEqual(CMTimeGetSeconds(t0), 0.0, accuracy: eps)
      XCTAssertEqual(CMTimeGetSeconds(tMid), expectedOutSec, accuracy: eps)
      XCTAssertEqual(
        range.progressFraction(for: CMTime(seconds: 3.0, preferredTimescale: ts)),
        0.5,
        accuracy: eps
      )
      XCTAssertEqual(range.rustFrameIndex(forTrimmedOutputOrdinal: 12), 12)
    }

    // Keyframe timeline + perspective + reframe JSON envelope preservation.
    let recipeJson = """
      {
        "film_stock": "Chrome64",
        "video_trim_start_ms": 500,
        "video_trim_end_ms": 2500,
        "video_source_duration_ms": 4000,
        "video_playback_speed": 0.5,
        "video_grade_keyframes": [
          {"time_fraction": 0.0, "stock_id": "Chrome64", "crop_zoom": 1.0, "recipe": {"horizon_roll_deg": -3.0}},
          {"time_fraction": 1.0, "stock_id": "Golden200", "crop_zoom": 1.7, "pan_y": -0.2, "recipe": {"horizon_roll_deg": 3.0}}
        ]
      }
      """
    let fromEnvelope = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 4.0,
      recipeJson: recipeJson
    )
    XCTAssertEqual(fromEnvelope.startSeconds, 0.5, accuracy: eps)
    XCTAssertEqual(fromEnvelope.endSeconds, 2.5, accuracy: eps)
    XCTAssertEqual(fromEnvelope.playbackSpeed, 0.5, accuracy: eps)
    XCTAssertFalse(fromEnvelope.preservesAudioPassthrough)
    let preserved = fromEnvelope.mergedRecipeJson(recipeJson, nominalFps: 24.0)
    let obj = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(preserved.utf8)) as? [String: Any]
    )
    let kfs = try XCTUnwrap(obj["video_grade_keyframes"] as? [[String: Any]])
    XCTAssertEqual(kfs.count, 2)
    XCTAssertEqual((kfs[1]["crop_zoom"] as? NSNumber)?.doubleValue ?? 0.0, 1.7, accuracy: eps)

    // Explicit override precedence over recipeJson carrying video_total_frames: 300 (10s @ 30fps).
    let tenSecRecipe = """
      {
        "film_stock": "Golden200",
        "video_total_frames": 300,
        "video_trim_start_ms": 500,
        "video_trim_end_ms": 9500,
        "video_source_duration_ms": 10000,
        "video_playback_speed": 2.0
      }
      """
    let overrideRange = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 10.0,
      trimStartMs: 2_000,
      trimEndMs: 6_000,
      playbackSpeed: 0.5,
      recipeJson: tenSecRecipe
    )
    let overrideMerged = overrideRange.mergedRecipeJson(tenSecRecipe, nominalFps: 30.0)
    let overrideObj = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(overrideMerged.utf8)) as? [String: Any]
    )
    XCTAssertEqual((overrideObj["video_trim_start_ms"] as? NSNumber)?.int64Value, 2_000)
    XCTAssertEqual((overrideObj["video_trim_end_ms"] as? NSNumber)?.int64Value, 6_000)
    XCTAssertEqual((overrideObj["video_source_duration_ms"] as? NSNumber)?.int64Value, 10_000)
    XCTAssertEqual((overrideObj["video_total_frames"] as? NSNumber)?.intValue, 120)
    XCTAssertEqual(
      (overrideObj["video_playback_speed"] as? NSNumber)?.doubleValue ?? 0.0, 0.5, accuracy: eps)

    // 0.005 speed tolerance + safe Int64 clamping on 1e25 / -1e25.
    XCTAssertTrue(
      FilmicVideoTimelineRange.resolve(assetDurationSeconds: 5.0, playbackSpeed: 1.004)
        .preservesAudioPassthrough
    )
    XCTAssertFalse(
      FilmicVideoTimelineRange.resolve(assetDurationSeconds: 5.0, playbackSpeed: 1.006)
        .preservesAudioPassthrough
    )
    XCTAssertEqual(FilmicVideoTimelineRange.clampedInt64(from: 1e25), Int64.max)
    XCTAssertEqual(FilmicVideoTimelineRange.clampedInt64(from: -1e25), Int64.min)
    let overflowEnvelope =
      "{\"video_trim_start_ms\":1e25,\"video_trim_end_ms\":1e25,\"video_playback_speed\":1e25}"
    let overflowRange = FilmicVideoTimelineRange.resolve(
      assetDurationSeconds: 4.0,
      recipeJson: overflowEnvelope
    )
    XCTAssertEqual(overflowRange.endSeconds, 4.0, accuracy: eps)
    XCTAssertEqual(
      overflowRange.playbackSpeed, FilmicVideoTimelineRange.maxPlaybackSpeed, accuracy: eps)
  }

  func testMacPreferredTransformD4TagsWireNameAndPreservesDisplayGeometry() throws {
    let eps = 1e-6
    let px = 0.35
    let py = -0.75
    let roll = -6.5
    let pitch = 0.28
    let yaw = 0.42

    let d4Cases: [(CGAffineTransform, String?)] = [
      (.identity, nil),
      (CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: 1080, ty: 0), "r90"),
      (CGAffineTransform(a: -1, b: 0, c: 0, d: -1, tx: 1920, ty: 1080), "r180"),
      (CGAffineTransform(a: 0, b: -1, c: 1, d: 0, tx: 0, ty: 1920), "r270"),
      (CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: 1920, ty: 0), "flip_r0"),
      (CGAffineTransform(a: 0, b: -1, c: -1, d: 0, tx: 1080, ty: 1920), "flip_r90"),
      (CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: 1080), "flip_r180"),
      (CGAffineTransform(a: 0, b: 1, c: 1, d: 0, tx: 0, ty: 0), "flip_r270"),
    ]

    let json = """
      {
        "video_crop_zoom": 1.6,
        "video_pan_x": \(px),
        "video_pan_y": \(py),
        "horizon_roll_deg": \(roll),
        "keystone_pitch": \(pitch),
        "keystone_yaw": \(yaw),
        "video_grade_keyframes": [
          {"time_fraction": 0.0, "crop_zoom": 1.5, "pan_x": \(px), "pan_y": \(py), "recipe": {"horizon_roll_deg": \(roll), "keystone_pitch": \(pitch)}},
          {"time_fraction": 1.0, "crop_zoom": 1.7, "pan_x": 1.0, "pan_y": 0.0, "recipe": {"keystone_yaw": \(yaw)}}
        ]
      }
      """
    let range = FilmicVideoTimelineRange.resolve(assetDurationSeconds: 5.0, recipeJson: json)

    for (transform, expectedWire) in d4Cases {
      XCTAssertEqual(FilmicVideoTimelineRange.trackTransformWireName(for: transform), expectedWire)
      let out = range.mergedRecipeJson(json, nominalFps: 24.0, trackTransform: transform)
      if expectedWire == nil {
        XCTAssertEqual(out, json)
        continue
      }
      let obj = try XCTUnwrap(
        JSONSerialization.jsonObject(with: Data(out.utf8)) as? [String: Any]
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
      let r0 = try XCTUnwrap(kfs[0]["recipe"] as? [String: Any])
      let r1 = try XCTUnwrap(kfs[1]["recipe"] as? [String: Any])
      XCTAssertEqual((kfs[0]["pan_x"] as? NSNumber)?.doubleValue ?? .nan, px, accuracy: eps)
      XCTAssertEqual((kfs[0]["pan_y"] as? NSNumber)?.doubleValue ?? .nan, py, accuracy: eps)
      XCTAssertEqual(
        (r0["horizon_roll_deg"] as? NSNumber)?.doubleValue ?? .nan, roll, accuracy: eps)
      XCTAssertEqual(
        (r0["keystone_pitch"] as? NSNumber)?.doubleValue ?? .nan, pitch, accuracy: eps)
      XCTAssertEqual((r1["keystone_yaw"] as? NSNumber)?.doubleValue ?? .nan, yaw, accuracy: eps)
    }

    // Trig residue (`rotationAngle: .pi / 2`) & clearing stale tag when passed `.identity`.
    XCTAssertEqual(
      FilmicVideoTimelineRange.trackTransformWireName(
        for: CGAffineTransform(rotationAngle: .pi / 2.0)),
      "r90"
    )
    XCTAssertNil(
      FilmicVideoTimelineRange.trackTransformWireName(
        for: CGAffineTransform(rotationAngle: .pi / 4.0))
    )
    let tagged = range.mergedRecipeJson(
      json, nominalFps: 24.0, trackTransform: CGAffineTransform(rotationAngle: .pi / 2.0))
    let cleared = range.mergedRecipeJson(tagged, nominalFps: 24.0, trackTransform: .identity)
    let clearedObj = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(cleared.utf8)) as? [String: Any]
    )
    XCTAssertNil(clearedObj["video_track_transform"])
    XCTAssertEqual((clearedObj["video_pan_y"] as? NSNumber)?.doubleValue ?? .nan, py, accuracy: eps)
  }

  func testVideoDeveloperPreservesLocationAndCreationDateMetadata() {
    let isoLocation = "+37.4219-122.0840/"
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

  func testMacVideoRecorderRejectsMalformedOptionalArguments() throws {
    guard #available(macOS 10.15, *) else { return }
    let recorder = FilmicMacVideoRecorder()
    let badArgs = try FilmicChannelArgs(
      [
        FilmicCameraArg.width: 1920,
        FilmicCameraArg.height: 1080,
        FilmicCameraArg.fps: 30,
        FilmicCameraArg.record10BitLog: "not-a-bool",
      ],
      method: .startVideoRecording
    )
    XCTAssertThrowsError(try recorder.startRecording(args: badArgs))
  }

  /// End-to-end macOS `FilmicVideoDeveloper` + Rust `VideoDevelopSession` C-ABI round-trip (`S70.12`):
  /// verifies SDR (`32BGRA` + AAC audio) and 10-bit HEVC Main10 (`P010` `appleLog` / `hlg10`) grading
  /// with keyframe-animated Horizon/Tilt/Ken Burns `crop_zoom`+`pan` and stock crossfades, zero black
  /// corners, trim + `0.5×`/`1.0×`/`2.0×` playbackSpeed PTS scaling, `1.0×` audio pass-through, and
  /// `extractVideoScrubFrames`/`extractVideoFrameAtMs`.
  func testMacVideoDeveloperEndToEndSdrAndLog10KeyframesTrimSpeedAndScrubFrames() throws {
    let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent(
      "filmic_macos_vdev_e2e_\(UUID().uuidString)",
      isDirectory: true
    )
    try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: tmpDir) }

    let width = 160
    let height = 120
    let fps: Int32 = 30
    let sdrFrames = 30
    let sdrMov = tmpDir.appendingPathComponent("sdr_with_audio.mov")
    try Self.writeSyntheticSdrMovWithAudio(
      url: sdrMov, width: width, height: height, fps: fps, frameCount: sdrFrames)

    let keyframedRecipe = """
      {
        "film_stock": "Chrome64",
        "horizon_roll_deg": -5.0,
        "keystone_pitch": 0.15,
        "keystone_yaw": -0.10,
        "grain_amount": 0.12,
        "video_grade_keyframes": [
          {
            "time_fraction": 0.0,
            "stock_id": "Chrome64",
            "crop_zoom": 1.0,
            "pan_x": -0.10,
            "pan_y": -0.05,
            "recipe": {
              "horizon_roll_deg": -8.0,
              "keystone_pitch": -0.20,
              "keystone_yaw": 0.15
            }
          },
          {
            "time_fraction": 1.0,
            "stock_id": "Golden200",
            "crop_zoom": 1.6,
            "pan_x": 0.10,
            "pan_y": 0.08,
            "recipe": {
              "horizon_roll_deg": 8.0,
              "keystone_pitch": 0.20,
              "keystone_yaw": -0.15
            }
          }
        ]
      }
      """

    // 1. Trimmed 1.0x SDR develop: preserves audio track, ~0.6s duration, zero black corners.
    let sdrTrim1xOut = tmpDir.appendingPathComponent("sdr_trim_1x.mp4")
    let res1x = try FilmicVideoDeveloper.develop(
      sourceUrl: sdrMov,
      outputUrl: sdrTrim1xOut,
      recipeJson: keyframedRecipe,
      stockName: "Chrome64",
      logSource: "none",
      trimStartMs: 200,
      trimEndMs: 800,
      playbackSpeed: 1.0
    )
    XCTAssertGreaterThanOrEqual(res1x.frames, 12)
    XCTAssertEqual(res1x.outputColorProfile, .sdrBt709)
    XCTAssertFalse((res1x.posterBmp ?? Data()).isEmpty)
    let asset1x = AVURLAsset(url: sdrTrim1xOut)
    XCTAssertEqual(CMTimeGetSeconds(asset1x.duration), 0.6, accuracy: 0.15)
    XCTAssertEqual(asset1x.tracks(withMediaType: .audio).count, 1)
    try Self.assertMidFrameHasNoBlackCorners(asset: asset1x)

    // 2. Trimmed 2.0x SDR develop: ~0.3s duration, audio dropped at non-1.0x speed.
    let sdrFast2xOut = tmpDir.appendingPathComponent("sdr_trim_2x.mp4")
    let res2x = try FilmicVideoDeveloper.develop(
      sourceUrl: sdrMov,
      outputUrl: sdrFast2xOut,
      recipeJson: keyframedRecipe,
      stockName: "Chrome64",
      logSource: "none",
      trimStartMs: 200,
      trimEndMs: 800,
      playbackSpeed: 2.0
    )
    XCTAssertGreaterThanOrEqual(res2x.frames, 12)
    let asset2x = AVURLAsset(url: sdrFast2xOut)
    XCTAssertEqual(CMTimeGetSeconds(asset2x.duration), 0.3, accuracy: 0.12)
    XCTAssertEqual(asset2x.tracks(withMediaType: .audio).count, 0)

    // 3. Trimmed 0.5x SDR develop: ~1.0s duration, audio dropped.
    let sdrSlowHalfOut = tmpDir.appendingPathComponent("sdr_trim_05x.mp4")
    let resHalf = try FilmicVideoDeveloper.develop(
      sourceUrl: sdrMov,
      outputUrl: sdrSlowHalfOut,
      recipeJson: keyframedRecipe,
      stockName: "Chrome64",
      logSource: "none",
      trimStartMs: 0,
      trimEndMs: 500,
      playbackSpeed: 0.5
    )
    XCTAssertGreaterThanOrEqual(resHalf.frames, 10)
    let assetHalf = AVURLAsset(url: sdrSlowHalfOut)
    XCTAssertEqual(CMTimeGetSeconds(assetHalf.duration), 1.0, accuracy: 0.2)
    XCTAssertEqual(assetHalf.tracks(withMediaType: .audio).count, 0)

    // 4. 10-bit HEVC Main10 (P010) round-trip across appleLog and hlg10 transfers.
    let p010Mov = tmpDir.appendingPathComponent("log10_p010.mov")
    try Self.writeSynthetic10BitHevcMov(
      url: p010Mov, width: width, height: height, fps: fps, frameCount: 15)
    for logSource in ["appleLog", "hlg10"] {
      let outUrl = tmpDir.appendingPathComponent("graded_\(logSource).mp4")
      let res = try FilmicVideoDeveloper.develop(
        sourceUrl: p010Mov,
        outputUrl: outUrl,
        recipeJson: keyframedRecipe,
        stockName: "Golden200",
        logSource: logSource
      )
      XCTAssertGreaterThanOrEqual(res.frames, 12, "transfer \(logSource)")
      XCTAssertEqual(res.outputColorProfile, .sdrBt709)
      XCTAssertFalse((res.posterBmp ?? Data()).isEmpty)
      try Self.assertMidFrameHasNoBlackCorners(asset: AVURLAsset(url: outUrl))
    }

    // 5. Scrub-frame & exact-millisecond frame extraction helpers.
    let plugin = FilmicHardwareCameraPlugin()
    let scrubResult = try plugin.extractVideoScrubFramesFromArgs(
      [
        FilmicCameraArg.videoPath: sdrMov.path,
        FilmicCameraArg.frameCount: 4,
        FilmicCameraArg.maxEdge: 120,
      ],
      method: .extractVideoScrubFrames
    )
    let bmps = try XCTUnwrap(
      scrubResult[FilmicCameraKey.scrubFrameBmps] as? [FlutterStandardTypedData])
    XCTAssertEqual(bmps.count, 4)
    for bmp in bmps {
      XCTAssertGreaterThan(bmp.data.count, 54)
      XCTAssertEqual(bmp.data.prefix(2), Data([0x42, 0x4D]))
    }

    let exactResult = try plugin.extractVideoFrameAtMsFromArgs(
      [
        FilmicCameraArg.videoPath: sdrMov.path,
        FilmicCameraArg.timeMs: 300,
        FilmicCameraArg.maxEdge: 120,
        FilmicCameraArg.exactFrame: true,
      ],
      method: .extractVideoFrameAtMs
    )
    let exactBmp = try XCTUnwrap(
      exactResult[FilmicCameraKey.frameBmpBytes] as? FlutterStandardTypedData)
    XCTAssertGreaterThan(exactBmp.data.count, 54)
    XCTAssertEqual(exactBmp.data.prefix(2), Data([0x42, 0x4D]))
  }

  private static func writeSyntheticSdrMovWithAudio(
    url: URL, width: Int, height: Int, fps: Int32, frameCount: Int
  ) throws {
    let writer = try AVAssetWriter(outputURL: url, fileType: .mov)
    let videoInput = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: AVVideoCodecType.h264,
        AVVideoWidthKey: width,
        AVVideoHeightKey: height,
        AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 1_200_000],
      ])
    videoInput.expectsMediaDataInRealTime = false
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
        kCVPixelBufferWidthKey as String: width,
        kCVPixelBufferHeightKey as String: height,
      ])
    writer.add(videoInput)

    let sampleRate = 48_000.0
    let audioInput = AVAssetWriterInput(
      mediaType: .audio,
      outputSettings: [
        AVFormatIDKey: kAudioFormatMPEG4AAC,
        AVSampleRateKey: sampleRate,
        AVNumberOfChannelsKey: 1,
        AVEncoderBitRateKey: 96_000,
      ])
    audioInput.expectsMediaDataInRealTime = false
    writer.add(audioInput)

    XCTAssertTrue(writer.startWriting(), "\(String(describing: writer.error))")
    writer.startSession(atSourceTime: .zero)

    let sem = DispatchSemaphore(value: 0)
    let vQueue = DispatchQueue(label: "filmic.test.mac.sdr.video")
    var nextVideo = 0
    videoInput.requestMediaDataWhenReady(on: vQueue) {
      while videoInput.isReadyForMoreMediaData && nextVideo < frameCount {
        var pb: CVPixelBuffer?
        guard let pool = adaptor.pixelBufferPool,
          CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &pb) == kCVReturnSuccess,
          let buf = pb
        else { break }
        CVPixelBufferLockBaseAddress(buf, [])
        if let base = CVPixelBufferGetBaseAddress(buf)?.assumingMemoryBound(to: UInt8.self) {
          let stride = CVPixelBufferGetBytesPerRow(buf)
          for y in 0..<height {
            let row = base + y * stride
            for x in 0..<width {
              let idx = x * 4
              row[idx] = UInt8(110 + (x * 70) / max(1, width))
              row[idx + 1] = UInt8(135 + (y * 60) / max(1, height))
              row[idx + 2] = UInt8(165 + ((nextVideo * 3) % 45))
              row[idx + 3] = 255
            }
          }
        }
        CVPixelBufferUnlockBaseAddress(buf, [])
        let pts = CMTime(value: CMTimeValue(nextVideo), timescale: fps)
        adaptor.append(buf, withPresentationTime: pts)
        nextVideo += 1
      }
      if nextVideo >= frameCount {
        videoInput.markAsFinished()
        sem.signal()
      }
    }

    let aQueue = DispatchQueue(label: "filmic.test.mac.sdr.audio")
    let chunkSamples = 1024
    let totalSamples = Int(sampleRate) * frameCount / Int(fps)
    var writtenSamples = 0
    var asbd = AudioStreamBasicDescription(
      mSampleRate: sampleRate,
      mFormatID: kAudioFormatLinearPCM,
      mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
      mBytesPerPacket: 2,
      mFramesPerPacket: 1,
      mBytesPerFrame: 2,
      mChannelsPerFrame: 1,
      mBitsPerChannel: 16,
      mReserved: 0
    )
    var formatDesc: CMAudioFormatDescription?
    CMAudioFormatDescriptionCreate(
      allocator: kCFAllocatorDefault,
      asbd: &asbd,
      layoutSize: 0,
      layout: nil,
      magicCookieSize: 0,
      magicCookie: nil,
      extensions: nil,
      formatDescriptionOut: &formatDesc
    )
    audioInput.requestMediaDataWhenReady(on: aQueue) {
      while audioInput.isReadyForMoreMediaData && writtenSamples < totalSamples {
        let count = min(chunkSamples, totalSamples - writtenSamples)
        let byteLen = count * 2
        var block: CMBlockBuffer?
        CMBlockBufferCreateWithMemoryBlock(
          allocator: kCFAllocatorDefault,
          memoryBlock: nil,
          blockLength: byteLen,
          blockAllocator: kCFAllocatorDefault,
          customBlockSource: nil,
          offsetToData: 0,
          dataLength: byteLen,
          flags: kCMBlockBufferAssureMemoryNowFlag,
          blockBufferOut: &block
        )
        if let block, let desc = formatDesc {
          CMBlockBufferFillDataBytes(
            with: 0, blockBuffer: block, offsetIntoDestination: 0, dataLength: byteLen)
          var timing = CMSampleTimingInfo(
            duration: CMTime(value: 1, timescale: CMTimeScale(sampleRate)),
            presentationTimeStamp: CMTime(
              value: CMTimeValue(writtenSamples), timescale: CMTimeScale(sampleRate)),
            decodeTimeStamp: .invalid
          )
          var sampleSize = 2
          var sbuf: CMSampleBuffer?
          CMSampleBufferCreateReady(
            allocator: kCFAllocatorDefault,
            dataBuffer: block,
            formatDescription: desc,
            sampleCount: count,
            sampleTimingEntryCount: 1,
            sampleTimingArray: &timing,
            sampleSizeEntryCount: 1,
            sampleSizeArray: &sampleSize,
            sampleBufferOut: &sbuf
          )
          if let sbuf {
            audioInput.append(sbuf)
          }
        }
        writtenSamples += count
      }
      if writtenSamples >= totalSamples {
        audioInput.markAsFinished()
        sem.signal()
      }
    }

    XCTAssertEqual(sem.wait(timeout: .now() + 20), .success)
    XCTAssertEqual(sem.wait(timeout: .now() + 20), .success)
    let finishSem = DispatchSemaphore(value: 0)
    writer.endSession(atSourceTime: CMTime(value: CMTimeValue(frameCount), timescale: fps))
    writer.finishWriting { finishSem.signal() }
    XCTAssertEqual(finishSem.wait(timeout: .now() + 20), .success)
    XCTAssertEqual(writer.status, .completed, "\(String(describing: writer.error))")
  }

  private static func writeSynthetic10BitHevcMov(
    url: URL, width: Int, height: Int, fps: Int32, frameCount: Int
  ) throws {
    let writer = try AVAssetWriter(outputURL: url, fileType: .mov)
    let videoInput = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: AVVideoCodecType.hevc,
        AVVideoWidthKey: width,
        AVVideoHeightKey: height,
        AVVideoCompressionPropertiesKey: [
          AVVideoAverageBitRateKey: 1_500_000,
          AVVideoProfileLevelKey: kVTProfileLevel_HEVC_Main10_AutoLevel as String,
        ],
        AVVideoColorPropertiesKey: [
          AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_2020,
          AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_2100_HLG,
          AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_2020,
        ],
      ])
    videoInput.expectsMediaDataInRealTime = false
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: videoInput,
      sourcePixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: Int(
          kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
        kCVPixelBufferWidthKey as String: width,
        kCVPixelBufferHeightKey as String: height,
      ])
    writer.add(videoInput)
    XCTAssertTrue(writer.startWriting(), "\(String(describing: writer.error))")
    writer.startSession(atSourceTime: .zero)

    let sem = DispatchSemaphore(value: 0)
    let queue = DispatchQueue(label: "filmic.test.mac.p010.video")
    var next = 0
    videoInput.requestMediaDataWhenReady(on: queue) {
      while videoInput.isReadyForMoreMediaData && next < frameCount {
        var pb: CVPixelBuffer?
        guard let pool = adaptor.pixelBufferPool,
          CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &pb) == kCVReturnSuccess,
          let buf = pb
        else { break }
        CVPixelBufferLockBaseAddress(buf, [])
        if let yBase = CVPixelBufferGetBaseAddressOfPlane(buf, 0)?
          .assumingMemoryBound(to: UInt16.self)
        {
          let yStride = CVPixelBufferGetBytesPerRowOfPlane(buf, 0) / 2
          for y in 0..<height {
            let row = yBase + y * yStride
            for x in 0..<width {
              let code10 = UInt16(420 + ((x + y + next * 6) % 240))
              row[x] = code10 << 6
            }
          }
        }
        if let uvBase = CVPixelBufferGetBaseAddressOfPlane(buf, 1)?
          .assumingMemoryBound(to: UInt16.self)
        {
          let uvStride = CVPixelBufferGetBytesPerRowOfPlane(buf, 1) / 2
          let uvH = height / 2
          let uvW = width / 2
          for y in 0..<uvH {
            let row = uvBase + y * uvStride
            for x in 0..<uvW {
              row[x * 2] = UInt16(480) << 6
              row[x * 2 + 1] = UInt16(540) << 6
            }
          }
        }
        CVPixelBufferUnlockBaseAddress(buf, [])
        adaptor.append(buf, withPresentationTime: CMTime(value: CMTimeValue(next), timescale: fps))
        next += 1
      }
      if next >= frameCount {
        videoInput.markAsFinished()
        sem.signal()
      }
    }
    XCTAssertEqual(sem.wait(timeout: .now() + 20), .success)
    let finishSem = DispatchSemaphore(value: 0)
    writer.endSession(atSourceTime: CMTime(value: CMTimeValue(frameCount), timescale: fps))
    writer.finishWriting { finishSem.signal() }
    XCTAssertEqual(finishSem.wait(timeout: .now() + 20), .success)
    XCTAssertEqual(writer.status, .completed, "\(String(describing: writer.error))")
  }

  func testPreviewFrameStoreThermalScaledDimensions() {
    let full = PreviewFrameStore.scaledDimensions(maxWidth: 720, maxHeight: 960, scale: 1.0)
    XCTAssertEqual(full.width, 720)
    XCTAssertEqual(full.height, 960)

    let fair = PreviewFrameStore.scaledDimensions(maxWidth: 720, maxHeight: 960, scale: 0.8)
    XCTAssertEqual(fair.width, 576)
    XCTAssertEqual(fair.height, 768)

    let elevated = PreviewFrameStore.scaledDimensions(
      maxWidth: 720,
      maxHeight: 960,
      scale: 2.0 / 3.0
    )
    XCTAssertEqual(elevated.width, 480)
    XCTAssertEqual(elevated.height, 640)

    let floored = PreviewFrameStore.scaledDimensions(maxWidth: 300, maxHeight: 400, scale: 0.5)
    XCTAssertEqual(floored.width, 240)
    XCTAssertEqual(floored.height, 240)
    XCTAssertEqual(floored.width % 2, 0)
    XCTAssertEqual(floored.height % 2, 0)
  }

  private static func assertMidFrameHasNoBlackCorners(asset: AVAsset) throws {
    let gen = AVAssetImageGenerator(asset: asset)
    gen.appliesPreferredTrackTransform = true
    gen.requestedTimeToleranceBefore = .positiveInfinity
    gen.requestedTimeToleranceAfter = .positiveInfinity
    let mid = CMTimeMultiplyByFloat64(asset.duration, multiplier: 0.5)
    let cg = try gen.copyCGImage(at: mid, actualTime: nil)
    let w = cg.width
    let h = cg.height
    var rgba = [UInt8](repeating: 0, count: w * h * 4)
    let ctx = try XCTUnwrap(
      CGContext(
        data: &rgba,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
      )
    )
    ctx.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
    let corners = [(2, 2), (w - 3, 2), (2, h - 3), (w - 3, h - 3)]
    for (cx, cy) in corners {
      let off = (cy * w + cx) * 4
      let maxChan = max(rgba[off], rgba[off + 1], rgba[off + 2])
      XCTAssertGreaterThan(
        maxChan,
        24,
        "corner (\(cx),\(cy)) must not leak black after horizon/tilt auto-scale (got rgb=\(rgba[off]),\(rgba[off+1]),\(rgba[off+2]))"
      )
    }
  }
}
