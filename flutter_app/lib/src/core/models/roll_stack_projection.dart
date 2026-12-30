import '../constants/app_constants.dart';
import 'captured_frame_record.dart';
import 'video_roll_and_recording_state.dart';

const int _primaryOrdinal = 1;
const int _firstVariantOrdinal = 2;
const String _frameIdPrefix = 'FRM-';
const String _videoIdPrefix = 'VID-';
const String _developedVideoIdPrefix = 'DEV-';

int? _tryParseCaptureIdNumber(String id) {
  for (final prefix in const <String>[
    _frameIdPrefix,
    _videoIdPrefix,
    _developedVideoIdPrefix,
  ]) {
    if (id.startsWith(prefix)) {
      final tail = id.substring(prefix.length);
      final variantIdx = tail.indexOf(AppConstants.renderVariantIdInfix);
      if (variantIdx < 0) {
        return int.tryParse(tail);
      }
      if (variantIdx > 0) {
        final suffix = tail.substring(
          variantIdx + AppConstants.renderVariantIdInfix.length,
        );
        final parsedOrd = int.tryParse(suffix);
        if (parsedOrd != null && parsedOrd >= _primaryOrdinal) {
          return int.tryParse(tail.substring(0, variantIdx));
        }
      }
    }
  }
  return null;
}

int? _tryParseVariantSuffixOrdinal(String id, String stackId) {
  final prefix = '$stackId${AppConstants.renderVariantIdInfix}';
  if (!id.startsWith(prefix)) {
    return null;
  }
  final parsed = int.tryParse(id.substring(prefix.length));
  return (parsed != null && parsed >= _primaryOrdinal) ? parsed : null;
}

int _compareStackRenders(CapturedFrameRecord a, CapturedFrameRecord b) {
  final byOrdinal = a.renderOrdinal.compareTo(b.renderOrdinal);
  if (byOrdinal != 0) {
    return byOrdinal;
  }
  final aSuffix =
      _tryParseVariantSuffixOrdinal(a.id, a.effectiveStackId) ??
      a.renderOrdinal;
  final bSuffix =
      _tryParseVariantSuffixOrdinal(b.id, b.effectiveStackId) ??
      b.renderOrdinal;
  final bySuffix = aSuffix.compareTo(bSuffix);
  if (bySuffix != 0) {
    return bySuffix;
  }
  return a.id.compareTo(b.id);
}

final class _StackAccumulator {
  _StackAccumulator({required this.stackId, required this.firstSeenIndex});

  final String stackId;
  int firstSeenIndex;
  final List<(CapturedFrameRecord, int)> members =
      <(CapturedFrameRecord, int)>[];
}

/// Groups [captures] by [CapturedFrameRecord.effectiveStackId] into unified
/// [PhotoRollItem]s sorted newest-exposure-first (`capturedAt` descending).
///
/// Within each stack:
/// - `stackRenders` is sorted deterministically ascending by `(renderOrdinal, id)`.
/// - The active [PhotoRollItem.photo] resolves to `activeRenderIdByStackId[stackId]`
///   when present in `stackRenders`, falling back to `stackRenders.last` so a newly
///   created render (`_r2`, `_r3`, ...) is immediately visible while single-render
///   exposures resolve to `stackRenders.single`.
/// - [PhotoRollItem.capturedAt] always preserves the primary exposure's timestamp
///   (`stackRenders.first.capturedAt`), so saving a new render on an older photo
///   never jumps that stack to the front of the gallery timeline.
List<PhotoRollItem> groupCapturesIntoStackItems(
  List<CapturedFrameRecord> captures, {
  Map<String, String> activeRenderIdByStackId = const <String, String>{},
}) {
  if (captures.isEmpty) {
    return const <PhotoRollItem>[];
  }
  final legacyEpoch = DateTime.fromMillisecondsSinceEpoch(
    AppConstants.legacyRollEpochMs,
    isUtc: true,
  );
  final byStackId = <String, _StackAccumulator>{};
  for (var i = 0; i < captures.length; i++) {
    final capture = captures[i];
    final stackId = capture.effectiveStackId;
    final bucket = byStackId.putIfAbsent(
      stackId,
      () => _StackAccumulator(stackId: stackId, firstSeenIndex: i),
    );
    bucket.members.add((capture, i));
  }

  final indexedItems = <({PhotoRollItem item, int primaryIndex})>[];
  for (final bucket in byStackId.values) {
    bucket.members.sort((a, b) => _compareStackRenders(a.$1, b.$1));
    final sortedRenders = <CapturedFrameRecord>[
      for (final (record, _) in bucket.members) record,
    ];
    final primaryRecord = sortedRenders.first;
    final primaryIndex = bucket.members.first.$2;
    final primaryCapturedAt =
        primaryRecord.capturedAt ??
        sortedRenders.map((r) => r.capturedAt).nonNulls.firstOrNull ??
        legacyEpoch.add(Duration(seconds: captures.length - primaryIndex));

    final preferredRenderId = activeRenderIdByStackId[bucket.stackId];
    final activePhoto = preferredRenderId != null
        ? (sortedRenders.where((r) => r.id == preferredRenderId).firstOrNull ??
              sortedRenders.last)
        : sortedRenders.last;

    indexedItems.add((
      item: PhotoRollItem(
        photo: activePhoto,
        capturedAt: primaryCapturedAt,
        stackRenders: sortedRenders,
      ),
      primaryIndex: primaryIndex,
    ));
  }

  indexedItems.sort((a, b) {
    final byTime = b.item.capturedAt.compareTo(a.item.capturedAt);
    if (byTime != 0) {
      return byTime;
    }
    final aNum = _tryParseCaptureIdNumber(a.item.stackId);
    final bNum = _tryParseCaptureIdNumber(b.item.stackId);
    if (aNum != null && bNum != null && aNum != bNum) {
      return bNum.compareTo(aNum);
    }
    return a.primaryIndex.compareTo(b.primaryIndex);
  });

  return List<PhotoRollItem>.unmodifiable(<PhotoRollItem>[
    for (final entry in indexedItems) entry.item,
  ]);
}

/// Computes deduplicated prunable RAW negative statistics grouped by
/// [CapturedFrameRecord.effectiveRawOwnerId] with zero double-counting across
/// stacked renders.
///
/// A shared RAW (`effectiveRawOwnerId`) is prunable if and only if:
/// 1. At least one record in that group retains an internal RAW negative (`summary.hasNegative`).
/// 2. At least one non-developing render in that group has `hasRenderedOutput == true`.
/// 3. The group is NOT a sole `isRawOnly` record (`!(group.length == 1 && group.first.isRawOnly)`),
///    guaranteeing at least one valid rendered image survives after pruning the shared DNG.
({int count, int totalBytes, Set<String> prunableRawOwnerIds})
computeDeduplicatedPrunableRawStats(Iterable<CapturedFrameRecord> captures) {
  final groupsByOwner = <String, List<CapturedFrameRecord>>{};
  for (final record in captures) {
    groupsByOwner
        .putIfAbsent(record.effectiveRawOwnerId, () => <CapturedFrameRecord>[])
        .add(record);
  }

  var count = 0;
  var totalBytes = 0;
  final prunableOwners = <String>{};

  for (final entry in groupsByOwner.entries) {
    final ownerId = entry.key;
    final group = entry.value;
    final hasNegative = group.any((r) => r.summary.hasNegative);
    if (!hasNegative) {
      continue;
    }
    final isSoleRawOnly = group.length == 1 && group.first.isRawOnly;
    final hasRenderedSurvivor = group.any(
      (r) => !r.isDeveloping && r.hasRenderedOutput,
    );
    if (isSoleRawOnly || !hasRenderedSurvivor) {
      continue;
    }
    var ownerBytes = 0;
    for (final r in group) {
      if (r.summary.hasNegative && r.dngSizeBytes > ownerBytes) {
        ownerBytes = r.dngSizeBytes;
      }
    }
    count += 1;
    totalBytes += ownerBytes;
    prunableOwners.add(ownerId);
  }

  return (
    count: count,
    totalBytes: totalBytes,
    prunableRawOwnerIds: Set<String>.unmodifiable(prunableOwners),
  );
}

/// Sums total RAW `.dng` bytes across [captures] deduplicated by
/// [CapturedFrameRecord.effectiveRawOwnerId] (including `isRawOnly` and
/// developing negatives so storage breakdowns never double-count shared DNGs).
int computeDeduplicatedRawNegativeBytes(
  Iterable<CapturedFrameRecord> captures,
) {
  final bytesByOwner = <String, int>{};
  for (final record in captures) {
    if (!record.summary.hasNegative) {
      continue;
    }
    final ownerId = record.effectiveRawOwnerId;
    final candidateBytes = record.dngSizeBytes;
    final previous = bytesByOwner[ownerId] ?? 0;
    if (candidateBytes > previous) {
      bytesByOwner[ownerId] = candidateBytes;
    }
  }
  var total = 0;
  for (final size in bytesByOwner.values) {
    total += size;
  }
  return total;
}

/// Allocates the next monotonic, collision-free 1-based `renderOrdinal` (`>= 2`)
/// for [stackId] across [allActiveAndTrashed] records.
int nextRenderVariantOrdinal(
  String stackId,
  Iterable<CapturedFrameRecord> allActiveAndTrashed,
) {
  final existingIds = <String>{};
  var maxExistingOrdinal = _primaryOrdinal;
  for (final record in allActiveAndTrashed) {
    existingIds.add(record.id);
    final suffixOrd = _tryParseVariantSuffixOrdinal(record.id, stackId);
    if (record.effectiveStackId == stackId ||
        record.id == stackId ||
        suffixOrd != null) {
      if (record.renderOrdinal > maxExistingOrdinal) {
        maxExistingOrdinal = record.renderOrdinal;
      }
      if (suffixOrd != null && suffixOrd > maxExistingOrdinal) {
        maxExistingOrdinal = suffixOrd;
      }
    }
  }
  var candidate = maxExistingOrdinal + 1;
  if (candidate < _firstVariantOrdinal) {
    candidate = _firstVariantOrdinal;
  }
  while (existingIds.contains(
    '$stackId${AppConstants.renderVariantIdInfix}$candidate',
  )) {
    candidate += 1;
  }
  return candidate;
}

/// Allocates a monotonic, collision-free variant ID `'${stackId}_r$nextOrdinal'`
/// (`nextOrdinal >= 2`) across [allActiveAndTrashed] records.
String nextRenderVariantId(
  String stackId,
  Iterable<CapturedFrameRecord> allActiveAndTrashed,
) {
  final nextOrdinal = nextRenderVariantOrdinal(stackId, allActiveAndTrashed);
  return '$stackId${AppConstants.renderVariantIdInfix}$nextOrdinal';
}

int _compareVideoStackRenders(VideoRollItem a, VideoRollItem b) {
  final byOrdinal = a.renderOrdinal.compareTo(b.renderOrdinal);
  if (byOrdinal != 0) {
    return byOrdinal;
  }
  final aSuffix =
      _tryParseVariantSuffixOrdinal(a.id, a.effectiveStackId) ??
      a.renderOrdinal;
  final bSuffix =
      _tryParseVariantSuffixOrdinal(b.id, b.effectiveStackId) ??
      b.renderOrdinal;
  final bySuffix = aSuffix.compareTo(bSuffix);
  if (bySuffix != 0) {
    return bySuffix;
  }
  return a.id.compareTo(b.id);
}

final class _VideoStackAccumulator {
  _VideoStackAccumulator({required this.stackId, required this.firstSeenIndex});

  final String stackId;
  final int firstSeenIndex;
  final List<(VideoRollItem, int)> members = <(VideoRollItem, int)>[];
}

/// Groups [clips] by [VideoRollItem.effectiveStackId] into unified
/// [VideoRollItem] stack representatives sorted newest-capture-first.
///
/// Single-version clips are returned directly without re-allocation; multi-version
/// stacks expose ordered `stackRenders` and resolve their active variant via
/// `activeRenderIdByStackId[stackId]` (defaulting to the latest render).
List<VideoRollItem> groupVideoClipsIntoStackItems(
  List<VideoRollItem> clips, {
  Map<String, String> activeRenderIdByStackId = const <String, String>{},
}) {
  if (clips.isEmpty) {
    return const <VideoRollItem>[];
  }
  final byStackId = <String, _VideoStackAccumulator>{};
  for (var i = 0; i < clips.length; i++) {
    final clip = clips[i];
    final stackId = clip.effectiveStackId;
    byStackId
        .putIfAbsent(
          stackId,
          () => _VideoStackAccumulator(stackId: stackId, firstSeenIndex: i),
        )
        .members
        .add((clip, i));
  }

  final indexedItems = <({VideoRollItem item, int primaryIndex})>[];
  for (final bucket in byStackId.values) {
    if (bucket.members.length == 1) {
      final (single, idx) = bucket.members.single;
      indexedItems.add((
        item: single.isStacked ? single.copyWith() : single,
        primaryIndex: idx,
      ));
      continue;
    }
    bucket.members.sort((a, b) => _compareVideoStackRenders(a.$1, b.$1));
    final sortedRenders = <VideoRollItem>[
      for (final (clip, _) in bucket.members) clip,
    ];
    final primaryClip = sortedRenders.first;
    final primaryIndex = bucket.members.first.$2;
    final preferredId = activeRenderIdByStackId[bucket.stackId];
    final activeClip = preferredId != null
        ? (sortedRenders.where((c) => c.id == preferredId).firstOrNull ??
              sortedRenders.last)
        : sortedRenders.last;
    indexedItems.add((
      item: activeClip.copyWith(
        capturedAt: primaryClip.capturedAt,
        stackRenders: sortedRenders,
      ),
      primaryIndex: primaryIndex,
    ));
  }

  indexedItems.sort((a, b) {
    final byTime = b.item.capturedAt.compareTo(a.item.capturedAt);
    if (byTime != 0) {
      return byTime;
    }
    final aNum = _tryParseCaptureIdNumber(a.item.effectiveStackId);
    final bNum = _tryParseCaptureIdNumber(b.item.effectiveStackId);
    if (aNum != null && bNum != null && aNum != bNum) {
      return bNum.compareTo(aNum);
    }
    return a.primaryIndex.compareTo(b.primaryIndex);
  });

  return List<VideoRollItem>.unmodifiable(<VideoRollItem>[
    for (final entry in indexedItems) entry.item,
  ]);
}

/// Allocates the next monotonic, collision-free 1-based `renderOrdinal` (`>= 2`)
/// for a video [stackId] across [allActiveAndTrashed] clips.
int nextVideoRenderVariantOrdinal(
  String stackId,
  Iterable<VideoRollItem> allActiveAndTrashed,
) {
  final existingIds = <String>{};
  var maxExistingOrdinal = _primaryOrdinal;
  for (final clip in allActiveAndTrashed) {
    existingIds.add(clip.id);
    final suffixOrd = _tryParseVariantSuffixOrdinal(clip.id, stackId);
    if (clip.effectiveStackId == stackId ||
        clip.id == stackId ||
        suffixOrd != null) {
      if (clip.renderOrdinal > maxExistingOrdinal) {
        maxExistingOrdinal = clip.renderOrdinal;
      }
      if (suffixOrd != null && suffixOrd > maxExistingOrdinal) {
        maxExistingOrdinal = suffixOrd;
      }
    }
  }
  var candidate = maxExistingOrdinal + 1;
  if (candidate < _firstVariantOrdinal) {
    candidate = _firstVariantOrdinal;
  }
  while (existingIds.contains(
    '$stackId${AppConstants.renderVariantIdInfix}$candidate',
  )) {
    candidate += 1;
  }
  return candidate;
}

/// Allocates a collision-free video variant ID `'${stackId}_r$nextOrdinal'`
/// (`nextOrdinal >= 2`) across [allActiveAndTrashed] clips.
String nextVideoRenderVariantId(
  String stackId,
  Iterable<VideoRollItem> allActiveAndTrashed,
) {
  final nextOrdinal = nextVideoRenderVariantOrdinal(
    stackId,
    allActiveAndTrashed,
  );
  return '$stackId${AppConstants.renderVariantIdInfix}$nextOrdinal';
}
