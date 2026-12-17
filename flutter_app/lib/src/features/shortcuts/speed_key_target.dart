import 'package:flutter/services.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../rust/recipe.dart';

const double _minUnitValue = 0.0;
const double _maxUnitValue = 1.0;
const double _minSignedUnitValue = -1.0;
const double _maxSignedUnitValue = 1.0;

const double _exposureWheelStepEv = 0.1;
const double _contrastWheelStep = 0.05;
const double _temperatureWheelStepK = 100.0;
const double _tintWheelStep = 5.0;
const double _unitWheelStep = 0.02;
const double _signedUnitWheelStep = 0.04;
const double _saturationWheelStep = 0.05;
const double _dehazeWheelStep = 0.05;

const double _evZeroDisplayEpsilon = 0.005;
const double _signedZeroDisplayEpsilon = 0.005;
const double _tintIntegerEpsilon = 0.05;
const double _kelvinIntegerEpsilon = 0.05;
const int _tintFractionalDigits = 1;
const String _negativeSignPrefix = '-';
const String _kelvinUnitSuffix = 'K';

/// Ergonomic 3-row (`1 2 3 4`, `Q W E R`, `A S D F`) hold-key speed-edit target
/// mapping left-hand keyboard keys to canonical [FilmRecipe] parameters.
enum SpeedKeyTarget {
  exposure(
    logicalKey: LogicalKeyboardKey.digit1,
    shiftedDigitPhysicalKey: PhysicalKeyboardKey.digit1,
    keyCap: '1',
    label: FilmicFilmLabStrings.toneExposureLabel,
    minValue: AppConstants.minExposureCompEv,
    maxValue: AppConstants.maxExposureCompEv,
    wheelStep: _exposureWheelStepEv,
  ),
  contrast(
    logicalKey: LogicalKeyboardKey.digit2,
    shiftedDigitPhysicalKey: PhysicalKeyboardKey.digit2,
    keyCap: '2',
    label: FilmicFilmLabStrings.toneContrastLabel,
    minValue: AppConstants.minContrast,
    maxValue: AppConstants.maxContrast,
    wheelStep: _contrastWheelStep,
  ),
  temperature(
    logicalKey: LogicalKeyboardKey.digit3,
    shiftedDigitPhysicalKey: PhysicalKeyboardKey.digit3,
    keyCap: '3',
    label: StringConstants.hslTempLabel,
    minValue: AppConstants.minTemperatureK,
    maxValue: AppConstants.maxTemperatureK,
    wheelStep: _temperatureWheelStepK,
  ),
  tint(
    logicalKey: LogicalKeyboardKey.digit4,
    shiftedDigitPhysicalKey: PhysicalKeyboardKey.digit4,
    keyCap: '4',
    label: FilmicFilmLabStrings.hslTintLabel,
    minValue: AppConstants.minTint,
    maxValue: AppConstants.maxTint,
    wheelStep: _tintWheelStep,
  ),
  highlightRolloff(
    logicalKey: LogicalKeyboardKey.keyQ,
    keyCap: 'Q',
    label: FilmicFilmLabStrings.toneHighlightsLabel,
    minValue: _minUnitValue,
    maxValue: _maxUnitValue,
    wheelStep: _unitWheelStep,
  ),
  shadowLift(
    logicalKey: LogicalKeyboardKey.keyW,
    keyCap: 'W',
    label: FilmicFilmLabStrings.toneShadowsLabel,
    minValue: _minSignedUnitValue,
    maxValue: _maxSignedUnitValue,
    wheelStep: _signedUnitWheelStep,
  ),
  hdToe(
    logicalKey: LogicalKeyboardKey.keyE,
    keyCap: 'E',
    label: StringConstants.speedKeyToeLabel,
    minValue: _minSignedUnitValue,
    maxValue: _maxSignedUnitValue,
    wheelStep: _signedUnitWheelStep,
  ),
  hdShoulder(
    logicalKey: LogicalKeyboardKey.keyR,
    keyCap: 'R',
    label: StringConstants.speedKeyShoulderLabel,
    minValue: _minSignedUnitValue,
    maxValue: _maxSignedUnitValue,
    wheelStep: _signedUnitWheelStep,
  ),
  saturation(
    logicalKey: LogicalKeyboardKey.keyA,
    keyCap: 'A',
    label: FilmicFilmLabStrings.hslSaturationLabel,
    minValue: AppConstants.minSaturation,
    maxValue: AppConstants.maxSaturation,
    wheelStep: _saturationWheelStep,
  ),
  clarity(
    logicalKey: LogicalKeyboardKey.keyS,
    keyCap: 'S',
    label: FilmicFilmLabStrings.opticsClarityLabel,
    minValue: _minSignedUnitValue,
    maxValue: _maxSignedUnitValue,
    wheelStep: _signedUnitWheelStep,
  ),
  dehaze(
    logicalKey: LogicalKeyboardKey.keyD,
    keyCap: 'D',
    label: FilmicFilmLabStrings.opticsDehazeLabel,
    minValue: AppConstants.minDehazeAmount,
    maxValue: AppConstants.maxDehazeAmount,
    wheelStep: _dehazeWheelStep,
  ),
  grain(
    logicalKey: LogicalKeyboardKey.keyF,
    keyCap: 'F',
    label: StringConstants.speedKeyGrainLabel,
    minValue: _minUnitValue,
    maxValue: _maxUnitValue,
    wheelStep: _unitWheelStep,
  );

  const SpeedKeyTarget({
    required this.logicalKey,
    this.shiftedDigitPhysicalKey,
    required this.keyCap,
    required this.label,
    required this.minValue,
    required this.maxValue,
    required this.wheelStep,
  });

  final LogicalKeyboardKey logicalKey;
  final PhysicalKeyboardKey? shiftedDigitPhysicalKey;
  final String keyCap;
  final String label;
  final double minValue;
  final double maxValue;
  final double wheelStep;

  /// Total numeric span of this parameter (`maxValue - minValue`).
  double get span => maxValue - minValue;

  /// Resolves a [SpeedKeyTarget] from [logicalKey], or `null` when unbound.
  static SpeedKeyTarget? fromLogicalKey(LogicalKeyboardKey logicalKey) {
    for (final target in values) {
      if (target.logicalKey == logicalKey) {
        return target;
      }
    }
    return null;
  }

  /// Resolves a [SpeedKeyTarget] from a hardware [KeyEvent], matching
  /// [KeyEvent.logicalKey] across all 12 targets first and falling back to
  /// [KeyEvent.physicalKey] strictly for shifted number-row keys (`1–4`).
  static SpeedKeyTarget? fromKeyEvent(KeyEvent event) {
    final byLogical = fromLogicalKey(event.logicalKey);
    if (byLogical != null) {
      return byLogical;
    }
    if (!HardwareKeyboard.instance.isShiftPressed) {
      return null;
    }
    return switch (event.physicalKey) {
      PhysicalKeyboardKey.digit1 => SpeedKeyTarget.exposure,
      PhysicalKeyboardKey.digit2 => SpeedKeyTarget.contrast,
      PhysicalKeyboardKey.digit3 => SpeedKeyTarget.temperature,
      PhysicalKeyboardKey.digit4 => SpeedKeyTarget.tint,
      _ => null,
    };
  }

  /// Returns `true` when [event] corresponds to this target's logical key or
  /// the [activePhysicalKey] captured when the hold began (resilient to `Shift`
  /// toggling mid-hold without conflating non-QWERTY letter keys).
  bool matchesKeyEvent(
    KeyEvent event, {
    PhysicalKeyboardKey? activePhysicalKey,
  }) =>
      event.logicalKey == logicalKey ||
      (activePhysicalKey != null
          ? event.physicalKey == activePhysicalKey
          : (shiftedDigitPhysicalKey != null &&
              event.physicalKey == shiftedDigitPhysicalKey));

  /// Reads this parameter's effective current numeric value from [recipe].
  double readValue(FilmRecipe recipe) => switch (this) {
        SpeedKeyTarget.exposure => recipe.exposureCompensation,
        SpeedKeyTarget.contrast => recipe.contrast,
        SpeedKeyTarget.temperature => recipe.effectiveTemperatureK,
        SpeedKeyTarget.tint =>
          recipe.smartAwb ? recipe.awbShiftTint : recipe.tint,
        SpeedKeyTarget.highlightRolloff => recipe.highlightRolloff,
        SpeedKeyTarget.shadowLift => recipe.shadowLift,
        SpeedKeyTarget.hdToe => recipe.hdToe,
        SpeedKeyTarget.hdShoulder => recipe.hdShoulder,
        SpeedKeyTarget.saturation => recipe.saturation,
        SpeedKeyTarget.clarity => recipe.clarity,
        SpeedKeyTarget.dehaze => recipe.dehazeAmount,
        SpeedKeyTarget.grain => recipe.grainAmount,
      }
          .clamp(minValue, maxValue);

  /// Normalized `[0.0, 1.0]` position of this parameter on [recipe].
  double normalizedValue(FilmRecipe recipe) =>
      ((readValue(recipe) - minValue) / span).clamp(0.0, 1.0);

  /// Whether this target expands bi-directionally around an interior neutral/baseline
  /// origin (`true`) rather than left-anchored from `0.0` (`highlightRolloff`, `grain`).
  bool get isOriginAnchored => switch (this) {
        SpeedKeyTarget.highlightRolloff || SpeedKeyTarget.grain => false,
        SpeedKeyTarget.exposure ||
        SpeedKeyTarget.contrast ||
        SpeedKeyTarget.temperature ||
        SpeedKeyTarget.tint ||
        SpeedKeyTarget.shadowLift ||
        SpeedKeyTarget.hdToe ||
        SpeedKeyTarget.hdShoulder ||
        SpeedKeyTarget.saturation ||
        SpeedKeyTarget.clarity ||
        SpeedKeyTarget.dehaze =>
          true,
      };

  /// Normalized `[0.0, 1.0]` origin anchor for the HUD progress bar, derived from
  /// [baseline] for origin-anchored targets (`null` for unipolar `0..1` targets).
  double? originNormalizedFor(
    FilmRecipe baseline, {
    double exposurePushPullOffset = 0.0,
  }) {
    if (!isOriginAnchored) {
      return null;
    }
    final baseVal = baselineValue(
      baseline,
      exposurePushPullOffset: exposurePushPullOffset,
    );
    return ((baseVal - minValue) / span).clamp(0.0, 1.0);
  }

  /// Resolves the canonical stock baseline value for this parameter.
  double baselineValue(
    FilmRecipe baseline, {
    double exposurePushPullOffset = 0.0,
  }) =>
      switch (this) {
        SpeedKeyTarget.exposure =>
          (baseline.defaultExposureEv + exposurePushPullOffset)
              .clamp(minValue, maxValue),
        SpeedKeyTarget.contrast => baseline.contrast.clamp(minValue, maxValue),
        SpeedKeyTarget.temperature =>
          baseline.effectiveTemperatureK.clamp(minValue, maxValue),
        SpeedKeyTarget.tint =>
          (baseline.smartAwb ? baseline.awbShiftTint : baseline.tint)
              .clamp(minValue, maxValue),
        SpeedKeyTarget.highlightRolloff =>
          baseline.highlightRolloff.clamp(minValue, maxValue),
        SpeedKeyTarget.shadowLift =>
          baseline.shadowLift.clamp(minValue, maxValue),
        SpeedKeyTarget.hdToe => baseline.hdToe.clamp(minValue, maxValue),
        SpeedKeyTarget.hdShoulder =>
          baseline.hdShoulder.clamp(minValue, maxValue),
        SpeedKeyTarget.saturation =>
          baseline.saturation.clamp(minValue, maxValue),
        SpeedKeyTarget.clarity => baseline.clarity.clamp(minValue, maxValue),
        SpeedKeyTarget.dehaze =>
          baseline.dehazeAmount.clamp(minValue, maxValue),
        SpeedKeyTarget.grain => baseline.grainAmount.clamp(minValue, maxValue),
      };

  /// Returns a copy of [recipe] with this parameter updated to clamped [value].
  FilmRecipe writeValue(FilmRecipe recipe, double value) {
    final clamped = value.clamp(minValue, maxValue);
    return switch (this) {
      SpeedKeyTarget.exposure => recipe.copyWith(exposureCompensation: clamped),
      SpeedKeyTarget.contrast => recipe.copyWith(contrast: clamped),
      SpeedKeyTarget.temperature => recipe.copyWith(
          temperature: clamped,
          tint: recipe.smartAwb ? recipe.awbShiftTint : recipe.tint,
          smartAwb: false,
        ),
      SpeedKeyTarget.tint => recipe.copyWith(
          tint: clamped,
          temperature: recipe.smartAwb
              ? recipe.effectiveTemperatureK
              : recipe.temperature,
          smartAwb: false,
        ),
      SpeedKeyTarget.highlightRolloff =>
        recipe.copyWith(highlightRolloff: clamped),
      SpeedKeyTarget.shadowLift => recipe.copyWith(shadowLift: clamped),
      SpeedKeyTarget.hdToe => recipe.withHdToe(clamped),
      SpeedKeyTarget.hdShoulder => recipe.withHdShoulder(clamped),
      SpeedKeyTarget.saturation => recipe.copyWith(saturation: clamped),
      SpeedKeyTarget.clarity => recipe.copyWith(clarity: clamped),
      SpeedKeyTarget.dehaze => recipe.withDehazeAmount(clamped),
      SpeedKeyTarget.grain => recipe.copyWith(grainAmount: clamped),
    };
  }

  /// Returns a copy of [current] with this parameter reset to [baseline].
  FilmRecipe resetToBaseline(
    FilmRecipe current,
    FilmRecipe baseline, {
    double exposurePushPullOffset = 0.0,
  }) {
    final baseVal = baselineValue(
      baseline,
      exposurePushPullOffset: exposurePushPullOffset,
    );
    return switch (this) {
      SpeedKeyTarget.temperature =>
        _resetTemperature(current, baseline, baseVal),
      SpeedKeyTarget.tint => _resetTint(current, baseline, baseVal),
      SpeedKeyTarget.exposure ||
      SpeedKeyTarget.contrast ||
      SpeedKeyTarget.highlightRolloff ||
      SpeedKeyTarget.shadowLift ||
      SpeedKeyTarget.hdToe ||
      SpeedKeyTarget.hdShoulder ||
      SpeedKeyTarget.saturation ||
      SpeedKeyTarget.clarity ||
      SpeedKeyTarget.dehaze ||
      SpeedKeyTarget.grain =>
        writeValue(current, baseVal),
    };
  }

  static FilmRecipe _resetTemperature(
    FilmRecipe current,
    FilmRecipe baseline,
    double baseEffectiveK,
  ) {
    final baseTint = baseline.smartAwb ? baseline.awbShiftTint : baseline.tint;
    final currentTint = current.smartAwb ? current.awbShiftTint : current.tint;
    if (current.smartAwb && baseline.smartAwb) {
      return current.copyWith(
        smartAwb: true,
        awbShiftKelvin: baseline.awbShiftKelvin,
        temperature: baseline.temperature,
      );
    }
    final tintMatchesBaseline = (currentTint - baseTint).abs() <=
        LayoutConstants.floatComparisonEpsilon;
    if (baseline.smartAwb && tintMatchesBaseline) {
      return current.copyWith(
        smartAwb: true,
        awbShiftKelvin: baseline.awbShiftKelvin,
        temperature: baseline.temperature,
        awbShiftTint: baseline.awbShiftTint,
        tint: baseline.tint,
      );
    }
    return current.copyWith(
      smartAwb: false,
      temperature: baseEffectiveK,
      awbShiftKelvin: baseline.awbShiftKelvin,
      tint: currentTint,
    );
  }

  static FilmRecipe _resetTint(
    FilmRecipe current,
    FilmRecipe baseline,
    double baseEffectiveTint,
  ) {
    final baseTemp = baseline.effectiveTemperatureK;
    final currentTemp = current.effectiveTemperatureK;
    if (current.smartAwb && baseline.smartAwb) {
      return current.copyWith(
        smartAwb: true,
        awbShiftTint: baseline.awbShiftTint,
        tint: baseline.tint,
      );
    }
    final tempMatchesBaseline =
        (currentTemp - baseTemp).abs() <= _kelvinIntegerEpsilon;
    if (baseline.smartAwb && tempMatchesBaseline) {
      return current.copyWith(
        smartAwb: true,
        awbShiftKelvin: baseline.awbShiftKelvin,
        temperature: baseline.temperature,
        awbShiftTint: baseline.awbShiftTint,
        tint: baseline.tint,
      );
    }
    return current.copyWith(
      smartAwb: false,
      temperature: currentTemp,
      awbShiftTint: baseline.awbShiftTint,
      tint: baseEffectiveTint,
    );
  }

  /// Formats [value] as a crisp fixed-precision tabular HUD readout.
  String formatValue(double value) {
    final clamped = value.clamp(minValue, maxValue);
    return switch (this) {
      SpeedKeyTarget.exposure => _formatSignedEvPrecise(clamped),
      SpeedKeyTarget.contrast => DialReadoutFormat.multiplier(clamped),
      SpeedKeyTarget.temperature => '${clamped.round()}$_kelvinUnitSuffix',
      SpeedKeyTarget.tint => _formatSignedTint(clamped),
      SpeedKeyTarget.highlightRolloff => DialReadoutFormat.decimal(clamped),
      SpeedKeyTarget.shadowLift ||
      SpeedKeyTarget.hdToe ||
      SpeedKeyTarget.hdShoulder ||
      SpeedKeyTarget.clarity ||
      SpeedKeyTarget.dehaze =>
        _formatSignedDecimal(clamped),
      SpeedKeyTarget.saturation => DialReadoutFormat.multiplier(clamped),
      SpeedKeyTarget.grain => DialReadoutFormat.percent(clamped),
    };
  }

  static String _formatSignedEvPrecise(double ev) {
    if (ev.abs() < _evZeroDisplayEpsilon) {
      return StringConstants.speedKeyZeroEvReadout;
    }
    final sign =
        ev > 0.0 ? StringConstants.positiveSignPrefix : _negativeSignPrefix;
    return '$sign${ev.abs().toStringAsFixed(AppConstants.dialReadoutDecimalPlaces)}'
        '${StringConstants.rangefinderTopPlateStopsSuffix}';
  }

  static String _formatSignedDecimal(double value) {
    if (value.abs() < _signedZeroDisplayEpsilon) {
      return StringConstants.speedKeyZeroSignedReadout;
    }
    final sign =
        value > 0.0 ? StringConstants.positiveSignPrefix : _negativeSignPrefix;
    return '$sign${value.abs().toStringAsFixed(AppConstants.dialReadoutDecimalPlaces)}';
  }

  static String _formatSignedTint(double value) {
    if (value.abs() < _tintIntegerEpsilon) {
      return StringConstants.tintNeutralReadout;
    }
    final rounded = value.roundToDouble();
    final sign =
        value > 0.0 ? StringConstants.positiveSignPrefix : _negativeSignPrefix;
    final absVal = value.abs();
    if ((value - rounded).abs() < _tintIntegerEpsilon) {
      return '$sign${absVal.round()}';
    }
    return '$sign${absVal.toStringAsFixed(_tintFractionalDigits)}';
  }
}
