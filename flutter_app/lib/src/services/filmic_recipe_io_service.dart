import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/s79_grading_constants.dart';
import '../core/constants/s91_lut_and_spectral_constants.dart';
import '../core/models/pro_studio_controls.dart';
import '../core/models/recipe_extensions.dart';
import '../rust/api/capture/metadata_edit.dart' show inspectEncodedImageHeader;
import '../rust/api/capture.dart';
import '../rust/api/lut_export.dart';
import '../rust/color_science/aces_cct.dart';
import '../rust/color_science/working_space.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import 'filmic_bridge_service.dart';
import 'native_rust_offload.dart';
import 'filmic_recipe_io_native.dart'
    if (dart.library.js_interop) 'filmic_recipe_io_web.dart';
import 'photo_import_service.dart';
import 'storage_locations.dart';

/// Forces native recipe/share/export async disk I/O methods onto a real worker
/// [Isolate] even under `FLUTTER_TEST=true`. Reset to `false` in `addTearDown`.
@visibleForTesting
bool get debugForceAsyncRecipeIoForTesting =>
    debugForceAsyncRecipeIoPlatformForTesting;

/// Overrides synchronous test execution for recipe/share/export disk I/O.
@visibleForTesting
set debugForceAsyncRecipeIoForTesting(bool value) {
  debugForceAsyncRecipeIoPlatformForTesting = value;
}

/// Immutable summary returned after persisting a multi-format 3D LUT bundle.
class ExportedLutBundleOutcome {
  const ExportedLutBundleOutcome({
    required this.primaryPath,
    required this.artifactRelativePaths,
    required this.summary,
    this.qa,
  });

  final String primaryPath;
  final List<String> artifactRelativePaths;
  final String summary;
  final FrbLutExportQaSummary? qa;
}

/// Canonical JSON key storing an optional user-assigned dot swatch color inside
/// `.filmic` recipe files (ignored safely by Rust `FilmRecipe` deserialization).
const String filmicRecipeAccentColorJsonKey = 'accent_color_hex';

/// Curated 8-swatch analog film-box palette assignable to saved or shared presets
/// so user presets sit as first-class equals beside built-in film stocks.
enum FilmicPresetAccentSwatch {
  gold(hex: '#D8A334', label: 'Gold', argb: 0xFFD8A334),
  amber(hex: '#D9822B', label: 'Amber', argb: 0xFFD9822B),
  crimson(hex: '#C94A4A', label: 'Crimson', argb: 0xFFC94A4A),
  emerald(hex: '#3B9E75', label: 'Emerald', argb: 0xFF3B9E75),
  teal(hex: '#3D918C', label: 'Teal', argb: 0xFF3D918C),
  cobalt(hex: '#4A85C5', label: 'Cobalt', argb: 0xFF4A85C5),
  magenta(hex: '#B56199', label: 'Rose', argb: 0xFFB56199),
  silver(hex: '#9E9B94', label: 'Silver', argb: 0xFF9E9B94);

  const FilmicPresetAccentSwatch({
    required this.hex,
    required this.label,
    required this.argb,
  });

  final String hex;
  final String label;
  final int argb;

  static FilmicPresetAccentSwatch? tryFromHex(String? raw) {
    final normalized = raw?.trim().toUpperCase();
    if (normalized == null || normalized.isEmpty) {
      return null;
    }
    for (final swatch in values) {
      if (swatch.hex == normalized) {
        return swatch;
      }
    }
    return null;
  }

  /// Parses any `#RRGGBB` / `#AARRGGBB` hex string into an opaque ARGB int.
  static int? parseArgbHex(String? raw) {
    final trimmed = raw?.trim();
    if (trimmed == null || trimmed.isEmpty) {
      return null;
    }
    final digits = trimmed.startsWith('#') ? trimmed.substring(1) : trimmed;
    if (digits.length == 6) {
      final parsed = int.tryParse(digits, radix: 16);
      return parsed != null ? (0xFF000000 | parsed) : null;
    }
    if (digits.length == 8) {
      return int.tryParse(digits, radix: 16);
    }
    return null;
  }
}

/// Extracts optional `accent_color_hex` from a raw `.filmic` JSON string.
String? extractPresetAccentColorHex(String rawFilmicContent) {
  if (!rawFilmicContent.contains(filmicRecipeAccentColorJsonKey)) {
    return null;
  }
  try {
    final decoded = jsonDecode(rawFilmicContent);
    if (decoded is Map<String, Object?>) {
      final raw = decoded[filmicRecipeAccentColorJsonKey];
      if (raw is String && FilmicPresetAccentSwatch.parseArgbHex(raw) != null) {
        return raw.trim().toUpperCase();
      }
    }
  } on Object catch (err) {
    debugPrint('extractPresetAccentColorHex ignored malformed JSON: $err');
  }
  return null;
}

/// Embeds optional [accentColorHex] into a serialized `.filmic` JSON document.
String embedPresetAccentColorInFilmicJson(
  String serializedJson,
  String? accentColorHex,
) {
  final normalized = accentColorHex?.trim().toUpperCase();
  if (normalized == null ||
      FilmicPresetAccentSwatch.parseArgbHex(normalized) == null) {
    return serializedJson;
  }
  try {
    final decoded = jsonDecode(serializedJson);
    if (decoded is Map<String, Object?>) {
      final merged = Map<String, Object?>.of(decoded)
        ..[filmicRecipeAccentColorJsonKey] = normalized;
      return jsonEncode(merged);
    }
  } on Object catch (err) {
    debugPrint('embedPresetAccentColorInFilmicJson skipped: $err');
  }
  return serializedJson;
}

/// Immutable record of a saved `.filmic` film recipe file on disk or browser storage.
class SavedFilmicRecipeEntry {
  SavedFilmicRecipeEntry({
    required this.filePath,
    required this.fileName,
    required this.recipe,
    required this.rawFilmicContent,
    String? accentColorHex,
  }) : accentColorHex =
            accentColorHex ?? extractPresetAccentColorHex(rawFilmicContent);

  final String filePath;
  final String fileName;
  final FilmRecipe recipe;
  final String rawFilmicContent;

  /// Optional user-assigned `#RRGGBB` dot color persisted inside the `.filmic` file.
  final String? accentColorHex;

  /// Resolved opaque ARGB integer for [accentColorHex], or `null` to inherit the base stock color.
  int? get customAccentArgb =>
      FilmicPresetAccentSwatch.parseArgbHex(accentColorHex);
}

/// Immutable record of a saved standalone Layer-3 `.filmic` Filter Stack
/// (`filmic-filter-stack-v1`).
class SavedFilterStackEntry {
  const SavedFilterStackEntry({
    required this.filePath,
    required this.fileName,
    required this.stack,
    required this.rawFilmicContent,
  });

  final String filePath;
  final String fileName;
  final FrbSavedFilterStackDocument stack;
  final String rawFilmicContent;
}

/// Immutable paths of an exported Darkroom capture bundle (`.dng` or `_original.jpg` + `.jpg` + `.filmic` sidecar).
class ExportedPhotoBundle {
  const ExportedPhotoBundle({
    required this.jpgPath,
    required this.filmicSidecarPath,
    this.dngPath,
    this.originalJpgPath,
  });

  final String jpgPath;
  final String filmicSidecarPath;
  final String? dngPath;
  final String? originalJpgPath;
}

List<SavedCubeLutEntry> Function() _buildListSavedCubeLutsTask(
  String recipesDir,
) =>
    () => listSavedCubeLutsPlatform(recipesDir: recipesDir);

void Function() _buildPersistFilterStackTask({
  required FilmRecipe namedRef,
  required String serializedFilmicJson,
  required String? customPath,
  required String recipesDir,
}) =>
    () {
      saveFilmicRecipePlatform(
        recipe: namedRef,
        serializedFilmicJson: serializedFilmicJson,
        customPath: customPath,
        recipesDir: recipesDir,
      );
    };

/// Cross-platform `.filmic` recipe file & photo bundle I/O service.
///
/// Recipes live in [StorageLocations.recipesDir] and exports in
/// [StorageLocations.exportsDir] (app storage on native, IndexedDB /
/// downloads on the web).
class FilmicRecipeIoService {
  const FilmicRecipeIoService({required this.locations});

  final StorageLocations locations;

  /// Saves a serialized `.filmic` JSON document to the recipe library
  /// and returns the canonical `.filmic` file path.
  String saveRecipeToFilmicFile({
    required FilmRecipe recipe,
    required String serializedFilmicJson,
    String? customPath,
  }) {
    return saveFilmicRecipePlatform(
      recipe: recipe,
      serializedFilmicJson: serializedFilmicJson,
      customPath: customPath,
      recipesDir: locations.recipesDir,
    );
  }

  /// Saves a serialized `.filmic` JSON document off the UI isolate on native platforms.
  Future<String> saveRecipeToFilmicFileAsync({
    required FilmRecipe recipe,
    required String serializedFilmicJson,
    String? customPath,
  }) =>
      saveFilmicRecipeAsyncPlatform(
        recipe: recipe,
        serializedFilmicJson: serializedFilmicJson,
        customPath: customPath,
        recipesDir: locations.recipesDir,
      );

  /// Persists a standalone `filmic-filter-stack-v1` document into the recipe library.
  SavedFilterStackEntry saveFilterStackToFilmicFile({
    required FrbSavedFilterStackDocument stack,
    required FilmRecipe referenceRecipe,
    String? customPath,
  }) {
    final json = savedFilterStackToJson(stack: stack);
    final slugFile = AppConstants.slugifyFilmicFilename('stack-${stack.name}');
    final namedRef = referenceRecipe.copyWith(
      name: 'stack-${stack.name}',
      description: stack.description,
    );
    if (kIsWeb || isNativeRustOffloadSynchronous) {
      final path = saveFilmicRecipePlatform(
        recipe: namedRef,
        serializedFilmicJson: json,
        customPath: customPath,
        recipesDir: locations.recipesDir,
      );
      return SavedFilterStackEntry(
        filePath: path,
        fileName: slugFile,
        stack: stack,
        rawFilmicContent: json,
      );
    }
    final resolvedName = (customPath != null && customPath.trim().isNotEmpty)
        ? AppConstants.ensureFilmicExtension(customPath.trim())
        : slugFile;
    final resolvedPath = resolvedName.contains('/')
        ? resolvedName
        : joinPlatformStoragePath(locations.recipesDir, resolvedName);
    unawaited(
      runNativeRustOffload(
        _buildPersistFilterStackTask(
          namedRef: namedRef,
          serializedFilmicJson: json,
          customPath: customPath,
          recipesDir: locations.recipesDir,
        ),
      ).catchError((Object err) {
        debugPrint(
          'FilmicRecipeIoService: async filter stack write failed ($resolvedPath): $err',
        );
      }),
    );
    return SavedFilterStackEntry(
      filePath: resolvedPath,
      fileName: slugFile,
      stack: stack,
      rawFilmicContent: json,
    );
  }

  /// Lists all saved `.filmic` recipes from the recipe library.
  List<SavedFilmicRecipeEntry> listSavedFilmicRecipes(
    FilmRecipe Function(String) decodeFn,
  ) {
    return listSavedFilmicRecipesPlatform(
      decodeFn: decodeFn,
      recipesDir: locations.recipesDir,
    );
  }

  /// Lists all saved `.filmic` recipes off the UI isolate on native platforms
  /// so cold-boot and recipe library refreshes never block UI frames.
  Future<List<SavedFilmicRecipeEntry>> listSavedFilmicRecipesAsync(
    FilmRecipe Function(String) decodeFn,
  ) =>
      listSavedFilmicRecipesAsyncPlatform(
        decodeFn: decodeFn,
        recipesDir: locations.recipesDir,
      );

  /// Deletes a saved `.filmic` recipe file.
  bool deleteSavedFilmicRecipe(String filePath) {
    return deleteSavedFilmicRecipePlatform(
      filePath,
      recipesDir: locations.recipesDir,
    );
  }

  /// Persists a custom `.cube` 3D LUT file into the persistent Film Lab LUT library.
  SavedCubeLutEntry saveCubeLutToLibrary({
    required String title,
    required int dimension,
    required String cubeText,
  }) =>
      saveCubeLutToLibraryPlatform(
        title: title,
        dimension: dimension,
        cubeText: cubeText,
        recipesDir: locations.recipesDir,
      );

  /// Lists all saved `.cube` 3D LUT library entries sorted newest-first.
  List<SavedCubeLutEntry> listSavedCubeLuts() =>
      listSavedCubeLutsPlatform(recipesDir: locations.recipesDir);

  /// Lists all saved `.cube` 3D LUT library entries off the UI isolate on
  /// native builds so opening Film Lab never stalls on directory/stat I/O.
  Future<List<SavedCubeLutEntry>> listSavedCubeLutsAsync() {
    final task = _buildListSavedCubeLutsTask(locations.recipesDir);
    if (kIsWeb || isNativeRustOffloadSynchronous) {
      return SynchronousFuture<List<SavedCubeLutEntry>>(task());
    }
    return runNativeRustOffload(task);
  }

  /// Reads the raw `.cube` text of a saved LUT library entry.
  String readSavedCubeLutText(String filePath) => readSavedCubeLutTextPlatform(
        filePath,
        recipesDir: locations.recipesDir,
      );

  /// Deletes a saved `.cube` LUT library entry.
  bool deleteSavedCubeLut(String filePath) => deleteSavedCubeLutPlatform(
        filePath,
        recipesDir: locations.recipesDir,
      );

  /// Reads raw text from a `.filmic` or `.cube` file path.
  String readTextFile(String filePath) {
    return readTextFilePlatform(filePath, recipesDir: locations.recipesDir);
  }

  /// Reads raw bytes from a `.dng`, `.jpg`, or `.png` file on disk.
  Uint8List readBinaryFile(String filePath) {
    return readBinaryFilePlatform(filePath);
  }

  /// Safely reads raw bytes from a file, logging and returning null if missing or unreadable.
  Uint8List? tryReadBinaryFile(String filePath) {
    try {
      return readBinaryFile(filePath);
    } on Object catch (error, stackTrace) {
      debugPrint(
        'FilmicRecipeIoService.tryReadBinaryFile failed for $filePath: $error\n$stackTrace',
      );
      return null;
    }
  }

  /// Safely reads raw bytes from a file asynchronously off the UI frame loop.
  Future<Uint8List?> tryReadBinaryFileAsync(String filePath) {
    try {
      return readBinaryFileAsyncPlatform(filePath).then<Uint8List?>(
        (bytes) => bytes,
        onError: (Object error, StackTrace stackTrace) {
          debugPrint(
            'FilmicRecipeIoService.tryReadBinaryFileAsync failed for $filePath: $error\n$stackTrace',
          );
          return null;
        },
      );
    } on Object catch (error, stackTrace) {
      debugPrint(
        'FilmicRecipeIoService.tryReadBinaryFileAsync failed for $filePath: $error\n$stackTrace',
      );
      return SynchronousFuture<Uint8List?>(null);
    }
  }

  /// Returns the file length on disk in bytes without loading the file into memory.
  int fileByteLength(String filePath) => fileByteLengthPlatform(filePath);

  /// Path for a short-lived scratch file named [fileName] in the OS temp
  /// directory, or `null` where there is no real filesystem (web).
  String? scratchFilePath(String fileName) => scratchFilePathPlatform(fileName);

  /// Deletes [filePath] if it exists; failures are logged, never thrown.
  void deleteFileIfExists(String filePath) =>
      deleteFileIfExistsPlatform(filePath);

  /// Creates the parent directory of [filePath] recursively on native platforms.
  void ensureParentDirectoryExists(String filePath) =>
      ensureParentDirectoryExistsPlatform(filePath);

  /// Atomically replaces [destinationPath] with [sourceTempPath] on native platforms.
  bool replaceFileIfExists({
    required String sourceTempPath,
    required String destinationPath,
  }) =>
      replaceFileIfExistsPlatform(
        sourceTempPath: sourceTempPath,
        destinationPath: destinationPath,
      );

  /// Allocates a unique ephemeral path inside OS `filmic_share_staging` for
  /// streaming file-to-file share scrubbers on native platforms (`null` on Web).
  String? allocateShareStagingPath(String fileName) =>
      allocateShareStagingPathPlatform(fileName);

  /// Deletes any exported files matching [basename] in [StorageLocations.exportsDir]
  /// (`.jpg`, `_original.jpg`, `.png`, `.webp`, `_original.webp`, `.jxl`, `_original.jxl`,
  /// `.dng`, `.filmic`, `.mp4`, `.mov`, `.webm`) and returns the number of deleted files.
  Future<int> deleteExportedFilesForStem(
    String basename, {
    String? exportDirOverride,
  }) =>
      deleteExportedFilesForStemPlatform(
        basename: basename,
        exportDir: exportDirOverride ?? locations.exportsDir,
      );

  /// Stages [bytes] into an ephemeral share path (`OS temp / <fileName>` on native,
  /// offloaded off the UI isolate, or Web Share blob cache without triggering a
  /// browser download on Web) so sharing never pollutes `DCIM/Filmic` or Photos.
  Future<String> stageShareFileAsync({
    required String fileName,
    required String mimeType,
    required Uint8List bytes,
  }) =>
      stageShareFileAsyncPlatform(
        fileName: fileName,
        mimeType: mimeType,
        bytes: bytes,
        exportDir: locations.exportsDir,
      );

  static const String defaultRawMimeType = 'image/x-adobe-dng';

  /// Dot-prefixed camera RAW extensions written into `exportsDir` for stem cleanup.
  static const List<String> exportedRawNegativeExtensions = <String>[
    AppConstants.dngFileExtension,
    '.cr2',
    '.crw',
    '.nef',
    '.arw',
    '.orf',
    '.rw2',
    '.raf',
    '.pef',
    '.srw',
    '.mrw',
  ];

  /// Sniffs container magic bytes (`JPEG XL`, `WebP`, `PNG`, `TIFF`, `BMP`, `JPEG`, or camera RAW) in Rust
  /// (`img-meta`) to resolve the true file extension and MIME type without Dart byte parsing.
  static ({String ext, String originalSuffix, String mimeType})
      sniffEncodedImageContainer(Uint8List bytes) {
    final hdr = inspectEncodedImageHeader(photoBytes: bytes);
    return (
      ext: hdr.ext,
      originalSuffix: hdr.originalSuffix,
      mimeType: hdr.mimeType,
    );
  }

  /// Returns `true` when [bytes] starts with a camera RAW / DNG container signature in Rust.
  static bool isRawContainerBytes(Uint8List bytes) {
    if (bytes.isEmpty || !FilmicBridgeService.isInitialized) {
      return false;
    }
    final ext = inspectEncodedImageHeader(photoBytes: bytes).ext.toLowerCase();
    final bare = ext.startsWith('.') ? ext.substring(1) : ext;
    return PhotoImportService.rawExtensions.contains(bare);
  }

  static const String _tifFileExtension = '.tif';
  static const String _tiffFileExtension = '.tiff';
  static const int _tiffHeaderMinBytes = 4;

  /// Returns `true` when [bytes] starts with a TIFF/DNG container header in Rust (`img-meta`).
  static bool isTiffOrDngContainerBytes(Uint8List bytes) {
    if (bytes.length < _tiffHeaderMinBytes ||
        !FilmicBridgeService.isInitialized) {
      return false;
    }
    final ext = inspectEncodedImageHeader(photoBytes: bytes).ext.toLowerCase();
    return ext == AppConstants.dngFileExtension ||
        ext == _tifFileExtension ||
        ext == _tiffFileExtension;
  }

  /// Resolves the authentic dot-prefixed file extension and MIME type of a stored RAW negative
  /// (`.dng`, `.cr2`, `.nef`, `.arw`, `.orf`, `.rw2`, `.raf`, `.pef`, `.srw`, `.mrw`).
  static ({String ext, String mimeType}) sniffRawNegativeContainer(
    Uint8List rawBytes,
  ) {
    if (rawBytes.isNotEmpty && FilmicBridgeService.isInitialized) {
      final hdr = inspectEncodedImageHeader(photoBytes: rawBytes);
      final lowerExt = hdr.ext.toLowerCase();
      final bare = lowerExt.startsWith('.') ? lowerExt.substring(1) : lowerExt;
      if (PhotoImportService.rawExtensions.contains(bare)) {
        return (ext: lowerExt, mimeType: hdr.mimeType);
      }
    }
    return (ext: AppConstants.dngFileExtension, mimeType: defaultRawMimeType);
  }

  /// Reads recorded browser `blob:` or IndexedDB video bytes and MIME type on Web (`null` on native I/O).
  Future<({Uint8List bytes, String mimeType})?> readWebVideoBlob(
    String urlOrPath, {
    String? clipId,
  }) =>
      readWebVideoBlobPlatform(urlOrPath, clipId: clipId);

  /// Persists a recorded browser video clip into IndexedDB on Web so it survives page reloads (no-op on native I/O).
  Future<void> persistWebVideoClip({
    required String clipId,
    required String blobUrl,
  }) =>
      persistWebVideoClipPlatform(clipId: clipId, blobUrl: blobUrl);

  /// Rehydrates a live browser `blob:` URL from IndexedDB for [clipId] on Web (`null` on native I/O or absent).
  Future<String?> restoreWebVideoClipUrl(String clipId) =>
      restoreWebVideoClipUrlPlatform(clipId);

  /// Deletes any IndexedDB-persisted video payload for [clipId] on Web (no-op on native I/O).
  Future<void> deleteWebVideoClip(String clipId) =>
      deleteWebVideoClipPlatform(clipId);

  /// Writes a `.dng` (or `_original.jpg`) + `.jpg` + `.filmic` sidecar bundle to the exports location.
  ExportedPhotoBundle exportCaptureBundle({
    required String frameId,
    required Uint8List jpegBytes,
    required String serializedFilmicJson,
    Uint8List? dngBytes,
    Uint8List? originalJpegBytes,
    String? exportDirOverride,
  }) {
    return exportCaptureBundlePlatform(
      frameId: frameId,
      jpegBytes: jpegBytes,
      serializedFilmicJson: serializedFilmicJson,
      dngBytes: dngBytes,
      originalJpegBytes: originalJpegBytes,
      exportDir: exportDirOverride ?? locations.exportsDir,
    );
  }

  /// Writes a capture export bundle off the UI isolate on native platforms so
  /// multi-MB `flush: true` writes never drop animation frames.
  Future<ExportedPhotoBundle> exportCaptureBundleAsync({
    required String frameId,
    required Uint8List jpegBytes,
    required String serializedFilmicJson,
    Uint8List? dngBytes,
    Uint8List? originalJpegBytes,
    String? exportDirOverride,
  }) =>
      exportCaptureBundleAsyncPlatform(
        frameId: frameId,
        jpegBytes: jpegBytes,
        serializedFilmicJson: serializedFilmicJson,
        dngBytes: dngBytes,
        originalJpegBytes: originalJpegBytes,
        exportDir: exportDirOverride ?? locations.exportsDir,
      );

  /// Writes a standalone 16-bit RAW `.dng` negative file to the exports location
  /// (or triggers a browser download on Web) and returns its exported path.
  String exportRawNegative({
    required String frameId,
    required Uint8List dngBytes,
    String? exportDirOverride,
  }) {
    return exportRawNegativePlatform(
      frameId: frameId,
      dngBytes: dngBytes,
      exportDir: exportDirOverride ?? locations.exportsDir,
    );
  }

  /// Writes a standalone 16-bit RAW negative off the UI isolate on native platforms.
  Future<String> exportRawNegativeAsync({
    required String frameId,
    required Uint8List dngBytes,
    String? exportDirOverride,
  }) =>
      exportRawNegativeAsyncPlatform(
        frameId: frameId,
        dngBytes: dngBytes,
        exportDir: exportDirOverride ?? locations.exportsDir,
      );

  static Uint8List Function() _buildExportCubeLutTask({
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required String title,
  }) =>
      () {
        final cubeText = exportAcesCctLookCubeLut(
          recipe: recipe,
          stockId: stockId,
          title: title,
        );
        return Uint8List.fromList(utf8.encode(cubeText));
      };

  static Uint8List Function() _buildExportSrgbCubeLutTask({
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int dimension,
  }) =>
      () {
        final cubeText = const FilmicBridgeService().exportRecipeToCubeLut(
          recipe: recipe,
          stockId: stockId,
          dimension: dimension,
        );
        return Uint8List.fromList(utf8.encode(cubeText));
      };

  static FrbLutExportResult Function() _buildExportLutBundleTask(
    FrbLutExportRequest request,
  ) =>
      () => exportRecipeLutBundle(request: request);

  static String _resolveFileStem(FilmRecipe recipe, String? recipeName) {
    final cubeName = _resolveCubeFileName(recipe, recipeName);
    return cubeName.endsWith('.cube')
        ? cubeName.substring(0, cubeName.length - 5)
        : cubeName;
  }

  /// Exports a strongly-typed multi-format 3D LUT bundle (`.cube`, 12-bit
  /// `.3dl`, 16-bit Hald PNG, `OCIO v2`, or split 2-LUT Negative+Print) using
  /// the unified unquantized `f32` Rust exporter offloaded to a worker isolate.
  Future<ExportedLutBundleOutcome> exportRecipeLutBundleFiles({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    String? recipeName,
    required FrbLutExportFormat format,
    required LutInputSpace inputSpace,
    required OutputColorSpace outputSpace,
    int dimension = S91LutAndSpectralBounds.defaultCubeDimension,
    int haldLevel = S91LutAndSpectralBounds.defaultHaldLevel,
    LutHeaderProfile headerProfile = LutHeaderProfile.standard,
    double? sdrHeadroomStops,
    bool runQa = true,
  }) async {
    final effectiveName = (recipeName != null && recipeName.trim().isNotEmpty)
        ? recipeName.trim()
        : recipe.name.trim();
    final safeTitle = effectiveName.isEmpty
        ? 'Filmic Look'
        : effectiveName.replaceAll('"', "'");
    final stem = _resolveFileStem(recipe, recipeName);
    final request = FrbLutExportRequest(
      recipe: recipe,
      stockId: stockId,
      title: safeTitle,
      fileStem: stem,
      format: format,
      inputSpace: inputSpace,
      outputSpace: outputSpace,
      dimension: dimension,
      haldLevel: haldLevel,
      headerProfile: headerProfile,
      sdrHeadroomStops: sdrHeadroomStops,
      runQa: runQa,
    );
    final result = await runNativeRustOffload(
      _buildExportLutBundleTask(request),
      interactive: false,
    );
    final payload = result.artifacts
        .map(
          (item) => (
            relativePath: item.relativePath,
            bytes: item.bytes,
          ),
        )
        .toList(growable: false);
    final primaryPath = await exportLutBundlePlatform(
      artifacts: payload,
      exportDir: locations.exportsDir,
    );
    return ExportedLutBundleOutcome(
      primaryPath: primaryPath,
      artifactRelativePaths: result.artifacts
          .map((item) => item.relativePath)
          .toList(growable: false),
      summary: result.summary,
      qa: result.qa,
    );
  }

  static String _resolveCubeFileName(FilmRecipe recipe, String? recipeName) {
    final effectiveName = (recipeName != null && recipeName.trim().isNotEmpty)
        ? recipeName.trim()
        : recipe.name.trim();
    final safeTitle = effectiveName.isEmpty
        ? 'Filmic Look'
        : effectiveName.replaceAll('"', "'");
    final filmicFileName = AppConstants.slugifyFilmicFilename(safeTitle);
    final stem = filmicFileName.endsWith(AppConstants.filmicFileExtension)
        ? filmicFileName.substring(
            0,
            filmicFileName.length - AppConstants.filmicFileExtension.length,
          )
        : filmicFileName;
    return '$stem.cube';
  }

  /// Exports a 33³ Adobe/Iridas `.cube` 3D LUT file (`${slug}.cube`) into
  /// [StorageLocations.exportsDir] mapping sRGB `[0, 1]^3` -> graded sRGB
  /// through [recipe] + [stockId] via Rust `exportSrgbRecipeCubeLut`.
  Future<String> exportSrgbRecipeCubeLutFile({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    String? recipeName,
    int dimension = S79GradingBounds.exportCubeLutDimension,
  }) async {
    final clampedDim = dimension.clamp(
      S79GradingBounds.minCubeLutDimension,
      S79GradingBounds.maxCubeLutDimension,
    );
    final cubeFileName = _resolveCubeFileName(recipe, recipeName);
    final cubeBytes = await runNativeRustOffload(
      _buildExportSrgbCubeLutTask(
        recipe: recipe,
        stockId: stockId,
        dimension: clampedDim,
      ),
      interactive: false,
    );
    return exportCubeLutPlatform(
      fileName: cubeFileName,
      cubeBytes: cubeBytes,
      exportDir: locations.exportsDir,
    );
  }

  /// Exports a 33³ Adobe/Iridas `.cube` 3D LUT file (`${slug}.cube`) into
  /// [StorageLocations.exportsDir] mapping ACEScct -> Rec.709 through [recipe] via Rust `exportAcesCctLookCubeLut` (S7b).
  Future<String> exportLookCubeLutFile({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    String? recipeName,
  }) async {
    final effectiveName = (recipeName != null && recipeName.trim().isNotEmpty)
        ? recipeName.trim()
        : recipe.name.trim();
    final safeTitle = effectiveName.isEmpty
        ? 'Filmic Look'
        : effectiveName.replaceAll('"', "'");
    final cubeFileName = _resolveCubeFileName(recipe, recipeName);
    final cubeBytes = await runNativeRustOffload(
      _buildExportCubeLutTask(
        recipe: recipe,
        stockId: stockId,
        title: safeTitle,
      ),
      interactive: false,
    );
    return exportCubeLutPlatform(
      fileName: cubeFileName,
      cubeBytes: cubeBytes,
      exportDir: locations.exportsDir,
    );
  }

  /// Copies a `.filmic` recipe document or `filmic://` deep link to the system clipboard.
  Future<void> copyTextToClipboard(String text) async {
    await Clipboard.setData(ClipboardData(text: text));
  }

  /// Reads plain text from the system clipboard, returning an empty string if unavailable.
  Future<String> readTextFromClipboard() async {
    try {
      final data = await Clipboard.getData(Clipboard.kTextPlain);
      return data?.text?.trim() ?? '';
    } on Object catch (error, stackTrace) {
      debugPrint(
        'FilmicRecipeIoService.readTextFromClipboard failed: $error\n$stackTrace',
      );
      return '';
    }
  }
}
