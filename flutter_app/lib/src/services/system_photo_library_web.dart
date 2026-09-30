import 'dart:js_interop';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:web/web.dart' as web;

import 'hardware_camera_errors.dart';

/// Subfolder name for Filmic captures (`S6`).
const String filmicAlbumSubfolder = 'Filmic';

/// Outcome of saving a developed JPEG and optional DNG negative on web (`S6`).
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

/// Web implementation of [SystemPhotoLibraryService] (`S6`):
/// triggers browser anchor downloads for `<basename>.jpg` and `<basename>.dng`.
class SystemPhotoLibraryService {
  SystemPhotoLibraryService({
    String? picturesDirOverride,
    @visibleForTesting Object? platformOverride,
    @visibleForTesting MethodChannel? controlChannelOverride,
  }) : _picturesDirOverride = picturesDirOverride;

  static const String _jpegMime = 'image/jpeg';
  static const String _dngMime = 'image/x-adobe-dng';
  static const String _browserDestination = 'BrowserDownload';

  final String? _picturesDirOverride;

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
    if (jpegBytes == null && (jpegPath == null || jpegPath.isEmpty)) {
      throw const HardwareCameraProtocolException(
        'saveCapture on web requires jpegBytes',
      );
    }
    final jpegFileName = '$normalizedStem.jpg';
    if (jpegBytes != null) {
      _triggerBrowserDownload(jpegBytes, jpegFileName, _jpegMime);
    }
    String? dngFileName;
    if (dngBytes != null) {
      dngFileName = '$normalizedStem.dng';
      _triggerBrowserDownload(dngBytes, dngFileName, _dngMime);
    }
    return SystemLibrarySaveResult(
      saved: true,
      basename: normalizedStem,
      destinationFolder: _picturesDirOverride ?? _browserDestination,
      savedJpegLocation: jpegFileName,
      savedDngLocation: dngFileName,
    );
  }

  void _triggerBrowserDownload(
    Uint8List bytes,
    String fileName,
    String mimeType,
  ) {
    final blob = web.Blob(
      <JSAny>[bytes.toJS].toJS,
      web.BlobPropertyBag(type: mimeType),
    );
    final url = web.URL.createObjectURL(blob);
    try {
      final anchor = web.HTMLAnchorElement()
        ..href = url
        ..download = fileName;
      anchor.click();
    } finally {
      web.URL.revokeObjectURL(url);
    }
  }
}
