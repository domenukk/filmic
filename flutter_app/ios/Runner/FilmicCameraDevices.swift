import AVFoundation
import Foundation

/// iOS-only capture constants.
enum FilmicIosCaptureConstants {
  static let backSensorOrientationDegrees = 90
  static let frontSensorOrientationDegrees = 90
  static let evBase = 2.0
  /// AVFoundation does not expose the CFA layout before capture; the DNG's
  /// `CFAPattern` tag is authoritative.
  static let cfaPatternFromDng = "DNG_TAG"
  static let exposureTimescale: CMTimeScale = 1_000_000_000
  static let gravityUpdateInterval: TimeInterval = 1.0 / 30.0
  static let defaultSensorWidthMm = 7.6
  static let defaultSensorHeightMm = 5.7
  static let wide48MpProSensorWidthMm = 9.8
  static let wide48MpProSensorHeightMm = 7.35
  static let wide48MpStdSensorWidthMm = 8.16
  static let wide48MpStdSensorHeightMm = 6.12
  static let ultraWide48MpSensorWidthMm = 5.6
  static let ultraWide48MpSensorHeightMm = 4.2
  static let ultraWide12MpSensorWidthMm = 4.8
  static let ultraWide12MpSensorHeightMm = 3.6
  static let tele48MpSensorWidthMm = 5.6
  static let tele48MpSensorHeightMm = 4.2
  static let tele5xSensorWidthMm = 5.2
  static let tele5xSensorHeightMm = 3.9
  static let teleStandardSensorWidthMm = 4.8
  static let teleStandardSensorHeightMm = 3.6
  static let frontSensorWidthMm = 4.54
  static let frontSensorHeightMm = 3.42
  static let highRes48MpThresholdPixels = 40_000_000
  static let standard48MpWideMaxAperture = 1.65
  static let tele5xMinEquivalentFocalMm = 110.0
  static let minFovCropRatio = 0.25
  static let degreesToRadians = Double.pi / 180.0
  static let defaultEquivalentFocalMm = 24.0
  static let defaultEvStep = 0.1
  static let defaultMaxDiopters = 10.0
  static let defaultAutofocusFallbackDiopters = 8.0
  static let millimetersPerMeter = 1000.0
  static let exposureMatchMinToleranceSeconds = 0.0005
  static let exposureMatchRelativeTolerance = 0.02
  static let isoMatchTolerance: Float = 1.5
  static let nanosPerSecond = 1_000_000_000.0
}

extension LensFacingWire {
  /// Clockwise rotation that makes the sensor-native buffer upright in
  /// portrait (Android `SENSOR_ORIENTATION` convention). iOS buffers are
  /// landscape-native; the front sensor is viewed from the opposite side.
  var sensorOrientationDegrees: Int {
    switch self {
    case .back, .external: return FilmicIosCaptureConstants.backSensorOrientationDegrees
    case .front: return FilmicIosCaptureConstants.frontSensorOrientationDegrees
    }
  }
}

/// Physical and virtual camera discovery + S3 physical lens enumeration.
enum FilmicCameraDevices {
  private static func matchDeviceById(_ cameraId: String, in devices: [AVCaptureDevice])
    -> AVCaptureDevice?
  {
    if let direct = devices.first(where: { $0.uniqueID == cameraId }) {
      return direct
    }
    for virtualDevice in devices {
      if let constituent = virtualDevice.constituentDevices.first(where: {
        $0.uniqueID == cameraId
      }) {
        return constituent
      }
    }
    return nil
  }

  static func find(_ facing: LensFacingWire, preferredCameraId: String? = nil) throws
    -> AVCaptureDevice
  {
    let allDevices = discoverAll(for: facing)
    if let preferredId = preferredCameraId,
      let matched = matchDeviceById(preferredId, in: allDevices)
    {
      return matched
    }
    if facing == .front,
      let preferredFront = preferredFrontDevice(
        in: allDevices,
        hingeStatus: FilmicDisplayPosturePlugin.shared.currentHingeStatus
      )
    {
      return preferredFront
    }
    if let wide = allDevices.first(where: { $0.deviceType == .builtInWideAngleCamera }) {
      return wide
    }
    guard let first = allDevices.first else {
      throw FilmicCameraError.noCamera("No \(facing.rawValue) camera on this device")
    }
    return first
  }

  /// Selects the front camera matching the active display on dual-front foldables such as
  /// iPhone Duo (`.builtInOuterUltraWideCamera` when closed, `.builtInInnerUltraWideCamera` when
  /// open), falling back to `systemPreferredCamera` (if front-facing) and standard wide-angle.
  static func preferredFrontDevice(
    in devices: [AVCaptureDevice],
    hingeStatus: FilmicDisplayHingeStatus
  ) -> AVCaptureDevice? {
    guard !devices.isEmpty else { return nil }
    #if compiler(>=6.4)
      if #available(iOS 27.1, *) {
        switch hingeStatus {
        case .closed:
          if let outer = devices.first(where: { $0.deviceType == .builtInOuterUltraWideCamera }) {
            return outer
          }
        case .partiallyOpen, .fullyOpen:
          if let inner = devices.first(where: { $0.deviceType == .builtInInnerUltraWideCamera }) {
            return inner
          }
        case .unknown:
          break
        }
      }
    #endif
    if #available(iOS 17.0, *),
      let systemPreferred = AVCaptureDevice.systemPreferredCamera,
      systemPreferred.position == .front,
      let matched = devices.first(where: { $0.uniqueID == systemPreferred.uniqueID })
    {
      return matched
    }
    return devices.first(where: { $0.deviceType == .builtInWideAngleCamera }) ?? devices.first
  }

  static func findById(_ cameraId: String) throws -> (AVCaptureDevice, LensFacingWire) {
    if let direct = AVCaptureDevice(uniqueID: cameraId),
      direct.isConnected,
      direct.hasMediaType(.video)
    {
      switch direct.position {
      case .back:
        return (direct, .back)
      case .front:
        return (direct, .front)
      case .unspecified:
        if #available(iOS 17.0, *), direct.deviceType == .external {
          return (direct, .external)
        }
      @unknown default:
        break
      }
    }
    for facing in [LensFacingWire.back, LensFacingWire.front, LensFacingWire.external] {
      if let matched = matchDeviceById(cameraId, in: discoverAll(for: facing)) {
        return (matched, facing)
      }
    }
    throw FilmicCameraError.noCamera("Unknown physical cameraId '\(cameraId)'")
  }

  static func discoverAll(for facing: LensFacingWire) -> [AVCaptureDevice] {
    switch facing {
    case .back:
      let types: [AVCaptureDevice.DeviceType] = [
        .builtInTripleCamera,
        .builtInDualWideCamera,
        .builtInDualCamera,
        .builtInUltraWideCamera,
        .builtInWideAngleCamera,
        .builtInTelephotoCamera,
      ]
      return AVCaptureDevice.DiscoverySession(
        deviceTypes: types, mediaType: .video, position: .back
      ).devices
    case .front:
      var types: [AVCaptureDevice.DeviceType] = [
        .builtInWideAngleCamera,
        .builtInTrueDepthCamera,
      ]
      #if compiler(>=6.4)
        if #available(iOS 27.1, *) {
          types.append(.builtInOuterUltraWideCamera)
          types.append(.builtInInnerUltraWideCamera)
        }
      #endif
      return AVCaptureDevice.DiscoverySession(
        deviceTypes: types, mediaType: .video, position: .front
      ).devices
    case .external:
      guard #available(iOS 17.0, *) else {
        return []
      }
      return AVCaptureDevice.DiscoverySession(
        deviceTypes: [.external], mediaType: .video, position: .unspecified
      ).devices
    }
  }

  private static let specsLock = NSLock()
  private static var cachedPhysicalSpecs: [PhysicalCameraSpecWire]?

  /// Clears cached physical camera specs so foldable transitions (such as unfolding iPhone Duo)
  /// re-discover any newly active outer/inner front cameras.
  static func invalidateCachedSpecs() {
    specsLock.lock()
    cachedPhysicalSpecs = nil
    specsLock.unlock()
  }

  /// Enumerates physical cameras across all positions via `constituentDevices`,
  /// `virtualDeviceSwitchOverVideoZoomFactors`, and `activeFormat.videoFieldOfView` (`S3`),
  /// preserving each constituent's exact `lensAperture` without clobbering (`B1`).
  static func enumeratePhysicalSpecs(
    facing: LensFacingWire, fallbackDimensions: CMVideoDimensions,
    activeDevice: AVCaptureDevice? = nil
  ) -> [PhysicalCameraSpecWire] {
    specsLock.lock()
    if let cached = cachedPhysicalSpecs, !cached.isEmpty {
      specsLock.unlock()
      return mergeConstituentApertures(into: cached, from: activeDevice, facing: facing, fallbackDimensions: fallbackDimensions)
    }
    specsLock.unlock()

    var seenIds = Set<String>()
    var physicalDevices: [(AVCaptureDevice, LensFacingWire)] = []
    var apertureByUniqueId: [String: Double] = [:]
    for candidateFacing in [LensFacingWire.back, LensFacingWire.front, LensFacingWire.external] {
      let discovered = discoverAll(for: candidateFacing)
      for dev in discovered {
        let constituents = dev.constituentDevices
        if !constituents.isEmpty {
          for constituent in constituents {
            if let fNum = FilmicApertureTelemetry.sanitizedAperture(constituent.lensAperture),
              apertureByUniqueId[constituent.uniqueID] == nil
            {
              apertureByUniqueId[constituent.uniqueID] = fNum
            }
            if seenIds.insert(constituent.uniqueID).inserted {
              physicalDevices.append((constituent, candidateFacing))
            }
          }
        } else {
          if let fNum = FilmicApertureTelemetry.sanitizedAperture(dev.lensAperture),
            apertureByUniqueId[dev.uniqueID] == nil
          {
            apertureByUniqueId[dev.uniqueID] = fNum
          }
          if seenIds.insert(dev.uniqueID).inserted {
            physicalDevices.append((dev, candidateFacing))
          }
        }
      }
    }
    let computed = physicalDevices.map { (phys, physFacing) in
      let calibration = stillPhotoCalibrationFormat(for: phys, fallback: fallbackDimensions)
      let dims = calibration.dimensions
      let calibratedEquiv = calibratedEquivalentFocalMm(
        for: phys,
        format: calibration.format,
        activeDimensions: dims
      )
      let equivFocal = calibratedEquiv ?? FilmicIosCaptureConstants.defaultEquivalentFocalMm
      let (sensorW, sensorH) = resolvePhysicalSensorDimensionsMm(
        for: phys,
        format: calibration.format,
        activeDimensions: dims,
        equivalentFocalMm: equivFocal
      )
      let focalMm = FilmicRustBridge.focalLengthFromEquivalentMm(
        equivalentFocalMm: equivFocal,
        sensorWidthMm: sensorW,
        sensorHeightMm: sensorH
      )
      let resolvedAperture =
        apertureByUniqueId[phys.uniqueID]
        ?? FilmicApertureTelemetry.sanitizedAperture(phys.lensAperture)
      return PhysicalCameraSpecWire(
        cameraId: phys.uniqueID,
        lensFacing: physFacing,
        focalLengthMm: focalMm,
        sensorWidthMm: sensorW,
        sensorHeightMm: sensorH,
        pixelWidth: max(1, Int(dims.width)),
        pixelHeight: max(1, Int(dims.height)),
        equivalentFocalMm: equivFocal,
        apertureFNumber: resolvedAperture,
        minFocusDistanceDiopters: Self.resolveMinFocusDistanceDiopters(for: phys),
        hasCalibratedFocalLength: calibratedEquiv != nil
      )
    }.sorted { $0.equivalentFocalMm < $1.equivalentFocalMm }

    if !computed.isEmpty {
      specsLock.lock()
      cachedPhysicalSpecs = computed
      specsLock.unlock()
    }
    return mergeConstituentApertures(
      into: computed,
      from: activeDevice,
      facing: facing,
      fallbackDimensions: fallbackDimensions
    )
  }

  /// Ensures `activeDevice.constituentDevices` preserve their exact `lensAperture` without
  /// clobbering even if `activeDevice` is a virtual multi-camera opened directly (`B1`).
  private static func mergeConstituentApertures(
    into specs: [PhysicalCameraSpecWire],
    from activeDevice: AVCaptureDevice?,
    facing: LensFacingWire,
    fallbackDimensions: CMVideoDimensions
  ) -> [PhysicalCameraSpecWire] {
    guard let dev = activeDevice else { return specs }
    let candidates = dev.constituentDevices.isEmpty ? [dev] : dev.constituentDevices
    var byId: [String: Double] = [:]
    for constituent in candidates {
      if let fNum = FilmicApertureTelemetry.sanitizedAperture(constituent.lensAperture) {
        byId[constituent.uniqueID] = fNum
      }
    }
    var merged = specs.map { spec -> PhysicalCameraSpecWire in
      if spec.apertureFNumber == nil, let fNum = byId[spec.cameraId] {
        var updated = spec
        updated.apertureFNumber = fNum
        return updated
      }
      return spec
    }
    let existingIds = Set(merged.map(\.cameraId))
    for constituent in candidates where !existingIds.contains(constituent.uniqueID) {
      let calibration = stillPhotoCalibrationFormat(
        for: constituent,
        fallback: fallbackDimensions
      )
      let dims = calibration.dimensions
      let calibratedEquiv = calibratedEquivalentFocalMm(
        for: constituent,
        format: calibration.format,
        activeDimensions: dims
      )
      let equivFocal = calibratedEquiv ?? FilmicIosCaptureConstants.defaultEquivalentFocalMm
      let (sensorW, sensorH) = resolvePhysicalSensorDimensionsMm(
        for: constituent,
        format: calibration.format,
        activeDimensions: dims,
        equivalentFocalMm: equivFocal
      )
      let focalMm = FilmicRustBridge.focalLengthFromEquivalentMm(
        equivalentFocalMm: equivFocal,
        sensorWidthMm: sensorW,
        sensorHeightMm: sensorH
      )
      merged.append(
        PhysicalCameraSpecWire(
          cameraId: constituent.uniqueID,
          lensFacing: facing,
          focalLengthMm: focalMm,
          sensorWidthMm: sensorW,
          sensorHeightMm: sensorH,
          pixelWidth: max(1, Int(dims.width)),
          pixelHeight: max(1, Int(dims.height)),
          equivalentFocalMm: equivFocal,
          apertureFNumber: FilmicApertureTelemetry.sanitizedAperture(constituent.lensAperture),
          minFocusDistanceDiopters: Self.resolveMinFocusDistanceDiopters(for: constituent),
          hasCalibratedFocalLength: calibratedEquiv != nil
        )
      )
    }
    return merged.sorted { $0.equivalentFocalMm < $1.equivalentFocalMm }
  }

  /// Resolves closest focus distance in diopters (`1000 / minimumFocusDistance` mm on iOS 15+,
  /// `8.0 D` fallback for autofocus lenses with unspecified MFD, `0.0 D` for fixed-focus).
  static func resolveMinFocusDistanceDiopters(for device: AVCaptureDevice) -> Double {
    if #available(iOS 15.0, *), device.minimumFocusDistance > 0 {
      return FilmicIosCaptureConstants.millimetersPerMeter / Double(device.minimumFocusDistance)
    }
    return (device.isFocusModeSupported(.autoFocus)
      || device.isLockingFocusWithCustomLensPositionSupported)
      ? FilmicIosCaptureConstants.defaultAutofocusFallbackDiopters : 0.0
  }

  /// Resolves live constituent `uniqueID` and `lensAperture` via `activePrimaryConstituent` (`B1`).
  static func resolveActiveConstituentTelemetry(for device: AVCaptureDevice) -> (
    activePhysicalCameraId: String,
    apertureFNumber: Double?
  ) {
    FilmicApertureTelemetry.resolveActiveConstituent(for: device)
  }

  private static func effectiveFormatFieldOfViewDegrees(_ format: AVCaptureDevice.Format) -> Double {
    let corrected = Double(format.geometricDistortionCorrectedVideoFieldOfView)
    if corrected.isFinite && corrected > 0.0 {
      return corrected
    }
    let raw = Double(format.videoFieldOfView)
    return (raw.isFinite && raw > 0.0) ? raw : 0.0
  }

  /// Selects the canonical full-sensor still-photo format for optical calibration without locking
  /// or switching `device.activeFormat`. Unopened `AVCaptureDevice` instances default to a
  /// `1920×1080` (`16:9`) video format at boot, which otherwise inflates diagonal-matched 35mm
  /// equivalent focal lengths by `+8.9%` (`14/125/250/25mm` instead of `4:3` `13/120/240/23mm`)
  /// and caches `2.1 MP` / `16:9` sensor height for the entire session.
  static func stillPhotoCalibrationFormat(
    for device: AVCaptureDevice,
    fallback: CMVideoDimensions
  ) -> (format: AVCaptureDevice.Format, dimensions: CMVideoDimensions) {
    var bestFormat = device.activeFormat
    var bestDims = ConfiguredPhotoSession.bestDimensions(for: bestFormat, fallback: fallback)
    var bestScore: (highestQuality: Int, area: Int, maxArea: Int, fov: Double) = (
      highestQuality: -1, area: -1, maxArea: -1, fov: -1.0
    )

    for candidate in device.formats {
      let fov = effectiveFormatFieldOfViewDegrees(candidate)
      guard fov > 1.0 else { continue }
      let dims = ConfiguredPhotoSession.bestDimensions(for: candidate, fallback: fallback)
      let area = ConfiguredPhotoSession.area(dims)
      guard area > 0 else { continue }
      let maxArea: Int
      if #available(iOS 16.0, *), let largest = ConfiguredPhotoSession.largestPhotoDimensions(candidate) {
        maxArea = ConfiguredPhotoSession.area(largest)
      } else {
        maxArea = area
      }
      let highestQuality: Int
      if #available(iOS 13.0, *) {
        highestQuality = candidate.isHighestPhotoQualitySupported ? 1 : 0
      } else {
        highestQuality = 0
      }
      let candidateScore = (
        highestQuality: highestQuality,
        area: area,
        maxArea: maxArea,
        fov: fov
      )
      if candidateScore.area > bestScore.area
        || (candidateScore.area == bestScore.area
          && candidateScore.highestQuality > bestScore.highestQuality)
        || (candidateScore.area == bestScore.area
          && candidateScore.highestQuality == bestScore.highestQuality
          && candidateScore.maxArea > bestScore.maxArea)
        || (candidateScore.area == bestScore.area
          && candidateScore.highestQuality == bestScore.highestQuality
          && candidateScore.maxArea == bestScore.maxArea
          && candidateScore.fov > bestScore.fov)
      {
        bestScore = candidateScore
        bestFormat = candidate
        bestDims = dims
      }
    }
    return (bestFormat, bestDims)
  }

  /// Computes accurate per-lens physical sensor dimensions `(widthMm, heightMm)` for `device`
  /// using its lens type, unbinned sensor resolution class, calibration format aspect ratio, and
  /// active-to-full-sensor FOV crop ratio (comparing distortion-corrected FoV against corrected
  /// formats only, or raw FoV against raw formats, to avoid bogus lens-correction crop factors).
  static func resolvePhysicalSensorDimensionsMm(
    for device: AVCaptureDevice,
    format: AVCaptureDevice.Format? = nil,
    activeDimensions: CMVideoDimensions,
    equivalentFocalMm: Double
  ) -> (widthMm: Double, heightMm: Double) {
    let maxSensorPixels: Int = {
      var best = ConfiguredPhotoSession.area(activeDimensions)
      if #available(iOS 16.0, *) {
        for format in device.formats {
          if let largest = ConfiguredPhotoSession.largestPhotoDimensions(format) {
            best = max(best, ConfiguredPhotoSession.area(largest))
          }
        }
      }
      return best
    }()
    let is48Mp = maxSensorPixels >= FilmicIosCaptureConstants.highRes48MpThresholdPixels
    let aperture = FilmicApertureTelemetry.sanitizedAperture(device.lensAperture)

    let baseWidthMm: Double
    let baseHeightMm: Double
    if device.position == .front || device.deviceType == .builtInTrueDepthCamera {
      baseWidthMm = FilmicIosCaptureConstants.frontSensorWidthMm
      baseHeightMm = FilmicIosCaptureConstants.frontSensorHeightMm
    } else {
      switch device.deviceType {
      case .builtInUltraWideCamera:
        baseWidthMm =
          is48Mp
          ? FilmicIosCaptureConstants.ultraWide48MpSensorWidthMm
          : FilmicIosCaptureConstants.ultraWide12MpSensorWidthMm
        baseHeightMm =
          is48Mp
          ? FilmicIosCaptureConstants.ultraWide48MpSensorHeightMm
          : FilmicIosCaptureConstants.ultraWide12MpSensorHeightMm
      case .builtInTelephotoCamera:
        if is48Mp {
          baseWidthMm = FilmicIosCaptureConstants.tele48MpSensorWidthMm
          baseHeightMm = FilmicIosCaptureConstants.tele48MpSensorHeightMm
        } else if equivalentFocalMm >= FilmicIosCaptureConstants.tele5xMinEquivalentFocalMm {
          baseWidthMm = FilmicIosCaptureConstants.tele5xSensorWidthMm
          baseHeightMm = FilmicIosCaptureConstants.tele5xSensorHeightMm
        } else {
          baseWidthMm = FilmicIosCaptureConstants.teleStandardSensorWidthMm
          baseHeightMm = FilmicIosCaptureConstants.teleStandardSensorHeightMm
        }
      case .builtInWideAngleCamera:
        if is48Mp {
          let isStd48Mp =
            aperture.map { $0 <= FilmicIosCaptureConstants.standard48MpWideMaxAperture } ?? false
          baseWidthMm =
            isStd48Mp
            ? FilmicIosCaptureConstants.wide48MpStdSensorWidthMm
            : FilmicIosCaptureConstants.wide48MpProSensorWidthMm
          baseHeightMm =
            isStd48Mp
            ? FilmicIosCaptureConstants.wide48MpStdSensorHeightMm
            : FilmicIosCaptureConstants.wide48MpProSensorHeightMm
        } else {
          baseWidthMm = FilmicIosCaptureConstants.defaultSensorWidthMm
          baseHeightMm = FilmicIosCaptureConstants.defaultSensorHeightMm
        }
      default:
        baseWidthMm = FilmicIosCaptureConstants.defaultSensorWidthMm
        baseHeightMm = FilmicIosCaptureConstants.defaultSensorHeightMm
      }
    }

    let targetFormat = format ?? device.activeFormat
    let correctedActive = Double(targetFormat.geometricDistortionCorrectedVideoFieldOfView)
    let useCorrected = correctedActive.isFinite && correctedActive > 1.0
    let activeFovDeg = useCorrected ? correctedActive : Double(targetFormat.videoFieldOfView)
    let widestFovDeg: Double = device.formats.compactMap { candidate in
      let value = useCorrected
        ? Double(candidate.geometricDistortionCorrectedVideoFieldOfView)
        : Double(candidate.videoFieldOfView)
      return (value.isFinite && value > 1.0) ? value : nil
    }.max() ?? activeFovDeg
    let fovCropRatio: Double = {
      guard activeFovDeg > 1.0, widestFovDeg > 1.0, activeFovDeg < widestFovDeg else {
        return 1.0
      }
      let activeTan = tan(activeFovDeg * 0.5 * FilmicIosCaptureConstants.degreesToRadians)
      let widestTan = tan(widestFovDeg * 0.5 * FilmicIosCaptureConstants.degreesToRadians)
      guard activeTan.isFinite, widestTan.isFinite, widestTan > 0.0 else { return 1.0 }
      return min(max(activeTan / widestTan, FilmicIosCaptureConstants.minFovCropRatio), 1.0)
    }()

    let longPx = Double(max(1, max(activeDimensions.width, activeDimensions.height)))
    let shortPx = Double(max(1, min(activeDimensions.width, activeDimensions.height)))
    let aspect = longPx / shortPx
    let effectiveWidthMm = baseWidthMm * fovCropRatio
    let effectiveHeightMm = min(baseHeightMm, effectiveWidthMm / max(1.0, aspect))
    return (effectiveWidthMm, effectiveHeightMm)
  }

  /// Computes diagonal-matched 35mm-equivalent focal length strictly from hardware-reported
  /// `AVCaptureDevice.Format` horizontal field of view (`geometricDistortionCorrectedVideoFieldOfView`
  /// / `videoFieldOfView`) and active format aspect ratio. Returns `nil` when hardware does not
  /// report a valid FoV (never guessing focal lengths from device names or categories).
  static func calibratedEquivalentFocalMm(
    for device: AVCaptureDevice,
    format: AVCaptureDevice.Format? = nil,
    activeDimensions: CMVideoDimensions
  ) -> Double? {
    let fovDeg = effectiveFormatFieldOfViewDegrees(format ?? device.activeFormat)
    guard fovDeg > 1.0, fovDeg < 175.0 else { return nil }
    let halfRad = fovDeg * 0.5 * FilmicIosCaptureConstants.degreesToRadians
    let tanHalf = tan(halfRad)
    guard tanHalf.isFinite, tanHalf > 0.0 else { return nil }
    let longPx = Double(max(1, max(activeDimensions.width, activeDimensions.height)))
    let shortPx = Double(max(1, min(activeDimensions.width, activeDimensions.height)))
    let diagPx = hypot(longPx, shortPx)
    guard diagPx > 0.0 else { return nil }
    let fullFrameDiagonalMm = 43.266615305567875
    let equivHalfWidthMm = 0.5 * fullFrameDiagonalMm * (longPx / diagPx)
    let computed = equivHalfWidthMm / tanHalf
    guard computed.isFinite, computed >= 6.0, computed <= 1200.0 else { return nil }
    return (computed * 10.0).rounded() / 10.0
  }

  /// Hardware identifier (e.g. `iPhone15,2`) plus the camera's name.
  static func model(of device: AVCaptureDevice) throws -> String {
    var systemInfo = utsname()
    guard uname(&systemInfo) == 0 else {
      throw FilmicCameraError.openFailed("uname failed with errno \(errno)")
    }
    let machine = withUnsafeBytes(of: &systemInfo.machine) { bytes in
      String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
    }
    return "\(machine) (\(device.localizedName))"
  }
}

/// A session with the camera input and a full-resolution photo output.
final class ConfiguredPhotoSession {
  let session: AVCaptureSession
  var device: AVCaptureDevice
  var input: AVCaptureDeviceInput
  let photoOutput: AVCapturePhotoOutput

  init(
    session: AVCaptureSession,
    device: AVCaptureDevice,
    input: AVCaptureDeviceInput,
    photoOutput: AVCapturePhotoOutput
  ) {
    self.session = session
    self.device = device
    self.input = input
    self.photoOutput = photoOutput
  }

  /// Leaves the session inside `beginConfiguration`; callers add outputs and
  /// then call `commitConfiguration`.
  static func make(
    facing: LensFacingWire,
    preferredCameraId: String? = nil,
    existingSession: AVCaptureSession? = nil,
    existingPhotoOutput: AVCapturePhotoOutput? = nil,
    existingInput: AVCaptureDeviceInput? = nil
  ) throws -> ConfiguredPhotoSession {
    let device = try FilmicCameraDevices.find(facing, preferredCameraId: preferredCameraId)
    try FilmicCameraPermission.ensureGranted()
    if let session = existingSession,
      let photoOutput = existingPhotoOutput,
      let existingInput = existingInput,
      existingInput.device.uniqueID == device.uniqueID,
      session.inputs.contains(existingInput)
    {
      session.beginConfiguration()
      configureFullResolution(photoOutput, device: device)
      return ConfiguredPhotoSession(
        session: session, device: device, input: existingInput, photoOutput: photoOutput)
    }

    let input: AVCaptureDeviceInput
    do {
      input = try AVCaptureDeviceInput(device: device)
    } catch {
      throw FilmicCameraError.openFailed("\(device.localizedName): \(error.localizedDescription)")
    }

    if let session = existingSession, let photoOutput = existingPhotoOutput {
      session.beginConfiguration()
      if #available(iOS 14.3, *) {
        photoOutput.isAppleProRAWEnabled = false
      }
      if let oldInput = existingInput {
        session.removeInput(oldInput)
      }
      guard session.canAddInput(input) else {
        if let oldInput = existingInput {
          session.addInput(oldInput)
        }
        session.commitConfiguration()
        throw FilmicCameraError.sessionConfigureFailed("Session rejected \(device.localizedName)")
      }
      session.addInput(input)
      configureFullResolution(photoOutput, device: device)
      disableVideoMirroring(on: photoOutput)
      return ConfiguredPhotoSession(session: session, device: device, input: input, photoOutput: photoOutput)
    }

    let session = AVCaptureSession()
    session.beginConfiguration()
    session.sessionPreset = .photo
    guard session.canAddInput(input) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected \(device.localizedName)")
    }
    session.addInput(input)
    let photoOutput = AVCapturePhotoOutput()
    guard session.canAddOutput(photoOutput) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected the photo output")
    }
    session.addOutput(photoOutput)
    configureFullResolution(photoOutput, device: device)
    // Negatives stay sensor-native; mirroring is resolved in Rust.
    disableVideoMirroring(on: photoOutput)
    return ConfiguredPhotoSession(session: session, device: device, input: input, photoOutput: photoOutput)
  }

  static func disableVideoMirroring(on output: AVCaptureOutput?) {
    if let connection = output?.connection(with: .video), connection.isVideoMirroringSupported {
      connection.automaticallyAdjustsVideoMirroring = false
      connection.isVideoMirrored = false
    }
  }

  static func configureFullResolution(
    _ output: AVCapturePhotoOutput, device: AVCaptureDevice
  ) {
    if #available(iOS 14.3, *) {
      output.isAppleProRAWEnabled = output.isAppleProRAWSupported
    }
    if #available(iOS 16.0, *) {
      if let largest = largestPhotoDimensions(device.activeFormat) {
        output.maxPhotoDimensions = largest
      }
    } else {
      output.isHighResolutionCaptureEnabled = true
    }
    if #available(iOS 13.0, *) {
      output.maxPhotoQualityPrioritization = .quality
    }
    if #available(iOS 17.0, *) {
      if output.isZeroShutterLagSupported {
        output.isZeroShutterLagEnabled = true
      }
      if output.isResponsiveCaptureSupported {
        output.isResponsiveCaptureEnabled = true
      }
      if output.isFastCapturePrioritizationSupported {
        output.isFastCapturePrioritizationEnabled = true
      }
    }
  }

  static func bestDimensions(
    for format: AVCaptureDevice.Format, fallback: CMVideoDimensions
  ) -> CMVideoDimensions {
    if #available(iOS 16.0, *),
      let bayerOrLargest = smallestPhotoDimensions(format) ?? largestPhotoDimensions(format)
    {
      return bayerOrLargest
    }
    let hiRes = format.highResolutionStillImageDimensions
    return area(hiRes) > 0 ? hiRes : fallback
  }

  @available(iOS 16.0, *)
  static func largestPhotoDimensions(_ format: AVCaptureDevice.Format) -> CMVideoDimensions? {
    format.supportedMaxPhotoDimensions.max { area($0) < area($1) }
  }

  @available(iOS 16.0, *)
  static func smallestPhotoDimensions(_ format: AVCaptureDevice.Format) -> CMVideoDimensions? {
    format.supportedMaxPhotoDimensions.min { area($0) < area($1) }
  }

  static func area(_ dimensions: CMVideoDimensions) -> Int {
    Int(dimensions.width) * Int(dimensions.height)
  }

  /// Standard (binned) still size reported as `sensorWidth` × `sensorHeight`.
  /// Optional higher unbinned dimensions (e.g. 48MP) are advertised separately
  /// via `maxSensorWidth` × `maxSensorHeight`.
  var stillDimensions: CMVideoDimensions {
    if #available(iOS 16.0, *) {
      if let standard = Self.smallestPhotoDimensions(device.activeFormat),
        Self.area(standard) > 0
      {
        return standard
      }
      return photoOutput.maxPhotoDimensions
    }
    return device.activeFormat.highResolutionStillImageDimensions
  }

  /// `maximumResolution` when ProRAW reads the sensor above its binned size.
  var rawResolutionMode: RawResolutionMode {
    guard FilmicRawFormats.preferredSingle(in: photoOutput, preferMaxResolution: false) != nil
    else {
      return .none
    }
    if #available(iOS 16.0, *), photoOutput.isAppleProRAWEnabled,
      let smallest = Self.smallestPhotoDimensions(device.activeFormat),
      Self.area(photoOutput.maxPhotoDimensions) > Self.area(smallest)
    {
      return .maximumResolution
    }
    return .standard
  }

  /// Real Log only: Apple Log when any format of this camera records it (the session switches
  /// to that format for Log video, see `FilmicAppleLogMode`); other cameras record SDR
  /// negatives, which are graded in post as well.
  private var logSourceAndHdrSupport: (LogSourceWire, Bool) {
    (FilmicAppleLogMode.isSupported(by: device) ? .appleLog : .none, true)
  }

  var minFocusDistanceDiopters: Double {
    if #available(iOS 15.0, *), device.minimumFocusDistance > 0 {
      return 1000.0 / Double(device.minimumFocusDistance)
    }
    return device.isLockingFocusWithCustomLensPositionSupported
      ? FilmicIosCaptureConstants.defaultMaxDiopters : 0.0
  }

  func capabilities(facing: LensFacingWire) throws -> [String: Any] {
    let rawFormat = FilmicRawFormats.preferredSingle(in: photoOutput)
    let bayer = FilmicRawFormats.bayer(in: photoOutput)
    let dimensions = stillDimensions
    let physicalSpecs = FilmicCameraDevices.enumeratePhysicalSpecs(
      facing: facing,
      fallbackDimensions: dimensions,
      activeDevice: device
    )
    let cachedActiveSpec = physicalSpecs.first(where: { $0.cameraId == device.uniqueID })
    let activeEquivFocalMm: Double
    let activeSensorWidthMm: Double
    let activeSensorHeightMm: Double
    let activeFocalLengthMm: Double
    if let cached = cachedActiveSpec,
      cached.pixelWidth == Int(dimensions.width),
      cached.pixelHeight == Int(dimensions.height)
    {
      activeEquivFocalMm = cached.equivalentFocalMm
      activeSensorWidthMm = cached.sensorWidthMm
      activeSensorHeightMm = cached.sensorHeightMm
      activeFocalLengthMm = cached.focalLengthMm
    } else {
      activeEquivFocalMm =
        FilmicCameraDevices.calibratedEquivalentFocalMm(
          for: device,
          activeDimensions: dimensions
        )
        ?? FilmicIosCaptureConstants.defaultEquivalentFocalMm
      (activeSensorWidthMm, activeSensorHeightMm) =
        FilmicCameraDevices.resolvePhysicalSensorDimensionsMm(
          for: device,
          activeDimensions: dimensions,
          equivalentFocalMm: activeEquivFocalMm
        )
      activeFocalLengthMm = FilmicRustBridge.focalLengthFromEquivalentMm(
        equivalentFocalMm: activeEquivFocalMm,
        sensorWidthMm: activeSensorWidthMm,
        sensorHeightMm: activeSensorHeightMm
      )
    }
    let pressureState = device.systemPressureState
    let constituentTelemetry = FilmicCameraDevices.resolveActiveConstituentTelemetry(for: device)
    let supportsVariableAperture = FilmicApertureTelemetry.supportsVariableAperture(
      forSingleCameraApertures: [device.lensAperture]
    )
    let supportsManualFocus = device.isLockingFocusWithCustomLensPositionSupported
    let focusCalibration: FocusCalibrationWire =
      supportsManualFocus ? .approximate : .uncalibrated
    let flashCaps = FilmicFlashControl.probeCapabilities(device: device, photoOutput: photoOutput)
    let minNs = max(
      0,
      Int64(
        CMTimeGetSeconds(device.activeFormat.minExposureDuration)
          * FilmicIosCaptureConstants.nanosPerSecond))
    let maxNs = max(
      minNs,
      Int64(
        CMTimeGetSeconds(device.activeFormat.maxExposureDuration)
          * FilmicIosCaptureConstants.nanosPerSecond))
    let (logSource, supports10BitHdr) = logSourceAndHdrSupport
    var maxSensorWidth = 0
    var maxSensorHeight = 0
    if #available(iOS 16.0, *),
      let largest = Self.largestPhotoDimensions(device.activeFormat),
      Self.area(largest) > Self.area(dimensions)
    {
      maxSensorWidth = Int(largest.width)
      maxSensorHeight = Int(largest.height)
    }

    var map: [String: Any] = [
      FilmicCameraKey.hasCameraHardware: true,
      FilmicCameraKey.supportsRawSensor: rawFormat != nil,
      FilmicCameraKey.deviceMake: FilmicCaptureConstants.deviceMake,
      FilmicCameraKey.deviceModel: try FilmicCameraDevices.model(of: device),
      FilmicCameraKey.cfaPattern: rawFormat != nil && rawFormat == bayer
        ? FilmicIosCaptureConstants.cfaPatternFromDng : FilmicCaptureConstants.noCfaPattern,
      FilmicCameraKey.sensorWidth: Int(dimensions.width),
      FilmicCameraKey.sensorHeight: Int(dimensions.height),
      FilmicCameraKey.maxSensorWidth: maxSensorWidth,
      FilmicCameraKey.maxSensorHeight: maxSensorHeight,
      FilmicCameraKey.lensFacing: facing.rawValue,
      FilmicCameraKey.sensorOrientationDegrees: facing.sensorOrientationDegrees,
      FilmicCameraKey.rawResolutionMode: rawResolutionMode.rawValue,
      FilmicCameraKey.cameraId: device.uniqueID,
      FilmicCameraKey.activePhysicalCameraId: constituentTelemetry.activePhysicalCameraId,
      FilmicCameraKey.physicalCameras: physicalSpecs.map { $0.channelMap },
      FilmicCameraKey.focalLengthMm: activeFocalLengthMm,
      FilmicCameraKey.sensorWidthMm: activeSensorWidthMm,
      FilmicCameraKey.sensorHeightMm: activeSensorHeightMm,
      FilmicCameraKey.equivalentFocalMm: activeEquivFocalMm,
      FilmicCameraKey.thermalState: FilmicThermalTelemetryMonitor.wireThermalState(
        ProcessInfo.processInfo.thermalState
      ),
      FilmicCameraKey.systemPressureLevel: FilmicThermalTelemetryMonitor.wirePressureLevel(
        pressureState.level
      ),
      FilmicCameraKey.systemPressureFactors: FilmicThermalTelemetryMonitor.wirePressureFactors(
        pressureState.factors
      ),
      FilmicCameraKey.supportsFocusRegions: device.isFocusPointOfInterestSupported,
      FilmicCameraKey.supportsExposureRegions: device.isExposurePointOfInterestSupported,
      FilmicCameraKey.supportsAeLock: device.isExposureModeSupported(.locked),
      FilmicCameraKey.supportsAfLock: device.isFocusModeSupported(.locked),
      FilmicCameraKey.supportsManualFocus: supportsManualFocus,
      FilmicCameraKey.supportsFaceDetection: true,
      FilmicCameraKey.supportsFlash: flashCaps.supportsFlash,
      FilmicCameraKey.supportsTorch: flashCaps.supportsTorch,
      FilmicCameraKey.supportsVariableTorchStrength: flashCaps.supportsVariableTorchStrength,
      FilmicCameraKey.supportsVariableAperture: supportsVariableAperture,
      FilmicCameraKey.focusDistanceCalibration: focusCalibration.rawValue,
      FilmicCameraKey.minFocusDistanceDiopters: minFocusDistanceDiopters,
      FilmicCameraKey.exposureCompensationRangeStops: [
        FilmicCameraKey.minEv: Double(device.minExposureTargetBias),
        FilmicCameraKey.maxEv: Double(device.maxExposureTargetBias),
        FilmicCameraKey.stepEv: FilmicIosCaptureConstants.defaultEvStep,
      ],
      FilmicCameraKey.exposureTimeRangeNs: [
        FilmicCameraKey.minNs: minNs,
        FilmicCameraKey.maxNs: maxNs,
      ],
      FilmicCameraKey.isoRange: [
        FilmicCameraKey.minIso: Int(device.activeFormat.minISO),
        FilmicCameraKey.maxIso: Int(device.activeFormat.maxISO),
      ],
      FilmicCameraKey.supportedLogSource: logSource.rawValue,
      FilmicCameraKey.supports10BitHdrEncode: supports10BitHdr,
      // Hot input swap keeps the AVAssetWriter running (FilmicVideoRecorder resizes every
      // frame into the writer's dimensions) and stills during recording are taken from the
      // live video stream (FilmicRecordingStillCapture).
      FilmicCameraKey.supportsCameraFlip: [
        LensFacingWire.back,
        LensFacingWire.front,
        LensFacingWire.external,
      ].contains { candidate in
        candidate != facing && !FilmicCameraDevices.discoverAll(for: candidate).isEmpty
      },
      FilmicCameraKey.supportsCameraSwitchWhileRecording: true,
      FilmicCameraKey.supportsStillCaptureWhileRecording: true,
      FilmicCameraKey.maxVideoFps: max(
        0,
        Int(
          device.activeFormat.videoSupportedFrameRateRanges
            .map(\.maxFrameRate)
            .max()?
            .rounded() ?? 0
        )
      ),
      FilmicCameraKey.supportsOpticalStabilization:
        photoOutput.isLensStabilizationDuringBracketedCaptureSupported,
      FilmicCameraKey.supportsVideoStabilization:
        device.activeFormat.isVideoStabilizationModeSupported(.standard)
        || device.activeFormat.isVideoStabilizationModeSupported(.auto),
    ]
    if let aperture = constituentTelemetry.apertureFNumber {
      map[FilmicCameraKey.apertureFNumber] = aperture
    }
    if rawFormat == nil {
      map[FilmicCameraKey.fallbackReason] =
        "\(device.localizedName) exposes no RAW photo format; hardware JPEG tier"
    }
    return map
  }
}
