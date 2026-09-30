import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../core/constants/app_constants.dart';
import '../rust/recipe.dart';
import 'filmic_recipe_io_service.dart';
import 'storage_locations_web.dart';

const String _jsonMimeType = 'application/json';
const String _jpegMimeType = 'image/jpeg';
const String _dngMimeType = 'image/x-adobe-dng';
const String _pathSeparator = '/';

String _fileNameOf(String path) => path.trim().split(_pathSeparator).last;

void _triggerBrowserDownload({
  required String fileName,
  required String mimeType,
  required String base64Payload,
}) {
  final anchor = web.document.createElement('a') as web.HTMLAnchorElement;
  anchor.href = 'data:$mimeType;base64,$base64Payload';
  anchor.download = fileName;
  anchor.style.display = 'none';
  web.document.body?.appendChild(anchor);
  anchor.click();
  anchor.remove();
}

/// Saves the recipe into the IndexedDB recipe store (the web recipe library).
String saveFilmicRecipePlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  required String recipesDir,
  String? customPath,
}) {
  final fileName = (customPath != null && customPath.trim().isNotEmpty)
      ? AppConstants.ensureFilmicExtension(_fileNameOf(customPath))
      : AppConstants.slugifyFilmicFilename(recipe.name);
  requireIndexedDbMirror().put(
    recipesDir,
    fileName,
    utf8.encode(serializedFilmicJson),
  );
  return fileName;
}

List<SavedFilmicRecipeEntry> listSavedFilmicRecipesPlatform({
  required FilmRecipe Function(String) decodeFn,
  required String recipesDir,
}) {
  final entries = <SavedFilmicRecipeEntry>[];
  for (final MapEntry(key: fileName, value: bytes)
      in requireIndexedDbMirror().entries(recipesDir).entries) {
    try {
      final raw = utf8.decode(bytes);
      entries.add(
        SavedFilmicRecipeEntry(
          filePath: fileName,
          fileName: fileName,
          recipe: decodeFn(raw),
          rawFilmicContent: raw,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        'filmic_recipe_io_web: skipping malformed IndexedDB recipe $fileName: $err',
      );
    }
  }
  entries.sort((a, b) => a.fileName.compareTo(b.fileName));
  return entries;
}

bool deleteSavedFilmicRecipePlatform(
  String filePath, {
  required String recipesDir,
}) {
  return requireIndexedDbMirror().delete(recipesDir, _fileNameOf(filePath));
}

String readTextFilePlatform(String filePath, {required String recipesDir}) {
  final fileName = _fileNameOf(filePath);
  final stored = requireIndexedDbMirror().read(recipesDir, fileName);
  if (stored == null) {
    throw StateError('Web recipe storage does not contain $fileName');
  }
  return utf8.decode(stored);
}

Uint8List readBinaryFilePlatform(String filePath) {
  throw UnsupportedError('Direct filesystem binary path read is native-only');
}

/// Web exports are browser downloads; [exportDir] only labels the location.
ExportedPhotoBundle exportCaptureBundlePlatform({
  required String frameId,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  required String exportDir,
  Uint8List? dngBytes,
}) {
  final safeId = AppConstants.safeFileStem(frameId);
  final jpgName = '$safeId${AppConstants.jpegFileExtension}';
  _triggerBrowserDownload(
    fileName: jpgName,
    mimeType: _jpegMimeType,
    base64Payload: base64Encode(jpegBytes),
  );

  final filmicName = '$safeId${AppConstants.filmicFileExtension}';
  _triggerBrowserDownload(
    fileName: filmicName,
    mimeType: _jsonMimeType,
    base64Payload: base64Encode(utf8.encode(serializedFilmicJson)),
  );

  String? dngName;
  if (dngBytes != null && dngBytes.isNotEmpty) {
    dngName = '$safeId${AppConstants.dngFileExtension}';
    _triggerBrowserDownload(
      fileName: dngName,
      mimeType: _dngMimeType,
      base64Payload: base64Encode(dngBytes),
    );
  }

  return ExportedPhotoBundle(
    jpgPath: '$exportDir$_pathSeparator$jpgName',
    filmicSidecarPath: '$exportDir$_pathSeparator$filmicName',
    dngPath: dngName == null ? null : '$exportDir$_pathSeparator$dngName',
  );
}
