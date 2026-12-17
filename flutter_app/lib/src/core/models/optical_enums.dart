import 'package:flutter/material.dart';

import '../../rust/color_science/bleach_bypass.dart' as rust_bleach_bypass;
import '../../rust/color_science/cross_processing.dart'
    as rust_cross_processing;
import '../../rust/color_science/infrared.dart' as rust_infrared;
import '../../rust/color_science/solarization.dart' as rust_solarization;
import '../../rust/color_science/toning.dart' as rust_toning;
import '../../rust/optics/types.dart' as rust_optics;
import '../constants/string_constants.dart';
part 'optical_creative_enums.dart';

T _findEnumByInt<T extends Enum>(
  List<T> values,
  int Function(T) keyOf,
  int target,
  T fallback,
) {
  for (final item in values) {
    if (keyOf(item) == target) {
      return item;
    }
  }
  return fallback;
}

/// Spectral coating tint profiles for horizontal anamorphic lens flare.
enum FlareAnamorphicTint {
  cookeBlue(
    code: 0,
    label: 'Cinema Blue',
    tag: 'BLUE',
    description:
        'Classic cinema cyan/blue anamorphic coating with crisp streaks.',
    tintColor: Color(0xFF40A6FF),
  ),
  vintageAmber(
    code: 1,
    label: 'Vintage Amber',
    tag: 'AMBER',
    description:
        'Warm golden-hour amber flare reminiscent of vintage single-coated optics.',
    tintColor: Color(0xFFFFAD38),
  ),
  magentaSciFi(
    code: 2,
    label: 'Magenta Sci-Fi',
    tag: 'MAGENTA',
    description: 'Modern multi-coated iridescent magenta prism flare.',
    tintColor: Color(0xFFFF38C7),
  ),
  neutralWhite(
    code: 3,
    label: 'Neutral Silver',
    tag: 'SILVER',
    description:
        'Neutral anti-reflective broadband coating preserving scene white point.',
    tintColor: Color(0xFFE8EEF5),
  );

  const FlareAnamorphicTint({
    required this.code,
    required this.label,
    required this.tag,
    required this.description,
    required this.tintColor,
  });

  final int code;
  final String label;
  final String tag;
  final String description;
  final Color tintColor;

  static FlareAnamorphicTint fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        FlareAnamorphicTint.cookeBlue,
      );

  rust_optics.AnamorphicCoating toRust() => switch (this) {
        FlareAnamorphicTint.cookeBlue =>
          rust_optics.AnamorphicCoating.cookeBlue,
        FlareAnamorphicTint.vintageAmber =>
          rust_optics.AnamorphicCoating.vintageAmber,
        FlareAnamorphicTint.magentaSciFi =>
          rust_optics.AnamorphicCoating.magentaSciFi,
        FlareAnamorphicTint.neutralWhite =>
          rust_optics.AnamorphicCoating.neutralWhite,
      };

  static FlareAnamorphicTint fromRust(rust_optics.AnamorphicCoating coating) =>
      switch (coating) {
        rust_optics.AnamorphicCoating.cookeBlue =>
          FlareAnamorphicTint.cookeBlue,
        rust_optics.AnamorphicCoating.vintageAmber =>
          FlareAnamorphicTint.vintageAmber,
        rust_optics.AnamorphicCoating.magentaSciFi =>
          FlareAnamorphicTint.magentaSciFi,
        rust_optics.AnamorphicCoating.neutralWhite =>
          FlareAnamorphicTint.neutralWhite,
      };
}

/// Aperture diaphragm blade configurations for Fraunhofer diffraction starbursts.
enum ApertureBladeCount {
  circular(
    bladeCount: 0,
    label: 'Circular Iris',
    tag: 'CIRC',
    description:
        'Rounded iris blades yielding soft, diffuse point highlights without starburst spikes.',
    starburstRayCount: 0,
  ),
  blades5(
    bladeCount: 5,
    label: '5 Blades',
    tag: '5-PT',
    description:
        '5-blade polygonal aperture producing a 10-point diffraction starburst.',
    starburstRayCount: 10,
  ),
  blades6(
    bladeCount: 6,
    label: '6 Blades',
    tag: '6-PT',
    description:
        '6-blade hexagonal aperture producing a clean 6-point diffraction starburst.',
    starburstRayCount: 6,
  ),
  blades7(
    bladeCount: 7,
    label: '7 Blades',
    tag: '7-PT',
    description:
        '7-blade polygonal aperture producing a vivid 14-point diffraction starburst.',
    starburstRayCount: 14,
  ),
  blades8(
    bladeCount: 8,
    label: '8 Blades',
    tag: '8-PT',
    description:
        '8-blade octagonal aperture producing an 8-point diffraction starburst.',
    starburstRayCount: 8,
  ),
  blades9(
    bladeCount: 9,
    label: '9 Blades',
    tag: '9-PT',
    description:
        '9-blade cinema aperture producing an intricate 18-point diffraction starburst.',
    starburstRayCount: 18,
  );

  const ApertureBladeCount({
    required this.bladeCount,
    required this.label,
    required this.tag,
    required this.description,
    required this.starburstRayCount,
  });

  final int bladeCount;
  final String label;
  final String tag;
  final String description;
  final int starburstRayCount;

  static ApertureBladeCount fromBladeCount(int count) => _findEnumByInt(
        values,
        (v) => v.bladeCount,
        count,
        ApertureBladeCount.circular,
      );

  rust_optics.ApertureBladeCount toRust() => switch (this) {
        ApertureBladeCount.circular => rust_optics.ApertureBladeCount.circular,
        ApertureBladeCount.blades5 => rust_optics.ApertureBladeCount.five,
        ApertureBladeCount.blades6 => rust_optics.ApertureBladeCount.six,
        ApertureBladeCount.blades7 => rust_optics.ApertureBladeCount.seven,
        ApertureBladeCount.blades8 => rust_optics.ApertureBladeCount.eight,
        ApertureBladeCount.blades9 => rust_optics.ApertureBladeCount.nine,
      };

  static ApertureBladeCount fromRust(rust_optics.ApertureBladeCount count) =>
      switch (count) {
        rust_optics.ApertureBladeCount.circular => ApertureBladeCount.circular,
        rust_optics.ApertureBladeCount.five => ApertureBladeCount.blades5,
        rust_optics.ApertureBladeCount.six => ApertureBladeCount.blades6,
        rust_optics.ApertureBladeCount.seven => ApertureBladeCount.blades7,
        rust_optics.ApertureBladeCount.eight => ApertureBladeCount.blades8,
        rust_optics.ApertureBladeCount.nine => ApertureBladeCount.blades9,
      };
}

/// Anamorphic squeeze factor for live desqueeze preview and post-processing.
enum AnamorphicDesqueezeFactor {
  spherical1_0x(
    code: 0,
    factor: 1.00,
    label: '1.0x Spherical',
    shortLabel: '1.0x',
    description:
        'Standard spherical lens without anamorphic horizontal compression.',
  ),
  desqueeze1_25x(
    code: 1,
    factor: 1.25,
    label: '1.25x Anamorphic',
    shortLabel: '1.25x',
    description:
        '1.25x squeeze factor used in ultra-widescreen 70mm projection.',
  ),
  desqueeze1_33x(
    code: 2,
    factor: 1.3333334,
    label: '1.33x Anamorphic',
    shortLabel: '1.33x',
    description:
        '1.33x squeeze factor desqueezing 16:9 sensors to 2.39:1 widescreen scope.',
  ),
  desqueeze1_50x(
    code: 3,
    factor: 1.50,
    label: '1.50x Anamorphic',
    shortLabel: '1.50x',
    description:
        '1.50x squeeze factor desqueezing 3:2 sensors to 2.25:1 widescreen.',
  ),
  desqueeze1_60x(
    code: 4,
    factor: 1.60,
    label: '1.60x Anamorphic',
    shortLabel: '1.60x',
    description: '1.60x squeeze factor for modern compact anamorphic lenses.',
  ),
  desqueeze1_80x(
    code: 5,
    factor: 1.80,
    label: '1.80x Anamorphic',
    shortLabel: '1.80x',
    description: '1.80x squeeze factor for 4:3 and Open Gate sensors.',
  ),
  desqueeze2_00x(
    code: 6,
    factor: 2.00,
    label: '2.00x Classic Scope',
    shortLabel: '2.00x',
    description: '2.00x traditional full anamorphic cinema squeeze.',
  );

  const AnamorphicDesqueezeFactor({
    required this.code,
    required this.factor,
    required this.label,
    required this.shortLabel,
    required this.description,
  });

  final int code;
  final double factor;
  final String label;
  final String shortLabel;
  final String description;

  static AnamorphicDesqueezeFactor fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        AnamorphicDesqueezeFactor.spherical1_0x,
      );

  rust_optics.AnamorphicDesqueeze toRust() => switch (this) {
        AnamorphicDesqueezeFactor.spherical1_0x =>
          rust_optics.AnamorphicDesqueeze.spherical10X,
        AnamorphicDesqueezeFactor.desqueeze1_25x =>
          rust_optics.AnamorphicDesqueeze.desqueeze125X,
        AnamorphicDesqueezeFactor.desqueeze1_33x =>
          rust_optics.AnamorphicDesqueeze.desqueeze133X,
        AnamorphicDesqueezeFactor.desqueeze1_50x =>
          rust_optics.AnamorphicDesqueeze.desqueeze150X,
        AnamorphicDesqueezeFactor.desqueeze1_60x =>
          rust_optics.AnamorphicDesqueeze.desqueeze160X,
        AnamorphicDesqueezeFactor.desqueeze1_80x =>
          rust_optics.AnamorphicDesqueeze.desqueeze180X,
        AnamorphicDesqueezeFactor.desqueeze2_00x =>
          rust_optics.AnamorphicDesqueeze.desqueeze200X,
      };

  static AnamorphicDesqueezeFactor fromRust(
    rust_optics.AnamorphicDesqueeze desqueeze,
  ) =>
      switch (desqueeze) {
        rust_optics.AnamorphicDesqueeze.spherical10X =>
          AnamorphicDesqueezeFactor.spherical1_0x,
        rust_optics.AnamorphicDesqueeze.desqueeze125X =>
          AnamorphicDesqueezeFactor.desqueeze1_25x,
        rust_optics.AnamorphicDesqueeze.desqueeze133X =>
          AnamorphicDesqueezeFactor.desqueeze1_33x,
        rust_optics.AnamorphicDesqueeze.desqueeze150X =>
          AnamorphicDesqueezeFactor.desqueeze1_50x,
        rust_optics.AnamorphicDesqueeze.desqueeze160X =>
          AnamorphicDesqueezeFactor.desqueeze1_60x,
        rust_optics.AnamorphicDesqueeze.desqueeze180X =>
          AnamorphicDesqueezeFactor.desqueeze1_80x,
        rust_optics.AnamorphicDesqueeze.desqueeze200X =>
          AnamorphicDesqueezeFactor.desqueeze2_00x,
      };
}

/// Cinematic aspect ratio framing masks for composition and cropping.
enum FramingAspectRatio {
  openGate(
    code: 0,
    targetAspect: 0.0,
    label: 'Open Gate (Full Sensor)',
    shortLabel: 'Off',
    description: 'Full uncropped active sensor area.',
  ),
  ratio16x9(
    code: 1,
    targetAspect: 16.0 / 9.0,
    label: '16:9 Television Widescreen',
    shortLabel: '16:9',
    description: 'Standard HDTV 1.778:1 broadcast aspect ratio.',
  ),
  ratio1_85x1(
    code: 2,
    targetAspect: 1.85,
    label: '1.85:1 Academy Flat',
    shortLabel: '1.85',
    description: 'Standard North American theatrical widescreen.',
  ),
  ratio2_35x1(
    code: 3,
    targetAspect: 2.35,
    label: '2.35:1 Classic Scope',
    shortLabel: '2.35',
    description: 'Vintage anamorphic scope standard prior to 1970.',
  ),
  ratio2_39x1(
    code: 4,
    targetAspect: 2.39,
    label: '2.39:1 Anamorphic Scope',
    shortLabel: '2.39',
    description: 'Modern SMPTE theatrical anamorphic widescreen standard.',
  ),
  ratio2_76x1(
    code: 5,
    targetAspect: 2.76,
    label: '2.76:1 Ultra Anamorphic 70',
    shortLabel: '2.76',
    description: 'Ultra-wide 70mm anamorphic format.',
  ),
  ratio1_66x1(
    code: 6,
    targetAspect: 5.0 / 3.0,
    label: '1.66:1 European Flat',
    shortLabel: '1.66',
    description: 'Classic European theatrical widescreen ratio.',
  ),
  ratio1_375x1(
    code: 7,
    targetAspect: 1.375,
    label: '1.375:1 Academy Standard',
    shortLabel: '1.375',
    description: 'Classical Hollywood 35mm sound film standard.',
  ),
  ratio1x1(
    code: 8,
    targetAspect: 1.00,
    label: '1:1 Square Format',
    shortLabel: '1:1',
    description: 'Medium format 6x6 square ratio.',
  ),
  ratio4x5(
    code: 9,
    targetAspect: 0.80,
    label: '4:5 Large Format Portrait',
    shortLabel: '4:5',
    description: 'Standard 4x5 large format sheet film portrait ratio.',
  ),
  ratio65x24(
    code: 10,
    targetAspect: 65.0 / 24.0,
    label: '65:24 Ultra-Wide Panorama',
    shortLabel: '65:24',
    description: 'Panoramic 65:24 medium-wide 35mm dual-frame ratio.',
  ),
  ratio3x2(
    code: 11,
    targetAspect: 3.0 / 2.0,
    label: '3:2 Classic 35mm Still',
    shortLabel: '3:2',
    description: 'Classic 36x24mm 135 full-frame still film ratio.',
  ),
  ratio4x3(
    code: 12,
    targetAspect: 4.0 / 3.0,
    label: '4:3 Medium Format',
    shortLabel: '4:3',
    description:
        'Classic 645 medium format and native four-thirds sensor ratio.',
  );

  const FramingAspectRatio({
    required this.code,
    required this.targetAspect,
    required this.label,
    required this.shortLabel,
    required this.description,
  });

  final int code;
  final double targetAspect;
  final String label;
  final String shortLabel;
  final String description;

  static FramingAspectRatio fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        FramingAspectRatio.openGate,
      );

  rust_optics.FramingAspectRatio toRust() => switch (this) {
        FramingAspectRatio.openGate => rust_optics.FramingAspectRatio.openGate,
        FramingAspectRatio.ratio16x9 =>
          rust_optics.FramingAspectRatio.ratio16X9,
        FramingAspectRatio.ratio1_85x1 =>
          rust_optics.FramingAspectRatio.ratio185X1,
        FramingAspectRatio.ratio2_35x1 =>
          rust_optics.FramingAspectRatio.ratio235X1,
        FramingAspectRatio.ratio2_39x1 =>
          rust_optics.FramingAspectRatio.ratio239X1,
        FramingAspectRatio.ratio2_76x1 =>
          rust_optics.FramingAspectRatio.ratio276X1,
        FramingAspectRatio.ratio1_66x1 =>
          rust_optics.FramingAspectRatio.ratio166X1,
        FramingAspectRatio.ratio1_375x1 =>
          rust_optics.FramingAspectRatio.ratio1375X1,
        FramingAspectRatio.ratio1x1 => rust_optics.FramingAspectRatio.ratio1X1,
        FramingAspectRatio.ratio4x5 => rust_optics.FramingAspectRatio.ratio4X5,
        FramingAspectRatio.ratio65x24 =>
          rust_optics.FramingAspectRatio.ratio65X24,
        FramingAspectRatio.ratio3x2 => rust_optics.FramingAspectRatio.ratio3X2,
        FramingAspectRatio.ratio4x3 => rust_optics.FramingAspectRatio.ratio4X3,
      };

  static FramingAspectRatio fromRust(rust_optics.FramingAspectRatio ratio) =>
      switch (ratio) {
        rust_optics.FramingAspectRatio.openGate => FramingAspectRatio.openGate,
        rust_optics.FramingAspectRatio.ratio16X9 =>
          FramingAspectRatio.ratio16x9,
        rust_optics.FramingAspectRatio.ratio185X1 =>
          FramingAspectRatio.ratio1_85x1,
        rust_optics.FramingAspectRatio.ratio235X1 =>
          FramingAspectRatio.ratio2_35x1,
        rust_optics.FramingAspectRatio.ratio239X1 =>
          FramingAspectRatio.ratio2_39x1,
        rust_optics.FramingAspectRatio.ratio276X1 =>
          FramingAspectRatio.ratio2_76x1,
        rust_optics.FramingAspectRatio.ratio166X1 =>
          FramingAspectRatio.ratio1_66x1,
        rust_optics.FramingAspectRatio.ratio1375X1 =>
          FramingAspectRatio.ratio1_375x1,
        rust_optics.FramingAspectRatio.ratio1X1 => FramingAspectRatio.ratio1x1,
        rust_optics.FramingAspectRatio.ratio4X5 => FramingAspectRatio.ratio4x5,
        rust_optics.FramingAspectRatio.ratio65X24 =>
          FramingAspectRatio.ratio65x24,
        rust_optics.FramingAspectRatio.ratio3X2 => FramingAspectRatio.ratio3x2,
        rust_optics.FramingAspectRatio.ratio4X3 => FramingAspectRatio.ratio4x3,
      };
}

/// Translucent or solid matte shading mode for out-of-frame framing areas.
enum FramingMaskOpacity {
  solid100(
    code: 0,
    alpha: 1.00,
    label: '100% Solid Black Matte',
    shortLabel: 'Solid',
    description: 'Fully opaque black bars cropping the active picture area.',
  ),
  matte75(
    code: 1,
    alpha: 0.75,
    label: '75% Dark Translucent Matte',
    shortLabel: '75%',
    description: 'Dark translucent shading outside framing bounds.',
  ),
  matte50(
    code: 2,
    alpha: 0.50,
    label: '50% Studio Translucent Matte',
    shortLabel: '50%',
    description: 'Medium translucent shading allowing out-of-frame monitoring.',
  ),
  linesOnly(
    code: 3,
    alpha: 0.00,
    label: '0% Lines Only (Guide Grid)',
    shortLabel: 'Lines',
    description: 'Transparent picture area with frame line boundary guides.',
  );

  const FramingMaskOpacity({
    required this.code,
    required this.alpha,
    required this.label,
    required this.shortLabel,
    required this.description,
  });

  final int code;
  final double alpha;
  final String label;
  final String shortLabel;
  final String description;

  static FramingMaskOpacity fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        FramingMaskOpacity.solid100,
      );

  rust_optics.FramingMaskOpacity toRust() => switch (this) {
        FramingMaskOpacity.solid100 => rust_optics.FramingMaskOpacity.solid100,
        FramingMaskOpacity.matte75 => rust_optics.FramingMaskOpacity.matte75,
        FramingMaskOpacity.matte50 => rust_optics.FramingMaskOpacity.matte50,
        FramingMaskOpacity.linesOnly =>
          rust_optics.FramingMaskOpacity.linesOnly,
      };

  static FramingMaskOpacity fromRust(rust_optics.FramingMaskOpacity opacity) =>
      switch (opacity) {
        rust_optics.FramingMaskOpacity.solid100 => FramingMaskOpacity.solid100,
        rust_optics.FramingMaskOpacity.matte75 => FramingMaskOpacity.matte75,
        rust_optics.FramingMaskOpacity.matte50 => FramingMaskOpacity.matte50,
        rust_optics.FramingMaskOpacity.linesOnly =>
          FramingMaskOpacity.linesOnly,
      };
}

/// Classical chemical darkroom print toning agents.
enum ChemicalTonerType {
  none(
    code: 0,
    label: 'None (Neutral Silver)',
    shortLabel: 'Neutral',
    tag: 'AG',
    description:
        'Pure neutral metallic silver emulsion without chemical bath toner.',
    accentColor: Color(0xFFD0D7DE),
  ),
  selenium(
    code: 1,
    label: 'Selenium',
    shortLabel: 'Selenium',
    tag: 'SE',
    description:
        'Archival ammonium selenite toner cooling deep blacks to deep plum/eggplant.',
    accentColor: Color(0xFF9E7A8A),
  ),
  sepia(
    code: 2,
    label: 'Sepia',
    shortLabel: 'Sepia',
    tag: 'SEPIA',
    description:
        'Sodium sulfide bleach & tone converting silver to warm golden-brown silver sulfide.',
    accentColor: Color(0xFFB57C48),
  ),
  cyanotype(
    code: 3,
    label: 'Cyanotype',
    shortLabel: 'Cyanotype',
    tag: 'FE',
    description:
        'Ferric ammonium citrate & potassium ferricyanide creating deep Prussian blue shadows.',
    accentColor: Color(0xFF2E6B9E),
  ),
  platinumPalladium(
    code: 4,
    label: 'Platinum',
    shortLabel: 'Platinum',
    tag: 'PT/PD',
    description:
        'Archival noble metal print with velvety warm matte shadows and extended tonal gradations.',
    accentColor: Color(0xFF8C867A),
  ),
  goldChloride(
    code: 5,
    label: 'Gold',
    shortLabel: 'Gold',
    tag: 'AU',
    description:
        'Gold protective toner cooling highlights to slate blue and warming midtones.',
    accentColor: Color(0xFFD4AF37),
  );

  const ChemicalTonerType({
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

  static ChemicalTonerType fromCode(int code) => _findEnumByInt(
        values,
        (v) => v.code,
        code,
        ChemicalTonerType.none,
      );

  rust_toning.DarkroomToner toRust() => switch (this) {
        ChemicalTonerType.none => rust_toning.DarkroomToner.none,
        ChemicalTonerType.selenium => rust_toning.DarkroomToner.selenium,
        ChemicalTonerType.sepia => rust_toning.DarkroomToner.sepia,
        ChemicalTonerType.cyanotype => rust_toning.DarkroomToner.cyanotype,
        ChemicalTonerType.platinumPalladium =>
          rust_toning.DarkroomToner.platinumPalladium,
        ChemicalTonerType.goldChloride =>
          rust_toning.DarkroomToner.goldChloride,
      };

  static ChemicalTonerType fromRust(rust_toning.DarkroomToner toner) =>
      switch (toner) {
        rust_toning.DarkroomToner.none => ChemicalTonerType.none,
        rust_toning.DarkroomToner.selenium => ChemicalTonerType.selenium,
        rust_toning.DarkroomToner.sepia => ChemicalTonerType.sepia,
        rust_toning.DarkroomToner.cyanotype => ChemicalTonerType.cyanotype,
        rust_toning.DarkroomToner.platinumPalladium =>
          ChemicalTonerType.platinumPalladium,
        rust_toning.DarkroomToner.goldChloride =>
          ChemicalTonerType.goldChloride,
      };
}
