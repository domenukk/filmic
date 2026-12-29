import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/models/pro_studio_controls.dart';
import 'gps_location_service.dart';
import 'hardware_camera_models.dart';
import 'video_recording_models.dart';

export '../core/models/pro_studio_controls.dart' show VideoStabilizationMode;
export 'video_recording_models.dart';

part 'hardware_camera_channel_decoders.dart';

/// Platform channel names shared with the Kotlin / Swift camera plugins.
///
/// Must match `CameraChannelContract.kt` (Android) and
/// `FilmicCameraChannelContract.swift` (iOS / macOS).
abstract final class HardwareCameraChannelName {
  static const String methods = 'co.dmnk.filmic.camera/hardware_camera';
  static const String control = 'co.dmnk.filmic.camera/control';
  static const String orientation = 'co.dmnk.filmic.camera/orientation';
  static const String telemetry = 'co.dmnk.filmic.camera/telemetry';
}

/// `PlatformException.code` values raised by the native camera plugins.
///
/// Must match `CameraErrorCode` (Android) and `FilmicCameraErrorCode` (iOS / macOS).
abstract final class HardwareCameraErrorCode {
  /// Camera access was denied by the user or restricted by policy.
  static const String permissionRequired = 'CAMERA_PERMISSION_REQUIRED';

  /// Camera session was closed or has not finished starting yet.
  static const String notActive = 'CAMERA_NOT_ACTIVE';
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
  setWhiteBalanceLock('setWhiteBalanceLock'),
  setManualFocus('setManualFocus'),
  setManualExposure('setManualExposure'),
  setAutoExposureLimits('setAutoExposureLimits'),
  prepareShutterHalfPress('prepareShutterHalfPress'),
  cancelShutterHalfPress('cancelShutterHalfPress'),
  releaseShutterFromZslRing('releaseShutterFromZslRing'),
  saveToSystemLibrary('saveToSystemLibrary'),
  deleteFromSystemLibrary('deleteFromSystemLibrary'),
  startVideoRecording('startVideoRecording'),
  stopVideoRecording('stopVideoRecording'),
  benchmarkVideoModes('benchmarkVideoModes'),
  developLogVideoClip('developLogVideoClip'),
  developVideoClip('developVideoClip'),
  videoDevelopProgress('videoDevelopProgress'),
  cancelVideoDevelop('cancelVideoDevelop'),
  extractVideoScrubFrames('extractVideoScrubFrames'),
  extractVideoFrameAtMs('extractVideoFrameAtMs'),
  inspectVideoClip('inspectVideoClip'),
  queryGpsLocation('queryGpsLocation'),
  requestLocationPermission('requestLocationPermission'),
  startLocationUpdates('startLocationUpdates'),
  stopLocationUpdates('stopLocationUpdates'),
  setZoomFactor('setZoomFactor'),
  configureVideoMode('configureVideoMode'),
  setFlashConfiguration('setFlashConfiguration'),
  setHardwareShutterEnabled('setHardwareShutterEnabled'),
  setQrScannerEnabled('setQrScannerEnabled'),
  syncCameraControls('syncCameraControls'),
  onHardwareShutterEvent('onHardwareShutterEvent'),
  onThermalPressureChanged('onThermalPressureChanged'),
  onPreviewTextureChanged('onPreviewTextureChanged'),
  openAppSettings('openAppSettings');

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
  static const String zoomFactor = 'zoomFactor';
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
  static const String videoPath = 'videoPath';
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
  static const String developJobId = 'developJobId';
  static const String stockId = 'stockId';
  static const String continuousTracking = 'continuousTracking';
  static const String preferMaxResolution = 'preferMaxResolution';
  static const String preferFullRate = 'preferFullRate';

  /// Persistent folder for a recorded clip (`S7b`: Log originals are kept for
  /// grading in post, never in a purgeable cache).
  static const String outputDirectory = 'outputDirectory';
  static const String enforceBoundedExposure = 'enforceBoundedExposure';
  static const String minExposureTimeNs = 'minExposureTimeNs';
  static const String maxExposureTimeNs = 'maxExposureTimeNs';
  static const String minIso = 'minIso';
  static const String maxIso = 'maxIso';
  static const String slowestShutterSeconds = 'slowestShutterSeconds';
  static const String fastestShutterSeconds = 'fastestShutterSeconds';
  static const String enforceReciprocalShutter = 'enforceReciprocalShutter';
  static const String reciprocalSafetyFactor = 'reciprocalSafetyFactor';
  static const String effectiveFocalLengthMm = 'effectiveFocalLengthMm';
  static const String flashMode = 'flashMode';
  static const String afAssistLight = 'afAssistLight';
  static const String afAssistTorchFraction = 'afAssistTorchFraction';
  static const String enabled = 'enabled';
  static const String shutterAction = 'shutterAction';
  static const String uris = 'uris';
  static const String replaceJpegUri = 'replaceJpegUri';
  static const String replacePhotoUri = 'replacePhotoUri';
  static const String capturedAtEpochMs = 'capturedAtEpochMs';
  static const String videoStabilizationMode = 'videoStabilizationMode';
  static const String lock180ShutterAngle = 'lock180ShutterAngle';
  static const String audioInputMode = 'audioInputMode';
  static const String gpsLatitude = 'gpsLatitude';
  static const String gpsLongitude = 'gpsLongitude';
  static const String gpsAltitude = 'gpsAltitude';
  static const String zoomMin = 'zoomMin';
  static const String zoomMax = 'zoomMax';
  static const String zoomStops = 'zoomStops';
  static const String evMin = 'evMin';
  static const String evMax = 'evMax';
  static const String filmStockNames = 'filmStockNames';
  static const String filmStockIndex = 'filmStockIndex';
  static const String frameCount = 'frameCount';
  static const String maxEdge = 'maxEdge';
  static const String timeMs = 'timeMs';
  static const String exactFrame = 'exactFrame';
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
  static const String maxSensorWidth = 'maxSensorWidth';
  static const String maxSensorHeight = 'maxSensorHeight';
  static const String lensFacing = 'lensFacing';
  static const String sensorOrientationDegrees = 'sensorOrientationDegrees';
  static const String displayRotationDegrees = 'displayRotationDegrees';
  static const String rawResolutionMode = 'rawResolutionMode';
  static const String fallbackReason = 'fallbackReason';
  static const String physicalCameras = 'physicalCameras';
  static const String focalLengthMm = 'focalLengthMm';
  static const String sensorWidthMm = 'sensorWidthMm';
  static const String sensorHeightMm = 'sensorHeightMm';
  static const String pixelWidth = 'pixelWidth';
  static const String pixelHeight = 'pixelHeight';
  static const String equivalentFocalMm = 'equivalentFocalMm';
  static const String hasCalibratedFocalLength = 'hasCalibratedFocalLength';
  static const String apertureFNumber = 'apertureFNumber';
  static const String supportsFocusRegions = 'supportsFocusRegions';
  static const String supportsExposureRegions = 'supportsExposureRegions';
  static const String supportsAeLock = 'supportsAeLock';
  static const String supportsAfLock = 'supportsAfLock';
  static const String supportsManualFocus = 'supportsManualFocus';
  static const String supportsFaceDetection = 'supportsFaceDetection';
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
  static const String supportsFlash = 'supportsFlash';
  static const String supportsTorch = 'supportsTorch';
  static const String supportsVariableTorchStrength =
      'supportsVariableTorchStrength';
  static const String supportsCameraFlip = 'supportsCameraFlip';
  static const String supportsCameraSwitchWhileRecording =
      'supportsCameraSwitchWhileRecording';
  static const String supportsStillCaptureWhileRecording =
      'supportsStillCaptureWhileRecording';
  static const String started = 'started';
  static const String audioPermissionDenied = 'audioPermissionDenied';
  static const String previewTextureId = 'previewTextureId';
  static const String previewTextureWidth = 'previewTextureWidth';
  static const String previewTextureHeight = 'previewTextureHeight';
  static const String previewRenderMode = 'previewRenderMode';
  static const String tier = 'tier';
  static const String width = 'width';
  static const String height = 'height';
  static const String negatives = 'negatives';
  static const String path = 'path';
  static const String kind = 'kind';
  static const String exposureLatencyMs = 'exposureLatencyMs';
  static const String rgbBytes = 'rgbBytes';
  static const String cropFactor = 'cropFactor';
  static const String detectedFaces = 'detectedFaces';
  static const String centerXNorm = 'centerXNorm';
  static const String centerYNorm = 'centerYNorm';
  static const String widthNorm = 'widthNorm';
  static const String heightNorm = 'heightNorm';
  static const String confidence = 'confidence';
  static const String gravityX = 'x';
  static const String gravityY = 'y';
  static const String gravityZ = 'z';
  static const String gravitySource = 'source';
  static const String saved = 'saved';
  static const String savedJpegUri = 'savedJpegUri';
  static const String savedDngUri = 'savedDngUri';
  static const String savedVideoUri = 'savedVideoUri';
  static const String savedPhotosUri = 'savedPhotosUri';
  static const String videoFilePath = 'videoFilePath';
  static const String developProgress = 'developProgress';
  static const String developedFrames = 'developedFrames';
  static const String developElapsedMs = 'developElapsedMs';
  static const String xmpSidecarPath = 'xmpSidecarPath';
  static const String posterBmpBytes = 'posterBmpBytes';
  static const String scrubFrameBmps = 'scrubFrameBmps';
  static const String frameBmpBytes = 'frameBmpBytes';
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
  static const String latitude = 'latitude';
  static const String longitude = 'longitude';
  static const String altitude = 'altitude';
  static const String timestampUtcS = 'timestampUtcS';
  static const String status = 'status';
  static const String afState = 'afState';
  static const String exposureShortfallEv = 'exposureShortfallEv';
  static const String afSceneChanged = 'afSceneChanged';
  static const String aeExposureTargetOffsetEv = 'aeExposureTargetOffsetEv';
  static const String isAdjustingExposure = 'isAdjustingExposure';
  static const String supportsVariableAperture = 'supportsVariableAperture';
  static const String activePhysicalCameraId = 'activePhysicalCameraId';
  static const String audioRmsLinear = 'audioRmsLinear';
  static const String audioPeakLinear = 'audioPeakLinear';
  static const String deletedCount = 'deletedCount';
  static const String maxVideoFps = 'maxVideoFps';
  static const String supportsOpticalStabilization =
      'supportsOpticalStabilization';
  static const String supportsVideoStabilization = 'supportsVideoStabilization';
  static const String thermalState = 'thermalState';
  static const String systemPressureLevel = 'systemPressureLevel';
  static const String systemPressureFactors = 'systemPressureFactors';
  static const String valid = 'valid';
  static const String qrDetectionJson = 'qrDetectionJson';
}

/// Wire status values returned by [HardwareCameraMethod.queryGpsLocation].
///
/// Must match `CameraGpsStatus` in `CameraChannelContract.kt`.
enum HardwareGpsStatus {
  denied('denied'),
  unavailable('unavailable'),
  locked('locked');

  const HardwareGpsStatus(this.wire);

  final String wire;

  static HardwareGpsStatus fromWire(String? wire) {
    for (final value in values) {
      if (value.wire == wire) {
        return value;
      }
    }
    return unavailable;
  }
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
      if (request.preferMaxResolution)
        HardwareCameraArg.preferMaxResolution: true,
      if (request.enforceBoundedExposure)
        HardwareCameraArg.enforceBoundedExposure: true,
      if (request.flashMode != FlashMode.off)
        HardwareCameraArg.flashMode: request.flashMode.wire,
    };

/// Builds the argument map for [HardwareCameraMethod.saveToSystemLibrary] (`S6`, `S38.2`).
Map<String, Object?> encodeSaveToSystemLibrary({
  String? jpegPath,
  required String basename,
  String? dngPath,
  String? videoPath,
  String relativePath = defaultSystemLibraryRelativePath,
  String? replaceJpegUri,
  String? replacePhotoUri,
  int? capturedAtEpochMs,
}) {
  final effectiveReplaceUri = replacePhotoUri ?? replaceJpegUri;
  return <String, Object?>{
    HardwareCameraArg.jpegPath: jpegPath,
    HardwareCameraArg.basename: basename,
    HardwareCameraArg.dngPath: dngPath,
    HardwareCameraArg.relativePath: relativePath,
    if (videoPath != null) HardwareCameraArg.videoPath: videoPath,
    if (effectiveReplaceUri != null &&
        effectiveReplaceUri.isNotEmpty) ...<String, Object?>{
      HardwareCameraArg.replaceJpegUri: effectiveReplaceUri,
      HardwareCameraArg.replacePhotoUri: effectiveReplaceUri,
    },
    if (capturedAtEpochMs != null)
      HardwareCameraArg.capturedAtEpochMs: capturedAtEpochMs,
  };
}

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
  bool continuousTracking = false,
}) =>
    <String, Object?>{
      HardwareCameraArg.normX: normX,
      HardwareCameraArg.normY: normY,
      HardwareCameraArg.sensorLeft: sensorLeft,
      HardwareCameraArg.sensorTop: sensorTop,
      HardwareCameraArg.sensorRight: sensorRight,
      HardwareCameraArg.sensorBottom: sensorBottom,
      if (continuousTracking) HardwareCameraArg.continuousTracking: true,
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

/// Builds the argument map for [HardwareCameraMethod.setWhiteBalanceLock].
Map<String, Object?> buildSetWhiteBalanceLockArgs({required bool locked}) =>
    <String, Object?>{HardwareCameraArg.locked: locked};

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

/// Builds the argument map for [HardwareCameraMethod.setAutoExposureLimits].
Map<String, Object?> encodeAutoExposureLimits({
  required int minExposureTimeNs,
  required int maxExposureTimeNs,
  required int minIso,
  required int maxIso,
  double slowestShutterSeconds = 0.0,
  double fastestShutterSeconds = 0.0,
  bool enforceReciprocalShutter = false,
  double reciprocalSafetyFactor = 1.0,
  double effectiveFocalLengthMm = 0.0,
}) =>
    <String, Object?>{
      HardwareCameraArg.minExposureTimeNs: minExposureTimeNs,
      HardwareCameraArg.maxExposureTimeNs: maxExposureTimeNs,
      HardwareCameraArg.minIso: minIso,
      HardwareCameraArg.maxIso: maxIso,
      HardwareCameraArg.slowestShutterSeconds: slowestShutterSeconds,
      HardwareCameraArg.fastestShutterSeconds: fastestShutterSeconds,
      HardwareCameraArg.enforceReciprocalShutter: enforceReciprocalShutter,
      HardwareCameraArg.reciprocalSafetyFactor: reciprocalSafetyFactor,
      HardwareCameraArg.effectiveFocalLengthMm: effectiveFocalLengthMm,
    };

/// Builds the argument map for [HardwareCameraMethod.setZoomFactor].
Map<String, Object?> encodeZoomFactor(double zoomFactor) => <String, Object?>{
      HardwareCameraArg.zoomFactor: zoomFactor,
    };

/// Builds the argument map for [HardwareCameraMethod.setFlashConfiguration].
Map<String, Object?> encodeFlashConfiguration({
  required FlashMode flashMode,
  required AfAssistLightMode afAssistLight,
}) =>
    <String, Object?>{
      HardwareCameraArg.flashMode: flashMode.wire,
      HardwareCameraArg.afAssistLight: afAssistLight.wire,
      HardwareCameraArg.afAssistTorchFraction:
          afAssistLight.torchStrengthFraction,
    };

/// Builds the argument map for [HardwareCameraMethod.setHardwareShutterEnabled].
Map<String, Object?> encodeHardwareShutterEnabled({required bool enabled}) =>
    <String, Object?>{
      HardwareCameraArg.enabled: enabled,
    };

/// Builds the argument map for [HardwareCameraMethod.syncCameraControls].
Map<String, Object?> encodeCameraControls(CameraControlsConfig config) =>
    <String, Object?>{
      HardwareCameraArg.zoomMin: config.zoomMin,
      HardwareCameraArg.zoomMax: config.zoomMax,
      HardwareCameraArg.zoomStops: config.zoomStops,
      HardwareCameraArg.zoomFactor: config.zoomValue,
      HardwareCameraArg.evMin: config.evMin,
      HardwareCameraArg.evMax: config.evMax,
      HardwareCameraArg.evStops: config.evValue,
      HardwareCameraArg.filmStockNames: config.filmStockNames,
      HardwareCameraArg.filmStockIndex: config.filmStockIndex,
    };

const MethodChannel _hardwareCameraMethodsChannel = MethodChannel(
  HardwareCameraChannelName.methods,
);

/// Cancels an in-flight shutter half-press AF/AE lock on native mobile cameras
/// when a touch-down is aborted (`onPointerCancel` / drag-off) without capture.
Future<bool> invokeCancelShutterHalfPress({
  MethodChannel channel = _hardwareCameraMethodsChannel,
}) async {
  if (kIsWeb) {
    return false;
  }
  try {
    final cancelled = await channel.invokeMethod<bool>(
      HardwareCameraMethod.cancelShutterHalfPress.wire,
    );
    return cancelled ?? false;
  } on MissingPluginException catch (err) {
    debugPrint(
      'HardwareCameraChannel: cancelShutterHalfPress unimplemented on host: $err',
    );
    return false;
  } on PlatformException catch (err) {
    debugPrint(
      'HardwareCameraChannel: cancelShutterHalfPress failed (${err.code}): ${err.message}',
    );
    return false;
  }
}

const double _minValidVideoLatitudeDeg = -90.0;
const double _maxValidVideoLatitudeDeg = 90.0;
const double _minValidVideoLongitudeDeg = -180.0;
const double _maxValidVideoLongitudeDeg = 180.0;
const int _iso6709LatitudeIntDigits = 2;
const int _iso6709LongitudeIntDigits = 3;
const int _iso6709AltitudeMinIntDigits = 1;
const int _iso6709CoordFractionDigits = 4;
const int _iso6709AltitudeFractionDigits = 1;

/// Returns `true` when [latitudeDeg] and [longitudeDeg] are finite WGS-84 coordinates.
bool isValidVideoGpsCoordinate(double latitudeDeg, double longitudeDeg) =>
    latitudeDeg.isFinite &&
    longitudeDeg.isFinite &&
    latitudeDeg >= _minValidVideoLatitudeDeg &&
    latitudeDeg <= _maxValidVideoLatitudeDeg &&
    longitudeDeg >= _minValidVideoLongitudeDeg &&
    longitudeDeg <= _maxValidVideoLongitudeDeg;

String _formatIso6709Component(
  double value, {
  required int integerDigits,
  required int fractionDigits,
}) {
  final fixed = value.abs().toStringAsFixed(fractionDigits);
  final dotIdx = fixed.indexOf('.');
  final intPart = (dotIdx >= 0 ? fixed.substring(0, dotIdx) : fixed)
      .padLeft(integerDigits, '0');
  final fracPart = dotIdx >= 0 ? fixed.substring(dotIdx) : '';
  final isNonZeroNeg = value.isNegative && double.parse(fixed) > 0.0;
  return '${isNonZeroNeg ? '-' : '+'}$intPart$fracPart';
}

/// Formats finite in-range [gps] coordinates as an ISO-6709 QuickTime/MP4
/// location tag (`+DD.DDDD+DDD.DDDD/` or `+DD.DDDD+DDD.DDDD+AAA.A/`), or `null`.
String? formatIso6709VideoLocation(GpsCoordinates? gps) {
  if (gps == null ||
      !isValidVideoGpsCoordinate(gps.latitudeDeg, gps.longitudeDeg)) {
    return null;
  }
  final lat = _formatIso6709Component(
    gps.latitudeDeg,
    integerDigits: _iso6709LatitudeIntDigits,
    fractionDigits: _iso6709CoordFractionDigits,
  );
  final lon = _formatIso6709Component(
    gps.longitudeDeg,
    integerDigits: _iso6709LongitudeIntDigits,
    fractionDigits: _iso6709CoordFractionDigits,
  );
  final alt = gps.altitudeM;
  if (alt != null && alt.isFinite) {
    final altTag = _formatIso6709Component(
      alt,
      integerDigits: _iso6709AltitudeMinIntDigits,
      fractionDigits: _iso6709AltitudeFractionDigits,
    );
    return '$lat$lon$altTag/';
  }
  return '$lat$lon/';
}

/// Builds the argument map for [HardwareCameraMethod.startVideoRecording] (`S7` & `S7b`).
///
/// Only includes [HardwareCameraArg.exposureTimeNs] when an explicit shutter
/// duration is locked (manual exposure or locked Pro Video shutter angle), so
/// Auto shutter mode never forces a hardcoded `1/60s` override over native AE.
Map<String, Object?> encodeStartVideoRecording(VideoRecordingRequest request) {
  final lockedExposureNs = request.lockedExposureTimeNs;
  final gps = request.gps;
  final hasValidGps = gps != null &&
      isValidVideoGpsCoordinate(gps.latitudeDeg, gps.longitudeDeg);
  final validAltitude =
      (hasValidGps && gps.altitudeM != null && gps.altitudeM!.isFinite)
          ? gps.altitudeM
          : null;
  return <String, Object?>{
    HardwareCameraArg.width: request.width,
    HardwareCameraArg.height: request.height,
    HardwareCameraArg.fps: request.fpsValue,
    HardwareCameraArg.orientationDegrees: request.orientationDegrees,
    HardwareCameraArg.record10BitLog: request.record10BitLog,
    HardwareCameraArg.logSource: request.logSource.wire,
    HardwareCameraArg.recipeJson: request.recipeJson,
    HardwareCameraArg.enableAudio: request.enableAudio,
    if (lockedExposureNs != null)
      HardwareCameraArg.exposureTimeNs: lockedExposureNs,
    if (request.lock180ShutterAngle)
      HardwareCameraArg.lock180ShutterAngle: true,
    if (request.outputDirectory case final String directory)
      HardwareCameraArg.outputDirectory: directory,
    if (request.flashMode != FlashMode.off)
      HardwareCameraArg.flashMode: request.flashMode.wire,
    if (request.stabilizationMode case final VideoStabilizationMode mode)
      HardwareCameraArg.videoStabilizationMode: mode.name,
    if (request.audioInputMode != ProAudioInputMode.standard)
      HardwareCameraArg.audioInputMode: request.audioInputMode.name,
    if (hasValidGps) ...<String, Object?>{
      HardwareCameraArg.gpsLatitude: gps.latitudeDeg,
      HardwareCameraArg.gpsLongitude: gps.longitudeDeg,
      if (validAltitude != null) HardwareCameraArg.gpsAltitude: validAltitude,
    },
  };
}

/// Builds the argument map for [HardwareCameraMethod.configureVideoMode]
/// (`S7`, `S7b`): Apple Log video for `width`×`height` at `fps` when
/// [record10BitLog], optional live preview OIS/EIS & shutter-angle controls
/// when in video mode, else the photo configuration.
Map<String, Object?> encodeConfigureVideoMode({
  required bool record10BitLog,
  required int width,
  required int height,
  required int fps,
  VideoStabilizationMode? videoStabilizationMode,
  int? exposureTimeNs,
  bool lock180ShutterAngle = false,
}) =>
    <String, Object?>{
      HardwareCameraArg.record10BitLog: record10BitLog,
      HardwareCameraArg.width: width,
      HardwareCameraArg.height: height,
      HardwareCameraArg.fps: fps,
      if (videoStabilizationMode != null)
        HardwareCameraArg.videoStabilizationMode: videoStabilizationMode.name,
      if (exposureTimeNs != null && exposureTimeNs > 0)
        HardwareCameraArg.exposureTimeNs: exposureTimeNs,
      if (lock180ShutterAngle) HardwareCameraArg.lock180ShutterAngle: true,
    };

/// Builds the argument map for [HardwareCameraMethod.developLogVideoClip] (`S7b`).
Map<String, Object?> encodeDevelopLogVideoClip({
  required String sourceClipPath,
  required String outputClipPath,
  required String recipeJson,
  required HardwareLogSource logSource,
  String? stockId,
}) {
  final cleanStockId = stockId?.trim();
  return <String, Object?>{
    HardwareCameraArg.sourceClipPath: sourceClipPath,
    HardwareCameraArg.outputClipPath: outputClipPath,
    HardwareCameraArg.recipeJson: recipeJson,
    HardwareCameraArg.logSource: logSource.wire,
    if (cleanStockId != null && cleanStockId.isNotEmpty)
      HardwareCameraArg.stockId: cleanStockId,
  };
}

/// Device thermal / camera system pressure severity parsed from native telemetry.
///
/// Wire strings match `FilmicThermalTelemetryMonitor.swift` (`ProcessInfo.ThermalState`
/// and `AVCaptureDevice.SystemPressureState.Level`).
enum ThermalPressureLevel {
  nominal(
    wire: 'nominal',
    severity: 0,
    shortLabel: '',
    tooltip: 'Camera thermal state nominal',
  ),
  fair(
    wire: 'fair',
    severity: 1,
    shortLabel: '',
    tooltip: 'Camera thermal state fair',
  ),
  serious(
    wire: 'serious',
    severity: 2,
    shortLabel: 'WARM',
    tooltip: 'Camera warm — thermal pressure serious',
  ),
  critical(
    wire: 'critical',
    severity: 3,
    shortLabel: 'HOT',
    tooltip: 'Camera hot — thermal pressure critical',
  );

  const ThermalPressureLevel({
    required this.wire,
    required this.severity,
    required this.shortLabel,
    required this.tooltip,
  });

  static const String _shutdownPressureWire = 'shutdown';

  final String wire;
  final int severity;
  final String shortLabel;
  final String tooltip;

  /// True only at `serious` or `critical`, keeping the resting viewfinder calm
  /// and indicator-free at `nominal` and `fair`.
  bool get shouldShowIndicator => switch (this) {
        ThermalPressureLevel.nominal || ThermalPressureLevel.fair => false,
        ThermalPressureLevel.serious || ThermalPressureLevel.critical => true,
      };

  /// Parses a native thermal or camera pressure wire string, or returns `null`
  /// for unrecognized/missing inputs. Maps iOS `shutdown` pressure to [critical].
  static ThermalPressureLevel? tryFromWire(Object? raw) {
    if (raw is! String) {
      return null;
    }
    final normalized = raw.trim().toLowerCase();
    if (normalized == _shutdownPressureWire) {
      return ThermalPressureLevel.critical;
    }
    for (final value in values) {
      if (value.wire == normalized) {
        return value;
      }
    }
    return null;
  }

  /// Returns the higher-severity level between [a] and [b].
  static ThermalPressureLevel maxLevel(
    ThermalPressureLevel a,
    ThermalPressureLevel b,
  ) =>
      a.severity >= b.severity ? a : b;
}

/// Contributing hardware factor reported in `AVCaptureDevice.SystemPressureState.Factors`.
enum ThermalPressureFactor {
  systemTemperature('systemTemperature'),
  peakPower('peakPower'),
  depthModuleTemperature('depthModuleTemperature'),
  cameraTemperature('cameraTemperature');

  const ThermalPressureFactor(this.wire);

  final String wire;

  static ThermalPressureFactor? tryFromWire(Object? raw) {
    if (raw is! String) {
      return null;
    }
    final trimmed = raw.trim();
    for (final value in values) {
      if (value.wire == trimmed) {
        return value;
      }
    }
    return null;
  }
}

/// Immutable thermal & camera system pressure snapshot emitted by native telemetry.
@immutable
final class CameraThermalPressure {
  const CameraThermalPressure({
    this.level = ThermalPressureLevel.nominal,
    this.thermalState = ThermalPressureLevel.nominal,
    this.systemPressureLevel = ThermalPressureLevel.nominal,
    this.factors = const <ThermalPressureFactor>[],
  });

  static const CameraThermalPressure nominal = CameraThermalPressure();

  /// Effective combined pressure level (`max(thermalState, systemPressureLevel)`).
  final ThermalPressureLevel level;
  final ThermalPressureLevel thermalState;
  final ThermalPressureLevel systemPressureLevel;
  final List<ThermalPressureFactor> factors;

  bool get isElevated => level.shouldShowIndicator;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is CameraThermalPressure &&
          level == other.level &&
          thermalState == other.thermalState &&
          systemPressureLevel == other.systemPressureLevel &&
          listEquals(factors, other.factors);

  @override
  int get hashCode => Object.hash(
        level,
        thermalState,
        systemPressureLevel,
        Object.hashAll(factors),
      );

  @override
  String toString() =>
      'CameraThermalPressure(level: ${level.wire}, thermal: ${thermalState.wire}, '
      'pressure: ${systemPressureLevel.wire}, factors: ${factors.map((f) => f.wire).toList()})';
}

/// Parses an iOS `onThermalPressureChanged` or `co.dmnk.filmic.camera/telemetry`
/// payload map into [CameraThermalPressure], or returns `null` when missing/corrupt.
CameraThermalPressure? decodeThermalPressure(Object? raw) {
  if (raw is! Map<Object?, Object?>) {
    return null;
  }
  final parsedThermal =
      ThermalPressureLevel.tryFromWire(raw[HardwareCameraKey.thermalState]);
  final parsedPressure = ThermalPressureLevel.tryFromWire(
    raw[HardwareCameraKey.systemPressureLevel],
  );
  if (parsedThermal == null && parsedPressure == null) {
    return null;
  }
  final thermal = parsedThermal ?? ThermalPressureLevel.nominal;
  final pressure = parsedPressure ?? ThermalPressureLevel.nominal;
  final factors = <ThermalPressureFactor>[];
  final rawFactors = raw[HardwareCameraKey.systemPressureFactors];
  if (rawFactors is List<Object?>) {
    for (final entry in rawFactors) {
      final factor = ThermalPressureFactor.tryFromWire(entry);
      if (factor != null && !factors.contains(factor)) {
        factors.add(factor);
      }
    }
  }
  return CameraThermalPressure(
    level: ThermalPressureLevel.maxLevel(thermal, pressure),
    thermalState: thermal,
    systemPressureLevel: pressure,
    factors: List<ThermalPressureFactor>.unmodifiable(factors),
  );
}

/// Bridges iOS `co.dmnk.filmic.camera/telemetry` EventChannel and
/// `onThermalPressureChanged` control callbacks into one deduplicated typed stream.
final class ThermalPressureChannelHub {
  ThermalPressureChannelHub({
    required bool listenEventChannel,
    EventChannel telemetryChannel =
        const EventChannel(HardwareCameraChannelName.telemetry),
  })  : _listenEventChannel = listenEventChannel,
        _telemetryChannel = telemetryChannel;

  final bool _listenEventChannel;
  final EventChannel _telemetryChannel;
  CameraThermalPressure _latest = CameraThermalPressure.nominal;
  bool _hasEmitted = false;
  StreamSubscription<Object?>? _telemetrySubscription;
  late final StreamController<CameraThermalPressure> _controller =
      StreamController<CameraThermalPressure>.broadcast(
    onListen: _onListen,
    onCancel: _onCancel,
  );

  CameraThermalPressure get latest => _latest;

  Stream<CameraThermalPressure> get stream => _controller.stream;

  /// Handles a `co.dmnk.filmic.camera/control` `onThermalPressureChanged` payload.
  bool handleControlCallback(Object? rawArguments) {
    final decoded = decodeThermalPressure(rawArguments);
    if (decoded == null) {
      debugPrint(
        'ThermalPressureChannelHub: ignoring invalid thermal payload: $rawArguments',
      );
      return false;
    }
    publish(decoded);
    return true;
  }

  /// Publishes [next] if it differs from the last emitted snapshot (deduplicating
  /// simultaneous EventChannel and control-channel notifications).
  void publish(CameraThermalPressure next) {
    if (_controller.isClosed) {
      return;
    }
    if (_hasEmitted && _latest == next) {
      return;
    }
    _latest = next;
    _hasEmitted = true;
    _controller.add(next);
  }

  void _onListen() {
    if (!_listenEventChannel ||
        _telemetrySubscription != null ||
        ServicesBinding.rootIsolateToken == null) {
      return;
    }
    _telemetrySubscription = _telemetryChannel.receiveBroadcastStream().listen(
      (rawEvent) {
        final decoded = decodeThermalPressure(rawEvent);
        if (decoded == null) {
          debugPrint(
            'ThermalPressureChannelHub: ignoring corrupt telemetry event: $rawEvent',
          );
          return;
        }
        publish(decoded);
      },
      onError: (Object error, StackTrace stackTrace) {
        debugPrint(
          'ThermalPressureChannelHub: telemetry stream error: $error\n$stackTrace',
        );
      },
    );
  }

  void _onCancel() {
    final sub = _telemetrySubscription;
    _telemetrySubscription = null;
    if (sub != null) {
      unawaited(sub.cancel());
    }
  }

  void dispose() {
    _onCancel();
    if (!_controller.isClosed) {
      unawaited(_controller.close());
    }
  }
}
