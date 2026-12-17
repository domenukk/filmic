import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';

/// Pure bidirectional helper converting between [TactileDialRow] numeric model
/// values and human-typed inline readout strings (`35`, `35%`, `-0.7 EV`,
/// `1.25×`, `215°`, `5600K`, `f/2.8`).
abstract final class DialReadoutInputParser {
  static const double _fractionalPercentRangeMax = 2.5;
  static const double _fineStepThreshold = 0.01;
  static const String _unicodeMinus = '\u2212';
  static const String _enDash = '\u2013';
  static const String _plusMinus = '\u00B1';
  static const String _apertureGlyphPrefix = '\u0192/';
  static const String _asciiAperturePrefix = 'f/';
  static const String _asciiMultiplierSuffix = 'x';
  static const String _evSuffix = 'ev';
  static const String _kelvinSuffix = 'k';
  static const String _degWordSuffix = 'deg';

  /// Returns `true` when the dial stores a normalized unit fraction (e.g.
  /// `0.0..1.0` or `-1.0..1.0`) while displaying a `0%..100%` readout.
  static bool isFractionalPercentDial({
    required String formatted,
    required double min,
    required double max,
  }) =>
      formatted.trim().endsWith(StringConstants.percentSuffix) &&
      max <= _fractionalPercentRangeMax &&
      min >= -_fractionalPercentRangeMax;

  /// Formats [value] as a clean, unit-free numeric string suitable for
  /// pre-selecting inside an inline readout `TextField`.
  static String formatEditableSeed({
    required double value,
    required String formatted,
    required double min,
    required double max,
    double? step,
  }) {
    final trimmed = formatted.trim();
    if (isFractionalPercentDial(formatted: trimmed, min: min, max: max)) {
      final pct = value * LayoutConstants.percentScale;
      final rounded = pct.roundToDouble();
      if ((pct - rounded).abs() <= LayoutConstants.floatComparisonEpsilon) {
        return rounded.toInt().toString();
      }
      return pct.toStringAsFixed(1);
    }
    final stripped = _stripDisplayDecorations(trimmed);
    if (stripped.isNotEmpty && double.tryParse(stripped) != null) {
      return stripped;
    }
    if (step != null && step >= 1.0) {
      return value.round().toString();
    }
    if (step != null && step < _fineStepThreshold) {
      return value.toStringAsFixed(
        AppConstants.tactileDialFineStepDecimalPlaces,
      );
    }
    return value.toStringAsFixed(AppConstants.dialReadoutDecimalPlaces);
  }

  /// Parses [rawInput] entered into a dial's inline keyboard editor, applying
  /// percentage scaling when [isFractionalPercentDial] is `true`, and clamping
  /// strictly to `[min, max]`. Returns `null` for empty or malformed text.
  static double? parseUserInput(
    String rawInput, {
    required String formatted,
    required double min,
    required double max,
  }) {
    final cleaned = _stripDisplayDecorations(rawInput);
    if (cleaned.isEmpty) {
      return null;
    }
    final parsed = double.tryParse(cleaned);
    if (parsed == null || !parsed.isFinite) {
      return null;
    }
    final scaled =
        isFractionalPercentDial(formatted: formatted, min: min, max: max)
            ? parsed / LayoutConstants.percentScale
            : parsed;
    final low = min <= max ? min : max;
    final high = min <= max ? max : min;
    return scaled.clamp(low, high);
  }

  static String _stripDisplayDecorations(String raw) {
    var s = raw
        .trim()
        .replaceAll(_unicodeMinus, '-')
        .replaceAll(_enDash, '-')
        .replaceAll(',', '.')
        .replaceAll(' ', '');
    if (s.startsWith(_plusMinus)) {
      s = s.substring(_plusMinus.length);
    }
    if (s.startsWith(StringConstants.positiveSignPrefix)) {
      s = s.substring(StringConstants.positiveSignPrefix.length);
    }
    final lowerPrefix = s.toLowerCase();
    if (lowerPrefix.startsWith(_apertureGlyphPrefix)) {
      s = s.substring(_apertureGlyphPrefix.length);
    } else if (lowerPrefix.startsWith(_asciiAperturePrefix)) {
      s = s.substring(_asciiAperturePrefix.length);
    }
    for (final suffix in <String>[
      StringConstants.percentSuffix,
      StringConstants.degreesSuffix,
      StringConstants.hslMultiplierSuffix,
      _degWordSuffix,
      _evSuffix,
      _kelvinSuffix,
      _asciiMultiplierSuffix,
    ]) {
      if (s.toLowerCase().endsWith(suffix)) {
        s = s.substring(0, s.length - suffix.length);
      }
    }
    return s;
  }
}
