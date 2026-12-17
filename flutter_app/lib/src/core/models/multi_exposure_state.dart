import 'dart:typed_data';

import 'camera_enums.dart';

/// Single latent exposure frame captured during a multi-exposure session.
class LatentExposureFrame {
  const LatentExposureFrame({
    required this.frameIndex,
    required this.previewJpegBytes,
    required this.exposureTimeSec,
    required this.iso,
    required this.evCompensation,
    required this.capturedAt,
    this.rawNegativePath,
    this.rawNegativeBytes,
  });

  /// 1-based sequential index within the multi-exposure set (e.g. 1 of 2).
  final int frameIndex;

  /// Low-latency JPEG preview bytes used for viewfinder ghosting and Darkroom film strip.
  final Uint8List previewJpegBytes;

  /// Physical file path to the preserved 16-bit DNG RAW frame on disk.
  final String? rawNegativePath;

  /// In-memory 16-bit DNG RAW negative bytes when captured without a file path.
  final Uint8List? rawNegativeBytes;

  /// Shutter speed in seconds when this frame was captured.
  final double exposureTimeSec;

  /// Sensor ISO sensitivity.
  final int iso;

  /// Exposure compensation applied to this frame in EV stops.
  final double evCompensation;

  /// Exact timestamp of exposure capture.
  final DateTime capturedAt;
}

/// Active state and parameters of an ongoing multi-exposure sequence.
class MultiExposureSession {
  const MultiExposureSession({
    this.targetFrames = 2,
    this.latentFrames = const <LatentExposureFrame>[],
    this.blendMode = CompositeBlendMode.additive,
    this.autoEvCompensation = true,
    this.ghostOpacity = defaultGhostOpacity,
    this.showGhostOverlay = true,
  });

  /// Default opacity for viewfinder ghost exposure overlay.
  static const double defaultGhostOpacity = 0.50;

  /// Minimum ghost overlay opacity.
  static const double minGhostOpacity = 0.10;

  /// Maximum ghost overlay opacity.
  static const double maxGhostOpacity = 0.90;

  /// Total number of exposure passes required to complete the composite (typically 2).
  final int targetFrames;

  /// Chronological list of latent frames exposed so far.
  final List<LatentExposureFrame> latentFrames;

  /// Active mathematical blend operator used to composite latent frames.
  final CompositeBlendMode blendMode;

  /// When true, automatically applies 1/N energy attenuation (-log2(N) EV stops) to prevent highlight blowout.
  final bool autoEvCompensation;

  /// Opacity multiplier (0.10–0.90) for the live viewfinder ghost alignment overlay.
  final double ghostOpacity;

  /// Whether the semi-transparent ghost overlay is visible in the live viewfinder.
  final bool showGhostOverlay;

  /// Number of frames currently captured in this session.
  int get currentFrameCount => latentFrames.length;

  /// Whether at least one latent frame is in the camera buffer.
  bool get hasLatentFrames => latentFrames.isNotEmpty;

  /// Returns the most recently captured latent frame for live ghosting.
  LatentExposureFrame? get latestFrame =>
      latentFrames.isEmpty ? null : latentFrames.last;

  /// Creates a copy of this session with the given fields replaced.
  MultiExposureSession copyWith({
    int? targetFrames,
    List<LatentExposureFrame>? latentFrames,
    CompositeBlendMode? blendMode,
    bool? autoEvCompensation,
    double? ghostOpacity,
    bool? showGhostOverlay,
  }) {
    return MultiExposureSession(
      targetFrames: targetFrames ?? this.targetFrames,
      latentFrames: latentFrames ?? this.latentFrames,
      blendMode: blendMode ?? this.blendMode,
      autoEvCompensation: autoEvCompensation ?? this.autoEvCompensation,
      ghostOpacity: ghostOpacity ?? this.ghostOpacity,
      showGhostOverlay: showGhostOverlay ?? this.showGhostOverlay,
    );
  }
}
