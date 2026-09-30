import AVFoundation
import ImageIO

/// Manual ISO / shutter shifted by an EV stop, clamped to the active format.
struct ManualExposure {
  let duration: CMTime
  let iso: Float

  /// `nil` when the device has no custom exposure mode (auto exposure stays on).
  static func clamped(for device: AVCaptureDevice, request: StillRequest, evStop: Double)
    -> ManualExposure?
  {
    guard device.isExposureModeSupported(.custom) else {
      return nil
    }
    let format = device.activeFormat
    let seconds = request.shutterSpeedS * pow(FilmicIosCaptureConstants.evBase, evStop)
    let clampedSeconds = min(
      max(seconds, CMTimeGetSeconds(format.minExposureDuration)),
      CMTimeGetSeconds(format.maxExposureDuration))
    let clampedIso = min(max(Float(request.iso), format.minISO), format.maxISO)
    return ManualExposure(
      duration: CMTime(
        seconds: clampedSeconds, preferredTimescale: FilmicIosCaptureConstants.exposureTimescale),
      iso: clampedIso)
  }
}

/// What a capture attempt produces: container, tier and settings.
struct StillPlan {
  let kind: NegativeKind
  let tier: CaptureTier
  let settings: AVCapturePhotoSettings
  /// Applied through `setExposureModeCustom` before a single capture;
  /// brackets carry per-frame exposures in their settings instead.
  let singleExposure: ManualExposure?
  let expectedFrames: Int
  let fallbackReason: String?
}

/// Builds photo settings and runs captures on the live session.
///
/// RAW is tried first (ProRAW for single frames when enabled, Bayer RAW for
/// brackets); the only degradation is RAW → hardware JPEG, reported as the
/// JPEG tier with a reason. Preview frames are never returned as photos.
final class FilmicStillCapture {
  private let queue: DispatchQueue
  private var inFlight: [Int64: StillCaptureProcessor] = [:]

  init(queue: DispatchQueue) {
    self.queue = queue
  }

  /// Must be called on `queue`.
  func capture(
    active: ActiveCameraSession, request: StillRequest,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let cache: FilmicCaptureCache
    do {
      cache = try FilmicCaptureCache.appDefault()
    } catch {
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)))
      return
    }
    guard request.mode.wantsRaw else {
      runJpeg(active: active, request: request, cache: cache, reason: nil, completion: completion)
      return
    }
    let rawPlan: StillPlan
    do {
      rawPlan = try makeRawPlan(active: active, request: request)
    } catch {
      let typed = FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)
      runJpeg(
        active: active, request: request, cache: cache,
        reason: "\(typed.message); captured hardware JPEG", completion: completion)
      return
    }
    run(plan: rawPlan, active: active, request: request, cache: cache) { result in
      switch result {
      case .success:
        completion(result)
      case .failure(let error):
        self.runJpeg(
          active: active, request: request, cache: cache,
          reason: "RAW capture failed (\(error.message)); captured hardware JPEG",
          completion: completion)
      }
    }
  }

  private func runJpeg(
    active: ActiveCameraSession, request: StillRequest, cache: FilmicCaptureCache,
    reason: String?, completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let plan: StillPlan
    do {
      plan = try makeJpegPlan(active: active, request: request, reason: reason)
    } catch {
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)))
      return
    }
    run(plan: plan, active: active, request: request, cache: cache, completion: completion)
  }

  private func run(
    plan: StillPlan, active: ActiveCameraSession, request: StillRequest,
    cache: FilmicCaptureCache,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let uniqueId = plan.settings.uniqueID
    let processor = StillCaptureProcessor(
      kind: plan.kind, expectedFrames: plan.expectedFrames, orientation: request.orientation,
      cache: cache
    ) { result, dimensions in
      self.queue.async {
        self.inFlight[uniqueId] = nil
        completion(
          result.map { negatives in
            CapturePayload(
              tier: plan.tier, width: Int(dimensions.width), height: Int(dimensions.height),
              deviceMake: FilmicCaptureConstants.deviceMake, deviceModel: active.deviceModel,
              negatives: negatives, lensFacing: active.facing,
              sensorOrientationDegrees: active.facing.sensorOrientationDegrees,
              fallbackReason: plan.fallbackReason)
          })
      }
    }
    inFlight[uniqueId] = processor
    let fire = { active.photoOutput.capturePhoto(with: plan.settings, delegate: processor) }
    guard let exposure = plan.singleExposure else {
      fire()
      return
    }
    do {
      try active.device.lockForConfiguration()
    } catch {
      inFlight[uniqueId] = nil
      completion(.failure(.captureFailed("Cannot lock device: \(error.localizedDescription)")))
      return
    }
    active.device.setExposureModeCustom(duration: exposure.duration, iso: exposure.iso) { _ in
      self.queue.async(execute: fire)
    }
    active.device.unlockForConfiguration()
  }

  private func makeRawPlan(active: ActiveCameraSession, request: StillRequest) throws -> StillPlan {
    let output = active.photoOutput
    if request.mode.isBurst {
      guard let bayer = FilmicRawFormats.bayer(in: output) else {
        throw FilmicCameraError.captureFailed("No Bayer RAW format for a bracketed burst")
      }
      let frames = request.mode.evStops
      guard frames.count <= output.maxBracketedCapturePhotoCount else {
        throw FilmicCameraError.captureFailed(
          "Burst needs \(frames.count) frames; device allows \(output.maxBracketedCapturePhotoCount)"
        )
      }
      let bracketed = frames.map { evStop in
        bracketSetting(device: active.device, request: request, evStop: evStop)
      }
      let settings = AVCapturePhotoBracketSettings(
        rawPixelFormatType: bayer, processedFormat: nil, bracketedSettings: bracketed)
      applyResolution(settings, output: output)
      return StillPlan(
        kind: .dng, tier: .hardwareBayerBurst16, settings: settings, singleExposure: nil,
        expectedFrames: frames.count, fallbackReason: nil)
    }
    guard let format = FilmicRawFormats.preferredSingle(in: output) else {
      throw FilmicCameraError.captureFailed("Camera exposes no RAW photo format")
    }
    let settings = AVCapturePhotoSettings(rawPixelFormatType: format)
    applyResolution(settings, output: output)
    return StillPlan(
      kind: .dng, tier: .hardwareRaw16Dng, settings: settings,
      singleExposure: ManualExposure.clamped(for: active.device, request: request, evStop: 0),
      expectedFrames: 1, fallbackReason: nil)
  }

  private func makeJpegPlan(active: ActiveCameraSession, request: StillRequest, reason: String?)
    throws -> StillPlan
  {
    let output = active.photoOutput
    guard output.availablePhotoCodecTypes.contains(.jpeg) else {
      throw FilmicCameraError.captureFailed("Photo output has no JPEG codec")
    }
    let settings = AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg])
    applyResolution(settings, output: output)
    return StillPlan(
      kind: .jpeg, tier: .hardwareJpegFallback, settings: settings,
      singleExposure: ManualExposure.clamped(for: active.device, request: request, evStop: 0),
      expectedFrames: 1, fallbackReason: reason)
  }

  private func bracketSetting(device: AVCaptureDevice, request: StillRequest, evStop: Double)
    -> AVCaptureBracketedStillImageSettings
  {
    guard let exposure = ManualExposure.clamped(for: device, request: request, evStop: evStop)
    else {
      return AVCaptureAutoExposureBracketedStillImageSettings.autoExposureSettings(
        exposureTargetBias: Float(evStop))
    }
    return AVCaptureManualExposureBracketedStillImageSettings.manualExposureSettings(
      exposureDuration: exposure.duration, iso: exposure.iso)
  }

  private func applyResolution(_ settings: AVCapturePhotoSettings, output: AVCapturePhotoOutput) {
    if #available(iOS 16.0, *) {
      settings.maxPhotoDimensions = output.maxPhotoDimensions
    } else {
      settings.isHighResolutionPhotoEnabled = output.isHighResolutionCaptureEnabled
    }
  }
}

/// RAW pixel-format selection on a configured photo output.
enum FilmicRawFormats {
  /// Prefers true uncompressed/lossless Bayer CFA (`isBayerRAWPixelFormat`)
  /// over Apple ProRAW linear DNG so captures are genuine RAW and compatible
  /// with filmic's Bayer demosaicing pipeline and standard Bayer decoders (S11.4).
  /// Falls back to ProRAW or any available RAW format if true Bayer is not exposed.
  static func preferredSingle(in output: AVCapturePhotoOutput) -> OSType? {
    if let bayerFormat = bayer(in: output) {
      return bayerFormat
    }
    if #available(iOS 14.3, *), output.isAppleProRAWEnabled,
      let proRaw = output.availableRawPhotoPixelFormatTypes.first(
        where: AVCapturePhotoOutput.isAppleProRAWPixelFormat)
    {
      return proRaw
    }
    return output.availableRawPhotoPixelFormatTypes.first
  }

  /// Bayer RAW (brackets and filmic Bayer darkroom require true Bayer CFA).
  static func bayer(in output: AVCapturePhotoOutput) -> OSType? {
    if #available(iOS 14.3, *) {
      return output.availableRawPhotoPixelFormatTypes.first(
        where: AVCapturePhotoOutput.isBayerRAWPixelFormat)
    }
    return output.availableRawPhotoPixelFormatTypes.first
  }
}
