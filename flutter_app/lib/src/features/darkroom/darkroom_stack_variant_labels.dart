import 'dart:typed_data';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';

const double _recipeEditEpsilon = 0.025;
const double _evCueThresholdStops = 0.15;
const double _horizonCueThresholdDeg = 0.1;
const double _keystoneCueThreshold = 0.01;
const double _photoCropLabelThreshold = 1.02;
const double _photoCropCompareEpsilon = 0.005;
const double _videoReframeZoomLabelThreshold = 1.01;
const double _keyframeFractionCompareEpsilon = 1e-3;
const double _wbKelvinEditEpsilon = 10.0;
const double _wbTintEditEpsilon = 0.5;
const double _halfCircleDegrees = 180.0;
const double _hueEditEpsilonDegrees = 1.0;
const double _tenthsScale = 10.0;
const double _tenthsSnapEpsilon = 0.05;
const int _singleFractionDigit = 1;
const int _twoFractionDigits = 2;
const int _firstDuplicateSeenCount = 1;
const int _duplicateDisplayOffset = 1;
const int _minCollisionBucketSize = 2;

/// Base media identity of a stacked Darkroom version before disambiguation.
enum DarkroomStackBaseKind {
  filmStock,
  rawOnly,
  logOnly,
}

/// Typed variant descriptor shared across stacked photo and video switchers.
typedef DarkroomStackVariantEntry = ({
  String id,
  String label,
  bool isDeveloping,
});

/// Counts active queued/developing frames across `capturedRoll` and any
/// distinct `inFlightDevelopingCapture`.
int countActiveDevelopingCaptures(FilmicStudioState studioState) {
  var count = 0;
  for (final record in studioState.capturedRoll) {
    if (record.isDeveloping) {
      count += 1;
    }
  }
  final inFlight = studioState.inFlightDevelopingCapture;
  if (inFlight != null &&
      !studioState.capturedRoll.any((r) => r.id == inFlight.id)) {
    count += 1;
  }
  return count;
}

/// Builds disambiguated [DarkroomStackVariantEntry] records for a [PhotoRollItem].
List<DarkroomStackVariantEntry> buildPhotoStackVariantEntries(
  PhotoRollItem item,
) =>
    buildDarkroomStackVariantEntries(<DarkroomStackVariantSpec>[
      for (final render in item.stackRenders)
        DarkroomStackVariantSpec.fromPhotoRender(render),
    ]);

/// Builds disambiguated [DarkroomStackVariantEntry] records for a [VideoRollItem].
List<DarkroomStackVariantEntry> buildVideoStackVariantEntries(
  VideoRollItem clip, {
  required List<FilmStockPreset> filmStockCatalog,
}) =>
    buildDarkroomStackVariantEntries(<DarkroomStackVariantSpec>[
      for (final version in clip.stackRenders)
        DarkroomStackVariantSpec.fromVideoRender(
          version,
          filmStockCatalog: filmStockCatalog,
        ),
    ]);

/// Pairs each [DarkroomStackVariantSpec] with its unique resolved display label.
List<DarkroomStackVariantEntry> buildDarkroomStackVariantEntries(
  List<DarkroomStackVariantSpec> specs,
) {
  final labels = resolveDarkroomStackVariantLabels(specs);
  return <DarkroomStackVariantEntry>[
    for (var i = 0; i < specs.length; i++)
      (id: specs[i].id, label: labels[i], isDeveloping: specs[i].isDeveloping),
  ];
}

/// Media-specific non-destructive framing or timeline attributes for a stacked version.
sealed class DarkroomVariantMediaDetails {
  const DarkroomVariantMediaDetails();
}

/// Still-photo framing attributes for a stacked [CapturedFrameRecord] version.
final class DarkroomPhotoVariantDetails extends DarkroomVariantMediaDetails {
  const DarkroomPhotoVariantDetails({
    this.frameConfigOverride,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.showFullNegative = false,
  });

  final PhotoFrameConfig? frameConfigOverride;
  final double cropFactor;
  final bool showFullNegative;
}

/// Non-destructive video timeline attributes for a stacked [VideoRollItem] version.
final class DarkroomVideoVariantDetails extends DarkroomVariantMediaDetails {
  const DarkroomVideoVariantDetails({
    this.hasTrim = false,
    this.trimStartMs,
    this.trimEndMs,
    this.playbackSpeed = VideoPlaybackSpeedPreset.defaultSpeed,
    this.hasCustomReframe = false,
    this.cropZoom = VideoFrameReframe.minZoom,
    this.panX = 0.0,
    this.panY = 0.0,
    this.hasKeyframes = false,
    this.gradeKeyframes = const <VideoGradeKeyframe>[],
  });

  final bool hasTrim;
  final int? trimStartMs;
  final int? trimEndMs;
  final double playbackSpeed;
  final bool hasCustomReframe;
  final double cropZoom;
  final double panX;
  final double panY;
  final bool hasKeyframes;
  final List<VideoGradeKeyframe> gradeKeyframes;

  bool get hasCustomSpeed => VideoPlaybackSpeedPreset.isCustom(playbackSpeed);

  bool get effectiveHasKeyframes => hasKeyframes || gradeKeyframes.isNotEmpty;
}

/// Strongly-typed descriptor of a single photo or video version inside a Darkroom stack.
final class DarkroomStackVariantSpec {
  DarkroomStackVariantSpec({
    required this.id,
    required this.stockName,
    required this.recipeSnapshot,
    this.stockId,
    this.baselineRecipe,
    this.baseKind = DarkroomStackBaseKind.filmStock,
    this.pushPullStop = FilmPushPullStop.boxSpeed,
    String? savedCubeLutId,
    double? customLutMixStrength,
    this.mediaDetails = const DarkroomPhotoVariantDetails(),
    this.isDeveloping = false,
  })  : savedCubeLutId =
            CapturedFrameRecord.normalizeUserCaption(savedCubeLutId),
        customLutMixStrength =
            customLutMixStrength != null && customLutMixStrength.isFinite
                ? customLutMixStrength.clamp(
                    ProStudioPreferences.minCustomLutMixStrength,
                    ProStudioPreferences.maxCustomLutMixStrength,
                  )
                : null;

  factory DarkroomStackVariantSpec.fromPhotoRender(CapturedFrameRecord record) {
    return DarkroomStackVariantSpec(
      id: record.id,
      stockId: record.stockPreset.id,
      stockName: record.stockPreset.name,
      recipeSnapshot: record.recipeSnapshot,
      baselineRecipe: record.stockPreset.recipe,
      baseKind: record.isRawOnly
          ? DarkroomStackBaseKind.rawOnly
          : DarkroomStackBaseKind.filmStock,
      pushPullStop: record.pushPullStop,
      savedCubeLutId: record.savedCubeLutId,
      customLutMixStrength: record.customLutMixStrength,
      mediaDetails: DarkroomPhotoVariantDetails(
        frameConfigOverride: record.frameConfigOverride,
        cropFactor: record.cropFactor,
        showFullNegative: record.showFullNegative,
      ),
      isDeveloping: record.isDeveloping,
    );
  }

  factory DarkroomStackVariantSpec.fromVideoRender(
    VideoRollItem clip, {
    required List<FilmStockPreset> filmStockCatalog,
  }) {
    final matchedPreset =
        filmStockCatalog.where((p) => p.id == clip.stockId).firstOrNull;
    final reframe = clip.reframe;
    final hasPanOffset =
        reframe.panX.abs() > VideoFrameReframe.panCompareEpsilon ||
            reframe.panY.abs() > VideoFrameReframe.panCompareEpsilon ||
            clip.gradeKeyframes.any(
              (k) =>
                  k.reframe.panX.abs() > VideoFrameReframe.panCompareEpsilon ||
                  k.reframe.panY.abs() > VideoFrameReframe.panCompareEpsilon,
            );
    return DarkroomStackVariantSpec(
      id: clip.id,
      stockId: clip.stockId,
      stockName: matchedPreset?.name ?? clip.stockId.name,
      recipeSnapshot: clip.recipeSnapshot,
      baselineRecipe: matchedPreset?.recipe,
      baseKind: clip.isLogOnly
          ? DarkroomStackBaseKind.logOnly
          : DarkroomStackBaseKind.filmStock,
      pushPullStop: clip.pushPullStop,
      savedCubeLutId: clip.savedCubeLutId,
      customLutMixStrength: clip.customLutMixStrength,
      mediaDetails: DarkroomVideoVariantDetails(
        hasTrim: clip.hasTrim,
        trimStartMs: clip.trimStartMs,
        trimEndMs: clip.trimEndMs,
        playbackSpeed: clip.playbackSpeed,
        hasCustomReframe: clip.hasCustomReframe || hasPanOffset,
        cropZoom: reframe.cropZoom,
        panX: reframe.panX,
        panY: reframe.panY,
        hasKeyframes: clip.gradeKeyframes.isNotEmpty,
        gradeKeyframes: clip.gradeKeyframes,
      ),
      isDeveloping: clip.isDeveloping,
    );
  }

  final String id;
  final FilmStockId? stockId;
  final String stockName;
  final FilmRecipe recipeSnapshot;
  final FilmRecipe? baselineRecipe;
  final DarkroomStackBaseKind baseKind;
  final FilmPushPullStop pushPullStop;
  final String? savedCubeLutId;
  final double? customLutMixStrength;
  final DarkroomVariantMediaDetails mediaDetails;
  final bool isDeveloping;

  /// Canonical base label (`RAW`, `Log`, or film simulation name).
  String get baseName => switch (baseKind) {
        DarkroomStackBaseKind.rawOnly =>
          FilmicDarkroomStrings.darkroomStackRawVariantLabel,
        DarkroomStackBaseKind.logOnly =>
          FilmicDarkroomStrings.darkroomStackLogVariantLabel,
        DarkroomStackBaseKind.filmStock => stockName,
      };
}

/// Structural parameter equivalence across look, chemistry, LUT, framing, and
/// non-destructive timeline parameters within perceptual tolerance.
bool isEquivalentLookAndMedia(
  DarkroomStackVariantSpec a,
  DarkroomStackVariantSpec b,
) {
  if (a.baseKind != b.baseKind || a.baseName != b.baseName) {
    return false;
  }
  if (a.baseKind != DarkroomStackBaseKind.filmStock) {
    return true;
  }
  if (a.stockId != null && b.stockId != null && a.stockId != b.stockId) {
    return false;
  }
  if (a.pushPullStop != b.pushPullStop ||
      a.savedCubeLutId != b.savedCubeLutId) {
    return false;
  }
  final mixA = a.customLutMixStrength ??
      ProStudioPreferences.defaultCustomLutMixStrength;
  final mixB = b.customLutMixStrength ??
      ProStudioPreferences.defaultCustomLutMixStrength;
  if (_differs(mixA, mixB)) {
    return false;
  }
  if (!_areMediaDetailsEquivalent(a.mediaDetails, b.mediaDetails)) {
    return false;
  }
  final unpushedA = a.pushPullStop.removeFromRecipe(a.recipeSnapshot);
  final unpushedB = b.pushPullStop.removeFromRecipe(b.recipeSnapshot);
  return _areRecipesEquivalent(unpushedA, unpushedB);
}

/// Resolves concise, 100%-unique, human-readable version labels for [specs].
List<String> resolveDarkroomStackVariantLabels(
  List<DarkroomStackVariantSpec> specs,
) {
  if (specs.isEmpty) return const <String>[];
  final indicesByBaseName = <String, List<int>>{};
  final firstUnpushedByBaseName = <String, FilmRecipe>{};
  for (var i = 0; i < specs.length; i++) {
    final spec = specs[i];
    final base = spec.baseName;
    (indicesByBaseName[base] ??= <int>[]).add(i);
    firstUnpushedByBaseName.putIfAbsent(
      base,
      () => spec.pushPullStop.removeFromRecipe(spec.recipeSnapshot),
    );
  }

  final rawResolved = List<String>.filled(specs.length, '');
  for (final entry in indicesByBaseName.entries) {
    final base = entry.key;
    final groupIndices = entry.value;
    if (groupIndices.length == 1) {
      rawResolved[groupIndices.single] = base;
      continue;
    }
    _resolveSameBaseNameGroup(
      specs: specs,
      base: base,
      groupIndices: groupIndices,
      fallbackBaseline: firstUnpushedByBaseName[base],
      rawResolved: rawResolved,
    );
  }

  final assignedLabels = <String>{};
  final seenGlobalCounts = <String, int>{};
  final finalLabels = <String>[];
  for (var i = 0; i < rawResolved.length; i++) {
    final candidate = rawResolved[i];
    final seen = seenGlobalCounts[candidate] ?? 0;
    seenGlobalCounts[candidate] = seen + 1;
    var label = seen == 0
        ? candidate
        : _formatDisambiguatedCandidate(
            baseName: candidate,
            cue: null,
            seenCount: seen,
          );
    var collisionStep = seen + 1;
    while (assignedLabels.contains(label)) {
      label = _formatDisambiguatedCandidate(
        baseName: candidate,
        cue: null,
        seenCount: collisionStep,
      );
      collisionStep += 1;
    }
    assignedLabels.add(label);
    finalLabels.add(label);
  }

  return List<String>.unmodifiable(finalLabels);
}

void _resolveSameBaseNameGroup({
  required List<DarkroomStackVariantSpec> specs,
  required String base,
  required List<int> groupIndices,
  required FilmRecipe? fallbackBaseline,
  required List<String> rawResolved,
}) {
  final distinctIndices = <int>[];
  final cloneTargetByIndex = <int, int>{};
  final cloneCountByRep = <int, int>{};
  final cloneOrdinalByIndex = <int, int>{};

  for (final idx in groupIndices) {
    int? matchedRep;
    for (final repIdx in distinctIndices) {
      if (isEquivalentLookAndMedia(specs[repIdx], specs[idx])) {
        matchedRep = repIdx;
        break;
      }
    }
    if (matchedRep != null) {
      final nextOrd = (cloneCountByRep[matchedRep] ?? 0) + 1;
      cloneCountByRep[matchedRep] = nextOrd;
      cloneTargetByIndex[idx] = matchedRep;
      cloneOrdinalByIndex[idx] = nextOrd;
    } else {
      distinctIndices.add(idx);
    }
  }

  final repLabels = <int, String>{};
  if (distinctIndices.length == 1) {
    final singleRep = distinctIndices.single;
    repLabels[singleRep] = base;
    rawResolved[singleRep] = base;
  } else {
    _assignDistinctLookLabels(
      specs: specs,
      base: base,
      distinctIndices: distinctIndices,
      fallbackBaseline: fallbackBaseline,
      repLabels: repLabels,
      rawResolved: rawResolved,
    );
  }

  for (final idx in groupIndices) {
    final repIdx = cloneTargetByIndex[idx];
    if (repIdx == null) {
      continue;
    }
    final repLabel = repLabels[repIdx]!;
    final cloneOrd = cloneOrdinalByIndex[idx]!;
    final copyBase = '$repLabel${StringConstants.readoutSeparator}'
        '${FilmicDarkroomStrings.darkroomStackCopySuffix}';
    rawResolved[idx] =
        cloneOrd == _firstDuplicateSeenCount ? copyBase : '$copyBase $cloneOrd';
  }
}

void _assignDistinctLookLabels({
  required List<DarkroomStackVariantSpec> specs,
  required String base,
  required List<int> distinctIndices,
  required FilmRecipe? fallbackBaseline,
  required Map<int, String> repLabels,
  required List<String> rawResolved,
}) {
  final rawCuesByRep = <int, List<String>>{
    for (final repIdx in distinctIndices)
      repIdx: _collectDistinguishingCues(
        specs[repIdx],
        fallbackBaseline: fallbackBaseline,
      ),
  };

  final firstCues = rawCuesByRep[distinctIndices.first]!;
  final universalCues = <String>{
    for (final cue in firstCues)
      if (cue != FilmicDarkroomStrings.darkroomStackEditedCue &&
          distinctIndices.every(
            (repIdx) => rawCuesByRep[repIdx]!.contains(cue),
          ))
        cue,
  };

  final effectiveCuesByRep = <int, List<String>>{};
  for (final repIdx in distinctIndices) {
    final raw = rawCuesByRep[repIdx]!;
    if (raw.isEmpty || universalCues.isEmpty) {
      effectiveCuesByRep[repIdx] = raw;
      continue;
    }
    final stripped = <String>[
      for (final cue in raw)
        if (!universalCues.contains(cue)) cue,
    ];
    effectiveCuesByRep[repIdx] =
        stripped.isNotEmpty ? stripped : <String>[raw.last];
  }

  final depthByRep = <int, int>{
    for (final repIdx in distinctIndices)
      repIdx: effectiveCuesByRep[repIdx]!.isEmpty ? 0 : 1,
  };
  while (true) {
    final buckets = <String, List<int>>{};
    for (final repIdx in distinctIndices) {
      final prefix = _joinCuePrefix(
        effectiveCuesByRep[repIdx]!,
        depthByRep[repIdx]!,
      );
      (buckets[prefix] ??= <int>[]).add(repIdx);
    }
    var progressed = false;
    for (final bucket in buckets.values) {
      if (bucket.length < _minCollisionBucketSize) {
        continue;
      }
      for (final repIdx in bucket) {
        final total = effectiveCuesByRep[repIdx]!.length;
        final currentDepth = depthByRep[repIdx]!;
        if (currentDepth < total) {
          depthByRep[repIdx] = currentDepth + 1;
          progressed = true;
        }
      }
    }
    if (!progressed) {
      break;
    }
  }

  final seenCandidateCounts = <String, int>{};
  for (final repIdx in distinctIndices) {
    final cueSummary = _joinCuePrefix(
      effectiveCuesByRep[repIdx]!,
      depthByRep[repIdx]!,
    );
    final candidateKey = cueSummary.isEmpty
        ? base
        : '$base${StringConstants.readoutSeparator}$cueSummary';
    final seen = seenCandidateCounts[candidateKey] ?? 0;
    seenCandidateCounts[candidateKey] = seen + 1;
    final label = _formatDisambiguatedCandidate(
      baseName: base,
      cue: cueSummary.isEmpty ? null : cueSummary,
      seenCount: seen,
    );
    repLabels[repIdx] = label;
    rawResolved[repIdx] = label;
  }
}

String _joinCuePrefix(List<String> cues, int depth) {
  if (depth <= 0 || cues.isEmpty) {
    return '';
  }
  final clamped = depth > cues.length ? cues.length : depth;
  return cues.take(clamped).join(StringConstants.readoutSeparator);
}

String _formatDisambiguatedCandidate({
  required String baseName,
  required String? cue,
  required int seenCount,
}) {
  if (seenCount <= 0) {
    return cue == null
        ? baseName
        : '$baseName${StringConstants.readoutSeparator}$cue';
  }
  if (cue == null) {
    final copyBase = '$baseName${StringConstants.readoutSeparator}'
        '${FilmicDarkroomStrings.darkroomStackCopySuffix}';
    return seenCount == _firstDuplicateSeenCount
        ? copyBase
        : '$copyBase $seenCount';
  }
  return '$baseName${StringConstants.readoutSeparator}'
      '$cue ${seenCount + _duplicateDisplayOffset}';
}

List<String> _collectDistinguishingCues(
  DarkroomStackVariantSpec spec, {
  required FilmRecipe? fallbackBaseline,
}) {
  if (spec.baseKind != DarkroomStackBaseKind.filmStock) {
    return const <String>[];
  }
  final cues = <String>[];
  switch (spec.mediaDetails) {
    case final DarkroomVideoVariantDetails video:
      _appendVideoTimelineCues(cues, video);
    case DarkroomPhotoVariantDetails():
      break;
  }

  if (spec.savedCubeLutId != null) {
    cues.add(FilmicDarkroomStrings.darkroomStackLutCue);
  }
  if (spec.pushPullStop != FilmPushPullStop.boxSpeed) {
    cues.add(spec.pushPullStop.label);
  }

  final baseline = spec.baselineRecipe ?? fallbackBaseline;
  final baselineFilter =
      baseline?.monoContrastFilter ?? MonoContrastFilter.none;
  final activeFilter = spec.recipeSnapshot.monoContrastFilter;
  var monoFilterAlreadyNamed = false;
  if (activeFilter != MonoContrastFilter.none &&
      activeFilter != baselineFilter) {
    cues.add(_monoFilterCueLabel(activeFilter));
    monoFilterAlreadyNamed = true;
  }

  final toner = spec.recipeSnapshot.typedDarkroomToner;
  final baselineToner = baseline?.typedDarkroomToner ?? ChemicalTonerType.none;
  var tonerAlreadyNamed = false;
  if (toner != ChemicalTonerType.none && toner != baselineToner) {
    cues.add(toner.shortLabel);
    tonerAlreadyNamed = true;
  }

  switch (spec.mediaDetails) {
    case final DarkroomPhotoVariantDetails photo:
      _appendPhotoFramingCues(cues, photo);
    case DarkroomVideoVariantDetails():
      break;
  }

  final unpushed = spec.pushPullStop.removeFromRecipe(spec.recipeSnapshot);
  final rollDelta = unpushed.horizonRollDeg - (baseline?.horizonRollDeg ?? 0.0);
  final horizonNamed =
      rollDelta.isFinite && rollDelta.abs() >= _horizonCueThresholdDeg;
  if (horizonNamed) {
    cues.add(DialReadoutFormat.signedTenthsDegrees(unpushed.horizonRollDeg));
  }
  final pitchDelta = unpushed.keystonePitch - (baseline?.keystonePitch ?? 0.0);
  final yawDelta = unpushed.keystoneYaw - (baseline?.keystoneYaw ?? 0.0);
  final tiltNamed =
      (pitchDelta.isFinite && pitchDelta.abs() >= _keystoneCueThreshold) ||
          (yawDelta.isFinite && yawDelta.abs() >= _keystoneCueThreshold);
  if (tiltNamed) {
    cues.add(FilmicFilmLabStrings.videoTiltVariantCue);
  }
  final stockBaseEv = baseline != null
      ? baseline.exposureCompensation
      : unpushed.defaultExposureEv;
  final evDelta = unpushed.exposureCompensation - stockBaseEv;
  final evNamed = evDelta.isFinite && evDelta.abs() >= _evCueThresholdStops;
  if (evNamed) {
    cues.add(AppConstants.formatSignedEv(evDelta));
  }

  if (baseline != null) {
    final hasSubThresholdEv =
        !evNamed && _differs(unpushed.exposureCompensation, stockBaseEv);
    if (hasSubThresholdEv ||
        _hasOtherRecipeEdits(
          unpushed,
          baseline,
          tonerAlreadyNamed: tonerAlreadyNamed,
          monoFilterAlreadyNamed: monoFilterAlreadyNamed,
          horizonAlreadyNamed: horizonNamed,
          tiltAlreadyNamed: tiltNamed,
        )) {
      cues.add(FilmicDarkroomStrings.darkroomStackEditedCue);
    }
  }

  return cues;
}

void _appendVideoTimelineCues(
  List<String> cues,
  DarkroomVideoVariantDetails video,
) {
  if (video.hasTrim) {
    cues.add(FilmicDarkroomStrings.darkroomStackTrimCue);
  }
  if (video.hasCustomSpeed) {
    cues.add(_formatVideoSpeedCue(video.playbackSpeed));
  }
  if (video.hasCustomReframe) {
    cues.add(
      video.cropZoom > _videoReframeZoomLabelThreshold
          ? '${video.cropZoom.toStringAsFixed(_singleFractionDigit)}'
              '${StringConstants.hslMultiplierSuffix}'
          : FilmicDarkroomStrings.darkroomStackPanCue,
    );
  }
  if (video.effectiveHasKeyframes) {
    cues.add(FilmicDarkroomStrings.darkroomStackKeyframesCue);
  }
}

void _appendPhotoFramingCues(
  List<String> cues,
  DarkroomPhotoVariantDetails photo,
) {
  final frameOverride = photo.frameConfigOverride;
  if (frameOverride != null && frameOverride.isEnabled) {
    cues.add(FilmicDarkroomStrings.darkroomStackFramedCue);
  }
  if (photo.cropFactor.isFinite &&
      photo.cropFactor > _photoCropLabelThreshold) {
    cues.add(
      '${photo.cropFactor.toStringAsFixed(_singleFractionDigit)}'
      '${StringConstants.hslMultiplierSuffix}',
    );
  }
  if (photo.showFullNegative) {
    cues.add(FilmicDarkroomStrings.darkroomStackFullFrameCue);
  }
}

String _formatVideoSpeedCue(double rawSpeed) {
  final matched = VideoPlaybackSpeedPreset.matchPreset(rawSpeed);
  if (matched != null) {
    return matched.label;
  }
  final clean = VideoPlaybackSpeedPreset.sanitize(rawSpeed);
  if ((clean - clean.roundToDouble()).abs() <=
      VideoPlaybackSpeedPreset.identityEpsilon) {
    return '${clean.round()}${StringConstants.hslMultiplierSuffix}';
  }
  final scaledTenths = clean * _tenthsScale;
  if ((scaledTenths - scaledTenths.roundToDouble()).abs() <=
      _tenthsSnapEpsilon) {
    return '${clean.toStringAsFixed(_singleFractionDigit)}'
        '${StringConstants.hslMultiplierSuffix}';
  }
  return '${clean.toStringAsFixed(_twoFractionDigits)}'
      '${StringConstants.hslMultiplierSuffix}';
}

String _monoFilterCueLabel(MonoContrastFilter filter) => switch (filter) {
      MonoContrastFilter.none => MonoContrastGlassFilter.none.label,
      MonoContrastFilter.yellow => MonoContrastGlassFilter.yellow.label,
      MonoContrastFilter.orange => MonoContrastGlassFilter.orange.label,
      MonoContrastFilter.red => MonoContrastGlassFilter.red.label,
      MonoContrastFilter.green => MonoContrastGlassFilter.green.label,
    };

bool _areMediaDetailsEquivalent(
  DarkroomVariantMediaDetails a,
  DarkroomVariantMediaDetails b,
) =>
    switch ((a, b)) {
      (
        final DarkroomPhotoVariantDetails pa,
        final DarkroomPhotoVariantDetails pb
      ) =>
        _areFrameConfigsEquivalent(
              pa.frameConfigOverride,
              pb.frameConfigOverride,
            ) &&
            (pa.cropFactor - pb.cropFactor).abs() <= _photoCropCompareEpsilon &&
            pa.showFullNegative == pb.showFullNegative,
      (
        final DarkroomVideoVariantDetails va,
        final DarkroomVideoVariantDetails vb
      ) =>
        va.hasTrim == vb.hasTrim &&
            (!va.hasTrim ||
                ((va.trimStartMs ?? 0) == (vb.trimStartMs ?? 0) &&
                    va.trimEndMs == vb.trimEndMs)) &&
            (VideoPlaybackSpeedPreset.sanitize(va.playbackSpeed) -
                        VideoPlaybackSpeedPreset.sanitize(vb.playbackSpeed))
                    .abs() <=
                VideoPlaybackSpeedPreset.identityEpsilon &&
            va.hasCustomReframe == vb.hasCustomReframe &&
            (va.cropZoom - vb.cropZoom).abs() <=
                VideoFrameReframe.identityZoomEpsilon &&
            (va.panX - vb.panX).abs() <= VideoFrameReframe.panCompareEpsilon &&
            (va.panY - vb.panY).abs() <= VideoFrameReframe.panCompareEpsilon &&
            va.effectiveHasKeyframes == vb.effectiveHasKeyframes &&
            _areKeyframesEquivalent(va.gradeKeyframes, vb.gradeKeyframes),
      (DarkroomPhotoVariantDetails(), DarkroomVideoVariantDetails()) ||
      (DarkroomVideoVariantDetails(), DarkroomPhotoVariantDetails()) =>
        false,
    };

bool _areFrameConfigsEquivalent(PhotoFrameConfig? a, PhotoFrameConfig? b) {
  final enabledA = a != null && a.isEnabled;
  final enabledB = b != null && b.isEnabled;
  if (!enabledA || !enabledB) return enabledA == enabledB;
  return a.preset == b.preset &&
      a.showFilmSimulation == b.showFilmSimulation &&
      a.showExposureMetadata == b.showExposureMetadata &&
      a.showCaptionLabel == b.showCaptionLabel;
}

bool _areKeyframesEquivalent(
  List<VideoGradeKeyframe> a,
  List<VideoGradeKeyframe> b,
) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if ((a[i].clampedFraction - b[i].clampedFraction).abs() >
            _keyframeFractionCompareEpsilon ||
        a[i].stockId != b[i].stockId ||
        !a[i].reframe.approximatelyEquals(b[i].reframe) ||
        !_areRecipesEquivalent(a[i].recipe, b[i].recipe)) {
      return false;
    }
  }
  return true;
}

bool _areRecipesEquivalent(FilmRecipe a, FilmRecipe b) =>
    !_differs(a.exposureCompensation, b.exposureCompensation) &&
    !_hasOtherRecipeEdits(a, b);

bool _differs(double a, double b, [double epsilon = _recipeEditEpsilon]) =>
    (a - b).abs() > epsilon;

bool _hueDiffers(double a, double b) {
  final raw = (a - b).abs() % LayoutConstants.hueFullCircleDegrees;
  final shortest = raw > _halfCircleDegrees
      ? LayoutConstants.hueFullCircleDegrees - raw
      : raw;
  return shortest > _hueEditEpsilonDegrees;
}

bool _colorMatrixDiffers(Float32List a, Float32List b) {
  if (a.length != b.length) {
    return true;
  }
  for (var i = 0; i < a.length; i++) {
    if (_differs(a[i], b[i])) {
      return true;
    }
  }
  return false;
}

bool _hasWhiteBalanceEdit(FilmRecipe u, FilmRecipe b) {
  if (u.smartAwb != b.smartAwb) {
    return true;
  }
  if (u.smartAwb) {
    return _differs(u.awbShiftKelvin, b.awbShiftKelvin, _wbKelvinEditEpsilon) ||
        _differs(u.awbShiftTint, b.awbShiftTint, _wbTintEditEpsilon);
  }
  return _differs(u.temperature, b.temperature, _wbKelvinEditEpsilon) ||
      _differs(u.tint, b.tint, _wbTintEditEpsilon);
}

bool _hasHslBandEdit(FilmRecipe u, FilmRecipe b) {
  for (final band in HslColorBand.values) {
    if (_differs(
          u.hueForBand(band),
          b.hueForBand(band),
          LayoutConstants.hslHueActiveEpsilonDeg,
        ) ||
        _differs(u.saturationForBand(band), b.saturationForBand(band)) ||
        _differs(u.luminanceForBand(band), b.luminanceForBand(band))) {
      return true;
    }
  }
  return false;
}

bool _hasSplitToneEdit(FilmRecipe u, FilmRecipe b) {
  if (_differs(u.splitShadowSaturation, b.splitShadowSaturation) ||
      _differs(u.splitHighlightSaturation, b.splitHighlightSaturation)) {
    return true;
  }
  final hasActiveSplit = u.splitShadowSaturation > _recipeEditEpsilon ||
      u.splitHighlightSaturation > _recipeEditEpsilon;
  if (!hasActiveSplit) {
    return false;
  }
  return _differs(u.splitBalance, b.splitBalance) ||
      _hueDiffers(u.splitShadowHue, b.splitShadowHue) ||
      _hueDiffers(u.splitHighlightHue, b.splitHighlightHue);
}

bool _hasTonerEdit(
  FilmRecipe u,
  FilmRecipe b, {
  required bool tonerAlreadyNamed,
}) {
  if (!tonerAlreadyNamed) {
    return u.darkroomToner != b.darkroomToner ||
        _differs(u.tonerIntensity, b.tonerIntensity) ||
        _differs(u.tonerBalance, b.tonerBalance);
  }
  final hasCustomTonerIntensity =
      _differs(u.tonerIntensity, b.tonerIntensity) &&
          _differs(u.tonerIntensity, AppConstants.defaultTonerIntensity);
  return hasCustomTonerIntensity || _differs(u.tonerBalance, b.tonerBalance);
}

bool _hasOtherRecipeEdits(
  FilmRecipe u,
  FilmRecipe b, {
  bool tonerAlreadyNamed = false,
  bool monoFilterAlreadyNamed = false,
  bool horizonAlreadyNamed = false,
  bool tiltAlreadyNamed = false,
}) {
  if (_hasWhiteBalanceEdit(u, b) ||
      _hasSplitToneEdit(u, b) ||
      _hasHslBandEdit(u, b) ||
      _hasTonerEdit(u, b, tonerAlreadyNamed: tonerAlreadyNamed) ||
      _colorMatrixDiffers(u.colorMatrix, b.colorMatrix)) {
    return true;
  }
  if ((!monoFilterAlreadyNamed &&
          u.monoContrastFilter != b.monoContrastFilter) ||
      u.monochromeMode != b.monochromeMode ||
      u.smartExposure != b.smartExposure ||
      u.crossProcessMode != b.crossProcessMode ||
      u.bleachBypassMode != b.bleachBypassMode ||
      u.infraredMode != b.infraredMode ||
      u.solarizationMode != b.solarizationMode ||
      u.filmFormatGauge != b.filmFormatGauge ||
      u.negativeScanInversion != b.negativeScanInversion ||
      u.framingMask != b.framingMask ||
      u.framingMaskMode != b.framingMaskMode ||
      u.desqueezeRatio != b.desqueezeRatio ||
      u.flareStreakTint != b.flareStreakTint ||
      u.apertureBlades != b.apertureBlades ||
      u.lensCorrection != b.lensCorrection ||
      u.tonemapMode != b.tonemapMode ||
      u.colorSpace != b.colorSpace) {
    return true;
  }
  return _differs(u.contrast, b.contrast) ||
      _differs(u.saturation, b.saturation) ||
      _differs(u.shadowLift, b.shadowLift) ||
      _differs(u.highlightRolloff, b.highlightRolloff) ||
      _differs(u.clarity, b.clarity) ||
      _differs(u.sharpening, b.sharpening) ||
      _differs(u.captureSharpening, b.captureSharpening) ||
      _differs(u.dirCouplerStrength, b.dirCouplerStrength) ||
      _differs(u.denoiseChroma, b.denoiseChroma) ||
      _differs(u.denoiseLuma, b.denoiseLuma) ||
      _differs(u.hdrIntensity, b.hdrIntensity) ||
      _differs(u.grainAmount, b.grainAmount) ||
      _differs(u.grainRoughness, b.grainRoughness) ||
      _differs(u.grainColorCorrelation, b.grainColorCorrelation) ||
      _differs(u.halationAmount, b.halationAmount) ||
      _differs(u.vignetteAmount, b.vignetteAmount) ||
      _differs(u.vignetteMidpoint, b.vignetteMidpoint) ||
      _differs(u.vignetteFeather, b.vignetteFeather) ||
      _differs(u.lightLeakIntensity, b.lightLeakIntensity) ||
      _differs(u.curvesMidpoint, b.curvesMidpoint) ||
      _differs(u.curvesToeR, b.curvesToeR) ||
      _differs(u.curvesToeG, b.curvesToeG) ||
      _differs(u.curvesToeB, b.curvesToeB) ||
      _differs(u.curvesShoulderR, b.curvesShoulderR) ||
      _differs(u.curvesShoulderG, b.curvesShoulderG) ||
      _differs(u.curvesShoulderB, b.curvesShoulderB) ||
      _differs(u.hdGamma, b.hdGamma) ||
      _differs(u.hdToe, b.hdToe) ||
      _differs(u.hdShoulder, b.hdShoulder) ||
      _differs(u.solarizationIntensity, b.solarizationIntensity) ||
      _differs(u.solarizationThreshold, b.solarizationThreshold) ||
      _differs(u.bleachBypassIntensity, b.bleachBypassIntensity) ||
      _differs(u.infraredIntensity, b.infraredIntensity) ||
      _differs(u.diffusionAmount, b.diffusionAmount) ||
      _differs(u.dehazeAmount, b.dehazeAmount) ||
      _differs(u.defringeAmount, b.defringeAmount) ||
      _differs(u.moireSuppression, b.moireSuppression) ||
      _differs(u.hdrHeadroom, b.hdrHeadroom) ||
      _differs(u.flareAnamorphicStreak, b.flareAnamorphicStreak) ||
      _differs(u.flareGhostIntensity, b.flareGhostIntensity) ||
      _differs(u.spectralDispersionAmount, b.spectralDispersionAmount) ||
      _differs(u.chromaticAberrationAmount, b.chromaticAberrationAmount) ||
      _differs(u.lensDistortionAmount, b.lensDistortionAmount) ||
      _differs(u.lensDistortionK2, b.lensDistortionK2) ||
      _differs(u.localTonemapStrength, b.localTonemapStrength) ||
      (!horizonAlreadyNamed && _differs(u.horizonRollDeg, b.horizonRollDeg)) ||
      (!tiltAlreadyNamed &&
          (_differs(u.keystonePitch, b.keystonePitch, _keystoneCueThreshold) ||
              _differs(u.keystoneYaw, b.keystoneYaw, _keystoneCueThreshold))) ||
      _differs(u.blackLevel, b.blackLevel) ||
      _differs(u.dpcThreshold, b.dpcThreshold) ||
      _differs(u.gicThreshold, b.gicThreshold) ||
      _differs(u.lensShadingR, b.lensShadingR) ||
      _differs(u.lensShadingG, b.lensShadingG) ||
      _differs(u.lensShadingB, b.lensShadingB) ||
      u.highlightReconstruct != b.highlightReconstruct;
}
