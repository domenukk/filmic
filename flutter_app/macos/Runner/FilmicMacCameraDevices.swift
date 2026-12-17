import AVFoundation
import CoreGraphics
import Foundation

/// Constants for macOS camera discovery, optics, and video benchmarking.
@available(macOS 10.15, *)
enum FilmicMacCaptureConstants {
  static let fullFrameDiagonalMm = 43.266_615
  static let defaultSensorWidthMm = 7.6
  static let defaultSensorHeightMm = 5.7
  static let continuityEquivalentFocalMm = 24.0
  static let builtInEquivalentFocalMm = 28.0
  static let minFocusDistanceM = 0.3
  static let maxFocusDistanceM = 10.0
  static let defaultFocusDistanceM = 1.2
  static let defaultMaxDiopters = 10.0
  static let minExposureBiasEv = -4.0
  static let maxExposureBiasEv = 4.0
  static let defaultEvStep = 0.1
  static let minExposureTimeNs: Int64 = 100_000
  static let maxExposureTimeNs: Int64 = 500_000_000
  static let defaultExposureTimeNs: Int64 = 8_000_000
  static let minIso = 50
  static let maxIso = 3200
  static let defaultIso = 100
  static let millisPerSecond = 1000.0
  static let picturesSubfolderName = "Filmic"
  static let picturesRootFallbackName = "Pictures"
  static let jpegExtension = FilmicPhotoContainerInspector.jpegExtension
  static let jxlExtension = FilmicPhotoContainerInspector.jxlExtension
  static let pngExtension = FilmicPhotoContainerInspector.pngExtension
  static let webpExtension = FilmicPhotoContainerInspector.webpExtension
  static let jxlUtiIdentifier = FilmicPhotoContainerInspector.jxlUtiIdentifier
  static let webpUtiFallback = FilmicPhotoContainerInspector.webpUtiFallback
  static let dngExtension = FilmicPhotoContainerInspector.dngExtension
  static let defaultVideoExtension = "mp4"
  static let savedJpegPathKey = "savedJpegPath"
  static let savedDngPathKey = "savedDngPath"
  static let savedVideoPathKey = "savedVideoPath"
  static let strippedSaveExtensions = FilmicPhotoContainerInspector.strippedSaveExtensions

  static let defaultPosterWidth = 64
  static let defaultPosterHeight = 36
  static let maxExtractedPosterWidth = 160
  static let maxExtractedPosterHeight = 90
  static let defaultVideoWidth = 1920
  static let defaultVideoHeight = 1080
  static let defaultVideoFps = 24
  static let defaultVideoDurationMs = 1000
  static let minVideoDurationMs = 33

  static let rgbaChannels = 4
  static let bitsPerComponent = 8
  static let defaultReferenceLumaY = 112.0
  static let minReferenceLumaY = 72.0
  static let maxReferenceLumaY = 148.0
  static let minMeasuredLumaY = 4.0
  static let minLumaRatioStep = 0.125
  static let maxLumaRatioStep = 8.0
  static let defaultHandheldKneeNs: Int64 = 16_666_667
  static let lumaSampleGridSteps = 16
  static let minBoundedAeUpdateIntervalS = 0.09
  static let clampReleaseHysteresisRatio = 0.05
  static let lumaWeightR = 0.2126
  static let lumaWeightG = 0.7152
  static let lumaWeightB = 0.0722
  static let centerNormalizedCoord: CGFloat = 0.5
  static let minManualDiopterFloor = 0.05
}

/// Camera selection on a Mac. `front` is the built-in FaceTime camera,
/// `back` an iPhone used as Continuity Camera (its rear camera), and
/// `external` any other USB / UVC camera.
@available(macOS 10.15, *)
enum FilmicMacCameraDevices {
  static func find(
    _ facing: LensFacingWire,
    preferredCameraId: String? = nil
  ) throws -> AVCaptureDevice {
    if let preferredId = preferredCameraId, !preferredId.isEmpty {
      if let matched = activeAll().first(where: { $0.uniqueID == preferredId }) {
        return matched
      }
    }
    let device: AVCaptureDevice?
    switch facing {
    case .front:
      device = builtInCamera() ?? fallbackDevice()
    case .back:
      device = externalDevices().first { isContinuity($0) && !isSuspended($0) } ?? fallbackDevice()
    case .external:
      device = externalDevices().first { !isContinuity($0) && !isSuspended($0) } ?? fallbackDevice()
    }
    guard let found = device else {
      throw FilmicCameraError.noCamera("No camera attached to this Mac")
    }
    return found
  }

  static func findById(_ cameraId: String) throws -> (AVCaptureDevice, LensFacingWire) {
    let available = activeAll()
    if let matched = available.first(where: { $0.uniqueID == cameraId }) {
      return (matched, inferFacing(for: matched))
    }
    if let fallback = fallbackDevice() {
      return (fallback, inferFacing(for: fallback))
    }
    throw FilmicCameraError.noCamera("Unknown physical cameraId '\(cameraId)'")
  }

  private static func externalDeviceTypes() -> [AVCaptureDevice.DeviceType] {
    if #available(macOS 14.0, *) {
      return [.external, .continuityCamera]
    }
    return [.externalUnknown]
  }

  private static func builtInCamera() -> AVCaptureDevice? {
    AVCaptureDevice.DiscoverySession(
      deviceTypes: [.builtInWideAngleCamera], mediaType: .video, position: .unspecified
    ).devices.first { !isSuspended($0) }
  }

  static func discoverAll() -> [AVCaptureDevice] {
    AVCaptureDevice.DiscoverySession(
      deviceTypes: [.builtInWideAngleCamera] + externalDeviceTypes(),
      mediaType: .video,
      position: .unspecified
    ).devices
  }

  static func inferFacing(for device: AVCaptureDevice) -> LensFacingWire {
    if isContinuity(device) {
      return .back
    }
    if device.deviceType == .builtInWideAngleCamera {
      return .front
    }
    return .external
  }

  static func lensDescriptor(
    for device: AVCaptureDevice,
    facing: LensFacingWire
  ) -> PhysicalCameraSpecWire {
    let dims = bestDimensions(for: device)
    let equivFocal = isContinuity(device)
      ? FilmicMacCaptureConstants.continuityEquivalentFocalMm
      : FilmicMacCaptureConstants.builtInEquivalentFocalMm
    let sensorW = FilmicMacCaptureConstants.defaultSensorWidthMm
    let sensorH = FilmicMacCaptureConstants.defaultSensorHeightMm
    let focalMm = FilmicRustBridge.focalLengthFromEquivalentMm(
      equivalentFocalMm: equivFocal,
      sensorWidthMm: sensorW,
      sensorHeightMm: sensorH
    )
    let constituent = resolveActiveConstituentTelemetry(for: device)
    let minFocusDiopters: Double = {
      if #available(macOS 12.0, *), device.minimumFocusDistance > 0 {
        return FilmicMacCaptureConstants.millisPerSecond / Double(device.minimumFocusDistance)
      }
      return device.isFocusModeSupported(.autoFocus)
        ? FilmicMacCaptureConstants.defaultMaxDiopters : 0.0
    }()
    return PhysicalCameraSpecWire(
      cameraId: device.uniqueID,
      lensFacing: facing,
      focalLengthMm: focalMm,
      sensorWidthMm: sensorW,
      sensorHeightMm: sensorH,
      pixelWidth: max(1, Int(dims.width)),
      pixelHeight: max(1, Int(dims.height)),
      equivalentFocalMm: equivFocal,
      apertureFNumber: constituent.apertureFNumber,
      minFocusDistanceDiopters: minFocusDiopters,
      hasCalibratedFocalLength: false
    )
  }

  /// Resolves live constituent `uniqueID` and `lensAperture` via `activePrimaryConstituent`
  /// (`#available(macOS 12.0, *)`, e.g. Continuity Camera), falling back to `device` (`B1`).
  static func resolveActiveConstituentTelemetry(for device: AVCaptureDevice) -> (
    activePhysicalCameraId: String,
    apertureFNumber: Double?
  ) {
    FilmicApertureTelemetry.resolveActiveConstituent(for: device)
  }

  private static func activeAll() -> [AVCaptureDevice] {
    discoverAll().filter { !isSuspended($0) }
  }

  static func enumeratePhysicalSpecs() -> [PhysicalCameraSpecWire] {
    let activeDevices = activeAll()
    var seenIds = Set<String>()
    var specs: [PhysicalCameraSpecWire] = []
    for dev in activeDevices where seenIds.insert(dev.uniqueID).inserted {
      specs.append(lensDescriptor(for: dev, facing: inferFacing(for: dev)))
    }
    return specs.sorted { $0.equivalentFocalMm < $1.equivalentFocalMm }
  }

  static func largestSupportedMaxPhotoDimensions(
    for device: AVCaptureDevice
  ) -> CMVideoDimensions? {
    if #available(macOS 13.0, *) {
      return device.activeFormat.supportedMaxPhotoDimensions.max(by: {
        Int($0.width) * Int($0.height) < Int($1.width) * Int($1.height)
      })
    }
    return nil
  }

  static func bestDimensions(for device: AVCaptureDevice) -> CMVideoDimensions {
    largestSupportedMaxPhotoDimensions(for: device)
      ?? CMVideoFormatDescriptionGetDimensions(device.activeFormat.formatDescription)
  }

  private static func fallbackDevice() -> AVCaptureDevice? {
    if let builtIn = builtInCamera() {
      return builtIn
    }
    if let defaultDevice = AVCaptureDevice.default(for: .video), !isSuspended(defaultDevice) {
      return defaultDevice
    }
    return activeAll().first
  }

  private static func externalDevices() -> [AVCaptureDevice] {
    AVCaptureDevice.DiscoverySession(
      deviceTypes: externalDeviceTypes(), mediaType: .video, position: .unspecified
    ).devices
  }

  private static func isContinuity(_ device: AVCaptureDevice) -> Bool {
    guard #available(macOS 13.0, *) else {
      return false
    }
    return device.isContinuityCamera
  }

  private static func isSuspended(_ device: AVCaptureDevice) -> Bool {
    if #available(macOS 14.0, *) {
      return device.isSuspended
    }
    return false
  }
}
