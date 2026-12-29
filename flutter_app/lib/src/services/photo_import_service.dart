import 'package:file_picker/file_picker.dart';
import 'package:flutter/foundation.dart';

import '../core/constants/string_constants.dart';
import '../core/utils/error_sanitizer.dart';
import 'filmic_recipe_io_service.dart';

/// Selected binary file payload returned by [PhotoImportService].
@immutable
final class PickedFilePayload {
  const PickedFilePayload({required this.bytes, required this.name});

  final Uint8List bytes;
  final String name;
}

/// Selected photo, RAW, or video media item returned by [PhotoImportService].
@immutable
final class PickedMediaPayload {
  const PickedMediaPayload({
    required this.name,
    this.bytes,
    this.path,
  });

  final Uint8List? bytes;
  final String? path;
  final String name;
}

/// Typed outcome of prompting the system/browser file picker.
sealed class MediaPickResult<T> {
  const MediaPickResult();
}

/// The user selected a readable file or media item.
final class MediaPickSelected<T> extends MediaPickResult<T> {
  const MediaPickSelected(this.value);

  final T value;
}

/// The user dismissed the file picker without choosing an item.
final class MediaPickCancelled<T> extends MediaPickResult<T> {
  const MediaPickCancelled();
}

/// The picker failed or returned an unreadable or unsupported selection.
final class MediaPickFailed<T> extends MediaPickResult<T> {
  const MediaPickFailed(this.reason);

  final String reason;
}

/// Service for prompting the native system file picker to select RAW and image files.
class PhotoImportService {
  const PhotoImportService();

  static const Set<String> rawExtensions = <String>{
    'dng',
    'raw',
    'cr2',
    'cr3',
    'crw',
    'nef',
    'nrw',
    'arw',
    'srf',
    'sr2',
    'orf',
    'rw2',
    'pef',
    'raf',
    'srw',
    'erf',
    '3fr',
    'iiq',
    'kdc',
    'mef',
    'mos',
    'mrw',
    'dcr',
  };

  static const List<String> _nonRawImageExtensions = <String>[
    'jpg',
    'jpeg',
    'jxl',
    'png',
    'bmp',
    'tif',
    'tiff',
    'webp',
  ];

  /// Image and RAW extensions supported for embedded XMP Film Sim recipe import.
  static const List<String> photoXmpRecipeExtensions = <String>[
    'jpg',
    'jpeg',
    'png',
    'jxl',
    'webp',
    'dng',
    'tif',
    'tiff',
  ];

  /// Video container extensions supported for external clip import.
  static const Set<String> videoExtensions = <String>{
    'mp4',
    'mov',
    'm4v',
    'webm',
  };

  static final List<String> supportedExtensions =
      List<String>.unmodifiable(<String>[
    ...rawExtensions,
    ..._nonRawImageExtensions,
  ]);

  /// Combined photo, RAW, and video extensions for the unified Darkroom import picker.
  static final List<String> supportedMediaExtensions =
      List<String>.unmodifiable(<String>[
    ...supportedExtensions,
    ...videoExtensions,
  ]);

  /// Returns `true` when [fileName] has a supported external video extension.
  static bool isVideoFileName(String fileName) {
    final dot = fileName.lastIndexOf('.');
    if (dot < 0 || dot + 1 >= fileName.length) {
      return false;
    }
    return videoExtensions.contains(fileName.substring(dot + 1).toLowerCase());
  }

  /// Returns `true` when [fileName] has a camera RAW / DNG extension decoded via `rawloader`.
  static bool isRawFileName(String fileName) {
    final dot = fileName.lastIndexOf('.');
    if (dot < 0 || dot + 1 >= fileName.length) {
      return false;
    }
    return rawExtensions.contains(fileName.substring(dot + 1).toLowerCase());
  }

  /// Returns `true` when [fileName] has a camera RAW extension OR [bytes] carries a
  /// camera RAW container header detected by Rust (`inspectEncodedImageHeader`).
  static bool isRawPhoto({
    required String fileName,
    required Uint8List bytes,
  }) =>
      isRawFileName(fileName) ||
      FilmicRecipeIoService.isRawContainerBytes(bytes);

  /// Prompts the system/browser file picker for [allowedExtensions] and returns
  /// a typed [MediaPickResult] distinguishing selection, cancellation, and failure.
  Future<MediaPickResult<PickedFilePayload>> pickFileWithExtensionsResult({
    required List<String> allowedExtensions,
    FilmicRecipeIoService? recipeIo,
  }) async {
    try {
      final file = await FilePicker.pickFile(
        type: FileType.custom,
        allowedExtensions: allowedExtensions,
      );
      if (file == null) {
        return const MediaPickCancelled<PickedFilePayload>();
      }
      var bytes = await file.readAsBytes();
      final nativePath = !kIsWeb ? file.path?.trim() : null;
      if (bytes.isEmpty &&
          recipeIo != null &&
          nativePath != null &&
          nativePath.isNotEmpty) {
        bytes = recipeIo.readBinaryFile(nativePath);
      }
      if (bytes.isNotEmpty) {
        return MediaPickSelected<PickedFilePayload>(
          PickedFilePayload(bytes: bytes, name: file.name),
        );
      }
      return const MediaPickFailed<PickedFilePayload>(
        StringConstants.importFileEmptyError,
      );
    } on Object catch (err) {
      debugPrint('PhotoImportService.pickFileWithExtensions error: $err');
      return MediaPickFailed<PickedFilePayload>(
        FilmicErrorSanitizer.sanitize(err),
      );
    }
  }

  /// Prompts the system/browser file picker for [allowedExtensions] and returns `(bytes, name)`.
  Future<({Uint8List bytes, String name})?> pickFileWithExtensions({
    required List<String> allowedExtensions,
    FilmicRecipeIoService? recipeIo,
  }) async {
    final result = await pickFileWithExtensionsResult(
      allowedExtensions: allowedExtensions,
      recipeIo: recipeIo,
    );
    return switch (result) {
      MediaPickSelected<PickedFilePayload>(:final value) => (
          bytes: value.bytes,
          name: value.name,
        ),
      MediaPickCancelled<PickedFilePayload>() ||
      MediaPickFailed<PickedFilePayload>() =>
        null,
    };
  }

  /// Prompts the system file picker and returns the selected photo/RAW file's bytes and filename.
  Future<({Uint8List bytes, String name})?> pickPhoto({
    FilmicRecipeIoService? recipeIo,
  }) =>
      pickFileWithExtensions(
        allowedExtensions: supportedExtensions,
        recipeIo: recipeIo,
      );

  /// Prompts the unified media picker (RAW, photos, and `.mp4`/`.mov`/`.m4v` videos)
  /// and returns a typed [MediaPickResult] distinguishing selection, cancellation,
  /// and failure. On native I/O hosts, video selections must provide a non-empty
  /// filesystem `path` so multi-hundred-MB clips are never read into RAM.
  Future<MediaPickResult<PickedMediaPayload>> pickMediaResult({
    FilmicRecipeIoService? recipeIo,
  }) async {
    try {
      final file = await FilePicker.pickFile(
        type: FileType.custom,
        allowedExtensions: supportedMediaExtensions,
      );
      if (file == null) {
        return const MediaPickCancelled<PickedMediaPayload>();
      }
      final nativePath = !kIsWeb ? file.path?.trim() : null;
      if (isVideoFileName(file.name) && !kIsWeb) {
        if (nativePath == null || nativePath.isEmpty) {
          return const MediaPickFailed<PickedMediaPayload>(
            StringConstants.importVideoMissingPathError,
          );
        }
        return MediaPickSelected<PickedMediaPayload>(
          PickedMediaPayload(path: nativePath, name: file.name),
        );
      }
      var bytes = await file.readAsBytes();
      if (bytes.isEmpty &&
          recipeIo != null &&
          nativePath != null &&
          nativePath.isNotEmpty) {
        bytes = recipeIo.readBinaryFile(nativePath);
      }
      if (bytes.isNotEmpty) {
        return MediaPickSelected<PickedMediaPayload>(
          PickedMediaPayload(bytes: bytes, path: nativePath, name: file.name),
        );
      }
      return const MediaPickFailed<PickedMediaPayload>(
        StringConstants.importFileEmptyError,
      );
    } on Object catch (err) {
      debugPrint('PhotoImportService.pickMedia error: $err');
      return MediaPickFailed<PickedMediaPayload>(
        FilmicErrorSanitizer.sanitize(err),
      );
    }
  }

  /// Prompts the unified media picker (RAW, photos, and `.mp4`/`.mov`/`.m4v` videos).
  /// On native I/O hosts, video selections return `path` without loading multi-hundred-MB
  /// clips into RAM; photos/RAWs (and Web files) return `bytes`.
  Future<({Uint8List? bytes, String? path, String name})?> pickMedia({
    FilmicRecipeIoService? recipeIo,
  }) async {
    final result = await pickMediaResult(recipeIo: recipeIo);
    return switch (result) {
      MediaPickSelected<PickedMediaPayload>(:final value) => (
          bytes: value.bytes,
          path: value.path,
          name: value.name,
        ),
      MediaPickCancelled<PickedMediaPayload>() ||
      MediaPickFailed<PickedMediaPayload>() =>
        null,
    };
  }
}
