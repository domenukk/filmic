import 'dart:io' show Platform;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import 'filmic_recipe_io_service.dart';

/// Cross-platform native share and photo library export service.
///
/// Dispatches to iOS `UIActivityViewController` / `PHPhotoLibrary` and
/// Android native intents via platform channels, with graceful fallbacks
/// on desktop and web environments.
class NativeShareService {
  const NativeShareService();

  static const MethodChannel _channel =
      MethodChannel(AppConstants.cameraMethodChannel);

  /// Presents the native iOS / Android share sheet for one or more files.
  Future<bool> shareFiles({
    required List<String> paths,
    String? text,
  }) async {
    if (kIsWeb || (!Platform.isIOS && !Platform.isAndroid)) {
      return false;
    }
    try {
      final success = await _channel.invokeMethod<bool>(
        AppConstants.methodShareFiles,
        <String, dynamic>{
          AppConstants.argSharePaths: paths,
          if (text != null && text.isNotEmpty) AppConstants.argShareText: text,
        },
      );
      return success ?? false;
    } on Object {
      return false;
    }
  }

  /// Presents the native share sheet for a string or URL (e.g. `filmic://` deep-links).
  Future<bool> shareText({
    required String text,
    String? subject,
  }) async {
    if (kIsWeb || (!Platform.isIOS && !Platform.isAndroid)) {
      return false;
    }
    try {
      final success = await _channel.invokeMethod<bool>(
        AppConstants.methodShareText,
        <String, dynamic>{
          AppConstants.argShareText: text,
          if (subject != null && subject.isNotEmpty)
            AppConstants.argShareSubject: subject,
        },
      );
      return success ?? false;
    } on Object {
      return false;
    }
  }

  /// Saves a developed JPEG photo file directly to the iOS Photos camera roll.
  Future<bool> saveImageToPhotos(String path) async {
    if (kIsWeb || !Platform.isIOS) {
      return false;
    }
    try {
      final success = await _channel.invokeMethod<bool>(
        AppConstants.methodSaveImageToPhotos,
        <String, dynamic>{AppConstants.argShareSavePath: path},
      );
      return success ?? false;
    } on Object {
      return false;
    }
  }

  /// Exports and shares an [ExportedPhotoBundle]:
  /// 1. Saves the developed JPEG to the device Camera Roll / Photos library.
  /// 2. Invokes the native Share Sheet for the JPEG, DNG RAW (if present), and `.filmic` sidecar.
  Future<bool> exportAndSharePhotoBundle(
    ExportedPhotoBundle bundle, {
    String? message,
  }) async {
    if (kIsWeb || (!Platform.isIOS && !Platform.isAndroid)) {
      return false;
    }

    // Attempt to save directly into Camera Roll / Photos on iOS.
    if (Platform.isIOS) {
      await saveImageToPhotos(bundle.jpgPath);
    }

    final sharePaths = <String>[
      bundle.jpgPath,
      if (bundle.dngPath != null && bundle.dngPath!.isNotEmpty)
        bundle.dngPath!,
      bundle.filmicSidecarPath,
    ];

    return shareFiles(paths: sharePaths, text: message);
  }
}
