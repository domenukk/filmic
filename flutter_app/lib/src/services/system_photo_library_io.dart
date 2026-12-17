import 'dart:io';
import 'dart:isolate';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import 'hardware_camera_channel.dart';
import 'hardware_camera_models.dart';
import 'host_camera_platform.dart';
import 'system_photo_library_models.dart';

export 'system_photo_library_models.dart';
part 'system_photo_library_io_helpers.dart';

abstract final class _SystemPhotoLibraryConstants {
  static const String mkdirFailedCode = 'MKDIR_FAILED';
  static const String persistenceFailedCode = 'PERSISTENCE_FAILED';
  static const String picturesDirectoryName = 'Pictures';
  static const String xdgConfigHomeEnvKey = 'XDG_CONFIG_HOME';
  static const String homeEnvKey = 'HOME';
  static const String userProfileEnvKey = 'USERPROFILE';
  static const String xdgPicturesDirEnvKey = 'XDG_PICTURES_DIR';
  static const String userDirsConfigFileName = 'user-dirs.dirs';
  static const String xdgPicturesPrefix = 'XDG_PICTURES_DIR=';
  static const String dotConfigFolderName = '.config';

  static const String homeVarShort = r'$HOME/';
  static const String homeVarShortBackslash = r'$HOME\';
  static const String homeVarBraced = r'${HOME}/';
  static const String homeVarBracedBackslash = r'${HOME}\';
  static const String tildeSlash = '~/';
  static const String tildeBackslash = r'~\';
  static const String flutterTestEnvKey = 'FLUTTER_TEST';
  static const String pngFileExtension = '.png';
  static const String webpFileExtension = '.webp';
  static const String jxlFileExtension = '.jxl';
  static const String mp4FileExtension = '.mp4';
  static const String movFileExtension = '.mov';
  static const String webmFileExtension = '.webm';
  static const String contentUriPrefix = 'content://';
  static const String fileUriPrefix = 'file://';
  static const String uriSchemeSeparator = '://';
  static const String tempStagePrefix = 'filmic_lib_stage_';
  static const List<String> exportedFileSuffixes = <String>[
    AppConstants.jpegFileExtension,
    AppConstants.originalJpegFileSuffix,
    pngFileExtension,
    webpFileExtension,
    jxlFileExtension,
    AppConstants.dngFileExtension,
    AppConstants.filmicFileExtension,
    mp4FileExtension,
    movFileExtension,
    webmFileExtension,
  ];
}

/// Cross-platform system photo library writer (`S6`):
/// - Android: MediaStore `DCIM/Filmic` (`IS_PENDING = 1` -> `0`) for JPEG, DNG, and Video.
/// - iOS: `PHPhotoLibrary` + `PHAssetCreationRequest` (`.photo` JPEG, `.alternatePhoto` DNG, `.video` clip).
/// - Desktop (Linux / macOS / Windows): copies `<basename>.jpg`, `<basename>.dng`, and `<basename>.mp4` into `~/Pictures/Filmic`.
class SystemPhotoLibraryService {
  SystemPhotoLibraryService({
    String? picturesDirOverride,
    @visibleForTesting HostCameraPlatform? platformOverride,
    @visibleForTesting MethodChannel? controlChannelOverride,
  })  : _picturesDirOverride = picturesDirOverride,
        _platform = platformOverride ?? HostCameraPlatform.current,
        _controlChannel = controlChannelOverride ?? _defaultControlChannel;

  /// Creates a [SystemPhotoLibraryService] that routes to [exportsDir] during
  /// automated `flutter test` runs while writing to the user's real Pictures /
  /// Camera Roll library in production.
  factory SystemPhotoLibraryService.forStorageLocations(String exportsDir) =>
      SystemPhotoLibraryService(
        picturesDirOverride: Platform.environment[
                    _SystemPhotoLibraryConstants.flutterTestEnvKey] ==
                'true'
            ? exportsDir
            : null,
      );

  static const MethodChannel _defaultControlChannel =
      MethodChannel(HardwareCameraChannelName.control);

  final String? _picturesDirOverride;
  final HostCameraPlatform _platform;
  final MethodChannel _controlChannel;
  PhotoFileFormat _pendingPhotoFormat = PhotoFileFormat.jpeg;
  int? _pendingCapturedAtEpochMs;
  String? _pendingReplaceVideoUri;

  /// Active delivery format attached to the in-flight [saveCaptureWithMetadata] call.
  PhotoFileFormat get activeSavePhotoFormat => _pendingPhotoFormat;

  /// Active capture timestamp (ms) attached to the in-flight `*WithMetadata` call.
  int? get activeSaveCapturedAtEpochMs => _pendingCapturedAtEpochMs;

  /// Active video replacement URI attached to the in-flight [saveVideoWithMetadata] call.
  String? get activeSaveReplaceVideoUri => _pendingReplaceVideoUri;

  /// Saves a developed JPEG/WebP and/or DNG negative with format and timestamp
  /// metadata while preserving the [saveCapture] signature for subclass spies.
  Future<SystemLibrarySaveResult> saveCaptureWithMetadata({
    String? basename,
    String? stem,
    String? jpegPath,
    String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
    String? replaceJpegUri,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    int? capturedAtEpochMs,
  }) async {
    final prevFmt = _pendingPhotoFormat;
    final prevEpoch = _pendingCapturedAtEpochMs;
    _pendingPhotoFormat = photoFormat;
    _pendingCapturedAtEpochMs = capturedAtEpochMs;
    try {
      return await saveCapture(
        basename: basename,
        stem: stem,
        jpegPath: jpegPath,
        dngPath: dngPath,
        jpegBytes: jpegBytes,
        dngBytes: dngBytes,
        replaceJpegUri: replaceJpegUri,
      );
    } finally {
      _pendingPhotoFormat = prevFmt;
      _pendingCapturedAtEpochMs = prevEpoch;
    }
  }

  /// Saves a video clip with optional `replaceVideoUri` and `capturedAtEpochMs`
  /// while preserving the [saveVideo] signature for subclass spies.
  Future<SystemLibrarySaveResult> saveVideoWithMetadata({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
    String? replaceVideoUri,
    int? capturedAtEpochMs,
  }) async {
    final prevReplace = _pendingReplaceVideoUri;
    final prevEpoch = _pendingCapturedAtEpochMs;
    _pendingReplaceVideoUri = replaceVideoUri;
    _pendingCapturedAtEpochMs = capturedAtEpochMs;
    try {
      return await saveVideo(
        basename: basename,
        stem: stem,
        videoPath: videoPath,
        videoBytes: videoBytes,
        mimeType: mimeType,
      );
    } finally {
      _pendingReplaceVideoUri = prevReplace;
      _pendingCapturedAtEpochMs = prevEpoch;
    }
  }

  /// Saves a developed JPEG/WebP and/or DNG negative with identical `<basename>` (`S6`, `S38.2`).
  Future<SystemLibrarySaveResult> saveCapture({
    String? basename,
    String? stem,
    String? jpegPath,
    String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
    String? replaceJpegUri,
  }) async {
    final photoFormat = _pendingPhotoFormat;
    final capturedAtEpochMs = _pendingCapturedAtEpochMs;
    final rawStem = basename ?? stem;
    if (rawStem == null || rawStem.trim().isEmpty) {
      throw const HardwareCameraProtocolException(
        'SystemPhotoLibraryService: basename or stem must be provided',
      );
    }
    final normalizedStem = normalizeCaptureBasename(rawStem);
    if (_platform == HostCameraPlatform.android ||
        _platform == HostCameraPlatform.ios) {
      return _saveViaNativeChannel(
        stem: normalizedStem,
        jpegPath: jpegPath,
        dngPath: dngPath,
        jpegBytes: jpegBytes,
        dngBytes: dngBytes,
        replaceJpegUri: replaceJpegUri,
        photoFormat: photoFormat,
        capturedAtEpochMs: capturedAtEpochMs,
      );
    }
    if (_platform == HostCameraPlatform.macos && _picturesDirOverride == null) {
      try {
        return await _saveViaNativeChannel(
          stem: normalizedStem,
          jpegPath: jpegPath,
          dngPath: dngPath,
          jpegBytes: jpegBytes,
          dngBytes: dngBytes,
          replaceJpegUri: replaceJpegUri,
          photoFormat: photoFormat,
          capturedAtEpochMs: capturedAtEpochMs,
        );
      } on MissingPluginException catch (err, st) {
        debugPrint(
          'SystemPhotoLibraryService: macOS native channel unavailable, falling back to Pictures/Filmic: $err\n$st',
        );
      }
    }
    return _saveToDesktopPictures(
      stem: normalizedStem,
      jpegPath: jpegPath,
      dngPath: dngPath,
      jpegBytes: jpegBytes,
      dngBytes: dngBytes,
      replaceJpegUri: replaceJpegUri,
      photoFormat: photoFormat,
      capturedAtEpochMs: capturedAtEpochMs,
    );
  }

  /// Saves a recorded or developed video clip (`.mp4` / `.mov` / `.webm`) to the
  /// system camera roll (`DCIM/Filmic` on Android, `PHPhotoLibrary` on iOS,
  /// `~/Pictures/Filmic` on desktop).
  Future<SystemLibrarySaveResult> saveVideo({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
  }) async {
    final replaceVideoUri = _pendingReplaceVideoUri;
    final capturedAtEpochMs = _pendingCapturedAtEpochMs;
    final rawStem = basename ?? stem;
    if (rawStem == null || rawStem.trim().isEmpty) {
      throw const HardwareCameraProtocolException(
        'SystemPhotoLibraryService: basename or stem must be provided',
      );
    }
    final normalizedStem = normalizeCaptureBasename(rawStem);
    final ext = _SystemPhotoLibraryIoHelpersX._resolveVideoExtension(
      videoPath: videoPath,
      mimeType: mimeType,
    );
    if (_platform == HostCameraPlatform.android ||
        _platform == HostCameraPlatform.ios) {
      final hasVideoPath = videoPath != null && videoPath.isNotEmpty;
      final hasVideoBytes = videoBytes != null && videoBytes.isNotEmpty;
      if (!hasVideoPath && !hasVideoBytes) {
        throw const HardwareCameraProtocolException(
          'saveVideo requires a non-empty videoPath or videoBytes on mobile',
        );
      }
      return _saveViaNativeChannel(
        stem: normalizedStem,
        jpegPath: null,
        dngPath: null,
        videoPath: videoPath,
        videoBytes: videoBytes,
        videoExtension: ext,
        replaceJpegUri: replaceVideoUri,
        capturedAtEpochMs: capturedAtEpochMs,
      );
    }
    if (_platform == HostCameraPlatform.macos && _picturesDirOverride == null) {
      try {
        return await _saveViaNativeChannel(
          stem: normalizedStem,
          jpegPath: null,
          dngPath: null,
          videoPath: videoPath,
          videoBytes: videoBytes,
          videoExtension: ext,
          replaceJpegUri: replaceVideoUri,
          capturedAtEpochMs: capturedAtEpochMs,
        );
      } on MissingPluginException catch (err, st) {
        debugPrint(
          'SystemPhotoLibraryService: macOS native video save unavailable, falling back to Pictures/Filmic: $err\n$st',
        );
      }
    }
    return _saveVideoToDesktopPictures(
      stem: normalizedStem,
      videoPath: videoPath,
      videoBytes: videoBytes,
      mimeType: mimeType,
      replaceVideoUri: replaceVideoUri,
      capturedAtEpochMs: capturedAtEpochMs,
    );
  }

  /// Deletes exported library items matching [basename] and/or [savedUris]
  /// (local files, Android `MediaStore` `content://` rows, iOS/macOS `PHPhotoLibrary`
  /// `ph://` / PhotoKit assets, and desktop `Pictures/Filmic` copies), returning
  /// both [deletedCount] and whether any native library URIs remained unresolved (`S38.2`).
  Future<({int deletedCount, bool hadUnresolvedNativeUris})>
      deleteExportedCaptureDetailed({
    required String basename,
    List<String> savedUris = const <String>[],
    String? protectedDirectoryPrefix,
  }) async {
    final deletedLocalPaths = <String>{};
    final contentUris = <String>[];
    final photoKitUris = <String>[];
    final seenPhotoKitIds = <String>{};
    var deletedCount = 0;
    var hadUnresolvedNativeUris = false;

    for (final rawUri in savedUris) {
      final trimmed = rawUri.trim();
      if (trimmed.isEmpty) {
        continue;
      }
      if (trimmed.startsWith(_SystemPhotoLibraryConstants.contentUriPrefix)) {
        if (!contentUris.contains(trimmed)) {
          contentUris.add(trimmed);
        }
        continue;
      }
      final photoKitId = tryNormalizePhotoKitLocalIdentifier(trimmed);
      if (photoKitId != null) {
        if (seenPhotoKitIds.add(photoKitId)) {
          photoKitUris.add(trimmed);
        }
        continue;
      }
      final localPath = _tryResolveLocalFilePath(trimmed);
      if (localPath != null &&
          !_isProtectedLocalPath(localPath, protectedDirectoryPrefix) &&
          _tryDeleteRegularFile(localPath, deletedLocalPaths)) {
        deletedCount += 1;
      }
    }

    if (contentUris.isNotEmpty) {
      if (_platform == HostCameraPlatform.android) {
        final nativeDeleted = await _deleteNativeSystemLibraryUris(contentUris);
        deletedCount += nativeDeleted;
        if (nativeDeleted < contentUris.length) {
          hadUnresolvedNativeUris = true;
        }
      } else {
        hadUnresolvedNativeUris = true;
      }
    }

    if (photoKitUris.isNotEmpty) {
      if (_platform == HostCameraPlatform.ios ||
          _platform == HostCameraPlatform.macos) {
        final nativeDeleted =
            await _deleteNativeSystemLibraryUris(photoKitUris);
        deletedCount += nativeDeleted;
        if (nativeDeleted < seenPhotoKitIds.length) {
          hadUnresolvedNativeUris = true;
        }
      } else {
        hadUnresolvedNativeUris = true;
      }
    }

    final isDesktop = _platform == HostCameraPlatform.linux ||
        _platform == HostCameraPlatform.macos ||
        _platform == HostCameraPlatform.windows;
    if ((_picturesDirOverride != null || isDesktop) &&
        basename.trim().isNotEmpty) {
      final safeStem = AppConstants.safeFileStem(
        normalizeCaptureBasename(basename),
      );
      if (safeStem.isNotEmpty) {
        final filmicDir = _resolveDesktopFilmicDirectory();
        if (filmicDir.existsSync()) {
          for (final suffix
              in _SystemPhotoLibraryConstants.exportedFileSuffixes) {
            final candidate =
                '${filmicDir.path}${Platform.pathSeparator}$safeStem$suffix';
            if (!_isProtectedLocalPath(candidate, protectedDirectoryPrefix) &&
                _tryDeleteRegularFile(candidate, deletedLocalPaths)) {
              deletedCount += 1;
            }
          }
        }
      }
    }

    return (
      deletedCount: deletedCount,
      hadUnresolvedNativeUris: hadUnresolvedNativeUris,
    );
  }

  static String? _tryResolveLocalFilePath(String rawUriOrPath) {
    if (isPhotoKitUriOrIdentifier(rawUriOrPath)) {
      return null;
    }
    if (rawUriOrPath.startsWith(_SystemPhotoLibraryConstants.fileUriPrefix)) {
      try {
        return Uri.tryParse(rawUriOrPath)?.toFilePath();
      } on Object catch (err) {
        debugPrint(
          'SystemPhotoLibraryService: invalid file URI $rawUriOrPath: $err',
        );
        return null;
      }
    }
    if (!rawUriOrPath
        .contains(_SystemPhotoLibraryConstants.uriSchemeSeparator)) {
      return rawUriOrPath;
    }
    return null;
  }

  static bool _isProtectedLocalPath(
    String candidatePath,
    String? protectedDirectoryPrefix,
  ) {
    if (protectedDirectoryPrefix == null ||
        protectedDirectoryPrefix.trim().isEmpty) {
      return false;
    }
    final normalizedProtected = _SystemPhotoLibraryIoHelpersX._normalizePath(
      Directory(protectedDirectoryPrefix.trim())
          .absolute
          .uri
          .normalizePath()
          .toFilePath(),
    );
    if (normalizedProtected.isEmpty) {
      return false;
    }
    final normalizedCandidate = _SystemPhotoLibraryIoHelpersX._normalizePath(
      File(candidatePath).absolute.uri.normalizePath().toFilePath(),
    );
    if (_isSameOrChildPath(normalizedCandidate, normalizedProtected)) {
      return true;
    }
    try {
      final protectedDir = Directory(protectedDirectoryPrefix.trim());
      final candidateFile = File(candidatePath);
      if (protectedDir.existsSync() && candidateFile.existsSync()) {
        final resolvedProtected = _SystemPhotoLibraryIoHelpersX._normalizePath(
            protectedDir.resolveSymbolicLinksSync());
        final resolvedCandidate = _SystemPhotoLibraryIoHelpersX._normalizePath(
            candidateFile.resolveSymbolicLinksSync());
        if (_isSameOrChildPath(resolvedCandidate, resolvedProtected)) {
          return true;
        }
      }
    } on Object catch (err) {
      debugPrint(
        'SystemPhotoLibraryService: symlink check for protected path $candidatePath: $err',
      );
    }
    return false;
  }

  static bool _isSameOrChildPath(String candidate, String directory) =>
      candidate == directory ||
      candidate.startsWith('$directory${Platform.pathSeparator}');

  static bool _tryDeleteRegularFile(String path, Set<String> deletedPaths) {
    final file = File(path);
    try {
      if (file.existsSync() && deletedPaths.add(file.path)) {
        file.deleteSync();
        return true;
      }
    } on Object catch (err, st) {
      debugPrint(
        'SystemPhotoLibraryService: failed deleting local export $path: $err\n$st',
      );
    }
    return false;
  }

  Future<int> _deleteNativeSystemLibraryUris(List<String> uris) async {
    try {
      final raw = await _controlChannel.invokeMethod<Object?>(
        HardwareCameraMethod.deleteFromSystemLibrary.wire,
        <String, Object?>{
          HardwareCameraArg.uris: uris,
        },
      );
      if (raw is Map<Object?, Object?>) {
        return (raw[HardwareCameraKey.deletedCount] as int?) ?? 0;
      }
      if (raw is int) {
        return raw;
      }
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'SystemPhotoLibraryService: deleteFromSystemLibrary plugin missing: $err\n$st',
      );
    } on PlatformException catch (err, st) {
      debugPrint(
        'SystemPhotoLibraryService: deleteFromSystemLibrary failed: $err\n$st',
      );
    }
    return 0;
  }

  /// Releases any transient resources held by this library service.
  void dispose() {}
}
