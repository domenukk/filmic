import 'dart:typed_data';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show AnyhowException;

import '../core/constants/app_constants.dart';
import '../core/models/pro_studio_controls.dart';
import '../rust/api/video.dart' as rust_video;
import '../rust/capture/error.dart' show CaptureError;
import 'gps_location_service.dart';
import 'hardware_camera_models.dart';

int _atLeastOne(int v) => v < 1 ? 1 : v;

/// Standard 180-degree shutter-angle rule (`1 / (2 * fps)`) in Rust (`S7`).
int default180DegreeShutterDenominator(int fps) =>
    rust_video.default180DegreeShutterForFps(fps: _atLeastOne(fps));

/// Candidate video recording resolutions (`S7`).
enum VideoResolutionPreset {
  hd720p(width: 1280, height: 720, label: '720p'),
  fhd1080p(width: 1920, height: 1080, label: '1080p'),
  uhd4k(width: 3840, height: 2160, label: '4K');

  const VideoResolutionPreset({
    required this.width,
    required this.height,
    required this.label,
  });

  final int width;
  final int height;
  final String label;

  int get pixelCount => width * height;

  static VideoResolutionPreset fromDimensions(int width, int height) {
    for (final preset in values) {
      if (preset.width == width && preset.height == height) {
        return preset;
      }
    }
    if (width >= uhd4k.width || height >= uhd4k.height) {
      return uhd4k;
    }
    if (width >= fhd1080p.width || height >= fhd1080p.height) {
      return fhd1080p;
    }
    return hd720p;
  }
}

/// Candidate video frame rates (`S7`, PAL 25p broadcast parity in `S72.3`).
enum VideoFrameRate {
  fps24(24),
  fps25(25),
  fps30(30),
  fps60(60);

  const VideoFrameRate(this.fps);

  final int fps;

  String get label => '${fps}fps';

  /// 180-degree shutter denominator (`2 * fps`: `24 -> 48`, `25 -> 50`, `30 -> 60`, `60 -> 120`) (`S7`).
  int get default180DegreeShutterDenominator => _atLeastOne(fps) * 2;

  /// 180-degree shutter speed in seconds (`1 / (2 * fps)`) (`S7`).
  double get default180DegreeShutterSeconds =>
      1.0 / default180DegreeShutterDenominator;

  /// 180-degree sensor exposure duration in nanoseconds (`S7`).
  int get default180DegreeExposureTimeNs =>
      (AppConstants.nanosecondsPerSecond / default180DegreeShutterDenominator)
          .round();

  /// Frame budget in milliseconds (`1000.0 / fps`).
  double get frameBudgetMs => 1000.0 / fps;

  static VideoFrameRate fromFps(int fps) {
    for (final rate in values) {
      if (rate.fps == fps) {
        return rate;
      }
    }
    if (fps >= fps60.fps) {
      return fps60;
    }
    if (fps >= fps30.fps) {
      return fps30;
    }
    if (fps >= fps25.fps) {
      return fps25;
    }
    return fps24;
  }
}

/// On-device benchmark result for a `(resolution, fps)` mode (`S7`).
final class VideoModeOption {
  const VideoModeOption({
    required this.resolution,
    required this.fps,
    required this.isSustainable,
    required this.measuredFrameMs,
    this.droppedFrames = 0,
  });

  final VideoResolutionPreset resolution;
  final VideoFrameRate fps;
  final bool isSustainable;
  final double measuredFrameMs;
  final int droppedFrames;

  double get frameBudgetMs => fps.frameBudgetMs;

  String get label => '${resolution.label} ${fps.label}';
}

/// Parameters for starting a graded SDR or 10-bit Log video recording (`S7` & `S7b`).
final class VideoRecordingRequest {
  const VideoRecordingRequest({
    this.resolution = VideoResolutionPreset.fhd1080p,
    this.fps = VideoFrameRate.fps24,
    this.orientationDegrees = 0,
    this.record10BitLog = false,
    this.logSource = HardwareLogSource.none,
    this.recipeJson,
    this.enableAudio = true,
    this.gps,
    this.outputDirectory,
    this.flashMode = FlashMode.off,
    this.exposureTimeNsOverride,
    this.lock180ShutterAngle = false,
    this.stabilizationMode,
    this.audioInputMode = ProAudioInputMode.standard,
  });

  final VideoResolutionPreset resolution;
  final VideoFrameRate fps;
  final int orientationDegrees;
  final bool record10BitLog;
  final HardwareLogSource logSource;
  final String? recipeJson;
  final bool enableAudio;
  final GpsCoordinates? gps;

  /// Persistent folder the native recorder writes the clip into; `null` keeps
  /// the platform's capture cache.
  final String? outputDirectory;

  /// Continuous torch mode requested during video recording (default [FlashMode.off]).
  final FlashMode flashMode;

  /// Optional explicit locked exposure duration in nanoseconds (from manual
  /// exposure or a locked Pro Video shutter angle); `null` leaves AE unlocked.
  final int? exposureTimeNsOverride;

  /// Whether the 180-degree cinema shutter-angle rule (`1 / (2 * fps)`) is
  /// explicitly locked for this recording (`false` when shutter angle is Auto).
  final bool lock180ShutterAngle;

  /// Requested optical/electronic video stabilization mode (`null` leaves HAL default).
  final VideoStabilizationMode? stabilizationMode;

  /// Requested microphone signal conditioning mode (`standard` vs `unprocessed`).
  final ProAudioInputMode audioInputMode;

  int get width => resolution.width;
  int get height => resolution.height;
  int get fpsValue => fps.fps;
  int get default180DegreeShutterDenominator =>
      fps.default180DegreeShutterDenominator;
  int get default180DegreeExposureTimeNs => fps.default180DegreeExposureTimeNs;

  /// Explicit locked exposure duration in nanoseconds, or `null` when
  /// auto-exposure is permitted to control shutter speed freely.
  int? get lockedExposureTimeNs {
    final explicit = exposureTimeNsOverride;
    if (explicit != null && explicit > 0) {
      return explicit;
    }
    if (lock180ShutterAngle) {
      return default180DegreeExposureTimeNs;
    }
    return null;
  }

  /// Effective locked exposure duration in nanoseconds, or `null` when unlocked.
  int? get effectiveExposureTimeNs => lockedExposureTimeNs;

  /// Calculates target video bitrate in bits per second based on resolution, framerate, and 10-bit log settings.
  int get targetBitrateBitsPerSec {
    final baseBitrate = switch (resolution) {
      VideoResolutionPreset.hd720p => 6000000,
      VideoResolutionPreset.fhd1080p => 14000000,
      VideoResolutionPreset.uhd4k => 40000000,
    };
    final fpsFactor = fps == VideoFrameRate.fps60 ? 1.4 : 1.0;
    final logBoost = record10BitLog ? 1.25 : 1.0;
    return (baseBitrate * fpsFactor * logBoost).round();
  }
}

/// Completed video clip returned by `stopVideoRecording` or `developLogVideoClip` (`S7` & `S7b`).
final class RecordedVideoClip {
  const RecordedVideoClip({
    required this.videoFilePath,
    required this.posterBmpBytes,
    required this.width,
    required this.height,
    required this.fps,
    required this.durationMs,
    required this.droppedFrames,
    required this.orientationDegrees,
    required this.is10BitLog,
    required this.logSource,
    this.xmpSidecarPath,
    this.mp4ColrBoxBytes,
  });

  final String videoFilePath;
  final String? xmpSidecarPath;
  final Uint8List posterBmpBytes;
  final int width;
  final int height;
  final int fps;
  final int durationMs;
  final int droppedFrames;
  final int orientationDegrees;
  final bool is10BitLog;
  final HardwareLogSource logSource;
  final Uint8List? mp4ColrBoxBytes;

  VideoResolutionPreset get resolutionPreset =>
      VideoResolutionPreset.fromDimensions(width, height);

  VideoFrameRate get frameRatePreset => VideoFrameRate.fromFps(fps);
}

const int _minLogVideoBitDepth = 10;

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) box for 10-bit Log MP4/MOV tracks
/// in Rust (`S7b`, `S67.1`).
///
/// Strictly rejects `bitDepth < 10` or `HardwareLogSource.none` (`S7b`: never derive or encode
/// log in 8-bit).
Uint8List buildMp4ColrBox10Bit(
  HardwareLogSource logSource, {
  int bitDepth = _minLogVideoBitDepth,
}) {
  try {
    return rust_video.build10BitMp4ColrBox(
      source: logSource,
      bitDepth: bitDepth < 0 ? 0 : bitDepth,
    );
  } on CaptureError catch (err) {
    throw StateError(err.detail);
  } on String catch (message) {
    throw StateError(message);
  } on AnyhowException catch (err) {
    throw StateError(err.message);
  }
}

/// Builds an XMP sidecar XML document embedding the active `.filmic` recipe and 10-bit Log
/// transfer metadata alongside a recorded video clip in Rust (`S7b`, `S67.1`).
String buildVideoRecipeXmpSidecar({
  required String recipeJson,
  required HardwareLogSource logSource,
  required int width,
  required int height,
  required int fps,
  required int bitDepth,
  GpsCoordinates? gps,
}) {
  try {
    return rust_video.buildVideoRecipeXmpSidecarXml(
      recipeJson: recipeJson,
      logSource: logSource,
      width: width < 0 ? 0 : width,
      height: height < 0 ? 0 : height,
      fps: fps < 0 ? 0 : fps,
      bitDepth: bitDepth < 0 ? 0 : bitDepth,
      gps: gps,
    );
  } on String catch (message) {
    throw StateError(message);
  } on AnyhowException catch (err) {
    throw StateError(err.message);
  }
}

/// Encodes a compact 24-bit uncompressed BMP poster thumbnail in Rust (`S7`).
Uint8List encodeSolidPosterBmp({
  int width = 16,
  int height = 9,
  int r = 36,
  int g = 32,
  int b = 28,
}) =>
    rust_video.encodeSolidPosterBmpBytes(
      width: _atLeastOne(width),
      height: _atLeastOne(height),
      r: r & 0xFF,
      g: g & 0xFF,
      b: b & 0xFF,
    );

/// Decodes a 24-bit uncompressed BMP poster thumbnail into a 10-bit `ACEScct`
/// AP1 Log RGB frame in Rust (`S13.3`).
///
/// Returns `(Uint16List logFrame10Bit, int width, int height)` or `null` if the buffer is invalid.
({Uint16List logFrame10Bit, int width, int height})? decodeBmpTo10BitLogFrame(
  Uint8List bmpBytes,
) {
  final packed = rust_video.decodeBmpTo10BitLogFramePacked(bmpBytes: bmpBytes);
  if (packed.length <= 2) {
    return null;
  }
  return (
    logFrame10Bit: Uint16List.sublistView(packed, 2),
    width: packed[0],
    height: packed[1],
  );
}

/// Encodes an 8-bit RGB buffer into a 24-bit uncompressed BMP image buffer in Rust (`S13.3`).
Uint8List encodeRgb8ToBmp({
  required Uint8List rgbBytes,
  required int width,
  required int height,
}) =>
    rust_video.encodeRgbToBmpBytes(
      rgbBytes: rgbBytes,
      width: _atLeastOne(width),
      height: _atLeastOne(height),
    );

/// Graded clip written by `developVideoClip` from a recorded negative (`S7` & `S7b`).
final class DevelopedVideoClip {
  const DevelopedVideoClip({
    required this.videoFilePath,
    required this.frames,
    required this.elapsed,
    this.posterBmpBytes,
  });

  /// Path of the graded clip.
  final String videoFilePath;

  /// Number of frames graded.
  final int frames;

  /// Wall-clock time the development took.
  final Duration elapsed;

  /// Optional graded poster BMP thumbnail bytes (`S22.2`).
  final Uint8List? posterBmpBytes;
}

/// Live recording metadata returned by native `startVideoRecording` so Dart can
/// persist a crash-safe WAL (`roll/pending_video_recording.json`) immediately.
final class StartedVideoRecordingInfo {
  const StartedVideoRecordingInfo({
    required this.videoFilePath,
    this.xmpSidecarPath,
    required this.width,
    required this.height,
    required this.fps,
    required this.orientationDegrees,
    required this.is10BitLog,
    required this.logSource,
  });

  final String videoFilePath;
  final String? xmpSidecarPath;
  final int width;
  final int height;
  final int fps;
  final int orientationDegrees;
  final bool is10BitLog;
  final HardwareLogSource logSource;
}

/// Native media inspection outcome for an interrupted video recording on disk.
final class RecoveredVideoClipInspection {
  RecoveredVideoClipInspection({
    required this.valid,
    this.width = 0,
    this.height = 0,
    this.fps = 0,
    this.durationMs = 0,
    this.orientationDegrees = 0,
    Uint8List? posterBmpBytes,
    this.is10BitLog = false,
    this.logSource = HardwareLogSource.none,
  }) : posterBmpBytes = posterBmpBytes ?? Uint8List(0);

  factory RecoveredVideoClipInspection.invalid() =>
      RecoveredVideoClipInspection(valid: false);

  final bool valid;
  final int width;
  final int height;
  final int fps;
  final int durationMs;
  final int orientationDegrees;
  final Uint8List posterBmpBytes;
  final bool is10BitLog;
  final HardwareLogSource logSource;
}
