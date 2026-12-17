import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'photo_import_service.dart';

typedef FileDropCallback = void Function(Uint8List bytes, String fileName);
typedef FileDropPathCallback = Future<bool> Function(
  String filePath,
  String fileName,
);

const String _externalImportChannelName = 'co.dmnk.filmic/external_import';
const String _methodConsumePendingImports = 'consumePendingImports';
const String _methodOnExternalFilesOpened = 'onExternalFilesOpened';
const String _keyPath = 'path';
const String _keyFileName = 'fileName';

const MethodChannel _externalImportChannel =
    MethodChannel(_externalImportChannelName);

/// Listens for external RAW (`.dng`) and photo files opened via OS "Open With"
/// or "Share to Filmic" intents on native platforms (`Android`, `iOS`, `macOS`).
VoidCallback registerFileDropListener(
  FileDropCallback onFileDropped, {
  FileDropPathCallback? onVideoFilePathDropped,
}) {
  final isFlutterTest = Platform.environment.containsKey('FLUTTER_TEST');
  if (isFlutterTest ||
      !(Platform.isAndroid || Platform.isIOS || Platform.isMacOS)) {
    return () {};
  }

  var disposed = false;

  Future<void> ingestPayloads(Object? rawPayloads) async {
    if (disposed || rawPayloads is! List<Object?>) {
      return;
    }
    for (final entry in rawPayloads) {
      if (disposed || entry is! Map<Object?, Object?>) {
        continue;
      }
      final rawPath = entry[_keyPath];
      final rawName = entry[_keyFileName];
      if (rawPath is! String || rawPath.isEmpty) {
        continue;
      }
      final file = File(rawPath);
      try {
        if (!await file.exists()) {
          continue;
        }
        final fileName = (rawName is String && rawName.trim().isNotEmpty)
            ? rawName.trim()
            : file.uri.pathSegments.last;
        if (onVideoFilePathDropped != null &&
            PhotoImportService.isVideoFileName(fileName) &&
            !disposed) {
          final accepted = await onVideoFilePathDropped(rawPath, fileName);
          if (!accepted) {
            debugPrint(
              'file_drop_service_io: video import skipped for $fileName',
            );
          }
          continue;
        }
        final bytes = await file.readAsBytes();
        if (bytes.isNotEmpty && !disposed) {
          onFileDropped(bytes, fileName);
        }
      } on Object catch (err) {
        debugPrint(
          'file_drop_service_io: failed reading imported file $rawPath: $err',
        );
      } finally {
        if (rawPath.contains('/incoming_imports/')) {
          try {
            await file.delete();
          } on Object catch (err) {
            debugPrint(
              'file_drop_service_io: cleanup skipped for $rawPath: $err',
            );
          }
        }
      }
    }
  }

  _externalImportChannel.setMethodCallHandler((call) async {
    if (call.method == _methodOnExternalFilesOpened) {
      await ingestPayloads(call.arguments);
    }
    return null;
  });

  unawaited(() async {
    try {
      final pending = await _externalImportChannel.invokeMethod<List<Object?>>(
        _methodConsumePendingImports,
      );
      await ingestPayloads(pending);
    } on MissingPluginException catch (err) {
      debugPrint(
        'file_drop_service_io: external import channel unavailable: $err',
      );
    } on Object catch (err) {
      debugPrint(
        'file_drop_service_io: consumePendingImports error: $err',
      );
    }
  }());

  return () {
    disposed = true;
    _externalImportChannel.setMethodCallHandler(null);
  };
}
