import 'dart:math' as math;

import '../core/constants/grading_tools_constants.dart';
import '../rust/api/grading_tools.dart' as rust_grading_tools;
import '../rust/color_science/advanced_color.dart';
import '../rust/color_science/auto_geometry_and_dust.dart';
import '../rust/color_science/look_extract.dart';
import '../rust/color_science/spot_heal.dart';
import '../rust/recipe/grading_extensions.dart';
import 'filmic_bridge_service.dart';

export '../rust/color_science/advanced_color.dart' show SampledPhotoColor;
export '../rust/color_science/auto_geometry_and_dust.dart'
    show AutoGeometrySuggestion;
export '../rust/color_science/look_extract.dart' show ExtractedPhotoLook;
export '../rust/color_science/spot_heal.dart' show SpotHealOffsetSuggestion;

/// Pure-Dart mathematical mirror of Rust `solve_two_point_horizon_roll_deg` so
/// 2-point horizon / vertical plumb reference lines evaluate at 60 FPS even in
/// headless tests without loading native FFI.
double solveTwoPointHorizonRollFallback({
  required double startX,
  required double startY,
  required double endX,
  required double endY,
  required double aspectRatio,
}) {
  final aspect =
      (aspectRatio.isFinite && aspectRatio > 0.05) ? aspectRatio : 1.0;
  final dx = (endX - startX) * aspect;
  final dy = endY - startY;
  if (math.sqrt(dx * dx + dy * dy) <= 1.0e-4) {
    return 0.0;
  }
  final angleDeg = math.atan2(dy, dx) * (180.0 / math.pi);
  final double folded;
  if (angleDeg > 90.0) {
    folded = angleDeg - 180.0;
  } else if (angleDeg < -90.0) {
    folded = angleDeg + 180.0;
  } else {
    folded = angleDeg;
  }
  final double tiltDeg;
  if (folded.abs() <= 45.0) {
    tiltDeg = folded;
  } else if (folded > 0.0) {
    tiltDeg = folded - 90.0;
  } else {
    tiltDeg = folded + 90.0;
  }
  return tiltDeg.clamp(-15.0, 15.0).toDouble();
}

/// Thin Dart facade over Rust `api::grading_tools` for WB/color eyedropper
/// sampling, non-destructive spot-heal auto-source matching, 1-tap Auto Level &
/// 2-point horizon/plumb leveling, 1-tap Auto Dust detection, reference-photo
/// look extraction, and Before/After `.cube` 3D LUT fitting.
extension FilmicBridgeGradingToolsX on FilmicBridgeService {
  /// Samples a circular linear-light patch at normalized `(normX, normY)`.
  SampledPhotoColor samplePhotoColorAndWb({
    required List<int> photoBytes,
    required double normX,
    required double normY,
    double sampleRadiusNorm = GradingToolsBounds.defaultSampleRadiusNorm,
  }) =>
      rust_grading_tools.samplePhotoColorAndWb(
        photoBytes: photoBytes,
        normX: normX,
        normY: normY,
        sampleRadiusNorm: sampleRadiusNorm,
      );

  /// Suggests the cleanest nearby source patch offset for a painted capsule.
  SpotHealOffsetSuggestion suggestSpotHealSource({
    required List<int> photoBytes,
    required double startX,
    required double startY,
    required double endX,
    required double endY,
    required double radius,
  }) =>
      rust_grading_tools.suggestSpotHealSource(
        photoBytes: photoBytes,
        startX: startX,
        startY: startY,
        endX: endX,
        endY: endY,
        radius: radius,
      );

  /// Solves `horizon_roll_deg` (`[-15°, +15°]`) from a user-drawn 2-point line.
  double solveTwoPointHorizonRoll({
    required double startX,
    required double startY,
    required double endX,
    required double endY,
    required double aspectRatio,
  }) =>
      FilmicBridgeService.isInitialized
          ? rust_grading_tools.solveTwoPointHorizonRoll(
              startX: startX,
              startY: startY,
              endX: endX,
              endY: endY,
              aspectRatio: aspectRatio,
            )
          : solveTwoPointHorizonRollFallback(
              startX: startX,
              startY: startY,
              endX: endX,
              endY: endY,
              aspectRatio: aspectRatio,
            );

  /// Estimates automatic `horizonRollDeg` and architectural `keystonePitch`.
  Future<AutoGeometrySuggestion> estimateAutoHorizonAndKeystone({
    required List<int> photoBytes,
  }) =>
      rust_grading_tools.estimateAutoHorizonAndKeystone(photoBytes: photoBytes);

  /// Automatically detects circular sensor dust spots in smooth regions.
  Future<List<SpotHealStroke>> detectSensorDustSpots({
    required List<int> photoBytes,
    required List<SpotHealStroke> existingStrokes,
    int maxNewSpots = GradingToolsBounds.defaultMaxAutoDustSpots,
  }) =>
      rust_grading_tools.detectSensorDustSpots(
        photoBytes: photoBytes,
        existingStrokes: existingStrokes,
        maxNewSpots: maxNewSpots,
      );

  /// Extracts an editable [FilmRecipe] + `33³` `.cube` 3D LUT + tonal swatches
  /// from any non-Filmic reference photo.
  Future<ExtractedPhotoLook> extractLookFromReferencePhoto({
    required List<int> photoBytes,
  }) =>
      rust_grading_tools.extractLookFromReferencePhoto(photoBytes: photoBytes);

  /// Fits a smooth `33³` `.cube` 3D LUT transforming [beforeBytes] into [afterBytes].
  Future<String> fitCubeLutFromBeforeAfterPhotos({
    required List<int> beforeBytes,
    required List<int> afterBytes,
    required String title,
  }) =>
      rust_grading_tools.fitCubeLutFromBeforeAfterPhotos(
        beforeBytes: beforeBytes,
        afterBytes: afterBytes,
        title: title,
      );
}
