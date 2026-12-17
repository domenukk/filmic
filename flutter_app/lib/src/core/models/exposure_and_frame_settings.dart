import '../../rust/api/framing_and_limits.dart';
import '../constants/string_constants.dart';
import 'camera_enums.dart' show CaptureMode;
import 'captured_frame_record.dart';

export '../../rust/api/framing_and_limits.dart'
    show
        AutoExposureLimits,
        AutoExposureReadoutInput,
        BoundedExposureResult,
        ExposureControlMode,
        PhotoFrameSpec,
        PhotoFrameStyle,
        StabilizedExposureReadout;

/// User-selectable maximum ISO ceiling for Auto-Exposure (`AE`).
enum MaxIsoPreset {
  off(isoValue: 0, label: 'Off'),
  iso200(isoValue: 200, label: '200'),
  iso400(isoValue: 400, label: '400'),
  iso800(isoValue: 800, label: '800'),
  iso1600(isoValue: 1600, label: '1600'),
  iso3200(isoValue: 3200, label: '3200'),
  iso6400(isoValue: 6400, label: '6400');

  const MaxIsoPreset({required this.isoValue, required this.label});

  final int isoValue;
  final String label;

  static MaxIsoPreset fromNameOrOff(String? name) {
    for (final preset in values) {
      if (preset.name == name) {
        return preset;
      }
    }
    return off;
  }
}

/// User-selectable minimum ISO floor for Auto-Exposure (`AE`).
enum MinIsoPreset {
  off(isoValue: 0, label: 'Off'),
  iso50(isoValue: 50, label: '50'),
  iso100(isoValue: 100, label: '100'),
  iso200(isoValue: 200, label: '200'),
  iso400(isoValue: 400, label: '400'),
  iso800(isoValue: 800, label: '800'),
  iso1600(isoValue: 1600, label: '1600');

  const MinIsoPreset({required this.isoValue, required this.label});

  final int isoValue;
  final String label;

  static MinIsoPreset fromNameOrOff(String? name) {
    for (final preset in values) {
      if (preset.name == name) {
        return preset;
      }
    }
    return off;
  }
}

/// User-selectable minimum shutter speed (slowest allowed shutter timing before
/// Auto-Exposure boosts ISO) including the classic `1/f` focal-length rule.
enum MinShutterPreset {
  off(seconds: 0.0, isReciprocalFocal: false, label: 'Off'),
  reciprocalFocal(seconds: 0.0, isReciprocalFocal: true, label: '1/f'),
  s1_4(seconds: 1.0 / 4.0, isReciprocalFocal: false, label: '1/4'),
  s1_8(seconds: 1.0 / 8.0, isReciprocalFocal: false, label: '1/8'),
  s1_15(seconds: 1.0 / 15.0, isReciprocalFocal: false, label: '1/15'),
  s1_30(seconds: 1.0 / 30.0, isReciprocalFocal: false, label: '1/30'),
  s1_60(seconds: 1.0 / 60.0, isReciprocalFocal: false, label: '1/60'),
  s1_125(seconds: 1.0 / 125.0, isReciprocalFocal: false, label: '1/125'),
  s1_250(seconds: 1.0 / 250.0, isReciprocalFocal: false, label: '1/250'),
  s1_500(seconds: 1.0 / 500.0, isReciprocalFocal: false, label: '1/500'),
  s1_1000(seconds: 1.0 / 1000.0, isReciprocalFocal: false, label: '1/1000');

  const MinShutterPreset({
    required this.seconds,
    required this.isReciprocalFocal,
    required this.label,
  });

  final double seconds;
  final bool isReciprocalFocal;
  final String label;

  static MinShutterPreset fromNameOrOff(String? name) {
    for (final preset in values) {
      if (preset.name == name) {
        return preset;
      }
    }
    return off;
  }
}

/// User-selectable maximum shutter speed (fastest allowed shutter timing).
enum MaxShutterPreset {
  off(seconds: 0.0, label: 'Off'),
  s1_125(seconds: 1.0 / 125.0, label: '1/125'),
  s1_250(seconds: 1.0 / 250.0, label: '1/250'),
  s1_500(seconds: 1.0 / 500.0, label: '1/500'),
  s1_1000(seconds: 1.0 / 1000.0, label: '1/1000'),
  s1_2000(seconds: 1.0 / 2000.0, label: '1/2000'),
  s1_4000(seconds: 1.0 / 4000.0, label: '1/4000'),
  s1_8000(seconds: 1.0 / 8000.0, label: '1/8000');

  const MaxShutterPreset({required this.seconds, required this.label});

  final double seconds;
  final String label;

  static MaxShutterPreset fromNameOrOff(String? name) {
    for (final preset in values) {
      if (preset.name == name) {
        return preset;
      }
    }
    return off;
  }
}

/// Immutable Auto-Exposure guardrail settings persisted across sessions.
final class AutoExposureGuardrails {
  const AutoExposureGuardrails({
    this.minIso = MinIsoPreset.off,
    this.maxIso = MaxIsoPreset.off,
    this.minShutter = MinShutterPreset.off,
    this.maxShutter = MaxShutterPreset.off,
  });

  static const String _minIsoKey = 'aeMinIso';
  static const String _maxIsoKey = 'aeMaxIso';
  static const String _minShutterKey = 'aeMinShutter';
  static const String _maxShutterKey = 'aeMaxShutter';

  final MinIsoPreset minIso;
  final MaxIsoPreset maxIso;
  final MinShutterPreset minShutter;
  final MaxShutterPreset maxShutter;

  bool get isActive =>
      minIso != MinIsoPreset.off ||
      maxIso != MaxIsoPreset.off ||
      minShutter != MinShutterPreset.off ||
      maxShutter != MaxShutterPreset.off;

  /// Resolves the effective slowest shutter speed in seconds (`0.0` when unrestricted),
  /// evaluating `1 / max(focalLengthMm, 1.0)` when [MinShutterPreset.reciprocalFocal] is active.
  double effectiveSlowestShutterS(double focalLengthMm) {
    if (minShutter.isReciprocalFocal) {
      final safeFocalMm = focalLengthMm > 1.0 ? focalLengthMm : 35.0;
      return 1.0 / safeFocalMm;
    }
    return minShutter.seconds;
  }

  AutoExposureLimits toRustLimits() => AutoExposureLimits(
        minIso: minIso.isoValue,
        maxIso: maxIso.isoValue,
        minShutterSpeedS: minShutter.seconds,
        maxShutterSpeedS: maxShutter.seconds,
        reciprocalFocalMinShutter: minShutter.isReciprocalFocal,
      );

  AutoExposureGuardrails copyWith({
    MinIsoPreset? minIso,
    MaxIsoPreset? maxIso,
    MinShutterPreset? minShutter,
    MaxShutterPreset? maxShutter,
  }) =>
      AutoExposureGuardrails(
        minIso: minIso ?? this.minIso,
        maxIso: maxIso ?? this.maxIso,
        minShutter: minShutter ?? this.minShutter,
        maxShutter: maxShutter ?? this.maxShutter,
      );

  Map<String, Object?> toJson() => <String, Object?>{
        _minIsoKey: minIso.name,
        _maxIsoKey: maxIso.name,
        _minShutterKey: minShutter.name,
        _maxShutterKey: maxShutter.name,
      };

  factory AutoExposureGuardrails.fromJson(Map<String, Object?> json) =>
      AutoExposureGuardrails(
        minIso: MinIsoPreset.fromNameOrOff(json[_minIsoKey] as String?),
        maxIso: MaxIsoPreset.fromNameOrOff(json[_maxIsoKey] as String?),
        minShutter:
            MinShutterPreset.fromNameOrOff(json[_minShutterKey] as String?),
        maxShutter:
            MaxShutterPreset.fromNameOrOff(json[_maxShutterKey] as String?),
      );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is AutoExposureGuardrails &&
          minIso == other.minIso &&
          maxIso == other.maxIso &&
          minShutter == other.minShutter &&
          maxShutter == other.maxShutter;

  @override
  int get hashCode => Object.hash(minIso, maxIso, minShutter, maxShutter);
}

/// Photographic border templates rendered around Darkroom previews and exported JPEGs.
enum PhotoFramePreset {
  off(
    rustStyle: PhotoFrameStyle.none,
    label: 'Off',
    shortCode: StringConstants.photoFrameShortOff,
  ),
  galleryWhite(
    rustStyle: PhotoFrameStyle.galleryWhite,
    label: 'Gallery',
    shortCode: StringConstants.photoFrameShortGallery,
  ),
  obsidianMatte(
    rustStyle: PhotoFrameStyle.obsidianMatte,
    label: 'Obsidian',
    shortCode: StringConstants.photoFrameShortObsidian,
  ),
  instantCaption(
    rustStyle: PhotoFrameStyle.instantCaption,
    label: 'Instant',
    shortCode: StringConstants.photoFrameShortInstant,
  ),
  filmRebate35mm(
    rustStyle: PhotoFrameStyle.filmRebate35Mm,
    label: '35mm',
    shortCode: StringConstants.photoFrameShortRebate35mm,
  );

  const PhotoFramePreset({
    required this.rustStyle,
    required this.label,
    required this.shortCode,
  });

  final PhotoFrameStyle rustStyle;
  final String label;
  final String shortCode;

  /// Cycles through the active border presets (`Gallery -> Obsidian -> Instant -> 35mm Rebate -> Gallery`).
  PhotoFramePreset get nextPreset => switch (this) {
        PhotoFramePreset.off => PhotoFramePreset.galleryWhite,
        PhotoFramePreset.galleryWhite => PhotoFramePreset.obsidianMatte,
        PhotoFramePreset.obsidianMatte => PhotoFramePreset.instantCaption,
        PhotoFramePreset.instantCaption => PhotoFramePreset.filmRebate35mm,
        PhotoFramePreset.filmRebate35mm => PhotoFramePreset.galleryWhite,
      };

  static PhotoFramePreset fromNameOrOff(String? name) {
    for (final preset in values) {
      if (preset.name == name) {
        return preset;
      }
    }
    return off;
  }
}

/// Immutable photo frame configuration shared between Camera Settings, Darkroom, and Roll Export.
final class PhotoFrameConfig {
  const PhotoFrameConfig({
    this.preset = PhotoFramePreset.off,
    this.lastActivePreset = PhotoFramePreset.galleryWhite,
    this.showFilmSimulation = true,
    this.showExposureMetadata = true,
    this.showCaptionLabel = true,
  });

  static const String _presetKey = 'photoFramePreset';
  static const String _lastActiveKey = 'photoFrameLastActivePreset';
  static const String _showSimKey = 'photoFrameShowFilmSim';
  static const String _showExifKey = 'photoFrameShowExposure';
  static const String _showCaptionKey = 'photoFrameShowCaption';

  final PhotoFramePreset preset;
  final PhotoFramePreset lastActivePreset;
  final bool showFilmSimulation;
  final bool showExposureMetadata;
  final bool showCaptionLabel;

  bool get isEnabled => preset != PhotoFramePreset.off;

  PhotoFrameSpec buildSpecForCapture(
    CapturedFrameRecord record, {
    required int defaultRollNumber,
  }) {
    final customCaption = record.userCaption?.trim();
    final String caption;
    if (customCaption != null && customCaption.isNotEmpty) {
      caption = customCaption;
    } else {
      final rollNum = record.rollNumber ?? defaultRollNumber;
      final datePart = record.capturedAt != null
          ? '${record.capturedAt!.year.toString().padLeft(4, '0')}-'
              '${record.capturedAt!.month.toString().padLeft(2, '0')}-'
              '${record.capturedAt!.day.toString().padLeft(2, '0')}'
          : '';
      caption = rollNum > 0
          ? 'ROLL #$rollNum · ${record.dxFrameLabel}'
          : (datePart.isNotEmpty
              ? '$datePart · ${record.dxFrameLabel}'
              : record.dxFrameLabel);
    }
    return PhotoFrameSpec(
      style: preset.rustStyle,
      filmSimulation: record.stockPreset.name,
      stockCode: record.stockPreset.code,
      focalLengthMm: record.hasKnownLensFocalMm ? record.lensFocalMm : 0.0,
      apertureFNumber: record.lensApertureF ?? 0.0,
      shutterSpeedS: record.shutterSpeedS,
      iso: record.recipeSnapshot.iso,
      captionLabel: caption,
      showFilmSimulation: showFilmSimulation,
      showExposureMetadata: showExposureMetadata,
      showCaptionLabel: showCaptionLabel,
    );
  }

  PhotoFrameConfig copyWith({
    PhotoFramePreset? preset,
    PhotoFramePreset? lastActivePreset,
    bool? showFilmSimulation,
    bool? showExposureMetadata,
    bool? showCaptionLabel,
  }) =>
      PhotoFrameConfig(
        preset: preset ?? this.preset,
        lastActivePreset: lastActivePreset ?? this.lastActivePreset,
        showFilmSimulation: showFilmSimulation ?? this.showFilmSimulation,
        showExposureMetadata: showExposureMetadata ?? this.showExposureMetadata,
        showCaptionLabel: showCaptionLabel ?? this.showCaptionLabel,
      );

  Map<String, Object?> toJson() => <String, Object?>{
        _presetKey: preset.name,
        _lastActiveKey: lastActivePreset.name,
        _showSimKey: showFilmSimulation,
        _showExifKey: showExposureMetadata,
        _showCaptionKey: showCaptionLabel,
      };

  factory PhotoFrameConfig.fromJson(Map<String, Object?> json) {
    final parsedLast = PhotoFramePreset.fromNameOrOff(
      json[_lastActiveKey] as String?,
    );
    return PhotoFrameConfig(
      preset: PhotoFramePreset.fromNameOrOff(json[_presetKey] as String?),
      lastActivePreset: parsedLast == PhotoFramePreset.off
          ? PhotoFramePreset.galleryWhite
          : parsedLast,
      showFilmSimulation: json[_showSimKey] as bool? ?? true,
      showExposureMetadata: json[_showExifKey] as bool? ?? true,
      showCaptionLabel: json[_showCaptionKey] as bool? ?? true,
    );
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is PhotoFrameConfig &&
          preset == other.preset &&
          lastActivePreset == other.lastActivePreset &&
          showFilmSimulation == other.showFilmSimulation &&
          showExposureMetadata == other.showExposureMetadata &&
          showCaptionLabel == other.showCaptionLabel;

  @override
  int get hashCode => Object.hash(
        preset,
        lastActivePreset,
        showFilmSimulation,
        showExposureMetadata,
        showCaptionLabel,
      );
}

/// Hardware flash / continuous LED illumination mode (default [FlashMode.off]).
enum FlashMode {
  off(
    wire: 'off',
    code: StringConstants.flashOffCode,
    label: StringConstants.flashOffLabel,
    hudBadge: StringConstants.flashHudOffBadge,
    topBadge: '',
    compactTopBadge: '',
  ),
  auto(
    wire: 'auto',
    code: StringConstants.flashAutoCode,
    label: StringConstants.flashAutoLabel,
    hudBadge: StringConstants.flashHudAutoBadge,
    topBadge: StringConstants.flashTopAutoBadge,
    compactTopBadge: StringConstants.flashTopAutoBadge,
  ),
  on(
    wire: 'on',
    code: StringConstants.flashOnCode,
    label: StringConstants.flashOnLabel,
    hudBadge: StringConstants.flashHudOnBadge,
    topBadge: StringConstants.flashTopOnBadge,
    compactTopBadge: '',
  ),
  torch(
    wire: 'torch',
    code: StringConstants.flashTorchCode,
    label: StringConstants.flashTorchLabel,
    hudBadge: StringConstants.flashHudTorchBadge,
    topBadge: StringConstants.flashTopTorchBadge,
    compactTopBadge: StringConstants.flashTopCompactTorchBadge,
  );

  const FlashMode({
    required this.wire,
    required this.code,
    required this.label,
    required this.hudBadge,
    required this.topBadge,
    required this.compactTopBadge,
  });

  final String wire;
  final String code;
  final String label;
  final String hudBadge;
  final String topBadge;
  final String compactTopBadge;

  bool get isActive => this != FlashMode.off;

  bool get isContinuousTorch => this == FlashMode.torch;

  /// Whether this flash mode actively illuminates in the given capture mode
  /// (video mode only emits continuous [FlashMode.torch], never still strobe).
  bool isEffectiveForMode({required bool isVideoMode}) =>
      isVideoMode ? isContinuousTorch : isActive;

  /// Returns the effective [FlashMode] for display in the given capture mode.
  FlashMode effectiveForMode({required bool isVideoMode}) =>
      isEffectiveForMode(isVideoMode: isVideoMode) ? this : FlashMode.off;

  /// Resolves the effective [FlashMode] for a specific [CaptureMode].
  ///
  /// Multi-frame RAW burst/bracket captures (`burstStack4x`, `bracketHdr3x`)
  /// and `video` only emit continuous [FlashMode.torch], never still strobe.
  FlashMode effectiveForCaptureMode(CaptureMode mode) => switch (mode) {
        CaptureMode.photo ||
        CaptureMode.singleRawDng ||
        CaptureMode.singleFilmJpeg ||
        CaptureMode.multiExposure2x =>
          this,
        CaptureMode.burstStack4x ||
        CaptureMode.bracketHdr3x ||
        CaptureMode.video =>
          isContinuousTorch ? FlashMode.torch : FlashMode.off,
      };

  /// Cycles through the flash modes supported by the active lens and capture mode.
  FlashMode nextAvailable({
    required bool isVideoMode,
    required bool supportsFlash,
    required bool supportsTorch,
    bool allowAllWhenSimulated = false,
  }) {
    final effectiveFlash = supportsFlash || allowAllWhenSimulated;
    final effectiveTorch = supportsTorch || allowAllWhenSimulated;
    final candidates = <FlashMode>[
      FlashMode.off,
      if (!isVideoMode && effectiveFlash) ...<FlashMode>[
        FlashMode.auto,
        FlashMode.on,
      ],
      if (effectiveTorch) FlashMode.torch,
    ];
    if (candidates.length <= 1) {
      return FlashMode.off;
    }
    final currentIdx = candidates.indexOf(this);
    if (currentIdx < 0) {
      return candidates[1];
    }
    return candidates[(currentIdx + 1) % candidates.length];
  }

  static FlashMode fromWireOrOff(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return FlashMode.off;
    }
    for (final mode in values) {
      if (mode.wire == raw || mode.name == raw) {
        return mode;
      }
    }
    return FlashMode.off;
  }
}

/// Optional low-intensity (20%) helping light pulsed briefly during discrete
/// autofocus scans (default [AfAssistLightMode.off]).
enum AfAssistLightMode {
  off(
    wire: 'off',
    code: StringConstants.afAssistOffCode,
    label: StringConstants.afAssistOffLabel,
  ),
  low20Percent(
    wire: 'low20Percent',
    code: StringConstants.afAssist20PercentCode,
    label: StringConstants.afAssist20PercentLabel,
  );

  const AfAssistLightMode({
    required this.wire,
    required this.code,
    required this.label,
  });

  /// Canonical fractional torch output (`20%`) requested during discrete AF scans.
  static const double lowTorchFraction = 0.20;

  final String wire;
  final String code;
  final String label;

  String get hudBadge => code;

  bool get isEnabled => this == AfAssistLightMode.low20Percent;

  double get torchStrengthFraction => switch (this) {
        AfAssistLightMode.off => 0.0,
        AfAssistLightMode.low20Percent => lowTorchFraction,
      };

  AfAssistLightMode get toggled => switch (this) {
        AfAssistLightMode.off => AfAssistLightMode.low20Percent,
        AfAssistLightMode.low20Percent => AfAssistLightMode.off,
      };

  static AfAssistLightMode fromWireOrOff(Object? raw) {
    if (raw is! String || raw.isEmpty) {
      return AfAssistLightMode.off;
    }
    for (final mode in values) {
      if (mode.wire == raw || mode.name == raw) {
        return mode;
      }
    }
    return AfAssistLightMode.off;
  }
}
