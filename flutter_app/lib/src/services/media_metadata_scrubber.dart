import 'package:flutter/foundation.dart' show Uint8List, debugPrint, kIsWeb;

import '../rust/api/capture/metadata_edit.dart' as rust_meta;
import '../rust/frb_generated.dart' show RustLib;

/// Thin, fail-closed Dart facade over `img-meta`'s strict-allowlist Rust
/// metadata scrubbers (`JPEG`, `PNG`, `WebP`, `JPEG XL`, `TIFF`/`DNG`, and
/// streaming `MP4`/`MOV`).
///
/// All scrubbing functions throw on malformed, truncated, or unsupported
/// containers so unscrubbed bytes are never silently shared.
abstract final class MediaMetadataScrubber {
  /// Default retention window before background cleanup deletes staged files.
  static const Duration stagedShareRetention = Duration(minutes: 5);

  /// Scrubs all non-allowlisted TIFF/EXIF/GPS/XMP/IPTC/MakerNote/DNGPrivateData
  /// tags and payloads from a Classic TIFF / Adobe DNG negative in Rust while
  /// keeping exact byte length and pixel/opcode offsets (fail-closed).
  static Uint8List scrubDngBytesForShare(Uint8List dngBytes) =>
      rust_meta.scrubDngMetadataForShare(dngBytes: dngBytes);

  /// Scrubs all non-allowlisted ISO-BMFF / QuickTime boxes and header
  /// timestamps in place in Rust while preserving chunk offsets (fail-closed).
  static Uint8List scrubMp4OrMovBytesForShare(Uint8List bytes) =>
      rust_meta.scrubVideoMetadataForShare(videoBytes: bytes);

  /// Copies [sourcePath] into the OS temporary `filmic_share_staging` directory
  /// and streams strict-allowlist ISO-BMFF / QuickTime scrubbing in Rust in
  /// `O(1)` memory without buffering `mdat` video frames (fail-closed: deletes
  /// any partial file and throws on failure).
  static Future<String> stageScrubbedVideoFileForShare({
    required String sourcePath,
    required String displayFileName,
  }) =>
      rust_meta.stageScrubbedVideoFileForShare(
        sourcePath: sourcePath,
        displayFileName: displayFileName,
      );

  /// Deletes a single staged share file if confined inside `filmic_share_staging`,
  /// logging any unexpected filesystem error.
  static void deleteStagedShareFileQuietly(String? stagedPath) {
    if (kIsWeb ||
        !RustLib.instance.initialized ||
        stagedPath == null ||
        stagedPath.trim().isEmpty) {
      return;
    }
    try {
      rust_meta.deleteStagedShareFile(stagedPath: stagedPath);
    } on Object catch (err, st) {
      debugPrint(
        'MediaMetadataScrubber: failed deleting staged file $stagedPath: $err\n$st',
      );
    }
  }

  /// Removes staged share files older than [maxAge] from `filmic_share_staging`,
  /// logging any unexpected directory or deletion error.
  static void sweepExpiredStagedShareFiles({
    Duration maxAge = stagedShareRetention,
  }) {
    if (kIsWeb || !RustLib.instance.initialized) {
      return;
    }
    try {
      final secs = maxAge.isNegative ? 0 : maxAge.inSeconds;
      rust_meta.sweepExpiredStagedShareFiles(maxAgeSeconds: BigInt.from(secs));
    } on Object catch (err, st) {
      debugPrint(
        'MediaMetadataScrubber: expired share staging sweep failed: $err\n$st',
      );
    }
  }
}
