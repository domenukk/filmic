import 'dart:typed_data';

import '../core/models/camera_enums.dart';
import '../rust/capture/orientation.dart';
import '../rust/capture/transform.dart' as rust_transform;
import 'hardware_camera_errors.dart';
import 'hardware_camera_preview_models.dart';

export '../core/models/exposure_and_frame_settings.dart'
    show AfAssistLightMode, FlashMode;
export '../rust/capture/af_tracking.dart' show HardwareFaceRect;
export '../rust/capture/orientation.dart' show GravitySource, GravityVector;
export 'hardware_camera_errors.dart';
export 'hardware_camera_preview_models.dart';
part 'hardware_camera_capabilities_and_driver.dart';

T _parseHardwareWireEnum<T extends Enum>({
  required List<T> values,
  required String Function(T) wireOf,
  required String wire,
  required String label,
}) =>
    parseHardwareWireEnum(
      values: values,
      wireOf: wireOf,
      wire: wire,
      label: label,
    );

/// Hardware capture pipeline tier executed for a still photo or burst.
enum HardwareCameraCaptureTier {
  /// Full 16-bit sensor `RAW_SENSOR` DNG captured from the device camera HAL (`DngCreator`).
  hardwareRaw16Dng(
    wire: 'hardwareRaw16Dng',
    code: 'HW-RAW16',
    label: '16-Bit Hardware RAW (DNG)',
    isRawSensor: true,
  ),

  /// Multi-frame 16-bit sensor `RAW_SENSOR` burst/bracket captured from the device camera HAL.
  hardwareBayerBurst16(
    wire: 'hardwareBayerBurst16',
    code: 'HW-BURST16',
    label: '16-Bit Hardware RAW Burst',
    isRawSensor: true,
  ),

  /// Hardware JPEG tier used when the phone or selected lens does not support `RAW_SENSOR`.
  hardwareJpegFallback(
    wire: 'hardwareJpegFallback',
    code: 'HW-JPEG',
    label: 'Hardware JPEG Fallback',
    isRawSensor: false,
  );

  const HardwareCameraCaptureTier({
    required this.wire,
    required this.code,
    required this.label,
    required this.isRawSensor,
  });

  /// Value used on the platform channel.
  final String wire;
  final String code;
  final String label;
  final bool isRawSensor;

  /// Parses the platform-channel tier; unknown values are a protocol error.
  static HardwareCameraCaptureTier fromWire(String wire) =>
      _parseHardwareWireEnum(
        values: values,
        wireOf: (t) => t.wire,
        wire: wire,
        label: 'capture tier',
      );
}

/// Which way the active camera points.
enum CameraLensFacing {
  back('back'),
  front('front'),
  external('external');

  const CameraLensFacing(this.wire);

  /// Value used on the platform channel.
  final String wire;

  static CameraLensFacing fromWire(String wire) => _parseHardwareWireEnum(
        values: values,
        wireOf: (f) => f.wire,
        wire: wire,
        label: 'lens facing',
      );
}

/// Clockwise rotation of the sensor's native pixel grid relative to the
/// device's natural orientation (Android `SENSOR_ORIENTATION`).
enum SensorMountOrientation {
  deg0(0),
  deg90(90),
  deg180(180),
  deg270(270);

  const SensorMountOrientation(this.degrees);

  final int degrees;

  static SensorMountOrientation fromDegrees(int degrees) {
    for (final mount in values) {
      if (mount.degrees == degrees) {
        return mount;
      }
    }
    throw HardwareCameraProtocolException(
      'sensor orientation must be 0/90/180/270, got $degrees',
    );
  }
}

/// TIFF/EXIF `Orientation` (`0x0112`) code written into a DNG negative.
///
/// Computed in Rust from gravity + sensor mount + mirroring; native plugins
/// only forward it (`DngCreator.setOrientation`, `kCGImagePropertyOrientation`).
enum TiffOrientation {
  normal(1),
  mirrorHorizontal(2),
  rotate180(3),
  mirrorVertical(4),
  transpose(5),
  rotate90(6),
  transverse(7),
  rotate270(8);

  const TiffOrientation(this.code);

  final int code;

  /// Converts this platform-channel orientation code to the Rust finishing enum.
  rust_transform.TiffOrientation get toRust => switch (this) {
        TiffOrientation.normal => rust_transform.TiffOrientation.topLeft,
        TiffOrientation.mirrorHorizontal =>
          rust_transform.TiffOrientation.topRight,
        TiffOrientation.rotate180 => rust_transform.TiffOrientation.bottomRight,
        TiffOrientation.mirrorVertical =>
          rust_transform.TiffOrientation.bottomLeft,
        TiffOrientation.transpose => rust_transform.TiffOrientation.leftTop,
        TiffOrientation.rotate90 => rust_transform.TiffOrientation.rightTop,
        TiffOrientation.transverse =>
          rust_transform.TiffOrientation.rightBottom,
        TiffOrientation.rotate270 => rust_transform.TiffOrientation.leftBottom,
      };

  /// Converts a Rust [rust_transform.TiffOrientation] into this platform-channel enum.
  static TiffOrientation fromRust(rust_transform.TiffOrientation orientation) =>
      switch (orientation) {
        rust_transform.TiffOrientation.topLeft => TiffOrientation.normal,
        rust_transform.TiffOrientation.topRight =>
          TiffOrientation.mirrorHorizontal,
        rust_transform.TiffOrientation.bottomRight => TiffOrientation.rotate180,
        rust_transform.TiffOrientation.bottomLeft =>
          TiffOrientation.mirrorVertical,
        rust_transform.TiffOrientation.leftTop => TiffOrientation.transpose,
        rust_transform.TiffOrientation.rightTop => TiffOrientation.rotate90,
        rust_transform.TiffOrientation.rightBottom =>
          TiffOrientation.transverse,
        rust_transform.TiffOrientation.leftBottom => TiffOrientation.rotate270,
      };
}

/// Unbinned vs default readout of the RAW stream.
enum RawResolutionMode {
  /// Default (possibly binned) `RAW_SENSOR` readout.
  standard('standard'),

  /// Unbinned quad-Bayer readout (`SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION`, API 31+).
  maximumResolution('maximumResolution'),

  /// The camera has no RAW stream.
  none('none');

  const RawResolutionMode(this.wire);

  final String wire;

  static RawResolutionMode fromWire(String wire) => _parseHardwareWireEnum(
        values: values,
        wireOf: (m) => m.wire,
        wire: wire,
        label: 'RAW resolution',
      );
}

/// Calibration quality of the lens focus distance scale (`S5`).
enum FocusScaleCalibration {
  uncalibrated('uncalibrated'),
  approximate('approximate'),
  calibrated('calibrated');

  const FocusScaleCalibration(this.wire);

  final String wire;

  static FocusScaleCalibration fromWire(String wire) => _parseHardwareWireEnum(
        values: values,
        wireOf: (c) => c.wire,
        wire: wire,
        label: 'focus distance calibration',
      );
}

/// Hardware 10-bit / RAW log video source capability (`S7b`).
///
/// Never derived from 8-bit ISP output.
enum HardwareLogSource {
  none('none'),
  appleLog('appleLog'),
  hlg10('hlg10'),
  filmicLogFromRaw('filmicLogFromRaw');

  const HardwareLogSource(this.wire);

  final String wire;

  static HardwareLogSource fromWire(String wire) => _parseHardwareWireEnum(
        values: values,
        wireOf: (s) => s.wire,
        wire: wire,
        label: 'log source',
      );
}

/// Physical lens specification enumerated from the native camera subsystem (`S3`).
final class PhysicalCameraSpec {
  const PhysicalCameraSpec({
    required this.cameraId,
    required this.lensFacing,
    required this.focalLengthMm,
    required this.sensorWidthMm,
    required this.sensorHeightMm,
    required this.pixelWidth,
    required this.pixelHeight,
    required this.equivalentFocalMm,
    this.apertureFNumber,
    this.minFocusDistanceDiopters,
    this.hasCalibratedFocalLength = true,
  });

  final String cameraId;
  final CameraLensFacing lensFacing;
  final double focalLengthMm;
  final double sensorWidthMm;
  final double sensorHeightMm;
  final int pixelWidth;
  final int pixelHeight;
  final double equivalentFocalMm;

  /// `true` iff [equivalentFocalMm] was genuinely reported by camera hardware (e.g. Android
  /// `LENS_INFO_AVAILABLE_FOCAL_LENGTHS` + `SENSOR_INFO_PHYSICAL_SIZE` or iOS `videoFieldOfView`),
  /// `false` on webcams/browsers/UVC cameras where only relative zoom (`1x`, `2x`) is known.
  final bool hasCalibratedFocalLength;

  /// Maximum aperture as an f-number reported by the hardware
  /// (`LENS_INFO_AVAILABLE_APERTURES` / `AVCaptureDevice.lensAperture`), or
  /// `null` when the platform doesn't report it.
  final double? apertureFNumber;

  /// Closest focus capability in diopters (`LENS_INFO_MINIMUM_FOCUS_DISTANCE` /
  /// `1000 / minimumFocusDistance`, `0.0` on fixed-focus lenses), or `null` when unreported.
  final double? minFocusDistanceDiopters;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is PhysicalCameraSpec &&
          cameraId == other.cameraId &&
          lensFacing == other.lensFacing &&
          focalLengthMm == other.focalLengthMm &&
          sensorWidthMm == other.sensorWidthMm &&
          sensorHeightMm == other.sensorHeightMm &&
          pixelWidth == other.pixelWidth &&
          pixelHeight == other.pixelHeight &&
          equivalentFocalMm == other.equivalentFocalMm &&
          hasCalibratedFocalLength == other.hasCalibratedFocalLength &&
          apertureFNumber == other.apertureFNumber &&
          minFocusDistanceDiopters == other.minFocusDistanceDiopters;

  @override
  int get hashCode => Object.hash(
        cameraId,
        lensFacing,
        focalLengthMm,
        sensorWidthMm,
        sensorHeightMm,
        pixelWidth,
        pixelHeight,
        equivalentFocalMm,
        hasCalibratedFocalLength,
        apertureFNumber,
        minFocusDistanceDiopters,
      );
}

/// Supported exposure compensation range in EV stops (`S5`).
final class ExposureCompensationRange {
  const ExposureCompensationRange({
    required this.minEv,
    required this.maxEv,
    required this.stepEv,
  });

  const ExposureCompensationRange.unsupported()
      : minEv = 0.0,
        maxEv = 0.0,
        stepEv = 0.0;

  static const ExposureCompensationRange zero =
      ExposureCompensationRange.unsupported();

  final double minEv;
  final double maxEv;
  final double stepEv;

  /// True when the active camera exposes a non-empty hardware AE compensation range.
  bool get isSupported => maxEv > minEv;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is ExposureCompensationRange &&
          minEv == other.minEv &&
          maxEv == other.maxEv &&
          stepEv == other.stepEv;

  @override
  int get hashCode => Object.hash(minEv, maxEv, stepEv);
}

/// Supported sensor exposure time range in nanoseconds (`S5`).
final class ExposureTimeRange {
  const ExposureTimeRange({
    required this.minNs,
    required this.maxNs,
  });

  const ExposureTimeRange.unsupported()
      : minNs = 0,
        maxNs = 0;

  static const ExposureTimeRange zero = ExposureTimeRange.unsupported();

  /// Canonical photographic shutter speed stops (in seconds) used across
  /// Calibration Bench and filtered by hardware [minNs]..[maxNs] on device.
  static const List<double> canonicalShutterStopsSeconds = <double>[
    1.0 / 16000.0,
    1.0 / 8000.0,
    1.0 / 4000.0,
    1.0 / 2000.0,
    1.0 / 1000.0,
    1.0 / 500.0,
    1.0 / 250.0,
    1.0 / 125.0,
    1.0 / 60.0,
    1.0 / 30.0,
    1.0 / 15.0,
    1.0 / 8.0,
    1.0 / 4.0,
    1.0 / 2.0,
    1.0,
    2.0,
    4.0,
    8.0,
    15.0,
    30.0,
  ];

  static const List<double> defaultBenchShutterStopsSeconds = <double>[
    1.0 / 8000.0,
    1.0 / 4000.0,
    1.0 / 2000.0,
    1.0 / 1000.0,
    1.0 / 500.0,
    1.0 / 250.0,
    1.0 / 125.0,
    1.0 / 60.0,
    1.0 / 30.0,
    1.0 / 15.0,
    1.0 / 8.0,
    1.0 / 4.0,
    1.0 / 2.0,
    1.0,
  ];

  static const double _nanosPerSecond = 1e9;
  static const double _minShutterSeconds = 1.0 / 32000.0;
  static const double _maxShutterSeconds = 30.0;
  static const double _maxViewfinderDialShutterSeconds = 4.0;
  static const double _lowerStopTolerance = 0.95;
  static const double _upperStopTolerance = 1.05;

  final int minNs;
  final int maxNs;

  bool get isSupported => maxNs > minNs && minNs > 0;

  /// Returns the photographic shutter stops (in seconds) supported by this
  /// sensor's [minNs]..[maxNs] hardware range, or [defaultBenchShutterStopsSeconds]
  /// when no hardware range is reported.
  List<double> get effectiveStopsSeconds {
    if (!isSupported) {
      return defaultBenchShutterStopsSeconds;
    }
    final minS =
        (minNs / _nanosPerSecond).clamp(_minShutterSeconds, _maxShutterSeconds);
    // Cap manual dial stops at 4s unless the sensor max is smaller, so live
    // viewfinder scrubbing remains responsive while respecting device limits.
    final maxS =
        (maxNs / _nanosPerSecond).clamp(minS, _maxViewfinderDialShutterSeconds);
    final filtered = <double>[
      for (final s in canonicalShutterStopsSeconds)
        if (s >= minS * _lowerStopTolerance && s <= maxS * _upperStopTolerance)
          s,
    ];
    return filtered.length >= 2 ? filtered : defaultBenchShutterStopsSeconds;
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is ExposureTimeRange &&
          minNs == other.minNs &&
          maxNs == other.maxNs;

  @override
  int get hashCode => Object.hash(minNs, maxNs);
}

/// Supported sensor ISO sensitivity range (`S5`).
final class IsoRange {
  const IsoRange({
    required this.minIso,
    required this.maxIso,
  });

  const IsoRange.unsupported()
      : minIso = 0,
        maxIso = 0;

  static const IsoRange zero = IsoRange.unsupported();

  /// Engine-level ISO bounds matching Rust `FilmRecipe::sanitize`.
  static const int engineMinIso = 25;
  static const int engineMaxIso = 25600;
  static const int defaultIso = 100;

  static const List<int> canonicalIsoStops = <int>[
    25,
    50,
    64,
    80,
    100,
    160,
    200,
    400,
    800,
    1600,
    3200,
    6400,
    12800,
    25600,
  ];

  static const List<int> defaultBenchIsoStops = <int>[
    25,
    50,
    100,
    160,
    200,
    400,
    800,
    1600,
    3200,
    6400,
    12800,
  ];

  final int minIso;
  final int maxIso;

  bool get isSupported => maxIso > minIso && minIso > 0;

  int get effectiveMinIso => isSupported ? minIso : engineMinIso;
  int get effectiveMaxIso => isSupported ? maxIso : engineMaxIso;

  /// Returns the photographic ISO stops supported by this sensor's [minIso]..[maxIso]
  /// hardware range, or [defaultBenchIsoStops] when no hardware range is reported.
  List<int> get effectiveStops {
    if (!isSupported) {
      return defaultBenchIsoStops;
    }
    final stops = <int>[];
    for (final stop in defaultBenchIsoStops) {
      if (stop >= minIso && stop <= maxIso) {
        stops.add(stop);
      }
    }
    if (stops.isEmpty || stops.first > minIso) {
      stops.insert(0, minIso);
    }
    if (stops.last < maxIso) {
      stops.add(maxIso);
    }
    return stops;
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is IsoRange && minIso == other.minIso && maxIso == other.maxIso;

  @override
  int get hashCode => Object.hash(minIso, maxIso);
}

/// One orientation telemetry sample from the native orientation stream:
/// the physical [gravity] vector paired with an optional OS display rotation
/// (`0`, `90`, `180`, `270` CCW matching Android `Surface.ROTATION_* * 90` and
/// iOS `UIWindowScene.interfaceOrientation`).
class GravityOrientationSample {
  const GravityOrientationSample({
    required this.gravity,
    this.displayRotationDegrees,
  });

  final GravityVector gravity;
  final int? displayRotationDegrees;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is GravityOrientationSample &&
          gravity == other.gravity &&
          displayRotationDegrees == other.displayRotationDegrees;

  @override
  int get hashCode => Object.hash(gravity, displayRotationDegrees);
}
