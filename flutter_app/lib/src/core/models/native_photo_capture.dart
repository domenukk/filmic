import 'dart:typed_data';

import '../../rust/api/framing_and_limits.dart'
    show applySoftwareManualExposure;
import '../../rust/recipe.dart';

/// Uncompressed or raw still capture bundle delivered from native camera hardware.
class NativePhotoCapture {
  const NativePhotoCapture({
    required this.bytes,
    required this.width,
    required this.height,
    required this.isRaw,
  });

  final Uint8List bytes;
  final int width;
  final int height;
  final bool isRaw;
}

/// Software manual exposure & high-ISO grain compensation executed in Rust (`filmic_engine`)
/// for camera hardware that lacks native shutter-speed or ISO control on one or both axes.
abstract final class SoftwareManualExposureFallback {
  static FilmRecipe apply({
    required FilmRecipe target,
    required bool hwHandlesShutter,
    required bool hwHandlesIso,
    required int nativeStockIso,
    required double shutterSpeedS,
  }) =>
      applySoftwareManualExposure(
        target: target,
        hwHandlesShutter: hwHandlesShutter,
        hwHandlesIso: hwHandlesIso,
        nativeStockIso: nativeStockIso < 0 ? 0 : nativeStockIso,
        shutterSpeedS: shutterSpeedS,
      );
}
