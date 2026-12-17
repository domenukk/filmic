import '../../rust/recipe.dart';
import '../constants/app_constants.dart';
import '../constants/layout_constants.dart';
import 'camera_enums.dart';
import 'recipe_extensions.dart';

/// Strongly-typed Wave S57 accessors and immutable mutators on [FilmRecipe]
/// for 8-band OKLCH hue shifts, physical film format gauge, Richardson-Lucy
/// capture detail, DIR coupler edge acutance, negative scan inversion, and
/// horizon / perspective keystone geometry.
extension FilmRecipeS57ControlsX on FilmRecipe {
  /// Reads the hue shift in degrees (`[-30.0, 30.0]`) for a specific [HslColorBand].
  double hueForBand(HslColorBand band) => switch (band) {
        HslColorBand.reds => hslHueRed,
        HslColorBand.oranges => hslHueOrange,
        HslColorBand.yellows => hslHueYellow,
        HslColorBand.greens => hslHueGreen,
        HslColorBand.cyans => hslHueAqua,
        HslColorBand.blues => hslHueBlue,
        HslColorBand.purples => hslHuePurple,
        HslColorBand.magentas => hslHueMagenta,
      };

  /// Returns a copy of this [FilmRecipe] with the updated hue shift (`[-30.0, 30.0]°`) for [band].
  FilmRecipe withBandHue(HslColorBand band, double degrees) => switch (band) {
        HslColorBand.reds => copyWith(hslHueRed: degrees),
        HslColorBand.oranges => copyWith(hslHueOrange: degrees),
        HslColorBand.yellows => copyWith(hslHueYellow: degrees),
        HslColorBand.greens => copyWith(hslHueGreen: degrees),
        HslColorBand.cyans => copyWith(hslHueAqua: degrees),
        HslColorBand.blues => copyWith(hslHueBlue: degrees),
        HslColorBand.purples => copyWith(hslHuePurple: degrees),
        HslColorBand.magentas => copyWith(hslHueMagenta: degrees),
      };

  /// Whether [band] has a non-zero Hue, Saturation, or Luminance adjustment.
  bool isBandModified(
    HslColorBand band, {
    double hueEpsilon = LayoutConstants.hslHueActiveEpsilonDeg,
    double offsetEpsilon = LayoutConstants.floatComparisonEpsilon,
  }) =>
      hueForBand(band).abs() > hueEpsilon ||
      saturationForBand(band).abs() > offsetEpsilon ||
      luminanceForBand(band).abs() > offsetEpsilon;

  /// Strongly-typed physical film gate format (`Auto`, `8mm`, `Half`, `35mm`, `645`, `6×7`, `4×5`).
  FilmFormatGaugeOption get typedFilmFormatGauge =>
      FilmFormatGaugeOption.fromRust(filmFormatGauge);

  /// Returns a copy of this [FilmRecipe] with the physical [FilmFormatGaugeOption] updated.
  FilmRecipe withFilmFormatGauge(FilmFormatGaugeOption gauge) =>
      copyWith(filmFormatGauge: gauge.toRust());

  /// Returns a copy of this [FilmRecipe] with DIR coupler interlayer edge acutance (`[0.0, 1.0]`) updated.
  FilmRecipe withDirCouplerStrength(double strength) =>
      copyWith(dirCouplerStrength: strength);

  /// Returns a copy of this [FilmRecipe] with negative film scan inversion toggled.
  FilmRecipe withNegativeScanInversion(bool enabled) =>
      copyWith(negativeScanInversion: enabled);

  /// Returns a copy of this [FilmRecipe] with Richardson-Lucy capture detail (`[0.0, 1.0]`) updated.
  FilmRecipe withCaptureSharpening(double strength) =>
      copyWith(captureSharpening: strength);

  /// Returns a copy of this [FilmRecipe] with horizon straighten angle (`[-15.0, 15.0]°`) updated.
  FilmRecipe withHorizonRollDeg(double degrees) =>
      copyWith(horizonRollDeg: degrees);

  /// Returns a copy of this [FilmRecipe] with vertical keystone tilt (`[-0.5, 0.5]`) updated.
  FilmRecipe withKeystonePitch(double pitch) => copyWith(keystonePitch: pitch);

  /// Returns a copy of this [FilmRecipe] with horizontal keystone tilt (`[-0.5, 0.5]`) updated.
  FilmRecipe withKeystoneYaw(double yaw) => copyWith(keystoneYaw: yaw);

  /// Whether any horizon straighten or vertical/horizontal keystone tilt is active.
  bool get hasPerspectiveAdjustment =>
      horizonRollDeg.abs() > LayoutConstants.floatComparisonEpsilon ||
      keystonePitch.abs() > LayoutConstants.floatComparisonEpsilon ||
      keystoneYaw.abs() > LayoutConstants.floatComparisonEpsilon;

  /// Resets horizon roll, vertical tilt, and horizontal tilt to `0.0`.
  FilmRecipe resetPerspectiveAndHorizon() => copyWith(
        horizonRollDeg: 0.0,
        keystonePitch: 0.0,
        keystoneYaw: 0.0,
      );

  /// Whether a non-zero Film Sim AWB warmth or tint shift is configured.
  bool get hasCustomAwbShift =>
      awbShiftKelvin.abs() > LayoutConstants.floatComparisonEpsilon ||
      awbShiftTint.abs() > LayoutConstants.floatComparisonEpsilon;

  /// Effective white-balance temperature in Kelvin matching Rust `effective_temperature_k()`.
  double get effectiveTemperatureK {
    if (smartAwb) {
      final shift = awbShiftKelvin.isFinite
          ? awbShiftKelvin.clamp(
              AppConstants.minAwbShiftKelvin,
              AppConstants.maxAwbShiftKelvin,
            )
          : 0.0;
      return (AppConstants.defaultTemperatureK + shift).clamp(
        AppConstants.minTemperatureK,
        AppConstants.maxTemperatureK,
      );
    }
    return temperature.isFinite
        ? temperature.clamp(
            AppConstants.minTemperatureK,
            AppConstants.maxTemperatureK,
          )
        : AppConstants.defaultTemperatureK;
  }

  /// Returns a copy of this [FilmRecipe] with [LensCorrectionMode] updated.
  FilmRecipe withLensCorrection(LensCorrectionMode mode) =>
      copyWith(lensCorrection: mode);

  /// Returns a copy of this [FilmRecipe] with axial/purple-green defringe (`[0.0, 1.0]`) updated.
  FilmRecipe withDefringeAmount(double amount) =>
      copyWith(defringeAmount: amount);

  /// Returns a copy of this [FilmRecipe] with Nyquist chroma moiré suppression (`[0.0, 1.0]`) updated.
  FilmRecipe withMoireSuppression(double amount) =>
      copyWith(moireSuppression: amount);

  /// Returns a copy of this [FilmRecipe] with optical glass diffusion (`[0.0, 1.0]`) updated.
  FilmRecipe withDiffusionAmount(double amount) =>
      copyWith(diffusionAmount: amount);

  /// Returns a copy of this [FilmRecipe] with atmospheric dehaze / veil (`[-0.5, 1.0]`) updated.
  FilmRecipe withDehazeAmount(double amount) => copyWith(dehazeAmount: amount);

  /// Returns a copy of this [FilmRecipe] with restrained Filmic highlight headroom (`[0.0, 2.0] EV`) updated.
  FilmRecipe withHdrHeadroom(double stops) => copyWith(
        hdrHeadroom: stops.isFinite
            ? stops.clamp(
                AppConstants.minFilmicHdrHeadroomStops,
                AppConstants.maxFilmicHdrHeadroomStops,
              )
            : AppConstants.minFilmicHdrHeadroomStops,
      );
}
