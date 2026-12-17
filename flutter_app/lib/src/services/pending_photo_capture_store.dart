import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../rust/capture/finishing.dart';
import '../rust/capture/orientation.dart';
import '../rust/capture/transform.dart' as rust_transform;
import '../rust/presets.dart';
import 'capture_roll_index.dart';
import 'hardware_camera_models.dart';

/// Storage backend backing a journaled pending photo capture job.
enum PendingCaptureStorageKind {
  /// Files staged directly under `roll/pending_captures/<jobId>/` on native IO.
  rollFile('roll_file'),

  /// Raw byte blobs persisted via `CaptureRollBlobs` (Web IndexedDB / in-memory).
  rollBlob('roll_blob');

  const PendingCaptureStorageKind(this.wire);

  final String wire;

  static PendingCaptureStorageKind? tryFromWire(Object? raw) {
    if (raw is! String) {
      return null;
    }
    for (final kind in values) {
      if (kind.wire == raw || kind.name == raw) {
        return kind;
      }
    }
    return null;
  }
}

/// JSON field names for `pending_captures_index.json`.
abstract final class _PendingPhotoCaptureJsonKeys {
  static const String formatVersion = 'formatVersion';
  static const String entries = 'entries';
  static const String jobId = 'jobId';
  static const String frameId = 'frameId';
  static const String storageKind = 'storageKind';
  static const String inputBlobKeys = 'inputBlobKeys';
  static const String mergeInputs = 'mergeInputs';
  static const String mode = 'mode';
  static const String recordedMode = 'recordedMode';
  static const String captureTier = 'captureTier';
  static const String stockId = 'stockId';
  static const String effectiveRecipeJson = 'effectiveRecipeJson';
  static const String baseRecipeJson = 'baseRecipeJson';
  static const String finishing = 'finishing';
  static const String finishingCropFactor = 'cropFactor';
  static const String finishingAspect = 'aspect';
  static const String finishingOrientation = 'orientation';
  static const String finishingOutput = 'output';
  static const String finishingGps = 'gps';
  static const String gpsLat = 'lat';
  static const String gpsLon = 'lon';
  static const String gpsAlt = 'alt';
  static const String gpsTimeUtcS = 'timeUtcS';
  static const String finishingExposureMatch = 'previewExposureMatch';
  static const String exposureMatchTargetMeanLumaIre = 'targetMeanLumaIre';
  static const String exposureMatchPreviewOffsetEv = 'previewRecipeOffsetEv';
  static const String exposureMatchTargetLumaStdIre = 'targetLumaStdIre';
  static const String captureOrientation = 'captureOrientation';
  static const String lensFocalMm = 'lensFocalMm';
  static const String lensApertureF = 'lensApertureF';
  static const String cropFactor = 'cropFactor';
  static const String shutterSpeedS = 'shutterSpeedS';
  static const String focusDistanceM = 'focusDistanceM';
  static const String hasCalibratedFocalLength = 'hasCalibratedFocalLength';
  static const String pushPullStop = 'pushPullStop';
  static const String capturedAtEpochMs = 'capturedAtEpochMs';
  static const String utcOffsetMinutes = 'utcOffsetMinutes';
  static const String photoFormat = 'photoFormat';
  static const String photoQuality = 'photoQuality';
  static const String cameraMake = 'cameraMake';
  static const String cameraModel = 'cameraModel';
  static const String fallbackReason = 'fallbackReason';
  static const String rollNumber = 'rollNumber';
  static const String rollFrameNumber = 'rollFrameNumber';
  static const String rollExposureAlreadyReserved =
      'rollExposureAlreadyReserved';
  static const String autoLoadedRollNumber = 'autoLoadedRollNumber';
  static const String savedCubeLutId = 'savedCubeLutId';
  static const String customLutMixStrength = 'customLutMixStrength';
  static const String isInMemoryTiff = 'isInMemoryTiff';
  static const String sensorWidth = 'sensorWidth';
  static const String sensorHeight = 'sensorHeight';
  static const String multiExposureBlendMode = 'multiExposureBlendMode';
  static const String multiExposureAutoEv = 'multiExposureAutoEv';
  static const String committingFrameId = 'committingFrameId';
  static const String recoveryAttempts = 'recoveryAttempts';
  static const String createdAtEpochMs = 'createdAtEpochMs';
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

int? _tryInt(Object? raw) => raw is int ? raw : null;

bool? _tryBool(Object? raw) => raw is bool ? raw : null;

String? _tryNonEmptyString(Object? raw) =>
    (raw is String && raw.isNotEmpty) ? raw : null;

/// Immutable crash-safe WAL journal entry for one newly captured photo whose
/// background development, `roll_index.json` commit, or system-library
/// auto-save has not yet completed.
///
/// Stores strictly relative blob keys under `pending_captures/<jobId>/`
/// (never container-absolute paths), so iOS container UUID rebasing across
/// app updates works automatically.
@immutable
final class PendingPhotoCaptureEntry {
  const PendingPhotoCaptureEntry({
    required this.jobId,
    required this.frameId,
    required this.storageKind,
    required this.inputBlobKeys,
    required this.mergeInputs,
    required this.mode,
    required this.recordedMode,
    required this.captureTier,
    required this.stockId,
    required this.effectiveRecipeJson,
    required this.baseRecipeJson,
    required this.finishing,
    required this.captureOrientation,
    required this.lensFocalMm,
    this.lensApertureF,
    required this.cropFactor,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.hasCalibratedFocalLength,
    required this.pushPullStop,
    required this.capturedAtEpochMs,
    required this.utcOffsetMinutes,
    required this.photoFormat,
    required this.photoQuality,
    required this.cameraMake,
    required this.cameraModel,
    this.fallbackReason,
    this.rollNumber,
    this.rollFrameNumber,
    required this.rollExposureAlreadyReserved,
    this.autoLoadedRollNumber,
    this.savedCubeLutId,
    this.customLutMixStrength,
    this.isInMemoryTiff = false,
    this.sensorWidth = 0,
    this.sensorHeight = 0,
    this.multiExposureBlendMode,
    this.multiExposureAutoEv = false,
    this.committingFrameId,
    this.recoveryAttempts = 0,
    required this.createdAtEpochMs,
  });

  final String jobId;
  final String frameId;
  final PendingCaptureStorageKind storageKind;
  final List<String> inputBlobKeys;
  final bool mergeInputs;
  final CaptureMode mode;
  final CaptureMode recordedMode;
  final HardwareCameraCaptureTier captureTier;
  final FilmStockId stockId;
  final String effectiveRecipeJson;
  final String baseRecipeJson;
  final CaptureFinishing finishing;
  final CaptureOrientation captureOrientation;
  final double lensFocalMm;
  final double? lensApertureF;
  final double cropFactor;
  final double shutterSpeedS;
  final double focusDistanceM;
  final bool hasCalibratedFocalLength;
  final FilmPushPullStop pushPullStop;
  final int capturedAtEpochMs;
  final int utcOffsetMinutes;
  final PhotoFileFormat photoFormat;
  final int photoQuality;
  final String cameraMake;
  final String cameraModel;
  final String? fallbackReason;
  final int? rollNumber;
  final int? rollFrameNumber;
  final bool rollExposureAlreadyReserved;
  final int? autoLoadedRollNumber;
  final String? savedCubeLutId;
  final double? customLutMixStrength;
  final bool isInMemoryTiff;
  final int sensorWidth;
  final int sensorHeight;
  final MultiExposureBlendMode? multiExposureBlendMode;
  final bool multiExposureAutoEv;
  final String? committingFrameId;
  final int recoveryAttempts;
  final int createdAtEpochMs;

  PendingPhotoCaptureEntry copyWith({
    String? frameId,
    String? committingFrameId,
    bool clearCommittingFrameId = false,
    int? recoveryAttempts,
  }) =>
      PendingPhotoCaptureEntry(
        jobId: jobId,
        frameId: frameId ?? this.frameId,
        storageKind: storageKind,
        inputBlobKeys: inputBlobKeys,
        mergeInputs: mergeInputs,
        mode: mode,
        recordedMode: recordedMode,
        captureTier: captureTier,
        stockId: stockId,
        effectiveRecipeJson: effectiveRecipeJson,
        baseRecipeJson: baseRecipeJson,
        finishing: finishing,
        captureOrientation: captureOrientation,
        lensFocalMm: lensFocalMm,
        lensApertureF: lensApertureF,
        cropFactor: cropFactor,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        hasCalibratedFocalLength: hasCalibratedFocalLength,
        pushPullStop: pushPullStop,
        capturedAtEpochMs: capturedAtEpochMs,
        utcOffsetMinutes: utcOffsetMinutes,
        photoFormat: photoFormat,
        photoQuality: photoQuality,
        cameraMake: cameraMake,
        cameraModel: cameraModel,
        fallbackReason: fallbackReason,
        rollNumber: rollNumber,
        rollFrameNumber: rollFrameNumber,
        rollExposureAlreadyReserved: rollExposureAlreadyReserved,
        autoLoadedRollNumber: autoLoadedRollNumber,
        savedCubeLutId: savedCubeLutId,
        customLutMixStrength: customLutMixStrength,
        isInMemoryTiff: isInMemoryTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        multiExposureBlendMode: multiExposureBlendMode,
        multiExposureAutoEv: multiExposureAutoEv,
        committingFrameId: clearCommittingFrameId
            ? null
            : (committingFrameId ?? this.committingFrameId),
        recoveryAttempts: recoveryAttempts ?? this.recoveryAttempts,
        createdAtEpochMs: createdAtEpochMs,
      );

  Map<String, Object?> toJson() => <String, Object?>{
        _PendingPhotoCaptureJsonKeys.jobId: jobId,
        _PendingPhotoCaptureJsonKeys.frameId: frameId,
        _PendingPhotoCaptureJsonKeys.storageKind: storageKind.wire,
        _PendingPhotoCaptureJsonKeys.inputBlobKeys: inputBlobKeys,
        _PendingPhotoCaptureJsonKeys.mergeInputs: mergeInputs,
        _PendingPhotoCaptureJsonKeys.mode: mode.name,
        _PendingPhotoCaptureJsonKeys.recordedMode: recordedMode.name,
        _PendingPhotoCaptureJsonKeys.captureTier: captureTier.name,
        _PendingPhotoCaptureJsonKeys.stockId: stockId.name,
        _PendingPhotoCaptureJsonKeys.effectiveRecipeJson: effectiveRecipeJson,
        _PendingPhotoCaptureJsonKeys.baseRecipeJson: baseRecipeJson,
        _PendingPhotoCaptureJsonKeys.finishing: _encodeFinishing(finishing),
        _PendingPhotoCaptureJsonKeys.captureOrientation:
            captureOrientation.name,
        _PendingPhotoCaptureJsonKeys.lensFocalMm: lensFocalMm,
        if (lensApertureF != null)
          _PendingPhotoCaptureJsonKeys.lensApertureF: lensApertureF,
        _PendingPhotoCaptureJsonKeys.cropFactor: cropFactor,
        _PendingPhotoCaptureJsonKeys.shutterSpeedS: shutterSpeedS,
        _PendingPhotoCaptureJsonKeys.focusDistanceM: focusDistanceM,
        _PendingPhotoCaptureJsonKeys.hasCalibratedFocalLength:
            hasCalibratedFocalLength,
        _PendingPhotoCaptureJsonKeys.pushPullStop: pushPullStop.name,
        _PendingPhotoCaptureJsonKeys.capturedAtEpochMs: capturedAtEpochMs,
        _PendingPhotoCaptureJsonKeys.utcOffsetMinutes: utcOffsetMinutes,
        _PendingPhotoCaptureJsonKeys.photoFormat: photoFormat.name,
        _PendingPhotoCaptureJsonKeys.photoQuality: photoQuality,
        _PendingPhotoCaptureJsonKeys.cameraMake: cameraMake,
        _PendingPhotoCaptureJsonKeys.cameraModel: cameraModel,
        if (fallbackReason != null)
          _PendingPhotoCaptureJsonKeys.fallbackReason: fallbackReason,
        if (rollNumber != null)
          _PendingPhotoCaptureJsonKeys.rollNumber: rollNumber,
        if (rollFrameNumber != null)
          _PendingPhotoCaptureJsonKeys.rollFrameNumber: rollFrameNumber,
        _PendingPhotoCaptureJsonKeys.rollExposureAlreadyReserved:
            rollExposureAlreadyReserved,
        if (autoLoadedRollNumber != null)
          _PendingPhotoCaptureJsonKeys.autoLoadedRollNumber:
              autoLoadedRollNumber,
        if (savedCubeLutId != null)
          _PendingPhotoCaptureJsonKeys.savedCubeLutId: savedCubeLutId,
        if (customLutMixStrength != null)
          _PendingPhotoCaptureJsonKeys.customLutMixStrength:
              customLutMixStrength,
        _PendingPhotoCaptureJsonKeys.isInMemoryTiff: isInMemoryTiff,
        _PendingPhotoCaptureJsonKeys.sensorWidth: sensorWidth,
        _PendingPhotoCaptureJsonKeys.sensorHeight: sensorHeight,
        if (multiExposureBlendMode != null)
          _PendingPhotoCaptureJsonKeys.multiExposureBlendMode:
              multiExposureBlendMode!.name,
        _PendingPhotoCaptureJsonKeys.multiExposureAutoEv: multiExposureAutoEv,
        if (committingFrameId != null)
          _PendingPhotoCaptureJsonKeys.committingFrameId: committingFrameId,
        _PendingPhotoCaptureJsonKeys.recoveryAttempts: recoveryAttempts,
        _PendingPhotoCaptureJsonKeys.createdAtEpochMs: createdAtEpochMs,
      };

  static Map<String, Object?> _encodeFinishing(CaptureFinishing finishing) {
    final gps = finishing.gps;
    final match = finishing.previewExposureMatch;
    return <String, Object?>{
      _PendingPhotoCaptureJsonKeys.finishingCropFactor:
          finishing.framing.cropFactor,
      _PendingPhotoCaptureJsonKeys.finishingAspect:
          finishing.framing.aspect.name,
      _PendingPhotoCaptureJsonKeys.finishingOrientation:
          finishing.orientation.name,
      _PendingPhotoCaptureJsonKeys.finishingOutput: finishing.output.name,
      if (gps != null)
        _PendingPhotoCaptureJsonKeys.finishingGps: <String, Object?>{
          _PendingPhotoCaptureJsonKeys.gpsLat: gps.latitudeDeg,
          _PendingPhotoCaptureJsonKeys.gpsLon: gps.longitudeDeg,
          if (gps.altitudeM != null)
            _PendingPhotoCaptureJsonKeys.gpsAlt: gps.altitudeM,
          if (gps.timestampUtcUnixS != null)
            _PendingPhotoCaptureJsonKeys.gpsTimeUtcS:
                gps.timestampUtcUnixS!.toString(),
        },
      if (match != null)
        _PendingPhotoCaptureJsonKeys.finishingExposureMatch: <String, Object?>{
          _PendingPhotoCaptureJsonKeys.exposureMatchTargetMeanLumaIre:
              match.targetMeanLumaIre,
          _PendingPhotoCaptureJsonKeys.exposureMatchPreviewOffsetEv:
              match.previewRecipeOffsetEv,
          if (match.targetLumaStdIre != null)
            _PendingPhotoCaptureJsonKeys.exposureMatchTargetLumaStdIre:
                match.targetLumaStdIre,
        },
    };
  }

  static CaptureFinishing? _tryDecodeFinishing(Object? raw) {
    if (raw is! Map<String, Object?>) {
      return null;
    }
    final cropFactor =
        _tryFiniteDouble(raw[_PendingPhotoCaptureJsonKeys.finishingCropFactor]);
    final aspect = _tryEnumByName(
      AspectFrame.values,
      raw[_PendingPhotoCaptureJsonKeys.finishingAspect],
    );
    final orientation = _tryEnumByName(
      rust_transform.TiffOrientation.values,
      raw[_PendingPhotoCaptureJsonKeys.finishingOrientation],
    );
    final output = _tryEnumByName(
      OutputResolution.values,
      raw[_PendingPhotoCaptureJsonKeys.finishingOutput],
    );
    if (cropFactor == null ||
        aspect == null ||
        orientation == null ||
        output == null) {
      return null;
    }
    GpsCoordinates? gps;
    final rawGps = raw[_PendingPhotoCaptureJsonKeys.finishingGps];
    if (rawGps != null) {
      if (rawGps is! Map<String, Object?>) {
        return null;
      }
      final lat = _tryFiniteDouble(rawGps[_PendingPhotoCaptureJsonKeys.gpsLat]);
      final lon = _tryFiniteDouble(rawGps[_PendingPhotoCaptureJsonKeys.gpsLon]);
      if (lat == null || lon == null) {
        return null;
      }
      final altRaw = rawGps[_PendingPhotoCaptureJsonKeys.gpsAlt];
      final alt = altRaw != null ? _tryFiniteDouble(altRaw) : null;
      final timeRaw = rawGps[_PendingPhotoCaptureJsonKeys.gpsTimeUtcS];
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
    PreviewExposureMatch? exposureMatch;
    final rawMatch = raw[_PendingPhotoCaptureJsonKeys.finishingExposureMatch];
    if (rawMatch != null) {
      if (rawMatch is! Map<String, Object?>) {
        return null;
      }
      final targetMean = _tryFiniteDouble(
        rawMatch[_PendingPhotoCaptureJsonKeys.exposureMatchTargetMeanLumaIre],
      );
      final offsetEv = _tryFiniteDouble(
        rawMatch[_PendingPhotoCaptureJsonKeys.exposureMatchPreviewOffsetEv],
      );
      if (targetMean == null || offsetEv == null) {
        return null;
      }
      final stdRaw =
          rawMatch[_PendingPhotoCaptureJsonKeys.exposureMatchTargetLumaStdIre];
      final stdIre = stdRaw != null ? _tryFiniteDouble(stdRaw) : null;
      exposureMatch = PreviewExposureMatch(
        targetMeanLumaIre: targetMean,
        previewRecipeOffsetEv: offsetEv,
        targetLumaStdIre: stdIre,
      );
    }
    return CaptureFinishing(
      framing: FramingSpec(cropFactor: cropFactor, aspect: aspect),
      orientation: orientation,
      output: output,
      gps: gps,
      previewExposureMatch: exposureMatch,
    );
  }

  static const String _parentTraversalSequence = '..';
  static const String _driveOrSchemeColon = ':';

  static PendingPhotoCaptureEntry? tryFromJson(Map<String, Object?> json) {
    final jobId = _tryNonEmptyString(json[_PendingPhotoCaptureJsonKeys.jobId]);
    final frameId =
        _tryNonEmptyString(json[_PendingPhotoCaptureJsonKeys.frameId]);
    if (jobId == null ||
        !isSafeRollFolderSegment(jobId) ||
        jobId.contains(_driveOrSchemeColon) ||
        frameId == null ||
        !isSafeRollFolderSegment(frameId) ||
        frameId.contains(_driveOrSchemeColon)) {
      debugPrint(
        'PendingPhotoCaptureEntry.tryFromJson: invalid jobId/frameId ($jobId / $frameId)',
      );
      return null;
    }
    final storageKind = PendingCaptureStorageKind.tryFromWire(
      json[_PendingPhotoCaptureJsonKeys.storageKind],
    );
    final expectedInputPrefix = '${PendingPhotoCaptureIndexCodec.dirKey(jobId)}'
        '${StorageConstants.rollKeySeparator}';
    final rawKeys = json[_PendingPhotoCaptureJsonKeys.inputBlobKeys];
    final inputBlobKeys = <String>[];
    if (rawKeys is List<Object?>) {
      for (final item in rawKeys) {
        if (item is String &&
            item.startsWith(expectedInputPrefix) &&
            !item.contains(_parentTraversalSequence) &&
            !item.contains(StorageConstants.windowsPathSeparator) &&
            !item.contains(_driveOrSchemeColon) &&
            isSafeRollFolderSegment(
              item.substring(expectedInputPrefix.length),
            )) {
          inputBlobKeys.add(item);
        } else {
          debugPrint(
            'PendingPhotoCaptureEntry.tryFromJson($jobId): rejected unsafe input key $item',
          );
          return null;
        }
      }
    }
    final mergeInputs =
        _tryBool(json[_PendingPhotoCaptureJsonKeys.mergeInputs]);
    final mode = _tryEnumByName(
      CaptureMode.values,
      json[_PendingPhotoCaptureJsonKeys.mode],
    );
    final recordedMode = _tryEnumByName(
      CaptureMode.values,
      json[_PendingPhotoCaptureJsonKeys.recordedMode],
    );
    final captureTier = _tryEnumByName(
      HardwareCameraCaptureTier.values,
      json[_PendingPhotoCaptureJsonKeys.captureTier],
    );
    final stockId = tryParseFilmStockId(
      json[_PendingPhotoCaptureJsonKeys.stockId],
    );
    final effectiveRecipeJson = _tryNonEmptyString(
      json[_PendingPhotoCaptureJsonKeys.effectiveRecipeJson],
    );
    final baseRecipeJson = _tryNonEmptyString(
      json[_PendingPhotoCaptureJsonKeys.baseRecipeJson],
    );
    final finishing =
        _tryDecodeFinishing(json[_PendingPhotoCaptureJsonKeys.finishing]);
    final captureOrientation = _tryEnumByName(
      CaptureOrientation.values,
      json[_PendingPhotoCaptureJsonKeys.captureOrientation],
    );
    final lensFocalMm =
        _tryFiniteDouble(json[_PendingPhotoCaptureJsonKeys.lensFocalMm]);
    final cropFactor =
        _tryFiniteDouble(json[_PendingPhotoCaptureJsonKeys.cropFactor]);
    final shutterSpeedS =
        _tryFiniteDouble(json[_PendingPhotoCaptureJsonKeys.shutterSpeedS]);
    final focusDistanceM =
        _tryFiniteDouble(json[_PendingPhotoCaptureJsonKeys.focusDistanceM]);
    final hasCalibratedFocalLength = _tryBool(
      json[_PendingPhotoCaptureJsonKeys.hasCalibratedFocalLength],
    );
    final pushPullStop = _tryEnumByName(
      FilmPushPullStop.values,
      json[_PendingPhotoCaptureJsonKeys.pushPullStop],
    );
    final capturedAtEpochMs =
        _tryInt(json[_PendingPhotoCaptureJsonKeys.capturedAtEpochMs]);
    final utcOffsetMinutes =
        _tryInt(json[_PendingPhotoCaptureJsonKeys.utcOffsetMinutes]);
    final photoFormat = _tryEnumByName(
      PhotoFileFormat.values,
      json[_PendingPhotoCaptureJsonKeys.photoFormat],
    );
    final photoQuality =
        _tryInt(json[_PendingPhotoCaptureJsonKeys.photoQuality]);
    final cameraMake = json[_PendingPhotoCaptureJsonKeys.cameraMake];
    final cameraModel = json[_PendingPhotoCaptureJsonKeys.cameraModel];
    final rollExposureAlreadyReserved = _tryBool(
      json[_PendingPhotoCaptureJsonKeys.rollExposureAlreadyReserved],
    );
    final createdAtEpochMs =
        _tryInt(json[_PendingPhotoCaptureJsonKeys.createdAtEpochMs]);

    if (storageKind == null ||
        inputBlobKeys.isEmpty ||
        mergeInputs == null ||
        mode == null ||
        recordedMode == null ||
        captureTier == null ||
        stockId == null ||
        effectiveRecipeJson == null ||
        baseRecipeJson == null ||
        finishing == null ||
        captureOrientation == null ||
        lensFocalMm == null ||
        cropFactor == null ||
        shutterSpeedS == null ||
        focusDistanceM == null ||
        hasCalibratedFocalLength == null ||
        pushPullStop == null ||
        capturedAtEpochMs == null ||
        utcOffsetMinutes == null ||
        photoFormat == null ||
        photoQuality == null ||
        cameraMake is! String ||
        cameraModel is! String ||
        rollExposureAlreadyReserved == null ||
        createdAtEpochMs == null) {
      debugPrint(
        'PendingPhotoCaptureEntry.tryFromJson($jobId): missing or invalid required field',
      );
      return null;
    }

    final rawCommitting = json[_PendingPhotoCaptureJsonKeys.committingFrameId];
    String? committingFrameId;
    if (rawCommitting != null) {
      if (rawCommitting is! String ||
          !isSafeRollFolderSegment(rawCommitting) ||
          rawCommitting.contains(_driveOrSchemeColon)) {
        debugPrint(
          'PendingPhotoCaptureEntry.tryFromJson($jobId): invalid committingFrameId $rawCommitting',
        );
        return null;
      }
      committingFrameId = rawCommitting;
    }

    final rawBlend = json[_PendingPhotoCaptureJsonKeys.multiExposureBlendMode];
    final blendMode = rawBlend != null
        ? _tryEnumByName(MultiExposureBlendMode.values, rawBlend)
        : null;
    if (rawBlend != null && blendMode == null) {
      debugPrint(
        'PendingPhotoCaptureEntry.tryFromJson($jobId): unknown blend mode $rawBlend',
      );
      return null;
    }

    final rawAttempts =
        _tryInt(json[_PendingPhotoCaptureJsonKeys.recoveryAttempts]);
    final recoveryAttempts =
        (rawAttempts != null && rawAttempts >= 0) ? rawAttempts : 0;

    return PendingPhotoCaptureEntry(
      jobId: jobId,
      frameId: frameId,
      storageKind: storageKind,
      inputBlobKeys: List<String>.unmodifiable(inputBlobKeys),
      mergeInputs: mergeInputs,
      mode: mode,
      recordedMode: recordedMode,
      captureTier: captureTier,
      stockId: stockId,
      effectiveRecipeJson: effectiveRecipeJson,
      baseRecipeJson: baseRecipeJson,
      finishing: finishing,
      captureOrientation: captureOrientation,
      lensFocalMm: lensFocalMm,
      lensApertureF:
          _tryFiniteDouble(json[_PendingPhotoCaptureJsonKeys.lensApertureF]),
      cropFactor: cropFactor,
      shutterSpeedS: shutterSpeedS,
      focusDistanceM: focusDistanceM,
      hasCalibratedFocalLength: hasCalibratedFocalLength,
      pushPullStop: pushPullStop,
      capturedAtEpochMs: capturedAtEpochMs,
      utcOffsetMinutes: utcOffsetMinutes,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      cameraMake: cameraMake,
      cameraModel: cameraModel,
      fallbackReason:
          _tryNonEmptyString(json[_PendingPhotoCaptureJsonKeys.fallbackReason]),
      rollNumber: _tryInt(json[_PendingPhotoCaptureJsonKeys.rollNumber]),
      rollFrameNumber:
          _tryInt(json[_PendingPhotoCaptureJsonKeys.rollFrameNumber]),
      rollExposureAlreadyReserved: rollExposureAlreadyReserved,
      autoLoadedRollNumber:
          _tryInt(json[_PendingPhotoCaptureJsonKeys.autoLoadedRollNumber]),
      savedCubeLutId:
          _tryNonEmptyString(json[_PendingPhotoCaptureJsonKeys.savedCubeLutId]),
      customLutMixStrength: _tryFiniteDouble(
        json[_PendingPhotoCaptureJsonKeys.customLutMixStrength],
      ),
      isInMemoryTiff:
          _tryBool(json[_PendingPhotoCaptureJsonKeys.isInMemoryTiff]) ?? false,
      sensorWidth: _tryInt(json[_PendingPhotoCaptureJsonKeys.sensorWidth]) ?? 0,
      sensorHeight:
          _tryInt(json[_PendingPhotoCaptureJsonKeys.sensorHeight]) ?? 0,
      multiExposureBlendMode: blendMode,
      multiExposureAutoEv:
          _tryBool(json[_PendingPhotoCaptureJsonKeys.multiExposureAutoEv]) ??
              false,
      committingFrameId: committingFrameId,
      recoveryAttempts: recoveryAttempts,
      createdAtEpochMs: createdAtEpochMs,
    );
  }
}

/// Codec and canonical relative blob-key builders for `pending_captures_index.json`.
abstract final class PendingPhotoCaptureIndexCodec {
  static const String _dotPrefix = '.';

  /// Directory key relative to `roll/`: `pending_captures/<jobId>`.
  static String dirKey(String jobId) =>
      '${StorageConstants.pendingCapturesSubdir}'
      '${StorageConstants.rollKeySeparator}$jobId';

  /// Input blob/file key: `pending_captures/<jobId>/input_<index>.<ext>`.
  static String inputBlobKey(String jobId, int index, String extension) {
    final trimmed = extension.trim().toLowerCase();
    final cleanExt =
        trimmed.startsWith(_dotPrefix) ? trimmed.substring(1) : trimmed;
    final suffix = cleanExt.isEmpty ? '' : '$_dotPrefix$cleanExt';
    return '${dirKey(jobId)}${StorageConstants.rollKeySeparator}'
        '${StorageConstants.pendingCaptureInputPrefix}$index$suffix';
  }

  /// Developed output file key: `pending_captures/<jobId>/developed.<ext>`.
  static String developedOutputBlobKey(
    String jobId,
    PhotoFileFormat photoFormat,
  ) =>
      '${dirKey(jobId)}${StorageConstants.rollKeySeparator}'
      '${StorageConstants.pendingCaptureDevelopedStem}'
      '$_dotPrefix${photoFormat.extension}';

  /// Merged burst/multi-exposure DNG key: `pending_captures/<jobId>/merged.dng`.
  static String mergedDngBlobKey(String jobId) =>
      '${dirKey(jobId)}${StorageConstants.rollKeySeparator}'
      '${StorageConstants.pendingCaptureMergedDngFileName}';

  /// Encodes [entries] into UTF-8 JSON bytes sorted oldest-first.
  static Uint8List encode(List<PendingPhotoCaptureEntry> entries) {
    final sorted = List<PendingPhotoCaptureEntry>.of(entries)
      ..sort(compareOldestFirst);
    final payload = <String, Object?>{
      _PendingPhotoCaptureJsonKeys.formatVersion:
          StorageConstants.pendingCapturesFormatVersion,
      _PendingPhotoCaptureJsonKeys.entries: <Map<String, Object?>>[
        for (final entry in sorted) entry.toJson(),
      ],
    };
    return Uint8List.fromList(utf8.encode(jsonEncode(payload)));
  }

  /// Decodes UTF-8 JSON bytes from `pending_captures_index.json`.
  /// Logs and skips malformed individual entries without discarding valid siblings.
  static List<PendingPhotoCaptureEntry> decode(Uint8List bytes) {
    if (bytes.isEmpty) {
      return const <PendingPhotoCaptureEntry>[];
    }
    try {
      final decoded = jsonDecode(utf8.decode(bytes));
      if (decoded is! Map<String, Object?>) {
        debugPrint(
          'PendingPhotoCaptureIndexCodec.decode: root payload is not a JSON object',
        );
        return const <PendingPhotoCaptureEntry>[];
      }
      final version = decoded[_PendingPhotoCaptureJsonKeys.formatVersion];
      if (version != StorageConstants.pendingCapturesFormatVersion) {
        debugPrint(
          'PendingPhotoCaptureIndexCodec.decode: unsupported formatVersion $version',
        );
        return const <PendingPhotoCaptureEntry>[];
      }
      final rawEntries = decoded[_PendingPhotoCaptureJsonKeys.entries];
      if (rawEntries is! List<Object?>) {
        debugPrint(
          'PendingPhotoCaptureIndexCodec.decode: entries field is not a list',
        );
        return const <PendingPhotoCaptureEntry>[];
      }
      final parsed = <PendingPhotoCaptureEntry>[];
      final seenJobIds = <String>{};
      for (final raw in rawEntries) {
        if (raw is! Map<String, Object?>) {
          debugPrint(
            'PendingPhotoCaptureIndexCodec.decode: skipping non-object entry',
          );
          continue;
        }
        final entry = PendingPhotoCaptureEntry.tryFromJson(raw);
        if (entry != null && seenJobIds.add(entry.jobId)) {
          parsed.add(entry);
        }
      }
      parsed.sort(compareOldestFirst);
      return List<PendingPhotoCaptureEntry>.unmodifiable(parsed);
    } on Object catch (err, st) {
      debugPrint('PendingPhotoCaptureIndexCodec.decode error: $err\n$st');
      return const <PendingPhotoCaptureEntry>[];
    }
  }

  /// Deterministic oldest-first FIFO ordering comparator.
  static int compareOldestFirst(
    PendingPhotoCaptureEntry a,
    PendingPhotoCaptureEntry b,
  ) {
    final cmp = a.createdAtEpochMs.compareTo(b.createdAtEpochMs);
    return cmp != 0 ? cmp : a.jobId.compareTo(b.jobId);
  }
}
