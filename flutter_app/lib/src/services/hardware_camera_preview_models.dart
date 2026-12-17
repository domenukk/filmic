import 'dart:typed_data';

import '../rust/capture/af_tracking.dart';
import 'hardware_camera_errors.dart';

/// Preview poll period for fallback frame streams without a native texture.
const Duration livePreviewPollInterval = Duration(milliseconds: 10);

/// HTML element view identifier for the WebGPU-graded `<canvas>` viewfinder (`S1`).
const String filmicWebgpuPreviewCanvasElementId =
    'filmic-webgpu-preview-canvas';

T parseHardwareWireEnum<T extends Enum>({
  required List<T> values,
  required String Function(T) wireOf,
  required String wire,
  required String label,
}) {
  for (final candidate in values) {
    if (wireOf(candidate) == wire) {
      return candidate;
    }
  }
  throw HardwareCameraProtocolException('unknown $label "$wire"');
}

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

  static PreviewRenderMode fromWire(String wire) => parseHardwareWireEnum(
        values: values,
        wireOf: (m) => m.wire,
        wire: wire,
        label: 'preview render mode',
      );
}

/// Active viewfinder registration returned by `startLiveStream` (`S1`).
final class LiveStreamState {
  const LiveStreamState({
    required this.started,
    required this.previewRenderMode,
    this.previewTextureId,
    this.previewTextureWidth,
    this.previewTextureHeight,
    this.htmlViewElementId,
  });

  static const LiveStreamState stopped = LiveStreamState(
    started: false,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  final bool started;
  final PreviewRenderMode previewRenderMode;
  final int? previewTextureId;
  final int? previewTextureWidth;
  final int? previewTextureHeight;
  final String? htmlViewElementId;

  bool get hasValidTextureDimensions =>
      previewTextureWidth != null &&
      previewTextureWidth! > 0 &&
      previewTextureHeight != null &&
      previewTextureHeight! > 0;

  bool get usesFlutterTexture =>
      started &&
      previewRenderMode == PreviewRenderMode.flutterTexture &&
      previewTextureId != null;
}

/// Grade inputs for the web GPU viewfinder: `.filmic` recipe JSON plus the active
/// film stock display name (selects its 3D LUT).
final class GpuViewfinderRecipe {
  const GpuViewfinderRecipe({
    required this.recipeJson,
    required this.stockName,
  });

  final String recipeJson;
  final String stockName;

  @override
  bool operator ==(Object other) =>
      other is GpuViewfinderRecipe &&
      other.recipeJson == recipeJson &&
      other.stockName == stockName;

  @override
  int get hashCode => Object.hash(recipeJson, stockName);
}

/// View state of the web GPU viewfinder: selfie mirror, A/B split curtain
/// (`null` = off, `1.0` = fully ungraded), crop zoom, and whether any screen
/// shows it (grading pauses while it is off screen).
final class GpuViewfinderView {
  const GpuViewfinderView({
    required this.mirror,
    required this.splitRatio,
    required this.cropScale,
    required this.onScreen,
  });

  final bool mirror;
  final double? splitRatio;
  final double cropScale;
  final bool onScreen;

  @override
  bool operator ==(Object other) =>
      other is GpuViewfinderView &&
      other.mirror == mirror &&
      other.splitRatio == splitRatio &&
      other.cropScale == cropScale &&
      other.onScreen == onScreen;

  @override
  int get hashCode => Object.hash(mirror, splitRatio, cropScale, onScreen);
}

/// Downscaled frames read back asynchronously from the web GPU viewfinder for
/// scopes, white balance and the rangefinder patch (packed RGB + 24-bit BMP).
final class GpuViewfinderReadback {
  const GpuViewfinderReadback({
    required this.width,
    required this.height,
    required this.gradedRgb,
    required this.ungradedRgb,
    required this.gradedBmp,
    required this.ungradedBmp,
    required this.backendName,
    required this.submitMs,
  });

  final int width;
  final int height;
  final Uint8List gradedRgb;
  final Uint8List ungradedRgb;
  final Uint8List gradedBmp;
  final Uint8List ungradedBmp;

  /// WebGPU adapter label.
  final String backendName;

  /// CPU milliseconds the last frame spent encoding and submitting GPU work.
  final double submitMs;
}

/// Hardware autofocus convergence state reported by Android Camera2 (`CONTROL_AF_STATE`)
/// and Apple AVFoundation (`isAdjustingFocus` / `focusMode`).
enum HardwareAfState {
  inactive('INACTIVE'),
  passiveScan('PASSIVE_SCAN'),
  passiveFocused('PASSIVE_FOCUSED'),
  activeScan('ACTIVE_SCAN'),
  focusedLocked('FOCUSED_LOCKED'),
  notFocusedLocked('NOT_FOCUSED_LOCKED'),
  passiveUnfocused('PASSIVE_UNFOCUSED');

  const HardwareAfState(this.wire);

  final String wire;

  bool get isScanning => this == passiveScan || this == activeScan;

  bool get isFocused => this == passiveFocused || this == focusedLocked;

  bool get isFailedOrUnfocused =>
      this == notFocusedLocked || this == passiveUnfocused;

  static HardwareAfState fromWire(String? wire) {
    if (wire == null || wire.isEmpty) {
      return inactive;
    }
    for (final candidate in values) {
      if (candidate.wire == wire || candidate.name == wire) {
        return candidate;
      }
    }
    return inactive;
  }
}

/// Captured RGB frame from a live hardware camera stream (`YUV_420_888`, V4L2, or Web `getUserMedia`).
/// Compact RGB8 frame captured specifically for rate-limited live QR code scanning
/// (e.g. a `<= 640 px` `HTMLVideoElement` snapshot on Web).
final class QrScanRgbFrame {
  const QrScanRgbFrame({
    required this.rgbBytes,
    required this.width,
    required this.height,
  });

  final Uint8List rgbBytes;
  final int width;
  final int height;
}

class CapturedRgbCameraFrame {
  const CapturedRgbCameraFrame({
    required this.width,
    required this.height,
    required this.rgbBytes,
    this.cropFactor = 1.0,
    this.cameraId,
    this.activePhysicalCameraId,
    this.apertureFNumber,
    this.afSceneChanged = false,
    this.detectedFaces = const <HardwareFaceRect>[],
    this.sensorExposureTimeNs,
    this.sensorIso,
    this.aeExposureTargetOffsetEv,
    this.isAdjustingExposure = false,
    this.sensorExposureShortfallEv = 0.0,
    this.sensorFocusDistanceDiopters,
    this.hardwareAfState = HardwareAfState.inactive,
    this.audioRmsLinear,
    this.audioPeakLinear,
    this.qrDetectionJson,
  });

  final int width;
  final int height;
  final Uint8List rgbBytes;
  final double cropFactor;

  /// Physical or logical camera ID that produced this preview frame, if reported by the native HAL.
  final String? cameraId;

  /// Active constituent physical camera ID on logical multi-camera devices (`B6`, `B7`).
  final String? activePhysicalCameraId;

  /// Live lens aperture f-number reported by the native camera HAL (`B6`, `B7`).
  final double? apertureFNumber;

  /// Optional live microphone RMS amplitude (`0.0..=1.0`) sampled during active recording.
  final double? audioRmsLinear;

  /// Optional live microphone peak amplitude (`0.0..=1.0`) sampled during active recording.
  final double? audioPeakLinear;

  /// Optional JSON-encoded Rust `QrScanDetection` from Android's full-resolution
  /// off-thread Camera2 `Y`-plane QR scanner.
  final String? qrDetectionJson;

  /// True when the native HAL detected a significant AF scene change (`CONTROL_AF_SCENE_CHANGE` / `AVCaptureDeviceSubjectAreaDidChange`).
  final bool afSceneChanged;
  final List<HardwareFaceRect> detectedFaces;

  /// Live sensor exposure duration in nanoseconds reported by the camera HAL (`CaptureResult.SENSOR_EXPOSURE_TIME` / `AVCaptureDevice.exposureDuration`).
  final int? sensorExposureTimeNs;

  /// Live sensor ISO sensitivity reported by the camera HAL (`CaptureResult.SENSOR_SENSITIVITY` / `AVCaptureDevice.iso`).
  final int? sensorIso;

  /// Live Auto-Exposure offset in EV (`AVCaptureDevice.exposureTargetOffset`): negative when the
  /// frame is darker than the requested target + bias (e.g. sensor pegged at max ISO & shutter).
  final double? aeExposureTargetOffsetEv;

  /// True while the hardware Auto-Exposure loop is actively slewing ISO or shutter toward its target.
  final bool isAdjustingExposure;

  /// Stops the sensor falls short of its metered target once auto exposure has
  /// run out of shutter and ISO (`0` while it can still reach the target, and
  /// on platforms that do not report it).
  final double sensorExposureShortfallEv;

  /// Live sensor focus distance in diopters (`1 / meters`) reported by the camera HAL (`CaptureResult.LENS_FOCUS_DISTANCE` / `AVCaptureDevice.lensPosition`).
  final double? sensorFocusDistanceDiopters;

  /// Live autofocus convergence state reported by the camera HAL (`CaptureResult.CONTROL_AF_STATE` / `AVCaptureDevice.isAdjustingFocus`).
  final HardwareAfState hardwareAfState;
}
