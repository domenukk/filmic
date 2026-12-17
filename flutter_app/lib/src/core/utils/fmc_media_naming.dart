import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

import '../../rust/api/capture.dart';
import '../../rust/capture/exif_xmp/timestamp.dart';
import '../../services/filmic_bridge_service.dart';

/// Canonical `FMC_` media filename formatter for Filmic Camera (`FMC_YYYYMMDD_HHMMSS`).
///
/// Delegates to Rust SSOT [`formatFmcCaptureStem`] using local civil time so
/// `FMC_YYYYMMDD_HHMMSS` filenames match DNG and JPEG/WebP `DateTimeOriginal`
/// to the exact second.
abstract final class FmcMediaNaming {
  static const String prefix = 'FMC';
  static const int _millisecondsPerMinute = 60000;

  static final RegExp _editSuffixPattern = RegExp(r'_edit\d+$');
  static final RegExp _renderSuffixPattern = RegExp(r'_r\d+$');
  static final RegExp _pathSeparatorPattern = RegExp(r'[\\/]');

  /// Strips internal stacked-render suffixes (e.g. `FRM-0053_r2` → `FRM-0053`)
  /// for user-facing Darkroom titles and trash lists while leaving storage IDs intact.
  static String formatDisplayId(String id) =>
      id.replaceFirst(_renderSuffixPattern, '');

  /// Extracts the trailing filename basename from a local or exported path.
  static String formatPathBasename(String path) {
    final trimmed = path.trim();
    if (trimmed.isEmpty) {
      return '';
    }
    final segments = trimmed
        .split(_pathSeparatorPattern)
        .where((segment) => segment.isNotEmpty)
        .toList(growable: false);
    return segments.isEmpty ? trimmed : segments.last;
  }

  /// Captures a single [CaptureTimestamp] (`unixEpochMs` + local UTC offset in
  /// minutes) at the exact moment the shutter fires.
  static CaptureTimestamp captureTimestampFrom(
    DateTime instant, {
    int? utcOffsetMinutes,
  }) =>
      CaptureTimestamp(
        unixEpochMs: PlatformInt64Util.from(instant.millisecondsSinceEpoch),
        utcOffsetMinutes: utcOffsetMinutes ?? instant.timeZoneOffset.inMinutes,
      );

  /// Formats [timestamp] via Rust SSOT [`formatFmcCaptureStem`], appending
  /// `_NN` (`subsecSeq > 1`) for same-second bursts and `_editN` (`editRevision > 0`)
  /// for explicit edited copies.
  static String formatFromTimestamp(
    CaptureTimestamp timestamp, {
    int subsecSeq = 1,
    int editRevision = 0,
  }) {
    final safeSeq = subsecSeq < 1 ? 1 : subsecSeq;
    final String baseStem;
    if (FilmicBridgeService.isInitialized) {
      baseStem = formatFmcCaptureStem(timestamp: timestamp, sequence: safeSeq);
    } else {
      final civil = DateTime.fromMillisecondsSinceEpoch(
        timestamp.unixEpochMs.toInt() +
            timestamp.utcOffsetMinutes * _millisecondsPerMinute,
        isUtc: true,
      );
      final y = civil.year.toString().padLeft(4, '0');
      final m = civil.month.toString().padLeft(2, '0');
      final d = civil.day.toString().padLeft(2, '0');
      final hh = civil.hour.toString().padLeft(2, '0');
      final mm = civil.minute.toString().padLeft(2, '0');
      final ss = civil.second.toString().padLeft(2, '0');
      final seqPart =
          safeSeq > 1 ? '_${safeSeq.toString().padLeft(2, '0')}' : '';
      baseStem = '${prefix}_$y$m${d}_$hh$mm$ss$seqPart';
    }
    final editPart = editRevision > 0 ? '_edit$editRevision' : '';
    return '$baseStem$editPart';
  }

  /// Formats [capturedAt] into `FMC_YYYYMMDD_HHMMSS` using [capturedAt]'s
  /// civil timezone offset (or [utcOffsetMinutes] when explicitly provided),
  /// appending `_02` (`subsecSeq > 1`) for same-second bursts and `_edit1`
  /// (`editRevision > 0`) for explicit edited copies.
  static String formatBasename(
    DateTime capturedAt, {
    int subsecSeq = 1,
    int editRevision = 0,
    int? utcOffsetMinutes,
  }) =>
      formatFromTimestamp(
        captureTimestampFrom(capturedAt, utcOffsetMinutes: utcOffsetMinutes),
        subsecSeq: subsecSeq,
        editRevision: editRevision,
      );

  /// Picks the next non-colliding `FMC_YYYYMMDD_HHMMSS` (or `_02`, `_03`, ...)
  /// basename for [capturedAt] given [existingBasenames] already in the roll.
  static String nextUniqueBasename(
    DateTime capturedAt,
    Iterable<String?> existingBasenames, {
    int? utcOffsetMinutes,
  }) =>
      nextUniqueBasenameFromTimestamp(
        captureTimestampFrom(capturedAt, utcOffsetMinutes: utcOffsetMinutes),
        existingBasenames,
      );

  /// Picks the next non-colliding `FMC_YYYYMMDD_HHMMSS` (or `_02`, `_03`, ...)
  /// basename for [timestamp] given [existingBasenames] already in the roll.
  static String nextUniqueBasenameFromTimestamp(
    CaptureTimestamp timestamp,
    Iterable<String?> existingBasenames,
  ) {
    final used = <String>{
      for (final name in existingBasenames)
        if (name != null && name.isNotEmpty) name,
    };
    var seq = 1;
    while (true) {
      final candidate = formatFromTimestamp(timestamp, subsecSeq: seq);
      if (!used.contains(candidate)) {
        return candidate;
      }
      seq += 1;
    }
  }

  /// Picks the next explicit copy stem (`FMC_YYYYMMDD_HHMMSS_edit1`, `_edit2`, ...).
  static String nextEditCopyBasename(
    String baseStem,
    Iterable<String?> existingBasenames,
  ) {
    final cleanStem = baseStem.replaceFirst(_editSuffixPattern, '');
    final used = <String>{
      for (final name in existingBasenames)
        if (name != null && name.isNotEmpty) name,
    };
    var rev = 1;
    while (true) {
      final candidate = '${cleanStem}_edit$rev';
      if (!used.contains(candidate)) {
        return candidate;
      }
      rev += 1;
    }
  }
}
