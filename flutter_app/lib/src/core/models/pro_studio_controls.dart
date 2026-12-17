import 'dart:math' as math;

import 'package:flutter/foundation.dart' show immutable;

import '../../rust/presets.dart';
import '../../rust/recipe.dart';

/// Supported cinema & broadcast video frame rates for capability-gated pro video controls.
enum ProVideoFrameRate {
  fps24(fps: 24, code: '24p', label: '24 fps'),
  fps25(fps: 25, code: '25p', label: '25 fps'),
  fps30(fps: 30, code: '30p', label: '30 fps'),
  fps60(fps: 60, code: '60p', label: '60 fps');

  const ProVideoFrameRate({
    required this.fps,
    required this.code,
    required this.label,
  });

  final int fps;
  final String code;
  final String label;

  static ProVideoFrameRate? fromNameOrNull(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return null;
    }
    for (final v in values) {
      if (v.name == raw) {
        return v;
      }
    }
    return null;
  }
}

/// Rotary cinema shutter-angle lock (`shutter = angle / (360 * fps)`).
enum ProVideoShutterAngle {
  off(degrees: 0, code: 'AUTO', label: 'Auto'),
  deg90(degrees: 90, code: '90°', label: '90°'),
  deg180(degrees: 180, code: '180°', label: '180°'),
  deg270(degrees: 270, code: '270°', label: '270°'),
  deg360(degrees: 360, code: '360°', label: '360°');

  const ProVideoShutterAngle({
    required this.degrees,
    required this.code,
    required this.label,
  });

  static const double _fullCircleDegrees = 360.0;

  final int degrees;
  final String code;
  final String label;

  bool get isLocked => degrees > 0;

  /// Returns the locked exposure duration in seconds for [fps], or `null` when unlocked.
  double? shutterSpeedSecondsFor(int fps) {
    if (degrees <= 0 || fps <= 0) {
      return null;
    }
    return degrees / (_fullCircleDegrees * fps);
  }

  static ProVideoShutterAngle? fromNameOrNull(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return null;
    }
    for (final v in values) {
      if (v.name == raw) {
        return v;
      }
    }
    return null;
  }
}

/// Optical / electronic video stabilization preference (capability-gated on live hardware).
enum VideoStabilizationMode {
  off(code: 'OFF', label: 'Off'),
  optical(code: 'OIS', label: 'OIS'),
  electronic(code: 'EIS', label: 'EIS');

  const VideoStabilizationMode({required this.code, required this.label});

  final String code;
  final String label;

  static VideoStabilizationMode? fromNameOrNull(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return null;
    }
    for (final v in values) {
      if (v.name == raw) {
        return v;
      }
    }
    return null;
  }
}

/// Microphone input signal conditioning mode (`UNPROCESSED` bypasses OS AGC/NS when supported).
enum ProAudioInputMode {
  standard(code: 'STD', label: 'Standard'),
  unprocessed(code: 'RAW', label: 'Unprocessed');

  const ProAudioInputMode({required this.code, required this.label});

  final String code;
  final String label;

  static ProAudioInputMode? fromNameOrNull(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return null;
    }
    for (final v in values) {
      if (v.name == raw) {
        return v;
      }
    }
    return null;
  }
}

/// Real-time audio level telemetry for the fixed-width tabular dBFS VU meter.
@immutable
final class LiveAudioLevelTelemetry {
  const LiveAudioLevelTelemetry({
    this.rmsDbfs = minDisplayDbfs,
    this.peakDbfs = minDisplayDbfs,
    this.isClipping = false,
  });

  static const double minDisplayDbfs = -60.0;
  static const double maxDisplayDbfs = 0.0;
  static const double clipThresholdDbfs = -1.0;
  static const double warnThresholdDbfs = -12.0;

  static const LiveAudioLevelTelemetry silent = LiveAudioLevelTelemetry();

  final double rmsDbfs;
  final double peakDbfs;
  final bool isClipping;

  /// Normalized `[0.0, 1.0]` bar fill fraction across `[-60, 0] dBFS`.
  double get normalizedRms =>
      ((rmsDbfs - minDisplayDbfs) / (maxDisplayDbfs - minDisplayDbfs))
          .clamp(0.0, 1.0);

  /// Normalized `[0.0, 1.0]` peak-hold marker fraction across `[-60, 0] dBFS`.
  double get normalizedPeak =>
      ((peakDbfs - minDisplayDbfs) / (maxDisplayDbfs - minDisplayDbfs))
          .clamp(0.0, 1.0);

  /// Fixed-width `-XX dB` readout for tabular figures (`FontFeature.tabularFigures()`).
  String formatCompactDbfs() {
    final clamped = peakDbfs.clamp(minDisplayDbfs, maxDisplayDbfs).round();
    if (clamped >= 0) {
      return ' 0 dB';
    }
    return '${clamped.toString().padLeft(3)} dB';
  }

  /// Derives a clean dBFS telemetry snapshot from a normalized linear amplitude in `[0.0, 1.0]`.
  static LiveAudioLevelTelemetry fromLinearAmplitude({
    required double rmsLinear,
    required double peakLinear,
  }) {
    final rmsDb = rmsLinear <= 1e-4
        ? minDisplayDbfs
        : (20.0 * math.log(rmsLinear) / math.ln10)
            .clamp(minDisplayDbfs, maxDisplayDbfs);
    final peakDb = peakLinear <= 1e-4
        ? minDisplayDbfs
        : (20.0 * math.log(peakLinear) / math.ln10)
            .clamp(minDisplayDbfs, maxDisplayDbfs);
    return LiveAudioLevelTelemetry(
      rmsDbfs: rmsDb,
      peakDbfs: peakDb,
      isClipping: peakDb >= clipThresholdDbfs,
    );
  }

  @override
  bool operator ==(Object other) =>
      other is LiveAudioLevelTelemetry &&
      rmsDbfs == other.rmsDbfs &&
      peakDbfs == other.peakDbfs &&
      isClipping == other.isClipping;

  @override
  int get hashCode => Object.hash(rmsDbfs, peakDbfs, isClipping);
}

/// Snapshot of a Darkroom photo's Film Simulation look held on the studio clipboard
/// for 1-tap single or batch paste across roll captures.
@immutable
final class CopiedDarkroomLook {
  const CopiedDarkroomLook({
    required this.recipe,
    required this.stockId,
    required this.label,
    this.savedCubeLutId,
    this.customLutMixStrength,
  });

  final FilmRecipe recipe;
  final FilmStockId stockId;
  final String label;
  final String? savedCubeLutId;
  final double? customLutMixStrength;

  @override
  bool operator ==(Object other) =>
      other is CopiedDarkroomLook &&
      recipe == other.recipe &&
      stockId == other.stockId &&
      label == other.label &&
      savedCubeLutId == other.savedCubeLutId &&
      customLutMixStrength == other.customLutMixStrength;

  @override
  int get hashCode => Object.hash(
        recipe,
        stockId,
        label,
        savedCubeLutId,
        customLutMixStrength,
      );
}

/// Scoped snapshot of an active (or cleared) custom `.cube` 3D LUT session,
/// isolating live-camera LUT state from per-photo/video Darkroom Film Lab edits
/// and tracking LUT changes across undo/redo history.
@immutable
final class CustomLutSessionSnapshot {
  const CustomLutSessionSnapshot({
    this.rawText,
    this.summary,
    this.activeSavedCubeLutId,
    this.mixStrength = ProStudioPreferences.defaultCustomLutMixStrength,
  });

  /// Canonical empty snapshot representing the stock's built-in LUT.
  static const CustomLutSessionSnapshot none = CustomLutSessionSnapshot();

  final String? rawText;
  final CustomLutSummary? summary;
  final String? activeSavedCubeLutId;
  final double mixStrength;

  /// True when a custom `.cube` LUT is active in this snapshot.
  bool get hasActiveLut =>
      (rawText != null && rawText!.trim().isNotEmpty) ||
      (activeSavedCubeLutId != null &&
          activeSavedCubeLutId!.trim().isNotEmpty) ||
      (summary != null && summary!.latticePoints > 0);

  CustomLutSessionSnapshot copyWith({
    String? rawText,
    bool clearRawText = false,
    CustomLutSummary? summary,
    bool clearSummary = false,
    String? activeSavedCubeLutId,
    bool clearActiveSavedCubeLutId = false,
    double? mixStrength,
  }) =>
      CustomLutSessionSnapshot(
        rawText: clearRawText ? null : (rawText ?? this.rawText),
        summary: clearSummary ? null : (summary ?? this.summary),
        activeSavedCubeLutId: clearActiveSavedCubeLutId
            ? null
            : (activeSavedCubeLutId ?? this.activeSavedCubeLutId),
        mixStrength: (mixStrength ?? this.mixStrength).clamp(
          ProStudioPreferences.minCustomLutMixStrength,
          ProStudioPreferences.maxCustomLutMixStrength,
        ),
      );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is CustomLutSessionSnapshot &&
          rawText == other.rawText &&
          summary == other.summary &&
          activeSavedCubeLutId == other.activeSavedCubeLutId &&
          mixStrength == other.mixStrength;

  @override
  int get hashCode =>
      Object.hash(rawText, summary, activeSavedCubeLutId, mixStrength);
}

/// Persisted custom `.cube` 3D LUT entry in the Film Lab LUT library shelf.
@immutable
final class SavedCubeLutEntry {
  const SavedCubeLutEntry({
    required this.id,
    required this.title,
    required this.dimension,
    required this.filePath,
    required this.savedAtEpochMs,
  });

  final String id;
  final String title;
  final int dimension;
  final String filePath;
  final int savedAtEpochMs;

  /// Human-readable title without a trailing `NxNxN` lattice size suffix.
  String get displayTitle {
    final trimmed = title.trim();
    final token = '${dimension}x${dimension}x$dimension';
    if (!trimmed.endsWith(token)) {
      return trimmed;
    }
    final stripped =
        trimmed.substring(0, trimmed.length - token.length).trimRight();
    return stripped.isEmpty ? trimmed : stripped;
  }

  @override
  bool operator ==(Object other) =>
      other is SavedCubeLutEntry &&
      id == other.id &&
      title == other.title &&
      dimension == other.dimension &&
      filePath == other.filePath &&
      savedAtEpochMs == other.savedAtEpochMs;

  @override
  int get hashCode =>
      Object.hash(id, title, dimension, filePath, savedAtEpochMs);
}

/// Metadata privacy policy applied when sharing photos, RAW DNGs, or video clips.
enum ShareMetadataPolicy {
  keepAll(label: 'Keep All'),
  stripLocationOnly(label: 'No GPS'),
  stripAll(label: 'Strip All');

  const ShareMetadataPolicy({required this.label});

  /// Crisp 1-2 word Settings label.
  final String label;

  /// Whether sharing removes at least GPS location tags.
  bool get stripsLocation => this != ShareMetadataPolicy.keepAll;

  /// Whether sharing strips all non-allowlisted EXIF/XMP/timestamp/serial metadata.
  bool get stripsAllMetadata => this == ShareMetadataPolicy.stripAll;

  static ShareMetadataPolicy? fromNameOrNull(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return null;
    }
    for (final value in values) {
      if (value.name == raw) {
        return value;
      }
    }
    return null;
  }

  /// Decodes canonical `shareMetadataPolicy`, migrating legacy `stripMetadataOnShare` bool on read.
  static ShareMetadataPolicy? fromPersistedJson({
    required Object? rawPolicy,
    required Object? legacyStripAllBool,
  }) {
    final parsed = fromNameOrNull(rawPolicy);
    if (parsed != null) {
      return parsed;
    }
    if (legacyStripAllBool is bool) {
      return legacyStripAllBool
          ? ShareMetadataPolicy.stripAll
          : ShareMetadataPolicy.keepAll;
    }
    return null;
  }
}

/// Bundled pro-studio preferences persisted in `studio_settings.json` and tracked
/// cleanly across workspace selectors.
@immutable
final class ProStudioPreferences {
  const ProStudioPreferences({
    this.shareMetadataPolicy = ShareMetadataPolicy.keepAll,
    this.hapticsEnabled = defaultHapticsEnabled,
    this.proVideoFrameRate = ProVideoFrameRate.fps30,
    this.proVideoShutterAngle = ProVideoShutterAngle.off,
    this.videoStabilizationMode = VideoStabilizationMode.optical,
    this.proAudioInputMode = ProAudioInputMode.standard,
    this.customLutMixStrength = defaultCustomLutMixStrength,
  });

  static const bool defaultHapticsEnabled = true;
  static const double minCustomLutMixStrength = 0.0;
  static const double maxCustomLutMixStrength = 1.0;
  static const double defaultCustomLutMixStrength = 1.0;

  final ShareMetadataPolicy shareMetadataPolicy;
  final bool hapticsEnabled;
  final ProVideoFrameRate proVideoFrameRate;
  final ProVideoShutterAngle proVideoShutterAngle;
  final VideoStabilizationMode videoStabilizationMode;
  final ProAudioInputMode proAudioInputMode;
  final double customLutMixStrength;

  /// Convenience predicate for full-metadata-strip checks.
  bool get stripMetadataOnShare =>
      shareMetadataPolicy == ShareMetadataPolicy.stripAll;

  ProStudioPreferences copyWith({
    ShareMetadataPolicy? shareMetadataPolicy,
    bool? hapticsEnabled,
    ProVideoFrameRate? proVideoFrameRate,
    ProVideoShutterAngle? proVideoShutterAngle,
    VideoStabilizationMode? videoStabilizationMode,
    ProAudioInputMode? proAudioInputMode,
    double? customLutMixStrength,
  }) =>
      ProStudioPreferences(
        shareMetadataPolicy: shareMetadataPolicy ?? this.shareMetadataPolicy,
        hapticsEnabled: hapticsEnabled ?? this.hapticsEnabled,
        proVideoFrameRate: proVideoFrameRate ?? this.proVideoFrameRate,
        proVideoShutterAngle: proVideoShutterAngle ?? this.proVideoShutterAngle,
        videoStabilizationMode:
            videoStabilizationMode ?? this.videoStabilizationMode,
        proAudioInputMode: proAudioInputMode ?? this.proAudioInputMode,
        customLutMixStrength:
            (customLutMixStrength ?? this.customLutMixStrength)
                .clamp(minCustomLutMixStrength, maxCustomLutMixStrength),
      );

  @override
  bool operator ==(Object other) =>
      other is ProStudioPreferences &&
      shareMetadataPolicy == other.shareMetadataPolicy &&
      hapticsEnabled == other.hapticsEnabled &&
      proVideoFrameRate == other.proVideoFrameRate &&
      proVideoShutterAngle == other.proVideoShutterAngle &&
      videoStabilizationMode == other.videoStabilizationMode &&
      proAudioInputMode == other.proAudioInputMode &&
      customLutMixStrength == other.customLutMixStrength;

  @override
  int get hashCode => Object.hash(
        shareMetadataPolicy,
        hapticsEnabled,
        proVideoFrameRate,
        proVideoShutterAngle,
        videoStabilizationMode,
        proAudioInputMode,
        customLutMixStrength,
      );
}
