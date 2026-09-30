import 'dart:typed_data';

import 'hardware_camera_models.dart';
import 'video_recording_models.dart';

export 'video_recording_models.dart';

/// Platform channel names shared with the Kotlin / Swift camera plugins.
///
/// Must match `CameraChannelContract.kt` (Android) and
/// `FilmicCameraChannelContract.swift` (iOS / macOS).
abstract final class HardwareCameraChannelName {
  static const String methods = 'com.filmic.camera/hardware_camera';
  static const String control = 'com.filmic.camera/control';
  static const String orientation = 'com.filmic.camera/orientation';
}

/// Methods on [HardwareCameraChannelName.methods] and [HardwareCameraChannelName.control].
enum HardwareCameraMethod {
  probeCapabilities('probeCapabilities'),
  startLiveStream('startLiveStream'),
  pollPreviewFrame('pollPreviewFrame'),
  captureStillPhoto('captureStillPhoto'),
  stopLiveStream('stopLiveStream'),
  selectPhysicalCamera('selectPhysicalCamera'),
  setFocusMeteringPoint('setFocusMeteringPoint'),
  setExposureBias('setExposureBias'),
  setAeAfLock('setAeAfLock'),
  setManualFocus('setManualFocus'),
  setManualExposure('setManualExposure'),
  prepareShutterHalfPress('prepareShutterHalfPress'),
  releaseShutterFromZslRing('releaseShutterFromZslRing'),
  saveToSystemLibrary('saveToSystemLibrary'),
  startVideoRecording('startVideoRecording'),
  stopVideoRecording('stopVideoRecording'),
  benchmarkVideoModes('benchmarkVideoModes'),
  developLogVideoClip('developLogVideoClip');

  const HardwareCameraMethod(this.wire);

  final String wire;
}

/// Argument keys sent to the native plugins.
abstract final class HardwareCameraArg {
  static const String lensFacing = 'lensFacing';
  static const String width = 'width';
  static const String height = 'height';
  static const String captureMode = 'captureMode';
  static const String iso = 'iso';
  static const String shutterSpeedS = 'shutterSpeedS';
  static const String tiffOrientation = 'tiffOrientation';
  static const String cameraId = 'cameraId';
  static const String normX = 'normX';
  static const String normY = 'normY';
  static const String sensorLeft = 'sensorLeft';
  static const String sensorTop = 'sensorTop';
  static const String sensorRight = 'sensorRight';
  static const String sensorBottom = 'sensorBottom';
  static const String evStops = 'evStops';
  static const String locked = 'locked';
  static const String focusDioptersOrNorm = 'focusDioptersOrNorm';
  static const String exposureTimeNs = 'exposureTimeNs';
  static const String jpegPath = 'jpegPath';
  static const String dngPath = 'dngPath';
  static const String basename = 'basename';
  static const String relativePath = 'relativePath';
  static const String fps = 'fps';
  static const String orientationDegrees = 'orientationDegrees';
  static const String record10BitLog = 'record10BitLog';
  static const String logSource = 'logSource';
  static const String recipeJson = 'recipeJson';
  static const String enableAudio = 'enableAudio';
  static const String sourceClipPath = 'sourceClipPath';
  static const String outputClipPath = 'outputClipPath';
}

/// Keys of maps returned by the native plugins.
abstract final class HardwareCameraKey {
  static const String hasCameraHardware = 'hasCameraHardware';
  static const String supportsRawSensor = 'supportsRawSensor';
  static const String cameraId = 'cameraId';
  static const String deviceMake = 'deviceMake';
  static const String deviceModel = 'deviceModel';
  static const String cfaPattern = 'cfaPattern';
  static const String sensorWidth = 'sensorWidth';
  static const String sensorHeight = 'sensorHeight';
  static const String lensFacing = 'lensFacing';
  static const String sensorOrientationDegrees = 'sensorOrientationDegrees';
  static const String rawResolutionMode = 'rawResolutionMode';
  static const String fallbackReason = 'fallbackReason';
  static const String physicalCameras = 'physicalCameras';
  static const String focalLengthMm = 'focalLengthMm';
  static const String sensorWidthMm = 'sensorWidthMm';
  static const String sensorHeightMm = 'sensorHeightMm';
  static const String pixelWidth = 'pixelWidth';
  static const String pixelHeight = 'pixelHeight';
  static const String equivalentFocalMm = 'equivalentFocalMm';
  static const String supportsFocusRegions = 'supportsFocusRegions';
  static const String supportsExposureRegions = 'supportsExposureRegions';
  static const String supportsAeLock = 'supportsAeLock';
  static const String supportsAfLock = 'supportsAfLock';
  static const String supportsManualFocus = 'supportsManualFocus';
  static const String focusDistanceCalibration = 'focusDistanceCalibration';
  static const String minFocusDistanceDiopters = 'minFocusDistanceDiopters';
  static const String exposureCompensationRangeStops =
      'exposureCompensationRangeStops';
  static const String minEv = 'minEv';
  static const String maxEv = 'maxEv';
  static const String stepEv = 'stepEv';
  static const String exposureTimeRangeNs = 'exposureTimeRangeNs';
  static const String minNs = 'minNs';
  static const String maxNs = 'maxNs';
  static const String isoRange = 'isoRange';
  static const String minIso = 'minIso';
  static const String maxIso = 'maxIso';
  static const String supportedLogSource = 'supportedLogSource';
  static const String supports10BitHdrEncode = 'supports10BitHdrEncode';
  static const String started = 'started';
  static const String previewTextureId = 'previewTextureId';
  static const String previewRenderMode = 'previewRenderMode';
  static const String tier = 'tier';
  static const String width = 'width';
  static const String height = 'height';
  static const String negatives = 'negatives';
  static const String path = 'path';
  static const String kind = 'kind';
  static const String exposureLatencyMs = 'exposureLatencyMs';
  static const String rgbBytes = 'rgbBytes';
  static const String gravityX = 'x';
  static const String gravityY = 'y';
  static const String gravityZ = 'z';
  static const String gravitySource = 'source';
  static const String saved = 'saved';
  static const String savedJpegUri = 'savedJpegUri';
  static const String savedDngUri = 'savedDngUri';
  static const String videoFilePath = 'videoFilePath';
  static const String xmpSidecarPath = 'xmpSidecarPath';
  static const String posterBmpBytes = 'posterBmpBytes';
  static const String fps = 'fps';
  static const String durationMs = 'durationMs';
  static const String droppedFrames = 'droppedFrames';
  static const String orientationDegrees = 'orientationDegrees';
  static const String is10BitLog = 'is10BitLog';
  static const String logSource = 'logSource';
  static const String mp4ColrBoxBytes = 'mp4ColrBoxBytes';
  static const String modes = 'modes';
  static const String isSustainable = 'isSustainable';
  static const String measuredFrameMs = 'measuredFrameMs';
}

/// Default relative path in Android MediaStore (`S6`).
const String defaultSystemLibraryRelativePath = 'DCIM/Filmic';

/// Builds the argument map for [HardwareCameraMethod.captureStillPhoto].
Map<String, Object?> encodeCaptureRequest(HardwareCaptureRequest request) =>
    <String, Object?>{
      HardwareCameraArg.captureMode: request.mode.name,
      HardwareCameraArg.iso: request.iso,
      HardwareCameraArg.shutterSpeedS: request.shutterSpeedS,
      HardwareCameraArg.tiffOrientation: request.tiffOrientation.code,
    };

/// Builds the argument map for [HardwareCameraMethod.saveToSystemLibrary] (`S6`).
Map<String, Object?> encodeSaveToSystemLibrary({
  required String jpegPath,
  required String basename,
  String? dngPath,
  String relativePath = defaultSystemLibraryRelativePath,
}) =>
    <String, Object?>{
      HardwareCameraArg.jpegPath: jpegPath,
      HardwareCameraArg.basename: basename,
      HardwareCameraArg.dngPath: dngPath,
      HardwareCameraArg.relativePath: relativePath,
    };

/// Builds the argument map for [HardwareCameraMethod.selectPhysicalCamera].
Map<String, Object?> encodeSelectPhysicalCamera(String cameraId) =>
    <String, Object?>{
      HardwareCameraArg.cameraId: cameraId,
    };

/// Builds the argument map for [HardwareCameraMethod.setFocusMeteringPoint].
Map<String, Object?> encodeFocusMeteringPoint({
  required double normX,
  required double normY,
  required int sensorLeft,
  required int sensorTop,
  required int sensorRight,
  required int sensorBottom,
}) =>
    <String, Object?>{
      HardwareCameraArg.normX: normX,
      HardwareCameraArg.normY: normY,
      HardwareCameraArg.sensorLeft: sensorLeft,
      HardwareCameraArg.sensorTop: sensorTop,
      HardwareCameraArg.sensorRight: sensorRight,
      HardwareCameraArg.sensorBottom: sensorBottom,
    };

/// Builds the argument map for [HardwareCameraMethod.setExposureBias].
Map<String, Object?> encodeExposureBias(double evStops) => <String, Object?>{
      HardwareCameraArg.evStops: evStops,
    };

/// Builds the argument map for [HardwareCameraMethod.setAeAfLock].
Map<String, Object?> encodeAeAfLock({required bool locked}) =>
    <String, Object?>{
      HardwareCameraArg.locked: locked,
    };

/// Builds the argument map for [HardwareCameraMethod.setManualFocus].
Map<String, Object?> encodeManualFocus({
  required double focusDioptersOrNorm,
}) =>
    <String, Object?>{
      HardwareCameraArg.focusDioptersOrNorm: focusDioptersOrNorm,
    };

/// Builds the argument map for [HardwareCameraMethod.setManualExposure].
Map<String, Object?> encodeManualExposure({
  required int exposureTimeNs,
  required int iso,
}) =>
    <String, Object?>{
      HardwareCameraArg.exposureTimeNs: exposureTimeNs,
      HardwareCameraArg.iso: iso,
    };

/// Builds the argument map for [HardwareCameraMethod.startVideoRecording] (`S7` & `S7b`).
Map<String, Object?> encodeStartVideoRecording(VideoRecordingRequest request) =>
    <String, Object?>{
      HardwareCameraArg.width: request.width,
      HardwareCameraArg.height: request.height,
      HardwareCameraArg.fps: request.fpsValue,
      HardwareCameraArg.orientationDegrees: request.orientationDegrees,
      HardwareCameraArg.record10BitLog: request.record10BitLog,
      HardwareCameraArg.logSource: request.logSource.wire,
      HardwareCameraArg.recipeJson: request.recipeJson,
      HardwareCameraArg.enableAudio: request.enableAudio,
      HardwareCameraArg.exposureTimeNs: request.default180DegreeExposureTimeNs,
    };

/// Builds the argument map for [HardwareCameraMethod.developLogVideoClip] (`S7b`).
Map<String, Object?> encodeDevelopLogVideoClip({
  required String sourceClipPath,
  required String outputClipPath,
  required String recipeJson,
  required HardwareLogSource logSource,
}) =>
    <String, Object?>{
      HardwareCameraArg.sourceClipPath: sourceClipPath,
      HardwareCameraArg.outputClipPath: outputClipPath,
      HardwareCameraArg.recipeJson: recipeJson,
      HardwareCameraArg.logSource: logSource.wire,
    };

/// Parses a [HardwareCameraMethod.stopVideoRecording] or
/// [HardwareCameraMethod.developLogVideoClip] result (`S7` & `S7b`).
RecordedVideoClip decodeRecordedVideoClip(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.stopVideoRecording.wire);
  final videoFilePath = reader.requireString(HardwareCameraKey.videoFilePath);
  if (videoFilePath.isEmpty) {
    throw const HardwareCameraProtocolException(
      'stopVideoRecording: videoFilePath must not be empty',
    );
  }
  final width = reader.requirePositiveInt(HardwareCameraKey.width);
  final height = reader.requirePositiveInt(HardwareCameraKey.height);
  final fps = reader.requirePositiveInt(HardwareCameraKey.fps);
  final durationMs =
      reader.optionalNonNegativeInt(HardwareCameraKey.durationMs) ?? 0;
  final droppedFrames =
      reader.optionalNonNegativeInt(HardwareCameraKey.droppedFrames) ?? 0;
  final orientationDegrees =
      reader.optionalInt(HardwareCameraKey.orientationDegrees) ?? 0;
  final is10BitLog = reader.optionalBool(HardwareCameraKey.is10BitLog) ?? false;
  final logSourceWire = reader.optionalString(HardwareCameraKey.logSource);
  final logSource = logSourceWire == null
      ? HardwareLogSource.none
      : HardwareLogSource.fromWire(logSourceWire);
  if (is10BitLog && logSource == HardwareLogSource.none) {
    throw const HardwareCameraProtocolException(
      'stopVideoRecording: 10-bit Log clip must report a valid logSource',
    );
  }
  final xmpSidecarPath = reader.optionalString(HardwareCameraKey.xmpSidecarPath);
  final rawPoster = map[HardwareCameraKey.posterBmpBytes];
  final posterBmpBytes = rawPoster is Uint8List && rawPoster.isNotEmpty
      ? rawPoster
      : encodeSolidPosterBmp();
  final rawColr = map[HardwareCameraKey.mp4ColrBoxBytes];
  final mp4ColrBoxBytes = rawColr is Uint8List
      ? rawColr
      : (is10BitLog ? buildMp4ColrBox10Bit(logSource) : null);

  return RecordedVideoClip(
    videoFilePath: videoFilePath,
    xmpSidecarPath: xmpSidecarPath,
    posterBmpBytes: posterBmpBytes,
    width: width,
    height: height,
    fps: fps,
    durationMs: durationMs,
    droppedFrames: droppedFrames,
    orientationDegrees: orientationDegrees,
    is10BitLog: is10BitLog,
    logSource: logSource,
    mp4ColrBoxBytes: mp4ColrBoxBytes,
  );
}

/// Parses a [HardwareCameraMethod.benchmarkVideoModes] result (`S7`).
List<VideoModeOption> decodeVideoBenchmarkModes(Object? raw) {
  final List<Object?> entries;
  if (raw is List<Object?>) {
    entries = raw;
  } else if (raw is Map<Object?, Object?>) {
    final reader =
        _MapReader(raw, HardwareCameraMethod.benchmarkVideoModes.wire);
    entries = reader.requireList(HardwareCameraKey.modes);
  } else {
    throw HardwareCameraProtocolException(
      '${HardwareCameraMethod.benchmarkVideoModes.wire}: expected List or Map, got ${raw.runtimeType}',
    );
  }
  return entries.map(_decodeVideoModeOption).toList(growable: false);
}

VideoModeOption _decodeVideoModeOption(Object? entry) {
  if (entry is! Map<Object?, Object?>) {
    throw HardwareCameraProtocolException(
      '${HardwareCameraMethod.benchmarkVideoModes.wire}: expected map entry, got ${entry.runtimeType}',
    );
  }
  final reader =
      _MapReader(entry, HardwareCameraMethod.benchmarkVideoModes.wire);
  final width = reader.requirePositiveInt(HardwareCameraKey.width);
  final height = reader.requirePositiveInt(HardwareCameraKey.height);
  final fpsValue = reader.requirePositiveInt(HardwareCameraKey.fps);
  final measuredFrameMs =
      reader.optionalDouble(HardwareCameraKey.measuredFrameMs) ?? 0.0;
  final droppedFrames =
      reader.optionalNonNegativeInt(HardwareCameraKey.droppedFrames) ?? 0;
  final fpsPreset = VideoFrameRate.fromFps(fpsValue);
  final isSustainable = reader.optionalBool(HardwareCameraKey.isSustainable) ??
      (measuredFrameMs <= fpsPreset.frameBudgetMs && droppedFrames == 0);
  return VideoModeOption(
    resolution: VideoResolutionPreset.fromDimensions(width, height),
    fps: fpsPreset,
    isSustainable: isSustainable,
    measuredFrameMs: measuredFrameMs,
    droppedFrames: droppedFrames,
  );
}

/// Parses a [HardwareCameraMethod.probeCapabilities] result.
HardwareCameraCapabilities decodeCapabilities(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.probeCapabilities.wire);
  if (!reader.requireBool(HardwareCameraKey.hasCameraHardware)) {
    return HardwareCameraCapabilities.noHardware(
      reason: reader.requireString(HardwareCameraKey.fallbackReason),
    );
  }
  final physicalCamerasRaw = reader.optionalList(
    HardwareCameraKey.physicalCameras,
  );
  final physicalCameras = physicalCamerasRaw == null
      ? const <PhysicalCameraSpec>[]
      : physicalCamerasRaw
          .map(_decodePhysicalCameraSpec)
          .toList(growable: false);

  final focusCalibrationWire = reader.optionalString(
    HardwareCameraKey.focusDistanceCalibration,
  );
  final focusCalibration = focusCalibrationWire == null
      ? FocusScaleCalibration.uncalibrated
      : FocusScaleCalibration.fromWire(focusCalibrationWire);

  final logSourceWire = reader.optionalString(
    HardwareCameraKey.supportedLogSource,
  );
  final logSource = logSourceWire == null
      ? HardwareLogSource.none
      : HardwareLogSource.fromWire(logSourceWire);

  final evRangeMap = reader.optionalMap(
    HardwareCameraKey.exposureCompensationRangeStops,
  );
  final evRange = evRangeMap == null
      ? ExposureCompensationRange.zero
      : _decodeExposureCompensationRange(evRangeMap);

  final exposureTimeMap = reader.optionalMap(
    HardwareCameraKey.exposureTimeRangeNs,
  );
  final exposureTimeRange = exposureTimeMap == null
      ? ExposureTimeRange.zero
      : _decodeExposureTimeRange(exposureTimeMap);

  final isoRangeMap = reader.optionalMap(HardwareCameraKey.isoRange);
  final isoRange =
      isoRangeMap == null ? IsoRange.zero : _decodeIsoRange(isoRangeMap);

  return HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: reader.requireBool(HardwareCameraKey.supportsRawSensor),
    deviceMake: reader.requireString(HardwareCameraKey.deviceMake),
    deviceModel: reader.requireString(HardwareCameraKey.deviceModel),
    cfaPattern: reader.requireString(HardwareCameraKey.cfaPattern),
    sensorWidth: reader.requirePositiveInt(HardwareCameraKey.sensorWidth),
    sensorHeight: reader.requirePositiveInt(HardwareCameraKey.sensorHeight),
    lensFacing: CameraLensFacing.fromWire(
      reader.requireString(HardwareCameraKey.lensFacing),
    ),
    sensorOrientation: SensorMountOrientation.fromDegrees(
      reader.requireInt(HardwareCameraKey.sensorOrientationDegrees),
    ),
    rawResolutionMode: RawResolutionMode.fromWire(
      reader.requireString(HardwareCameraKey.rawResolutionMode),
    ),
    cameraId: reader.optionalString(HardwareCameraKey.cameraId),
    fallbackReason: reader.optionalString(HardwareCameraKey.fallbackReason),
    physicalCameras: physicalCameras,
    supportsFocusRegions: reader.optionalBool(
          HardwareCameraKey.supportsFocusRegions,
        ) ??
        false,
    supportsExposureRegions: reader.optionalBool(
          HardwareCameraKey.supportsExposureRegions,
        ) ??
        false,
    supportsAeLock: reader.optionalBool(HardwareCameraKey.supportsAeLock) ??
        false,
    supportsAfLock: reader.optionalBool(HardwareCameraKey.supportsAfLock) ??
        false,
    supportsManualFocus: reader.optionalBool(
          HardwareCameraKey.supportsManualFocus,
        ) ??
        false,
    focusDistanceCalibration: focusCalibration,
    minFocusDistanceDiopters: reader.optionalDouble(
          HardwareCameraKey.minFocusDistanceDiopters,
        ) ??
        0.0,
    exposureCompensationRangeStops: evRange,
    exposureTimeRangeNs: exposureTimeRange,
    isoRange: isoRange,
    supportedLogSource: logSource,
    supports10BitHdrEncode: reader.optionalBool(
          HardwareCameraKey.supports10BitHdrEncode,
        ) ??
        false,
  );
}

PhysicalCameraSpec _decodePhysicalCameraSpec(Object? entry) {
  if (entry is! Map<Object?, Object?>) {
    throw HardwareCameraProtocolException(
      '${HardwareCameraKey.physicalCameras}: expected map entries, got ${entry.runtimeType}',
    );
  }
  final reader = _MapReader(entry, HardwareCameraKey.physicalCameras);
  return PhysicalCameraSpec(
    cameraId: reader.requireString(HardwareCameraKey.cameraId),
    lensFacing: CameraLensFacing.fromWire(
      reader.requireString(HardwareCameraKey.lensFacing),
    ),
    focalLengthMm: reader.requireDouble(HardwareCameraKey.focalLengthMm),
    sensorWidthMm: reader.requireDouble(HardwareCameraKey.sensorWidthMm),
    sensorHeightMm: reader.requireDouble(HardwareCameraKey.sensorHeightMm),
    pixelWidth: reader.requirePositiveInt(HardwareCameraKey.pixelWidth),
    pixelHeight: reader.requirePositiveInt(HardwareCameraKey.pixelHeight),
    equivalentFocalMm:
        reader.requireDouble(HardwareCameraKey.equivalentFocalMm),
  );
}

ExposureCompensationRange _decodeExposureCompensationRange(
  Map<Object?, Object?> map,
) {
  final reader = _MapReader(
    map,
    HardwareCameraKey.exposureCompensationRangeStops,
  );
  return ExposureCompensationRange(
    minEv: reader.requireDouble(HardwareCameraKey.minEv),
    maxEv: reader.requireDouble(HardwareCameraKey.maxEv),
    stepEv: reader.requireDouble(HardwareCameraKey.stepEv),
  );
}

ExposureTimeRange _decodeExposureTimeRange(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraKey.exposureTimeRangeNs);
  return ExposureTimeRange(
    minNs: reader.requireInt(HardwareCameraKey.minNs),
    maxNs: reader.requireInt(HardwareCameraKey.maxNs),
  );
}

IsoRange _decodeIsoRange(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraKey.isoRange);
  return IsoRange(
    minIso: reader.requireInt(HardwareCameraKey.minIso),
    maxIso: reader.requireInt(HardwareCameraKey.maxIso),
  );
}

/// Parses a [HardwareCameraMethod.startLiveStream] result (`S1`).
///
/// Accepts a texture-state map (`{started, previewTextureId, previewRenderMode}`),
/// a direct integer texture ID, or a boolean (headless / legacy frame stream).
LiveStreamState decodeLiveStreamResult(Object? raw) {
  if (raw is Map<Object?, Object?>) {
    final reader = _MapReader(raw, HardwareCameraMethod.startLiveStream.wire);
    final textureId = reader.optionalInt(HardwareCameraKey.previewTextureId);
    final started = reader.optionalBool(HardwareCameraKey.started) ?? true;
    final modeWire = reader.optionalString(
      HardwareCameraKey.previewRenderMode,
    );
    final renderMode = modeWire != null
        ? PreviewRenderMode.fromWire(modeWire)
        : (textureId != null
            ? PreviewRenderMode.flutterTexture
            : PreviewRenderMode.engineFrameStream);
    return LiveStreamState(
      started: started,
      previewRenderMode: renderMode,
      previewTextureId: textureId,
    );
  }
  if (raw is int) {
    return LiveStreamState(
      started: true,
      previewRenderMode: PreviewRenderMode.flutterTexture,
      previewTextureId: raw,
    );
  }
  if (raw is bool) {
    return LiveStreamState(
      started: raw,
      previewRenderMode: PreviewRenderMode.engineFrameStream,
    );
  }
  throw HardwareCameraProtocolException(
    '${HardwareCameraMethod.startLiveStream.wire}: expected Map, int, or bool, got ${raw.runtimeType}',
  );
}

/// Parses a [HardwareCameraMethod.captureStillPhoto] or
/// [HardwareCameraMethod.releaseShutterFromZslRing] result and validates
/// that the negatives match the reported tier.
HardwareCameraPhotoPayload decodePhotoPayload(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.captureStillPhoto.wire);
  final tier = HardwareCameraCaptureTier.fromWire(
    reader.requireString(HardwareCameraKey.tier),
  );
  final negatives = reader
      .requireList(HardwareCameraKey.negatives)
      .map(_decodeFileNegative)
      .toList(growable: false);
  _validateNegativesForTier(tier, negatives);
  return HardwareCameraPhotoPayload(
    tier: tier,
    width: reader.requirePositiveInt(HardwareCameraKey.width),
    height: reader.requirePositiveInt(HardwareCameraKey.height),
    deviceMake: reader.requireString(HardwareCameraKey.deviceMake),
    deviceModel: reader.requireString(HardwareCameraKey.deviceModel),
    negatives: negatives,
    sensorOrientation: SensorMountOrientation.fromDegrees(
      reader.requireInt(HardwareCameraKey.sensorOrientationDegrees),
    ),
    lensFacing: CameraLensFacing.fromWire(
      reader.requireString(HardwareCameraKey.lensFacing),
    ),
    fallbackReason: reader.optionalString(HardwareCameraKey.fallbackReason),
    exposureLatencyMs:
        reader.optionalNonNegativeInt(HardwareCameraKey.exposureLatencyMs) ?? 0,
  );
}

/// Parses a [HardwareCameraMethod.pollPreviewFrame] result.
CapturedRgbCameraFrame decodePreviewFrame(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.pollPreviewFrame.wire);
  return CapturedRgbCameraFrame(
    width: reader.requirePositiveInt(HardwareCameraKey.width),
    height: reader.requirePositiveInt(HardwareCameraKey.height),
    rgbBytes: reader.requireBytes(HardwareCameraKey.rgbBytes),
  );
}

/// Parses one event of the [HardwareCameraChannelName.orientation] stream.
GravityVector decodeGravityEvent(Object? event) {
  if (event is! Map<Object?, Object?>) {
    throw HardwareCameraProtocolException(
      '${HardwareCameraChannelName.orientation}: expected a map event, got ${event.runtimeType}',
    );
  }
  final reader = _MapReader(event, HardwareCameraChannelName.orientation);
  return GravityVector(
    x: reader.requireDouble(HardwareCameraKey.gravityX),
    y: reader.requireDouble(HardwareCameraKey.gravityY),
    z: reader.requireDouble(HardwareCameraKey.gravityZ),
    source: GravitySource.fromWire(
      reader.requireString(HardwareCameraKey.gravitySource),
    ),
  );
}

FileNegative _decodeFileNegative(Object? entry) {
  if (entry is! Map<Object?, Object?>) {
    throw HardwareCameraProtocolException(
      '${HardwareCameraKey.negatives}: expected map entries, got ${entry.runtimeType}',
    );
  }
  final reader = _MapReader(entry, HardwareCameraKey.negatives);
  final path = reader.requireString(HardwareCameraKey.path);
  if (path.isEmpty) {
    throw const HardwareCameraProtocolException(
      '${HardwareCameraKey.negatives}: empty negative path',
    );
  }
  return FileNegative(
    path: path,
    kind: NegativeKind.fromWire(reader.requireString(HardwareCameraKey.kind)),
  );
}

/// A burst/bracket merges at least two frames.
const int _minimumBurstFrames = 2;

void _validateNegativesForTier(
  HardwareCameraCaptureTier tier,
  List<CapturedNegative> negatives,
) {
  final expectedKind = switch (tier) {
    HardwareCameraCaptureTier.hardwareRaw16Dng => NegativeKind.dng,
    HardwareCameraCaptureTier.hardwareBayerBurst16 => NegativeKind.dng,
    HardwareCameraCaptureTier.hardwareJpegFallback => NegativeKind.jpeg,
  };
  final countIsValid = switch (tier) {
    HardwareCameraCaptureTier.hardwareBayerBurst16 =>
      negatives.length >= _minimumBurstFrames,
    HardwareCameraCaptureTier.hardwareRaw16Dng ||
    HardwareCameraCaptureTier.hardwareJpegFallback =>
      negatives.length == 1,
  };
  if (!countIsValid) {
    throw HardwareCameraProtocolException(
      '${tier.wire}: unexpected negative count ${negatives.length}',
    );
  }
  for (final negative in negatives) {
    if (negative.kind != expectedKind) {
      throw HardwareCameraProtocolException(
        '${tier.wire}: expected ${expectedKind.wire} negatives, got ${negative.kind.wire}',
      );
    }
  }
}

/// Strict typed accessors over a platform-channel map; every violation is a
/// [HardwareCameraProtocolException] naming the method and key.
final class _MapReader {
  const _MapReader(this._map, this._context);

  final Map<Object?, Object?> _map;
  final String _context;

  T _require<T>(String key) {
    final value = _map[key];
    if (value is T) {
      return value;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be $T, got ${value.runtimeType}',
    );
  }

  bool requireBool(String key) => _require<bool>(key);

  String requireString(String key) => _require<String>(key);

  int requireInt(String key) => _require<int>(key);

  int requirePositiveInt(String key) {
    final value = requireInt(key);
    if (value <= 0) {
      throw HardwareCameraProtocolException(
        '$_context: key "$key" must be > 0, got $value',
      );
    }
    return value;
  }

  double requireDouble(String key) => _require<num>(key).toDouble();

  Uint8List requireBytes(String key) => _require<Uint8List>(key);

  List<Object?> requireList(String key) => _require<List<Object?>>(key);

  String? optionalString(String key) {
    final value = _map[key];
    if (value == null || value is String) {
      return value as String?;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be String or null, got ${value.runtimeType}',
    );
  }

  bool? optionalBool(String key) {
    final value = _map[key];
    if (value == null || value is bool) {
      return value as bool?;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be bool or null, got ${value.runtimeType}',
    );
  }

  int? optionalInt(String key) {
    final value = _map[key];
    if (value == null || value is int) {
      return value as int?;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be int or null, got ${value.runtimeType}',
    );
  }

  int? optionalNonNegativeInt(String key) {
    final value = optionalInt(key);
    if (value != null && value < 0) {
      throw HardwareCameraProtocolException(
        '$_context: key "$key" must be >= 0, got $value',
      );
    }
    return value;
  }

  double? optionalDouble(String key) {
    final value = _map[key];
    if (value == null) {
      return null;
    }
    if (value is num) {
      return value.toDouble();
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be num or null, got ${value.runtimeType}',
    );
  }

  List<Object?>? optionalList(String key) {
    final value = _map[key];
    if (value == null || value is List<Object?>) {
      return value as List<Object?>?;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be List<Object?> or null, got ${value.runtimeType}',
    );
  }

  Map<Object?, Object?>? optionalMap(String key) {
    final value = _map[key];
    if (value == null || value is Map<Object?, Object?>) {
      return value as Map<Object?, Object?>?;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be Map<Object?, Object?> or null, got ${value.runtimeType}',
    );
  }
}
