import AVFoundation

/// Requested Apple Log video mode of the capture session: the clip size and frame rate the
/// recorder will ask for.
struct FilmicVideoModeRequest: Equatable {
  let width: Int
  let height: Int
  let fps: Int
}

/// One capture format as the Apple Log format picker sees it (pure data, testable without a
/// camera).
struct FilmicLogFormatCandidate: Equatable {
  let width: Int
  let height: Int
  let maxFrameRate: Double
  let supportsAppleLog: Bool
  let isTenBit: Bool
  let prefersChroma420: Bool

  init(
    width: Int,
    height: Int,
    maxFrameRate: Double,
    supportsAppleLog: Bool,
    isTenBit: Bool,
    prefersChroma420: Bool = true
  ) {
    self.width = width
    self.height = height
    self.maxFrameRate = maxFrameRate
    self.supportsAppleLog = supportsAppleLog
    self.isTenBit = isTenBit
    self.prefersChroma420 = prefersChroma420
  }
}

/// Picks the device format an Apple Log recording runs in (no `AVCaptureDevice` dependency).
enum FilmicAppleLogFormatPicker {
  /// Relative aspect-ratio slack when matching the requested clip shape.
  static let aspectTolerance = 0.01
  /// Frame-rate ranges report rates like 29.97 for 30 fps formats.
  static let frameRateTolerance = 0.1

  /// Index of the format for a `width`×`height` Apple Log clip at `fps`: among 10-bit Apple Log
  /// formats reaching `fps`, prefer the clip's aspect ratio, then the smallest format covering
  /// the clip size (4:2:0 readout before 4:2:2, lowest maximum frame rate first), else the
  /// largest one. `nil` when no format records Apple Log at `fps`.
  static func pick(_ candidates: [FilmicLogFormatCandidate], width: Int, height: Int, fps: Int)
    -> Int?
  {
    let longEdge = max(1, max(width, height))
    let shortEdge = max(1, min(width, height))
    let usable = candidates.indices.filter { index in
      let candidate = candidates[index]
      return candidate.supportsAppleLog && candidate.isTenBit
        && candidate.maxFrameRate + frameRateTolerance >= Double(fps)
    }
    func long(_ index: Int) -> Int { max(candidates[index].width, candidates[index].height) }
    func short(_ index: Int) -> Int { max(1, min(candidates[index].width, candidates[index].height)) }
    func area(_ index: Int) -> Int { candidates[index].width * candidates[index].height }
    let aspect = Double(longEdge) / Double(shortEdge)
    let sameShape = usable.filter { index in
      abs(Double(long(index)) / Double(short(index)) - aspect) <= aspectTolerance * aspect
    }
    let pool = sameShape.isEmpty ? usable : sameShape
    let covering = pool.filter { long($0) >= longEdge && short($0) >= shortEdge }
    if let best = covering.min(by: { lhs, rhs in
      if area(lhs) != area(rhs) {
        return area(lhs) < area(rhs)
      }
      if candidates[lhs].prefersChroma420 != candidates[rhs].prefersChroma420 {
        return candidates[lhs].prefersChroma420
      }
      return candidates[lhs].maxFrameRate < candidates[rhs].maxFrameRate
    }) {
      return best
    }
    return pool.max(by: { lhs, rhs in
      if area(lhs) != area(rhs) {
        return area(lhs) < area(rhs)
      }
      return !candidates[lhs].prefersChroma420 && candidates[rhs].prefersChroma420
    })
  }
}

/// Apple Log video mode of the shared capture session (iOS 17+).
///
/// The device runs an Apple Log format and color space and the video data output delivers
/// 10-bit Log frames, which the recorder writes untouched (fastest path, full Log latitude
/// kept for grading in post) and the preview maps through `FilmicLogDisplayCube`. Apple Log
/// disables `AVCapturePhotoOutput`, so stills come from video frames while it is active.
enum FilmicAppleLogMode {
  static let logPixelFormat = kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
  static let logCandidatePixelFormats: [OSType] = [
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_422YpCbCr10BiPlanarVideoRange,
    kCVPixelFormatType_422YpCbCr10BiPlanarFullRange,
  ]
  static let chroma420Subtypes: Set<OSType> = [
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
  ]
  static let photoPixelFormat = kCVPixelFormatType_32BGRA

  static func candidates(of device: AVCaptureDevice) -> [FilmicLogFormatCandidate] {
    device.formats.map { format in
      let dims = CMVideoFormatDescriptionGetDimensions(format.formatDescription)
      let subtype = CMFormatDescriptionGetMediaSubType(format.formatDescription)
      let supportsLog: Bool
      if #available(iOS 17.0, *) {
        supportsLog = format.supportedColorSpaces.contains(.appleLog)
      } else {
        supportsLog = false
      }
      // Every AVCaptureDevice.Format supporting `.appleLog` runs a 10-bit BT.2020 Log pipe once
      // `activeColorSpace = .appleLog` is selected, even when its base formatDescription lists
      // `420v`, `420f`, `xf20`, or `x422` instead of `x420`.
      let isTenBit = supportsLog || logCandidatePixelFormats.contains(subtype)
      return FilmicLogFormatCandidate(
        width: Int(dims.width),
        height: Int(dims.height),
        maxFrameRate: format.videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0,
        supportsAppleLog: supportsLog,
        isTenBit: isTenBit,
        prefersChroma420: chroma420Subtypes.contains(subtype))
    }
  }

  /// `true` when any format of `device` can record Apple Log.
  static func isSupported(by device: AVCaptureDevice) -> Bool {
    guard #available(iOS 17.0, *) else { return false }
    return device.formats.contains { $0.supportedColorSpaces.contains(.appleLog) }
  }

  /// `true` while `device` runs in the Apple Log color space.
  static func isActive(on device: AVCaptureDevice) -> Bool {
    guard #available(iOS 17.0, *) else { return false }
    return device.activeColorSpace == .appleLog
  }

  /// `true` when `output` is configured for 10-bit Log frames.
  static func deliversLogFrames(_ output: AVCaptureVideoDataOutput) -> Bool {
    guard
      let current =
        (output.videoSettings?[kCVPixelBufferPixelFormatTypeKey as String] as? NSNumber)?.uint32Value
    else {
      return false
    }
    return logCandidatePixelFormats.contains(current)
  }

  static func format(for device: AVCaptureDevice, request: FilmicVideoModeRequest)
    -> AVCaptureDevice.Format?
  {
    let picked = FilmicAppleLogFormatPicker.pick(
      candidates(of: device), width: request.width, height: request.height, fps: request.fps
    ).map { device.formats[$0] }
    if picked == nil {
      NSLog(
        "FilmicAppleLogMode: no Apple Log format on %@ for %dx%d@%d",
        device.localizedName, request.width, request.height, request.fps)
    }
    return picked
  }

  /// Switches `device` to `format` in Apple Log at `fps`. Runs inside the caller's
  /// `beginConfiguration`/`commitConfiguration`; the video output's 10-bit frames are selected
  /// in a following transaction (`selectFrames`), once the session lists them.
  static func applyFormat(
    _ format: AVCaptureDevice.Format,
    fps: Int,
    device: AVCaptureDevice,
    session: AVCaptureSession,
    photoOutput: AVCapturePhotoOutput
  ) throws {
    if #available(iOS 14.3, *) {
      photoOutput.isAppleProRAWEnabled = false
    }
    session.automaticallyConfiguresCaptureDeviceForWideColor = false
    if session.sessionPreset != .inputPriority, session.canSetSessionPreset(.inputPriority) {
      session.sessionPreset = .inputPriority
    }
    do {
      try device.lockForConfiguration()
    } catch {
      restorePhotoFormat(device: device, session: session)
      throw FilmicCameraError.sessionConfigureFailed(
        "lockForConfiguration failed: \(error.localizedDescription)")
    }
    device.activeFormat = format
    if #available(iOS 17.0, *) {
      device.activeColorSpace = .appleLog
    }
    let rawFrameDuration = CMTime(value: 1, timescale: CMTimeScale(max(1, fps)))
    let clampedFrameDuration: CMTime
    if let range = format.videoSupportedFrameRateRanges.first(where: {
      Double(fps) >= $0.minFrameRate - FilmicAppleLogFormatPicker.frameRateTolerance
        && Double(fps) <= $0.maxFrameRate + FilmicAppleLogFormatPicker.frameRateTolerance
    }) ?? format.videoSupportedFrameRateRanges.first {
      let durationRange = CMTimeRangeFromTimeToTime(
        start: range.minFrameDuration,
        end: range.maxFrameDuration
      )
      clampedFrameDuration = CMTimeClampToRange(rawFrameDuration, range: durationRange)
    } else {
      clampedFrameDuration = rawFrameDuration
    }
    device.activeVideoMinFrameDuration = clampedFrameDuration
    device.activeVideoMaxFrameDuration = clampedFrameDuration
    device.unlockForConfiguration()
    let dims = CMVideoFormatDescriptionGetDimensions(format.formatDescription)
    let subtype = CMFormatDescriptionGetMediaSubType(format.formatDescription)
    NSLog(
      "FilmicAppleLogMode: armed %dx%d@%d subtype=0x%08x colorSpace=%ld",
      dims.width, dims.height, fps, subtype, device.activeColorSpace.rawValue)
  }

  /// Returns the device to the photo preset with automatic wide color. Runs inside the caller's
  /// configuration transaction; BGRA frames and full-resolution stills follow via
  /// `selectFrames`.
  static func restorePhotoFormat(device: AVCaptureDevice, session: AVCaptureSession) {
    do {
      try device.lockForConfiguration()
      // Leaving `.appleLog` immediately re-enables `AVCapturePhotoOutput`'s connection before
      // switching back to `.photo`.
      if #available(iOS 17.0, *), device.activeColorSpace == .appleLog {
        let fallbackColorSpace: AVCaptureColorSpace =
          device.activeFormat.supportedColorSpaces.contains(.P3_D65) ? .P3_D65 : .sRGB
        device.activeColorSpace = fallbackColorSpace
      }
      // `invalid` returns both durations to the active format's defaults.
      device.activeVideoMinFrameDuration = .invalid
      device.activeVideoMaxFrameDuration = .invalid
      device.videoZoomFactor = FilmicCaptureConstants.minCropFactor
      device.unlockForConfiguration()
    } catch {
      NSLog(
        "FilmicAppleLogMode: frame rate reset skipped (lockForConfiguration failed: %@)",
        error.localizedDescription)
    }
    session.automaticallyConfiguresCaptureDeviceForWideColor = true
    if session.canSetSessionPreset(.photo) {
      session.sessionPreset = .photo
    }
  }

  /// Selects 10-bit Log frames (`log`) or BGRA preview frames on `output`. Returns `false` when
  /// the session does not offer 10-bit frames for the active format (nothing is changed then).
  /// Runs inside the caller's configuration transaction.
  static func selectFrames(log: Bool, on output: AVCaptureVideoDataOutput) -> Bool {
    let available = output.availableVideoPixelFormatTypes
    let chosen: OSType? =
      log
      ? logCandidatePixelFormats.first(where: { available.contains($0) })
      : (available.contains(photoPixelFormat) ? photoPixelFormat : nil)
    guard let pixelFormat = chosen else {
      NSLog(
        "FilmicAppleLogMode: log=%d pixel format unavailable (offered: %@)", log ? 1 : 0,
        available.map { String($0) }.joined(separator: ","))
      return false
    }
    let current =
      (output.videoSettings?[kCVPixelBufferPixelFormatTypeKey as String] as? NSNumber)?.uint32Value
    if current != pixelFormat {
      output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: Int(pixelFormat)]
    }
    return true
  }

  /// Sets the camera's own (ISP) zoom, clamped to what the active format allows, and returns
  /// the applied zoom factor (`A4`). Apple Log frames are recorded untouched, so digital zoom
  /// happens once in the camera ISP while software `cropFactor` stays `1.0`.
  @discardableResult
  static func setDeviceZoom(_ factor: Double, on device: AVCaptureDevice) throws -> Double {
    let safeFactor = factor.isFinite ? max(FilmicCaptureConstants.minCropFactor, factor) : FilmicCaptureConstants.minCropFactor
    let clamped = min(
      max(CGFloat(safeFactor), device.minAvailableVideoZoomFactor),
      device.maxAvailableVideoZoomFactor
    )
    do {
      try device.lockForConfiguration()
    } catch {
      throw FilmicCameraError.captureFailed(
        "lockForConfiguration failed: \(error.localizedDescription)")
    }
    device.videoZoomFactor = clamped
    device.unlockForConfiguration()
    return Double(clamped)
  }

  /// Resets `device.videoZoomFactor` back to `1.0` (`minAvailableVideoZoomFactor`) whenever
  /// software crop routing is active (Photo / SDR Video modes, or after iOS 18+ Camera Control
  /// `AVCaptureSystemZoomSlider` hardware adjustments) so hardware zoom and software crop never
  /// multiply into `zoom²` (`A4`).
  static func resetDeviceZoomIfNeeded(on device: AVCaptureDevice) {
    let unzoomed = max(
      CGFloat(FilmicCaptureConstants.minCropFactor),
      device.minAvailableVideoZoomFactor
    )
    guard abs(device.videoZoomFactor - unzoomed) > 1e-4 else {
      return
    }
    do {
      try device.lockForConfiguration()
      device.videoZoomFactor = unzoomed
      device.unlockForConfiguration()
    } catch {
      NSLog(
        "FilmicAppleLogMode: resetDeviceZoomIfNeeded skipped (lockForConfiguration failed: %@)",
        error.localizedDescription
      )
    }
  }
}
