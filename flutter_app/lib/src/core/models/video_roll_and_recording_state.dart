import 'package:flutter/foundation.dart';

import '../../rust/capture/gps.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../../services/hardware_camera_models.dart';
import '../constants/app_constants.dart';
import '../utils/fmc_media_naming.dart';
import 'camera_enums.dart' show tryParseFilmStockId;
import 'camera_state.dart';

export 'capture_mode_and_recording_state.dart';
export 'roll_stack_projection.dart';
export 'video_grade_keyframes.dart';

part 'video_roll_item_json_codec.dart';

/// Unified Darkroom roll entry (`S7`): either a still [PhotoRollItem] or a recorded [VideoRollItem].
sealed class RollItem {
  const RollItem();

  String get id;
  DateTime get capturedAt;
  DateTime? get trashedAt;
}

/// Still photo entry in the unified Darkroom roll.
final class PhotoRollItem extends RollItem {
  PhotoRollItem({
    required this.photo,
    required this.capturedAt,
    List<CapturedFrameRecord>? stackRenders,
  }) : stackRenders = List<CapturedFrameRecord>.unmodifiable(
          (stackRenders != null && stackRenders.isNotEmpty)
              ? stackRenders
              : <CapturedFrameRecord>[photo],
        );

  final CapturedFrameRecord photo;

  /// Ordered sibling render variants belonging to this stack (`renderOrdinal` ascending).
  final List<CapturedFrameRecord> stackRenders;

  @override
  final DateTime capturedAt;

  @override
  DateTime? get trashedAt => photo.trashedAt;

  @override
  String get id => photo.id;

  /// Canonical stack identifier shared by all sibling renders of this exposure.
  String get stackId => photo.effectiveStackId;

  /// Number of sibling renders in [stackRenders] (`>= 1`).
  int get renderCount => stackRenders.length;

  /// True when this exposure has two or more sibling renders in its stack.
  bool get isStacked => stackRenders.length > 1;

  /// True when the active [photo] holds an undeveloped RAW negative without a rendered output.
  bool get isRawOnly => photo.isRawOnly;

  /// True when any render in [stackRenders] retains an internal RAW negative.
  bool get hasSharedNegative => stackRenders.any((r) => r.summary.hasNegative);
}

/// Whether a [VideoRollItem.videoFilePath] names a file a recorder produced.
enum VideoClipFileStatus {
  /// A recorder or the Log development service wrote the clip file.
  recorded,

  /// The path is only reserved: the clip was recorded without camera
  /// hardware (Calibration Bench), so no file was ever written there.
  placeholder,
}

/// Recorded graded SDR or 10-bit Log video clip entry in the unified Darkroom roll (`S7` & `S7b`).
final class VideoRollItem extends RollItem {
  VideoRollItem({
    required this.id,
    required this.capturedAt,
    required this.videoFilePath,
    required this.fileStatus,
    required this.posterBmpBytes,
    required this.width,
    required this.height,
    required this.fps,
    required this.duration,
    required this.droppedFrames,
    this.orientationDegrees = 0,
    required this.is10BitLog,
    required this.logSourceLabel,
    required this.stockId,
    required this.recipeSnapshot,
    this.pushPullStop = FilmPushPullStop.boxSpeed,
    this.logSource = HardwareLogSource.none,
    this.xmpSidecarPath,
    this.isPlayingInline = false,
    this.developedFromLogClipId,
    this.recordedFrameBmps = const <Uint8List>[],
    this.developedVideoPath,
    this.pendingDevelopJobId,
    this.developProgress,
    this.developError,
    this.exportBasename,
    this.savedVideoLibraryUri,
    this.pendingLibraryAutoSave = false,
    this.hasUnsavedEdits = false,
    this.trashedAt,
    String? userCaption,
    this.utcOffsetMinutes,
    this.gps,
    this.scopes,
    this.ungradedPosterBmpBytes,
    this.rawLogPosterBmpBytes,
    this.selectedPreviewFrameIndex = 0,
    this.selectedPreviewTimeMs,
    this.stackId,
    this.renderOrdinal = 1,
    String? savedCubeLutId,
    double? customLutMixStrength,
    List<VideoGradeKeyframe> gradeKeyframes = const <VideoGradeKeyframe>[],
    this.trimStartMs,
    this.trimEndMs,
    double playbackSpeed = VideoPlaybackSpeedPreset.defaultSpeed,
    double cropZoom = VideoFrameReframe.minZoom,
    double panX = 0.0,
    double panY = 0.0,
    List<VideoRollItem>? stackRenders,
  })  : userCaption = CapturedFrameRecord.normalizeUserCaption(userCaption),
        savedCubeLutId =
            CapturedFrameRecord.normalizeUserCaption(savedCubeLutId),
        customLutMixStrength =
            customLutMixStrength != null && customLutMixStrength.isFinite
                ? customLutMixStrength.clamp(
                    ProStudioPreferences.minCustomLutMixStrength,
                    ProStudioPreferences.maxCustomLutMixStrength,
                  )
                : null,
        gradeKeyframes = List<VideoGradeKeyframe>.unmodifiable(gradeKeyframes),
        playbackSpeed = VideoPlaybackSpeedPreset.sanitize(playbackSpeed),
        cropZoom = VideoFrameReframe(cropZoom: cropZoom).sanitized.cropZoom,
        panX = VideoFrameReframe(panX: panX).sanitized.panX,
        panY = VideoFrameReframe(panY: panY).sanitized.panY,
        _stackRenders = stackRenders != null && stackRenders.isNotEmpty
            ? List<VideoRollItem>.unmodifiable(stackRenders)
            : null;

  @override
  final String id;

  @override
  final DateTime capturedAt;

  @override
  final DateTime? trashedAt;

  /// Optional user-authored clip caption (trimmed, `null` when empty).
  final String? userCaption;

  /// Local civil UTC offset in minutes at capture or edit time, when recorded.
  final int? utcOffsetMinutes;

  /// Geographic coordinates associated with this video clip, if present.
  final GpsCoordinates? gps;

  /// Optional hydrated [FrameScopes] computed from the clip's graded poster frame.
  final FrameScopes? scopes;

  /// Optional display-neutral ungraded baseline BMP for `A/B` split compare in Film Lab.
  final Uint8List? ungradedPosterBmpBytes;

  /// Optional preserved 10-bit Log source poster BMP so repeated re-edits and
  /// cold restarts always re-grade the original Log frame rather than a baked positive.
  final Uint8List? rawLogPosterBmpBytes;

  /// Active preview frame index within [recordedFrameBmps] selected in Film Lab (`0`-based).
  final int selectedPreviewFrameIndex;

  /// Optional continuous millisecond scrub cursor in `[0, duration.inMilliseconds]`
  /// used for frame-accurate Film Lab video scrubbing and single-frame stepping.
  final int? selectedPreviewTimeMs;

  /// Optional stack identifier grouping multiple non-destructive video renders
  /// sharing the same source [videoFilePath].
  final String? stackId;

  /// 1-based render variant ordinal within [effectiveStackId].
  final int renderOrdinal;

  /// Optional saved `.cube` 3D LUT identifier scoped to this video version.
  final String? savedCubeLutId;

  /// Optional `.cube` 3D LUT mix strength (`[0.0, 1.0]`) scoped to this video version.
  final double? customLutMixStrength;

  /// Timed film-look keyframes pinned along this clip (`0.0..1.0`) for smooth
  /// look crossfading during live Film Lab preview and offline clip development.
  final List<VideoGradeKeyframe> gradeKeyframes;

  /// Optional non-destructive cut-in timestamp in milliseconds (`null` = `0 ms`).
  final int? trimStartMs;

  /// Optional non-destructive cut-out timestamp in milliseconds (`null` = full clip end).
  final int? trimEndMs;

  /// Non-destructive playback speed multiplier (`0.25..4.0`, `1.0` = original speed).
  final double playbackSpeed;

  /// Active non-destructive crop zoom factor (`1.0..2.0`, `1.0` = full uncropped frame).
  final double cropZoom;

  /// Active horizontal pan anchor (`-1.0..1.0`, `0.0` = centered).
  final double panX;

  /// Active vertical pan anchor (`-1.0..1.0`, `0.0` = centered).
  final double panY;

  /// Current active [VideoFrameReframe] transform.
  VideoFrameReframe get reframe => VideoFrameReframe(
        cropZoom: cropZoom,
        panX: panX,
        panY: panY,
      ).sanitized;

  /// True when [playbackSpeed] differs from `1.0×`.
  bool get hasCustomSpeed => VideoPlaybackSpeedPreset.isCustom(playbackSpeed);

  /// True when either static or keyframed crop/pan reframe is active.
  bool get hasCustomReframe =>
      !reframe.isIdentity || gradeKeyframes.any((k) => !k.reframe.isIdentity);

  /// True when either non-destructive trim cut-in or cut-out is active.
  bool get hasTrim =>
      (trimStartMs != null && trimStartMs! > 0) ||
      (trimEndMs != null &&
          duration.inMilliseconds > 0 &&
          trimEndMs! < duration.inMilliseconds);

  /// Single-frame duration in milliseconds derived from [fps].
  int get singleFrameStepMs {
    const maxNominalFps = 240;
    final safeFps = fps.clamp(1, maxNominalFps);
    return (Duration.millisecondsPerSecond / safeFps)
        .round()
        .clamp(1, Duration.millisecondsPerSecond);
  }

  /// True when this clip represents a real recorded file with valid duration & FPS
  /// suitable for exact `M:SS.ff` frame timecode scrubbing.
  bool get supportsExactFrameTimecode =>
      fileStatus == VideoClipFileStatus.recorded &&
      duration > Duration.zero &&
      fps > 0;

  /// Active normalized timeline fraction in `[0.0, 1.0]`, preferring
  /// [selectedPreviewTimeMs] when set for sub-stop frame precision.
  double get activePreviewFraction {
    final totalMs = duration.inMilliseconds;
    final exactMs = selectedPreviewTimeMs;
    if (exactMs != null && totalMs > 0) {
      return (exactMs / totalMs).clamp(0.0, 1.0);
    }
    return timelineFractionForIndex(selectedPreviewFrameIndex);
  }

  /// Normalized cut-in fraction in `[0.0, 1.0]`.
  double get trimStartFraction {
    final totalMs = duration.inMilliseconds;
    if (totalMs <= 0 || trimStartMs == null || trimStartMs! <= 0) {
      return 0.0;
    }
    return (trimStartMs! / totalMs).clamp(0.0, 1.0);
  }

  /// Normalized cut-out fraction in `[0.0, 1.0]`.
  double get trimEndFraction {
    final totalMs = duration.inMilliseconds;
    if (totalMs <= 0 || trimEndMs == null) {
      return 1.0;
    }
    return (trimEndMs! / totalMs).clamp(trimStartFraction, 1.0);
  }

  /// Effective duration after applying optional [trimStartMs] / [trimEndMs].
  Duration get effectiveTrimmedDuration {
    final totalMs = duration.inMilliseconds;
    if (totalMs <= 0) {
      return duration;
    }
    final start = (trimStartMs ?? 0).clamp(0, totalMs);
    final end = (trimEndMs ?? totalMs).clamp(start, totalMs);
    return Duration(milliseconds: (end - start).clamp(0, totalMs));
  }

  /// Effective rendered playback duration after both trim cuts and [playbackSpeed].
  Duration get effectiveOutputDuration {
    final trimmed = effectiveTrimmedDuration;
    if (!hasCustomSpeed || trimmed <= Duration.zero) {
      return trimmed;
    }
    final scaledMs = (trimmed.inMilliseconds / playbackSpeed).round();
    return Duration(milliseconds: scaledMs < 1 ? 1 : scaledMs);
  }

  final List<VideoRollItem>? _stackRenders;

  /// Canonical stack identifier shared by all sibling versions of this video clip.
  String get effectiveStackId {
    final raw = stackId?.trim();
    return (raw != null && raw.isNotEmpty) ? raw : id;
  }

  /// Ordered sibling video versions in this stack (`>= 1`).
  List<VideoRollItem> get stackRenders =>
      _stackRenders ?? List<VideoRollItem>.unmodifiable(<VideoRollItem>[this]);

  /// Number of sibling video versions in [stackRenders].
  int get renderCount => _stackRenders?.length ?? 1;

  /// True when this video has two or more non-destructive versions in its stack.
  bool get isStacked => renderCount > 1;

  /// True when this clip retains a recorded 10-bit Log negative master on disk.
  bool get hasLogMaster =>
      is10BitLog &&
      fileStatus == VideoClipFileStatus.recorded &&
      videoFilePath.trim().isNotEmpty;

  /// True when this clip holds an undeveloped 10-bit Log negative with no active graded output.
  bool get isLogOnly =>
      is10BitLog && developedVideoPath == null && !isDeveloping;

  /// True when this clip has been soft-deleted into the Darkroom Trash Bin.
  bool get isTrashed => trashedAt != null;

  /// Default number of evenly spaced timeline stops offered in Film Lab when
  /// in-memory [recordedFrameBmps] have not yet been hydrated from the `.mp4`.
  static const int defaultTimelineScrubStops = 16;

  /// Effective stop count along the Film Lab video timeline ruler (`>= 2` for
  /// every recorded or non-zero-duration clip).
  int get effectiveTimelineStopCount {
    if (recordedFrameBmps.length >= 2) {
      return recordedFrameBmps.length;
    }
    if (duration > Duration.zero ||
        fileStatus == VideoClipFileStatus.recorded) {
      return defaultTimelineScrubStops;
    }
    return recordedFrameBmps.length;
  }

  /// Normalized clip timestamp (`[0.0, 1.0]`) for timeline stop [index].
  double timelineFractionForIndex(int index) {
    final count = effectiveTimelineStopCount;
    if (count <= 1) {
      return 0.0;
    }
    final clamped = index.clamp(0, count - 1);
    return (clamped / (count - 1)).clamp(0.0, 1.0);
  }

  /// Self-accessor for pattern-matching (`VideoRollItem(:final video)`).
  VideoRollItem get video => this;

  final String videoFilePath;
  final VideoClipFileStatus fileStatus;
  final String? xmpSidecarPath;
  final Uint8List posterBmpBytes;
  final int width;
  final int height;
  final int fps;
  final Duration duration;
  final int droppedFrames;

  /// Recorded clockwise capture orientation in degrees (`0`, `90`, `180`, `270`).
  final int orientationDegrees;
  final bool is10BitLog;
  final String logSourceLabel;
  final HardwareLogSource logSource;
  final FilmStockId stockId;
  final FilmRecipe recipeSnapshot;
  final FilmPushPullStop pushPullStop;
  final bool isPlayingInline;
  final String? developedFromLogClipId;
  final List<Uint8List> recordedFrameBmps;

  /// Graded clip developed from the negative at [videoFilePath] through the film-stock
  /// pipeline, or `null` until development finishes. The negative is always kept.
  final String? developedVideoPath;

  /// Active or checkpointed background job ID when developing, else `null`.
  final String? pendingDevelopJobId;

  /// Development progress (`0..1`) while the negative is being developed, else `null`.
  final double? developProgress;

  /// Why the last development failed, if it did.
  final String? developError;

  /// Canonical `FMC_YYYYMMDD_HHMMSS` stem assigned at capture.
  final String? exportBasename;

  /// System library / disk URI where this video clip was last saved.
  final String? savedVideoLibraryUri;

  /// True when an automatic system-library save is pending completion across restarts.
  final bool pendingLibraryAutoSave;

  /// True when re-graded/edited since the last library save.
  final bool hasUnsavedEdits;

  /// Resolved `FMC_YYYYMMDD_HHMMSS` basename, falling back to [capturedAt] for v1 entries.
  String get effectiveExportBasename =>
      (exportBasename != null && exportBasename!.isNotEmpty)
          ? exportBasename!
          : FmcMediaNaming.formatBasename(
              capturedAt,
              utcOffsetMinutes: utcOffsetMinutes,
            );

  /// True when saved to the system library / disk.
  bool get isSavedToLibrary =>
      savedVideoLibraryUri != null && savedVideoLibraryUri!.isNotEmpty;

  /// True when a video export has been saved to the system library or disk (`S38.3`).
  bool get hasSavedExport =>
      savedVideoLibraryUri != null && savedVideoLibraryUri!.isNotEmpty;

  /// True when 1-tap Save should highlight in warm brass.
  bool get needsLibrarySave => hasUnsavedEdits || !isSavedToLibrary;

  /// Whether the negative is currently being developed.
  bool get isDeveloping => developProgress != null;

  /// The clip to play and share: the developed positive once it exists, else the negative.
  String get playbackPath => developedVideoPath ?? videoFilePath;

  String get resolutionLabel => '$width×$height';
  String get fpsLabel => '${fps}fps';
  String get durationLabel => formatClipDurationMmSs(effectiveOutputDuration);

  /// Files handed to the native share sheet: the developed positive (if one
  /// exists), the recorded negative clip, and its XMP sidecar; or nothing
  /// when no recorder wrote the clip file.
  List<String> get sharePaths => sharePathsFor(stripMetadata: false);

  /// Shareable file paths, excluding `.xmp` sidecars when [stripMetadata] is `true`.
  List<String> sharePathsFor({required bool stripMetadata}) {
    if (fileStatus != VideoClipFileStatus.recorded) return const <String>[];
    final sidecar = stripMetadata ? null : xmpSidecarPath;
    final dev = developedVideoPath;
    return <String>[
      if (dev != null && dev.isNotEmpty && dev != videoFilePath) dev,
      videoFilePath,
      if (sidecar != null && sidecar.isNotEmpty) sidecar,
    ];
  }

  Map<String, Object?> toJson({
    required String posterKey,
    String? rawLogPosterKey,
    required String Function(FilmRecipe recipe) encodeRecipe,
  }) =>
      _videoRollItemToJson(
        this,
        posterKey: posterKey,
        rawLogPosterKey: rawLogPosterKey,
        encodeRecipe: encodeRecipe,
      );

  static VideoRollItem? fromJson(
    Map<String, Object?> json, {
    required Uint8List posterBmpBytes,
    Uint8List? rawLogPosterBmpBytes,
    required FilmRecipe Function(String recipeJson) decodeRecipe,
  }) =>
      tryFromJson(
        json,
        posterBmpBytes: posterBmpBytes,
        rawLogPosterBmpBytes: rawLogPosterBmpBytes,
        decodeRecipe: decodeRecipe,
      );

  static VideoRollItem? tryFromJson(
    Map<String, Object?> json, {
    required Uint8List posterBmpBytes,
    Uint8List? rawLogPosterBmpBytes,
    required FilmRecipe Function(String recipeJson) decodeRecipe,
  }) =>
      _videoRollItemTryFromJson(
        json,
        posterBmpBytes: posterBmpBytes,
        rawLogPosterBmpBytes: rawLogPosterBmpBytes,
        decodeRecipe: decodeRecipe,
      );

  VideoRollItem copyWith({
    String? id,
    DateTime? capturedAt,
    String? videoFilePath,
    VideoClipFileStatus? fileStatus,
    String? xmpSidecarPath,
    Uint8List? posterBmpBytes,
    int? width,
    int? height,
    int? fps,
    Duration? duration,
    int? droppedFrames,
    int? orientationDegrees,
    bool? is10BitLog,
    String? logSourceLabel,
    HardwareLogSource? logSource,
    FilmStockId? stockId,
    FilmRecipe? recipeSnapshot,
    FilmPushPullStop? pushPullStop,
    bool? isPlayingInline,
    String? developedFromLogClipId,
    List<Uint8List>? recordedFrameBmps,
    String? developedVideoPath,
    bool clearDevelopedVideoPath = false,
    String? pendingDevelopJobId,
    bool clearPendingDevelopJobId = false,
    double? developProgress,
    bool clearDevelopProgress = false,
    String? developError,
    bool clearDevelopError = false,
    String? exportBasename,
    String? savedVideoLibraryUri,
    bool clearSavedVideoLibraryUri = false,
    bool? pendingLibraryAutoSave,
    bool? hasUnsavedEdits,
    DateTime? trashedAt,
    bool clearTrashedAt = false,
    String? userCaption,
    bool clearUserCaption = false,
    int? utcOffsetMinutes,
    bool clearUtcOffsetMinutes = false,
    GpsCoordinates? gps,
    bool clearGps = false,
    FrameScopes? scopes,
    bool clearScopes = false,
    Uint8List? ungradedPosterBmpBytes,
    bool clearUngradedPosterBmpBytes = false,
    Uint8List? rawLogPosterBmpBytes,
    bool clearRawLogPosterBmpBytes = false,
    int? selectedPreviewFrameIndex,
    int? selectedPreviewTimeMs,
    bool clearSelectedPreviewTimeMs = false,
    String? stackId,
    int? renderOrdinal,
    String? savedCubeLutId,
    bool clearSavedCubeLutId = false,
    double? customLutMixStrength,
    bool clearCustomLutMixStrength = false,
    List<VideoGradeKeyframe>? gradeKeyframes,
    int? trimStartMs,
    bool clearTrimStartMs = false,
    int? trimEndMs,
    bool clearTrimEndMs = false,
    double? playbackSpeed,
    double? cropZoom,
    double? panX,
    double? panY,
    List<VideoRollItem>? stackRenders,
  }) {
    return VideoRollItem(
      id: id ?? this.id,
      capturedAt: capturedAt ?? this.capturedAt,
      videoFilePath: videoFilePath ?? this.videoFilePath,
      fileStatus: fileStatus ?? this.fileStatus,
      xmpSidecarPath: xmpSidecarPath ?? this.xmpSidecarPath,
      posterBmpBytes: posterBmpBytes ?? this.posterBmpBytes,
      width: width ?? this.width,
      height: height ?? this.height,
      fps: fps ?? this.fps,
      duration: duration ?? this.duration,
      droppedFrames: droppedFrames ?? this.droppedFrames,
      orientationDegrees: orientationDegrees ?? this.orientationDegrees,
      is10BitLog: is10BitLog ?? this.is10BitLog,
      logSourceLabel: logSourceLabel ?? this.logSourceLabel,
      logSource: logSource ?? this.logSource,
      stockId: stockId ?? this.stockId,
      recipeSnapshot: recipeSnapshot ?? this.recipeSnapshot,
      pushPullStop: pushPullStop ?? this.pushPullStop,
      isPlayingInline: isPlayingInline ?? this.isPlayingInline,
      developedFromLogClipId:
          developedFromLogClipId ?? this.developedFromLogClipId,
      recordedFrameBmps: recordedFrameBmps ?? this.recordedFrameBmps,
      developedVideoPath: clearDevelopedVideoPath
          ? null
          : (developedVideoPath ?? this.developedVideoPath),
      pendingDevelopJobId: clearPendingDevelopJobId
          ? null
          : (pendingDevelopJobId ?? this.pendingDevelopJobId),
      developProgress: clearDevelopProgress
          ? null
          : (developProgress ?? this.developProgress),
      developError:
          clearDevelopError ? null : (developError ?? this.developError),
      exportBasename: exportBasename ?? this.exportBasename,
      savedVideoLibraryUri: clearSavedVideoLibraryUri
          ? null
          : (savedVideoLibraryUri ?? this.savedVideoLibraryUri),
      pendingLibraryAutoSave:
          pendingLibraryAutoSave ?? this.pendingLibraryAutoSave,
      hasUnsavedEdits: hasUnsavedEdits ?? this.hasUnsavedEdits,
      trashedAt: clearTrashedAt ? null : (trashedAt ?? this.trashedAt),
      userCaption: clearUserCaption
          ? null
          : (userCaption != null
              ? CapturedFrameRecord.normalizeUserCaption(userCaption)
              : this.userCaption),
      utcOffsetMinutes: clearUtcOffsetMinutes
          ? null
          : (utcOffsetMinutes ?? this.utcOffsetMinutes),
      gps: clearGps ? null : (gps ?? this.gps),
      scopes: clearScopes ? null : (scopes ?? this.scopes),
      ungradedPosterBmpBytes: clearUngradedPosterBmpBytes
          ? null
          : (ungradedPosterBmpBytes ?? this.ungradedPosterBmpBytes),
      rawLogPosterBmpBytes: clearRawLogPosterBmpBytes
          ? null
          : (rawLogPosterBmpBytes ?? this.rawLogPosterBmpBytes),
      selectedPreviewFrameIndex:
          selectedPreviewFrameIndex ?? this.selectedPreviewFrameIndex,
      selectedPreviewTimeMs: clearSelectedPreviewTimeMs
          ? null
          : (selectedPreviewTimeMs ?? this.selectedPreviewTimeMs),
      stackId: stackId ?? this.stackId,
      renderOrdinal: renderOrdinal ?? this.renderOrdinal,
      savedCubeLutId:
          clearSavedCubeLutId ? null : (savedCubeLutId ?? this.savedCubeLutId),
      customLutMixStrength: clearCustomLutMixStrength
          ? null
          : (customLutMixStrength ?? this.customLutMixStrength),
      gradeKeyframes: gradeKeyframes ?? this.gradeKeyframes,
      trimStartMs: clearTrimStartMs ? null : (trimStartMs ?? this.trimStartMs),
      trimEndMs: clearTrimEndMs ? null : (trimEndMs ?? this.trimEndMs),
      playbackSpeed: playbackSpeed ?? this.playbackSpeed,
      cropZoom: cropZoom ?? this.cropZoom,
      panX: panX ?? this.panX,
      panY: panY ?? this.panY,
      stackRenders: stackRenders,
    );
  }

  /// Total byte count currently retained in [recordedFrameBmps].
  int get recordedFrameBmpTotalBytes {
    var total = 0;
    for (final frame in recordedFrameBmps) {
      total += frame.length;
    }
    return total;
  }

  static bool _bytesEqual(Uint8List? a, Uint8List? b) =>
      identical(a, b) || (a != null && b != null && listEquals(a, b));

  static bool _frameListsEqual(List<Uint8List> a, List<Uint8List> b) {
    if (identical(a, b)) {
      return true;
    }
    if (a.length != b.length) {
      return false;
    }
    for (var i = 0; i < a.length; i++) {
      if (!_bytesEqual(a[i], b[i])) {
        return false;
      }
    }
    return true;
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is VideoRollItem &&
          id == other.id &&
          capturedAt == other.capturedAt &&
          videoFilePath == other.videoFilePath &&
          fileStatus == other.fileStatus &&
          xmpSidecarPath == other.xmpSidecarPath &&
          _bytesEqual(posterBmpBytes, other.posterBmpBytes) &&
          width == other.width &&
          height == other.height &&
          fps == other.fps &&
          duration == other.duration &&
          droppedFrames == other.droppedFrames &&
          orientationDegrees == other.orientationDegrees &&
          is10BitLog == other.is10BitLog &&
          logSourceLabel == other.logSourceLabel &&
          logSource == other.logSource &&
          stockId == other.stockId &&
          recipeSnapshot == other.recipeSnapshot &&
          pushPullStop == other.pushPullStop &&
          isPlayingInline == other.isPlayingInline &&
          developedFromLogClipId == other.developedFromLogClipId &&
          _frameListsEqual(recordedFrameBmps, other.recordedFrameBmps) &&
          developedVideoPath == other.developedVideoPath &&
          pendingDevelopJobId == other.pendingDevelopJobId &&
          developProgress == other.developProgress &&
          developError == other.developError &&
          exportBasename == other.exportBasename &&
          savedVideoLibraryUri == other.savedVideoLibraryUri &&
          pendingLibraryAutoSave == other.pendingLibraryAutoSave &&
          hasUnsavedEdits == other.hasUnsavedEdits &&
          trashedAt == other.trashedAt &&
          userCaption == other.userCaption &&
          utcOffsetMinutes == other.utcOffsetMinutes &&
          gps == other.gps &&
          scopes == other.scopes &&
          _bytesEqual(ungradedPosterBmpBytes, other.ungradedPosterBmpBytes) &&
          _bytesEqual(rawLogPosterBmpBytes, other.rawLogPosterBmpBytes) &&
          selectedPreviewFrameIndex == other.selectedPreviewFrameIndex &&
          selectedPreviewTimeMs == other.selectedPreviewTimeMs &&
          stackId == other.stackId &&
          renderOrdinal == other.renderOrdinal &&
          savedCubeLutId == other.savedCubeLutId &&
          customLutMixStrength == other.customLutMixStrength &&
          listEquals(gradeKeyframes, other.gradeKeyframes) &&
          trimStartMs == other.trimStartMs &&
          trimEndMs == other.trimEndMs &&
          playbackSpeed == other.playbackSpeed &&
          cropZoom == other.cropZoom &&
          panX == other.panX &&
          panY == other.panY &&
          listEquals(_stackRenders, other._stackRenders);

  @override
  int get hashCode => Object.hashAll(<Object?>[
        id,
        capturedAt,
        videoFilePath,
        fileStatus,
        xmpSidecarPath,
        posterBmpBytes.length,
        width,
        height,
        fps,
        duration,
        droppedFrames,
        orientationDegrees,
        is10BitLog,
        logSourceLabel,
        logSource,
        stockId,
        recipeSnapshot,
        pushPullStop,
        isPlayingInline,
        developedFromLogClipId,
        recordedFrameBmps.length,
        developedVideoPath,
        pendingDevelopJobId,
        developProgress,
        developError,
        exportBasename,
        savedVideoLibraryUri,
        pendingLibraryAutoSave,
        hasUnsavedEdits,
        trashedAt,
        userCaption,
        utcOffsetMinutes,
        gps,
        scopes,
        ungradedPosterBmpBytes?.length,
        rawLogPosterBmpBytes?.length,
        selectedPreviewFrameIndex,
        selectedPreviewTimeMs,
        stackId,
        renderOrdinal,
        savedCubeLutId,
        customLutMixStrength,
        Object.hashAll(gradeKeyframes),
        trimStartMs,
        trimEndMs,
        playbackSpeed,
        cropZoom,
        panX,
        panY,
        _stackRenders?.length,
      ]);
}

/// Enforces a fixed-capacity clip count and byte-budget LRU across [clips]'
/// in-memory [VideoRollItem.recordedFrameBmps], preserving [VideoRollItem.posterBmpBytes]
/// on evicted clips so Darkroom thumbnails remain instant without unbounded heap growth.
List<VideoRollItem> pruneVideoRollRecordedFrameBmps(
  List<VideoRollItem> clips, {
  String? pinnedClipId,
  int maxClipsWithFrames = AppConstants.maxVideoRollInMemoryFrameClips,
  int maxTotalBytes = AppConstants.maxGlobalRecordedFrameBmpBytes,
}) {
  if (clips.isEmpty) {
    return clips;
  }
  final effectiveMaxClips = maxClipsWithFrames < 0 ? 0 : maxClipsWithFrames;
  final effectiveMaxBytes = maxTotalBytes < 0 ? 0 : maxTotalBytes;
  final prioritized = <int>[];
  for (var i = 0; i < clips.length; i++) {
    if (clips[i].recordedFrameBmps.isNotEmpty) {
      if (pinnedClipId != null && clips[i].id == pinnedClipId) {
        prioritized.insert(0, i);
      } else {
        prioritized.add(i);
      }
    }
  }
  if (prioritized.isEmpty) {
    return clips;
  }
  final keep = <int>{};
  var retainedBytes = 0;
  for (final idx in prioritized) {
    if (keep.length >= effectiveMaxClips) {
      break;
    }
    final clipBytes = clips[idx].recordedFrameBmpTotalBytes;
    if (retainedBytes + clipBytes <= effectiveMaxBytes) {
      keep.add(idx);
      retainedBytes += clipBytes;
    }
  }
  if (keep.length == prioritized.length) {
    return clips;
  }
  final next = List<VideoRollItem>.of(clips, growable: false);
  for (final idx in prioritized) {
    if (!keep.contains(idx)) {
      next[idx] = next[idx].copyWith(recordedFrameBmps: const <Uint8List>[]);
    }
  }
  return List<VideoRollItem>.unmodifiable(next);
}
