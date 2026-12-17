import 'package:flutter/foundation.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../services/filmic_bridge_grading_tools.dart';

/// Direct-on-canvas interactive tool active in Film Lab across Phone, Tablet,
/// Foldable, Desktop, and Web viewports.
enum FilmLabCanvasToolMode {
  none,
  wbEyedropper,
  colorSlicePicker,
  spotHeal,
  magicMaskSeed,
  linearGradient,
  radialGradient,
  horizonLine;

  /// Canonical Film Lab tab that owns this direct-on-canvas modal tool.
  FilmLabSection? get owningSection => switch (this) {
        FilmLabCanvasToolMode.none => null,
        FilmLabCanvasToolMode.wbEyedropper ||
        FilmLabCanvasToolMode.colorSlicePicker =>
          FilmLabSection.hslColorMixer,
        FilmLabCanvasToolMode.magicMaskSeed ||
        FilmLabCanvasToolMode.linearGradient ||
        FilmLabCanvasToolMode.radialGradient =>
          FilmLabSection.toneCurves,
        FilmLabCanvasToolMode.spotHeal ||
        FilmLabCanvasToolMode.horizonLine =>
          FilmLabSection.grainAndOptics,
      };
}

/// Shared ephemeral UI state for direct-on-canvas Film Lab tools.
@immutable
class FilmLabCanvasToolState {
  const FilmLabCanvasToolState({
    this.mode = FilmLabCanvasToolMode.none,
    this.spotMode = SpotHealMode.heal,
    this.spotRadius = GradingToolsBounds.defaultSpotRadius,
    this.spotFeather = GradingToolsBounds.defaultSpotFeather,
    this.selectedSpotIndex,
    this.selectedSliceIndex = 0,
    this.selectedMaskIndex = 0,
    this.magicSeedPositive = true,
    this.horizonPreviewDeltaDeg,
    this.errorMessage,
  });

  final FilmLabCanvasToolMode mode;
  final SpotHealMode spotMode;
  final double spotRadius;
  final double spotFeather;
  final int? selectedSpotIndex;
  final int selectedSliceIndex;
  final int selectedMaskIndex;
  final bool magicSeedPositive;
  final double? horizonPreviewDeltaDeg;
  final String? errorMessage;

  bool get isActive => mode != FilmLabCanvasToolMode.none;

  FilmLabCanvasToolState copyWith({
    FilmLabCanvasToolMode? mode,
    SpotHealMode? spotMode,
    double? spotRadius,
    double? spotFeather,
    int? selectedSpotIndex,
    bool clearSelectedSpotIndex = false,
    int? selectedSliceIndex,
    int? selectedMaskIndex,
    bool? magicSeedPositive,
    double? horizonPreviewDeltaDeg,
    bool clearHorizonPreview = false,
    String? errorMessage,
    bool clearErrorMessage = false,
  }) =>
      FilmLabCanvasToolState(
        mode: mode ?? this.mode,
        spotMode: spotMode ?? this.spotMode,
        spotRadius: spotRadius ?? this.spotRadius,
        spotFeather: spotFeather ?? this.spotFeather,
        selectedSpotIndex: clearSelectedSpotIndex
            ? null
            : (selectedSpotIndex ?? this.selectedSpotIndex),
        selectedSliceIndex: selectedSliceIndex ?? this.selectedSliceIndex,
        selectedMaskIndex: selectedMaskIndex ?? this.selectedMaskIndex,
        magicSeedPositive: magicSeedPositive ?? this.magicSeedPositive,
        horizonPreviewDeltaDeg: clearHorizonPreview
            ? null
            : (horizonPreviewDeltaDeg ?? this.horizonPreviewDeltaDeg),
        errorMessage:
            clearErrorMessage ? null : (errorMessage ?? this.errorMessage),
      );
}

/// Process-wide lightweight notifier driving the interactive Film Lab canvas
/// tool overlay without forcing whole-workspace rebuilds during 60 FPS drags.
final ValueNotifier<FilmLabCanvasToolState> filmLabCanvasToolNotifier =
    ValueNotifier<FilmLabCanvasToolState>(const FilmLabCanvasToolState());

/// Resets the active canvas tool back to [FilmLabCanvasToolMode.none].
void clearFilmLabCanvasTool() {
  final current = filmLabCanvasToolNotifier.value;
  if (current.isActive ||
      current.selectedSpotIndex != null ||
      current.horizonPreviewDeltaDeg != null ||
      current.errorMessage != null) {
    filmLabCanvasToolNotifier.value = current.copyWith(
      mode: FilmLabCanvasToolMode.none,
      clearSelectedSpotIndex: true,
      clearHorizonPreview: true,
      clearErrorMessage: true,
    );
  }
}

/// Clears the active canvas tool when navigating to a Film Lab [section] that
/// does not own it, preventing stale modal tap capture across unrelated tabs.
void clearFilmLabCanvasToolIfUnownedBy(FilmLabSection section) {
  final owner = filmLabCanvasToolNotifier.value.mode.owningSection;
  if (owner != null && owner != section) {
    clearFilmLabCanvasTool();
  }
}

/// Toggle helper activating [targetMode] or closing it if already active.
void toggleFilmLabCanvasToolMode(FilmLabCanvasToolMode targetMode) {
  final current = filmLabCanvasToolNotifier.value;
  filmLabCanvasToolNotifier.value = current.copyWith(
    mode: current.mode == targetMode ? FilmLabCanvasToolMode.none : targetMode,
    clearSelectedSpotIndex: true,
    clearHorizonPreview: true,
    clearErrorMessage: true,
  );
}

/// Optional callback hook for testing color/WB sampling without native FFI.
typedef CanvasColorSampler = SampledPhotoColor? Function(
  Uint8List photoBytes,
  double normX,
  double normY,
);

/// Optional callback hook for testing spot-heal auto-source without native FFI.
typedef CanvasSpotSourceSuggester = SpotHealOffsetSuggestion? Function(
  Uint8List photoBytes,
  double startX,
  double startY,
  double endX,
  double endY,
  double radius,
);
