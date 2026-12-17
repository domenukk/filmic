import 'hardware_camera_errors.dart';

/// Subfolder name inside `~/Pictures`, `DCIM`, or browser download stem for Filmic captures (`S6`).
const String filmicAlbumSubfolder = 'Filmic';

/// Canonical URI scheme prefix for Apple PhotoKit `PHAsset` local identifiers (`S38.2`).
const String photoKitUriSchemePrefix = 'ph://';

final RegExp _photoKitBareIdentifierPattern = RegExp(
  r'^[A-Za-z0-9_-]+/L\d+/[A-Za-z0-9_/-]+$',
);

/// Extracts the PhotoKit `localIdentifier` from a `ph://<localId>` URI or bare
/// `<UUID>/L0/...` identifier, or returns `null` if [rawUri] is not a PhotoKit asset reference.
String? tryNormalizePhotoKitLocalIdentifier(String rawUri) {
  final trimmed = rawUri.trim();
  if (trimmed.isEmpty) {
    return null;
  }
  if (trimmed.toLowerCase().startsWith(photoKitUriSchemePrefix)) {
    final id = trimmed.substring(photoKitUriSchemePrefix.length).trim();
    return id.isEmpty ? null : id;
  }
  if (_photoKitBareIdentifierPattern.hasMatch(trimmed)) {
    return trimmed;
  }
  return null;
}

/// Returns `true` when [rawUri] is a `ph://<localId>` URI or PhotoKit `<UUID>/L0/...` identifier.
bool isPhotoKitUriOrIdentifier(String rawUri) =>
    tryNormalizePhotoKitLocalIdentifier(rawUri) != null;

/// Outcome of saving a developed JPEG, optional DNG negative, or video clip to the system photo library (`S6`, `S38.2`).
final class SystemLibrarySaveResult {
  const SystemLibrarySaveResult({
    required this.saved,
    required this.basename,
    required this.destinationFolder,
    this.savedJpegLocation,
    this.savedDngLocation,
    this.savedVideoLocation,
    this.savedPhotosLocation,
  });

  final bool saved;
  final String basename;
  final String destinationFolder;
  final String? savedJpegLocation;
  final String? savedDngLocation;
  final String? savedVideoLocation;
  final String? savedPhotosLocation;
}

const List<String> _knownPhotoExtensions = <String>[
  '.jpeg',
  '.jpg',
  '.dng',
  '.png',
  '.webp',
  '.mp4',
  '.mov',
  '.webm',
];
final RegExp _pathSeparatorPattern = RegExp(r'[/\\]');
final RegExp _invalidFilenameCharsPattern = RegExp(
  r'[\x00-\x1F\x7F/:*?"<>|#%]+',
);
final RegExp _edgeTrimPattern = RegExp(r'^[._\s]+|[._\s]+$');

/// Normalizes and sanitizes a capture basename so JPEG and DNG share an identical stem (`S6`).
String normalizeCaptureBasename(String rawBasename) {
  var trimmed = rawBasename.trim();
  if (trimmed.isEmpty) {
    throw const HardwareCameraProtocolException(
      'SystemPhotoLibraryService: basename must not be empty',
    );
  }

  // Strip path directory components
  final slashIndex = trimmed.lastIndexOf(_pathSeparatorPattern);
  if (slashIndex >= 0) {
    trimmed = trimmed.substring(slashIndex + 1).trim();
  }

  // Strip known extensions
  final lower = trimmed.toLowerCase();
  for (final ext in _knownPhotoExtensions) {
    if (lower.endsWith(ext) && trimmed.length > ext.length) {
      trimmed = trimmed.substring(0, trimmed.length - ext.length).trim();
      break;
    }
  }

  // Replace invalid filesystem / URL characters with underscores
  trimmed = trimmed.replaceAll(_invalidFilenameCharsPattern, '_');

  // Strip leading and trailing periods/underscores/whitespace
  trimmed = trimmed.replaceAll(_edgeTrimPattern, '');

  if (trimmed.isEmpty) {
    throw const HardwareCameraProtocolException(
      'SystemPhotoLibraryService: sanitized basename is empty',
    );
  }
  return trimmed;
}
