import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'camera_feed_io.dart';
import 'hardware_camera_channel.dart';

/// Subfolder name inside `~/Pictures` or `DCIM` for Filmic captures (`S6`).
const String filmicAlbumSubfolder = 'Filmic';

/// Outcome of saving a developed JPEG and optional DNG negative to the system photo library (`S6`).
final class SystemLibrarySaveResult {
  const SystemLibrarySaveResult({
    required this.saved,
    required this.basename,
    required this.destinationFolder,
    this.savedJpegLocation,
    this.savedDngLocation,
  });

  final bool saved;
  final String basename;
  final String destinationFolder;
  final String? savedJpegLocation;
  final String? savedDngLocation;
}

/// Normalizes a capture basename so JPEG and DNG share an identical stem (`S6`).
String normalizeCaptureBasename(String rawBasename) {
  final trimmed = rawBasename.trim();
  if (trimmed.isEmpty) {
    throw const HardwareCameraProtocolException(
      'SystemPhotoLibraryService: basename must not be empty',
    );
  }
  final slashIndex = trimmed.lastIndexOf(RegExp(r'[/\\]'));
  final fileName =
      slashIndex >= 0 ? trimmed.substring(slashIndex + 1) : trimmed;
  final lower = fileName.toLowerCase();
  for (final ext in const <String>['.jpeg', '.jpg', '.dng']) {
    if (lower.endsWith(ext) && fileName.length > ext.length) {
      return fileName.substring(0, fileName.length - ext.length);
    }
  }
  return fileName;
}

/// Cross-platform system photo library writer (`S6`):
/// - Android: MediaStore `DCIM/Filmic` (`IS_PENDING = 1` -> `0`) for JPEG + DNG with identical basename.
/// - iOS: `PHPhotoLibrary` + `PHAssetCreationRequest` (`.photo` JPEG + `.alternatePhoto` DNG).
/// - Desktop (Linux / macOS / Windows): copies `<basename>.jpg` and `<basename>.dng` into `~/Pictures/Filmic`.
class SystemPhotoLibraryService {
  SystemPhotoLibraryService({
    String? picturesDirOverride,
    @visibleForTesting HostCameraPlatform? platformOverride,
    @visibleForTesting MethodChannel? controlChannelOverride,
  })  : _picturesDirOverride = picturesDirOverride,
        _platform = platformOverride ?? HostCameraPlatform.current,
        _controlChannel = controlChannelOverride ?? _defaultControlChannel;

  static const MethodChannel _defaultControlChannel =
      MethodChannel(HardwareCameraChannelName.control);

  final String? _picturesDirOverride;
  final HostCameraPlatform _platform;
  final MethodChannel _controlChannel;

  /// Saves a developed JPEG and optional DNG negative with identical `<basename>` (`S6`).
  Future<SystemLibrarySaveResult> saveCapture({
    String? basename,
    String? stem,
    String? jpegPath,
    String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
  }) async {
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
      );
    }
    return _saveToDesktopPictures(
      stem: normalizedStem,
      jpegPath: jpegPath,
      dngPath: dngPath,
      jpegBytes: jpegBytes,
      dngBytes: dngBytes,
    );
  }

  Future<SystemLibrarySaveResult> _saveViaNativeChannel({
    required String stem,
    required String? jpegPath,
    required String? dngPath,
  }) async {
    if (jpegPath == null || jpegPath.isEmpty) {
      throw const HardwareCameraProtocolException(
        'saveToSystemLibrary requires a non-empty jpegPath on mobile',
      );
    }
    try {
      final raw = await _controlChannel.invokeMethod<Object?>(
        HardwareCameraMethod.saveToSystemLibrary.wire,
        encodeSaveToSystemLibrary(
          jpegPath: jpegPath,
          basename: stem,
          dngPath: dngPath,
        ),
      );
      if (raw is Map<Object?, Object?>) {
        final saved = raw[HardwareCameraKey.saved] as bool? ?? true;
        final jpegUri = raw[HardwareCameraKey.savedJpegUri] as String?;
        final dngUri = raw[HardwareCameraKey.savedDngUri] as String?;
        return SystemLibrarySaveResult(
          saved: saved,
          basename: stem,
          destinationFolder: defaultSystemLibraryRelativePath,
          savedJpegLocation: jpegUri,
          savedDngLocation: dngUri,
        );
      }
      if (raw is bool) {
        return SystemLibrarySaveResult(
          saved: raw,
          basename: stem,
          destinationFolder: defaultSystemLibraryRelativePath,
        );
      }
      throw HardwareCameraProtocolException(
        '${HardwareCameraMethod.saveToSystemLibrary.wire}: expected Map or bool, got ${raw.runtimeType}',
      );
    } on PlatformException catch (err) {
      throw HardwareCaptureFailedException(
        code: err.code,
        message: err.message ?? HardwareCameraMethod.saveToSystemLibrary.wire,
      );
    }
  }

  Future<SystemLibrarySaveResult> _saveToDesktopPictures({
    required String stem,
    required String? jpegPath,
    required String? dngPath,
    required Uint8List? jpegBytes,
    required Uint8List? dngBytes,
  }) async {
    if ((jpegPath == null || jpegPath.isEmpty) && jpegBytes == null) {
      throw const HardwareCameraProtocolException(
        'saveCapture requires jpegPath or jpegBytes on desktop',
      );
    }
    final filmicDir = _resolveDesktopFilmicDirectory();
    filmicDir.createSync(recursive: true);

    final targetJpegPath =
        '${filmicDir.path}${Platform.pathSeparator}$stem.jpg';
    if (jpegPath != null && jpegPath.isNotEmpty) {
      File(jpegPath).copySync(targetJpegPath);
    } else if (jpegBytes != null) {
      File(targetJpegPath).writeAsBytesSync(jpegBytes, flush: true);
    }

    String? targetDngPath;
    if (dngPath != null && dngPath.isNotEmpty) {
      targetDngPath = '${filmicDir.path}${Platform.pathSeparator}$stem.dng';
      File(dngPath).copySync(targetDngPath);
    } else if (dngBytes != null) {
      targetDngPath = '${filmicDir.path}${Platform.pathSeparator}$stem.dng';
      File(targetDngPath).writeAsBytesSync(dngBytes, flush: true);
    }

    return SystemLibrarySaveResult(
      saved: true,
      basename: stem,
      destinationFolder: filmicDir.path,
      savedJpegLocation: targetJpegPath,
      savedDngLocation: targetDngPath,
    );
  }

  Directory _resolveDesktopFilmicDirectory() {
    final override = _picturesDirOverride;
    if (override != null && override.isNotEmpty) {
      final clean = override.endsWith(Platform.pathSeparator)
          ? override.substring(0, override.length - 1)
          : override;
      if (clean.endsWith('${Platform.pathSeparator}$filmicAlbumSubfolder') ||
          clean == filmicAlbumSubfolder) {
        return Directory(clean);
      }
      return Directory('$clean${Platform.pathSeparator}$filmicAlbumSubfolder');
    }
    final home = Platform.environment['HOME'] ??
        Platform.environment['USERPROFILE'] ??
        Directory.systemTemp.path;
    return Directory(
      '$home${Platform.pathSeparator}Pictures${Platform.pathSeparator}$filmicAlbumSubfolder',
    );
  }
}
