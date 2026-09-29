import 'camera_feed_io.dart'
    if (dart.library.js_interop) 'camera_feed_web.dart';

export 'camera_feed_io.dart'
    if (dart.library.js_interop) 'camera_feed_web.dart';

/// Unified cross-platform camera acquisition service.
///
/// Supports:
/// - Browser `navigator.mediaDevices.getUserMedia` live video frame extraction on Web
/// - Native platform camera frames & Rust 16-bit Bayer optical sensor simulation on Android, iOS, and Desktop
class CrossPlatformCameraService {
  CrossPlatformCameraService() : _webController = PlatformWebCameraController();

  final PlatformWebCameraController _webController;

  bool get isWebCameraSupported => _webController.isSupported;
  bool get isLiveCameraStreaming => _webController.isStreaming;

  Future<bool> enableLiveCamera({
    required int width,
    required int height,
  }) =>
      _webController.startVideoStream(
        targetWidth: width,
        targetHeight: height,
      );

  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() =>
      _webController.grabCurrentRgbFrame();

  void disableLiveCamera() => _webController.stopVideoStream();
}
