import AVFoundation
import ImageIO

/// Manual ISO / shutter shifted by an EV stop, clamped to the active format.
struct ManualExposure {
  let duration: CMTime
  let iso: Float

  /// `nil` when auto exposure should remain untouched:
  /// - Single-frame captures (`!request.mode.isBurst`, `evStop == 0`) return a custom exposure
  ///   ONLY when `isManualExposureActive` is `true`, preserving iOS Zero Shutter Lag when
  ///   `ActiveCameraSession` manages auto or bounded auto exposure.
  /// - Bracketed bursts (`request.mode.isBurst`) return homogeneous manual exposures whenever
  ///   manual exposure, bounded `.custom` exposure, or `request.enforceBoundedExposure` is active.
  static func clamped(
    for device: AVCaptureDevice,
    request: StillRequest,
    evStop: Double,
    isManualExposureActive: Bool,
    isBoundedCustomExposureActive: Bool
  ) -> ManualExposure? {
    let shouldApplyCustomExposure: Bool
    if !request.mode.isBurst && evStop == 0.0 {
      shouldApplyCustomExposure = isManualExposureActive
    } else {
      shouldApplyCustomExposure =
        isManualExposureActive
        || isBoundedCustomExposureActive
        || device.exposureMode == .custom
        || request.enforceBoundedExposure
    }
    guard shouldApplyCustomExposure, device.isExposureModeSupported(.custom) else {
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
  private var pendingFocusGates: [Int64: PreCaptureFocusWaitHandle] = [:]

  init(queue: DispatchQueue) {
    self.queue = queue
  }

  private static func isSceneLowLight(device: AVCaptureDevice) -> Bool {
    let expSec = CMTimeGetSeconds(device.exposureDuration)
    return (device.iso.isFinite && device.iso >= FilmicCaptureConstants.lowLightReferenceIsoThreshold)
      || (expSec.isFinite && expSec >= FilmicCaptureConstants.lowLightReferenceExposureSeconds)
  }

  /// Must be called on `queue`.
  func capture(
    active: ActiveCameraSession, request: StillRequest,
    onSensorCaptureFinished: (() -> Void)? = nil,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let cache: FilmicCaptureCache
    do {
      cache = try FilmicCaptureCache.appDefault()
    } catch {
      active.clearShutterCapturePending()
      FilmicRustBridge.setStillCaptureActive(false)
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)))
      return
    }
    guard request.mode.wantsRaw else {
      runJpeg(
        active: active, request: request, cache: cache, reason: nil,
        onSensorCaptureFinished: onSensorCaptureFinished, completion: completion)
      return
    }
    let rawPlan: StillPlan
    do {
      rawPlan = try makeRawPlan(
        active: active,
        request: request,
        preferMaxResolution: request.preferMaxResolution
      )
    } catch {
      let typed = FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)
      runJpeg(
        active: active, request: request, cache: cache,
        reason: "\(typed.message); captured hardware JPEG",
        onSensorCaptureFinished: onSensorCaptureFinished, completion: completion)
      return
    }
    let canFallbackToStandardBayerRaw =
      request.preferMaxResolution
      && !request.mode.isBurst
      && FilmicRawFormats.proRaw(in: active.photoOutput) != nil
      && FilmicRawFormats.bayer(in: active.photoOutput) != nil
    run(
      plan: rawPlan, active: active, request: request, cache: cache,
      onSensorCaptureFinished: onSensorCaptureFinished
    ) { result in
      switch result {
      case .success:
        completion(result)
      case .failure(let error):
        if case .notActive = error {
          active.clearShutterCapturePending()
          completion(.failure(error))
          return
        }
        guard active.configured.session.isRunning else {
          active.clearShutterCapturePending()
          completion(.failure(.notActive))
          return
        }
        if canFallbackToStandardBayerRaw {
          do {
            let standardRawPlan = try self.makeRawPlan(
              active: active,
              request: request,
              preferMaxResolution: false
            )
            NSLog(
              "FilmicStillCapture: max-resolution ProRAW failed (%@); retrying 12MP Bayer RAW",
              error.message
            )
            self.run(
              plan: standardRawPlan, active: active, request: request, cache: cache,
              onSensorCaptureFinished: onSensorCaptureFinished
            ) {
              fallbackResult in
              switch fallbackResult {
              case .success:
                completion(fallbackResult)
              case .failure(let bayerError):
                if case .notActive = bayerError {
                  active.clearShutterCapturePending()
                  completion(.failure(bayerError))
                  return
                }
                guard active.configured.session.isRunning else {
                  active.clearShutterCapturePending()
                  completion(.failure(.notActive))
                  return
                }
                self.runJpeg(
                  active: active, request: request, cache: cache,
                  reason: "RAW capture failed (\(bayerError.message)); captured hardware JPEG",
                  onSensorCaptureFinished: onSensorCaptureFinished,
                  completion: completion)
              }
            }
            return
          } catch let fallbackPlanError {
            NSLog(
              "FilmicStillCapture: 12MP Bayer RAW fallback plan failed: %@",
              String(describing: fallbackPlanError)
            )
          }
        }
        self.runJpeg(
          active: active, request: request, cache: cache,
          reason: "RAW capture failed (\(error.message)); captured hardware JPEG",
          onSensorCaptureFinished: onSensorCaptureFinished,
          completion: completion)
      }
    }
  }

  private func runJpeg(
    active: ActiveCameraSession, request: StillRequest, cache: FilmicCaptureCache,
    reason: String?, onSensorCaptureFinished: (() -> Void)?,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let plan: StillPlan
    do {
      plan = try makeJpegPlan(active: active, request: request, reason: reason)
    } catch {
      active.clearShutterCapturePending()
      FilmicRustBridge.setStillCaptureActive(false)
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.captureFailed)))
      return
    }
    run(
      plan: plan, active: active, request: request, cache: cache,
      onSensorCaptureFinished: onSensorCaptureFinished, completion: completion)
  }

  private func run(
    plan: StillPlan, active: ActiveCameraSession, request: StillRequest,
    cache: FilmicCaptureCache, onSensorCaptureFinished: (() -> Void)?,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    active.notifyShutterCaptureStarting()
    FilmicRustBridge.setStillCaptureActive(true)
    let uniqueId = plan.settings.uniqueID
    let effectiveFlash = request.flashMode != .off
      ? request.flashMode
      : active.flashConfiguration.flashMode
    let onSensorFinished = {
      active.clearShutterCapturePending()
      onSensorCaptureFinished?()
    }
    let processor = StillCaptureProcessor(
      kind: plan.kind, expectedFrames: plan.expectedFrames, orientation: request.orientation,
      cache: cache, onSensorCaptureFinished: onSensorFinished
    ) { result, dimensions in
      self.queue.async {
        self.inFlight[uniqueId] = nil
        self.pendingFocusGates[uniqueId] = nil
        active.clearShutterCapturePending()
        if (plan.singleExposure != nil || plan.settings.flashMode != .off)
          && !active.isManualExposureActive
        {
          active.enforceBoundedAutoExposureIfNeeded()
        }
        active.restorePostCaptureAeAfIfNeeded()
        let constituent = FilmicCameraDevices.resolveActiveConstituentTelemetry(for: active.device)
        completion(
          result.map { negatives in
            CapturePayload(
              tier: plan.tier, width: Int(dimensions.width), height: Int(dimensions.height),
              deviceMake: FilmicCaptureConstants.deviceMake, deviceModel: active.deviceModel,
              negatives: negatives, lensFacing: active.facing,
              sensorOrientationDegrees: active.facing.sensorOrientationDegrees,
              fallbackReason: plan.fallbackReason,
              cameraId: active.device.uniqueID,
              activePhysicalCameraId: constituent.activePhysicalCameraId,
              apertureFNumber: constituent.apertureFNumber)
          })
      }
    }
    inFlight[uniqueId] = processor
    let afAssistActive =
      active.isAfAssistPulseActive
      || effectiveFlash.wantsStillStrobe
      || active.flashConfiguration.afAssistLight.isEnabled
    let lowLight = Self.isSceneLowLight(device: active.device)
    let proceedAfterAfGate = { [weak self] in
      guard let self = self else {
        active.clearShutterCapturePending()
        FilmicRustBridge.setStillCaptureActive(false)
        completion(.failure(.notActive))
        return
      }
      self.pendingFocusGates[uniqueId] = nil
      if !effectiveFlash.isContinuousTorch {
        active.disarmAfAssistPulse()
      }
      self.submitPhotoCaptureAfterFocusGate(
        plan: plan,
        active: active,
        uniqueId: uniqueId,
        processor: processor,
        completion: completion
      )
    }
    if let gate = PreCaptureFocusWaitHandle.waitIfAdjusting(
      device: active.device,
      duringVideoRecording: active.isVideoRecordingActive,
      manualFocusActive: active.isManualFocusActive,
      afAssistActive: afAssistActive,
      sceneIsLowLight: lowLight,
      on: queue,
      proceed: proceedAfterAfGate
    ) {
      pendingFocusGates[uniqueId] = gate
    }
  }

  private func submitPhotoCaptureAfterFocusGate(
    plan: StillPlan,
    active: ActiveCameraSession,
    uniqueId: Int64,
    processor: StillCaptureProcessor,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let fire = {
      guard active.configured.session.isRunning else {
        self.inFlight[uniqueId] = nil
        active.clearShutterCapturePending()
        FilmicRustBridge.setStillCaptureActive(false)
        completion(.failure(.notActive))
        return
      }
      active.photoOutput.capturePhoto(with: plan.settings, delegate: processor)
    }
    let needsFlashExposureReset =
      plan.settings.flashMode != .off
      && !active.isManualExposureActive
      && (active.device.exposureMode == .custom
        || (active.device.exposureMode == .locked && !active.aeAfExplicitlyLocked))
    if needsFlashExposureReset {
      do {
        try active.device.lockForConfiguration()
        if active.device.isExposureModeSupported(.continuousAutoExposure) {
          active.device.exposureMode = .continuousAutoExposure
        } else if active.device.isExposureModeSupported(.autoExpose) {
          active.device.exposureMode = .autoExpose
        }
        active.device.unlockForConfiguration()
      } catch {
        NSLog("FilmicStillCapture: lockForConfiguration for flash exposure reset failed: %@", error.localizedDescription)
      }
    }
    guard let exposure = plan.singleExposure else {
      fire()
      return
    }
    let currentSec = CMTimeGetSeconds(active.device.exposureDuration)
    let targetSec = CMTimeGetSeconds(exposure.duration)
    let alreadyAtTargetExposure =
      active.device.exposureMode == .custom
      && currentSec.isFinite && targetSec.isFinite
      && abs(currentSec - targetSec) <= max(
        FilmicIosCaptureConstants.exposureMatchMinToleranceSeconds,
        targetSec * FilmicIosCaptureConstants.exposureMatchRelativeTolerance)
      && abs(active.device.iso - exposure.iso) <= FilmicIosCaptureConstants.isoMatchTolerance
    if alreadyAtTargetExposure {
      fire()
      return
    }
    do {
      try active.device.lockForConfiguration()
    } catch {
      inFlight[uniqueId] = nil
      active.clearShutterCapturePending()
      FilmicRustBridge.setStillCaptureActive(false)
      completion(.failure(.captureFailed("Cannot lock device: \(error.localizedDescription)")))
      return
    }
    active.device.setExposureModeCustom(duration: exposure.duration, iso: exposure.iso) { _ in
      self.queue.async(execute: fire)
    }
    active.device.unlockForConfiguration()
  }

  private func makeRawPlan(
    active: ActiveCameraSession,
    request: StillRequest,
    preferMaxResolution: Bool
  ) throws -> StillPlan {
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
        bracketSetting(active: active, request: request, evStop: evStop)
      }
      let settings = AVCapturePhotoBracketSettings(
        rawPixelFormatType: bayer, processedFormat: nil, bracketedSettings: bracketed)
      applyResolution(settings, output: output, device: active.device, preferMaxResolution: false)
      return StillPlan(
        kind: .dng, tier: .hardwareBayerBurst16, settings: settings, singleExposure: nil,
        expectedFrames: frames.count, fallbackReason: nil)
    }
    guard
      let format = FilmicRawFormats.preferredSingle(
        in: output, preferMaxResolution: preferMaxResolution)
    else {
      throw FilmicCameraError.captureFailed("Camera exposes no RAW photo format")
    }
    let settings = AVCapturePhotoSettings(rawPixelFormatType: format)
    applyResolution(
      settings,
      output: output,
      device: active.device,
      preferMaxResolution: preferMaxResolution
    )
    applyFlash(settings, active: active, request: request)
    let resolvedFlash = settings.flashMode
    return StillPlan(
      kind: .dng, tier: .hardwareRaw16Dng, settings: settings,
      singleExposure: resolvedFlash == .off
        ? ManualExposure.clamped(
          for: active.device,
          request: request,
          evStop: 0,
          isManualExposureActive: active.isManualExposureActive,
          isBoundedCustomExposureActive: active.isBoundedCustomExposureActive)
        : nil,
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
    applyResolution(
      settings,
      output: output,
      device: active.device,
      preferMaxResolution: request.preferMaxResolution
    )
    applyFlash(settings, active: active, request: request)
    let resolvedFlash = settings.flashMode
    return StillPlan(
      kind: .jpeg, tier: .hardwareJpegFallback, settings: settings,
      singleExposure: resolvedFlash == .off
        ? ManualExposure.clamped(
          for: active.device,
          request: request,
          evStop: 0,
          isManualExposureActive: active.isManualExposureActive,
          isBoundedCustomExposureActive: active.isBoundedCustomExposureActive)
        : nil,
      expectedFrames: 1, fallbackReason: reason)
  }

  private func applyFlash(
    _ settings: AVCapturePhotoSettings,
    active: ActiveCameraSession,
    request: StillRequest
  ) {
    let isBracket = settings is AVCapturePhotoBracketSettings
    guard !isBracket else { return }
    if active.isManualExposureActive && active.device.exposureMode == .custom {
      settings.flashMode = .off
      return
    }
    settings.flashMode = FilmicFlashControl.resolvePhotoSettingsFlashMode(
      requested: request.flashMode,
      sessionConfig: active.flashConfiguration,
      supportedFlashModes: active.photoOutput.supportedFlashModes,
      isBracket: false,
      duringVideoRecording: active.isVideoRecordingActive
    )
  }

  private func bracketSetting(
    active: ActiveCameraSession,
    request: StillRequest,
    evStop: Double
  ) -> AVCaptureBracketedStillImageSettings {
    guard
      let exposure = ManualExposure.clamped(
        for: active.device,
        request: request,
        evStop: evStop,
        isManualExposureActive: active.isManualExposureActive,
        isBoundedCustomExposureActive: active.isBoundedCustomExposureActive)
    else {
      return AVCaptureAutoExposureBracketedStillImageSettings.autoExposureSettings(
        exposureTargetBias: Float(evStop))
    }
    return AVCaptureManualExposureBracketedStillImageSettings.manualExposureSettings(
      exposureDuration: exposure.duration, iso: exposure.iso)
  }

  @available(iOS 16.0, *)
  static func resolveTargetPhotoDimensions(
    format: AVCaptureDevice.Format,
    outputMaxDimensions: CMVideoDimensions,
    preferMaxResolution: Bool
  ) -> CMVideoDimensions {
    let supportedWithinOutput = format.supportedMaxPhotoDimensions.filter { candidate in
      ConfiguredPhotoSession.area(candidate) > 0
        && candidate.width <= outputMaxDimensions.width
        && candidate.height <= outputMaxDimensions.height
    }
    if preferMaxResolution {
      if let largest = supportedWithinOutput.max(by: {
        ConfiguredPhotoSession.area($0) < ConfiguredPhotoSession.area($1)
      }) {
        return largest
      }
      if let formatLargest = ConfiguredPhotoSession.largestPhotoDimensions(format),
        formatLargest.width <= outputMaxDimensions.width,
        formatLargest.height <= outputMaxDimensions.height
      {
        return formatLargest
      }
      return outputMaxDimensions
    }
    if let smallest = supportedWithinOutput.min(by: {
      ConfiguredPhotoSession.area($0) < ConfiguredPhotoSession.area($1)
    }) {
      return smallest
    }
    if let formatSmallest = ConfiguredPhotoSession.smallestPhotoDimensions(format),
      formatSmallest.width <= outputMaxDimensions.width,
      formatSmallest.height <= outputMaxDimensions.height
    {
      return formatSmallest
    }
    return outputMaxDimensions
  }

  private func applyResolution(
    _ settings: AVCapturePhotoSettings,
    output: AVCapturePhotoOutput,
    device: AVCaptureDevice,
    preferMaxResolution: Bool
  ) {
    let isRaw = settings.rawPhotoPixelFormatType != 0
    let isBracket = settings is AVCapturePhotoBracketSettings
    let isBayerRaw: Bool
    if isRaw, #available(iOS 14.3, *) {
      isBayerRaw = AVCapturePhotoOutput.isBayerRAWPixelFormat(settings.rawPhotoPixelFormatType)
    } else {
      isBayerRaw = isRaw
    }
    if #available(iOS 16.0, *) {
      settings.maxPhotoDimensions = Self.resolveTargetPhotoDimensions(
        format: device.activeFormat,
        outputMaxDimensions: output.maxPhotoDimensions,
        preferMaxResolution: preferMaxResolution && !isBracket && !isBayerRaw
      )
    } else {
      settings.isHighResolutionPhotoEnabled = output.isHighResolutionCaptureEnabled
    }
    if !isRaw && !isBracket {
      if #available(iOS 13.0, *) {
        if preferMaxResolution && output.maxPhotoQualityPrioritization == .quality {
          if #available(iOS 17.0, *), output.isZeroShutterLagEnabled {
            settings.photoQualityPrioritization = .balanced
          } else {
            settings.photoQualityPrioritization = .quality
          }
        } else {
          settings.photoQualityPrioritization =
            output.maxPhotoQualityPrioritization == .speed ? .speed : .balanced
        }
      } else if output.isStillImageStabilizationSupported {
        settings.isAutoStillImageStabilizationEnabled = true
      }
    }
  }
}

/// RAW pixel-format selection on a configured photo output.
enum FilmicRawFormats {
  /// Selects the single-frame RAW pixel format:
  /// - When `preferMaxResolution` is `true` and Apple ProRAW is enabled on `output`,
  ///   selects Apple ProRAW (`isAppleProRAWPixelFormat`) so 48MP quad-Bayer sensors
  ///   capture full unbinned resolution (`largestPhotoDimensions`), falling back to
  ///   12MP Bayer RAW when ProRAW is unavailable.
  /// - When `preferMaxResolution` is `false`, prefers true uncompressed/lossless
  ///   12MP Bayer CFA (`isBayerRAWPixelFormat`) for filmic's Bayer demosaicing
  ///   pipeline and standard Bayer decoders (`S11.4`), falling back to ProRAW if
  ///   true Bayer is not exposed.
  static func preferredSingle(
    in output: AVCapturePhotoOutput,
    preferMaxResolution: Bool = false
  ) -> OSType? {
    if preferMaxResolution, let proRawFormat = proRaw(in: output) {
      return proRawFormat
    }
    if let bayerFormat = bayer(in: output) {
      return bayerFormat
    }
    if let proRawFormat = proRaw(in: output) {
      return proRawFormat
    }
    return output.availableRawPhotoPixelFormatTypes.first
  }

  /// Apple ProRAW linear DNG pixel format when enabled on `output`.
  static func proRaw(in output: AVCapturePhotoOutput) -> OSType? {
    guard #available(iOS 14.3, *), output.isAppleProRAWEnabled else {
      return nil
    }
    return output.availableRawPhotoPixelFormatTypes.first(
      where: AVCapturePhotoOutput.isAppleProRAWPixelFormat)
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
