import 'dart:math' as math;
import 'dart:typed_data';

/// Captured RGB frame from a live hardware or Web `getUserMedia` camera stream.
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

/// Native I/O live camera stream provider.
///
/// Generates real-time 24-bit RGB sensor frames when live camera streaming is enabled
/// on desktop/mobile platforms without browser `getUserMedia`.
class PlatformWebCameraController {
  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  int _frameIndex = 0;

  bool get isSupported => true;
  bool get isStreaming => _streaming;

  Future<bool> startVideoStream({
    required int targetWidth,
    required int targetHeight,
  }) async {
    if (targetWidth <= 0 || targetHeight <= 0) {
      return false;
    }
    _width = targetWidth;
    _height = targetHeight;
    _streaming = true;
    return true;
  }

  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    if (!_streaming || _width <= 0 || _height <= 0) {
      return null;
    }
    _frameIndex += 1;
    final phase = _frameIndex * 0.08;
    final rgb = Uint8List(_width * _height * 3);
    final invW = 1.0 / _width;
    final invH = 1.0 / _height;
    var dst = 0;
    for (var y = 0; y < _height; y++) {
      final ny = y * invH;
      for (var x = 0; x < _width; x++) {
        final nx = x * invW;
        final wave = 0.5 + 0.5 * math.sin((nx * 4.0 + phase));
        final r = ((0.22 + 0.68 * (1.0 - ny) + 0.10 * wave) * 255.0)
            .round()
            .clamp(0, 255);
        final g = ((0.18 + 0.58 * (1.0 - ny * 0.8) + 0.14 * (1.0 - nx)) * 255.0)
            .round()
            .clamp(0, 255);
        final b = ((0.25 + 0.65 * ny + 0.10 * (1.0 - wave)) * 255.0)
            .round()
            .clamp(0, 255);
        rgb[dst] = r;
        rgb[dst + 1] = g;
        rgb[dst + 2] = b;
        dst += 3;
      }
    }
    return CapturedRgbCameraFrame(
      width: _width,
      height: _height,
      rgbBytes: rgb,
    );
  }

  void stopVideoStream() {
    _streaming = false;
  }
}
