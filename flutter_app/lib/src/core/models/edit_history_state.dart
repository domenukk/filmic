import 'package:flutter/foundation.dart';

import '../../rust/api/ssot_recipe.dart' as rust_ssot_recipe;
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../constants/layout_constants.dart';
import '../constants/string_constants.dart';
import 'film_roll_session.dart';
import 'pro_studio_controls.dart' show CustomLutSessionSnapshot;
import 'recipe_extensions.dart';

/// Immutable snapshot of a single recipe/stock edit step in the Film Lab
/// undo/redo history stack.
@immutable
class EditHistoryEntry {
  const EditHistoryEntry({
    required this.label,
    required this.recipe,
    required this.stockId,
    this.pushPullStop = FilmPushPullStop.boxSpeed,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.customLut = CustomLutSessionSnapshot.none,
    this.scrubSessionId,
  });

  /// Human-readable summary of the adjustment (e.g. `'Exposure +0.7 EV'`).
  final String label;

  /// Full sanitized [FilmRecipe] snapshot at this step.
  final FilmRecipe recipe;

  /// Active [FilmStockId] at this step.
  final FilmStockId stockId;

  /// Active push/pull development stop at this step.
  final FilmPushPullStop pushPullStop;

  /// Active non-destructive crop factor (`>= 1.0`) at this step.
  final double cropFactor;

  /// Active custom `.cube` 3D LUT session state (including mix strength) at this step.
  final CustomLutSessionSnapshot customLut;

  /// Optional continuous slider-drag session ID; consecutive updates with the
  /// same non-null [scrubSessionId] coalesce into a single history step.
  final int? scrubSessionId;

  EditHistoryEntry copyWith({
    String? label,
    FilmRecipe? recipe,
    FilmStockId? stockId,
    FilmPushPullStop? pushPullStop,
    double? cropFactor,
    CustomLutSessionSnapshot? customLut,
    int? scrubSessionId,
  }) {
    return EditHistoryEntry(
      label: label ?? this.label,
      recipe: recipe ?? this.recipe,
      stockId: stockId ?? this.stockId,
      pushPullStop: pushPullStop ?? this.pushPullStop,
      cropFactor: cropFactor ?? this.cropFactor,
      customLut: customLut ?? this.customLut,
      scrubSessionId: scrubSessionId ?? this.scrubSessionId,
    );
  }
}

/// Immutable undo/redo stack for non-destructive recipe & photo editing.
@immutable
class EditHistoryState {
  const EditHistoryState({
    this.entries = const <EditHistoryEntry>[],
    this.currentIndex = -1,
  });

  factory EditHistoryState.seeded({
    required FilmRecipe recipe,
    required FilmStockId stockId,
    String? stockName,
    FilmPushPullStop pushPullStop = FilmPushPullStop.boxSpeed,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    CustomLutSessionSnapshot customLut = CustomLutSessionSnapshot.none,
  }) {
    final name = (stockName != null && stockName.isNotEmpty)
        ? stockName
        : (recipe.name.isNotEmpty ? recipe.name : stockId.name);
    return EditHistoryState(
      entries: <EditHistoryEntry>[
        EditHistoryEntry(
          label: '${StringConstants.editHistoryInitialLabel} · $name',
          recipe: recipe,
          stockId: stockId,
          pushPullStop: pushPullStop,
          cropFactor: cropFactor,
          customLut: customLut,
        ),
      ],
      currentIndex: 0,
    );
  }

  /// Ordered chronological list of edit states (`0` = initial state).
  final List<EditHistoryEntry> entries;

  /// Index into [entries] representing the currently active state.
  final int currentIndex;

  /// True when an earlier state is available to undo to.
  bool get canUndo => entries.isNotEmpty && currentIndex > 0;

  /// True when a later state is available to redo to.
  bool get canRedo =>
      entries.isNotEmpty &&
      currentIndex >= 0 &&
      currentIndex < entries.length - 1;

  /// Currently active [EditHistoryEntry], or `null` if unseeded.
  EditHistoryEntry? get currentEntry =>
      (currentIndex >= 0 && currentIndex < entries.length)
          ? entries[currentIndex]
          : null;

  /// Records a new edit state, coalescing in-place when [scrubSessionId]
  /// matches the active top entry (`currentIndex > 0`).
  EditHistoryState push({
    required String label,
    required FilmRecipe recipe,
    required FilmStockId stockId,
    FilmPushPullStop pushPullStop = FilmPushPullStop.boxSpeed,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    CustomLutSessionSnapshot? customLut,
    int? scrubSessionId,
    int maxEntries = LayoutConstants.maxEditHistoryEntries,
  }) {
    if (entries.isEmpty || currentIndex < 0) {
      return EditHistoryState(
        entries: <EditHistoryEntry>[
          EditHistoryEntry(
            label: label,
            recipe: recipe,
            stockId: stockId,
            pushPullStop: pushPullStop,
            cropFactor: cropFactor,
            customLut: customLut ?? CustomLutSessionSnapshot.none,
            scrubSessionId: scrubSessionId,
          ),
        ],
        currentIndex: 0,
      );
    }

    final safeIdx = currentIndex.clamp(0, entries.length - 1);
    final current = entries[safeIdx];
    final newEntry = EditHistoryEntry(
      label: label,
      recipe: recipe,
      stockId: stockId,
      pushPullStop: pushPullStop,
      cropFactor: cropFactor,
      customLut: customLut ?? current.customLut,
      scrubSessionId: scrubSessionId,
    );
    if (scrubSessionId != null &&
        safeIdx > 0 &&
        current.scrubSessionId == scrubSessionId) {
      final coalesced = List<EditHistoryEntry>.of(
        entries.sublist(0, safeIdx + 1),
      );
      coalesced[safeIdx] = newEntry;
      return EditHistoryState(
        entries: List<EditHistoryEntry>.unmodifiable(coalesced),
        currentIndex: safeIdx,
      );
    }

    final truncated = List<EditHistoryEntry>.of(
      entries.sublist(0, safeIdx + 1),
    )..add(newEntry);
    while (truncated.length > maxEntries && truncated.length > 2) {
      // Keep index 0 (Original baseline) and drop the oldest intermediate step.
      truncated.removeAt(1);
    }
    return EditHistoryState(
      entries: List<EditHistoryEntry>.unmodifiable(truncated),
      currentIndex: truncated.length - 1,
    );
  }

  /// Replaces the [EditHistoryEntry.customLut] stored on the active [currentIndex] entry.
  EditHistoryState withCurrentCustomLut(CustomLutSessionSnapshot customLut) {
    if (entries.isEmpty || currentIndex < 0 || currentIndex >= entries.length) {
      return this;
    }
    final current = entries[currentIndex];
    if (current.customLut == customLut) {
      return this;
    }
    final updated = List<EditHistoryEntry>.of(entries)
      ..[currentIndex] = current.copyWith(customLut: customLut);
    return EditHistoryState(
      entries: List<EditHistoryEntry>.unmodifiable(updated),
      currentIndex: currentIndex,
    );
  }

  /// Returns a copy pointed at [targetIndex] clamped to `[0, entries.length - 1]`.
  EditHistoryState withIndex(int targetIndex) {
    if (entries.isEmpty) {
      return this;
    }
    return EditHistoryState(
      entries: entries,
      currentIndex: targetIndex.clamp(0, entries.length - 1),
    );
  }
}

bool _freeformSplineCurvesEqual(
  FreeformSplineCurve? a,
  FreeformSplineCurve? b,
) {
  if (identical(a, b)) {
    return true;
  }
  if (a == null || b == null) {
    return false;
  }
  return listEquals(a.points, b.points);
}

bool _colorCurvesConfigsEqual(
  ColorCurvesConfig? a,
  ColorCurvesConfig? b,
) {
  if (identical(a, b)) {
    return true;
  }
  if (a == null || b == null) {
    return false;
  }
  return a.guidedOklabChromaSmooth == b.guidedOklabChromaSmooth &&
      _freeformSplineCurvesEqual(a.masterLuma, b.masterLuma) &&
      _freeformSplineCurvesEqual(a.red, b.red) &&
      _freeformSplineCurvesEqual(a.green, b.green) &&
      _freeformSplineCurvesEqual(a.blue, b.blue) &&
      listEquals(a.chromaByLuma, b.chromaByLuma) &&
      listEquals(a.chromaByChroma, b.chromaByChroma);
}

bool _graduatedNdRecipesEqual(
  GraduatedNdRecipe? a,
  GraduatedNdRecipe? b,
) {
  if (identical(a, b)) {
    return true;
  }
  if (a == null || b == null) {
    return false;
  }
  return listEquals(a.tintRgb, b.tintRgb) &&
      a.copyWith(tintRgb: b.tintRgb) == b;
}

bool _negativeScanConfigsEqual(
  NegativeScanConfig? a,
  NegativeScanConfig? b,
) {
  if (identical(a, b)) {
    return true;
  }
  if (a == null || b == null) {
    return false;
  }
  return listEquals(a.dminRgb, b.dminRgb) &&
      a.copyWith(dminRgb: b.dminRgb) == b;
}

/// Deep value equality across all [FilmRecipe] fields, including nested FRB
/// `List`, `Float32List`, `F32Array3`, and `F32Array8` collections whose
/// generated `==` uses reference equality across FFI copies.
bool areFilmRecipesValueEqual(FilmRecipe a, FilmRecipe b) {
  if (identical(a, b)) {
    return true;
  }
  if (!listEquals(a.colorMatrix, b.colorMatrix) ||
      !listEquals(a.colorSlices, b.colorSlices) ||
      !listEquals(a.spotHeals, b.spotHeals) ||
      !LocalAdjustmentLayerCopyX.listDeepEquals(a.localLayers, b.localLayers) ||
      !_colorCurvesConfigsEqual(a.colorCurves, b.colorCurves) ||
      !_graduatedNdRecipesEqual(a.graduatedNd, b.graduatedNd) ||
      !_negativeScanConfigsEqual(a.negativeScanConfig, b.negativeScanConfig) ||
      a.spectralCustomFilter != b.spectralCustomFilter ||
      a.spectralEnlargerConfig != b.spectralEnlargerConfig ||
      a.localLaplacianConfig != b.localLaplacianConfig) {
    return false;
  }
  final normalizedA = a.copyWith(
    colorMatrix: b.colorMatrix,
    colorSlices: b.colorSlices,
    spotHeals: b.spotHeals,
    localLayers: b.localLayers,
    colorCurves: b.colorCurves,
    clearColorCurves: b.colorCurves == null,
    graduatedNd: b.graduatedNd,
    clearGraduatedNd: b.graduatedNd == null,
    negativeScanConfig: b.negativeScanConfig,
    clearNegativeScanConfig: b.negativeScanConfig == null,
    spectralCustomFilter: b.spectralCustomFilter,
    clearSpectralCustomFilter: b.spectralCustomFilter == null,
    spectralEnlargerConfig: b.spectralEnlargerConfig,
    clearSpectralEnlargerConfig: b.spectralEnlargerConfig == null,
    localLaplacianConfig: b.localLaplacianConfig,
    clearLocalLaplacianConfig: b.localLaplacianConfig == null,
  );
  return normalizedA == b;
}

/// Returns `true` when [previous] and [next] only differ in transient
/// viewfinder/darkroom monitoring assist fields (`falseColorEnabled`,
/// `zebraStripesEnabled`, `peakingSensitivity`, `peakingColor`,
/// `waveformEnabled`, `gamutWarningSpace`, `channelIsolationMode`).
bool isMonitoringOnlyRecipeDelta(FilmRecipe previous, FilmRecipe next) =>
    areFilmRecipesValueEqual(
      previous.copyWith(
        falseColorEnabled: next.falseColorEnabled,
        zebraStripesEnabled: next.zebraStripesEnabled,
        peakingSensitivity: next.peakingSensitivity,
        peakingColor: next.peakingColor,
        waveformEnabled: next.waveformEnabled,
        gamutWarningSpace: next.gamutWarningSpace,
        channelIsolationMode: next.channelIsolationMode,
      ),
      next,
    );

/// Derives a concise, human-readable label for a recipe transition in Rust.
String describeRecipeEditDelta(
  FilmRecipe previous,
  FilmRecipe next, {
  String? explicitLabel,
}) {
  if (explicitLabel != null && explicitLabel.trim().isNotEmpty) {
    return explicitLabel.trim();
  }
  return rust_ssot_recipe.describeRecipeEditDelta(
    previous: previous,
    next: next,
  );
}
