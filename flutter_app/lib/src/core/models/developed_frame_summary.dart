import 'dart:typed_data';

import '../../rust/api.dart';
import '../../rust/scopes.dart';

/// What the Darkroom keeps in memory for one roll frame: dimensions, the
/// graded preview, scopes, develop facts, and file sizes.
///
/// Full-resolution files (DNG negative, developed JPEG) and the ungraded
/// preview stay in roll storage and are loaded on demand through
/// `CaptureRollStore`, so a long roll never holds its negatives in memory.
final class DevelopedFrameSummary {
  const DevelopedFrameSummary({
    required this.width,
    required this.height,
    required this.previewBmpBytes,
    required this.scopes,
    required this.executionBackend,
    required this.processingTimeMs,
    required this.developedSizeBytes,
    required this.negativeSizeBytes,
  });

  /// Summary of a freshly developed frame; the full buffers of [developed]
  /// are not retained.
  factory DevelopedFrameSummary.of(DevelopedPhotoResult developed) {
    final negative = developed.dngBytes;
    return DevelopedFrameSummary(
      width: developed.width,
      height: developed.height,
      previewBmpBytes: developed.previewBmpBytes,
      scopes: developed.scopes,
      executionBackend: developed.executionBackend,
      processingTimeMs: developed.processingTimeMs,
      developedSizeBytes: developed.jpegBytes.length,
      negativeSizeBytes:
          negative == null || negative.isEmpty ? null : negative.length,
    );
  }

  final int width;
  final int height;

  /// Graded preview (the Darkroom canvas and roll thumbnails).
  final Uint8List previewBmpBytes;
  final FrameScopes scopes;
  final String executionBackend;
  final double processingTimeMs;

  /// Byte size of the developed JPEG in roll storage.
  final int developedSizeBytes;

  /// Byte size of the DNG negative; `null` when the frame has none.
  final int? negativeSizeBytes;

  /// Whether the frame was developed from a RAW negative kept in storage.
  bool get hasNegative => negativeSizeBytes != null;
}
