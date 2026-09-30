import '../core/models/camera_state.dart' show NativePhotoCapture;
import 'camera_feed_io.dart'
    if (dart.library.js_interop) 'camera_feed_web.dart';

export '../core/models/camera_state.dart' show NativePhotoCapture;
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

  void setFrameCallback(void Function()? onFrame) {
    _webController.onFrameAvailable = onFrame;
  }

  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() =>
      _webController.grabCurrentRgbFrame();

  void disableLiveCamera() => _webController.stopVideoStream();

  Future<bool> setFocusDistance(double distanceM) =>
      _webController.setFocusDistance(distanceM);

  Future<bool> setAutoFocus() => _webController.setAutoFocus();

  Future<bool> setFocusPoint({required double x, required double y}) =>
      _webController.setFocusPoint(x: x, y: y);

  Future<bool> setZoomFactor(double factor) =>
      _webController.setZoomFactor(factor);

  Future<NativePhotoCapture?> captureStillPhoto({bool isRaw = false}) =>
      _webController.captureStillPhoto(isRaw: isRaw);
}
