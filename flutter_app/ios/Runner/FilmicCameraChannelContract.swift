import AVFoundation
import CoreMedia
import ImageIO

#if os(iOS)
  import Flutter
#elseif os(macOS)
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Platform-channel names shared with Dart.
///
/// Must match `flutter_app/lib/src/services/hardware_camera_channel.dart`
/// and `CameraChannelContract.kt`.
enum FilmicCameraChannel {
  static let methods = "co.dmnk.filmic.camera/hardware_camera"
  static let control = "co.dmnk.filmic.camera/control"
  static let orientation = "co.dmnk.filmic.camera/orientation"
  static let telemetry = "co.dmnk.filmic.camera/telemetry"
  static let share = "co.dmnk.filmic/camera"
  static let externalImport = "co.dmnk.filmic/external_import"
  static let displayPosture = "co.dmnk.filmic/display_posture"
}

/// Method names and keys on [FilmicCameraChannel.displayPosture] (`display_posture_service.dart`).
enum FilmicDisplayPostureContract {
  static let getDisplayPosture = "getDisplayPosture"
  static let onDisplayPostureChanged = "onDisplayPostureChanged"
  static let keyHingeStatus = "hingeStatus"
  static let keyHingeAngleDegrees = "hingeAngleDegrees"
  static let keyDivisionRects = "divisionRects"
  static let keyOcclusionRects = "occlusionRects"
  static let keyIsFoldableDevice = "isFoldableDevice"
  static let keyLeft = "left"
  static let keyTop = "top"
  static let keyWidth = "width"
  static let keyHeight = "height"
  static let statusUnknown = "unknown"
  static let statusClosed = "closed"
  static let statusPartiallyOpen = "partiallyOpen"
  static let statusFullyOpen = "fullyOpen"
}

/// Method names and keys on [FilmicCameraChannel.externalImport] (`file_drop_service_io.dart`).
enum FilmicExternalImportContract {
  static let consumePendingImports = "consumePendingImports"
  static let onExternalFilesOpened = "onExternalFilesOpened"
  static let keyPath = "path"
  static let keyFileName = "fileName"
  static let stagingDirName = "incoming_imports"
}

/// Methods on [FilmicCameraChannel.share] (`NativeShareService`).
enum FilmicShareMethod: String {
  case shareFiles
  case shareText
  case saveImageToPhotos
}

/// Argument keys on [FilmicCameraChannel.share] (`NativeShareService`).
enum FilmicShareArg {
  static let paths = "paths"
  static let displayNames = "displayNames"
  static let text = "text"
  static let subject = "subject"
  static let path = "path"
}

/// Methods on [FilmicCameraChannel.methods] and [FilmicCameraChannel.control].
enum FilmicCameraMethod: String {
  case probeCapabilities
  case startLiveStream
  case pollPreviewFrame
  case captureStillPhoto
  case stopLiveStream
  case selectPhysicalCamera
  case setFocusMeteringPoint
  case setExposureBias
  case setAeAfLock
  case setWhiteBalanceLock
  case setManualFocus
  case setManualExposure
  case setAutoExposureLimits
  case prepareShutterHalfPress
  case cancelShutterHalfPress
  case releaseShutterFromZslRing
  case saveToSystemLibrary
  case deleteFromSystemLibrary
  case startVideoRecording
  case stopVideoRecording
  case benchmarkVideoModes
  case developLogVideoClip
  case queryGpsLocation
  case startLocationUpdates
  case stopLocationUpdates
  case setZoomFactor
  case requestLocationPermission
  case developVideoClip
  case videoDevelopProgress
  case cancelVideoDevelop
  case extractVideoScrubFrames
  case extractVideoFrameAtMs
  case inspectVideoClip
  case configureVideoMode
  case setFlashConfiguration
  case setHardwareShutterEnabled
  case syncCameraControls
  case onHardwareShutterEvent
  case onThermalPressureChanged
}

/// Argument keys sent by Dart.
enum FilmicCameraArg {
  static let lensFacing = "lensFacing"
  static let width = "width"
  static let height = "height"
  static let captureMode = "captureMode"
  static let iso = "iso"
  static let shutterSpeedS = "shutterSpeedS"
  static let tiffOrientation = "tiffOrientation"
  static let cameraId = "cameraId"
  static let normX = "normX"
  static let normY = "normY"
  static let sensorLeft = "sensorLeft"
  static let sensorTop = "sensorTop"
  static let sensorRight = "sensorRight"
  static let sensorBottom = "sensorBottom"
  static let evStops = "evStops"
  static let locked = "locked"
  static let focusDioptersOrNorm = "focusDioptersOrNorm"
  static let exposureTimeNs = "exposureTimeNs"
  static let jpegPath = "jpegPath"
  static let dngPath = "dngPath"
  static let videoPath = "videoPath"
  static let basename = "basename"
  static let relativePath = "relativePath"
  static let fps = "fps"
  static let orientationDegrees = "orientationDegrees"
  static let record10BitLog = "record10BitLog"
  static let logSource = "logSource"
  static let recipeJson = "recipeJson"
  static let enableAudio = "enableAudio"
  static let sourceClipPath = "sourceClipPath"
  static let outputClipPath = "outputClipPath"
  static let developJobId = "developJobId"
  static let stockId = "stockId"
  static let continuousTracking = "continuousTracking"
  static let zoomFactor = "zoomFactor"
  /// Persistent folder for a recorded clip (Log originals are kept for grading in post).
  static let outputDirectory = "outputDirectory"
  static let enforceBoundedExposure = "enforceBoundedExposure"
  static let minExposureTimeNs = "minExposureTimeNs"
  static let maxExposureTimeNs = "maxExposureTimeNs"
  static let minIso = "minIso"
  static let maxIso = "maxIso"
  static let slowestShutterSeconds = "slowestShutterSeconds"
  static let fastestShutterSeconds = "fastestShutterSeconds"
  static let enforceReciprocalShutter = "enforceReciprocalShutter"
  static let reciprocalSafetyFactor = "reciprocalSafetyFactor"
  static let effectiveFocalLengthMm = "effectiveFocalLengthMm"
  static let flashMode = "flashMode"
  static let afAssistLight = "afAssistLight"
  static let afAssistTorchFraction = "afAssistTorchFraction"
  static let enabled = "enabled"
  static let shutterAction = "shutterAction"
  static let preferMaxResolution = "preferMaxResolution"
  static let uris = "uris"
  static let replaceJpegUri = "replaceJpegUri"
  static let replacePhotoUri = "replacePhotoUri"
  static let capturedAtEpochMs = "capturedAtEpochMs"
  static let videoStabilizationMode = "videoStabilizationMode"
  static let lock180ShutterAngle = "lock180ShutterAngle"
  static let hdrOutput = "hdrOutput"
  static let audioInputMode = "audioInputMode"
  static let gpsLatitude = "gpsLatitude"
  static let gpsLongitude = "gpsLongitude"
  static let gpsAltitude = "gpsAltitude"
  static let zoomMin = "zoomMin"
  static let zoomMax = "zoomMax"
  static let zoomStops = "zoomStops"
  static let evMin = "evMin"
  static let evMax = "evMax"
  static let filmStockNames = "filmStockNames"
  static let filmStockIndex = "filmStockIndex"
  static let frameCount = "frameCount"
  static let maxEdge = "maxEdge"
  static let timeMs = "timeMs"
  static let exactFrame = "exactFrame"
}

/// Wire actions for physical Volume keys and iOS 17.2+ / 18.0+ Camera Control (`AVCaptureEventInteraction`).
enum HardwareShutterActionWire: String {
  case triggerShutter
  case halfPressFocus
  case cancelHalfPress
  /// Camera Control zoom, relative to the main camera (`1.0` = main lens).
  case zoomChanged
  case exposureBiasChanged
  /// Camera Control film picker; carries the index into the synced film stock names.
  case filmStockSelected
}

/// Keys of maps returned to Dart.
enum FilmicCameraKey {
  static let hasCameraHardware = "hasCameraHardware"
  static let supportsRawSensor = "supportsRawSensor"
  static let cameraId = "cameraId"
  static let deviceMake = "deviceMake"
  static let deviceModel = "deviceModel"
  static let cfaPattern = "cfaPattern"
  static let sensorWidth = "sensorWidth"
  static let sensorHeight = "sensorHeight"
  static let lensFacing = "lensFacing"
  static let sensorOrientationDegrees = "sensorOrientationDegrees"
  static let rawResolutionMode = "rawResolutionMode"
  static let fallbackReason = "fallbackReason"
  static let physicalCameras = "physicalCameras"
  static let focalLengthMm = "focalLengthMm"
  static let sensorWidthMm = "sensorWidthMm"
  static let sensorHeightMm = "sensorHeightMm"
  static let pixelWidth = "pixelWidth"
  static let pixelHeight = "pixelHeight"
  static let equivalentFocalMm = "equivalentFocalMm"
  static let hasCalibratedFocalLength = "hasCalibratedFocalLength"
  static let apertureFNumber = "apertureFNumber"
  static let supportsFocusRegions = "supportsFocusRegions"
  static let supportsExposureRegions = "supportsExposureRegions"
  static let supportsAeLock = "supportsAeLock"
  static let supportsAfLock = "supportsAfLock"
  static let supportsManualFocus = "supportsManualFocus"
  static let supportsFaceDetection = "supportsFaceDetection"
  static let supportsFlash = "supportsFlash"
  static let supportsTorch = "supportsTorch"
  static let supportsVariableTorchStrength = "supportsVariableTorchStrength"
  static let focusDistanceCalibration = "focusDistanceCalibration"
  static let minFocusDistanceDiopters = "minFocusDistanceDiopters"
  static let exposureCompensationRangeStops = "exposureCompensationRangeStops"
  static let minEv = "minEv"
  static let maxEv = "maxEv"
  static let stepEv = "stepEv"
  static let exposureTimeRangeNs = "exposureTimeRangeNs"
  static let minNs = "minNs"
  static let maxNs = "maxNs"
  static let isoRange = "isoRange"
  static let minIso = "minIso"
  static let maxIso = "maxIso"
  static let supportedLogSource = "supportedLogSource"
  static let supports10BitHdrEncode = "supports10BitHdrEncode"
  static let maxSensorWidth = "maxSensorWidth"
  static let maxSensorHeight = "maxSensorHeight"
  /// Another camera facing/device exists to flip to (e.g. rear while on a single-lens front camera).
  static let supportsCameraFlip = "supportsCameraFlip"
  /// The camera can be flipped / switched without interrupting an active recording.
  static let supportsCameraSwitchWhileRecording = "supportsCameraSwitchWhileRecording"
  /// The still-capture methods work while a recording is active.
  static let supportsStillCaptureWhileRecording = "supportsStillCaptureWhileRecording"
  static let maxVideoFps = "maxVideoFps"
  static let supportsOpticalStabilization = "supportsOpticalStabilization"
  static let supportsVideoStabilization = "supportsVideoStabilization"
  static let started = "started"
  static let audioPermissionDenied = "audioPermissionDenied"
  static let audioRmsLinear = "audioRmsLinear"
  static let audioPeakLinear = "audioPeakLinear"
  static let applied = "applied"
  static let previewTextureId = "previewTextureId"
  static let previewRenderMode = "previewRenderMode"
  static let tier = "tier"
  static let width = "width"
  static let height = "height"
  static let negatives = "negatives"
  static let path = "path"
  static let kind = "kind"
  static let exposureLatencyMs = "exposureLatencyMs"
  static let rgbBytes = "rgbBytes"
  static let cropFactor = "cropFactor"
  static let detectedFaces = "detectedFaces"
  static let centerXNorm = "centerXNorm"
  static let centerYNorm = "centerYNorm"
  static let widthNorm = "widthNorm"
  static let heightNorm = "heightNorm"
  static let confidence = "confidence"
  static let gravityX = "x"
  static let gravityY = "y"
  static let gravityZ = "z"
  static let gravitySource = "source"
  static let displayRotationDegrees = "displayRotationDegrees"
  static let saved = "saved"
  static let savedJpegUri = "savedJpegUri"
  static let savedDngUri = "savedDngUri"
  static let savedVideoUri = "savedVideoUri"
  static let savedPhotosUri = "savedPhotosUri"
  static let deletedCount = "deletedCount"
  static let videoFilePath = "videoFilePath"
  static let developProgress = "developProgress"
  static let developedFrames = "developedFrames"
  static let developElapsedMs = "developElapsedMs"
  static let xmpSidecarPath = "xmpSidecarPath"
  static let posterBmpBytes = "posterBmpBytes"
  static let scrubFrameBmps = "scrubFrameBmps"
  static let frameBmpBytes = "frameBmpBytes"
  static let fps = "fps"
  static let durationMs = "durationMs"
  static let droppedFrames = "droppedFrames"
  static let orientationDegrees = "orientationDegrees"
  static let is10BitLog = "is10BitLog"
  static let logSource = "logSource"
  static let mp4ColrBoxBytes = "mp4ColrBoxBytes"
  static let modes = "modes"
  static let isSustainable = "isSustainable"
  static let measuredFrameMs = "measuredFrameMs"
  static let status = "status"
  static let latitude = "latitude"
  static let longitude = "longitude"
  static let altitude = "altitude"
  static let timestampUtcS = "timestampUtcS"
  static let afState = "afState"
  /// Stops the sensor still falls short of the metered target once auto exposure has run out
  /// of shutter and ISO (`0` while it can still reach the target).
  static let exposureShortfallEv = "exposureShortfallEv"
  static let afSceneChanged = "afSceneChanged"
  static let aeExposureTargetOffsetEv = "aeExposureTargetOffsetEv"
  static let isAdjustingExposure = "isAdjustingExposure"
  static let supportsVariableAperture = "supportsVariableAperture"
  static let activePhysicalCameraId = "activePhysicalCameraId"
  static let textureId = "textureId"
  static let thermalState = "thermalState"
  static let systemPressureLevel = "systemPressureLevel"
  static let systemPressureFactors = "systemPressureFactors"
  static let videoStabilizationMode = "videoStabilizationMode"
  static let isHdr10BitOutput = "isHdr10BitOutput"
  static let valid = "valid"
}

/// Hardware autofocus state wire representation (`HardwareAfState` in Dart).
enum AfStateWire: String {
  case inactive
  case passiveScan
  case passiveFocused
  case activeScan
  case focusedLocked
  case notFocusedLocked
  case passiveUnfocused
}

/// Error codes returned through `FlutterError` (same strings as Android).
enum FilmicCameraErrorCode {
  static let invalidArgument = "INVALID_ARGUMENT"
  static let permissionRequired = "CAMERA_PERMISSION_REQUIRED"
  static let noCamera = "NO_CAMERA"
  static let openFailed = "CAMERA_OPEN_FAILED"
  static let sessionConfigureFailed = "SESSION_CONFIGURE_FAILED"
  static let notActive = "CAMERA_NOT_ACTIVE"
  static let captureFailed = "CAPTURE_FAILED"
  static let cacheWriteFailed = "CACHE_WRITE_FAILED"
  static let insufficientStorage = "INSUFFICIENT_STORAGE"
  static let gravityUnavailable = "GRAVITY_SENSOR_UNAVAILABLE"
  static let previewFailed = "PREVIEW_FRAME_FAILED"
}

/// Typed plugin failures; each maps to one [FilmicCameraErrorCode].
enum FilmicCameraError: Error {
  case invalidArgument(String)
  case permissionRequired
  case noCamera(String)
  case openFailed(String)
  case sessionConfigureFailed(String)
  case notActive
  case captureFailed(String)
  case cacheWriteFailed(String)
  case insufficientStorage(String)
  case gravityUnavailable(String)
  case previewFailed(String)

  var code: String {
    switch self {
    case .invalidArgument: return FilmicCameraErrorCode.invalidArgument
    case .permissionRequired: return FilmicCameraErrorCode.permissionRequired
    case .noCamera: return FilmicCameraErrorCode.noCamera
    case .openFailed: return FilmicCameraErrorCode.openFailed
    case .sessionConfigureFailed: return FilmicCameraErrorCode.sessionConfigureFailed
    case .notActive: return FilmicCameraErrorCode.notActive
    case .captureFailed: return FilmicCameraErrorCode.captureFailed
    case .cacheWriteFailed: return FilmicCameraErrorCode.cacheWriteFailed
    case .insufficientStorage: return FilmicCameraErrorCode.insufficientStorage
    case .gravityUnavailable: return FilmicCameraErrorCode.gravityUnavailable
    case .previewFailed: return FilmicCameraErrorCode.previewFailed
    }
  }

  var message: String {
    switch self {
    case .permissionRequired: return "Camera permission not granted"
    case .notActive: return "No live camera session; call startLiveStream first"
    case .invalidArgument(let detail), .noCamera(let detail), .openFailed(let detail),
      .sessionConfigureFailed(let detail), .captureFailed(let detail),
      .cacheWriteFailed(let detail), .insufficientStorage(let detail),
      .gravityUnavailable(let detail), .previewFailed(let detail):
      return detail
    }
  }

  var flutterError: FlutterError {
    FlutterError(code: code, message: message, details: nil)
  }

  /// Wraps any error thrown on the session queue into a typed plugin error.
  static func wrap(_ error: Error, as fallback: (String) -> FilmicCameraError) -> FilmicCameraError {
    if let typed = error as? FilmicCameraError {
      return typed
    }
    return fallback(error.localizedDescription)
  }
}

/// Strict reader over a method-call argument map.
struct FilmicChannelArgs {
  private let map: [String: Any]
  private let method: FilmicCameraMethod

  init(_ arguments: Any?, method: FilmicCameraMethod) throws {
    guard let map = arguments as? [String: Any] else {
      throw FilmicCameraError.invalidArgument("\(method.rawValue): expected an argument map")
    }
    self.map = map
    self.method = method
  }

  func requireString(_ key: String) throws -> String {
    guard let value = map[key] as? String else {
      throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be a String")
    }
    return value
  }

  private func requireNumber<T>(
    _ key: String,
    typeName: String,
    convert: (NSNumber) -> T
  ) throws -> T {
    if let value = map[key] as? T {
      return value
    }
    if let number = map[key] as? NSNumber {
      return convert(number)
    }
    throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be \(typeName)")
  }

  func requireInt(_ key: String) throws -> Int {
    try requireNumber(key, typeName: "an int") { $0.intValue }
  }

  func requireInt64(_ key: String) throws -> Int64 {
    try requireNumber(key, typeName: "an int64") { $0.int64Value }
  }

  func requireDouble(_ key: String) throws -> Double {
    try requireNumber(key, typeName: "a double") { $0.doubleValue }
  }

  func requireBool(_ key: String) throws -> Bool {
    guard let value = map[key] as? Bool else {
      throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be a bool")
    }
    return value
  }

  func optionalString(_ key: String) throws -> String? {
    guard let raw = map[key], !(raw is NSNull) else {
      return nil
    }
    guard let value = raw as? String else {
      throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be a String or nil")
    }
    return value
  }

  func optionalBool(_ key: String) throws -> Bool? {
    guard let raw = map[key], !(raw is NSNull) else {
      return nil
    }
    if let value = raw as? Bool {
      return value
    }
    if let number = raw as? NSNumber {
      return number.boolValue
    }
    throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be a bool or nil")
  }

  private func optionalNumber<T>(
    _ key: String,
    typeName: String,
    convert: (NSNumber) -> T
  ) throws -> T? {
    guard let raw = map[key], !(raw is NSNull) else {
      return nil
    }
    if let value = raw as? T {
      return value
    }
    if let number = raw as? NSNumber {
      return convert(number)
    }
    throw FilmicCameraError.invalidArgument(
      "\(method.rawValue): '\(key)' must be \(typeName) or nil"
    )
  }

  func optionalInt(_ key: String) throws -> Int? {
    try optionalNumber(key, typeName: "an int") { $0.intValue }
  }

  func optionalDoubleList(_ key: String) throws -> [Double]? {
    guard let raw = map[key], !(raw is NSNull) else {
      return nil
    }
    guard let numbers = raw as? [NSNumber] else {
      throw FilmicCameraError.invalidArgument(
        "\(method.rawValue): '\(key)' must be a list of numbers or nil"
      )
    }
    return numbers.map { $0.doubleValue }
  }

  func optionalStringList(_ key: String) throws -> [String]? {
    guard let raw = map[key], !(raw is NSNull) else {
      return nil
    }
    guard let strings = raw as? [String] else {
      throw FilmicCameraError.invalidArgument(
        "\(method.rawValue): '\(key)' must be a list of strings or nil"
      )
    }
    return strings
  }

  func optionalInt64(_ key: String) throws -> Int64? {
    try optionalNumber(key, typeName: "an int64") { $0.int64Value }
  }

  func optionalDouble(_ key: String) throws -> Double? {
    try optionalNumber(key, typeName: "a double") { $0.doubleValue }
  }

  func optionalStringArray(_ key: String) throws -> [String] {
    guard let raw = map[key], !(raw is NSNull) else {
      return []
    }
    guard let items = raw as? [Any] else {
      throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be a List or nil")
    }
    return items.compactMap { $0 as? String }
  }
}

/// Normalized hardware face bounding box (`HardwareFaceRect` in Dart, `S5`).
struct DetectedFaceWire {
  let centerXNorm: Double
  let centerYNorm: Double
  let widthNorm: Double
  let heightNorm: Double
  let confidence: Double

  var channelMap: [String: Any] {
    [
      FilmicCameraKey.centerXNorm: centerXNorm,
      FilmicCameraKey.centerYNorm: centerYNorm,
      FilmicCameraKey.widthNorm: widthNorm,
      FilmicCameraKey.heightNorm: heightNorm,
      FilmicCameraKey.confidence: confidence,
    ]
  }
}

/// Camera direction on the channel (`CameraLensFacing` in Dart).
enum LensFacingWire: String {
  case back
  case front
  case external

  init(wire: String) throws {
    guard let value = LensFacingWire(rawValue: wire) else {
      throw FilmicCameraError.invalidArgument("Unknown lens facing '\(wire)'")
    }
    self = value
  }
}

/// Shutter modes sent by Dart (`CaptureMode.name`).
enum CaptureModeWire: String {
  case singleRawDng
  case singleFilmJpeg
  case burstStack4x
  case bracketHdr3x
  case multiExposure2x
  case photo
  case video

  init(wire: String) throws {
    guard let value = CaptureModeWire(rawValue: wire) else {
      throw FilmicCameraError.invalidArgument("Unknown capture mode '\(wire)'")
    }
    self = value
  }

  var wantsRaw: Bool { self != .singleFilmJpeg && self != .video }

  /// Exposure shift of each frame in stops.
  var evStops: [Double] {
    switch self {
    case .singleRawDng, .singleFilmJpeg, .multiExposure2x, .photo, .video:
      return [0]
    case .burstStack4x:
      return Array(repeating: 0, count: FilmicCaptureConstants.burstFrameCount)
    case .bracketHdr3x:
      return [-FilmicCaptureConstants.hdrBracketEv, 0, FilmicCaptureConstants.hdrBracketEv]
    }
  }

  var isBurst: Bool { evStops.count > 1 }
}

/// TIFF/EXIF orientation computed in Rust; the plugin only forwards it.
func tiffOrientation(fromCode code: Int) throws -> CGImagePropertyOrientation {
  guard let raw = UInt32(exactly: code), let orientation = CGImagePropertyOrientation(rawValue: raw)
  else {
    throw FilmicCameraError.invalidArgument("TIFF orientation must be 1..8, got \(code)")
  }
  return orientation
}

/// Negative container written into the capture cache.
enum NegativeKind: String {
  case dng
  case jpeg

  var fileExtension: String {
    switch self {
    case .dng: return "dng"
    case .jpeg: return "jpg"
    }
  }
}

/// Capture tier reported to Dart (`HardwareCameraCaptureTier.wire`).
enum CaptureTier: String {
  case hardwareRaw16Dng
  case hardwareBayerBurst16
  case hardwareJpegFallback
}

/// Sensor readout of the still stream (`RawResolutionMode` in Dart).
enum RawResolutionMode: String {
  case standard
  case maximumResolution
  case none
}

/// Focus distance scale calibration (`FocusScaleCalibration` in Dart, `S5`).
enum FocusCalibrationWire: String {
  case uncalibrated
  case approximate
  case calibrated
}

/// 10-bit / RAW log source capability (`HardwareLogSource` in Dart, `S7b`).
enum LogSourceWire: String {
  case none
  case appleLog
  case hlg10
  case filmicLogFromRaw
}

/// Microphone input signal conditioning mode (`ProAudioInputMode` in Dart).
enum AudioInputModeWire: String, Equatable {
  case standard
  case unprocessed

  init(wireOrDefault wire: String?) {
    guard let wire = wire, let matched = AudioInputModeWire(rawValue: wire) else {
      self = .standard
      return
    }
    self = matched
  }
}

/// Hardware flash / continuous LED torch mode (`FlashMode` in Dart).
enum FlashModeWire: String, Equatable {
  case off
  case auto
  case on
  case torch

  init(wireOrOff wire: String?) {
    guard let wire = wire, let matched = FlashModeWire(rawValue: wire) else {
      self = .off
      return
    }
    self = matched
  }

  var isContinuousTorch: Bool { self == .torch }
  var wantsStillStrobe: Bool { self == .auto || self == .on }
}

/// Optional 20% AF-assist helping light (`AfAssistLightMode` in Dart).
enum AfAssistLightWire: String, Equatable {
  case off
  case low20Percent

  static let defaultLowTorchFraction: Float = 0.20

  init(wireOrOff wire: String?) {
    guard let wire = wire, let matched = AfAssistLightWire(rawValue: wire) else {
      self = .off
      return
    }
    self = matched
  }

  var isEnabled: Bool { self == .low20Percent }
}

/// Immutable snapshot of the active flash & 20% AF-assist configuration.
struct FilmicFlashConfiguration: Equatable {
  static let minTorchLevel: Float = 0.05
  static let maxTorchLevel: Float = 1.0

  let flashMode: FlashModeWire
  let afAssistLight: AfAssistLightWire
  let afAssistTorchFraction: Float

  init(
    flashMode: FlashModeWire = .off,
    afAssistLight: AfAssistLightWire = .off,
    afAssistTorchFraction: Float = AfAssistLightWire.defaultLowTorchFraction
  ) {
    self.flashMode = flashMode
    self.afAssistLight = afAssistLight
    self.afAssistTorchFraction = afAssistTorchFraction
  }

  init(args: FilmicChannelArgs) throws {
    let flashWire = try args.optionalString(FilmicCameraArg.flashMode)
    let afAssistWire = try args.optionalString(FilmicCameraArg.afAssistLight)
    let fraction = (try args.optionalDouble(FilmicCameraArg.afAssistTorchFraction)).map(Float.init)
      ?? AfAssistLightWire.defaultLowTorchFraction
    self.init(
      flashMode: FlashModeWire(wireOrOff: flashWire),
      afAssistLight: AfAssistLightWire(wireOrOff: afAssistWire),
      afAssistTorchFraction: fraction
    )
  }

  var clampedAfAssistTorchLevel: Float {
    guard afAssistTorchFraction.isFinite && afAssistTorchFraction > 0.0 else {
      return AfAssistLightWire.defaultLowTorchFraction
    }
    return min(max(afAssistTorchFraction, Self.minTorchLevel), Self.maxTorchLevel)
  }
}

/// Physical camera specification (`PhysicalCameraSpec` in Dart, `S3`).
struct PhysicalCameraSpecWire {
  let cameraId: String
  let lensFacing: LensFacingWire
  let focalLengthMm: Double
  let sensorWidthMm: Double
  let sensorHeightMm: Double
  let pixelWidth: Int
  let pixelHeight: Int
  let equivalentFocalMm: Double
  /// Maximum aperture (`AVCaptureDevice.lensAperture`), or `nil` when unreported.
  var apertureFNumber: Double? = nil
  /// Closest focus distance in diopters (`1000 / minimumFocusDistance`, `0.0` when fixed-focus).
  var minFocusDistanceDiopters: Double? = nil
  /// `true` iff `equivalentFocalMm` was derived from hardware-reported FoV / optical zoom rather than a default placeholder.
  var hasCalibratedFocalLength: Bool = true

  var channelMap: [String: Any] {
    var map: [String: Any] = [
      FilmicCameraKey.cameraId: cameraId,
      FilmicCameraKey.lensFacing: lensFacing.rawValue,
      FilmicCameraKey.focalLengthMm: focalLengthMm,
      FilmicCameraKey.sensorWidthMm: sensorWidthMm,
      FilmicCameraKey.sensorHeightMm: sensorHeightMm,
      FilmicCameraKey.pixelWidth: pixelWidth,
      FilmicCameraKey.pixelHeight: pixelHeight,
      FilmicCameraKey.equivalentFocalMm: equivalentFocalMm,
      FilmicCameraKey.hasCalibratedFocalLength: hasCalibratedFocalLength,
    ]
    if let aperture = apertureFNumber {
      map[FilmicCameraKey.apertureFNumber] = aperture
    }
    if let minFocusDiopters = minFocusDistanceDiopters {
      map[FilmicCameraKey.minFocusDistanceDiopters] = minFocusDiopters
    }
    return map
  }
}

/// Sensor behind a gravity event (`GravitySource` in Dart).
enum GravitySourceWire: String {
  case gravity
  case accelerometer
}

/// Named capture constants shared by the iOS and macOS plugins.
enum FilmicCaptureConstants {
  static let deviceMake = "Apple"
  static let burstFrameCount = 4
  static let hdrBracketEv = 1.5
  static let captureCacheDirectory = "captures"
  /// Demosaiced (ProRAW / JPEG-only) cameras have no CFA.
  static let noCfaPattern = "NONE"
  static let minCropFactor = 1.0
  static let maxCropFactor = 8.0
  static let nanosPerSecond = 1_000_000_000.0
  static let defaultReciprocalSafetyFactor = 1.0
  static let minReciprocalSafetyFactor = 0.25
  static let minReciprocalFocalDenomMm = 1.0
  static let tapAfTimeoutSeconds: TimeInterval = 0.70
  static let tapAfAssistTimeoutSeconds: TimeInterval = 1.10
  static let tapAfSettledGraceSeconds: TimeInterval = 0.06
  static let stillAfConvergenceTimeoutSeconds: TimeInterval = 0.45
  static let stillAfLowLightTimeoutSeconds: TimeInterval = 0.85
  static let lowLightReferenceIsoThreshold: Float = 640.0
  static let lowLightReferenceExposureSeconds: Double = 1.0 / 30.0
  static let minVariableApertureStopCount = 1
  static let subjectAreaDidChangeNotificationName = "AVCaptureDeviceSubjectAreaDidChangeNotification"
  static let minScrubFrameCount = 2
  static let defaultScrubFrameCount = 16
  static let maxScrubFrameCount = 24
  static let minScrubMaxEdge = 128
  static let defaultScrubMaxEdge = 480
  static let defaultSingleFrameMaxEdge = 1080
  static let maxScrubMaxEdge = 1280
  static let scrubTimescale: CMTimeScale = 1_000
  static let scrubToleranceMs: Int64 = 120
  static let rgbaChannels = 4
  static let bitsPerComponent = 8
}

/// Canonical `ph://<localIdentifier>` URI formatting and PhotoKit identifier normalization
/// shared across the iOS and macOS `PHPhotoLibrary` bridges (`S38.2`).
enum FilmicPhotoKitUri {
  static let schemePrefix = "ph://"
  private static let uriSchemeSeparator = "://"
  private static let posixPathPrefix = "/"
  private static let homeTildePrefix = "~"

  static func format(_ localIdentifier: String) -> String {
    let trimmed = localIdentifier.trimmingCharacters(in: .whitespacesAndNewlines)
    if trimmed.lowercased().hasPrefix(schemePrefix) {
      let body = String(trimmed.dropFirst(schemePrefix.count))
      return "\(schemePrefix)\(body)"
    }
    return "\(schemePrefix)\(trimmed)"
  }

  static func normalizeLocalIdentifier(_ rawUri: String) -> String? {
    let trimmed = rawUri.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else {
      return nil
    }
    if trimmed.lowercased().hasPrefix(schemePrefix) {
      let id = String(trimmed.dropFirst(schemePrefix.count))
        .trimmingCharacters(in: .whitespacesAndNewlines)
      return id.isEmpty ? nil : id
    }
    guard !trimmed.contains(uriSchemeSeparator),
      !trimmed.hasPrefix(posixPathPrefix),
      !trimmed.hasPrefix(homeTildePrefix)
    else {
      return nil
    }
    return trimmed
  }

  static func deduplicatedLocalIdentifiers(_ rawUris: [String]) -> [String] {
    var seen = Set<String>()
    var ordered: [String] = []
    for raw in rawUris {
      guard let normalized = normalizeLocalIdentifier(raw) else { continue }
      if seen.insert(normalized).inserted {
        ordered.append(normalized)
      }
    }
    return ordered
  }
}

/// Resolved auto-exposure guardrail bounds (`S31.2`) shared by iOS and macOS plugins.
struct FilmicAutoExposureLimitArgs {
  let minExposureTimeNs: Int64
  let maxExposureTimeNs: Int64
  let minIso: Int
  let maxIso: Int

  init(from args: FilmicChannelArgs) throws {
    var minExpNs = max(0, (try args.optionalInt64(FilmicCameraArg.minExposureTimeNs)) ?? 0)
    var maxExpNs = max(0, (try args.optionalInt64(FilmicCameraArg.maxExposureTimeNs)) ?? 0)
    let resolvedMinIso = max(0, (try args.optionalInt(FilmicCameraArg.minIso)) ?? 0)
    let resolvedMaxIso = max(0, (try args.optionalInt(FilmicCameraArg.maxIso)) ?? 0)
    let slowestShutterSeconds =
      (try args.optionalDouble(FilmicCameraArg.slowestShutterSeconds)) ?? 0.0
    let fastestShutterSeconds =
      (try args.optionalDouble(FilmicCameraArg.fastestShutterSeconds)) ?? 0.0
    let enforceReciprocalShutter =
      (try args.optionalBool(FilmicCameraArg.enforceReciprocalShutter)) ?? false
    let reciprocalSafetyFactor =
      (try args.optionalDouble(FilmicCameraArg.reciprocalSafetyFactor))
      ?? FilmicCaptureConstants.defaultReciprocalSafetyFactor
    let effectiveFocalLengthMm =
      (try args.optionalDouble(FilmicCameraArg.effectiveFocalLengthMm)) ?? 0.0

    if minExpNs <= 0 && fastestShutterSeconds.isFinite && fastestShutterSeconds > 0.0 {
      minExpNs = Int64((fastestShutterSeconds * FilmicCaptureConstants.nanosPerSecond).rounded())
    }
    if maxExpNs <= 0 && slowestShutterSeconds.isFinite && slowestShutterSeconds > 0.0 {
      maxExpNs = Int64((slowestShutterSeconds * FilmicCaptureConstants.nanosPerSecond).rounded())
    }
    if enforceReciprocalShutter && effectiveFocalLengthMm.isFinite && effectiveFocalLengthMm > 0.0 {
      let safeFactor = reciprocalSafetyFactor.isFinite && reciprocalSafetyFactor > 0.0
        ? max(reciprocalSafetyFactor, FilmicCaptureConstants.minReciprocalSafetyFactor)
        : FilmicCaptureConstants.defaultReciprocalSafetyFactor
      let denom = max(
        effectiveFocalLengthMm * safeFactor,
        FilmicCaptureConstants.minReciprocalFocalDenomMm
      )
      let reciprocalNs = Int64((FilmicCaptureConstants.nanosPerSecond / denom).rounded())
      maxExpNs = maxExpNs > 0 ? min(maxExpNs, reciprocalNs) : reciprocalNs
    }
    self.minExposureTimeNs = max(0, minExpNs)
    self.maxExposureTimeNs = max(0, maxExpNs)
    self.minIso = resolvedMinIso
    self.maxIso = resolvedMaxIso
  }
}

/// Validated ISO-6709 QuickTime location metadata shared by iOS and macOS `AVAssetWriter` recorders.
struct FilmicVideoLocationMetadata: Equatable {
  static let minLatitudeDeg = -90.0
  static let maxLatitudeDeg = 90.0
  static let minLongitudeDeg = -180.0
  static let maxLongitudeDeg = 180.0
  private static let posixLocale = Locale(identifier: "en_US_POSIX")
  private static let coordScale = 10_000.0
  private static let coordScaleInt = 10_000
  private static let coordFracDigits = 4
  private static let latIntDigits = 2
  private static let lonIntDigits = 3
  private static let altFormat = "%+.1f"

  let latitudeDeg: Double
  let longitudeDeg: Double
  let altitudeM: Double?

  init?(latitudeDeg: Double?, longitudeDeg: Double?, altitudeM: Double? = nil) {
    guard let lat = latitudeDeg, let lon = longitudeDeg, lat.isFinite, lon.isFinite,
      lat >= Self.minLatitudeDeg, lat <= Self.maxLatitudeDeg,
      lon >= Self.minLongitudeDeg, lon <= Self.maxLongitudeDeg
    else { return nil }
    self.latitudeDeg = lat == 0.0 ? 0.0 : lat
    self.longitudeDeg = lon == 0.0 ? 0.0 : lon
    self.altitudeM = altitudeM.flatMap { $0.isFinite ? ($0 == 0.0 ? 0.0 : $0) : nil }
  }

  /// Formats a signed decimal degree with deterministic ASCII `.` and leading zeros.
  /// Avoids `swift-foundation`'s localized `String(format: "%+09.4f", locale:)` space-padding quirk.
  private static func formatSignedCoordinate(_ value: Double, intDigits: Int) -> String {
    let scaled = Int((abs(value) * Self.coordScale).rounded())
    let sign = (value < 0.0 && scaled > 0) ? "-" : "+"
    let intStr = String(scaled / Self.coordScaleInt)
    let intPad = String(repeating: "0", count: max(0, intDigits - intStr.count))
    let fracStr = String(scaled % Self.coordScaleInt)
    let fracPad = String(repeating: "0", count: max(0, Self.coordFracDigits - fracStr.count))
    return "\(sign)\(intPad)\(intStr).\(fracPad)\(fracStr)"
  }

  var iso6709String: String {
    let lat = Self.formatSignedCoordinate(latitudeDeg, intDigits: Self.latIntDigits)
    let lon = Self.formatSignedCoordinate(longitudeDeg, intDigits: Self.lonIntDigits)
    guard let alt = altitudeM else { return "\(lat)\(lon)/" }
    return "\(lat)\(lon)\(String(format: Self.altFormat, locale: Self.posixLocale, alt))/"
  }

  func attach(to writer: AVAssetWriter) {
    let item = AVMutableMetadataItem()
    if writer.outputFileType == .mov {
      item.identifier = .quickTimeMetadataLocationISO6709
      item.dataType = kCMMetadataDataType_QuickTimeMetadataLocation_ISO6709 as String
    } else {
      item.identifier = .quickTimeUserDataLocationISO6709
      item.dataType = kCMMetadataBaseDataType_UTF8 as String
    }
    item.value = iso6709String as NSString
    writer.metadata = writer.metadata + [item]
  }
}

/// Injects a clip-level fallback `film_stock` into `recipeJson` only when the recipe omits one
/// (or sets it to `null`/empty), normalizing Dart camelCase `FilmStockId` names to canonical
/// Rust PascalCase `FilmStockId` variants, shared by iOS and macOS video develop handlers.
enum FilmicRecipeStockFallback {
  private static let recipeContainerKey = "recipe"
  private static let recipeFilmStockKey = "film_stock"
  private static let nullLiteral = "null"

  private static let camelToPascalStockIds: [String: String] = [
    "standard": "Standard",
    "nostalgicSun": "NostalgicSun",
    "golden200": "Golden200",
    "streetNeg": "StreetNeg",
    "vivid400": "Vivid400",
    "chrome64": "Chrome64",
    "sundayMorning": "SundayMorning",
    "tungsten800T": "Tungsten800T",
    "compactCcd": "CompactCcd",
    "ironAndSilver": "IronAndSilver",
    "classicBw": "ClassicBw",
    "fadedNewsprint": "FadedNewsprint",
  ]

  static func normalizeToPascalCase(_ stockId: String) -> String {
    let trimmed = stockId.trimmingCharacters(in: .whitespacesAndNewlines)
    if let mapped = camelToPascalStockIds[trimmed] {
      return mapped
    }
    guard let first = trimmed.first else { return trimmed }
    return String(first).uppercased() + trimmed.dropFirst()
  }

  private static func hasExplicitFilmStock(_ value: Any?) -> Bool {
    guard let raw = value as? String else { return false }
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    return !trimmed.isEmpty && trimmed.caseInsensitiveCompare(nullLiteral) != .orderedSame
  }

  /// Returns the PascalCase-normalized fallback `stockId` only when `recipeJson` omits an
  /// explicit `film_stock`, matching Android `HardwareCameraVideoAndLibraryHandler`.
  static func resolveFallbackStockName(recipeJson: String, stockId: String?) -> String? {
    guard
      let rawStock = stockId?.trimmingCharacters(in: .whitespacesAndNewlines),
      !rawStock.isEmpty
    else { return nil }
    if let data = recipeJson.data(using: .utf8),
      let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    {
      if let nested = root[recipeContainerKey] as? [String: Any],
        hasExplicitFilmStock(nested[recipeFilmStockKey])
      {
        return nil
      }
      if hasExplicitFilmStock(root[recipeFilmStockKey]) {
        return nil
      }
    }
    return normalizeToPascalCase(rawStock)
  }

  static func ensureFilmStock(_ recipeJson: String, stockId: String?) -> String {
    guard
      let normalizedStock = resolveFallbackStockName(recipeJson: recipeJson, stockId: stockId),
      let data = recipeJson.data(using: .utf8),
      var root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    else { return recipeJson }
    if var nested = root[recipeContainerKey] as? [String: Any] {
      nested[recipeFilmStockKey] = normalizedStock
      root[recipeContainerKey] = nested
    } else {
      root[recipeFilmStockKey] = normalizedStock
    }
    guard
      let encoded = try? JSONSerialization.data(withJSONObject: root),
      let text = String(data: encoded, encoding: .utf8)
    else { return recipeJson }
    return text
  }
}
