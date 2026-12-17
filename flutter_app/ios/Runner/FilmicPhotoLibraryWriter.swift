import Foundation
import Photos

/// Saves and removes developed JPEG/JXL/WebP/PNG photos, paired DNG negatives, and video clips
/// in the iOS system photo library via `PHPhotoLibrary.shared().performChanges` (`S6`, `S38.2`).
final class FilmicPhotoLibraryWriter {
  private static let dngExtension = FilmicPhotoContainerInspector.dngExtension
  private static let defaultVideoExtension = "mp4"
  private static let millisPerSecond = 1_000.0
  private static let performChangesFailedDetail = "PHPhotoLibrary performChanges failed"

  static func saveToSystemLibrary(
    jpegPath: String?,
    basename: String,
    dngPath: String?,
    videoPath: String? = nil,
    replaceJpegUri: String? = nil,
    capturedAtEpochMs: Int64? = nil,
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    let cleanStem = FilmicPhotoContainerInspector.sanitizeStem(basename)
    guard !cleanStem.isEmpty else {
      completion(.failure(.invalidArgument("basename must not be empty")))
      return
    }
    let resolved: (jpegUrl: URL?, dngUrl: URL?, videoUrl: URL?)
    switch resolveSaveUrls(jpegPath: jpegPath, dngPath: dngPath, videoPath: videoPath) {
    case .failure(let err):
      completion(.failure(err))
      return
    case .success(let urls):
      resolved = urls
    }
    let creationDate = resolveCreationDate(capturedAtEpochMs: capturedAtEpochMs)
    requestAddAuthorization { granted in
      guard granted else {
        completion(.failure(.permissionRequired))
        return
      }
      var placeholderLocalId: String?
      PHPhotoLibrary.shared().performChanges({
        let creationRequest = PHAssetCreationRequest.forAsset()
        creationRequest.creationDate = creationDate
        populateAssetResources(
          creationRequest: creationRequest,
          cleanStem: cleanStem,
          jpegUrl: resolved.jpegUrl,
          dngUrl: resolved.dngUrl,
          videoUrl: resolved.videoUrl
        )
        placeholderLocalId = creationRequest.placeholderForCreatedAsset?.localIdentifier
      }) { success, error in
        guard success else {
          let detail = error?.localizedDescription ?? Self.performChangesFailedDetail
          completion(.failure(.cacheWriteFailed(detail)))
          return
        }
        let payload = buildSavedPayload(
          cleanStem: cleanStem,
          placeholderLocalId: placeholderLocalId,
          jpegUrl: resolved.jpegUrl,
          dngUrl: resolved.dngUrl,
          videoUrl: resolved.videoUrl
        )
        deleteSupersededAssetIfAuthorized(
          replaceJpegUri: replaceJpegUri,
          excludingLocalId: placeholderLocalId,
          replacingIncludesDng: resolved.dngUrl != nil
        ) {
          completion(.success(payload))
        }
      }
    }
  }

  /// Deletes PhotoKit assets matching `ph://<localId>` or `<UUID>/L0/...` identifiers (`S38.2`).
  ///
  /// Requests `.readWrite` authorization (required to fetch & delete assets on iOS 14+) and
  /// returns `[deletedCount: 0]` cleanly without throwing when permission or the confirmation
  /// sheet is declined by the user.
  static func deleteFromSystemLibrary(
    uris: [String],
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    let ids = FilmicPhotoKitUri.deduplicatedLocalIdentifiers(uris)
    guard !ids.isEmpty else {
      completion(.success([FilmicCameraKey.deletedCount: 0]))
      return
    }
    requestReadWriteAuthorization { granted in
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
            "FilmicPhotoLibraryWriter: deleteAssets declined or failed: %@",
            error.localizedDescription
          )
        }
        completion(.success([FilmicCameraKey.deletedCount: success ? matchCount : 0]))
      }
    }
  }

  private static func deleteSupersededAssetIfAuthorized(
    replaceJpegUri: String?,
    excludingLocalId: String?,
    replacingIncludesDng: Bool,
    completion: @escaping () -> Void
  ) {
    guard let rawReplace = replaceJpegUri,
      let replaceId = FilmicPhotoKitUri.normalizeLocalIdentifier(rawReplace),
      replaceId != excludingLocalId,
      isReadWriteAuthorized()
    else {
      completion()
      return
    }
    let superseded = PHAsset.fetchAssets(withLocalIdentifiers: [replaceId], options: nil)
    guard superseded.count > 0 else {
      completion()
      return
    }
    if !replacingIncludesDng && fetchResultContainsPairedDngResource(superseded) {
      completion()
      return
    }
    PHPhotoLibrary.shared().performChanges({
      PHAssetChangeRequest.deleteAssets(superseded)
    }) { success, error in
      if !success, let error = error {
        NSLog(
          "FilmicPhotoLibraryWriter: replacing prior asset %@ skipped: %@",
          replaceId,
          error.localizedDescription
        )
      }
      completion()
    }
  }

  private static func fetchResultContainsPairedDngResource(
    _ assets: PHFetchResult<PHAsset>
  ) -> Bool {
    for idx in 0..<assets.count {
      let resources = PHAssetResource.assetResources(for: assets.object(at: idx))
      let hasDng = resources.contains { resource in
        resource.type == .alternatePhoto
          || resource.originalFilename.lowercased().hasSuffix(".\(dngExtension)")
      }
      if hasDng {
        return true
      }
    }
    return false
  }

  private static func resolveSaveUrls(
    jpegPath: String?,
    dngPath: String?,
    videoPath: String?
  ) -> Result<(jpegUrl: URL?, dngUrl: URL?, videoUrl: URL?), FilmicCameraError> {
    var jpegUrl: URL?
    if let rawJpegPath = jpegPath?.trimmingCharacters(in: .whitespacesAndNewlines), !rawJpegPath.isEmpty {
      guard let candidate = existingFileUrl(for: rawJpegPath) else {
        return .failure(.invalidArgument("JPEG file does not exist: \(rawJpegPath)"))
      }
      jpegUrl = candidate
    }
    var dngUrl: URL?
    if let rawDngPath = dngPath?.trimmingCharacters(in: .whitespacesAndNewlines), !rawDngPath.isEmpty {
      guard let candidate = existingFileUrl(for: rawDngPath) else {
        return .failure(.invalidArgument("DNG file does not exist: \(rawDngPath)"))
      }
      dngUrl = candidate
    }
    var videoUrl: URL?
    if let rawVideoPath = videoPath?.trimmingCharacters(in: .whitespacesAndNewlines), !rawVideoPath.isEmpty {
      guard let candidate = existingFileUrl(for: rawVideoPath) else {
        return .failure(.invalidArgument("Video file does not exist: \(rawVideoPath)"))
      }
      videoUrl = candidate
    }
    guard jpegUrl != nil || dngUrl != nil || videoUrl != nil else {
      return .failure(.invalidArgument("At least one of jpegPath, dngPath, or videoPath must be provided"))
    }
    return .success((jpegUrl: jpegUrl, dngUrl: dngUrl, videoUrl: videoUrl))
  }

  private static func populateAssetResources(
    creationRequest: PHAssetCreationRequest,
    cleanStem: String,
    jpegUrl: URL?,
    dngUrl: URL?,
    videoUrl: URL?
  ) {
    if let validVideoUrl = videoUrl {
      let ext = validVideoUrl.pathExtension.isEmpty ? defaultVideoExtension : validVideoUrl.pathExtension
      addAssetResource(
        creationRequest,
        type: .video,
        fileUrl: validVideoUrl,
        filename: "\(cleanStem).\(ext)"
      )
      return
    }
    if let validJpegUrl = jpegUrl {
      let (photoExt, photoUti) = resolvePhotoExtensionAndUti(for: validJpegUrl)
      addAssetResource(
        creationRequest,
        type: .photo,
        fileUrl: validJpegUrl,
        filename: "\(cleanStem).\(photoExt)",
        uniformTypeIdentifier: photoUti
      )
    }
    if let validDngUrl = dngUrl {
      addAssetResource(
        creationRequest,
        type: jpegUrl != nil ? .alternatePhoto : .photo,
        fileUrl: validDngUrl,
        filename: "\(cleanStem).\(dngExtension)"
      )
    }
  }

  private static func buildSavedPayload(
    cleanStem: String,
    placeholderLocalId: String?,
    jpegUrl: URL?,
    dngUrl: URL?,
    videoUrl: URL?
  ) -> [String: Any] {
    var payload: [String: Any] = [FilmicCameraKey.saved: true]
    let canonicalPhotosUri = placeholderLocalId.flatMap { localId in
      localId.isEmpty ? nil : FilmicPhotoKitUri.format(localId)
    }
    if let photosUri = canonicalPhotosUri {
      payload[FilmicCameraKey.savedPhotosUri] = photosUri
    }
    if let validJpegUrl = jpegUrl {
      let (photoExt, _) = resolvePhotoExtensionAndUti(for: validJpegUrl)
      payload[FilmicCameraKey.savedJpegUri] = canonicalPhotosUri ?? "\(cleanStem).\(photoExt)"
    }
    if dngUrl != nil {
      payload[FilmicCameraKey.savedDngUri] = canonicalPhotosUri ?? "\(cleanStem).\(dngExtension)"
    }
    if let validVideoUrl = videoUrl {
      let ext = validVideoUrl.pathExtension.isEmpty ? defaultVideoExtension : validVideoUrl.pathExtension
      payload[FilmicCameraKey.savedVideoUri] = canonicalPhotosUri ?? "\(cleanStem).\(ext)"
    }
    return payload
  }

  /// Saves a developed photo (JPEG, JPEG XL `.jxl`, WebP, PNG, or DNG) directly to the iOS
  /// Camera Roll / Photos library via `PHAssetCreationRequest` while preserving its exact
  /// container extension and UTType (`public.jpeg-xl`, `public.webp`, etc.).
  static func saveImageToPhotos(
    path: String,
    completion: @escaping (Bool) -> Void
  ) {
    guard let url = existingFileUrl(for: path) else {
      completion(false)
      return
    }
    let (photoExt, photoUti) = resolvePhotoExtensionAndUti(for: url)
    let rawStem = FilmicPhotoContainerInspector.sanitizeStem(url.lastPathComponent)
    let cleanStem = rawStem.isEmpty ? UUID().uuidString : rawStem

    requestAddAuthorization { granted in
      guard granted else {
        completion(false)
        return
      }
      PHPhotoLibrary.shared().performChanges({
        let creationRequest = PHAssetCreationRequest.forAsset()
        creationRequest.creationDate = Date()
        addAssetResource(
          creationRequest,
          type: .photo,
          fileUrl: url,
          filename: "\(cleanStem).\(photoExt)",
          uniformTypeIdentifier: photoUti
        )
      }) { success, error in
        if !success, let error = error {
          NSLog(
            "FilmicPhotoLibraryWriter: saveImageToPhotos failed for %@: %@",
            url.lastPathComponent,
            error.localizedDescription
          )
        }
        completion(success && error == nil)
      }
    }
  }

  private static func existingFileUrl(for rawPath: String) -> URL? {
    let cleanPath = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !cleanPath.isEmpty else {
      return nil
    }
    let url = URL(fileURLWithPath: cleanPath)
    return FileManager.default.fileExists(atPath: url.path) ? url : nil
  }

  private static func resolveCreationDate(capturedAtEpochMs: Int64?) -> Date {
    guard let ms = capturedAtEpochMs, ms > 0 else {
      return Date()
    }
    return Date(timeIntervalSince1970: Double(ms) / millisPerSecond)
  }

  private static func resolvePhotoExtensionAndUti(for url: URL) -> (String, String?) {
    FilmicPhotoContainerInspector.resolvePhotoExtensionAndUti(for: url)
  }

  private static func addAssetResource(
    _ request: PHAssetCreationRequest,
    type: PHAssetResourceType,
    fileUrl: URL,
    filename: String,
    uniformTypeIdentifier: String? = nil
  ) {
    let options = PHAssetResourceCreationOptions()
    options.originalFilename = filename
    if let uti = uniformTypeIdentifier {
      options.uniformTypeIdentifier = uti
    }
    request.addResource(with: type, fileURL: fileUrl, options: options)
  }

  private static func isReadWriteAuthorized() -> Bool {
    if #available(iOS 14.0, *) {
      let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
      return status == .authorized || status == .limited
    }
    return PHPhotoLibrary.authorizationStatus() == .authorized
  }

  private static func requestAddAuthorization(_ handler: @escaping (Bool) -> Void) {
    if #available(iOS 14.0, *) {
      PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
        handler(status == .authorized || status == .limited)
      }
    } else {
      PHPhotoLibrary.requestAuthorization { status in
        handler(status == .authorized)
      }
    }
  }

  private static func requestReadWriteAuthorization(_ handler: @escaping (Bool) -> Void) {
    if #available(iOS 14.0, *) {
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
