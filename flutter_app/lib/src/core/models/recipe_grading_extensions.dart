import '../../rust/recipe.dart';
import '../constants/filter_stack_constants.dart';
import 'recipe_extensions.dart';

export '../../rust/api/ssot_recipe/edit_doc_api.dart';
export '../../rust/recipe/edit_document.dart';
export '../../rust/recipe/edit_document/auto_solve.dart';
export '../../rust/recipe/edit_document/modifiers.dart';
export '../../rust/recipe/edit_document/selective_merge.dart';
export '../../rust/recipe/grading_extensions.dart';
export '../../rust/recipe/local_layers.dart';

/// Default selective sync mask copying Layer-2 base film stock & color plus
/// Layer-3 stackable filters while leaving per-shot exposure, WB, `POINT COLOR`,
/// geometry, denoise, local masks, spot removals, and negative-scan untouched.
const Set<RecipeCopyCategory> defaultSelectiveCopyCategories =
    <RecipeCopyCategory>{
  RecipeCopyCategory.filmStockAndColor,
  RecipeCopyCategory.filtersAndEffects,
};

/// Presentation helpers for [ModifierBlendMode].
extension ModifierBlendModePresentationX on ModifierBlendMode {
  String get glyph => switch (this) {
        ModifierBlendMode.relativeDelta => '+',
        ModifierBlendMode.override => '=',
        ModifierBlendMode.stripToZero => '⊘',
      };

  String get tooltip => switch (this) {
        ModifierBlendMode.relativeDelta => FilterStackStrings.blendAddTooltip,
        ModifierBlendMode.override => FilterStackStrings.blendOverrideTooltip,
        ModifierBlendMode.stripToZero => FilterStackStrings.blendRemoveTooltip,
      };
}

/// Ordered catalog & presentation helpers for [ModifierKind].
extension ModifierKindPresentationX on ModifierKind {
  static const List<ModifierKind> catalogOrder = <ModifierKind>[
    ModifierKind.filmGrain,
    ModifierKind.opticalMist,
    ModifierKind.halation,
    ModifierKind.pushPull,
    ModifierKind.paperToner,
    ModifierKind.crossProcess,
    ModifierKind.bleachBypass,
    ModifierKind.spectralGlass,
    ModifierKind.monoContrastGlass,
    ModifierKind.glassDiffusion,
    ModifierKind.infrared,
    ModifierKind.lightLeak,
    ModifierKind.vignette,
    ModifierKind.lensFlare,
    ModifierKind.clarity,
    ModifierKind.dehaze,
    ModifierKind.denoise,
    ModifierKind.solarization,
    ModifierKind.printFrame,
    ModifierKind.customCubeLut,
  ];

  String get shortLabel => switch (this) {
        ModifierKind.filmGrain => 'Grain',
        ModifierKind.halation => 'Halation',
        ModifierKind.opticalMist => 'Mist',
        ModifierKind.glassDiffusion => 'Diffuse',
        ModifierKind.spectralGlass => 'Glass',
        ModifierKind.monoContrastGlass => 'B&W',
        ModifierKind.infrared => 'IR',
        ModifierKind.lightLeak => 'Leak',
        ModifierKind.vignette => 'Vignette',
        ModifierKind.lensFlare => 'Flare',
        ModifierKind.clarity => 'Clarity',
        ModifierKind.dehaze => 'Dehaze',
        ModifierKind.denoise => 'Denoise',
        ModifierKind.pushPull => 'Push',
        ModifierKind.crossProcess => 'X-Proc',
        ModifierKind.bleachBypass => 'Bleach',
        ModifierKind.paperToner => 'Toner',
        ModifierKind.solarization => 'Solar',
        ModifierKind.customCubeLut => 'LUT',
        ModifierKind.printFrame => 'Frame',
      };

  bool get allowedWhileRollLocked => switch (this) {
        ModifierKind.opticalMist ||
        ModifierKind.glassDiffusion ||
        ModifierKind.spectralGlass ||
        ModifierKind.monoContrastGlass ||
        ModifierKind.infrared ||
        ModifierKind.vignette ||
        ModifierKind.lensFlare ||
        ModifierKind.customCubeLut ||
        ModifierKind.printFrame =>
          true,
        ModifierKind.pushPull ||
        ModifierKind.crossProcess ||
        ModifierKind.bleachBypass ||
        ModifierKind.paperToner ||
        ModifierKind.solarization ||
        ModifierKind.filmGrain ||
        ModifierKind.halation ||
        ModifierKind.lightLeak ||
        ModifierKind.clarity ||
        ModifierKind.dehaze ||
        ModifierKind.denoise =>
          false,
      };

  bool get supportsVideo => switch (this) {
        ModifierKind.printFrame => false,
        ModifierKind.filmGrain ||
        ModifierKind.halation ||
        ModifierKind.opticalMist ||
        ModifierKind.glassDiffusion ||
        ModifierKind.spectralGlass ||
        ModifierKind.monoContrastGlass ||
        ModifierKind.infrared ||
        ModifierKind.lightLeak ||
        ModifierKind.vignette ||
        ModifierKind.lensFlare ||
        ModifierKind.clarity ||
        ModifierKind.dehaze ||
        ModifierKind.denoise ||
        ModifierKind.pushPull ||
        ModifierKind.crossProcess ||
        ModifierKind.bleachBypass ||
        ModifierKind.paperToner ||
        ModifierKind.solarization ||
        ModifierKind.customCubeLut =>
          true,
      };
}

/// Immutable copy helpers for [ColorBalanceThreeWay].
extension ColorBalanceThreeWayCopyX on ColorBalanceThreeWay {
  static const ColorBalanceThreeWay neutral = ColorBalanceThreeWay(
    shadowLuma: 0.0,
    midtoneHueDeg: 0.0,
    midtoneSaturation: 0.0,
    midtoneLuma: 0.0,
    highlightLuma: 0.0,
  );

  ColorBalanceThreeWay copyWith({
    double? shadowLuma,
    double? midtoneHueDeg,
    double? midtoneSaturation,
    double? midtoneLuma,
    double? highlightLuma,
  }) =>
      ColorBalanceThreeWay(
        shadowLuma: shadowLuma ?? this.shadowLuma,
        midtoneHueDeg: midtoneHueDeg ?? this.midtoneHueDeg,
        midtoneSaturation: midtoneSaturation ?? this.midtoneSaturation,
        midtoneLuma: midtoneLuma ?? this.midtoneLuma,
        highlightLuma: highlightLuma ?? this.highlightLuma,
      );

  bool get isActive =>
      shadowLuma.abs() > 1e-4 ||
      midtoneSaturation > 1e-4 ||
      midtoneLuma.abs() > 1e-4 ||
      highlightLuma.abs() > 1e-4;
}

/// Immutable copy helpers for [TargetedColorSlice].
extension TargetedColorSliceCopyX on TargetedColorSlice {
  TargetedColorSlice copyWith({
    double? targetHueDeg,
    double? targetChroma,
    double? targetLightness,
    double? smoothnessDeg,
    double? hueShiftDeg,
    double? saturationDelta,
    double? lightnessDelta,
    double? uniformity,
    bool? isolateRangePreview,
  }) =>
      TargetedColorSlice(
        targetHueDeg: targetHueDeg ?? this.targetHueDeg,
        targetChroma: targetChroma ?? this.targetChroma,
        targetLightness: targetLightness ?? this.targetLightness,
        smoothnessDeg: smoothnessDeg ?? this.smoothnessDeg,
        hueShiftDeg: hueShiftDeg ?? this.hueShiftDeg,
        saturationDelta: saturationDelta ?? this.saturationDelta,
        lightnessDelta: lightnessDelta ?? this.lightnessDelta,
        uniformity: uniformity ?? this.uniformity,
        isolateRangePreview: isolateRangePreview ?? this.isolateRangePreview,
      );
}

/// Immutable copy helpers for [SpotHealStroke].
extension SpotHealStrokeCopyX on SpotHealStroke {
  SpotHealStroke copyWith({
    double? startX,
    double? startY,
    double? endX,
    double? endY,
    double? radius,
    double? feather,
    double? sourceDx,
    double? sourceDy,
    double? opacity,
    SpotHealMode? mode,
  }) =>
      SpotHealStroke(
        startX: startX ?? this.startX,
        startY: startY ?? this.startY,
        endX: endX ?? this.endX,
        endY: endY ?? this.endY,
        radius: radius ?? this.radius,
        feather: feather ?? this.feather,
        sourceDx: sourceDx ?? this.sourceDx,
        sourceDy: sourceDy ?? this.sourceDy,
        opacity: opacity ?? this.opacity,
        mode: mode ?? this.mode,
      );
}

/// Immutable copy helpers for [MagicMaskSeed].
extension MagicMaskSeedCopyX on MagicMaskSeed {
  MagicMaskSeed copyWith({
    double? x,
    double? y,
    bool? isPositive,
  }) =>
      MagicMaskSeed(
        x: x ?? this.x,
        y: y ?? this.y,
        isPositive: isPositive ?? this.isPositive,
      );
}

/// Immutable copy, factory, and deep-equality helpers for [LocalAdjustmentLayer].
extension LocalAdjustmentLayerCopyX on LocalAdjustmentLayer {
  static LocalAdjustmentLayer defaultForKind(LocalMaskKind kind) =>
      LocalAdjustmentLayer(
        enabled: true,
        kind: kind,
        opacity: 1.0,
        invert: false,
        showMaskOverlay: false,
        feather: 0.35,
        selectivity: 0.50,
        startX: 0.50,
        startY: 0.12,
        endX: 0.50,
        endY: 0.55,
        centerX: 0.50,
        centerY: 0.50,
        radiusX: 0.32,
        radiusY: 0.32,
        lumaMin: 0.55,
        lumaMax: 1.0,
        seeds: const <MagicMaskSeed>[],
        exposureEv: 0.0,
        contrast: 0.0,
        highlights: 0.0,
        shadows: 0.0,
        tempShift: 0.0,
        tintShift: 0.0,
        saturation: 0.0,
        clarity: 0.0,
        dehaze: 0.0,
      );

  LocalAdjustmentLayer copyWith({
    bool? enabled,
    LocalMaskKind? kind,
    double? opacity,
    bool? invert,
    bool? showMaskOverlay,
    double? feather,
    double? selectivity,
    double? startX,
    double? startY,
    double? endX,
    double? endY,
    double? centerX,
    double? centerY,
    double? radiusX,
    double? radiusY,
    double? lumaMin,
    double? lumaMax,
    List<MagicMaskSeed>? seeds,
    double? exposureEv,
    double? contrast,
    double? highlights,
    double? shadows,
    double? tempShift,
    double? tintShift,
    double? saturation,
    double? clarity,
    double? dehaze,
  }) =>
      LocalAdjustmentLayer(
        enabled: enabled ?? this.enabled,
        kind: kind ?? this.kind,
        opacity: opacity ?? this.opacity,
        invert: invert ?? this.invert,
        showMaskOverlay: showMaskOverlay ?? this.showMaskOverlay,
        feather: feather ?? this.feather,
        selectivity: selectivity ?? this.selectivity,
        startX: startX ?? this.startX,
        startY: startY ?? this.startY,
        endX: endX ?? this.endX,
        endY: endY ?? this.endY,
        centerX: centerX ?? this.centerX,
        centerY: centerY ?? this.centerY,
        radiusX: radiusX ?? this.radiusX,
        radiusY: radiusY ?? this.radiusY,
        lumaMin: lumaMin ?? this.lumaMin,
        lumaMax: lumaMax ?? this.lumaMax,
        seeds: seeds ?? this.seeds,
        exposureEv: exposureEv ?? this.exposureEv,
        contrast: contrast ?? this.contrast,
        highlights: highlights ?? this.highlights,
        shadows: shadows ?? this.shadows,
        tempShift: tempShift ?? this.tempShift,
        tintShift: tintShift ?? this.tintShift,
        saturation: saturation ?? this.saturation,
        clarity: clarity ?? this.clarity,
        dehaze: dehaze ?? this.dehaze,
      );

  bool get hasAnyGradingDelta =>
      exposureEv.abs() > 1e-4 ||
      contrast.abs() > 1e-4 ||
      highlights.abs() > 1e-4 ||
      shadows.abs() > 1e-4 ||
      tempShift.abs() > 1e-4 ||
      tintShift.abs() > 1e-4 ||
      saturation.abs() > 1e-4 ||
      clarity.abs() > 1e-4 ||
      dehaze.abs() > 1e-4;

  bool deepEquals(LocalAdjustmentLayer other) {
    if (identical(this, other)) {
      return true;
    }
    if (seeds.length != other.seeds.length) {
      return false;
    }
    for (var i = 0; i < seeds.length; i++) {
      if (seeds[i] != other.seeds[i]) {
        return false;
      }
    }
    return copyWith(seeds: other.seeds) == other;
  }

  static bool listDeepEquals(
    List<LocalAdjustmentLayer> a,
    List<LocalAdjustmentLayer> b,
  ) {
    if (identical(a, b)) {
      return true;
    }
    if (a.length != b.length) {
      return false;
    }
    for (var i = 0; i < a.length; i++) {
      if (!a[i].deepEquals(b[i])) {
        return false;
      }
    }
    return true;
  }
}

/// Short UI labels for [LocalMaskKind].
extension LocalMaskKindPresentationX on LocalMaskKind {
  String get shortLabel => switch (this) {
        LocalMaskKind.magicSelect => 'Magic',
        LocalMaskKind.skyAuto => 'Sky',
        LocalMaskKind.skinAuto => 'Skin',
        LocalMaskKind.linearGradient => 'Linear',
        LocalMaskKind.radialGradient => 'Radial',
        LocalMaskKind.lumaRange => 'Luma',
      };

  bool get usesSelectivity => switch (this) {
        LocalMaskKind.magicSelect ||
        LocalMaskKind.skyAuto ||
        LocalMaskKind.skinAuto =>
          true,
        LocalMaskKind.linearGradient ||
        LocalMaskKind.radialGradient ||
        LocalMaskKind.lumaRange =>
          false,
      };

  bool get hasCanvasOverlayTool => switch (this) {
        LocalMaskKind.magicSelect ||
        LocalMaskKind.linearGradient ||
        LocalMaskKind.radialGradient =>
          true,
        LocalMaskKind.skyAuto ||
        LocalMaskKind.skinAuto ||
        LocalMaskKind.lumaRange =>
          false,
      };
}

/// Export-safety and selective copy/paste merge helpers on [FilmRecipe].
extension FilmRecipeGradingToolsX on FilmRecipe {
  /// Returns `true` if any [TargetedColorSlice] or [LocalAdjustmentLayer] has
  /// its preview-only selection mask overlay enabled.
  bool get hasRangeIsolationPreview =>
      colorSlices.any((slice) => slice.isolateRangePreview) ||
      localLayers.any((layer) => layer.showMaskOverlay);

  /// Clears every [TargetedColorSlice.isolateRangePreview] and
  /// [LocalAdjustmentLayer.showMaskOverlay] so exported photos never bake a
  /// preview-only selection mask.
  FilmRecipe withoutRangeIsolationPreview() {
    if (!hasRangeIsolationPreview) {
      return this;
    }
    return copyWith(
      colorSlices: colorSlices
          .map((slice) => slice.copyWith(isolateRangePreview: false))
          .toList(growable: false),
      localLayers: localLayers
          .map((layer) => layer.copyWith(showMaskOverlay: false))
          .toList(growable: false),
    );
  }

  /// Merges selected [categories] from [source] onto `this` target recipe via
  /// the Rust SSOT (`merge_recipes_selective`). Strictly excludes
  /// `negativeScanInversion` and `negativeScanConfig`.
  FilmRecipe mergeSelectiveLookFrom(
    FilmRecipe source,
    Set<RecipeCopyCategory> categories,
  ) =>
      mergeRecipesSelective(
        target: this,
        source: source,
        categories: categories.toList(growable: false),
      );
}
