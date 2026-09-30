import AVFoundation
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
  static let methods = "com.filmic.camera/hardware_camera"
  static let control = "com.filmic.camera/control"
  static let orientation = "com.filmic.camera/orientation"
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
  case setManualFocus
  case setManualExposure
  case prepareShutterHalfPress
  case releaseShutterFromZslRing
  case saveToSystemLibrary
  case startVideoRecording
  case stopVideoRecording
  case benchmarkVideoModes
  case developLogVideoClip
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
  static let supportsFocusRegions = "supportsFocusRegions"
  static let supportsExposureRegions = "supportsExposureRegions"
  static let supportsAeLock = "supportsAeLock"
  static let supportsAfLock = "supportsAfLock"
  static let supportsManualFocus = "supportsManualFocus"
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
  static let started = "started"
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
  static let gravityX = "x"
  static let gravityY = "y"
  static let gravityZ = "z"
  static let gravitySource = "source"
  static let saved = "saved"
  static let savedJpegUri = "savedJpegUri"
  static let savedDngUri = "savedDngUri"
  static let videoFilePath = "videoFilePath"
  static let xmpSidecarPath = "xmpSidecarPath"
  static let posterBmpBytes = "posterBmpBytes"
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
      .cacheWriteFailed(let detail), .gravityUnavailable(let detail),
      .previewFailed(let detail):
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

  func requireInt(_ key: String) throws -> Int {
    if let value = map[key] as? Int {
      return value
    }
    if let number = map[key] as? NSNumber {
      return number.intValue
    }
    throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be an int")
  }

  func requireInt64(_ key: String) throws -> Int64 {
    if let value = map[key] as? Int64 {
      return value
    }
    if let number = map[key] as? NSNumber {
      return number.int64Value
    }
    throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be an int64")
  }

  func requireDouble(_ key: String) throws -> Double {
    if let value = map[key] as? Double {
      return value
    }
    if let number = map[key] as? NSNumber {
      return number.doubleValue
    }
    throw FilmicCameraError.invalidArgument("\(method.rawValue): '\(key)' must be a double")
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

  init(wire: String) throws {
    guard let value = CaptureModeWire(rawValue: wire) else {
      throw FilmicCameraError.invalidArgument("Unknown capture mode '\(wire)'")
    }
    self = value
  }

  var wantsRaw: Bool { self != .singleFilmJpeg }

  /// Exposure shift of each frame in stops.
  var evStops: [Double] {
    switch self {
    case .singleRawDng, .singleFilmJpeg:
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

  var channelMap: [String: Any] {
    [
      FilmicCameraKey.cameraId: cameraId,
      FilmicCameraKey.lensFacing: lensFacing.rawValue,
      FilmicCameraKey.focalLengthMm: focalLengthMm,
      FilmicCameraKey.sensorWidthMm: sensorWidthMm,
      FilmicCameraKey.sensorHeightMm: sensorHeightMm,
      FilmicCameraKey.pixelWidth: pixelWidth,
      FilmicCameraKey.pixelHeight: pixelHeight,
      FilmicCameraKey.equivalentFocalMm: equivalentFocalMm,
    ]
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
}
