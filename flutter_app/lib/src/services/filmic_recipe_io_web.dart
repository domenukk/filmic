import 'dart:convert';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import '../core/constants/app_constants.dart';
import '../rust/recipe.dart';
import 'filmic_recipe_io_service.dart';

const String _webStorageKeyPrefix = 'filmic_saved_recipe:';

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

String saveFilmicRecipePlatform({
  required FilmRecipe recipe,
  required String serializedFilmicJson,
  String? customPath,
  String? recipesDirOverride,
}) {
  final fileName = (customPath != null && customPath.trim().isNotEmpty)
      ? AppConstants.ensureFilmicExtension(
          customPath.trim().split('/').last,
        )
      : AppConstants.slugifyFilmicFilename(recipe.name);
  final key = '$_webStorageKeyPrefix$fileName';
  web.window.localStorage.setItem(key, serializedFilmicJson);

  final b64 = base64Encode(utf8.encode(serializedFilmicJson));
  _triggerBrowserDownload(
    fileName: fileName,
    mimeType: 'application/json',
    base64Payload: b64,
  );
  return fileName;
}

List<SavedFilmicRecipeEntry> listSavedFilmicRecipesPlatform({
  required FilmRecipe Function(String) decodeFn,
  String? recipesDirOverride,
}) {
  final storage = web.window.localStorage;
  final entries = <SavedFilmicRecipeEntry>[];
  for (var i = 0; i < storage.length; i++) {
    final key = storage.key(i);
    if (key == null || !key.startsWith(_webStorageKeyPrefix)) {
      continue;
    }
    final raw = storage.getItem(key);
    if (raw == null || raw.isEmpty) {
      continue;
    }
    final fileName = key.substring(_webStorageKeyPrefix.length);
    try {
      final recipe = decodeFn(raw);
      entries.add(
        SavedFilmicRecipeEntry(
          filePath: fileName,
          fileName: fileName,
          recipe: recipe,
          rawFilmicContent: raw,
        ),
      );
    } on Object {
      // Skip malformed localStorage entries.
    }
  }
  entries.sort((a, b) => a.fileName.compareTo(b.fileName));
  return entries;
}

bool deleteSavedFilmicRecipePlatform(
  String filePath, {
  String? recipesDirOverride,
}) {
  final fileName = filePath.split('/').last;
  final key = '$_webStorageKeyPrefix$fileName';
  if (web.window.localStorage.getItem(key) != null) {
    web.window.localStorage.removeItem(key);
    return true;
  }
  return false;
}

String readTextFilePlatform(String filePath) {
  final fileName = filePath.trim().split('/').last;
  final stored =
      web.window.localStorage.getItem('$_webStorageKeyPrefix$fileName');
  if (stored != null) {
    return stored;
  }
  throw StateError('Web storage does not contain $fileName');
}

Uint8List readBinaryFilePlatform(String filePath) {
  throw UnsupportedError('Direct filesystem binary path read is native-only');
}

ExportedPhotoBundle exportCaptureBundlePlatform({
  required String frameId,
  required Uint8List jpegBytes,
  required String serializedFilmicJson,
  Uint8List? dngBytes,
  String? exportDirOverride,
}) {
  final safeId = frameId.replaceAll(RegExp(r'[^A-Za-z0-9_-]'), '_');
  final jpgName = '$safeId.jpg';
  _triggerBrowserDownload(
    fileName: jpgName,
    mimeType: 'image/jpeg',
    base64Payload: base64Encode(jpegBytes),
  );

  final filmicName = '$safeId${AppConstants.filmicFileExtension}';
  _triggerBrowserDownload(
    fileName: filmicName,
    mimeType: 'application/json',
    base64Payload: base64Encode(utf8.encode(serializedFilmicJson)),
  );

  String? dngName;
  if (dngBytes != null && dngBytes.isNotEmpty) {
    dngName = '$safeId.dng';
    _triggerBrowserDownload(
      fileName: dngName,
      mimeType: 'image/x-adobe-dng',
      base64Payload: base64Encode(dngBytes),
    );
  }

  return ExportedPhotoBundle(
    jpgPath: jpgName,
    filmicSidecarPath: filmicName,
    dngPath: dngName,
  );
}
