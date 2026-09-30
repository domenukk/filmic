import AVFoundation
import ImageIO

// Shared by the iOS and macOS Runner targets.

/// One shutter release as requested by Dart.
struct StillRequest {
  let mode: CaptureModeWire
  let iso: Int
  let shutterSpeedS: Double
  let orientation: CGImagePropertyOrientation

  init(args: FilmicChannelArgs) throws {
    mode = try CaptureModeWire(wire: args.requireString(FilmicCameraArg.captureMode))
    iso = try args.requireInt(FilmicCameraArg.iso)
    shutterSpeedS = try args.requireDouble(FilmicCameraArg.shutterSpeedS)
    orientation = try tiffOrientation(fromCode: args.requireInt(FilmicCameraArg.tiffOrientation))
  }
}

/// A negative written into the capture cache.
struct CachedNegative {
  let url: URL
  let kind: NegativeKind

  var channelMap: [String: Any] {
    [FilmicCameraKey.path: url.path, FilmicCameraKey.kind: kind.rawValue]
  }
}

/// Result of one shutter release, sent to Dart as a map.
struct CapturePayload {
  let tier: CaptureTier
  let width: Int
  let height: Int
  let deviceMake: String
  let deviceModel: String
  let negatives: [CachedNegative]
  let lensFacing: LensFacingWire
  let sensorOrientationDegrees: Int
  let fallbackReason: String?

  var channelMap: [String: Any] {
    var map: [String: Any] = [
      FilmicCameraKey.tier: tier.rawValue,
      FilmicCameraKey.width: width,
      FilmicCameraKey.height: height,
      FilmicCameraKey.deviceMake: deviceMake,
      FilmicCameraKey.deviceModel: deviceModel,
      FilmicCameraKey.negatives: negatives.map { $0.channelMap },
      FilmicCameraKey.sensorOrientationDegrees: sensorOrientationDegrees,
      FilmicCameraKey.lensFacing: lensFacing.rawValue,
    ]
    if let fallbackReason = fallbackReason {
      map[FilmicCameraKey.fallbackReason] = fallbackReason
    }
    return map
  }
}

/// Writes negatives into `Library/Caches/captures`.
struct FilmicCaptureCache {
  let directory: URL

  static func appDefault() throws -> FilmicCaptureCache {
    let fileManager = FileManager.default
    guard let caches = fileManager.urls(for: .cachesDirectory, in: .userDomainMask).first else {
      throw FilmicCameraError.cacheWriteFailed("No caches directory for the app sandbox")
    }
    let directory = caches.appendingPathComponent(
      FilmicCaptureConstants.captureCacheDirectory, isDirectory: true)
    do {
      try fileManager.createDirectory(at: directory, withIntermediateDirectories: true)
    } catch {
      throw FilmicCameraError.cacheWriteFailed(
        "Cannot create \(directory.path): \(error.localizedDescription)")
    }
    return FilmicCaptureCache(directory: directory)
  }

  func write(_ data: Data, kind: NegativeKind, captureId: String, frameIndex: Int) throws
    -> CachedNegative
  {
    let url = directory.appendingPathComponent("\(captureId)_\(frameIndex)")
      .appendingPathExtension(kind.fileExtension)
    do {
      try data.write(to: url, options: .atomic)
    } catch {
      throw FilmicCameraError.cacheWriteFailed(
        "Cannot write \(url.path): \(error.localizedDescription)")
    }
    return CachedNegative(url: url, kind: kind)
  }

  /// Removes the files of a failed capture; a removal failure is reported
  /// alongside the original capture error.
  func discard(_ negatives: [CachedNegative]) -> String? {
    var failures: [String] = []
    for negative in negatives {
      do {
        try FileManager.default.removeItem(at: negative.url)
      } catch {
        failures.append("\(negative.url.path): \(error.localizedDescription)")
      }
    }
    return failures.isEmpty ? nil : failures.joined(separator: "; ")
  }
}

/// Replaces the orientation tag of the written file. DNGs carry the
/// Rust-computed TIFF orientation; JPEGs stay sensor-native (`.up`).
#if os(iOS)
final class OrientationMetadataCustomizer: NSObject,
  AVCapturePhotoFileDataRepresentationCustomizer
{
  private let orientation: CGImagePropertyOrientation

  init(orientation: CGImagePropertyOrientation) {
    self.orientation = orientation
  }

  func replacementMetadata(for photo: AVCapturePhoto) -> [String: Any]? {
    var metadata = photo.metadata
    metadata[kCGImagePropertyOrientation as String] = orientation.rawValue
    let tiffKey = kCGImagePropertyTIFFDictionary as String
    var tiff = metadata[tiffKey] as? [String: Any] ?? [:]
    tiff[kCGImagePropertyTIFFOrientation as String] = orientation.rawValue
    metadata[tiffKey] = tiff
    return metadata
  }
}
#endif

/// Blocks the session queue until camera access is decided.
enum FilmicCameraPermission {
  static func ensureGranted() throws {
    switch AVCaptureDevice.authorizationStatus(for: .video) {
    case .authorized:
      return
    case .notDetermined:
      let decided = DispatchSemaphore(value: 0)
      var granted = false
      AVCaptureDevice.requestAccess(for: .video) { answer in
        granted = answer
        decided.signal()
      }
      decided.wait()
      guard granted else {
        throw FilmicCameraError.permissionRequired
      }
    case .denied, .restricted:
      throw FilmicCameraError.permissionRequired
    @unknown default:
      throw FilmicCameraError.permissionRequired
    }
  }
}

/// Receives the frames of one `capturePhoto` call and writes each into the
/// capture cache. All callbacks of one capture arrive on the same
/// AVFoundation queue.
@available(macOS 10.15, *)
final class StillCaptureProcessor: NSObject, AVCapturePhotoCaptureDelegate {
  typealias Completion = (Result<[CachedNegative], FilmicCameraError>, CMVideoDimensions) -> Void

  private let kind: NegativeKind
  private let expectedFrames: Int
  private let orientation: CGImagePropertyOrientation
  private let cache: FilmicCaptureCache
  private let captureId = UUID().uuidString
  private let completion: Completion
  private var negatives: [CachedNegative] = []
  private var failure: FilmicCameraError?
  private var dimensions = CMVideoDimensions(width: 0, height: 0)

  init(
    kind: NegativeKind, expectedFrames: Int, orientation: CGImagePropertyOrientation,
    cache: FilmicCaptureCache, completion: @escaping Completion
  ) {
    self.kind = kind
    self.expectedFrames = expectedFrames
    self.orientation = orientation
    self.cache = cache
    self.completion = completion
  }

  func photoOutput(
    _ output: AVCapturePhotoOutput, didFinishProcessingPhoto photo: AVCapturePhoto, error: Error?
  ) {
    guard failure == nil else {
      return
    }
    if let error = error {
      failure = .captureFailed("Frame \(negatives.count): \(error.localizedDescription)")
      return
    }
    let data: Data?
    #if os(iOS)
      let fileOrientation: CGImagePropertyOrientation = kind == .dng ? orientation : .up
      let customizer = OrientationMetadataCustomizer(orientation: fileOrientation)
      data = photo.fileDataRepresentation(with: customizer)
    #else
      data = photo.fileDataRepresentation()
    #endif
    guard let data = data else {
      failure = .captureFailed("Frame \(negatives.count): no file data representation")
      return
    }
    do {
      negatives.append(
        try cache.write(data, kind: kind, captureId: captureId, frameIndex: negatives.count))
    } catch {
      failure = FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)
      return
    }
    dimensions = Self.dimensions(of: photo.resolvedSettings, kind: kind)
  }

  func photoOutput(
    _ output: AVCapturePhotoOutput,
    didFinishCaptureFor resolvedSettings: AVCaptureResolvedPhotoSettings, error: Error?
  ) {
    if failure == nil, let error = error {
      failure = .captureFailed(error.localizedDescription)
    }
    if failure == nil, negatives.count != expectedFrames {
      failure = .captureFailed("Expected \(expectedFrames) frames, received \(negatives.count)")
    }
    guard let failure = failure else {
      completion(.success(negatives), dimensions)
      return
    }
    if let discardFailure = cache.discard(negatives) {
      completion(
        .failure(.captureFailed("\(failure.message); cleanup failed: \(discardFailure)")),
        dimensions)
      return
    }
    completion(.failure(failure), dimensions)
  }

  /// RAW frames report their own size; macOS has no RAW photo capture.
  private static func dimensions(of settings: AVCaptureResolvedPhotoSettings, kind: NegativeKind)
    -> CMVideoDimensions
  {
    #if os(iOS)
      if kind == .dng {
        return settings.rawPhotoDimensions
      }
    #endif
    return settings.photoDimensions
  }
}
