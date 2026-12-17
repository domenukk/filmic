import 'package:flutter/foundation.dart' show debugPrint;
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import 'filmic_recipe_io_service.dart';
import 'native_share_platform_io.dart'
    if (dart.library.js_interop) 'native_share_platform_web.dart' as platform;

/// Cross-platform share and system photo library export service across all 6
/// targets (`iOS`, `Android`, `Web / WebGPU`, `Linux`, `macOS`, `Windows`).
///
/// - **iOS**: `UIActivityViewController` + `PHPhotoLibrary`
/// - **Android**: `Intent.ACTION_SEND` + `FilmicShareContentProvider`
/// - **macOS**: `NSSharingServicePicker` + `NSWorkspace` Finder reveal
/// - **Linux / Windows**: desktop file reveal (`xdg-open` / `explorer.exe`) + system clipboard
/// - **Web / WebGPU**: W3C Web Share API (`navigator.canShare` / `navigator.share`) + Blob downloads
class NativeShareService {
  const NativeShareService();

  static const MethodChannel _channel =
      MethodChannel(AppConstants.cameraMethodChannel);

  /// Allows unit tests on any host to exercise the platform channel path directly.
  static bool debugForceEnableChannel = false;

  static bool get _isSupportedPlatform => platform.isShareSupportedPlatform(
        debugForceEnableChannel: debugForceEnableChannel,
      );

  /// Presents the platform share sheet (or desktop reveal / Web Share API) for one or more files.
  Future<bool> shareFiles({
    required List<String> paths,
    List<String>? displayNames,
    String? text,
  }) async {
    final validPaths =
        paths.where((path) => path.trim().isNotEmpty).toList(growable: false);
    if (!_isSupportedPlatform || validPaths.isEmpty) {
      return false;
    }
    return platform.shareFilesPlatform(
      channel: _channel,
      validPaths: validPaths,
      displayNames: displayNames,
      debugForceEnableChannel: debugForceEnableChannel,
      text: text,
    );
  }

  /// Shares a string or URL (e.g. `filmic://` deep-links) via the platform share sheet,
  /// W3C `navigator.share` on Web, or system clipboard on desktop.
  Future<bool> shareText({
    required String text,
    String? subject,
  }) async {
    if (!_isSupportedPlatform || text.trim().isEmpty) {
      return false;
    }
    return platform.shareTextPlatform(
      channel: _channel,
      text: text,
      debugForceEnableChannel: debugForceEnableChannel,
      subject: subject,
    );
  }

  /// Saves a developed JPEG photo file directly to the system Photos library (iOS / macOS).
  Future<bool> saveImageToPhotos(String path) {
    return platform.saveImageToPhotosPlatform(
      channel: _channel,
      path: path,
      debugForceEnableChannel: debugForceEnableChannel,
    );
  }

  /// Exports and shares an [ExportedPhotoBundle] across all platforms:
  /// 1. Saves the developed JPEG to the system Photos library when supported (iOS / macOS).
  /// 2. Shares the developed JPEG (with embedded EXIF + `.filmic` XMP recipe metadata)
  ///    via the native share sheet, W3C Web Share API, or desktop file reveal.
  Future<bool> exportAndSharePhotoBundle(
    ExportedPhotoBundle bundle, {
    String? message,
  }) async {
    if (!_isSupportedPlatform) {
      return false;
    }

    if (platform.shouldAutoSavePhotosBeforeSharePlatform()) {
      final saved = await saveImageToPhotos(bundle.jpgPath);
      if (!saved) {
        debugPrint(
          'NativeShareService: saveImageToPhotos failed for ${bundle.jpgPath}',
        );
      }
    }

    return shareFiles(paths: <String>[bundle.jpgPath], text: message);
  }
}
