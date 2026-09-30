import '../core/constants/app_constants.dart';
import '../core/models/camera_enums.dart';
import '../rust/recipe.dart';

/// Pure domain helper for stepping, normalizing, and resetting manual camera dials.
abstract final class FilmicDialStepper {
  /// Steps a dial parameter by [deltaSteps] detents and returns the updated value.
  static double stepValue({
    required ManualDialParameter dial,
    required double currentValue,
    required int deltaSteps,
  }) {
    if (deltaSteps == 0) {
      return currentValue;
    }
    switch (dial) {
      case ManualDialParameter.shutterSpeed:
        const stops = AppConstants.standardShutterSeconds;
        var closestIdx = 0;
        var bestDiff = double.infinity;
        for (var i = 0; i < stops.length; i++) {
          final diff = (stops[i] - currentValue).abs();
          if (diff < bestDiff) {
            bestDiff = diff;
            closestIdx = i;
          }
        }
        final nextIdx = (closestIdx + deltaSteps).clamp(0, stops.length - 1);
        return stops[nextIdx];
      case ManualDialParameter.isoSensitivity:
        const stops = AppConstants.standardIsoStops;
        var closestIdx = 0;
        var bestDiff = 999999.0;
        for (var i = 0; i < stops.length; i++) {
          final diff = (stops[i] - currentValue).abs();
          if (diff < bestDiff) {
            bestDiff = diff;
            closestIdx = i;
          }
        }
        final nextIdx = (closestIdx + deltaSteps).clamp(0, stops.length - 1);
        return stops[nextIdx].toDouble();
      case ManualDialParameter.exposureComp:
        return (currentValue + deltaSteps * 0.1).clamp(
          AppConstants.minExposureCompEv,
          AppConstants.maxExposureCompEv,
        );
      case ManualDialParameter.grainAmount:
        return (currentValue + deltaSteps * 0.02).clamp(0.0, 1.0);
      case ManualDialParameter.grainRoughness:
        return (currentValue + deltaSteps * 0.05).clamp(0.0, 2.0);
      case ManualDialParameter.halationAmount:
        return (currentValue + deltaSteps * 0.02).clamp(0.0, 1.0);
      case ManualDialParameter.contrast:
        return (currentValue + deltaSteps * 0.02).clamp(0.5, 1.8);
      case ManualDialParameter.saturation:
        return (currentValue + deltaSteps * 0.02).clamp(0.0, 2.0);
      case ManualDialParameter.vignetteAmount:
        return (currentValue + deltaSteps * 0.02).clamp(0.0, 1.0);
      case ManualDialParameter.whiteBalanceK:
        return (currentValue + deltaSteps * 100.0).clamp(
          AppConstants.minTemperatureK.toDouble(),
          AppConstants.maxTemperatureK.toDouble(),
        );
      case ManualDialParameter.whiteBalanceTint:
        return (currentValue + deltaSteps * 2.0).clamp(
          AppConstants.minTint.toDouble(),
          AppConstants.maxTint.toDouble(),
        );
      case ManualDialParameter.focusDistance:
        return (currentValue + deltaSteps * 0.10).clamp(
          AppConstants.minFocusDistanceM,
          AppConstants.maxFocusDistanceM,
        );
    }
  }

  /// Converts a normalized `[0.0, 1.0]` slider position into the dial parameter's unit value.
  static double normalizedToValue(ManualDialParameter dial, double normalized) {
    final t = normalized.clamp(0.0, 1.0);
    switch (dial) {
      case ManualDialParameter.shutterSpeed:
        const stops = AppConstants.standardShutterSeconds;
        final idx = (t * (stops.length - 1)).round().clamp(0, stops.length - 1);
        return stops[idx];
      case ManualDialParameter.isoSensitivity:
        const stops = AppConstants.standardIsoStops;
        final idx = (t * (stops.length - 1)).round().clamp(0, stops.length - 1);
        return stops[idx].toDouble();
      case ManualDialParameter.exposureComp:
        return AppConstants.minExposureCompEv +
            t * (AppConstants.maxExposureCompEv - AppConstants.minExposureCompEv);
      case ManualDialParameter.grainAmount:
        return t;
      case ManualDialParameter.grainRoughness:
        return t * 2.0;
      case ManualDialParameter.halationAmount:
        return t;
      case ManualDialParameter.contrast:
        return 0.5 + t * 1.3;
      case ManualDialParameter.saturation:
        return t * 2.0;
      case ManualDialParameter.vignetteAmount:
        return t;
      case ManualDialParameter.whiteBalanceK:
        return AppConstants.minTemperatureK +
            t * (AppConstants.maxTemperatureK - AppConstants.minTemperatureK);
      case ManualDialParameter.whiteBalanceTint:
        return AppConstants.minTint +
            t * (AppConstants.maxTint - AppConstants.minTint);
      case ManualDialParameter.focusDistance:
        return AppConstants.minFocusDistanceM +
            t * (AppConstants.maxFocusDistanceM - AppConstants.minFocusDistanceM);
    }
  }

  /// Returns the canonical default/stock value for the given [ManualDialParameter].
  static double resetValue(ManualDialParameter dial, FilmRecipe baseRecipe) {
    switch (dial) {
      case ManualDialParameter.shutterSpeed:
        return AppConstants.defaultShutterSpeedS;
      case ManualDialParameter.isoSensitivity:
        return baseRecipe.iso.toDouble();
      case ManualDialParameter.exposureComp:
        return 0.0;
      case ManualDialParameter.grainAmount:
        return baseRecipe.grainAmount;
      case ManualDialParameter.grainRoughness:
        return baseRecipe.grainRoughness;
      case ManualDialParameter.halationAmount:
        return baseRecipe.halationAmount;
      case ManualDialParameter.contrast:
        return baseRecipe.contrast;
      case ManualDialParameter.saturation:
        return baseRecipe.saturation;
      case ManualDialParameter.vignetteAmount:
        return baseRecipe.vignetteAmount;
      case ManualDialParameter.whiteBalanceK:
        return baseRecipe.temperature;
      case ManualDialParameter.whiteBalanceTint:
        return baseRecipe.tint;
      case ManualDialParameter.focusDistance:
        return AppConstants.defaultFocusDistanceM;
    }
  }
}
