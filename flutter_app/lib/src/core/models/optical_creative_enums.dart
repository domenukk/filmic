part of 'optical_enums.dart';

/// Chemical emulsion cross-processing modes.
enum CrossProcessMode {
  none(
    code: 0,
    label: 'Standard Processing',
    shortLabel: 'Standard',
    tag: 'STD',
    description:
        'Native chemical development in matching standard bath chemistry.',
    accentColor: Color(0xFFD0D7DE),
  ),
  e6InC41(
    code: 1,
    label: 'E-6 in C-41 (Slide in Color Neg)',
    shortLabel: 'XPro Slide',
    tag: 'E6/C41',
    description:
        'Reversal chrome film processed in C-41 negative chemistry; extreme contrast, neon greens, cyan shadows.',
    accentColor: Color(0xFF00FF88),
  ),
  c41InE6(
    code: 2,
    label: 'C-41 in E-6 (Color Neg in Slide)',
    shortLabel: 'XPro Neg',
    tag: 'C41/E6',
    description:
        'Color negative film processed in E-6 slide chemistry; low contrast, pastel highlights, warm peach cast.',
    accentColor: Color(0xFFFF9E7A),
  ),
  colorChrome(
    code: 3,
    label: 'Color Chrome (Sub-Surface Dye)',
    shortLabel: 'Rich Dye',
    tag: 'CHROME',
    description:
        'Sub-surface Beer-Lambert dye density preserving 3D micro-contrast in vivid reds, yellows, and foliage.',
    accentColor: Color(0xFFE02B20),
  ),
  colorChromeBlue(
    code: 4,
    label: 'Color Chrome FX Blue (Sky Depth)',
    shortLabel: 'Deep Sky',
    tag: 'FX-BLU',
    description:
        'Sub-surface Color Chrome dye density plus short-wavelength sky and water polarization depth.',
    accentColor: Color(0xFF38BDF8),
  ),
  lumaSkinPro(
    code: 5,
    label: 'Portrait Luma & Skin Uniformity',
    shortLabel: 'Portrait',
    tag: 'LUMA-PRO',
    description:
        'Studio luma-preserving contrast curve with portrait skin-tone hue and saturation uniformity.',
    accentColor: Color(0xFFF5A618),
  );

  const CrossProcessMode({
    required this.code,
    required this.label,
    required this.shortLabel,
    required this.tag,
    required this.description,
    required this.accentColor,
  });

  final int code;
  final String label;
  final String shortLabel;
  final String tag;
  final String description;
  final Color accentColor;

  static CrossProcessMode fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        CrossProcessMode.none,
      );

  rust_cross_processing.CrossProcessMode toRust() => switch (this) {
        CrossProcessMode.none => rust_cross_processing.CrossProcessMode.none,
        CrossProcessMode.e6InC41 =>
          rust_cross_processing.CrossProcessMode.e6InC41,
        CrossProcessMode.c41InE6 =>
          rust_cross_processing.CrossProcessMode.c41InE6,
        CrossProcessMode.colorChrome =>
          rust_cross_processing.CrossProcessMode.colorChrome,
        CrossProcessMode.colorChromeBlue =>
          rust_cross_processing.CrossProcessMode.colorChromeBlue,
        CrossProcessMode.lumaSkinPro =>
          rust_cross_processing.CrossProcessMode.lumaSkinPro,
      };

  static CrossProcessMode fromRust(
    rust_cross_processing.CrossProcessMode mode,
  ) =>
      switch (mode) {
        rust_cross_processing.CrossProcessMode.none => CrossProcessMode.none,
        rust_cross_processing.CrossProcessMode.e6InC41 =>
          CrossProcessMode.e6InC41,
        rust_cross_processing.CrossProcessMode.c41InE6 =>
          CrossProcessMode.c41InE6,
        rust_cross_processing.CrossProcessMode.colorChrome =>
          CrossProcessMode.colorChrome,
        rust_cross_processing.CrossProcessMode.colorChromeBlue =>
          CrossProcessMode.colorChromeBlue,
        rust_cross_processing.CrossProcessMode.lumaSkinPro =>
          CrossProcessMode.lumaSkinPro,
      };
}

/// Sabattier solarization (pseudo-solarization) inflection modes.
enum SolarizationMode {
  none(
    code: 0,
    label: 'Disabled',
    shortLabel: 'Off',
    description:
        'Standard monotonic tone mapping without pseudo-solarization inversion.',
  ),
  subtle(
    code: 1,
    label: 'Subtle Sabattier',
    shortLabel: 'Subtle',
    description:
        'Gentle parabolic highlight reversal with subtle Mackie line edge halos.',
  ),
  dramatic(
    code: 2,
    label: 'Dramatic Sabattier',
    shortLabel: 'Dramatic',
    description:
        'Full metallic tone reversal with prominent silver Mackie boundary lines.',
  );

  const SolarizationMode({
    required this.code,
    required this.label,
    required this.shortLabel,
    required this.description,
  });

  final int code;
  final String label;
  final String shortLabel;
  final String description;

  static SolarizationMode fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        SolarizationMode.none,
      );

  rust_solarization.SolarizationMode toRust() => switch (this) {
        SolarizationMode.none => rust_solarization.SolarizationMode.none,
        SolarizationMode.subtle => rust_solarization.SolarizationMode.subtle,
        SolarizationMode.dramatic =>
          rust_solarization.SolarizationMode.dramatic,
      };

  static SolarizationMode fromRust(rust_solarization.SolarizationMode mode) =>
      switch (mode) {
        rust_solarization.SolarizationMode.none => SolarizationMode.none,
        rust_solarization.SolarizationMode.subtle => SolarizationMode.subtle,
        rust_solarization.SolarizationMode.dramatic =>
          SolarizationMode.dramatic,
      };
}

/// Chemical Bleach Bypass (ENR / Silver Retention) development modes.
enum BleachBypassMode {
  none(
    code: 0,
    label: 'None (Standard Bleach)',
    shortLabel: 'Off',
    tag: 'NONE',
    description: 'Complete silver removal, revealing pure vibrant dye clouds.',
    defaultBeta: 0.0,
    accentColor: Color(0xFFD0D7DE),
  ),
  subtle25(
    code: 1,
    label: 'Subtle 25% (ENR Silver)',
    shortLabel: '25%',
    tag: 'BB-25',
    description:
        '25% retained metallic silver for gentle punch and shadow depth.',
    defaultBeta: 0.25,
    accentColor: Color(0xFF9EA7B0),
  ),
  moderate50(
    code: 2,
    label: 'Moderate 50% (Silver Matte)',
    shortLabel: '50%',
    tag: 'BB-50',
    description:
        '50% retained silver for gritty desaturated contrast and high acutance.',
    defaultBeta: 0.50,
    accentColor: Color(0xFFC0C8D0),
  ),
  full100(
    code: 3,
    label: 'Full 100% Bleach Bypass',
    shortLabel: '100%',
    tag: 'BB-100',
    description:
        '100% silver retention: harsh metallic highlights, crushed shadows, high contrast.',
    defaultBeta: 1.00,
    accentColor: Color(0xFFE8EEF5),
  );

  const BleachBypassMode({
    required this.code,
    required this.label,
    required this.shortLabel,
    required this.tag,
    required this.description,
    required this.defaultBeta,
    required this.accentColor,
  });

  final int code;
  final String label;
  final String shortLabel;
  final String tag;
  final String description;
  final double defaultBeta;
  final Color accentColor;

  static BleachBypassMode fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        BleachBypassMode.none,
      );

  rust_bleach_bypass.BleachBypassMode toRust() => switch (this) {
        BleachBypassMode.none => rust_bleach_bypass.BleachBypassMode.none,
        BleachBypassMode.subtle25 =>
          rust_bleach_bypass.BleachBypassMode.subtle25,
        BleachBypassMode.moderate50 =>
          rust_bleach_bypass.BleachBypassMode.moderate50,
        BleachBypassMode.full100 => rust_bleach_bypass.BleachBypassMode.full100,
      };

  static BleachBypassMode fromRust(rust_bleach_bypass.BleachBypassMode mode) =>
      switch (mode) {
        rust_bleach_bypass.BleachBypassMode.none => BleachBypassMode.none,
        rust_bleach_bypass.BleachBypassMode.subtle25 =>
          BleachBypassMode.subtle25,
        rust_bleach_bypass.BleachBypassMode.moderate50 =>
          BleachBypassMode.moderate50,
        rust_bleach_bypass.BleachBypassMode.full100 => BleachBypassMode.full100,
      };
}

/// Infrared & false-color emulsion filtration modes.
enum InfraredMode {
  none(
    code: 0,
    label: 'Visible Light (Panchromatic)',
    shortLabel: 'Off',
    tag: 'VIS',
    description:
        'Standard 400-700nm visible spectrum panchromatic emulsion response.',
    accentColor: Color(0xFFD0D7DE),
  ),
  aerochromeEir(
    code: 1,
    label: 'Aero Infrared EIR',
    shortLabel: 'False Color',
    tag: 'EIR',
    description:
        'False-color infrared: chlorophyll foliage turns vivid crimson/magenta, skies turn sapphire.',
    accentColor: Color(0xFFFF2A6D),
  ),
  woodEffectBw(
    code: 2,
    label: 'Wood Effect 720nm+ B&W',
    shortLabel: 'Wood',
    tag: 'WOOD',
    description:
        'Panchromatic near-infrared: snow-white foliage (Wood effect) with pitch-black skies.',
    accentColor: Color(0xFFFFFFFF),
  ),
  superColor590(
    code: 3,
    label: 'Super Color 590nm Gold IR',
    shortLabel: '590 nm',
    tag: 'IR-590',
    description:
        '590nm gold infrared filter: warm amber foliage and twilight blue skies.',
    accentColor: Color(0xFFFFB800),
  );

  const InfraredMode({
    required this.code,
    required this.label,
    required this.shortLabel,
    required this.tag,
    required this.description,
    required this.accentColor,
  });

  final int code;
  final String label;
  final String shortLabel;
  final String tag;
  final String description;
  final Color accentColor;

  static InfraredMode fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        InfraredMode.none,
      );

  rust_infrared.InfraredMode toRust() => switch (this) {
        InfraredMode.none => rust_infrared.InfraredMode.none,
        InfraredMode.aerochromeEir => rust_infrared.InfraredMode.aerochromeEir,
        InfraredMode.woodEffectBw => rust_infrared.InfraredMode.woodEffectBw,
        InfraredMode.superColor590 => rust_infrared.InfraredMode.superColor590,
      };

  static InfraredMode fromRust(rust_infrared.InfraredMode mode) =>
      switch (mode) {
        rust_infrared.InfraredMode.none => InfraredMode.none,
        rust_infrared.InfraredMode.aerochromeEir => InfraredMode.aerochromeEir,
        rust_infrared.InfraredMode.woodEffectBw => InfraredMode.woodEffectBw,
        rust_infrared.InfraredMode.superColor590 => InfraredMode.superColor590,
      };
}

/// Viewfinder two-finger pinch-to-zoom behavior: continuous zoom with automatic
/// physical camera switching vs. stepping between discrete planned lens stops.
enum PinchZoomMode {
  continuous(
    code: StringConstants.pinchZoomContinuousCode,
    label: StringConstants.pinchZoomContinuousLabel,
  ),
  steppedStops(
    code: StringConstants.pinchZoomStopsCode,
    label: StringConstants.pinchZoomStopsLabel,
  );

  const PinchZoomMode({
    required this.code,
    required this.label,
  });

  final String code;
  final String label;

  /// Parses [name] into a [PinchZoomMode], or returns `null` when unknown.
  static PinchZoomMode? tryFromName(String? name) {
    if (name == null) {
      return null;
    }
    for (final mode in values) {
      if (mode.name == name) {
        return mode;
      }
    }
    return null;
  }
}
