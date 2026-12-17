part of 'video_roll_and_recording_state.dart';

const double _videoRollMaxLatitudeAbsDeg = 90.0;
const double _videoRollMaxLongitudeAbsDeg = 180.0;
const String _defaultVideoLogSourceLabel = 'Rec.709';

/// Canonical JSON keys for persisting [VideoRollItem] entries in `video_roll_index.json`.
abstract final class VideoRollJsonKeys {
  static const String formatVersion = 'formatVersion';
  static const String clips = 'clips';
  static const String id = 'id';
  static const String capturedAt = 'capturedAt';
  static const String videoFilePath = 'videoFilePath';
  static const String fileStatus = 'fileStatus';
  static const String xmpSidecarPath = 'xmpSidecarPath';
  static const String posterKey = 'posterKey';
  static const String width = 'width';
  static const String height = 'height';
  static const String fps = 'fps';
  static const String durationMs = 'durationMs';
  static const String droppedFrames = 'droppedFrames';
  static const String orientationDegrees = 'orientationDegrees';
  static const String is10BitLog = 'is10BitLog';
  static const String logSourceLabel = 'logSourceLabel';
  static const String logSource = 'logSource';
  static const String stockId = 'stockId';
  static const String pushPullStop = 'pushPullStop';
  static const String recipeJson = 'recipeJson';
  static const String stackId = 'stackId';
  static const String renderOrdinal = 'renderOrdinal';
  static const String rawLogPosterKey = 'rawLogPosterKey';
  static const String developedFromLogClipId = 'developedFromLogClipId';
  static const String developedVideoPath = 'developedVideoPath';
  static const String pendingDevelopJobId = 'pendingDevelopJobId';
  static const String developProgress = 'developProgress';
  static const String exportBasename = 'exportBasename';
  static const String savedVideoLibraryUri = 'savedVideoLibraryUri';
  static const String pendingLibraryAutoSave = 'pendingLibraryAutoSave';
  static const String hasUnsavedEdits = 'hasUnsavedEdits';
  static const String trashedAt = 'trashedAt';
  static const String userCaption = 'userCaption';
  static const String utcOffsetMinutes = 'utcOffsetMinutes';
  static const String gpsLat = 'gpsLat';
  static const String gpsLon = 'gpsLon';
  static const String gpsAlt = 'gpsAlt';
  static const String gpsTimeUtcS = 'gpsTimeUtcS';
  static const String savedCubeLutId = 'savedCubeLutId';
  static const String customLutMixStrength = 'customLutMixStrength';
  static const String gradeKeyframes = 'gradeKeyframes';
  static const String trimStartMs = 'trimStartMs';
  static const String trimEndMs = 'trimEndMs';
  static const String playbackSpeed = 'playbackSpeed';
  static const String cropZoom = 'cropZoom';
  static const String panX = 'panX';
  static const String panY = 'panY';
}

Map<String, Object?> _videoRollItemToJson(
  VideoRollItem item, {
  required String posterKey,
  String? rawLogPosterKey,
  required String Function(FilmRecipe recipe) encodeRecipe,
}) =>
    <String, Object?>{
      VideoRollJsonKeys.id: item.id,
      VideoRollJsonKeys.capturedAt: item.capturedAt.toUtc().toIso8601String(),
      VideoRollJsonKeys.videoFilePath: item.videoFilePath,
      VideoRollJsonKeys.fileStatus: item.fileStatus.name,
      if (item.xmpSidecarPath != null)
        VideoRollJsonKeys.xmpSidecarPath: item.xmpSidecarPath,
      VideoRollJsonKeys.posterKey: posterKey,
      if (rawLogPosterKey != null && rawLogPosterKey.isNotEmpty)
        VideoRollJsonKeys.rawLogPosterKey: rawLogPosterKey,
      VideoRollJsonKeys.width: item.width,
      VideoRollJsonKeys.height: item.height,
      VideoRollJsonKeys.fps: item.fps,
      VideoRollJsonKeys.durationMs: item.duration.inMilliseconds,
      VideoRollJsonKeys.droppedFrames: item.droppedFrames,
      if (item.orientationDegrees != 0)
        VideoRollJsonKeys.orientationDegrees: item.orientationDegrees,
      VideoRollJsonKeys.is10BitLog: item.is10BitLog,
      VideoRollJsonKeys.logSourceLabel: item.logSourceLabel,
      VideoRollJsonKeys.logSource: item.logSource.wire,
      VideoRollJsonKeys.stockId: item.stockId.name,
      if (item.pushPullStop != FilmPushPullStop.boxSpeed)
        VideoRollJsonKeys.pushPullStop: item.pushPullStop.name,
      VideoRollJsonKeys.recipeJson: encodeRecipe(item.recipeSnapshot),
      if (item.stackId != null &&
          item.stackId!.isNotEmpty &&
          item.stackId != item.id)
        VideoRollJsonKeys.stackId: item.stackId,
      if (item.renderOrdinal > 1)
        VideoRollJsonKeys.renderOrdinal: item.renderOrdinal,
      if (item.developedFromLogClipId != null)
        VideoRollJsonKeys.developedFromLogClipId: item.developedFromLogClipId,
      if (item.developedVideoPath != null)
        VideoRollJsonKeys.developedVideoPath: item.developedVideoPath,
      if (item.pendingDevelopJobId != null)
        VideoRollJsonKeys.pendingDevelopJobId: item.pendingDevelopJobId,
      if (item.developProgress != null)
        VideoRollJsonKeys.developProgress: item.developProgress,
      if (item.exportBasename != null && item.exportBasename!.isNotEmpty)
        VideoRollJsonKeys.exportBasename: item.exportBasename,
      if (item.savedVideoLibraryUri != null &&
          item.savedVideoLibraryUri!.isNotEmpty)
        VideoRollJsonKeys.savedVideoLibraryUri: item.savedVideoLibraryUri,
      if (item.pendingLibraryAutoSave)
        VideoRollJsonKeys.pendingLibraryAutoSave: true,
      if (item.hasUnsavedEdits) VideoRollJsonKeys.hasUnsavedEdits: true,
      if (item.trashedAt != null)
        VideoRollJsonKeys.trashedAt: item.trashedAt!.toUtc().toIso8601String(),
      if (item.userCaption != null && item.userCaption!.isNotEmpty)
        VideoRollJsonKeys.userCaption: item.userCaption,
      if (item.utcOffsetMinutes != null)
        VideoRollJsonKeys.utcOffsetMinutes: item.utcOffsetMinutes,
      if (item.savedCubeLutId != null && item.savedCubeLutId!.isNotEmpty)
        VideoRollJsonKeys.savedCubeLutId: item.savedCubeLutId,
      if (item.customLutMixStrength != null &&
          item.customLutMixStrength!.isFinite)
        VideoRollJsonKeys.customLutMixStrength: item.customLutMixStrength,
      if (item.gradeKeyframes.isNotEmpty)
        VideoRollJsonKeys.gradeKeyframes: <Map<String, Object?>>[
          for (final kf in item.gradeKeyframes)
            kf.toPersistenceJson(encodeRecipe: encodeRecipe),
        ],
      if (item.trimStartMs != null && item.trimStartMs! > 0)
        VideoRollJsonKeys.trimStartMs: item.trimStartMs,
      if (item.trimEndMs != null && item.trimEndMs! > 0)
        VideoRollJsonKeys.trimEndMs: item.trimEndMs,
      if (item.hasCustomSpeed)
        VideoRollJsonKeys.playbackSpeed: item.playbackSpeed,
      if (!item.reframe.isIdentity) ...<String, Object?>{
        VideoRollJsonKeys.cropZoom: item.reframe.cropZoom,
        VideoRollJsonKeys.panX: item.reframe.panX,
        VideoRollJsonKeys.panY: item.reframe.panY,
      },
      if (item.gps != null) ...<String, Object?>{
        VideoRollJsonKeys.gpsLat: item.gps!.latitudeDeg,
        VideoRollJsonKeys.gpsLon: item.gps!.longitudeDeg,
        if (item.gps!.altitudeM != null)
          VideoRollJsonKeys.gpsAlt: item.gps!.altitudeM,
        if (item.gps!.timestampUtcUnixS != null)
          VideoRollJsonKeys.gpsTimeUtcS: item.gps!.timestampUtcUnixS!.toInt(),
      },
    };

GpsCoordinates? _gpsFromVideoRollJson(Map<String, Object?> json) {
  final latRaw = json[VideoRollJsonKeys.gpsLat];
  final lonRaw = json[VideoRollJsonKeys.gpsLon];
  if (latRaw is! num || lonRaw is! num) {
    return null;
  }
  final lat = latRaw.toDouble();
  final lon = lonRaw.toDouble();
  if (!lat.isFinite ||
      !lon.isFinite ||
      lat.abs() > _videoRollMaxLatitudeAbsDeg ||
      lon.abs() > _videoRollMaxLongitudeAbsDeg) {
    return null;
  }
  final altRaw = json[VideoRollJsonKeys.gpsAlt];
  final alt = altRaw is num && altRaw.isFinite ? altRaw.toDouble() : null;
  final timeRaw = json[VideoRollJsonKeys.gpsTimeUtcS];
  return GpsCoordinates(
    latitudeDeg: lat,
    longitudeDeg: lon,
    altitudeM: alt,
    timestampUtcUnixS: timeRaw is int ? BigInt.from(timeRaw) : null,
  );
}

String? _nonEmptyStringOrNull(Object? raw) =>
    raw is String && raw.isNotEmpty ? raw : null;

T? _enumByNameOrNull<T extends Enum>(List<T> values, Object? raw) {
  if (raw is! String) {
    return null;
  }
  for (final candidate in values) {
    if (candidate.name == raw) {
      return candidate;
    }
  }
  return null;
}

VideoRollItem? _videoRollItemTryFromJson(
  Map<String, Object?> json, {
  required Uint8List posterBmpBytes,
  Uint8List? rawLogPosterBmpBytes,
  required FilmRecipe Function(String recipeJson) decodeRecipe,
}) {
  final id = json[VideoRollJsonKeys.id];
  final capturedAtRaw = json[VideoRollJsonKeys.capturedAt];
  final videoFilePath = json[VideoRollJsonKeys.videoFilePath];
  final fileStatusRaw = json[VideoRollJsonKeys.fileStatus];
  final width = json[VideoRollJsonKeys.width];
  final height = json[VideoRollJsonKeys.height];
  final fps = json[VideoRollJsonKeys.fps];
  final durationMs = json[VideoRollJsonKeys.durationMs];
  final stockIdRaw = json[VideoRollJsonKeys.stockId];
  final recipeJson = json[VideoRollJsonKeys.recipeJson];
  if (id is! String ||
      id.isEmpty ||
      capturedAtRaw is! String ||
      videoFilePath is! String ||
      videoFilePath.isEmpty ||
      width is! int ||
      height is! int ||
      fps is! int ||
      durationMs is! int ||
      stockIdRaw is! String ||
      recipeJson is! String) {
    return null;
  }
  final capturedAt = DateTime.tryParse(capturedAtRaw)?.toUtc();
  if (capturedAt == null) {
    return null;
  }
  final stockId = tryParseFilmStockId(stockIdRaw);
  if (stockId == null) {
    return null;
  }
  final fileStatus =
      _enumByNameOrNull(VideoClipFileStatus.values, fileStatusRaw) ??
          VideoClipFileStatus.placeholder;
  final logSourceRaw = json[VideoRollJsonKeys.logSource];
  final progressRaw = json[VideoRollJsonKeys.developProgress];
  final droppedRaw = json[VideoRollJsonKeys.droppedFrames];
  final trashedAtRaw = json[VideoRollJsonKeys.trashedAt];
  final trashedAt =
      trashedAtRaw is String ? DateTime.tryParse(trashedAtRaw)?.toUtc() : null;
  final utcOffsetRaw = json[VideoRollJsonKeys.utcOffsetMinutes];
  final captionRaw = json[VideoRollJsonKeys.userCaption];
  try {
    return VideoRollItem(
      id: id,
      capturedAt: capturedAt,
      videoFilePath: videoFilePath,
      fileStatus: fileStatus,
      xmpSidecarPath:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.xmpSidecarPath]),
      posterBmpBytes: posterBmpBytes,
      width: width,
      height: height,
      fps: fps,
      duration: Duration(milliseconds: durationMs),
      droppedFrames: droppedRaw is int ? droppedRaw : 0,
      orientationDegrees: switch (json[VideoRollJsonKeys.orientationDegrees]) {
        final int deg => deg,
        _ => 0,
      },
      is10BitLog: json[VideoRollJsonKeys.is10BitLog] == true,
      logSourceLabel:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.logSourceLabel]) ??
              _defaultVideoLogSourceLabel,
      logSource: logSourceRaw is String
          ? HardwareLogSource.fromWire(logSourceRaw)
          : HardwareLogSource.none,
      stockId: stockId,
      pushPullStop: _enumByNameOrNull(
            FilmPushPullStop.values,
            json[VideoRollJsonKeys.pushPullStop],
          ) ??
          FilmPushPullStop.boxSpeed,
      recipeSnapshot: decodeRecipe(recipeJson),
      developedFromLogClipId: _nonEmptyStringOrNull(
        json[VideoRollJsonKeys.developedFromLogClipId],
      ),
      developedVideoPath:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.developedVideoPath]),
      pendingDevelopJobId:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.pendingDevelopJobId]),
      developProgress: progressRaw is num ? progressRaw.toDouble() : null,
      exportBasename:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.exportBasename]),
      savedVideoLibraryUri:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.savedVideoLibraryUri]),
      pendingLibraryAutoSave:
          json[VideoRollJsonKeys.pendingLibraryAutoSave] == true,
      hasUnsavedEdits: json[VideoRollJsonKeys.hasUnsavedEdits] == true,
      trashedAt: trashedAt,
      userCaption: captionRaw is String ? captionRaw : null,
      utcOffsetMinutes: utcOffsetRaw is int ? utcOffsetRaw : null,
      gps: _gpsFromVideoRollJson(json),
      rawLogPosterBmpBytes:
          (rawLogPosterBmpBytes != null && rawLogPosterBmpBytes.isNotEmpty)
              ? rawLogPosterBmpBytes
              : null,
      stackId: _nonEmptyStringOrNull(json[VideoRollJsonKeys.stackId]),
      renderOrdinal: switch (json[VideoRollJsonKeys.renderOrdinal]) {
        final int ord when ord >= 1 => ord,
        _ => 1,
      },
      savedCubeLutId:
          _nonEmptyStringOrNull(json[VideoRollJsonKeys.savedCubeLutId]),
      customLutMixStrength: switch (
          json[VideoRollJsonKeys.customLutMixStrength]) {
        final num v when v.toDouble().isFinite => v.toDouble(),
        _ => null,
      },
      gradeKeyframes: switch (json[VideoRollJsonKeys.gradeKeyframes]) {
        final List<Object?> items => <VideoGradeKeyframe>[
            for (final raw in items)
              if (VideoGradeKeyframe.tryFromPersistenceJson(
                raw,
                decodeRecipe: decodeRecipe,
              )
                  case final VideoGradeKeyframe parsed)
                parsed,
          ],
        _ => const <VideoGradeKeyframe>[],
      },
      trimStartMs: switch (json[VideoRollJsonKeys.trimStartMs]) {
        final int v when v > 0 => v,
        _ => null,
      },
      trimEndMs: switch (json[VideoRollJsonKeys.trimEndMs]) {
        final int v when v > 0 => v,
        _ => null,
      },
      playbackSpeed: switch (json[VideoRollJsonKeys.playbackSpeed]) {
        final num v when v.toDouble().isFinite => v.toDouble(),
        _ => VideoPlaybackSpeedPreset.defaultSpeed,
      },
      cropZoom: switch (json[VideoRollJsonKeys.cropZoom]) {
        final num v when v.toDouble().isFinite => v.toDouble(),
        _ => VideoFrameReframe.minZoom,
      },
      panX: switch (json[VideoRollJsonKeys.panX]) {
        final num v when v.toDouble().isFinite => v.toDouble(),
        _ => 0.0,
      },
      panY: switch (json[VideoRollJsonKeys.panY]) {
        final num v when v.toDouble().isFinite => v.toDouble(),
        _ => 0.0,
      },
    );
  } on Object catch (err) {
    debugPrint('VideoRollItem.tryFromJson: failed to decode $id: $err');
    return null;
  }
}
