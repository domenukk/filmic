import 'dart:async';
import 'dart:js_interop';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import 'photo_import_service.dart';

typedef FileDropCallback = void Function(Uint8List bytes, String fileName);
typedef FileDropPathCallback = Future<bool> Function(
  String filePath,
  String fileName,
);

const String _dragOverEffectCopy = 'copy';
const String _eventDragOver = 'dragover';
const String _eventDrop = 'drop';

/// Registers a global drag-and-drop listener on the browser document window so
/// users can drag and drop RAW, image, recipe, LUT, or video files directly
/// into the web tab. Video files are exposed as zero-copy `blob:` URLs via
/// [onVideoFilePathDropped] to avoid buffering huge clips into RAM twice.
VoidCallback registerFileDropListener(
  FileDropCallback onFileDropped, {
  FileDropPathCallback? onVideoFilePathDropped,
}) {
  final dragOverListener = ((web.DragEvent event) {
    event.preventDefault();
    final dataTransfer = event.dataTransfer;
    if (dataTransfer != null) {
      dataTransfer.dropEffect = _dragOverEffectCopy;
    }
  }).toJS;

  final dropListener = ((web.DragEvent event) {
    event.preventDefault();
    final dataTransfer = event.dataTransfer;
    if (dataTransfer == null) {
      return;
    }
    final files = dataTransfer.files;
    final count = files.length;
    if (count == 0) {
      return;
    }
    final droppedFiles = <web.File>[
      for (var i = 0; i < count; i++)
        if (files.item(i) case final web.File file) file,
    ];
    if (droppedFiles.isEmpty) {
      return;
    }
    unawaited(() async {
      for (final file in droppedFiles) {
        String? createdBlobUrl;
        try {
          if (onVideoFilePathDropped != null &&
              PhotoImportService.isVideoFileName(file.name)) {
            final blobUrl = web.URL.createObjectURL(file);
            createdBlobUrl = blobUrl;
            final accepted = await onVideoFilePathDropped(blobUrl, file.name);
            if (!accepted) {
              web.URL.revokeObjectURL(blobUrl);
            }
            continue;
          }
          final jsBuffer = await file.arrayBuffer().toDart;
          final bytes = jsBuffer.toDart.asUint8List();
          onFileDropped(bytes, file.name);
        } on Object catch (err) {
          if (createdBlobUrl != null) {
            web.URL.revokeObjectURL(createdBlobUrl);
          }
          debugPrint('registerFileDropListener drop read error: $err');
        }
      }
    }());
  }).toJS;

  web.document.addEventListener(_eventDragOver, dragOverListener);
  web.document.addEventListener(_eventDrop, dropListener);
  return () {
    web.document.removeEventListener(_eventDragOver, dragOverListener);
    web.document.removeEventListener(_eventDrop, dropListener);
  };
}
