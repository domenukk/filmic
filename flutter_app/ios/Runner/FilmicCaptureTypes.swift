import AVFoundation
import ImageIO
#if canImport(UniformTypeIdentifiers)
  import UniformTypeIdentifiers
#endif

// Shared by the iOS and macOS Runner targets.

/// One shutter release as requested by Dart.
struct StillRequest {
  let mode: CaptureModeWire
  let iso: Int
  let shutterSpeedS: Double
  let orientation: CGImagePropertyOrientation
  let preferMaxResolution: Bool
  let enforceBoundedExposure: Bool
  let flashMode: FlashModeWire

  init(args: FilmicChannelArgs) throws {
    mode = try CaptureModeWire(wire: args.requireString(FilmicCameraArg.captureMode))
    iso = try args.requireInt(FilmicCameraArg.iso)
    shutterSpeedS = try args.requireDouble(FilmicCameraArg.shutterSpeedS)
    orientation = try tiffOrientation(fromCode: args.requireInt(FilmicCameraArg.tiffOrientation))
    preferMaxResolution = try args.optionalBool(FilmicCameraArg.preferMaxResolution) ?? false
    enforceBoundedExposure = try args.optionalBool(FilmicCameraArg.enforceBoundedExposure) ?? false
    flashMode = FlashModeWire(wireOrOff: try args.optionalString(FilmicCameraArg.flashMode))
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
  var cameraId: String? = nil
  var activePhysicalCameraId: String? = nil
  var apertureFNumber: Double? = nil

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
    if let cameraId = cameraId, !cameraId.isEmpty {
      map[FilmicCameraKey.cameraId] = cameraId
    }
    if let activePhysicalCameraId = activePhysicalCameraId, !activePhysicalCameraId.isEmpty {
      map[FilmicCameraKey.activePhysicalCameraId] = activePhysicalCameraId
    }
    if let apertureFNumber = apertureFNumber, apertureFNumber.isFinite && apertureFNumber > 0.0 {
      map[FilmicCameraKey.apertureFNumber] = apertureFNumber
    }
    return map
  }
}

/// Writes negatives into `Library/Caches/captures`.
struct FilmicCaptureCache {
  private static let iosContainerMarker = "/Containers/Data/Application/"

  let directory: URL

  /// Rebases a file URL from a previous iOS app container UUID onto the current
  /// sandbox container when the original path no longer exists after an app update.
  static func resolveSandboxUrl(_ url: URL) -> URL {
    let path = url.path
    if FileManager.default.fileExists(atPath: path) {
      return url
    }
    guard let rebased = rebasedContainerPath(path, onto: NSHomeDirectory()) else {
      return url
    }
    return URL(fileURLWithPath: rebased)
  }

  /// `path` with its `…/Containers/Data/Application/<UUID>` prefix replaced by `home`, or `nil`
  /// when `path` is not inside an app container. The part after the container UUID
  /// (`/Library/…`, `/tmp/…`, `/Documents/…`) is kept, so the simulator (whose container lives
  /// under `~/Library/Developer/…`) and new output files resolve correctly too.
  static func rebasedContainerPath(_ path: String, onto home: String) -> String? {
    guard let marker = path.range(of: iosContainerMarker, options: .backwards) else {
      return nil
    }
    let afterMarker = path[marker.upperBound...]
    guard let uuidEnd = afterMarker.firstIndex(of: "/") else { return nil }
    return home + String(afterMarker[uuidEnd...])
  }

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

  /// Resolves `.` / `..` lexically and resolves symlinks (such as `/var` → `/private/var`) on
  /// the deepest existing ancestor so non-existent subfolders still match their canonical root.
  static func canonicalPath(of url: URL) -> String {
    var current = url.standardizedFileURL
    var missingTail: [String] = []
    let fileManager = FileManager.default
    while !fileManager.fileExists(atPath: current.path) && current.path != "/"
      && !current.path.isEmpty
    {
      missingTail.append(current.lastPathComponent)
      current = current.deletingLastPathComponent()
    }
    var resolved = current.resolvingSymlinksInPath().standardizedFileURL
    for component in missingTail.reversed() {
      resolved.appendPathComponent(component, isDirectory: true)
    }
    return resolved.standardizedFileURL.path
  }

  /// Folder a clip is written to (`S7b`): `requested` when non-empty and inside `allowedRoots`
  /// (created on demand, preserving the caller's path spelling), else the capture cache.
  static func clipDirectory(
    requested: String?,
    allowedRoots: [String] = [NSHomeDirectory(), NSTemporaryDirectory()]
  ) throws -> URL {
    guard let requested = requested, !requested.isEmpty else {
      return try appDefault().directory
    }
    let directory = URL(fileURLWithPath: requested, isDirectory: true)
    let canonicalTarget = canonicalPath(of: directory)
    let isInsideAllowedRoot = allowedRoots.contains { root in
      guard !root.isEmpty else { return false }
      let canonicalRoot = canonicalPath(of: URL(fileURLWithPath: root, isDirectory: true))
      let prefix = canonicalRoot.hasSuffix("/") ? canonicalRoot : canonicalRoot + "/"
      return canonicalTarget == canonicalRoot || canonicalTarget.hasPrefix(prefix)
    }
    guard isInsideAllowedRoot else {
      throw FilmicCameraError.invalidArgument(
        "Clip folder \(requested) is outside the app sandbox")
    }
    do {
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    } catch {
      throw FilmicCameraError.cacheWriteFailed(
        "Cannot create \(directory.path): \(error.localizedDescription)")
    }
    return directory
  }

  func write(_ data: Data, kind: NegativeKind, captureId: String, frameIndex: Int) throws
    -> CachedNegative
  {
    let url = directory.appendingPathComponent("\(captureId)_\(frameIndex)")
      .appendingPathExtension(kind.fileExtension)
    do {
      try data.write(to: url)
    } catch {
      if FileManager.default.fileExists(atPath: url.path) {
        do {
          try FileManager.default.removeItem(at: url)
        } catch let cleanupError {
          NSLog(
            "FilmicCaptureCache: partial file cleanup failed for %@: %@",
            url.path,
            cleanupError.localizedDescription
          )
        }
      }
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

  private static let videoCapturesDirectoryName = "filmic_video_captures"
  private static let rollVideosRelativePath = "roll/videos"
  private static let orphanTempSuffixes = [".tmp", ".part.mp4", ".part.mov"]
  private static let orphanVideoSuffixes = [".mp4", ".mov"]
  private static let prewarmFilePrefix = "filmic_codec_prewarm_"
  private static let orphanMaxAgeSeconds: TimeInterval = 24.0 * 60.0 * 60.0

  /// Sweeps orphan `.tmp` / `.part.mp4` / `.part.mov` / 0-byte video files and stale capture-cache
  /// files off the main thread at plugin startup so crashed recordings never leak storage.
  /// Snapshots `cutoffDate` synchronously so files created at or after startup are never deleted.
  static func sweepOrphanTempFilesAsync(extraDirectories: [URL] = []) {
    let cutoffDate = Date()
    DispatchQueue.global(qos: .utility).async {
      _ = sweepOrphanTempFiles(
        extraDirectories: extraDirectories,
        maxModifiedDate: cutoffDate
      )
    }
  }

  @discardableResult
  static func sweepOrphanTempFiles(
    extraDirectories: [URL] = [],
    activePaths: Set<String> = [],
    now: Date = Date(),
    maxModifiedDate: Date? = nil
  ) -> Int {
    let fm = FileManager.default
    var staleDirs: [URL] = []
    if let caches = fm.urls(for: .cachesDirectory, in: .userDomainMask).first {
      staleDirs.append(
        caches.appendingPathComponent(FilmicCaptureConstants.captureCacheDirectory, isDirectory: true)
      )
      staleDirs.append(
        caches.appendingPathComponent(videoCapturesDirectoryName, isDirectory: true)
      )
    }
    let tempDir = fm.temporaryDirectory
    staleDirs.append(tempDir.appendingPathComponent(videoCapturesDirectoryName, isDirectory: true))

    var tempOnlyDirs: [URL] = extraDirectories
    tempOnlyDirs.append(tempDir)
    if let appSupport = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask).first {
      tempOnlyDirs.append(
        appSupport.appendingPathComponent(rollVideosRelativePath, isDirectory: true)
      )
    }
    if let docs = fm.urls(for: .documentDirectory, in: .userDomainMask).first {
      tempOnlyDirs.append(
        docs.appendingPathComponent(rollVideosRelativePath, isDirectory: true)
      )
    }

    let staleSet = Set(staleDirs.map { $0.standardizedFileURL.path })
    let activeSet = Set(activePaths.map { URL(fileURLWithPath: $0).standardizedFileURL.path })
    var visited = Set<String>()
    var deletedCount = 0

    for dir in tempOnlyDirs + staleDirs {
      let canonicalDir = dir.standardizedFileURL.path
      guard visited.insert(canonicalDir).inserted else { continue }
      var isDir: ObjCBool = false
      guard fm.fileExists(atPath: dir.path, isDirectory: &isDir), isDir.boolValue else { continue }
      let sweepStale = staleSet.contains(canonicalDir)
      let items: [URL]
      do {
        items = try fm.contentsOfDirectory(
          at: dir,
          includingPropertiesForKeys: [.isRegularFileKey, .fileSizeKey, .contentModificationDateKey],
          options: [.skipsHiddenFiles]
        )
      } catch {
        NSLog("FilmicCaptureCache: orphan sweep skipped %@: %@", dir.path, error.localizedDescription)
        continue
      }
      for item in items {
        let canonicalItem = item.standardizedFileURL.path
        if activeSet.contains(canonicalItem) { continue }
        let values = try? item.resourceValues(
          forKeys: [.isRegularFileKey, .fileSizeKey, .contentModificationDateKey]
        )
        guard values?.isRegularFile == true else { continue }
        let lowerName = item.lastPathComponent.lowercased()
        let fileSize = values?.fileSize ?? 0
        let modified = values?.contentModificationDate
        let eligibleByCutoff: Bool
        if let cutoff = maxModifiedDate {
          eligibleByCutoff = modified.map { $0 < cutoff } ?? false
        } else {
          eligibleByCutoff = true
        }
        let isTemp = eligibleByCutoff
          && (orphanTempSuffixes.contains { lowerName.hasSuffix($0) }
            || lowerName.hasPrefix(prewarmFilePrefix))
        let isEmptyVideo = eligibleByCutoff
          && fileSize == 0
          && orphanVideoSuffixes.contains { lowerName.hasSuffix($0) }
        let isStaleCache: Bool
        if sweepStale, let modifiedDate = modified {
          isStaleCache = now.timeIntervalSince(modifiedDate) >= orphanMaxAgeSeconds
        } else {
          isStaleCache = false
        }
        guard isTemp || isEmptyVideo || isStaleCache else { continue }
        do {
          try fm.removeItem(at: item)
          deletedCount += 1
        } catch {
          NSLog("FilmicCaptureCache: failed removing orphan %@: %@", item.path, error.localizedDescription)
        }
      }
    }
    return deletedCount
  }
}

/// Resolution-, FPS-, bit-depth-, and codec-scaled video target bitrates plus crash-safe
/// fragmented MP4/MOV interval shared across iOS and macOS `AVAssetWriter` instances.
enum FilmicVideoBitrate {
  /// Write a movie fragment every 2 seconds so recordings remain recoverable if killed mid-write.
  static let movieFragmentInterval = CMTime(seconds: 2.0, preferredTimescale: 600)

  private static let referencePixels: Double = 1_920.0 * 1_080.0
  private static let referenceFps: Double = 30.0
  private static let reference1080p30Hevc8BitBps: Double = 16_000_000.0
  private static let pixelScalingExponent: Double = 0.70
  private static let fpsScalingExponent: Double = 0.72
  private static let tenBitLogMultiplier: Double = 1.42
  private static let h264CodecMultiplier: Double = 1.35
  private static let minSdrHevcBitRate: Int = 6_000_000
  private static let maxSdrHevcBitRate: Int = 75_000_000
  private static let minLog10HevcBitRate: Int = 12_000_000
  private static let maxLog10HevcBitRate: Int = 100_000_000
  private static let minH264BitRate: Int = 8_000_000
  private static let maxH264BitRate: Int = 100_000_000

  static func targetBitsPerSecond(
    width: Int,
    height: Int,
    fps: Int,
    is10BitLog: Bool,
    codec: AVVideoCodecType
  ) -> Int {
    let safePixels = max(1.0, Double(max(1, width)) * Double(max(1, height)))
    let safeFps = max(1.0, Double(max(1, fps)))
    let pixelScale = pow(safePixels / referencePixels, pixelScalingExponent)
    let fpsScale = pow(safeFps / referenceFps, fpsScalingExponent)
    let depthMultiplier = is10BitLog ? tenBitLogMultiplier : 1.0
    let isH264 = (codec == .h264)
    let codecMultiplier = isH264 ? h264CodecMultiplier : 1.0
    let rawBps = Int(
      (reference1080p30Hevc8BitBps * pixelScale * fpsScale * depthMultiplier * codecMultiplier)
        .rounded()
    )
    let floorBps: Int
    let ceilingBps: Int
    if isH264 {
      floorBps = minH264BitRate
      ceilingBps = maxH264BitRate
    } else if is10BitLog {
      floorBps = minLog10HevcBitRate
      ceilingBps = maxLog10HevcBitRate
    } else {
      floorBps = minSdrHevcBitRate
      ceilingBps = maxSdrHevcBitRate
    }
    return min(max(rawBps, floorBps), ceilingBps)
  }
}

/// Free-space guard checked before starting video recording or clip development on iOS & macOS.
enum FilmicStorageGuard {
  static let minRecordFreeBytes: Int64 = 150 * 1024 * 1024
  static let minDevelopFreeBytes: Int64 = 100 * 1024 * 1024
  static let developSourceSizeMultiplier: Int64 = 2
  private static let bytesPerMiB: Int64 = 1024 * 1024

  static func requiredDevelopBytes(sourceFileBytes: Int64) -> Int64 {
    max(minDevelopFreeBytes, max(0, sourceFileBytes) * developSourceSizeMultiplier)
  }

  static func ensureRecordingSpace(in directory: URL) throws {
    try ensureSufficientSpace(
      in: directory,
      requiredBytes: minRecordFreeBytes,
      operationLabel: "video recording"
    )
  }

  static func ensureDevelopSpace(in outputDirectory: URL, sourceUrl: URL) throws {
    let sourceAttrs = try? FileManager.default.attributesOfItem(atPath: sourceUrl.path)
    let sourceSize = (sourceAttrs?[.size] as? NSNumber)?.int64Value ?? 0
    try ensureSufficientSpace(
      in: outputDirectory,
      requiredBytes: requiredDevelopBytes(sourceFileBytes: sourceSize),
      operationLabel: "video development"
    )
  }

  static func availableBytes(for directory: URL) throws -> Int64 {
    var existing = directory.standardizedFileURL
    let fm = FileManager.default
    while !fm.fileExists(atPath: existing.path) && existing.path != "/" {
      existing = existing.deletingLastPathComponent()
    }
    if #available(iOS 11.0, macOS 10.13, *) {
      if let values = try? existing.resourceValues(
        forKeys: [.volumeAvailableCapacityForImportantUsageKey]
      ),
        let importantBytes = values.volumeAvailableCapacityForImportantUsage,
        importantBytes > 0
      {
        return importantBytes
      }
    }
    let attrs = try fm.attributesOfFileSystem(forPath: existing.path)
    if let freeSize = attrs[.systemFreeSize] as? NSNumber {
      return freeSize.int64Value
    }
    throw FilmicCameraError.insufficientStorage(
      "Could not determine available storage for \(existing.path)"
    )
  }

  private static func ensureSufficientSpace(
    in directory: URL,
    requiredBytes: Int64,
    operationLabel: String
  ) throws {
    let freeBytes: Int64
    do {
      freeBytes = try availableBytes(for: directory)
    } catch {
      throw FilmicCameraError.wrap(error, as: FilmicCameraError.insufficientStorage)
    }
    if freeBytes < requiredBytes {
      let freeMiB = freeBytes / bytesPerMiB
      let requiredMiB = (requiredBytes + bytesPerMiB - 1) / bytesPerMiB
      throw FilmicCameraError.insufficientStorage(
        "Insufficient storage for \(operationLabel): \(freeMiB) MiB free, need at least \(requiredMiB) MiB"
      )
    }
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
  /// Runs `then` once microphone access is decided, prompting the user the first
  /// time (asynchronously — no queue is blocked while the alert is shown).
  static func whenMicrophoneDecided(_ then: @escaping () -> Void) {
    guard AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined else {
      then()
      return
    }
    AVCaptureDevice.requestAccess(for: .audio) { _ in then() }
  }

  static func ensureGranted() throws {
    // The microphone is requested only when the first video recording starts
    // (`whenMicrophoneDecided`): asking for it at camera launch queued the
    // camera prompt behind it and stalled the first start for photo-only users.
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

/// Receives the frames of one `capturePhoto` call, releases the native still-capture gate as soon
/// as sensor capture finishes, and serializes + writes each negative on a serial background I/O
/// queue so AVFoundation callbacks and `sessionQueue` never block on disk writes.
@available(macOS 10.15, *)
final class StillCaptureProcessor: NSObject, AVCapturePhotoCaptureDelegate {
  typealias Completion = (Result<[CachedNegative], FilmicCameraError>, CMVideoDimensions) -> Void

  private static let captureIoQueueLabel = "co.dmnk.filmic.ios.capture_io"
  private static let captureIoQueue = DispatchQueue(
    label: captureIoQueueLabel,
    qos: .userInitiated
  )

  private let kind: NegativeKind
  private let expectedFrames: Int
  private let orientation: CGImagePropertyOrientation
  private let cache: FilmicCaptureCache
  private let captureId = UUID().uuidString
  private let onSensorCaptureFinished: (() -> Void)?
  private let completion: Completion
  private var receivedFrames = 0
  private var dimensions = CMVideoDimensions(width: 0, height: 0)
  private var negatives: [CachedNegative] = []
  private var failure: FilmicCameraError?

  convenience init(
    kind: NegativeKind, expectedFrames: Int, orientation: CGImagePropertyOrientation,
    cache: FilmicCaptureCache, completion: @escaping Completion
  ) {
    self.init(
      kind: kind, expectedFrames: expectedFrames, orientation: orientation,
      cache: cache, onSensorCaptureFinished: nil, completion: completion)
  }

  init(
    kind: NegativeKind, expectedFrames: Int, orientation: CGImagePropertyOrientation,
    cache: FilmicCaptureCache, onSensorCaptureFinished: (() -> Void)?,
    completion: @escaping Completion
  ) {
    self.kind = kind
    self.expectedFrames = expectedFrames
    self.orientation = orientation
    self.cache = cache
    self.onSensorCaptureFinished = onSensorCaptureFinished
    self.completion = completion
  }

  func photoOutput(
    _ output: AVCapturePhotoOutput, didFinishProcessingPhoto photo: AVCapturePhoto, error: Error?
  ) {
    let frameIndex = receivedFrames
    receivedFrames += 1
    if error == nil {
      dimensions = Self.dimensions(of: photo.resolvedSettings, kind: kind)
    }
    let kind = self.kind
    let orientation = self.orientation
    let cache = self.cache
    let captureId = self.captureId
    Self.captureIoQueue.async {
      guard self.failure == nil else {
        return
      }
      if let error = error {
        self.failure = .captureFailed("Frame \(frameIndex): \(error.localizedDescription)")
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
        self.failure = .captureFailed("Frame \(frameIndex): no file data representation")
        return
      }
      do {
        self.negatives.append(
          try cache.write(data, kind: kind, captureId: captureId, frameIndex: frameIndex))
      } catch {
        self.failure = FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)
      }
    }
  }

  func photoOutput(
    _ output: AVCapturePhotoOutput,
    didFinishCaptureFor resolvedSettings: AVCaptureResolvedPhotoSettings, error: Error?
  ) {
    FilmicRustBridge.setStillCaptureActive(false)
    onSensorCaptureFinished?()
    let totalReceived = receivedFrames
    let finalDimensions = dimensions
    let expectedFrames = self.expectedFrames
    let cache = self.cache
    let completion = self.completion
    Self.captureIoQueue.async {
      if self.failure == nil, let error = error {
        self.failure = .captureFailed(error.localizedDescription)
      }
      if self.failure == nil,
        totalReceived != expectedFrames || self.negatives.count != expectedFrames
      {
        self.failure = .captureFailed(
          "Expected \(expectedFrames) frames, received \(self.negatives.count)")
      }
      guard let failure = self.failure else {
        completion(.success(self.negatives), finalDimensions)
        return
      }
      if let discardFailure = cache.discard(self.negatives) {
        completion(
          .failure(.captureFailed("\(failure.message); cleanup failed: \(discardFailure)")),
          finalDimensions)
        return
      }
      completion(.failure(failure), finalDimensions)
    }
  }

  /// RAW frames report their own size; macOS has no RAW photo capture.
  private static func dimensions(of settings: AVCaptureResolvedPhotoSettings, kind: NegativeKind)
    -> CMVideoDimensions
  {
    #if os(iOS)
      if kind == .dng {
        let rawDims = settings.rawPhotoDimensions
        if rawDims.width > 0 && rawDims.height > 0 {
          return rawDims
        }
      }
    #endif
    return settings.photoDimensions
  }
}

/// Magic-byte photo container sniffing & PhotoKit UTType resolution shared across iOS and macOS.
///
/// Preserves `.jxl`, `.webp`, `.png`, `.dng`, `.tif`, and `.jpg` faithfully without ever
/// corrupting JPEG XL (`.jxl`) assets into `.jpg`.
enum FilmicPhotoContainerInspector {
  enum Kind: Equatable {
    case jxl
    case jpeg
    case webp
    case png
    case dng
    case tiff
  }

  static let jpegExtension = "jpg"
  static let jxlExtension = "jxl"
  static let webpExtension = "webp"
  static let pngExtension = "png"
  static let dngExtension = "dng"
  static let tiffExtension = "tif"
  static let tiffLongExtension = "tiff"
  static let jxlUtiIdentifier = "public.jpeg-xl"
  static let webpUtiFallback = "org.webmproject.webp"
  static let pngUtiFallback = "public.png"
  static let dngUtiIdentifier = "com.adobe.raw-image"
  static let tiffUtiFallback = "public.tiff"

  static let strippedSaveExtensions = [
    ".jpeg", ".jpg", ".jxl", ".webp", ".png", ".dng", ".tiff", ".tif",
    ".mp4", ".mov", ".m4v", ".webm",
  ]

  private static let sniffHeaderBytes = 12
  private static let jxlCodestreamMagic: [UInt8] = [0xFF, 0x0A]
  private static let jxlIsobmffMagic: [UInt8] = [
    0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
  ]
  private static let jpegMagic: [UInt8] = [0xFF, 0xD8]
  private static let pngMagic: [UInt8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
  private static let riffMagic: [UInt8] = [0x52, 0x49, 0x46, 0x46]
  private static let webpMagic: [UInt8] = [0x57, 0x45, 0x42, 0x50]
  private static let tiffLittleEndianMagic: [UInt8] = [0x49, 0x49, 0x2A, 0x00]
  private static let tiffBigEndianMagic: [UInt8] = [0x4D, 0x4D, 0x00, 0x2A]
  private static let webpSubHeaderOffset = 8

  /// Strips a single known photo or video extension from `raw` to prevent doubled suffixes.
  static func sanitizeStem(_ raw: String) -> String {
    var stem = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    let lower = stem.lowercased()
    for ext in strippedSaveExtensions where lower.hasSuffix(ext) {
      stem = String(stem.dropLast(ext.count))
      break
    }
    return stem
  }

  /// Sniffs the encoded image container from leading magic bytes (`bytes`), using `pathExtension`
  /// only to disambiguate TIFF vs DNG or when magic bytes are unrecognized.
  static func sniffKind(headerBytes bytes: [UInt8], pathExtension: String) -> Kind {
    let lowerExt = pathExtension.lowercased()
    if bytes.starts(with: jxlIsobmffMagic) || bytes.starts(with: jxlCodestreamMagic) {
      return .jxl
    }
    if bytes.starts(with: jpegMagic) {
      return .jpeg
    }
    if bytes.count >= sniffHeaderBytes,
      bytes.starts(with: riffMagic),
      bytes[webpSubHeaderOffset..<(webpSubHeaderOffset + webpMagic.count)].elementsEqual(webpMagic)
    {
      return .webp
    }
    if bytes.starts(with: pngMagic) {
      return .png
    }
    if bytes.starts(with: tiffLittleEndianMagic) || bytes.starts(with: tiffBigEndianMagic) {
      return lowerExt == dngExtension ? .dng : .tiff
    }
    switch lowerExt {
    case jxlExtension:
      return .jxl
    case webpExtension:
      return .webp
    case pngExtension:
      return .png
    case dngExtension:
      return .dng
    case tiffExtension, tiffLongExtension:
      return .tiff
    default:
      return .jpeg
    }
  }

  /// Resolves the canonical file extension and optional PhotoKit UTI string for `url` by sniffing
  /// magic bytes first and falling back to its path extension.
  static func resolvePhotoExtensionAndUti(for url: URL) -> (String, String?) {
    let headerBytes = readHeaderBytes(from: url)
    let kind = sniffKind(headerBytes: headerBytes, pathExtension: url.pathExtension)
    return extensionAndUti(for: kind)
  }

  static func extensionAndUti(for kind: Kind) -> (String, String?) {
    switch kind {
    case .jxl:
      #if canImport(UniformTypeIdentifiers)
        if #available(iOS 14.0, macOS 11.0, *) {
          if let jxlType = UTType(jxlUtiIdentifier) {
            return (jxlExtension, jxlType.identifier)
          }
          if let extType = UTType(filenameExtension: jxlExtension) {
            return (jxlExtension, extType.identifier)
          }
        }
      #endif
      return (jxlExtension, nil)
    case .webp:
      #if canImport(UniformTypeIdentifiers)
        if #available(iOS 14.0, macOS 11.0, *) {
          return (webpExtension, UTType.webP.identifier)
        }
      #endif
      return (webpExtension, webpUtiFallback)
    case .png:
      #if canImport(UniformTypeIdentifiers)
        if #available(iOS 14.0, macOS 11.0, *) {
          return (pngExtension, UTType.png.identifier)
        }
      #endif
      return (pngExtension, pngUtiFallback)
    case .dng:
      return (dngExtension, dngUtiIdentifier)
    case .tiff:
      #if canImport(UniformTypeIdentifiers)
        if #available(iOS 14.0, macOS 11.0, *) {
          return (tiffExtension, UTType.tiff.identifier)
        }
      #endif
      return (tiffExtension, tiffUtiFallback)
    case .jpeg:
      return (jpegExtension, nil)
    }
  }

  private static func readHeaderBytes(from url: URL) -> [UInt8] {
    do {
      let handle = try FileHandle(forReadingFrom: url)
      defer {
        if #available(iOS 13.0, macOS 10.15, *) {
          do {
            try handle.close()
          } catch {
            NSLog(
              "FilmicPhotoContainerInspector: failed closing handle for %@: %@",
              url.path,
              error.localizedDescription
            )
          }
        } else {
          handle.closeFile()
        }
      }
      if #available(iOS 13.4, macOS 10.15.4, *) {
        let data = try handle.read(upToCount: sniffHeaderBytes) ?? Data()
        return [UInt8](data)
      }
      return [UInt8](handle.readData(ofLength: sniffHeaderBytes))
    } catch {
      NSLog(
        "FilmicPhotoContainerInspector: header sniff read failed for %@: %@",
        url.path,
        error.localizedDescription
      )
      return []
    }
  }
}
