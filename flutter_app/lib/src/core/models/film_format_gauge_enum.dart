import '../../rust/presets.dart' as rust_presets;
import '../constants/string_constants.dart';

/// Physical film gate format selector matching Rust `FilmFormatGauge::from_recipe_code(0..=6)` 1:1.
///
/// Code `0` ([stockDefault]) delegates physical grain scaling to the active `FilmStockPreset`'s
/// native gate dimension; codes `1..=6` explicitly override the emulsion format from Super 8
/// (`5.79 mm`) up to 4×5 Large Format sheet film (`127.0 mm`).
enum FilmFormatGaugeOption {
  stockDefault(
    code: 0,
    shortLabel: StringConstants.filmFormatAutoShort,
    label: StringConstants.filmFormatAutoLabel,
    gateLongEdgeMm: 0.0,
  ),
  super8(
    code: 1,
    shortLabel: StringConstants.filmFormatSuper8Short,
    label: StringConstants.filmFormatSuper8Label,
    gateLongEdgeMm: 5.79,
  ),
  halfFrame18x24(
    code: 2,
    shortLabel: StringConstants.filmFormatHalfShort,
    label: StringConstants.filmFormatHalfLabel,
    gateLongEdgeMm: 24.0,
  ),
  fullFrame35mm(
    code: 3,
    shortLabel: StringConstants.filmFormat35mmShort,
    label: StringConstants.filmFormat35mmLabel,
    gateLongEdgeMm: 36.0,
  ),
  medium6x45(
    code: 4,
    shortLabel: StringConstants.filmFormat645Short,
    label: StringConstants.filmFormat645Label,
    gateLongEdgeMm: 56.0,
  ),
  medium6x7(
    code: 5,
    shortLabel: StringConstants.filmFormat6x7Short,
    label: StringConstants.filmFormat6x7Label,
    gateLongEdgeMm: 70.0,
  ),
  large4x5(
    code: 6,
    shortLabel: StringConstants.filmFormat4x5Short,
    label: StringConstants.filmFormat4x5Label,
    gateLongEdgeMm: 127.0,
  );

  const FilmFormatGaugeOption({
    required this.code,
    required this.shortLabel,
    required this.label,
    required this.gateLongEdgeMm,
  });

  /// Canonical `0..=6` `FilmRecipe.filmFormatGauge` integer code.
  final int code;

  /// Compact pill segment label (`Auto`, `8mm`, `Half`, `35mm`, `645`, `6×7`, `4×5`).
  final String shortLabel;

  /// Human-readable photographic format title.
  final String label;

  /// Physical gate long-edge width in millimeters (`0.0` when [stockDefault]).
  final double gateLongEdgeMm;

  /// Whether this option delegates physical gate sizing to the active film stock.
  bool get isStockDefault => switch (this) {
        FilmFormatGaugeOption.stockDefault => true,
        FilmFormatGaugeOption.super8 ||
        FilmFormatGaugeOption.halfFrame18x24 ||
        FilmFormatGaugeOption.fullFrame35mm ||
        FilmFormatGaugeOption.medium6x45 ||
        FilmFormatGaugeOption.medium6x7 ||
        FilmFormatGaugeOption.large4x5 =>
          false,
      };

  /// Resolves a `FilmRecipe.filmFormatGauge` code (`0..=6`) to its strongly-typed
  /// [FilmFormatGaugeOption], mapping out-of-range codes to [stockDefault] to match
  /// Rust `FilmFormatGauge::from_recipe_code` + `sanitize()`.
  static FilmFormatGaugeOption fromCode(int code) {
    for (final option in values) {
      if (option.code == code) {
        return option;
      }
    }
    return FilmFormatGaugeOption.stockDefault;
  }

  rust_presets.FilmFormatGauge toRust() => switch (this) {
        FilmFormatGaugeOption.stockDefault =>
          rust_presets.FilmFormatGauge.stockDefault,
        FilmFormatGaugeOption.super8 => rust_presets.FilmFormatGauge.super8,
        FilmFormatGaugeOption.halfFrame18x24 =>
          rust_presets.FilmFormatGauge.halfFrame18X24,
        FilmFormatGaugeOption.fullFrame35mm =>
          rust_presets.FilmFormatGauge.fullFrame35Mm,
        FilmFormatGaugeOption.medium6x45 =>
          rust_presets.FilmFormatGauge.medium6X45,
        FilmFormatGaugeOption.medium6x7 =>
          rust_presets.FilmFormatGauge.medium6X7,
        FilmFormatGaugeOption.large4x5 => rust_presets.FilmFormatGauge.large4X5,
      };

  static FilmFormatGaugeOption fromRust(rust_presets.FilmFormatGauge gauge) =>
      switch (gauge) {
        rust_presets.FilmFormatGauge.stockDefault =>
          FilmFormatGaugeOption.stockDefault,
        rust_presets.FilmFormatGauge.super8 => FilmFormatGaugeOption.super8,
        rust_presets.FilmFormatGauge.halfFrame18X24 =>
          FilmFormatGaugeOption.halfFrame18x24,
        rust_presets.FilmFormatGauge.fullFrame35Mm =>
          FilmFormatGaugeOption.fullFrame35mm,
        rust_presets.FilmFormatGauge.medium6X45 =>
          FilmFormatGaugeOption.medium6x45,
        rust_presets.FilmFormatGauge.medium6X7 =>
          FilmFormatGaugeOption.medium6x7,
        rust_presets.FilmFormatGauge.large4X5 => FilmFormatGaugeOption.large4x5,
      };
}
