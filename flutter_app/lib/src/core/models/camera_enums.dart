import 'package:flutter/material.dart';

import '../../rust/presets.dart';
import '../../rust/scopes.dart';
import '../theme/filmic_colors.dart';

/// Top-level screens in the Filmic phone camera application.
enum WorkspaceTab {
  viewfinder(
    code: 'CAM',
    label: 'Camera',
    subtitle: 'Viewfinder & shutter',
    icon: Icons.camera_alt_outlined,
  ),
  filmLab(
    code: 'LAB',
    label: 'Film Lab',
    subtitle: 'Film stocks, tone curves, color & grain',
    icon: Icons.tune_outlined,
  ),
  darkroom(
    code: 'RAW',
    label: 'Darkroom',
    subtitle: 'Captured roll & RAW development',
    icon: Icons.photo_library_outlined,
  ),
  diagnostics(
    code: 'SET',
    label: 'Settings',
    subtitle: 'Camera source, format & studio preferences',
    icon: Icons.settings_outlined,
  );

  const WorkspaceTab({
    required this.code,
    required this.label,
    required this.subtitle,
    required this.icon,
  });

  final String code;
  final String label;
  final String subtitle;
  final IconData icon;
}

/// Shutter drive & capture format modes.
enum CaptureMode {
  singleRawDng(
    code: 'RAW+JPG',
    label: '16-Bit DNG + JPEG',
    frameCount: 1,
    includesDng: true,
  ),
  singleFilmJpeg(
    code: 'JPG',
    label: 'Film JPEG',
    frameCount: 1,
    includesDng: false,
  ),
  burstStack4x(
    code: '4× Burst',
    label: '4-Frame RAW Merge',
    frameCount: 4,
    includesDng: true,
  ),
  bracketHdr3x(
    code: 'HDR',
    label: '±1.5 EV Bracket',
    frameCount: 3,
    includesDng: false,
  );

  const CaptureMode({
    required this.code,
    required this.label,
    required this.frameCount,
    required this.includesDng,
  });

  final String code;
  final String label;
  final int frameCount;
  final bool includesDng;
}

/// Viewfinder framing & composition grid overlays.
enum ViewfinderGridMode {
  ruleOfThirds(
    code: '3×3',
    label: 'Thirds',
  ),
  goldenRatio(
    code: 'Phi',
    label: 'Golden Ratio',
  ),
  crosshairLevel(
    code: 'Cross',
    label: 'Center Crosshair',
  ),
  aspect235Cinema(
    code: '2.35',
    label: '2.35:1 Aspect',
  ),
  none(
    code: 'Off',
    label: 'Clean',
  );

  const ViewfinderGridMode({
    required this.code,
    required this.label,
  });

  final String code;
  final String label;
}

/// Prime lens focal length presets on the viewfinder selector.
enum FocalLensPreset {
  ultraWide14mm(
    focalLengthMm: 14,
    zoomFactor: 0.5,
    maxApertureF: 2.8,
    code: '14mm',
    label: '14mm f/2.8',
    fovDegrees: 114.0,
  ),
  street28mm(
    focalLengthMm: 28,
    zoomFactor: 1.0,
    maxApertureF: 2.0,
    code: '28mm',
    label: '28mm f/2.0',
    fovDegrees: 75.0,
  ),
  reportage35mm(
    focalLengthMm: 35,
    zoomFactor: 1.25,
    maxApertureF: 1.4,
    code: '35mm',
    label: '35mm f/1.4',
    fovDegrees: 63.0,
  ),
  standard50mm(
    focalLengthMm: 50,
    zoomFactor: 1.8,
    maxApertureF: 1.2,
    code: '50mm',
    label: '50mm f/1.2',
    fovDegrees: 47.0,
  ),
  portrait85mm(
    focalLengthMm: 85,
    zoomFactor: 3.0,
    maxApertureF: 1.4,
    code: '85mm',
    label: '85mm f/1.4',
    fovDegrees: 28.5,
  ),
  tele135mm(
    focalLengthMm: 135,
    zoomFactor: 4.8,
    maxApertureF: 2.8,
    code: '135mm',
    label: '135mm f/2.8',
    fovDegrees: 18.0,
  );

  const FocalLensPreset({
    required this.focalLengthMm,
    required this.zoomFactor,
    required this.maxApertureF,
    required this.code,
    required this.label,
    required this.fovDegrees,
  });

  final int focalLengthMm;
  final double zoomFactor;
  final double maxApertureF;
  final String code;
  final String label;
  final double fovDegrees;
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
    minValue: -3.0,
    maxValue: 3.0,
    step: 0.1,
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
    code: 'Halat',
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
    minValue: 0.5,
    maxValue: 1.8,
    step: 0.02,
  ),
  saturation(
    code: 'Sat',
    label: 'Saturation',
    unit: '×',
    minValue: 0.0,
    maxValue: 2.0,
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
    minValue: 2200.0,
    maxValue: 10000.0,
    step: 50.0,
  ),
  whiteBalanceTint(
    code: 'Tint',
    label: 'Tint',
    unit: '',
    minValue: -80.0,
    maxValue: 80.0,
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
    title: 'Split',
    subtitle: 'Shadow & highlight color toning',
  ),
  grainAndOptics(
    code: 'OPTIC',
    title: 'Grain',
    subtitle: 'Film grain, halation & lens vignette',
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
    swatchColor: Color(0xFFD94E47),
  ),
  oranges(
    code: 'Org',
    label: 'Orange',
    swatchColor: Color(0xFFE0823D),
  ),
  yellows(
    code: 'Ylw',
    label: 'Yellow',
    swatchColor: Color(0xFFD9B83B),
  ),
  greens(
    code: 'Grn',
    label: 'Green',
    swatchColor: Color(0xFF4FA866),
  ),
  cyans(
    code: 'Cyn',
    label: 'Cyan',
    swatchColor: Color(0xFF3FA6B8),
  ),
  blues(
    code: 'Blu',
    label: 'Blue',
    swatchColor: Color(0xFF4778D9),
  ),
  purples(
    code: 'Prp',
    label: 'Purple',
    swatchColor: Color(0xFF885CE0),
  ),
  magentas(
    code: 'Mag',
    label: 'Magenta',
    swatchColor: Color(0xFFC94FA3),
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
  agxDefault(
    id: 0,
    code: 'AgX',
    label: 'AgX',
    dynamicRangeEv: 16.5,
  ),
  acesFilmic(
    id: 1,
    code: 'ACES',
    label: 'ACES Filmic',
    dynamicRangeEv: 15.2,
  ),
  reinhardExtended(
    id: 2,
    code: 'Reinhard',
    label: 'Reinhard',
    dynamicRangeEv: 13.5,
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

  static TonemapCurveMode fromId(int id) => switch (id) {
        0 => TonemapCurveMode.agxDefault,
        1 => TonemapCurveMode.acesFilmic,
        _ => TonemapCurveMode.reinhardExtended,
      };
}

/// Sensor log transfer curve encoding (`FilmRecipe.logMode`).
enum SensorLogMode {
  linearScene(
    id: 0,
    code: 'Linear',
    label: 'Linear',
  ),
  filmicLog2(
    id: 1,
    code: 'F-Log2',
    label: 'Filmic Log2',
  ),
  acesCct(
    id: 2,
    code: 'ACEScct',
    label: 'ACEScct',
  );

  const SensorLogMode({
    required this.id,
    required this.code,
    required this.label,
  });

  final int id;
  final String code;
  final String label;

  static SensorLogMode fromId(int id) => switch (id) {
        0 => SensorLogMode.linearScene,
        1 => SensorLogMode.filmicLog2,
        _ => SensorLogMode.acesCct,
      };
}

/// Output color gamut (`FilmRecipe.colorSpace`).
enum OutputColorSpace {
  sRgb(
    rustKey: 'sRGB',
    code: 'sRGB',
    label: 'sRGB',
  ),
  displayP3(
    rustKey: 'Display P3',
    code: 'Display P3',
    label: 'Display P3',
  );

  const OutputColorSpace({
    required this.rustKey,
    required this.code,
    required this.label,
  });

  final String rustKey;
  final String code;
  final String label;

  static OutputColorSpace fromRustKey(String key) => switch (key) {
        'Display P3' => OutputColorSpace.displayP3,
        _ => OutputColorSpace.sRgb,
      };
}

/// Focus peaking edge highlight color (`FilmRecipe.peakingColor`).
enum FocusPeakingColor {
  red(
    id: 0,
    code: 'Red',
    label: 'Red',
    color: FilmicColors.safelightRedAccent,
  ),
  green(
    id: 1,
    code: 'Green',
    label: 'Green',
    color: FilmicColors.rangefinderGreenOk,
  ),
  yellow(
    id: 2,
    code: 'Amber',
    label: 'Amber',
    color: FilmicColors.brassDialAccent,
  ),
  blue(
    id: 3,
    code: 'Blue',
    label: 'Blue',
    color: FilmicColors.tungstenBlueInfo,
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

  static FocusPeakingColor fromId(int id) => switch (id) {
        0 => FocusPeakingColor.red,
        1 => FocusPeakingColor.green,
        2 => FocusPeakingColor.yellow,
        _ => FocusPeakingColor.blue,
      };
}

/// Scope display mode.
enum ScopeDisplayMode {
  dualScopes(
    code: 'Both',
    label: 'Histogram & Waveform',
  ),
  rgbParadeHistogram(
    code: 'Hist',
    label: 'Histogram',
  ),
  lumaWaveformIre(
    code: 'Wave',
    label: 'Waveform',
  ),
  minimalHud(
    code: 'Off',
    label: 'Hidden',
  );

  const ScopeDisplayMode({
    required this.code,
    required this.label,
  });

  final String code;
  final String label;
}

/// Active camera feed source across Android, iOS, Desktop, and Web.
enum CameraFeedSourceMode {
  rustSensorSimulator(
    code: 'Scenes',
    label: 'Built-in Test Scenes',
    description: 'Calibrated studio, portrait, night & architecture reference scenes.',
  ),
  webOrDeviceCamera(
    code: 'Camera',
    label: 'Live Camera',
    description: 'Capture directly from the connected camera.',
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
      };
}

/// UI metadata extensions on Rust `AwbAlgorithm`.
extension AwbAlgorithmUiX on AwbAlgorithm {
  String get code => switch (this) {
        AwbAlgorithm.grayWorld => 'Gray World',
        AwbAlgorithm.weightedGrayWorld => 'Weighted',
        AwbAlgorithm.whitePatch => 'White Patch',
      };

  String get label => switch (this) {
        AwbAlgorithm.grayWorld => 'Gray World',
        AwbAlgorithm.weightedGrayWorld => 'Weighted Midtone',
        AwbAlgorithm.whitePatch => 'White Patch',
      };
}
