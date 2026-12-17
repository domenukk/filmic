import CoreVideo
import Darwin
import Foundation

// Shared by the iOS and macOS Runner targets.

/// Thin C-ABI bridge (`dlsym`) from iOS and macOS Swift into `filmic_engine` (Rust) for
/// zero-copy preview publishing, RGBA unpacking, synthetic scene generation, log grading, and
/// BMP encoding.
enum FilmicRustBridge {
  private static let rgbChannels = 3
  private static let bmpHeaderBytes = 54
  private static let bmpRowAlignment = 4
  private static let xmpInitialBufferBytes = 8192
  private static let mp4HeaderFieldCount = 5
  private static let benchmarkFieldStride = 7
  private static let maxBenchmarkModes = 32
  private static let defaultFrameSeed: Int32 = 1

  private typealias BgraToRgbAndPublishFn = @convention(c) (
    UnsafePointer<UInt8>?, Int, UInt32, UInt32, Int,
    UnsafeMutablePointer<UInt8>?, Int, UInt32, UInt32, Int32, Bool, Double
  ) -> Bool
  private typealias CropScaleBgraFn = @convention(c) (
    UnsafePointer<UInt8>?, Int, UInt32, UInt32, Int,
    UnsafeMutablePointer<UInt8>?, Int, UInt32, UInt32, Int, Double
  ) -> Bool
  private typealias UnpackRgbaToRgbFn = @convention(c) (
    UnsafePointer<UInt8>?, Int, UnsafeMutablePointer<UInt8>?, Int
  ) -> Bool
  private typealias FillSyntheticSceneRgbFn = @convention(c) (
    UnsafeMutablePointer<UInt8>?, Int, UInt32, UInt32
  ) -> Bool
  private typealias GradeRgbWithRecipeJsonFn = @convention(c) (
    UnsafeMutablePointer<UInt8>?, Int, UInt32, UInt32,
    UnsafePointer<UInt8>?, Int, Bool, Int32, Bool
  ) -> Bool
  private typealias EncodeRgbToBmpFn = @convention(c) (
    UnsafePointer<UInt8>?, Int, UInt32, UInt32, UnsafeMutablePointer<UInt8>?, Int
  ) -> Int
  private typealias BuildVideoXmpSidecarFn = @convention(c) (
    UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int,
    UInt32, UInt32, UInt32, UnsafeMutablePointer<UInt8>?, Int
  ) -> Int
  private typealias ParseSyntheticMp4HeaderFn = @convention(c) (
    UnsafePointer<UInt8>?, Int, UnsafeMutablePointer<Int32>?
  ) -> Bool
  private typealias PlanAndBenchmarkVideoModesFn = @convention(c) (
    UnsafePointer<UInt32>?, Int, Bool, Bool, Bool, UnsafeMutablePointer<Double>?, Int
  ) -> Int
  private typealias FitDimensionsWithinFn = @convention(c) (
    UInt32, UInt32, UInt32, UInt32, Int32, UnsafeMutablePointer<UInt32>?, UnsafeMutablePointer<UInt32>?
  ) -> Bool
  private typealias FocalLengthFromEquivalentMmFn = @convention(c) (
    Double, Double, Double
  ) -> Double
  private typealias BuildLogDisplayCubeFn = @convention(c) (
    UInt32, UInt32, UnsafeMutablePointer<Float>?, Int
  ) -> Bool
  private typealias SetWorkloadActiveFn = @convention(c) (Bool) -> Void
  private typealias LivePreviewAdaptiveScaleFn = @convention(c) () -> Float
  private typealias ResetLivePreviewAdaptiveScaleFn = @convention(c) () -> Void
  private typealias ShouldPauseVideoDevelopFn = @convention(c) () -> Bool
  private typealias WaitUntilVideoDevelopAllowedFn = @convention(c) (UInt32) -> Bool
  private typealias AudioStretchCreateFn = @convention(c) (UInt32, UInt32, Double) -> UInt64
  private typealias AudioStretchPushPcm16Fn = @convention(c) (
    UInt64, UnsafePointer<Int16>?, Int,
    UnsafeMutablePointer<UnsafeMutablePointer<Int16>?>?, UnsafeMutablePointer<Int>?
  ) -> Bool
  private typealias AudioStretchFlushPcm16Fn = @convention(c) (
    UInt64,
    UnsafeMutablePointer<UnsafeMutablePointer<Int16>?>?, UnsafeMutablePointer<Int>?
  ) -> Bool
  private typealias AudioStretchDestroyFn = @convention(c) (UInt64) -> Void
  private typealias AudioStretchFreePcm16Fn = @convention(c) (
    UnsafeMutablePointer<Int16>?, Int
  ) -> Void

  private static let frameworkBinaryRelativePath = "filmic_engine.framework/filmic_engine"
  private static let dylibBinaryName = "libfilmic_engine.dylib"
  private static let fallbackFrameworksSubdir = "Frameworks"

  /// Opens the embedded `filmic_engine` binary strictly from canonical paths anchored inside
  /// `Bundle.main.privateFrameworksPath` or `Bundle.main.bundlePath`. Rejects relative search
  /// paths, parent traversals, and symlink escapes outside the signed app bundle.
  static func openAnchoredEngineLibrary(flags: Int32 = RTLD_LAZY | RTLD_LOCAL)
    -> UnsafeMutableRawPointer?
  {
    let fileManager = FileManager.default
    let bundleRootUrl = Bundle.main.bundleURL.resolvingSymlinksInPath().standardizedFileURL
    let canonicalBundlePrefix =
      bundleRootUrl.path.hasSuffix("/") ? bundleRootUrl.path : "\(bundleRootUrl.path)/"

    var anchoredDirectories: [URL] = []
    if let frameworksUrl = Bundle.main.privateFrameworksURL {
      anchoredDirectories.append(frameworksUrl)
    } else if let frameworksPath = Bundle.main.privateFrameworksPath, !frameworksPath.isEmpty {
      anchoredDirectories.append(URL(fileURLWithPath: frameworksPath, isDirectory: true))
    }
    anchoredDirectories.append(
      Bundle.main.bundleURL.appendingPathComponent(fallbackFrameworksSubdir, isDirectory: true)
    )

    var visited = Set<String>()
    for directory in anchoredDirectories {
      let candidates = [
        directory.appendingPathComponent(frameworkBinaryRelativePath),
        directory.appendingPathComponent(dylibBinaryName),
      ]
      for candidate in candidates {
        let resolvedPath = candidate.resolvingSymlinksInPath().standardizedFileURL.path
        guard visited.insert(resolvedPath).inserted else { continue }
        guard resolvedPath.hasPrefix(canonicalBundlePrefix) else {
          NSLog(
            "FilmicRustBridge: rejected engine binary outside signed bundle root: %@",
            resolvedPath
          )
          continue
        }
        var isDirectory: ObjCBool = false
        guard fileManager.fileExists(atPath: resolvedPath, isDirectory: &isDirectory),
          !isDirectory.boolValue
        else {
          continue
        }
        if let handle = dlopen(resolvedPath, flags) {
          return handle
        }
        let reason = dlerror().map { String(cString: $0) } ?? "unknown dlopen error"
        NSLog("FilmicRustBridge: dlopen failed for %@: %@", resolvedPath, reason)
      }
    }
    return nil
  }

  private static let libraryHandle: UnsafeMutableRawPointer? = openAnchoredEngineLibrary()

  private static func resolveSymbol<T>(_ name: String, as _: T.Type) -> T? {
    let rtldDefault = UnsafeMutableRawPointer(bitPattern: -2)
    if let sym = dlsym(rtldDefault, name) {
      return unsafeBitCast(sym, to: T.self)
    }
    if let handle = libraryHandle, let sym = dlsym(handle, name) {
      return unsafeBitCast(sym, to: T.self)
    }
    return nil
  }

  private static let bgraToRgbAndPublishSym = resolveSymbol(
    "filmic_bgra_to_rgb_and_publish", as: BgraToRgbAndPublishFn.self)
  private static let cropScaleBgraSym = resolveSymbol(
    "filmic_crop_scale_bgra", as: CropScaleBgraFn.self)
  private static let unpackRgbaToRgbSym = resolveSymbol(
    "filmic_unpack_rgba_to_rgb", as: UnpackRgbaToRgbFn.self)
  private static let fillSyntheticSceneRgbSym = resolveSymbol(
    "filmic_fill_synthetic_scene_rgb", as: FillSyntheticSceneRgbFn.self)
  private static let gradeRgbWithRecipeJsonSym = resolveSymbol(
    "filmic_grade_rgb_with_recipe_json", as: GradeRgbWithRecipeJsonFn.self)
  private static let encodeRgbToBmpSym = resolveSymbol(
    "filmic_encode_rgb_to_bmp", as: EncodeRgbToBmpFn.self)
  private static let buildVideoXmpSidecarSym = resolveSymbol(
    "filmic_build_video_xmp_sidecar", as: BuildVideoXmpSidecarFn.self)
  private static let parseSyntheticMp4HeaderSym = resolveSymbol(
    "filmic_parse_synthetic_mp4_header", as: ParseSyntheticMp4HeaderFn.self)
  private static let planAndBenchmarkVideoModesSym = resolveSymbol(
    "filmic_plan_and_benchmark_video_modes", as: PlanAndBenchmarkVideoModesFn.self)
  private static let fitDimensionsWithinSym = resolveSymbol(
    "filmic_fit_dimensions_within", as: FitDimensionsWithinFn.self)
  private static let focalLengthFromEquivalentMmSym = resolveSymbol(
    "filmic_focal_length_from_equivalent_mm", as: FocalLengthFromEquivalentMmFn.self)
  private static let buildLogDisplayCubeSym = resolveSymbol(
    "filmic_build_log_display_cube", as: BuildLogDisplayCubeFn.self)
  private static let setVideoRecordingActiveSym = resolveSymbol(
    "filmic_set_video_recording_active", as: SetWorkloadActiveFn.self)
  private static let setStillCaptureActiveSym = resolveSymbol(
    "filmic_set_still_capture_active", as: SetWorkloadActiveFn.self)
  private static let setLivePreviewThermalThrottledSym = resolveSymbol(
    "filmic_set_live_preview_thermal_throttled", as: SetWorkloadActiveFn.self)
  private static let livePreviewAdaptiveScaleSym = resolveSymbol(
    "filmic_live_preview_adaptive_scale", as: LivePreviewAdaptiveScaleFn.self)
  private static let resetLivePreviewAdaptiveScaleSym = resolveSymbol(
    "filmic_reset_live_preview_adaptive_scale", as: ResetLivePreviewAdaptiveScaleFn.self)
  private static let shouldPauseVideoDevelopmentSym = resolveSymbol(
    "filmic_should_pause_video_development", as: ShouldPauseVideoDevelopFn.self)
  private static let waitUntilVideoDevelopmentAllowedSym = resolveSymbol(
    "filmic_wait_until_video_development_allowed", as: WaitUntilVideoDevelopAllowedFn.self)
  private static let audioStretchCreateSym = resolveSymbol(
    "filmic_audio_stretch_session_create", as: AudioStretchCreateFn.self)
  private static let audioStretchPushPcm16Sym = resolveSymbol(
    "filmic_audio_stretch_session_push_pcm16", as: AudioStretchPushPcm16Fn.self)
  private static let audioStretchFlushPcm16Sym = resolveSymbol(
    "filmic_audio_stretch_session_flush_pcm16", as: AudioStretchFlushPcm16Fn.self)
  private static let audioStretchDestroySym = resolveSymbol(
    "filmic_audio_stretch_session_destroy", as: AudioStretchDestroyFn.self)
  private static let audioStretchFreePcm16Sym = resolveSymbol(
    "filmic_audio_stretch_pcm16_free", as: AudioStretchFreePcm16Fn.self)

  static func setVideoRecordingActive(_ active: Bool) {
    setVideoRecordingActiveSym?(active)
  }

  static func setStillCaptureActive(_ active: Bool) {
    setStillCaptureActiveSym?(active)
  }

  static func setLivePreviewThermalThrottled(_ throttled: Bool) {
    setLivePreviewThermalThrottledSym?(throttled)
  }

  static func livePreviewAdaptiveScale() -> Float {
    livePreviewAdaptiveScaleSym?() ?? 1.0
  }

  static func resetLivePreviewAdaptiveScale() {
    resetLivePreviewAdaptiveScaleSym?()
  }

  static func shouldPauseVideoDevelopment() -> Bool {
    shouldPauseVideoDevelopmentSym?() ?? false
  }

  @discardableResult
  static func waitUntilVideoDevelopmentAllowed(timeoutMs: UInt32 = 250) -> Bool {
    guard let fn = waitUntilVideoDevelopmentAllowedSym else { return true }
    return fn(timeoutMs)
  }

  private static func copyAndFreeAudioStretchOutput(
    ptr: UnsafeMutablePointer<Int16>?,
    count: Int
  ) -> [Int16] {
    guard let ptr = ptr, count > 0 else { return [] }
    defer { audioStretchFreePcm16Sym?(ptr, count) }
    return Array(UnsafeBufferPointer(start: ptr, count: count))
  }

  /// Creates a stateful zero-seam `tonband` PCM16 audio time-stretch session (`0.25...4.0`).
  /// Returns `0` when the C-ABI symbols are unavailable or arguments are rejected.
  static func createAudioStretchSession(
    sampleRateHz: Int,
    channels: Int,
    speed: Double
  ) -> UInt64 {
    guard sampleRateHz > 0, channels > 0, speed.isFinite,
      let createFn = audioStretchCreateSym,
      audioStretchPushPcm16Sym != nil,
      audioStretchFlushPcm16Sym != nil,
      audioStretchDestroySym != nil,
      audioStretchFreePcm16Sym != nil
    else {
      return 0
    }
    return createFn(UInt32(sampleRateHz), UInt32(channels), speed)
  }

  /// Pushes interleaved PCM16 samples into an active `tonband` stretch session.
  /// Returns `nil` on error, or `[]` while lookahead buffers are still priming.
  static func audioStretchPushPcm16(handle: UInt64, samples: [Int16]) -> [Int16]? {
    guard handle != 0, let fn = audioStretchPushPcm16Sym else { return nil }
    if samples.isEmpty { return [] }
    var outPtr: UnsafeMutablePointer<Int16>?
    var outLen = 0
    let ok = samples.withUnsafeBufferPointer { buf in
      fn(handle, buf.baseAddress, buf.count, &outPtr, &outLen)
    }
    guard ok else {
      if let ptr = outPtr, outLen > 0 {
        audioStretchFreePcm16Sym?(ptr, outLen)
      }
      return nil
    }
    return copyAndFreeAudioStretchOutput(ptr: outPtr, count: outLen)
  }

  /// Flushes remaining buffered frames from an active `tonband` stretch session.
  static func audioStretchFlushPcm16(handle: UInt64) -> [Int16]? {
    guard handle != 0, let fn = audioStretchFlushPcm16Sym else { return nil }
    var outPtr: UnsafeMutablePointer<Int16>?
    var outLen = 0
    guard fn(handle, &outPtr, &outLen) else {
      if let ptr = outPtr, outLen > 0 {
        audioStretchFreePcm16Sym?(ptr, outLen)
      }
      return nil
    }
    return copyAndFreeAudioStretchOutput(ptr: outPtr, count: outLen)
  }

  /// Destroys a `tonband` stretch session handle created by `createAudioStretchSession`.
  static func destroyAudioStretchSession(handle: UInt64) {
    guard handle != 0 else { return }
    audioStretchDestroySym?(handle)
  }

  static func fitDimensionsWithin(
    srcWidth: Int,
    srcHeight: Int,
    maxWidth: Int,
    maxHeight: Int,
    sensorOrientationDegrees: Int32 = 0
  ) -> (width: Int, height: Int) {
    var outW: UInt32 = 1
    var outH: UInt32 = 1
    if let fn = fitDimensionsWithinSym,
      fn(
        UInt32(max(1, srcWidth)),
        UInt32(max(1, srcHeight)),
        UInt32(max(1, maxWidth)),
        UInt32(max(1, maxHeight)),
        sensorOrientationDegrees,
        &outW,
        &outH
      )
    {
      return (Int(outW), Int(outH))
    }
    return (max(1, srcWidth), max(1, srcHeight))
  }

  static func focalLengthFromEquivalentMm(
    equivalentFocalMm: Double,
    sensorWidthMm: Double,
    sensorHeightMm: Double
  ) -> Double {
    guard let fn = focalLengthFromEquivalentMmSym else { return 4.5 }
    return fn(equivalentFocalMm, sensorWidthMm, sensorHeightMm)
  }

  /// Fills `out` (`edge³ × 4` floats) with the Log → display cube of the develop-session
  /// `transfer` code (`filmic_build_log_display_cube`); `false` when the engine rejects it.
  static func buildLogDisplayCube(transfer: UInt32, edge: Int, into out: inout [Float]) -> Bool {
    guard edge > 0, let fn = buildLogDisplayCubeSym else { return false }
    let count = out.count
    return out.withUnsafeMutableBufferPointer { ptr in
      fn(transfer, UInt32(edge), ptr.baseAddress, count)
    }
  }

  static func bgraToRgbAndPublishDirect(
    srcBase: UnsafePointer<UInt8>,
    srcByteCount: Int,
    srcWidth: Int,
    srcHeight: Int,
    srcRowStride: Int,
    targetWidth: Int,
    targetHeight: Int,
    sensorOrientationDegrees: Int32,
    mirrorHorizontal: Bool,
    cropFactor: Double
  ) -> Bool {
    guard let fn = bgraToRgbAndPublishSym else { return false }
    return fn(
      srcBase,
      srcByteCount,
      UInt32(srcWidth),
      UInt32(srcHeight),
      srcRowStride,
      nil,
      0,
      UInt32(targetWidth),
      UInt32(targetHeight),
      sensorOrientationDegrees,
      mirrorHorizontal,
      cropFactor
    )
  }

  static func bgraToRgbAndPublish(
    srcBase: UnsafePointer<UInt8>,
    srcByteCount: Int,
    srcWidth: Int,
    srcHeight: Int,
    srcRowStride: Int,
    dstRgb: inout [UInt8],
    targetWidth: Int,
    targetHeight: Int,
    sensorOrientationDegrees: Int32,
    mirrorHorizontal: Bool,
    cropFactor: Double
  ) -> Bool {
    guard let fn = bgraToRgbAndPublishSym else { return false }
    let dstCount = dstRgb.count
    return dstRgb.withUnsafeMutableBufferPointer { dstPtr in
      fn(
        srcBase,
        srcByteCount,
        UInt32(srcWidth),
        UInt32(srcHeight),
        srcRowStride,
        dstPtr.baseAddress,
        dstCount,
        UInt32(targetWidth),
        UInt32(targetHeight),
        sensorOrientationDegrees,
        mirrorHorizontal,
        cropFactor
      )
    }
  }

  static func cropScaleBgra(
    sourceBuffer: CVPixelBuffer,
    destBuffer: CVPixelBuffer,
    cropFactor: Double
  ) -> Bool {
    guard let fn = cropScaleBgraSym else { return false }
    let srcW = CVPixelBufferGetWidth(sourceBuffer)
    let srcH = CVPixelBufferGetHeight(sourceBuffer)
    let dstW = CVPixelBufferGetWidth(destBuffer)
    let dstH = CVPixelBufferGetHeight(destBuffer)
    guard srcW > 0, srcH > 0, dstW > 0, dstH > 0 else { return false }
    CVPixelBufferLockBaseAddress(sourceBuffer, .readOnly)
    CVPixelBufferLockBaseAddress(destBuffer, [])
    defer {
      CVPixelBufferUnlockBaseAddress(destBuffer, [])
      CVPixelBufferUnlockBaseAddress(sourceBuffer, .readOnly)
    }
    guard let srcRaw = CVPixelBufferGetBaseAddress(sourceBuffer),
      let dstRaw = CVPixelBufferGetBaseAddress(destBuffer)
    else {
      return false
    }
    let srcStride = CVPixelBufferGetBytesPerRow(sourceBuffer)
    let dstStride = CVPixelBufferGetBytesPerRow(destBuffer)
    let srcLen = max(srcStride * srcH, CVPixelBufferGetDataSize(sourceBuffer))
    let dstLen = max(dstStride * dstH, CVPixelBufferGetDataSize(destBuffer))
    return fn(
      srcRaw.assumingMemoryBound(to: UInt8.self),
      srcLen,
      UInt32(srcW),
      UInt32(srcH),
      srcStride,
      dstRaw.assumingMemoryBound(to: UInt8.self),
      dstLen,
      UInt32(dstW),
      UInt32(dstH),
      dstStride,
      cropFactor
    )
  }

  static func unpackRgbaToRgb(rgba: [UInt8], width: Int, height: Int) -> [UInt8] {
    let pixelCount = max(0, width * height)
    var rgb = [UInt8](repeating: 0, count: pixelCount * rgbChannels)
    guard pixelCount > 0, let fn = unpackRgbaToRgbSym else { return rgb }
    let ok = rgba.withUnsafeBufferPointer { srcPtr in
      rgb.withUnsafeMutableBufferPointer { dstPtr in
        fn(srcPtr.baseAddress, srcPtr.count, dstPtr.baseAddress, dstPtr.count)
      }
    }
    if !ok {
      NSLog("FilmicRustBridge: filmic_unpack_rgba_to_rgb returned false for %dx%d", width, height)
    }
    return rgb
  }

  static func fillSyntheticSceneRgb(width: Int, height: Int) -> [UInt8] {
    let safeW = max(1, width)
    let safeH = max(1, height)
    var rgb = [UInt8](repeating: 0, count: safeW * safeH * rgbChannels)
    guard let fn = fillSyntheticSceneRgbSym else { return rgb }
    let ok = rgb.withUnsafeMutableBufferPointer { dstPtr in
      fn(dstPtr.baseAddress, dstPtr.count, UInt32(safeW), UInt32(safeH))
    }
    if !ok {
      NSLog("FilmicRustBridge: filmic_fill_synthetic_scene_rgb returned false for %dx%d", safeW, safeH)
    }
    return rgb
  }

  @discardableResult
  static func gradeRgbWithRecipeJson(
    _ rgb: inout [UInt8],
    width: Int,
    height: Int,
    recipeJson: String = "",
    isHlg: Bool = false,
    frameSeed: Int32 = defaultFrameSeed,
    isAlreadyLogEncoded: Bool = true
  ) -> Bool {
    guard width > 0, height > 0, let fn = gradeRgbWithRecipeJsonSym else { return false }
    let byteCount = rgb.count
    let recipeBytes = Array(recipeJson.utf8)
    let ok = rgb.withUnsafeMutableBufferPointer { rgbPtr in
      recipeBytes.withUnsafeBufferPointer { jsonPtr in
        fn(
          rgbPtr.baseAddress,
          byteCount,
          UInt32(width),
          UInt32(height),
          jsonPtr.baseAddress,
          jsonPtr.count,
          isHlg,
          frameSeed,
          isAlreadyLogEncoded
        )
      }
    }
    if !ok {
      NSLog("FilmicRustBridge: filmic_grade_rgb_with_recipe_json returned false for %dx%d", width, height)
    }
    return ok
  }

  static func encodeRgbToBmp(rgb: [UInt8], width: Int, height: Int) -> Data {
    let safeW = max(1, width)
    let safeH = max(1, height)
    let rowStride = ((safeW * rgbChannels + (bmpRowAlignment - 1)) / bmpRowAlignment) * bmpRowAlignment
    let capacity = bmpHeaderBytes + rowStride * safeH
    var out = [UInt8](repeating: 0, count: capacity)
    guard let fn = encodeRgbToBmpSym else { return Data(out) }
    let written = rgb.withUnsafeBufferPointer { srcPtr in
      out.withUnsafeMutableBufferPointer { dstPtr in
        fn(
          srcPtr.baseAddress,
          srcPtr.count,
          UInt32(safeW),
          UInt32(safeH),
          dstPtr.baseAddress,
          dstPtr.count
        )
      }
    }
    return written > 0 ? Data(out.prefix(written)) : Data(out)
  }

  static func buildVideoXmpSidecar(
    recipeJson: String,
    logSource: String,
    width: Int,
    height: Int,
    fps: Int
  ) -> Data? {
    guard let fn = buildVideoXmpSidecarSym else { return nil }
    let recipeBytes = Array(recipeJson.utf8)
    let logBytes = Array(logSource.utf8)
    let capacity = max(xmpInitialBufferBytes, recipeBytes.count * 2 + xmpInitialBufferBytes)
    var out = [UInt8](repeating: 0, count: capacity)
    let written = recipeBytes.withUnsafeBufferPointer { rPtr in
      logBytes.withUnsafeBufferPointer { lPtr in
        out.withUnsafeMutableBufferPointer { outPtr in
          fn(
            rPtr.baseAddress,
            rPtr.count,
            lPtr.baseAddress,
            lPtr.count,
            UInt32(max(1, width)),
            UInt32(max(1, height)),
            UInt32(max(1, fps)),
            outPtr.baseAddress,
            outPtr.count
          )
        }
      }
    }
    return written > 0 ? Data(out.prefix(written)) : nil
  }

  static func parseSyntheticMp4Header(
    data: Data
  ) -> (width: Int, height: Int, fps: Int, durationMs: Int, orientationDegrees: Int)? {
    guard let fn = parseSyntheticMp4HeaderSym, !data.isEmpty else { return nil }
    var fields = [Int32](repeating: 0, count: mp4HeaderFieldCount)
    let ok = data.withUnsafeBytes { rawBuf -> Bool in
      guard let base = rawBuf.baseAddress?.assumingMemoryBound(to: UInt8.self) else {
        return false
      }
      return fields.withUnsafeMutableBufferPointer { outPtr in
        fn(base, rawBuf.count, outPtr.baseAddress)
      }
    }
    guard ok else { return nil }
    return (
      Int(fields[0]),
      Int(fields[1]),
      Int(fields[2]),
      Int(fields[3]),
      Int(fields[4])
    )
  }

  static func planAndBenchmarkVideoModes(
    hardwareFormats: [(width: Int, height: Int, maxFps: Int)],
    canExport4k: Bool,
    canExport1080p: Bool,
    canExport720p: Bool
  ) -> [[String: Any]] {
    guard let fn = planAndBenchmarkVideoModesSym else { return [] }
    var flatFormats: [UInt32] = []
    flatFormats.reserveCapacity(hardwareFormats.count * 3)
    for fmt in hardwareFormats {
      flatFormats.append(UInt32(max(0, fmt.width)))
      flatFormats.append(UInt32(max(0, fmt.height)))
      flatFormats.append(UInt32(max(0, fmt.maxFps)))
    }
    var outEntries = [Double](repeating: 0.0, count: maxBenchmarkModes * benchmarkFieldStride)
    let modeCount = flatFormats.withUnsafeBufferPointer { fmtPtr in
      outEntries.withUnsafeMutableBufferPointer { outPtr in
        fn(
          fmtPtr.baseAddress,
          hardwareFormats.count,
          canExport4k,
          canExport1080p,
          canExport720p,
          outPtr.baseAddress,
          outPtr.count
        )
      }
    }
    var results: [[String: Any]] = []
    results.reserveCapacity(modeCount)
    for idx in 0..<modeCount {
      let base = idx * benchmarkFieldStride
      let w = Int(outEntries[base])
      let h = Int(outEntries[base + 1])
      let fps = Int(outEntries[base + 2])
      let measuredMs = outEntries[base + 3]
      let budgetMs = outEntries[base + 4]
      let dropped = Int(outEntries[base + 5])
      let sustainable = outEntries[base + 6] > 0.5
      let modeLabel = "\(h)p\(fps)"
      results.append([
        "mode": modeLabel,
        FilmicCameraKey.width: w,
        FilmicCameraKey.height: h,
        FilmicCameraKey.fps: fps,
        FilmicCameraKey.measuredFrameMs: measuredMs,
        "budgetFrameMs": budgetMs,
        "supported": sustainable,
        FilmicCameraKey.droppedFrames: dropped,
        FilmicCameraKey.isSustainable: sustainable,
      ])
    }
    return results
  }
}
