import '../constants/app_constants.dart';
import '../constants/layout_constants.dart';
import '../constants/string_constants.dart';
import 'fmc_exposure_format.dart';

/// Readout formatters shared by the Film Lab tactile dials.
abstract final class DialReadoutFormat {
  /// Lens aperture f-number (`1.68` → `ƒ/1.68`, `2.8` → `ƒ/2.8`).
  static String aperture(double fNumber) =>
      FmcExposureFormat.formatAperture(fNumber);

  /// Unit fraction as a whole percentage (`0.35` → `35%`).
  static String percent(double fraction) =>
      '${_wholePercent(fraction)}${StringConstants.percentSuffix}';

  /// Signed offset as a whole percentage (`0.2` → `+20%`, `-0.2` → `-20%`).
  static String signedPercent(double fraction) {
    final pct = _wholePercent(fraction);
    final sign = pct > 0 ? StringConstants.positiveSignPrefix : '';
    return '$sign$pct${StringConstants.percentSuffix}';
  }

  /// Hue angle in whole degrees (`41.6` → `42°`).
  static String degrees(double angle) =>
      '${angle.round()}${StringConstants.degreesSuffix}';

  /// Signed hue shift in whole degrees (`12.4` → `+12°`, `-8.2` → `-8°`, `0.0` → `0°`).
  static String signedDegrees(double angle) {
    final deg = angle.round();
    final sign = deg > 0 ? StringConstants.positiveSignPrefix : '';
    return '$sign$deg${StringConstants.degreesSuffix}';
  }

  /// Signed angle in tenths of a degree (`4.5` → `+4.5°`, `-2.0` → `-2.0°`, `0.0` → `0.0°`).
  static String signedTenthsDegrees(double angle) {
    const tenthsScale = 10.0;
    final roundedTenths = (angle * tenthsScale).round() / tenthsScale;
    final clean = roundedTenths == 0.0 ? 0.0 : roundedTenths;
    final sign = clean > 0.0 ? StringConstants.positiveSignPrefix : '';
    return '$sign${clean.toStringAsFixed(1)}${StringConstants.degreesSuffix}';
  }

  /// Fractional value with [AppConstants.dialReadoutDecimalPlaces] digits.
  static String decimal(double value) =>
      value.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces);

  /// Gain multiplier (`1.0` → `1.00×`).
  static String multiplier(double value) =>
      '${decimal(value)}${StringConstants.hslMultiplierSuffix}';

  static int _wholePercent(double fraction) =>
      (fraction * LayoutConstants.percentScale).round();
}
