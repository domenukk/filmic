import 'dart:typed_data';

import '../core/models/camera_enums.dart';
import '../rust/capture/transform.dart' as rust_transform;
import 'hardware_camera_errors.dart';

export 'hardware_camera_errors.dart';

/// Preview poll period (~15 fps) for fallback frame streams without a native texture.
const Duration livePreviewPollInterval = Duration(milliseconds: 66);

/// HTML element view identifier for the WebGPU-graded `<canvas>` viewfinder (`S1`).
const String filmicWebgpuPreviewCanvasElementId =
    'filmic-webgpu-preview-canvas';

/// Viewfinder rendering mode negotiated when starting the live camera stream (`S1`).
enum PreviewRenderMode {
  /// Zero-copy native texture (`TextureRegistry.SurfaceProducer` on Android, `FlutterTexture` on iOS/macOS).
  flutterTexture('flutterTexture'),

  /// Browser `<canvas>` element presented via `HtmlElementView` (`S1`).
  htmlElementCanvas('htmlElementCanvas'),

  /// Host-memory RGB frame stream (desktop V4L2 or headless test harness).
  engineFrameStream('engineFrameStream');

  const PreviewRenderMode(this.wire);

  final String wire;

  static PreviewRenderMode fromWire(String wire) {
    for (final mode in values) {
      if (mode.wire == wire) {
        return mode;
      }
    }
    throw HardwareCameraProtocolException(
      'unknown preview render mode "$wire"',
    );
  }
}

/// Active viewfinder registration returned by `startLiveStream` (`S1`).
final class LiveStreamState {
  const LiveStreamState({
    required this.started,
    required this.previewRenderMode,
    this.previewTextureId,
    this.htmlViewElementId,
  });

  static const LiveStreamState stopped = LiveStreamState(
    started: false,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  final bool started;
  final PreviewRenderMode previewRenderMode;
  final int? previewTextureId;
  final String? htmlViewElementId;

  bool get usesFlutterTexture =>
      started &&
      previewRenderMode == PreviewRenderMode.flutterTexture &&
      previewTextureId != null;
}

/// Captured RGB frame from a live hardware camera stream (`YUV_420_888`, V4L2, or Web `getUserMedia`).
class CapturedRgbCameraFrame {
  const CapturedRgbCameraFrame({
    required this.width,
    required this.height,
    required this.rgbBytes,
  });

  final int width;
  final int height;
  final Uint8List rgbBytes;
}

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
  static HardwareCameraCaptureTier fromWire(String wire) {
    for (final tier in values) {
      if (tier.wire == wire) {
        return tier;
      }
    }
    throw HardwareCameraProtocolException('unknown capture tier "$wire"');
  }
}

/// Which way the active camera points.
enum CameraLensFacing {
  back('back'),
  front('front'),
  external('external');

  const CameraLensFacing(this.wire);

  /// Value used on the platform channel.
  final String wire;

  static CameraLensFacing fromWire(String wire) {
    for (final facing in values) {
      if (facing.wire == wire) {
        return facing;
      }
    }
    throw HardwareCameraProtocolException('unknown lens facing "$wire"');
  }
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
        TiffOrientation.rotate180 =>
          rust_transform.TiffOrientation.bottomRight,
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
        rust_transform.TiffOrientation.rightBottom => TiffOrientation.transverse,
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

  static RawResolutionMode fromWire(String wire) {
    for (final mode in values) {
      if (mode.wire == wire) {
        return mode;
      }
    }
    throw HardwareCameraProtocolException('unknown RAW resolution "$wire"');
  }
}

/// Calibration quality of the lens focus distance scale (`S5`).
enum FocusScaleCalibration {
  uncalibrated('uncalibrated'),
  approximate('approximate'),
  calibrated('calibrated');

  const FocusScaleCalibration(this.wire);

  final String wire;

  static FocusScaleCalibration fromWire(String wire) {
    for (final calibration in values) {
      if (calibration.wire == wire) {
        return calibration;
      }
    }
    throw HardwareCameraProtocolException(
      'unknown focus distance calibration "$wire"',
    );
  }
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

  static HardwareLogSource fromWire(String wire) {
    for (final source in values) {
      if (source.wire == wire) {
        return source;
      }
    }
    throw HardwareCameraProtocolException('unknown log source "$wire"');
  }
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
  });

  final String cameraId;
  final CameraLensFacing lensFacing;
  final double focalLengthMm;
  final double sensorWidthMm;
  final double sensorHeightMm;
  final int pixelWidth;
  final int pixelHeight;
  final double equivalentFocalMm;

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
          equivalentFocalMm == other.equivalentFocalMm;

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
      );
}

/// Supported exposure compensation range in EV stops (`S5`).
final class ExposureCompensationRange {
  const ExposureCompensationRange({
    required this.minEv,
    required this.maxEv,
    required this.stepEv,
  });

  static const ExposureCompensationRange zero = ExposureCompensationRange(
    minEv: 0,
    maxEv: 0,
    stepEv: 0,
  );

  final double minEv;
  final double maxEv;
  final double stepEv;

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

  static const ExposureTimeRange zero = ExposureTimeRange(minNs: 0, maxNs: 0);

  final int minNs;
  final int maxNs;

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

  static const IsoRange zero = IsoRange(minIso: 0, maxIso: 0);

  final int minIso;
  final int maxIso;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is IsoRange && minIso == other.minIso && maxIso == other.maxIso;

  @override
  int get hashCode => Object.hash(minIso, maxIso);
}

/// Container format of a captured negative.
enum NegativeKind {
  dng('dng', '.dng'),
  jpeg('jpeg', '.jpg');

  const NegativeKind(this.wire, this.fileExtension);

  final String wire;
  final String fileExtension;

  static NegativeKind fromWire(String wire) {
    for (final kind in values) {
      if (kind.wire == wire) {
        return kind;
      }
    }
    throw HardwareCameraProtocolException('unknown negative kind "$wire"');
  }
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

/// Sensor that produced a [GravityVector].
enum GravitySource {
  /// Fused gravity sensor (Android `TYPE_GRAVITY`, iOS `CMDeviceMotion.gravity`).
  gravity('gravity'),

  /// Raw accelerometer including gravity (no fused sensor available, or web `devicemotion`).
  accelerometer('accelerometer'),

  /// Desktop device with a fixed, upright orientation.
  fixed('fixed');

  const GravitySource(this.wire);

  final String wire;

  static GravitySource fromWire(String wire) {
    for (final source in values) {
      if (source.wire == wire) {
        return source;
      }
    }
    throw HardwareCameraProtocolException('unknown gravity source "$wire"');
  }
}

/// Gravity direction in device axes, in units of standard gravity (g).
///
/// Axes: x → right edge, y → top edge, z → out of the screen (natural device
/// orientation). The vector points toward the ground, so an upright portrait
/// phone reports roughly `(0, -1, 0)` (CoreMotion convention).
final class GravityVector {
  const GravityVector({
    required this.x,
    required this.y,
    required this.z,
    required this.source,
  });

  /// Upright desktop / monitor camera that never rotates.
  static const GravityVector fixedUpright = GravityVector(
    x: 0,
    y: _uprightGravityY,
    z: 0,
    source: GravitySource.fixed,
  );

  static const double _uprightGravityY = -1;

  final double x;
  final double y;
  final double z;
  final GravitySource source;
}

/// Probed capabilities of the active device camera sensor and lens.
class HardwareCameraCapabilities {
  const HardwareCameraCapabilities({
    required this.hasCameraHardware,
    required this.supportsRawSensor,
    required this.deviceMake,
    required this.deviceModel,
    required this.cfaPattern,
    required this.sensorWidth,
    required this.sensorHeight,
    required this.lensFacing,
    required this.sensorOrientation,
    required this.rawResolutionMode,
    this.cameraId,
    this.fallbackReason,
    this.physicalCameras = const <PhysicalCameraSpec>[],
    this.supportsFocusRegions = false,
    this.supportsExposureRegions = false,
    this.supportsAeLock = false,
    this.supportsAfLock = false,
    this.supportsManualFocus = false,
    this.focusDistanceCalibration = FocusScaleCalibration.uncalibrated,
    this.minFocusDistanceDiopters = 0.0,
    this.exposureCompensationRangeStops = ExposureCompensationRange.zero,
    this.exposureTimeRangeNs = ExposureTimeRange.zero,
    this.isoRange = IsoRange.zero,
    this.supportedLogSource = HardwareLogSource.none,
    this.supports10BitHdrEncode = false,
  });

  const HardwareCameraCapabilities.noHardware({
    String reason = 'No physical camera hardware detected',
  })  : hasCameraHardware = false,
        supportsRawSensor = false,
        deviceMake = 'None',
        deviceModel = 'Headless / Calibration',
        cfaPattern = noCfaPattern,
        sensorWidth = 0,
        sensorHeight = 0,
        lensFacing = CameraLensFacing.back,
        sensorOrientation = SensorMountOrientation.deg0,
        rawResolutionMode = RawResolutionMode.none,
        cameraId = null,
        fallbackReason = reason,
        physicalCameras = const <PhysicalCameraSpec>[],
        supportsFocusRegions = false,
        supportsExposureRegions = false,
        supportsAeLock = false,
        supportsAfLock = false,
        supportsManualFocus = false,
        focusDistanceCalibration = FocusScaleCalibration.uncalibrated,
        minFocusDistanceDiopters = 0.0,
        exposureCompensationRangeStops = ExposureCompensationRange.zero,
        exposureTimeRangeNs = ExposureTimeRange.zero,
        isoRange = IsoRange.zero,
        supportedLogSource = HardwareLogSource.none,
        supports10BitHdrEncode = false;

  /// `cfaPattern` of cameras without a Bayer RAW stream.
  static const String noCfaPattern = 'NONE';

  final bool hasCameraHardware;
  final bool supportsRawSensor;
  final String deviceMake;
  final String deviceModel;
  final String cfaPattern;

  /// Width of the full-resolution negative (largest RAW, else largest JPEG).
  final int sensorWidth;

  /// Height of the full-resolution negative (largest RAW, else largest JPEG).
  final int sensorHeight;
  final CameraLensFacing lensFacing;
  final SensorMountOrientation sensorOrientation;
  final RawResolutionMode rawResolutionMode;
  final String? cameraId;
  final String? fallbackReason;
  final List<PhysicalCameraSpec> physicalCameras;
  final bool supportsFocusRegions;
  final bool supportsExposureRegions;
  final bool supportsAeLock;
  final bool supportsAfLock;
  final bool supportsManualFocus;
  final FocusScaleCalibration focusDistanceCalibration;
  final double minFocusDistanceDiopters;
  final ExposureCompensationRange exposureCompensationRangeStops;
  final ExposureTimeRange exposureTimeRangeNs;
  final IsoRange isoRange;
  final HardwareLogSource supportedLogSource;
  final bool supports10BitHdrEncode;
}

/// Parameters of one shutter release sent to the camera stack.
final class HardwareCaptureRequest {
  const HardwareCaptureRequest({
    required this.mode,
    required this.iso,
    required this.shutterSpeedS,
    required this.tiffOrientation,
  });

  final CaptureMode mode;
  final int iso;
  final double shutterSpeedS;

  /// Orientation tag for DNG negatives (JPEG negatives stay sensor-native, EXIF 1).
  final TiffOrientation tiffOrientation;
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
    this.fallbackReason,
    this.exposureLatencyMs = 0,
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
  final String? fallbackReason;

  /// Elapsed time in milliseconds from shutter release to sensor exposure (`S6`).
  final int exposureLatencyMs;

  int get sensorOrientationDegrees => sensorOrientation.degrees;
}

/// Alias for a captured photo or burst batch (`S6`).
typedef CapturedPhotoBatch = HardwareCameraPhotoPayload;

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
