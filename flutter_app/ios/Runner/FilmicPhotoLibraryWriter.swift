import Foundation
import Photos

/// Saves a developed JPEG photo and optional DNG negative as a paired asset
/// in the iOS system photo library via `PHPhotoLibrary.shared().performChanges`
/// and `PHAssetCreationRequest.forAsset()` (`.photo` JPEG + `.alternatePhoto` DNG) (`S6`).
final class FilmicPhotoLibraryWriter {
  static func saveToSystemLibrary(
    jpegPath: String,
    basename: String,
    dngPath: String?,
    completion: @escaping (Result<[String: Any], FilmicCameraError>) -> Void
  ) {
    let cleanStem = basename.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !cleanStem.isEmpty else {
      completion(.failure(.invalidArgument("basename must not be empty")))
      return
    }
    let jpegUrl = URL(fileURLWithPath: jpegPath)
    guard FileManager.default.fileExists(atPath: jpegUrl.path) else {
      completion(.failure(.invalidArgument("JPEG file does not exist: \(jpegPath)")))
      return
    }
    let dngUrl: URL?
    if let rawDngPath = dngPath?.trimmingCharacters(in: .whitespacesAndNewlines), !rawDngPath.isEmpty {
      let candidate = URL(fileURLWithPath: rawDngPath)
      guard FileManager.default.fileExists(atPath: candidate.path) else {
        completion(.failure(.invalidArgument("DNG file does not exist: \(rawDngPath)")))
        return
      }
      dngUrl = candidate
    } else {
      dngUrl = nil
    }

    requestAddAuthorization { granted in
      guard granted else {
        completion(.failure(.permissionRequired))
        return
      }
      var placeholderLocalId: String?
      PHPhotoLibrary.shared().performChanges({
        let creationRequest = PHAssetCreationRequest.forAsset()
        let jpegOptions = PHAssetResourceCreationOptions()
        jpegOptions.originalFilename = "\(cleanStem).jpg"
        creationRequest.addResource(with: .photo, fileURL: jpegUrl, options: jpegOptions)
        if let validDngUrl = dngUrl {
          let dngOptions = PHAssetResourceCreationOptions()
          dngOptions.originalFilename = "\(cleanStem).dng"
          creationRequest.addResource(
            with: .alternatePhoto,
            fileURL: validDngUrl,
            options: dngOptions
          )
        }
        placeholderLocalId = creationRequest.placeholderForCreatedAsset?.localIdentifier
      }) { success, error in
        if success {
          var payload: [String: Any] = [
            FilmicCameraKey.saved: true,
            FilmicCameraKey.savedJpegUri: placeholderLocalId ?? "\(cleanStem).jpg",
          ]
          if dngUrl != nil {
            payload[FilmicCameraKey.savedDngUri] = placeholderLocalId ?? "\(cleanStem).dng"
          }
          completion(.success(payload))
        } else {
          let detail = error?.localizedDescription ?? "PHPhotoLibrary performChanges failed"
          completion(.failure(.cacheWriteFailed(detail)))
        }
      }
    }
  }

  /// Saves a developed JPEG photo directly to the iOS Camera Roll / Photos library
  /// using `PHPhotoLibrary.shared().performChanges` and
  /// `PHAssetChangeRequest.creationRequestForAssetFromImage(atFileURL: url)`.
  static func saveImageToPhotos(
    path: String,
    completion: @escaping (Bool) -> Void
  ) {
    let cleanPath = path.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !cleanPath.isEmpty else {
      completion(false)
      return
    }
    let url = URL(fileURLWithPath: cleanPath)
    guard FileManager.default.fileExists(atPath: url.path) else {
      completion(false)
      return
    }

    requestAddAuthorization { granted in
      guard granted else {
        completion(false)
        return
      }
      PHPhotoLibrary.shared().performChanges({
        PHAssetChangeRequest.creationRequestForAssetFromImage(atFileURL: url)
      }) { success, error in
        completion(success && error == nil)
      }
    }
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
}
