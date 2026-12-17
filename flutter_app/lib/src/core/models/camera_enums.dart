import 'package:flutter/material.dart';

import '../../rust/api.dart';
import '../../rust/color_science/photo_encoder.dart';
import '../../rust/color_science/working_space.dart' as rust_working_space;
import '../../rust/pipeline/multi_exposure.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/recipe/modes.dart' as rust_modes;
import '../../rust/scopes.dart';
import '../constants/filmic_colors.dart';
import '../constants/layout_constants.dart';
import '../constants/storage_constants.dart';
import '../constants/string_constants.dart';

export 'exposure_and_frame_settings.dart';
export 'film_format_gauge_enum.dart';
export 'video_roll_and_recording_state.dart';
export 'optical_enums.dart';
export '../../rust/capture/gps.dart';
export '../../rust/color_science/photo_encoder.dart';
export '../../rust/pipeline/multi_exposure.dart';
part 'camera_delivery_enums.dart';

T _requireEnumById<T extends Enum>(
  List<T> values,
  int Function(T) idOf,
  int id,
  String typeName,
) {
  for (final item in values) {
    if (idOf(item) == id) {
      return item;
    }
  }
  throw ArgumentError.value(id, 'id', 'Unknown $typeName id');
}

/// Top-level screens in the Filmic phone camera application.
enum WorkspaceTab {
  viewfinder(
    code: 'CAM',
    label: 'Camera',
    subtitle: 'Live viewfinder',
  ),
  filmLab(
    code: 'LAB',
    label: 'Film Lab',
    subtitle: 'Stocks, tone & grain',
  ),
  darkroom(
    code: 'RAW',
    label: 'Darkroom',
    subtitle: 'Roll & RAW develop',
  ),
  diagnostics(
    code: 'SET',
    label: 'Settings',
    subtitle: 'Camera & studio',
  );

  const WorkspaceTab({
    required this.code,
    required this.label,
    required this.subtitle,
  });

  final String code;
  final String label;
  final String subtitle;
}

/// Viewfinder framing & composition grid overlays.
enum ViewfinderGridMode {
  ruleOfThirds(code: '3×3', label: 'Thirds'),
  goldenRatio(code: 'Phi', label: 'Golden Ratio'),
  crosshairLevel(code: 'Cross', label: 'Center Crosshair'),
  none(code: 'Off', label: 'Clean');

  const ViewfinderGridMode({required this.code, required this.label});

  final String code;
  final String label;
}

/// Manual exposure, emulsion, optics & focus parameters.
enum ManualDialParameter {
  shutterSpeed(
    code: 'SS',
    label: 'Shutter',
    unit: 's',
    minValue: 0.0,
    maxValue: 13.0,
    step: 1.0,
  ),
  isoSensitivity(
    code: 'ISO',
    label: 'ISO',
    unit: '',
    minValue: 0.0,
    maxValue: 10.0,
    step: 1.0,
  ),
  exposureComp(
    code: 'EV',
    label: 'Exposure',
    unit: 'EV',
    minValue: -4.0,
    maxValue: 4.0,
    step: 1.0 / 3.0,
  ),
  grainAmount(
    code: 'Grain',
    label: 'Grain',
    unit: '%',
    minValue: 0.0,
    maxValue: 1.0,
    step: 0.02,
  ),
  grainRoughness(
    code: 'Size',
    label: 'Grain Size',
    unit: '×',
    minValue: 0.0,
    maxValue: 2.0,
    step: 0.05,
  ),
  halationAmount(
    code: 'Halo',
    label: 'Halation',
    unit: '%',
    minValue: 0.0,
    maxValue: 1.0,
    step: 0.02,
  ),
  contrast(
    code: 'Cont',
    label: 'Contrast',
    unit: '×',
    minValue: 0.2,
    maxValue: 2.5,
    step: 0.02,
  ),
  saturation(
    code: 'Sat',
    label: 'Saturation',
    unit: '×',
    minValue: 0.0,
    maxValue: 2.5,
    step: 0.02,
  ),
  vignetteAmount(
    code: 'Vign',
    label: 'Vignette',
    unit: '%',
    minValue: 0.0,
    maxValue: 1.0,
    step: 0.02,
  ),
  whiteBalanceK(
    code: 'WB',
    label: 'Temp',
    unit: 'K',
    minValue: 2000.0,
    maxValue: 12000.0,
    step: 50.0,
  ),
  whiteBalanceTint(
    code: 'Tint',
    label: 'Tint',
    unit: '',
    minValue: -100.0,
    maxValue: 100.0,
    step: 1.0,
  ),
  focusDistance(
    code: 'MF',
    label: 'Focus',
    unit: 'm',
    minValue: 0.3,
    maxValue: 10.0,
    step: 0.05,
  );

  const ManualDialParameter({
    required this.code,
    required this.label,
    required this.unit,
    required this.minValue,
    required this.maxValue,
    required this.step,
  });

  final String code;
  final String label;
  final String unit;
  final double minValue;
  final double maxValue;
  final double step;
}

/// Sub-panels inside the Film Lab sheet.
enum FilmLabSection {
  filmStocks(
    code: 'STOCK',
    title: 'Stocks',
    subtitle: 'Film emulsions & custom .cube LUTs',
  ),
  toneCurves(
    code: 'CURVE',
    title: 'Tone',
    subtitle: 'Contrast, pivot, shadows & highlights',
  ),
  hslColorMixer(
    code: 'HSL-8',
    title: 'Color',
    subtitle: '8-band selective saturation & luminance',
  ),
  splitToning(
    code: 'SPLIT',
    title: StringConstants.filmLabChemistryTitle,
    subtitle: StringConstants.filmLabChemistrySubtitle,
  ),
  grainAndOptics(
    code: 'OPTIC',
    title: StringConstants.filmLabOpticsTitle,
    subtitle: StringConstants.filmLabOpticsSubtitle,
  ),
  rawSensorPreDemosaic(
    code: 'BAYER',
    title: 'Sensor',
    subtitle: 'Tonemap, log profile & RAW calibration',
  );

  const FilmLabSection({
    required this.code,
    required this.title,
    required this.subtitle,
  });

  final String code;
  final String title;
  final String subtitle;
}

/// 8-channel selective HSL color bands matching `film_grade_image.wgsl`.
enum HslColorBand {
  reds(
    code: 'Red',
    label: 'Red',
    swatchColor: FilmicColors.hslRedSwatch,
  ),
  oranges(
    code: 'Org',
    label: 'Orange',
    swatchColor: FilmicColors.hslOrangeSwatch,
  ),
  yellows(
    code: 'Ylw',
    label: 'Yellow',
    swatchColor: FilmicColors.hslYellowSwatch,
  ),
  greens(
    code: 'Grn',
    label: 'Green',
    swatchColor: FilmicColors.hslGreenSwatch,
  ),
  cyans(
    code: 'Cyn',
    label: 'Cyan',
    swatchColor: FilmicColors.hslCyanSwatch,
  ),
  blues(
    code: 'Blu',
    label: 'Blue',
    swatchColor: FilmicColors.hslBlueSwatch,
  ),
  purples(
    code: 'Prp',
    label: 'Purple',
    swatchColor: FilmicColors.hslPurpleSwatch,
  ),
  magentas(
    code: 'Mag',
    label: 'Magenta',
    swatchColor: FilmicColors.hslMagentaSwatch,
  );

  const HslColorBand({
    required this.code,
    required this.label,
    required this.swatchColor,
  });

  final String code;
  final String label;
  final Color swatchColor;
}

/// Display transform tonemapping operator (`FilmRecipe.tonemapMode`).
enum TonemapCurveMode {
  agxDefault(id: 0, code: 'AgX', label: 'AgX', dynamicRangeEv: 16.5),
  acesFilmic(id: 1, code: 'ACES', label: 'ACES Filmic', dynamicRangeEv: 15.2),
  reinhardExtended(
    id: 2,
    code: 'Reinhard',
    label: 'Reinhard',
    dynamicRangeEv: 13.5,
  ),
  sigmoid(
    id: 3,
    code: StringConstants.tonemapSigmoidCode,
    label: StringConstants.tonemapSigmoidLabel,
    dynamicRangeEv: 16.0,
  );

  const TonemapCurveMode({
    required this.id,
    required this.code,
    required this.label,
    required this.dynamicRangeEv,
  });

  final int id;
  final String code;
  final String label;
  final double dynamicRangeEv;

  static TonemapCurveMode fromId(int id) =>
      _requireEnumById(values, (v) => v.id, id, 'TonemapCurveMode');

  rust_modes.TonemapMode toRust() => switch (this) {
        TonemapCurveMode.agxDefault => rust_modes.TonemapMode.agX,
        TonemapCurveMode.acesFilmic => rust_modes.TonemapMode.aces,
        TonemapCurveMode.reinhardExtended => rust_modes.TonemapMode.reinhard,
        TonemapCurveMode.sigmoid => rust_modes.TonemapMode.sigmoid,
      };

  static TonemapCurveMode fromRust(rust_modes.TonemapMode mode) =>
      switch (mode) {
        rust_modes.TonemapMode.agX => TonemapCurveMode.agxDefault,
        rust_modes.TonemapMode.aces => TonemapCurveMode.acesFilmic,
        rust_modes.TonemapMode.reinhard => TonemapCurveMode.reinhardExtended,
        rust_modes.TonemapMode.sigmoid => TonemapCurveMode.sigmoid,
      };
}

/// Sensor log transfer curve encoding (`FilmRecipe.logMode`).
enum SensorLogMode {
  linearScene(id: 0, code: 'Linear', label: 'Linear'),
  filmicLog2(id: 1, code: 'Filmic Log', label: 'Filmic Log'),
  acesCct(id: 2, code: 'ACEScct', label: 'ACEScct');

  const SensorLogMode({
    required this.id,
    required this.code,
    required this.label,
  });

  final int id;
  final String code;
  final String label;

  static SensorLogMode fromId(int id) =>
      _requireEnumById(values, (v) => v.id, id, 'SensorLogMode');

  rust_modes.SensorLogMode toRust() => switch (this) {
        SensorLogMode.linearScene => rust_modes.SensorLogMode.linearScene,
        SensorLogMode.filmicLog2 => rust_modes.SensorLogMode.filmicLog2,
        SensorLogMode.acesCct => rust_modes.SensorLogMode.acesCct,
      };

  static SensorLogMode fromRust(rust_modes.SensorLogMode mode) =>
      switch (mode) {
        rust_modes.SensorLogMode.linearScene => SensorLogMode.linearScene,
        rust_modes.SensorLogMode.filmicLog2 => SensorLogMode.filmicLog2,
        rust_modes.SensorLogMode.acesCct => SensorLogMode.acesCct,
      };
}

/// Output color gamut (`FilmRecipe.colorSpace`).
enum OutputColorSpace {
  sRgb(rustKey: 'sRGB', code: 'sRGB', label: 'sRGB'),
  displayP3(rustKey: 'Display P3', code: 'Display P3', label: 'Display P3');

  const OutputColorSpace({
    required this.rustKey,
    required this.code,
    required this.label,
  });

  final String rustKey;
  final String code;
  final String label;

  static OutputColorSpace fromRustKey(String key) => switch (key) {
        'sRGB' => OutputColorSpace.sRgb,
        'Display P3' => OutputColorSpace.displayP3,
        _ => throw ArgumentError.value(
            key,
            'key',
            'Unknown OutputColorSpace rust key',
          ),
      };

  rust_working_space.OutputColorSpace toRust() => switch (this) {
        OutputColorSpace.sRgb => rust_working_space.OutputColorSpace.srgb,
        OutputColorSpace.displayP3 =>
          rust_working_space.OutputColorSpace.displayP3,
      };

  static OutputColorSpace fromRust(rust_working_space.OutputColorSpace space) =>
      switch (space) {
        rust_working_space.OutputColorSpace.srgb => OutputColorSpace.sRgb,
        rust_working_space.OutputColorSpace.displayP3 =>
          OutputColorSpace.displayP3,
      };
}

/// Focus peaking edge highlight color (`FilmRecipe.peakingColor`).
enum FocusPeakingColor {
  red(id: 0, code: 'Red', label: 'Red', color: FilmicColors.safelightRedAccent),
  green(
    id: 1,
    code: 'Green',
    label: 'Green',
    color: FilmicColors.rangefinderGreenOk,
  ),
  blue(
    id: 2,
    code: 'Blue',
    label: 'Blue',
    color: FilmicColors.tungstenBlueInfo,
  ),
  yellow(
    id: 3,
    code: 'Amber',
    label: 'Amber',
    color: FilmicColors.brassDialAccent,
  );

  const FocusPeakingColor({
    required this.id,
    required this.code,
    required this.label,
    required this.color,
  });

  final int id;
  final String code;
  final String label;
  final Color color;

  static FocusPeakingColor fromId(int id) =>
      _requireEnumById(values, (v) => v.id, id, 'FocusPeakingColor');

  rust_modes.FocusPeakingColor toRust() => switch (this) {
        FocusPeakingColor.red => rust_modes.FocusPeakingColor.red,
        FocusPeakingColor.green => rust_modes.FocusPeakingColor.green,
        FocusPeakingColor.blue => rust_modes.FocusPeakingColor.blue,
        FocusPeakingColor.yellow => rust_modes.FocusPeakingColor.yellow,
      };

  static FocusPeakingColor fromRust(rust_modes.FocusPeakingColor color) =>
      switch (color) {
        rust_modes.FocusPeakingColor.red => FocusPeakingColor.red,
        rust_modes.FocusPeakingColor.green => FocusPeakingColor.green,
        rust_modes.FocusPeakingColor.blue => FocusPeakingColor.blue,
        rust_modes.FocusPeakingColor.yellow => FocusPeakingColor.yellow,
      };
}

/// Scope display mode.
enum ScopeDisplayMode {
  dualScopes(code: 'Both', label: 'Histogram & Waveform'),
  rgbParadeHistogram(code: 'Hist', label: 'Histogram'),
  lumaWaveformIre(code: 'Wave', label: 'Waveform'),
  rgbParade(
    code: StringConstants.scopeModeRgbParadeCode,
    label: StringConstants.scopeModeRgbParadeLabel,
  ),
  vectorscope(
    code: StringConstants.scopeModeVectorscopeCode,
    label: StringConstants.scopeModeVectorscopeLabel,
  ),
  minimalHud(code: 'Off', label: 'Hidden');

  const ScopeDisplayMode({required this.code, required this.label});

  final String code;
  final String label;
}

/// Active camera feed source across Android, iOS, Desktop, and Web.
///
/// The app always boots in [webOrDeviceCamera]. [calibrationBench] renders
/// deterministic reference scenes for tests, screenshot tours, and calibration;
/// it is only ever selected explicitly (Settings → Calibration Bench) and is
/// never used to fill in for a missing camera.
enum CameraFeedSourceMode {
  webOrDeviceCamera(
    code: 'Camera',
    label: 'Live Camera',
    description: 'Capture directly from the connected camera.',
  ),
  calibrationBench(
    code: 'Bench',
    label: 'Calibration Bench',
    description: 'Reference scenes for testing. Not a live camera.',
  );

  const CameraFeedSourceMode({
    required this.code,
    required this.label,
    required this.description,
  });

  final String code;
  final String label;
  final String description;
}

/// UI metadata extensions on Rust `SyntheticScenePreset`.
extension SyntheticScenePresetUiX on SyntheticScenePreset {
  String get code => switch (this) {
        SyntheticScenePreset.colorCheckerStudio => 'Studio',
        SyntheticScenePreset.neonNightStreet => 'Neon',
        SyntheticScenePreset.goldenHourPortrait => 'Portrait',
        SyntheticScenePreset.highContrastArchitecture => 'Arch',
        SyntheticScenePreset.monochromeStillLife => 'Still Life',
      };

  String get title => switch (this) {
        SyntheticScenePreset.colorCheckerStudio => 'Studio ColorChecker',
        SyntheticScenePreset.neonNightStreet => 'Neon Night Street',
        SyntheticScenePreset.goldenHourPortrait => 'Golden Hour Portrait',
        SyntheticScenePreset.highContrastArchitecture => 'Sunlit Architecture',
        SyntheticScenePreset.monochromeStillLife => 'Still Life Study',
      };
}

/// UI metadata extensions on Rust `FilmStockCategory`.
extension FilmStockCategoryUiX on FilmStockCategory {
  String get label => switch (this) {
        FilmStockCategory.standardNeutral => 'Neutral',
        FilmStockCategory.colorNegative => 'Color Negative',
        FilmStockCategory.slideChrome => 'Slide Chrome',
        FilmStockCategory.blackAndWhite => 'Black & White',
        FilmStockCategory.instantPrint => 'Instant Print',
        FilmStockCategory.cinemaTungsten => 'Tungsten Cinema',
        FilmStockCategory.compactDigital => 'Compact Digital',
      };
}

/// UI metadata extensions on Rust `FilmStockPreset`.
extension FilmStockPresetUiX on FilmStockPreset {
  Color get accentColor => Color(FilmicColors.opaqueAlphaMask | accentHex);

  bool get isMonochrome =>
      category == FilmStockCategory.blackAndWhite || recipe.monochromeMode;
}

/// Parses a persisted [FilmStockId] name, migrating legacy pre-S66 enum names
/// (`kodachrome64` -> [FilmStockId.chrome64], `cinestill800T` -> [FilmStockId.tungsten800T]).
FilmStockId? tryParseFilmStockId(Object? raw) {
  if (raw is! String || raw.isEmpty) {
    return null;
  }
  const legacyAliases = <String, FilmStockId>{
    'kodachrome64': FilmStockId.chrome64,
    'cinestill800T': FilmStockId.tungsten800T,
  };
  final legacy = legacyAliases[raw];
  if (legacy != null) {
    return legacy;
  }
  for (final id in FilmStockId.values) {
    if (id.name == raw) {
      return id;
    }
  }
  return null;
}

/// Parses a required persisted [FilmStockId] name or throws [ArgumentError].
FilmStockId parseFilmStockId(String raw) =>
    tryParseFilmStockId(raw) ??
    (throw ArgumentError.value(raw, 'raw', 'Unknown FilmStockId'));

/// Monochrome detection extension on Rust `FilmRecipe` (S9).
extension FilmRecipeMonochromeUiX on FilmRecipe {
  bool get monochromeMode =>
      saturation <= MonoContrastGlassColors.monochromeSaturationEpsilon;
}

/// Reference image shown on the "Before" side of Film Lab's A/B split curtain
/// and hold-to-compare preview.
enum SplitCompareBaseline {
  /// Raw/ungraded sensor frame (`RAW`, `LOG`, or neutral `Before`).
  ungradedSource(
    toastLabel: StringConstants.splitCompareBaselineSourceToast,
  ),

  /// Saved look as it stood when the active Film Lab edit session opened.
  sessionEntryEdit(
    toastLabel: StringConstants.splitCompareBaselineEntryEditToast,
  );

  const SplitCompareBaseline({required this.toastLabel});

  final String toastLabel;

  /// Cycles between the ungraded source frame and the session entry edit.
  SplitCompareBaseline get toggled => switch (this) {
        SplitCompareBaseline.ungradedSource =>
          SplitCompareBaseline.sessionEntryEdit,
        SplitCompareBaseline.sessionEntryEdit =>
          SplitCompareBaseline.ungradedSource,
      };
}
