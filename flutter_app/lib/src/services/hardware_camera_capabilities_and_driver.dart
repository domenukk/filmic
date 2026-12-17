part of 'hardware_camera_models.dart';

/// Container format of a captured negative.
enum NegativeKind {
  dng('dng', '.dng'),
  jpeg('jpeg', '.jpg');

  const NegativeKind(this.wire, this.fileExtension);

  final String wire;
  final String fileExtension;

  static NegativeKind fromWire(String wire) => _parseHardwareWireEnum(
        values: values,
        wireOf: (k) => k.wire,
        wire: wire,
        label: 'negative kind',
      );
}

/// A captured negative (DNG or hardware JPEG) as delivered by the camera stack.
sealed class CapturedNegative {
  const CapturedNegative({required this.kind});

  final NegativeKind kind;
}

/// Negative written by native code into the app capture cache.
final class FileNegative extends CapturedNegative {
  const FileNegative({required this.path, required super.kind});

  /// Absolute path inside the app capture cache.
  final String path;
}

/// Negative held in memory; only produced on the web, where there is no file system.
final class InMemoryNegative extends CapturedNegative {
  const InMemoryNegative({required this.bytes, required super.kind});

  final Uint8List bytes;
}

/// Platform-channel wire encoding and decoding for Rust [GravitySource].
extension GravitySourceWireX on GravitySource {
  static const String _gravityWire = 'gravity';
  static const String _accelerometerWire = 'accelerometer';
  static const String _fixedWire = 'fixed';

  String get wire => switch (this) {
        GravitySource.gravity => _gravityWire,
        GravitySource.accelerometer => _accelerometerWire,
        GravitySource.fixed => _fixedWire,
      };

  static GravitySource parseGravitySourceWire(String wire) =>
      _parseHardwareWireEnum(
        values: GravitySource.values,
        wireOf: (s) => s.wire,
        wire: wire,
        label: 'gravity source',
      );
}

/// Probed capabilities of the active device camera sensor and lens.
class HardwareCameraCapabilities {
  const HardwareCameraCapabilities({
    required this.hasCameraHardware,
    required this.supportsRawSensor,
    required this.deviceMake,
    required this.deviceModel,
    required this.cfaPattern,
    this.sensorWidth = 0,
    this.sensorHeight = 0,
    required this.lensFacing,
    required this.sensorOrientation,
    required this.rawResolutionMode,
    this.maxSensorWidth = 0,
    this.maxSensorHeight = 0,
    this.cameraId,
    this.activePhysicalCameraId,
    this.apertureFNumber,
    this.fallbackReason,
    this.physicalCameras = const <PhysicalCameraSpec>[],
    this.supportsFocusRegions = false,
    this.supportsExposureRegions = false,
    this.supportsAeLock = false,
    this.supportsAfLock = false,
    this.supportsManualFocus = false,
    this.supportsFaceDetection = false,
    this.focusDistanceCalibration = FocusScaleCalibration.uncalibrated,
    this.minFocusDistanceDiopters = 0.0,
    this.exposureCompensationRangeStops = ExposureCompensationRange.zero,
    this.exposureTimeRangeNs = ExposureTimeRange.zero,
    this.isoRange = IsoRange.zero,
    this.supportedLogSource = HardwareLogSource.none,
    this.supports10BitHdrEncode = false,
    this.supportsVariableAperture = false,
    this.supportsFlash = false,
    this.supportsTorch = false,
    this.supportsVariableTorchStrength = false,
    this.supportsCameraFlip,
    this.supportsCameraSwitchWhileRecording = false,
    this.supportsStillCaptureWhileRecording = false,
    this.maxVideoFps = 0,
    this.supportsOpticalStabilization = false,
    this.supportsVideoStabilization = false,
    this.cameraPermissionDenied = false,
  });

  const HardwareCameraCapabilities.noHardware({
    String reason = 'No physical camera hardware detected',
    bool permissionDenied = false,
  })  : hasCameraHardware = false,
        cameraPermissionDenied = permissionDenied,
        supportsRawSensor = false,
        deviceMake = 'None',
        deviceModel = 'Headless / Calibration',
        cfaPattern = noCfaPattern,
        sensorWidth = 0,
        sensorHeight = 0,
        maxSensorWidth = 0,
        maxSensorHeight = 0,
        lensFacing = CameraLensFacing.back,
        sensorOrientation = SensorMountOrientation.deg0,
        rawResolutionMode = RawResolutionMode.none,
        cameraId = null,
        activePhysicalCameraId = null,
        apertureFNumber = null,
        fallbackReason = reason,
        physicalCameras = const <PhysicalCameraSpec>[],
        supportsFocusRegions = false,
        supportsExposureRegions = false,
        supportsAeLock = false,
        supportsAfLock = false,
        supportsManualFocus = false,
        supportsFaceDetection = false,
        focusDistanceCalibration = FocusScaleCalibration.uncalibrated,
        minFocusDistanceDiopters = 0.0,
        exposureCompensationRangeStops = ExposureCompensationRange.zero,
        exposureTimeRangeNs = ExposureTimeRange.zero,
        isoRange = IsoRange.zero,
        supportedLogSource = HardwareLogSource.none,
        supports10BitHdrEncode = false,
        supportsVariableAperture = false,
        supportsFlash = false,
        supportsTorch = false,
        supportsVariableTorchStrength = false,
        supportsCameraFlip = false,
        supportsCameraSwitchWhileRecording = false,
        supportsStillCaptureWhileRecording = false,
        maxVideoFps = 0,
        supportsOpticalStabilization = false,
        supportsVideoStabilization = false;

  /// `cfaPattern` of cameras without a Bayer RAW stream.
  static const String noCfaPattern = 'NONE';

  final bool hasCameraHardware;
  final bool supportsRawSensor;
  final String deviceMake;
  final String deviceModel;
  final String cfaPattern;

  /// Width of the standard (binned) negative (largest standard RAW, else largest JPEG).
  final int sensorWidth;

  /// Height of the standard (binned) negative (largest standard RAW, else largest JPEG).
  final int sensorHeight;

  /// Width of the optional maximum-resolution (unbinned) negative when supported (`0` otherwise).
  final int maxSensorWidth;

  /// Height of the optional maximum-resolution (unbinned) negative when supported (`0` otherwise).
  final int maxSensorHeight;

  /// True when the active sensor exposes an optional higher-resolution capture stream
  /// (`SCALER_STREAM_CONFIGURATION_MAP_MAXIMUM_RESOLUTION` on Android API 31+ /
  /// `supportedMaxPhotoDimensions` on iOS 16+) above the standard binned stream.
  bool get supportsMaxResolutionCapture =>
      maxSensorWidth > 0 &&
      maxSensorHeight > 0 &&
      maxSensorWidth * maxSensorHeight > sensorWidth * sensorHeight;

  final CameraLensFacing lensFacing;
  final SensorMountOrientation sensorOrientation;
  final RawResolutionMode rawResolutionMode;
  final String? cameraId;
  final String? activePhysicalCameraId;
  final double? apertureFNumber;
  final String? fallbackReason;
  final List<PhysicalCameraSpec> physicalCameras;
  final bool supportsFocusRegions;
  final bool supportsExposureRegions;
  final bool supportsAeLock;
  final bool supportsAfLock;
  final bool supportsManualFocus;
  final bool supportsFaceDetection;
  final FocusScaleCalibration focusDistanceCalibration;
  final double minFocusDistanceDiopters;
  final ExposureCompensationRange exposureCompensationRangeStops;
  final ExposureTimeRange exposureTimeRangeNs;
  final IsoRange isoRange;
  final HardwareLogSource supportedLogSource;
  final bool supports10BitHdrEncode;
  final bool supportsVariableAperture;

  /// True when the active camera unit has a still-photo flash strobe (`Off`/`Auto`/`On`).
  final bool supportsFlash;

  /// True when the active camera unit exposes a continuous LED torch (`Torch` & AF-assist light).
  final bool supportsTorch;

  /// True when the active camera unit can dim its LED torch to fractional levels (e.g. `20%` AF-assist).
  final bool supportsVariableTorchStrength;

  /// Whether an alternate facing/camera device exists to flip to (reported by
  /// the platform plugin; `null` when unspecified so callers fall back to
  /// [physicalCameras]).
  final bool? supportsCameraFlip;

  /// Effective flip-camera availability. Stays `true` on single-lens selfie
  /// cameras when an alternate rear camera exists.
  bool get canFlipCamera =>
      supportsCameraFlip ??
      (physicalCameras.isEmpty || physicalCameras.length >= 2);

  /// The native stack can switch to another camera while a video recording keeps
  /// running into the same file (reported by the platform plugin).
  final bool supportsCameraSwitchWhileRecording;

  /// The native stack can deliver a still photo while a video recording runs.
  final bool supportsStillCaptureWhileRecording;

  /// Maximum supported video capture frame rate (`0` when unspecified by platform).
  final int maxVideoFps;

  /// True when the active lens advertises hardware optical image stabilization (OIS).
  final bool supportsOpticalStabilization;

  /// True when the active lens advertises electronic video stabilization (EIS).
  final bool supportsVideoStabilization;

  /// The camera exists but the user has not granted access to it (denied in the
  /// system prompt or turned off in Settings), so only Settings can fix it.
  final bool cameraPermissionDenied;

  HardwareCameraCapabilities copyWith({
    CameraLensFacing? lensFacing,
    String? cameraId,
    String? activePhysicalCameraId,
    double? apertureFNumber,
    bool? supportsVariableAperture,
    bool? supportsCameraFlip,
    bool? supportsCameraSwitchWhileRecording,
    bool? supportsStillCaptureWhileRecording,
    bool? supportsFlash,
    bool? supportsTorch,
    bool? supportsVariableTorchStrength,
  }) {
    return HardwareCameraCapabilities(
      hasCameraHardware: hasCameraHardware,
      supportsRawSensor: supportsRawSensor,
      deviceMake: deviceMake,
      deviceModel: deviceModel,
      cfaPattern: cfaPattern,
      sensorWidth: sensorWidth,
      sensorHeight: sensorHeight,
      maxSensorWidth: maxSensorWidth,
      maxSensorHeight: maxSensorHeight,
      lensFacing: lensFacing ?? this.lensFacing,
      sensorOrientation: sensorOrientation,
      rawResolutionMode: rawResolutionMode,
      cameraId: cameraId ?? this.cameraId,
      activePhysicalCameraId:
          activePhysicalCameraId ?? this.activePhysicalCameraId,
      apertureFNumber: apertureFNumber ?? this.apertureFNumber,
      fallbackReason: fallbackReason,
      physicalCameras: physicalCameras,
      supportsFocusRegions: supportsFocusRegions,
      supportsExposureRegions: supportsExposureRegions,
      supportsAeLock: supportsAeLock,
      supportsAfLock: supportsAfLock,
      supportsManualFocus: supportsManualFocus,
      supportsVariableAperture:
          supportsVariableAperture ?? this.supportsVariableAperture,
      supportsFlash: supportsFlash ?? this.supportsFlash,
      supportsTorch: supportsTorch ?? this.supportsTorch,
      supportsVariableTorchStrength:
          supportsVariableTorchStrength ?? this.supportsVariableTorchStrength,
      focusDistanceCalibration: focusDistanceCalibration,
      minFocusDistanceDiopters: minFocusDistanceDiopters,
      exposureCompensationRangeStops: exposureCompensationRangeStops,
      exposureTimeRangeNs: exposureTimeRangeNs,
      isoRange: isoRange,
      supportedLogSource: supportedLogSource,
      supports10BitHdrEncode: supports10BitHdrEncode,
      supportsFaceDetection: supportsFaceDetection,
      supportsCameraFlip: supportsCameraFlip ?? this.supportsCameraFlip,
      supportsCameraSwitchWhileRecording: supportsCameraSwitchWhileRecording ??
          this.supportsCameraSwitchWhileRecording,
      supportsStillCaptureWhileRecording: supportsStillCaptureWhileRecording ??
          this.supportsStillCaptureWhileRecording,
      maxVideoFps: maxVideoFps,
      supportsOpticalStabilization: supportsOpticalStabilization,
      supportsVideoStabilization: supportsVideoStabilization,
      cameraPermissionDenied: cameraPermissionDenied,
    );
  }
}

/// Parameters of one shutter release sent to the camera stack.
final class HardwareCaptureRequest {
  const HardwareCaptureRequest({
    required this.mode,
    required this.iso,
    required this.shutterSpeedS,
    required this.tiffOrientation,
    this.cropFactor = 1.0,
    this.preferMaxResolution = false,
    this.enforceBoundedExposure = false,
    this.flashMode = FlashMode.off,
  });

  final CaptureMode mode;
  final int iso;
  final double shutterSpeedS;

  /// Orientation tag for DNG negatives (JPEG negatives stay sensor-native, EXIF 1).
  final TiffOrientation tiffOrientation;

  /// Active lens zoom crop factor (`>= 1.0`) for platforms that capture from `<video>` (Web).
  final double cropFactor;

  /// Requests full / maximum sensor resolution (`SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION` /
  /// `maxPhotoDimensions`) when the active lens supports an unbinned stream.
  final bool preferMaxResolution;

  /// When `true` while Auto-Exposure is active, instructs the native camera stack to enforce
  /// the bounded `(shutterSpeedS, iso)` solved by Rust's `AutoExposureLimits` solver.
  final bool enforceBoundedExposure;

  /// Hardware flash / continuous torch setting requested for this capture (default [FlashMode.off]).
  final FlashMode flashMode;
}

/// Still photo or burst returned by the device camera stack.
///
/// Every negative is a file in the app capture cache ([FileNegative]); only
/// the web delivers [InMemoryNegative]s.
class HardwareCameraPhotoPayload {
  const HardwareCameraPhotoPayload({
    required this.tier,
    required this.width,
    required this.height,
    required this.deviceMake,
    required this.deviceModel,
    required this.negatives,
    required this.sensorOrientation,
    required this.lensFacing,
    this.cameraId,
    this.activePhysicalCameraId,
    this.apertureFNumber,
    this.fallbackReason,
    this.exposureLatencyMs = 0,
    this.displayRotationDegrees,
  });

  final HardwareCameraCaptureTier tier;
  final int width;
  final int height;
  final String deviceMake;
  final String deviceModel;

  /// One negative for single shots, one DNG per frame for bursts/brackets.
  final List<CapturedNegative> negatives;
  final SensorMountOrientation sensorOrientation;
  final CameraLensFacing lensFacing;

  /// Logical or physical camera module ID that captured the negative(s), if reported by the native HAL.
  final String? cameraId;

  /// Active constituent physical camera ID on logical multi-camera devices (`B6`, `B7`).
  final String? activePhysicalCameraId;

  /// Actual lens aperture f-number recorded at exposure time (`B6`, `B7`).
  final double? apertureFNumber;
  final String? fallbackReason;

  /// Elapsed time in milliseconds from shutter release to sensor exposure (`S6`).
  final int exposureLatencyMs;

  /// Active Android `Surface.ROTATION_*` display rotation in degrees (`0`, `90`,
  /// `180`, `270`) when captured on a rotating activity (tablets / unfolded foldables).
  final int? displayRotationDegrees;

  int get sensorOrientationDegrees => sensorOrientation.degrees;
}

/// Alias for a captured photo or burst batch (`S6`).
typedef CapturedPhotoBatch = HardwareCameraPhotoPayload;

/// Wire action names emitted by physical hardware camera controls:
/// Volume Up/Down shutter buttons, dedicated Camera/Focus hardware keys, and
/// iOS 17.2+ / iOS 18.0+ `AVCaptureEventInteraction` & `AVCaptureSessionControls`
/// (iPhone Camera Control / Photo button).
enum HardwareShutterAction {
  /// Full shutter release (Volume Up/Down, Camera key, or iOS Camera Control click).
  triggerShutter('triggerShutter'),

  /// Half-press focus/exposure lock (`KEYCODE_FOCUS` or iOS `AVCaptureEventPhase.began`).
  halfPressFocus('halfPressFocus'),

  /// Aborted half-press release (`KEYCODE_FOCUS` `ACTION_UP` or cancelled Camera Control half-press).
  cancelHalfPress('cancelHalfPress'),

  /// Zoom change from the iOS 18 Camera Control slider, relative to the main
  /// camera (`1.0` = main lens, `0.5` = ultra-wide, `5.0` = 5× telephoto).
  zoomChanged('zoomChanged'),

  /// Continuous EV exposure bias change from iOS 18 Camera Control slider.
  exposureBiasChanged('exposureBiasChanged'),

  /// Film stock picked on the iOS 18 Camera Control film picker; the value is
  /// the index into [CameraControlsConfig.filmStockNames].
  filmStockSelected('filmStockSelected');

  const HardwareShutterAction(this.wire);

  final String wire;

  static HardwareShutterAction? fromWire(String? wire) {
    if (wire == null) {
      return null;
    }
    for (final value in values) {
      if (value.wire == wire) {
        return value;
      }
    }
    return null;
  }
}

/// Strongly typed hardware shutter or Camera Control event received from the
/// native Android / iOS camera plugin over `co.dmnk.filmic.camera/control`.
final class HardwareShutterEvent {
  const HardwareShutterEvent({
    required this.action,
    this.value,
  });

  final HardwareShutterAction action;

  /// Optional control value (main-camera-relative zoom for
  /// [HardwareShutterAction.zoomChanged], `evStops` for
  /// [HardwareShutterAction.exposureBiasChanged], stock index for
  /// [HardwareShutterAction.filmStockSelected]).
  final double? value;
}

/// Layout and current values of the iOS 18+ Camera Control overlay (zoom
/// slider, exposure slider and film stock picker), mirrored to the native
/// plugin whenever they change.
final class CameraControlsConfig {
  const CameraControlsConfig({
    required this.zoomMin,
    required this.zoomMax,
    required this.zoomStops,
    required this.zoomValue,
    required this.evMin,
    required this.evMax,
    required this.evValue,
    required this.filmStockNames,
    required this.filmStockIndex,
  });

  /// Widest and longest reachable zoom, relative to the main camera (`1.0`).
  final double zoomMin;
  final double zoomMax;

  /// Native lens stops relative to the main camera (slider detents).
  final List<double> zoomStops;
  final double zoomValue;
  final double evMin;
  final double evMax;
  final double evValue;
  final List<String> filmStockNames;
  final int filmStockIndex;

  static bool _sameItems<T>(List<T> a, List<T> b) {
    if (a.length != b.length) {
      return false;
    }
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) {
        return false;
      }
    }
    return true;
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is CameraControlsConfig &&
          zoomMin == other.zoomMin &&
          zoomMax == other.zoomMax &&
          zoomValue == other.zoomValue &&
          evMin == other.evMin &&
          evMax == other.evMax &&
          evValue == other.evValue &&
          filmStockIndex == other.filmStockIndex &&
          _sameItems(zoomStops, other.zoomStops) &&
          _sameItems(filmStockNames, other.filmStockNames);

  @override
  int get hashCode => Object.hash(
        zoomMin,
        zoomMax,
        zoomValue,
        evMin,
        evMax,
        evValue,
        filmStockIndex,
        Object.hashAll(zoomStops),
        Object.hashAll(filmStockNames),
      );
}

/// Injectable driver interface for native/web hardware cameras (and deterministic tests).
abstract class HardwareCameraDriver {
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  });

  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  });

  CapturedRgbCameraFrame? grabCurrentRgbFrame();

  /// Live preview frames; poll failures arrive as [PreviewFramePollException] error events.
  Stream<CapturedRgbCameraFrame> previewFrames();

  /// Device gravity; sensor failures arrive as [GravitySensorException] error events.
  Stream<GravityVector> gravityVectors();

  /// Captures a still; `null` means no camera stack is available.
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  );

  void stopLiveStream();
}

/// Extended driver contract for native texture preview (`S1`) and ZSL half-press (`S6`).
abstract class ZslTextureCameraDriver implements HardwareCameraDriver {
  int? get previewTextureId;

  PreviewRenderMode get previewRenderMode;

  Future<bool> prepareShutterHalfPress();

  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  );
}
