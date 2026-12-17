import Foundation
import Photos
#if canImport(UniformTypeIdentifiers)
  import UniformTypeIdentifiers
#endif

/// File export (`~/Pictures/Filmic/`) and `PHPhotoLibrary` asset import / deletion
/// coordinator for macOS (`S6`, `S38.2`).
@available(macOS 10.15, *)
final class FilmicMacPhotoLibrary {
  struct PicturesWriteOutcome {
    var response: [String: Any]
    let cleanStem: String
    let dstJpegUrl: URL?
    let dstDngUrl: URL?
    let dstVideoUrl: URL?
  }

  /// Copies optional JPEG/WebP, DNG, and/or video files to `~/Pictures/Filmic/`, awaits
  /// `PHPhotoLibrary` import when authorized (capturing `savedPhotosUri = "ph://<localId>"`),
  /// applies optional `capturedAtEpochMs` timestamps, and replaces or skips duplicate Photos
  /// imports when `replaceJpegUri` is set (`S38.2`).
  static func saveToSystemLibrary(
    jpegPath: String?,
    basename: String,
    dngPath: String?,
    videoPath: String? = nil,
    replaceJpegUri: String? = nil,
    capturedAtEpochMs: Int64? = nil,
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    let outcome: PicturesWriteOutcome
    do {
      outcome = try writeFilesToPicturesDirectory(
        jpegPath: jpegPath,
        basename: basename,
        dngPath: dngPath,
        videoPath: videoPath,
        capturedAtEpochMs: capturedAtEpochMs
      )
    } catch {
      completion(.failure(FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed)))
      return
    }
    importIntoMacPhotosLibraryIfAuthorized(
      cleanStem: outcome.cleanStem,
      jpegUrl: outcome.dstJpegUrl,
      dngUrl: outcome.dstDngUrl,
      videoUrl: outcome.dstVideoUrl,
      replaceJpegUri: replaceJpegUri,
      capturedAtEpochMs: capturedAtEpochMs
    ) { savedPhotosUri in
      var response = outcome.response
      if let photosUri = savedPhotosUri {
        response[FilmicCameraKey.savedPhotosUri] = photosUri
      }
      completion(.success(response))
    }
  }

  /// Synchronous entry point preserved for `AppDelegate.saveImageToPhotos`: writes to
  /// `~/Pictures/Filmic/` immediately and schedules optional `PHPhotoLibrary` import.
  static func saveToPicturesAndStartImport(
    jpegPath: String?,
    basename: String,
    dngPath: String?,
    videoPath: String? = nil,
    replaceJpegUri: String? = nil,
    capturedAtEpochMs: Int64? = nil
  ) throws -> [String: Any] {
    let outcome = try writeFilesToPicturesDirectory(
      jpegPath: jpegPath,
      basename: basename,
      dngPath: dngPath,
      videoPath: videoPath,
      capturedAtEpochMs: capturedAtEpochMs
    )
    importIntoMacPhotosLibraryIfAuthorized(
      cleanStem: outcome.cleanStem,
      jpegUrl: outcome.dstJpegUrl,
      dngUrl: outcome.dstDngUrl,
      videoUrl: outcome.dstVideoUrl,
      replaceJpegUri: replaceJpegUri,
      capturedAtEpochMs: capturedAtEpochMs
    ) { _ in }
    return outcome.response
  }

  /// Deletes PhotoKit assets matching `ph://<localId>` or `<UUID>/L0/...` identifiers
  /// from the macOS Photos library using `.readWrite` authorization (`S38.2`).
  static func deleteFromSystemLibrary(
    uris: [String],
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    let ids = FilmicPhotoKitUri.deduplicatedLocalIdentifiers(uris)
    guard !ids.isEmpty else {
      completion(.success([FilmicCameraKey.deletedCount: 0]))
      return
    }
    requestPhotosReadWriteAuthorization { granted in
      guard granted else {
        completion(.success([FilmicCameraKey.deletedCount: 0]))
        return
      }
      let assets = PHAsset.fetchAssets(withLocalIdentifiers: ids, options: nil)
      let matchCount = assets.count
      guard matchCount > 0 else {
        completion(.success([FilmicCameraKey.deletedCount: 0]))
        return
      }
      PHPhotoLibrary.shared().performChanges({
        PHAssetChangeRequest.deleteAssets(assets)
      }) { success, error in
        if !success, let error = error {
          NSLog(
            "FilmicMacPhotoLibrary: deleteAssets declined or failed: %@",
            error.localizedDescription
          )
        }
        completion(.success([FilmicCameraKey.deletedCount: success ? matchCount : 0]))
      }
    }
  }

  static func writeFilesToPicturesDirectory(
    jpegPath: String?,
    basename: String,
    dngPath: String?,
    videoPath: String?,
    capturedAtEpochMs: Int64? = nil
  ) throws -> PicturesWriteOutcome {
    let cleanStem = sanitizeStem(basename)
    guard !cleanStem.isEmpty else {
      throw FilmicCameraError.invalidArgument("basename must not be empty")
    }
    let srcJpegUrl = try resolveExistingSaveUrl(jpegPath, label: "Photo")
    let srcDngUrl = try resolveExistingSaveUrl(dngPath, label: "DNG")
    let srcVideoUrl = try resolveExistingSaveUrl(videoPath, label: "Video")
    guard srcJpegUrl != nil || srcDngUrl != nil || srcVideoUrl != nil else {
      throw FilmicCameraError.invalidArgument(
        "At least one of jpegPath, dngPath, or videoPath must be provided"
      )
    }
    let filmicDir = try ensureFilmicPicturesDirectory()
    let creationDate = resolveOptionalCreationDate(capturedAtEpochMs: capturedAtEpochMs)
    var response: [String: Any] = [FilmicCameraKey.saved: true]
    var dstJpegUrl: URL?
    if let validJpeg = srcJpegUrl {
      let (photoExt, _) = resolvePhotoExtensionAndUti(for: validJpeg)
      let target = filmicDir.appendingPathComponent("\(cleanStem).\(photoExt)")
      try copyReplacingIfNeeded(from: validJpeg, to: target)
      applyCreationDateIfPresent(creationDate, to: target)
      dstJpegUrl = target
      response[FilmicMacCaptureConstants.savedJpegPathKey] = target.path
      response[FilmicCameraKey.savedJpegUri] = target.path
    }
    var dstDngUrl: URL?
    if let validDng = srcDngUrl {
      let target = filmicDir.appendingPathComponent(
        "\(cleanStem).\(FilmicMacCaptureConstants.dngExtension)")
      try copyReplacingIfNeeded(from: validDng, to: target)
      applyCreationDateIfPresent(creationDate, to: target)
      dstDngUrl = target
      response[FilmicMacCaptureConstants.savedDngPathKey] = target.path
      response[FilmicCameraKey.savedDngUri] = target.path
    }
    var dstVideoUrl: URL?
    if let validVideo = srcVideoUrl {
      let rawExt = validVideo.pathExtension.lowercased()
      let ext = rawExt.isEmpty ? FilmicMacCaptureConstants.defaultVideoExtension : rawExt
      let target = filmicDir.appendingPathComponent("\(cleanStem).\(ext)")
      try copyReplacingIfNeeded(from: validVideo, to: target)
      applyCreationDateIfPresent(creationDate, to: target)
      dstVideoUrl = target
      response[FilmicMacCaptureConstants.savedVideoPathKey] = target.path
      response[FilmicCameraKey.savedVideoUri] = target.path
    }
    return PicturesWriteOutcome(
      response: response,
      cleanStem: cleanStem,
      dstJpegUrl: dstJpegUrl,
      dstDngUrl: dstDngUrl,
      dstVideoUrl: dstVideoUrl
    )
  }

  static func sanitizeStem(_ raw: String) -> String {
    FilmicPhotoContainerInspector.sanitizeStem(raw)
  }

  static func resolveExistingSaveUrl(_ rawPath: String?, label: String) throws -> URL? {
    guard let trimmed = rawPath?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty
    else {
      return nil
    }
    let url = URL(fileURLWithPath: trimmed)
    guard FileManager.default.fileExists(atPath: url.path) else {
      throw FilmicCameraError.invalidArgument("\(label) file does not exist: \(trimmed)")
    }
    return url
  }

  static func ensureFilmicPicturesDirectory() throws -> URL {
    let picturesBase =
      FileManager.default.urls(for: .picturesDirectory, in: .userDomainMask).first
      ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(
        FilmicMacCaptureConstants.picturesRootFallbackName,
        isDirectory: true
      )
    let filmicDir = picturesBase.appendingPathComponent(
      FilmicMacCaptureConstants.picturesSubfolderName,
      isDirectory: true
    )
    do {
      try FileManager.default.createDirectory(at: filmicDir, withIntermediateDirectories: true)
    } catch {
      throw FilmicCameraError.cacheWriteFailed(
        "Failed to create \(filmicDir.path): \(error.localizedDescription)"
      )
    }
    return filmicDir
  }

  static func copyReplacingIfNeeded(from src: URL, to dst: URL) throws {
    guard src.standardizedFileURL != dst.standardizedFileURL else { return }
    do {
      if FileManager.default.fileExists(atPath: dst.path) {
        try FileManager.default.removeItem(at: dst)
      }
      try FileManager.default.copyItem(at: src, to: dst)
    } catch {
      throw FilmicCameraError.cacheWriteFailed(
        "Failed copying \(src.lastPathComponent) to \(dst.path): \(error.localizedDescription)"
      )
    }
  }

  static func importIntoMacPhotosLibraryIfAuthorized(
    cleanStem: String,
    jpegUrl: URL?,
    dngUrl: URL?,
    videoUrl: URL?,
    replaceJpegUri: String? = nil,
    capturedAtEpochMs: Int64? = nil,
    completion: @escaping (String?) -> Void
  ) {
    let trimmedReplace = replaceJpegUri?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    let replaceableAssetId = resolveReplaceablePhotosAssetId(trimmedReplace)
    let creationDate = resolveOptionalCreationDate(capturedAtEpochMs: capturedAtEpochMs) ?? Date()

    let performImport = {
      var placeholderLocalId: String?
      PHPhotoLibrary.shared().performChanges({
        if let videoUrl, FileManager.default.fileExists(atPath: videoUrl.path) {
          let request = PHAssetChangeRequest.creationRequestForAssetFromVideo(
            atFileURL: videoUrl)
          request?.creationDate = creationDate
          placeholderLocalId = request?.placeholderForCreatedAsset?.localIdentifier
          return
        }
        if jpegUrl != nil || dngUrl != nil {
          let creation = PHAssetCreationRequest.forAsset()
          creation.creationDate = creationDate
          if let validJpegUrl = jpegUrl {
            let (photoExt, photoUti) = resolvePhotoExtensionAndUti(for: validJpegUrl)
            let options = PHAssetResourceCreationOptions()
            options.originalFilename = "\(cleanStem).\(photoExt)"
            if let uti = photoUti {
              options.uniformTypeIdentifier = uti
            }
            creation.addResource(with: .photo, fileURL: validJpegUrl, options: options)
          }
          if let validDngUrl = dngUrl {
            let options = PHAssetResourceCreationOptions()
            options.originalFilename = "\(cleanStem).\(FilmicMacCaptureConstants.dngExtension)"
            creation.addResource(
              with: jpegUrl != nil ? .alternatePhoto : .photo,
              fileURL: validDngUrl,
              options: options
            )
          }
          placeholderLocalId = creation.placeholderForCreatedAsset?.localIdentifier
        }
      }) { success, error in
        if !success {
          if let error = error {
            NSLog(
              "FilmicMacPhotoLibrary: optional PHPhotoLibrary import failed: %@",
              error.localizedDescription
            )
          }
          completion(nil)
          return
        }
        let savedPhotosUri = placeholderLocalId.flatMap { localId in
          localId.isEmpty ? nil : FilmicPhotoKitUri.format(localId)
        }
        guard let oldAssetId = replaceableAssetId, oldAssetId != placeholderLocalId else {
          completion(savedPhotosUri)
          return
        }
        let superseded = PHAsset.fetchAssets(withLocalIdentifiers: [oldAssetId], options: nil)
        guard superseded.count > 0 else {
          completion(savedPhotosUri)
          return
        }
        if dngUrl == nil && fetchResultContainsPairedDngResource(superseded) {
          completion(savedPhotosUri)
          return
        }
        PHPhotoLibrary.shared().performChanges({
          PHAssetChangeRequest.deleteAssets(superseded)
        }) { deleted, deleteError in
          if !deleted, let deleteError = deleteError {
            NSLog(
              "FilmicMacPhotoLibrary: replacing prior asset %@ skipped: %@",
              oldAssetId,
              deleteError.localizedDescription
            )
          }
          completion(savedPhotosUri)
        }
      }
    }

    if #available(macOS 11.0, *), PHPhotoLibrary.authorizationStatus(for: .addOnly) == .notDetermined
    {
      PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
        guard status == .authorized || status == .limited else {
          completion(nil)
          return
        }
        performImport()
      }
      return
    }
    guard isPhotosAddAuthorized() || isPhotosReadWriteAuthorized() else {
      completion(nil)
      return
    }
    performImport()
  }

  private static func resolveOptionalCreationDate(capturedAtEpochMs: Int64?) -> Date? {
    guard let ms = capturedAtEpochMs, ms > 0 else {
      return nil
    }
    return Date(timeIntervalSince1970: Double(ms) / FilmicMacCaptureConstants.millisPerSecond)
  }

  private static func applyCreationDateIfPresent(_ date: Date?, to fileUrl: URL) {
    guard let date = date else { return }
    do {
      try FileManager.default.setAttributes(
        [.creationDate: date, .modificationDate: date],
        ofItemAtPath: fileUrl.path
      )
    } catch {
      NSLog(
        "FilmicMacPhotoLibrary: could not stamp creationDate on %@: %@",
        fileUrl.path,
        error.localizedDescription
      )
    }
  }

  private static func resolvePhotoExtensionAndUti(for url: URL) -> (String, String?) {
    FilmicPhotoContainerInspector.resolvePhotoExtensionAndUti(for: url)
  }

  private static func resolveReplaceablePhotosAssetId(_ rawReplaceUri: String) -> String? {
    guard !rawReplaceUri.isEmpty,
      isPhotosReadWriteAuthorized(),
      let candidateId = FilmicPhotoKitUri.normalizeLocalIdentifier(rawReplaceUri)
    else {
      return nil
    }
    let existing = PHAsset.fetchAssets(withLocalIdentifiers: [candidateId], options: nil)
    return existing.count > 0 ? candidateId : nil
  }

  private static func fetchResultContainsPairedDngResource(
    _ assets: PHFetchResult<PHAsset>
  ) -> Bool {
    for idx in 0..<assets.count {
      let resources = PHAssetResource.assetResources(for: assets.object(at: idx))
      let hasDng = resources.contains { resource in
        resource.type == .alternatePhoto
          || resource.originalFilename.lowercased().hasSuffix(
            ".\(FilmicMacCaptureConstants.dngExtension)"
          )
      }
      if hasDng {
        return true
      }
    }
    return false
  }

  private static func isPhotosAddAuthorized() -> Bool {
    if #available(macOS 11.0, *) {
      let status = PHPhotoLibrary.authorizationStatus(for: .addOnly)
      return status == .authorized || status == .limited
    }
    return PHPhotoLibrary.authorizationStatus() == .authorized
  }

  private static func isPhotosReadWriteAuthorized() -> Bool {
    if #available(macOS 11.0, *) {
      let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
      return status == .authorized || status == .limited
    }
    return PHPhotoLibrary.authorizationStatus() == .authorized
  }

  private static func requestPhotosReadWriteAuthorization(_ handler: @escaping (Bool) -> Void) {
    if #available(macOS 11.0, *) {
      PHPhotoLibrary.requestAuthorization(for: .readWrite) { status in
        handler(status == .authorized || status == .limited)
      }
    } else {
      PHPhotoLibrary.requestAuthorization { status in
        handler(status == .authorized)
      }
    }
  }
}
