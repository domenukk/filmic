import '../constants/string_constants.dart';

/// Centralized photographic aperture and exposure readout formatting (`B10`).
///
/// Formats exact hundredths (`1.68 -> ƒ/1.68`, `1.05 -> ƒ/1.05`) when the
/// hundredths digit is non-zero, and tenths (`2.80 -> ƒ/2.8`, `2.00 -> ƒ/2.0`,
/// `1.80 -> ƒ/1.8`) when the hundredths digit is zero — never rounding `1.68`
/// to `1.7`.
abstract final class FmcExposureFormat {
  static const double _hundredthsScale = 100.0;
  static const int _wholeDivisor = 100;
  static const int _tenthsDivisor = 10;
  static const int _hundredthsPadWidth = 2;
  static const String _zeroPadChar = '0';

  /// Formats positive [fNumber] digits without the `ƒ/` prefix (`1.68`, `2.8`, `2.0`).
  static String formatFNumberDigits(double fNumber) {
    final safeFNumber = fNumber.isFinite && fNumber > 0.0 ? fNumber : 0.0;
    final totalHundredths = (safeFNumber * _hundredthsScale).round();
    final whole = totalHundredths ~/ _wholeDivisor;
    final hundredths = totalHundredths % _wholeDivisor;
    if (hundredths % _tenthsDivisor == 0) {
      return '$whole.${hundredths ~/ _tenthsDivisor}';
    }
    final padded = hundredths.toString().padLeft(
          _hundredthsPadWidth,
          _zeroPadChar,
        );
    return '$whole.$padded';
  }

  /// Formats [fNumber] with the `ƒ/` prefix (`1.68 -> ƒ/1.68`, `2.80 -> ƒ/2.8`).
  static String formatAperture(double fNumber) =>
      '${StringConstants.aperturePrefix}${formatFNumberDigits(fNumber)}';

  /// Formats [fNumber] when finite and positive, or returns `null` when absent.
  static String? tryFormatAperture(double? fNumber) {
    if (fNumber == null || !fNumber.isFinite || fNumber <= 0.0) {
      return null;
    }
    return formatAperture(fNumber);
  }
}
