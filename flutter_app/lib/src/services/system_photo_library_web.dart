import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:web/web.dart' as web;

import '../core/models/camera_enums.dart';
import 'hardware_camera_errors.dart';
import 'system_photo_library_models.dart';
import 'web_video_mime.dart';

export 'system_photo_library_models.dart';

/// Web implementation of [SystemPhotoLibraryService] (`S6`):
/// triggers browser anchor downloads for `<basename>.jpg`, `<basename>.dng`, `<basename>.mp4`, and `<basename>.filmic`.
class SystemPhotoLibraryService {
  SystemPhotoLibraryService({
    String? picturesDirOverride,
    @visibleForTesting Object? platformOverride,
    @visibleForTesting MethodChannel? controlChannelOverride,
  }) : _picturesDirOverride = picturesDirOverride;

  /// Creates a [SystemPhotoLibraryService] backed by [exportsDir].
  factory SystemPhotoLibraryService.forStorageLocations(String exportsDir) =>
      SystemPhotoLibraryService(picturesDirOverride: exportsDir);

  static const String _jpegMime = 'image/jpeg';
  static const String _pngMime = 'image/png';
  static const String _webpMime = 'image/webp';
  static const String _jxlMime = 'image/jxl';
  static const String _dngMime = 'image/x-adobe-dng';
  static const String _mp4Mime = 'video/mp4';
  static const String _jsonMime = 'application/json';
  static const String _browserDestination = 'BrowserDownload';
  static const Duration _blobRevokeDelay = Duration(seconds: 10);

  static const String extJpg = 'jpg';
  static const String extPng = 'png';
  static const String extWebp = 'webp';
  static const String extJxl = 'jxl';
  static const String extDng = 'dng';
  static const String extMp4 = 'mp4';
  static const String extWebm = 'webm';
  static const String extFilmic = 'filmic';

  final String? _picturesDirOverride;
  final List<String> _activeBlobUrls = <String>[];
  final List<Timer> _activeRevocationTimers = <Timer>[];
  PhotoFileFormat _pendingPhotoFormat = PhotoFileFormat.jpeg;
  int? _pendingCapturedAtEpochMs;
  String? _pendingReplaceVideoUri;

  PhotoFileFormat get activeSavePhotoFormat => _pendingPhotoFormat;
  int? get activeSaveCapturedAtEpochMs => _pendingCapturedAtEpochMs;
  String? get activeSaveReplaceVideoUri => _pendingReplaceVideoUri;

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

  Future<SystemLibrarySaveResult> saveVideoWithMetadata({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = _mp4Mime,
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

  /// Saves a developed photo (`.jpg`, `.png`, or `.webp`) to the browser download folder.
  Future<SystemLibrarySaveResult> savePhoto({
    required Uint8List photoBytes,
    required String basename,
    String mimeType = _jpegMime,
  }) async {
    final normalizedStem = normalizeCaptureBasename(basename);
    final ext = switch (mimeType) {
      _pngMime => extPng,
      _webpMime => extWebp,
      _jxlMime => extJxl,
      _ => extJpg,
    };
    return _downloadAndBuildSaveResult(
      bytes: photoBytes,
      normalizedStem: normalizedStem,
      fileName: '$normalizedStem.$ext',
      mimeType: mimeType,
    );
  }

  /// Saves a recorded video clip (`.mp4` or `.webm`) to the browser download folder.
  Future<SystemLibrarySaveResult> saveVideo({
    Uint8List? videoBytes,
    String? basename,
    String? stem,
    String? videoPath,
    String mimeType = _mp4Mime,
  }) async {
    final rawStem = basename ?? stem ?? videoPath;
    if (rawStem == null || rawStem.trim().isEmpty) {
      throw const HardwareCameraProtocolException(
        'SystemPhotoLibraryService: basename or stem must be provided',
      );
    }
    if (videoBytes == null || videoBytes.isEmpty) {
      throw const HardwareCameraProtocolException(
        'saveVideo on web requires non-empty videoBytes',
      );
    }
    final normalizedStem = normalizeCaptureBasename(rawStem);
    final ext = extensionForWebVideoMime(mimeType);
    final fileName = '$normalizedStem.$ext';
    _triggerBrowserDownload(videoBytes, fileName, mimeType);
    return SystemLibrarySaveResult(
      saved: true,
      basename: normalizedStem,
      destinationFolder: _picturesDirOverride ?? _browserDestination,
      savedVideoLocation: fileName,
    );
  }

  /// Exports a `.filmic` recipe JSON file to the browser download folder.
  Future<SystemLibrarySaveResult> exportRecipe({
    required String recipeJson,
    required String recipeTitle,
  }) async {
    final normalizedStem = normalizeCaptureBasename(recipeTitle);
    return _downloadAndBuildSaveResult(
      bytes: Uint8List.fromList(utf8.encode(recipeJson)),
      normalizedStem: normalizedStem,
      fileName: '$normalizedStem.$extFilmic',
      mimeType: _jsonMime,
    );
  }

  SystemLibrarySaveResult _downloadAndBuildSaveResult({
    required Uint8List bytes,
    required String normalizedStem,
    required String fileName,
    required String mimeType,
  }) {
    _triggerBrowserDownload(bytes, fileName, mimeType);
    return SystemLibrarySaveResult(
      saved: true,
      basename: normalizedStem,
      destinationFolder: _picturesDirOverride ?? _browserDestination,
      savedJpegLocation: fileName,
    );
  }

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
    final rawStem = basename ?? stem;
    if (rawStem == null || rawStem.trim().isEmpty) {
      throw const HardwareCameraProtocolException(
        'SystemPhotoLibraryService: basename or stem must be provided',
      );
    }
    final normalizedStem = normalizeCaptureBasename(rawStem);
    final hasJpeg = jpegBytes != null && jpegBytes.isNotEmpty;
    final hasDng = dngBytes != null && dngBytes.isNotEmpty;
    if (!hasJpeg && !hasDng) {
      throw const HardwareCameraProtocolException(
        'saveCapture on web requires non-empty jpegBytes or dngBytes (file paths are unsupported on web)',
      );
    }
    String? jpegFileName;
    if (hasJpeg) {
      final (photoExt, photoMime) = switch (photoFormat) {
        PhotoFileFormat.jpeg => (extJpg, _jpegMime),
        PhotoFileFormat.webp => (extWebp, _webpMime),
        PhotoFileFormat.jxl => (extJxl, _jxlMime),
      };
      jpegFileName = '$normalizedStem.$photoExt';
      _triggerBrowserDownload(jpegBytes, jpegFileName, photoMime);
    }
    String? dngFileName;
    if (hasDng) {
      dngFileName = '$normalizedStem.$extDng';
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

  /// Web exports are browser-managed downloads; returns `0` local files deleted.
  Future<({int deletedCount, bool hadUnresolvedNativeUris})>
      deleteExportedCaptureDetailed({
    required String basename,
    List<String> savedUris = const <String>[],
    String? protectedDirectoryPrefix,
  }) =>
          SynchronousFuture<({int deletedCount, bool hadUnresolvedNativeUris})>(
            (deletedCount: 0, hadUnresolvedNativeUris: false),
          );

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
    _activeBlobUrls.add(url);

    final anchor = web.HTMLAnchorElement()
      ..href = url
      ..download = fileName
      ..style.display = 'none';

    try {
      web.document.body?.append(anchor);
      anchor.click();
    } finally {
      anchor.remove();
      final urlToRevoke = url;
      late final Timer timer;
      timer = Timer(_blobRevokeDelay, () {
        _activeRevocationTimers.remove(timer);
        _revokeSingleUrl(urlToRevoke);
      });
      _activeRevocationTimers.add(timer);
    }
  }

  void _revokeSingleUrl(String url) {
    if (_activeBlobUrls.remove(url)) {
      _revokeObjectUrlQuietly(url);
    }
  }

  static void _revokeObjectUrlQuietly(String url) {
    try {
      web.URL.revokeObjectURL(url);
    } on Object catch (err, stackTrace) {
      debugPrint(
        'SystemPhotoLibraryService: URL.revokeObjectURL note: $err\n$stackTrace',
      );
    }
  }

  void dispose() {
    for (final timer in _activeRevocationTimers) {
      timer.cancel();
    }
    _activeRevocationTimers.clear();
    for (final url in _activeBlobUrls) {
      _revokeObjectUrlQuietly(url);
    }
    _activeBlobUrls.clear();
  }
}
