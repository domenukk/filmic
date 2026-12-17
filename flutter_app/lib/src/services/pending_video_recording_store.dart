import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart' show FilmPushPullStop;
import '../core/models/pro_studio_controls.dart';
import '../rust/presets.dart';
import 'hardware_camera_models.dart';
import 'storage_locations.dart';

const int _asciiControlCharLimit = 0x20;
const int _asciiDelCharCode = 0x7F;
const double _maxLatitudeAbsDeg = 90.0;
const double _maxLongitudeAbsDeg = 180.0;
const String _parentTraversalSequence = '..';
const String _uriSchemeSeparator = '://';
const String _driveColon = ':';
const String _defaultLogSourceLabel = 'Rec.709';

abstract final class _PendingVideoRecordingJsonKeys {
  static const String formatVersion = 'formatVersion';
  static const String videoFilePath = 'videoFilePath';
  static const String xmpSidecarPath = 'xmpSidecarPath';
  static const String capturedAtEpochMs = 'capturedAtEpochMs';
  static const String utcOffsetMinutes = 'utcOffsetMinutes';
  static const String width = 'width';
  static const String height = 'height';
  static const String fps = 'fps';
  static const String orientationDegrees = 'orientationDegrees';
  static const String is10BitLog = 'is10BitLog';
  static const String logSource = 'logSource';
  static const String logSourceLabel = 'logSourceLabel';
  static const String stockId = 'stockId';
  static const String pushPullStop = 'pushPullStop';
  static const String recipeJson = 'recipeJson';
  static const String savedCubeLutId = 'savedCubeLutId';
  static const String customLutMixStrength = 'customLutMixStrength';
  static const String gpsLat = 'gpsLat';
  static const String gpsLon = 'gpsLon';
  static const String gpsAlt = 'gpsAlt';
  static const String gpsTimeUtcS = 'gpsTimeUtcS';
}

bool _isSafeStoredVideoPath(String path) {
  final trimmed = path.trim();
  if (trimmed.isEmpty) {
    return false;
  }
  for (var i = 0; i < trimmed.length; i++) {
    final code = trimmed.codeUnitAt(i);
    if (code < _asciiControlCharLimit || code == _asciiDelCharCode) {
      return false;
    }
  }
  final normalized = normalizeStoragePathSeparators(trimmed);
  for (final segment in normalized.split(StorageConstants.rollKeySeparator)) {
    if (segment == _parentTraversalSequence) {
      return false;
    }
  }
  return true;
}

bool _isAbsoluteOrSchemePath(String normalizedPath) {
  if (normalizedPath.startsWith(StorageConstants.rollKeySeparator)) {
    return true;
  }
  if (normalizedPath.contains(_uriSchemeSeparator)) {
    return true;
  }
  return normalizedPath.length >= 2 && normalizedPath[1] == _driveColon;
}

String _stripTrailingSlashes(String normalizedPath) {
  var out = normalizedPath;
  while (out.length > 1 && out.endsWith(StorageConstants.rollKeySeparator)) {
    out = out.substring(0, out.length - 1);
  }
  return out;
}

T? _tryEnumByName<T extends Enum>(List<T> values, Object? raw) {
  if (raw is! String) {
    return null;
  }
  for (final value in values) {
    if (value.name == raw) {
      return value;
    }
  }
  return null;
}

double? _tryFiniteDouble(Object? raw) {
  if (raw is num) {
    final value = raw.toDouble();
    if (value.isFinite) {
      return value;
    }
  }
  return null;
}

String? _tryNonEmptyString(Object? raw) =>
    (raw is String && raw.isNotEmpty) ? raw : null;

/// Immutable crash-safe WAL record written to `roll/pending_video_recording.json`
/// immediately after a native video recorder starts writing fragments to disk.
///
/// Paths inside `rollDir` are persisted relative to `rollDir` so iOS sandbox
/// container UUID rebasing resolves cleanly on cold reopen.
@immutable
final class PendingVideoRecordingEntry {
  const PendingVideoRecordingEntry({
    required this.videoFilePath,
    this.xmpSidecarPath,
    required this.capturedAtEpochMs,
    required this.utcOffsetMinutes,
    required this.width,
    required this.height,
    required this.fps,
    required this.orientationDegrees,
    required this.is10BitLog,
    required this.logSource,
    required this.logSourceLabel,
    required this.stockId,
    this.pushPullStop = FilmPushPullStop.boxSpeed,
    required this.recipeJson,
    this.savedCubeLutId,
    this.customLutMixStrength,
    this.gps,
  });

  final String videoFilePath;
  final String? xmpSidecarPath;
  final int capturedAtEpochMs;
  final int utcOffsetMinutes;
  final int width;
  final int height;
  final int fps;
  final int orientationDegrees;
  final bool is10BitLog;
  final HardwareLogSource logSource;
  final String logSourceLabel;
  final FilmStockId stockId;
  final FilmPushPullStop pushPullStop;
  final String recipeJson;
  final String? savedCubeLutId;
  final double? customLutMixStrength;
  final GpsCoordinates? gps;

  /// Converts [absolutePath] to a `rollDir`-relative POSIX path when it resides
  /// inside [rollDir], otherwise returns the trimmed path unchanged.
  static String relativizeUnderRollDir(String absolutePath, String rollDir) {
    final trimmedPath = absolutePath.trim();
    final trimmedRoll = rollDir.trim();
    if (trimmedPath.isEmpty || trimmedRoll.isEmpty) {
      return trimmedPath;
    }
    final normPath =
        _stripTrailingSlashes(normalizeStoragePathSeparators(trimmedPath));
    final normRoll =
        _stripTrailingSlashes(normalizeStoragePathSeparators(trimmedRoll));
    final prefix = '$normRoll${StorageConstants.rollKeySeparator}';
    if (normPath.startsWith(prefix) && normPath.length > prefix.length) {
      return normPath.substring(prefix.length);
    }
    return trimmedPath;
  }

  /// Resolves a stored [storedPath] back against [rollDir] when relative.
  static String resolveAgainstRollDir(String storedPath, String rollDir) {
    final trimmedPath = storedPath.trim();
    if (trimmedPath.isEmpty) {
      return trimmedPath;
    }
    final normalized = normalizeStoragePathSeparators(trimmedPath);
    if (_isAbsoluteOrSchemePath(normalized) || rollDir.trim().isEmpty) {
      return trimmedPath;
    }
    return joinPlatformStoragePath(rollDir, normalized);
  }

  PendingVideoRecordingEntry copyWith({
    String? videoFilePath,
    String? xmpSidecarPath,
  }) =>
      PendingVideoRecordingEntry(
        videoFilePath: videoFilePath ?? this.videoFilePath,
        xmpSidecarPath: xmpSidecarPath ?? this.xmpSidecarPath,
        capturedAtEpochMs: capturedAtEpochMs,
        utcOffsetMinutes: utcOffsetMinutes,
        width: width,
        height: height,
        fps: fps,
        orientationDegrees: orientationDegrees,
        is10BitLog: is10BitLog,
        logSource: logSource,
        logSourceLabel: logSourceLabel,
        stockId: stockId,
        pushPullStop: pushPullStop,
        recipeJson: recipeJson,
        savedCubeLutId: savedCubeLutId,
        customLutMixStrength: customLutMixStrength,
        gps: gps,
      );

  Map<String, Object?> toJson() => <String, Object?>{
        _PendingVideoRecordingJsonKeys.formatVersion:
            StorageConstants.pendingVideoRecordingFormatVersion,
        _PendingVideoRecordingJsonKeys.videoFilePath: videoFilePath,
        if (xmpSidecarPath != null && xmpSidecarPath!.isNotEmpty)
          _PendingVideoRecordingJsonKeys.xmpSidecarPath: xmpSidecarPath,
        _PendingVideoRecordingJsonKeys.capturedAtEpochMs: capturedAtEpochMs,
        _PendingVideoRecordingJsonKeys.utcOffsetMinutes: utcOffsetMinutes,
        _PendingVideoRecordingJsonKeys.width: width,
        _PendingVideoRecordingJsonKeys.height: height,
        _PendingVideoRecordingJsonKeys.fps: fps,
        _PendingVideoRecordingJsonKeys.orientationDegrees: orientationDegrees,
        _PendingVideoRecordingJsonKeys.is10BitLog: is10BitLog,
        _PendingVideoRecordingJsonKeys.logSource: logSource.wire,
        _PendingVideoRecordingJsonKeys.logSourceLabel: logSourceLabel,
        _PendingVideoRecordingJsonKeys.stockId: stockId.name,
        if (pushPullStop != FilmPushPullStop.boxSpeed)
          _PendingVideoRecordingJsonKeys.pushPullStop: pushPullStop.name,
        _PendingVideoRecordingJsonKeys.recipeJson: recipeJson,
        if (savedCubeLutId != null && savedCubeLutId!.isNotEmpty)
          _PendingVideoRecordingJsonKeys.savedCubeLutId: savedCubeLutId,
        if (customLutMixStrength != null && customLutMixStrength!.isFinite)
          _PendingVideoRecordingJsonKeys.customLutMixStrength:
              customLutMixStrength,
        if (gps != null) ...<String, Object?>{
          _PendingVideoRecordingJsonKeys.gpsLat: gps!.latitudeDeg,
          _PendingVideoRecordingJsonKeys.gpsLon: gps!.longitudeDeg,
          if (gps!.altitudeM != null && gps!.altitudeM!.isFinite)
            _PendingVideoRecordingJsonKeys.gpsAlt: gps!.altitudeM,
          if (gps!.timestampUtcUnixS != null)
            _PendingVideoRecordingJsonKeys.gpsTimeUtcS:
                gps!.timestampUtcUnixS!.toString(),
        },
      };

  static PendingVideoRecordingEntry? tryFromJson(Map<String, Object?> json) {
    final version = json[_PendingVideoRecordingJsonKeys.formatVersion];
    if (version != StorageConstants.pendingVideoRecordingFormatVersion) {
      debugPrint(
        'PendingVideoRecordingEntry.tryFromJson: unsupported formatVersion $version',
      );
      return null;
    }
    final videoFilePath = _tryNonEmptyString(
      json[_PendingVideoRecordingJsonKeys.videoFilePath],
    );
    if (videoFilePath == null || !_isSafeStoredVideoPath(videoFilePath)) {
      debugPrint(
        'PendingVideoRecordingEntry.tryFromJson: rejected unsafe videoFilePath $videoFilePath',
      );
      return null;
    }
    final rawXmp = json[_PendingVideoRecordingJsonKeys.xmpSidecarPath];
    String? xmpSidecarPath;
    if (rawXmp != null) {
      if (rawXmp is! String ||
          rawXmp.isEmpty ||
          !_isSafeStoredVideoPath(rawXmp)) {
        debugPrint(
          'PendingVideoRecordingEntry.tryFromJson: rejected unsafe xmpSidecarPath $rawXmp',
        );
        return null;
      }
      xmpSidecarPath = rawXmp;
    }

    final capturedAtEpochMs =
        json[_PendingVideoRecordingJsonKeys.capturedAtEpochMs];
    final utcOffsetMinutes =
        json[_PendingVideoRecordingJsonKeys.utcOffsetMinutes];
    final width = json[_PendingVideoRecordingJsonKeys.width];
    final height = json[_PendingVideoRecordingJsonKeys.height];
    final fps = json[_PendingVideoRecordingJsonKeys.fps];
    final orientationDegrees =
        json[_PendingVideoRecordingJsonKeys.orientationDegrees];
    final is10BitLog = json[_PendingVideoRecordingJsonKeys.is10BitLog];
    final logSourceRaw = json[_PendingVideoRecordingJsonKeys.logSource];
    final stockId = tryParseFilmStockId(
      json[_PendingVideoRecordingJsonKeys.stockId],
    );
    final recipeJson = _tryNonEmptyString(
      json[_PendingVideoRecordingJsonKeys.recipeJson],
    );
    if (capturedAtEpochMs is! int ||
        utcOffsetMinutes is! int ||
        width is! int ||
        width <= 0 ||
        height is! int ||
        height <= 0 ||
        fps is! int ||
        fps <= 0 ||
        orientationDegrees is! int ||
        is10BitLog is! bool ||
        stockId == null ||
        recipeJson == null) {
      debugPrint(
        'PendingVideoRecordingEntry.tryFromJson: missing or invalid required field',
      );
      return null;
    }

    final logSource = logSourceRaw is String
        ? HardwareLogSource.fromWire(logSourceRaw)
        : HardwareLogSource.none;
    final logSourceLabel = _tryNonEmptyString(
          json[_PendingVideoRecordingJsonKeys.logSourceLabel],
        ) ??
        _defaultLogSourceLabel;
    final pushPullStop = _tryEnumByName(
          FilmPushPullStop.values,
          json[_PendingVideoRecordingJsonKeys.pushPullStop],
        ) ??
        FilmPushPullStop.boxSpeed;
    final savedCubeLutId = _tryNonEmptyString(
      json[_PendingVideoRecordingJsonKeys.savedCubeLutId],
    );
    final rawLutMix = _tryFiniteDouble(
      json[_PendingVideoRecordingJsonKeys.customLutMixStrength],
    );
    final customLutMixStrength = rawLutMix?.clamp(
      ProStudioPreferences.minCustomLutMixStrength,
      ProStudioPreferences.maxCustomLutMixStrength,
    );

    GpsCoordinates? gps;
    final lat = _tryFiniteDouble(json[_PendingVideoRecordingJsonKeys.gpsLat]);
    final lon = _tryFiniteDouble(json[_PendingVideoRecordingJsonKeys.gpsLon]);
    if (lat != null &&
        lon != null &&
        lat.abs() <= _maxLatitudeAbsDeg &&
        lon.abs() <= _maxLongitudeAbsDeg) {
      final alt = _tryFiniteDouble(json[_PendingVideoRecordingJsonKeys.gpsAlt]);
      final timeRaw = json[_PendingVideoRecordingJsonKeys.gpsTimeUtcS];
      BigInt? timeUtcS;
      if (timeRaw is String) {
        timeUtcS = BigInt.tryParse(timeRaw);
      } else if (timeRaw is int) {
        timeUtcS = BigInt.from(timeRaw);
      }
      gps = GpsCoordinates(
        latitudeDeg: lat,
        longitudeDeg: lon,
        altitudeM: alt,
        timestampUtcUnixS: timeUtcS,
      );
    }

    return PendingVideoRecordingEntry(
      videoFilePath: videoFilePath,
      xmpSidecarPath: xmpSidecarPath,
      capturedAtEpochMs: capturedAtEpochMs,
      utcOffsetMinutes: utcOffsetMinutes,
      width: width,
      height: height,
      fps: fps,
      orientationDegrees: orientationDegrees,
      is10BitLog: is10BitLog,
      logSource: logSource,
      logSourceLabel: logSourceLabel,
      stockId: stockId,
      pushPullStop: pushPullStop,
      recipeJson: recipeJson,
      savedCubeLutId: savedCubeLutId,
      customLutMixStrength: customLutMixStrength,
      gps: gps,
    );
  }
}

/// UTF-8 JSON codec for `roll/pending_video_recording.json`.
abstract final class PendingVideoRecordingCodec {
  static Uint8List encode(PendingVideoRecordingEntry entry) =>
      Uint8List.fromList(utf8.encode(jsonEncode(entry.toJson())));

  static PendingVideoRecordingEntry? decode(Uint8List bytes) {
    if (bytes.isEmpty) {
      return null;
    }
    try {
      final decoded = jsonDecode(utf8.decode(bytes));
      if (decoded is! Map<String, Object?>) {
        debugPrint(
          'PendingVideoRecordingCodec.decode: root payload is not a JSON object',
        );
        return null;
      }
      return PendingVideoRecordingEntry.tryFromJson(decoded);
    } on Object catch (err, st) {
      debugPrint('PendingVideoRecordingCodec.decode error: $err\n$st');
      return null;
    }
  }
}
