import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../services/hardware_camera_models.dart';

/// Viewfinder overlay displaying a semi-transparent ghost of the previous latent exposure.
///
/// Allows the photographer to accurately frame and align double exposures in real time.
class GhostExposureOverlay extends StatelessWidget {
  const GhostExposureOverlay({
    required this.ghostBytes,
    required this.opacity,
    required this.blendMode,
    required this.frameIndex,
    required this.targetFrames,
    this.isVisible = true,
    this.lensFacing = CameraLensFacing.back,
    this.cropScale = LayoutConstants.unscaledCropFactor,
    super.key,
  });

  /// JPEG preview bytes of the previous latent frame.
  final Uint8List? ghostBytes;

  /// Opacity multiplier (0.10–0.90) for the ghost image.
  final double opacity;

  /// Active multi-exposure blend mode.
  final CompositeBlendMode blendMode;

  /// 1-based index of the ghost frame (e.g. 1).
  final int frameIndex;

  /// Total frames in the composite sequence (e.g. 2).
  final int targetFrames;

  /// Whether the overlay is enabled.
  final bool isVisible;

  /// Active camera lens facing (front selfie camera mirrors the ghost horizontally).
  final CameraLensFacing lensFacing;

  /// Digital prime lens crop factor applied in Crop View.
  final double cropScale;

  static const double _minClampedOpacity = 0.05;
  static const double _maxClampedOpacity = 0.95;

  @override
  Widget build(BuildContext context) {
    if (!isVisible || ghostBytes == null) {
      return const SizedBox.shrink();
    }

    return Semantics(
      label:
          'Ghost exposure frame $frameIndex of $targetFrames (${blendMode.label})',
      child: IgnorePointer(
        child: SizedBox.expand(
          child: Opacity(
            opacity: opacity.clamp(_minClampedOpacity, _maxClampedOpacity),
            child: Transform.flip(
              flipX: lensFacing == CameraLensFacing.front,
              child: Transform.scale(
                scale: cropScale,
                child: Image.memory(
                  ghostBytes!,
                  fit: BoxFit.contain,
                  gaplessPlayback: true,
                  errorBuilder: (context, error, stackTrace) {
                    debugPrint(
                      '[GhostExposureOverlay] Failed to decode ghost frame bytes: $error\n$stackTrace',
                    );
                    return const SizedBox.shrink();
                  },
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
