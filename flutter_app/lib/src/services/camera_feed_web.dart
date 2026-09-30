import 'dart:js_interop';
import 'dart:typed_data';

import '../core/models/camera_state.dart' show NativePhotoCapture;

import 'package:web/web.dart' as web;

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

/// Web implementation using HTML5 `navigator.mediaDevices.getUserMedia`, an offscreen
/// `<video>` element, and a 2D `<canvas>` context to extract 24-bit RGB frames for
/// the Rust `filmic_engine` grading pipeline.
class PlatformWebCameraController {
  web.HTMLVideoElement? _videoElement;
  web.CanvasRenderingContext2D? _ctx2d;
  web.MediaStream? _mediaStream;
  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  void Function()? onFrameAvailable;

  bool get isSupported => true;
  bool get isStreaming => _streaming;

  Future<bool> startVideoStream({
    required int targetWidth,
    required int targetHeight,
  }) async {
    try {
      final mediaDevices = web.window.navigator.mediaDevices;
      final constraints = web.MediaStreamConstraints(
        video: true.toJS,
        audio: false.toJS,
      );
      final stream = await mediaDevices.getUserMedia(constraints).toDart;
      final video = web.HTMLVideoElement()
        ..autoplay = true
        ..muted = true
        ..playsInline = true
        ..width = targetWidth
        ..height = targetHeight
        ..srcObject = stream;
      await video.play().toDart;

      final canvas = web.HTMLCanvasElement()
        ..width = targetWidth
        ..height = targetHeight;
      final ctx = canvas.getContext('2d') as web.CanvasRenderingContext2D?;
      if (ctx == null) {
        return false;
      }

      _mediaStream = stream;
      _videoElement = video;
      _ctx2d = ctx;
      _width = targetWidth;
      _height = targetHeight;
      _streaming = true;
      return true;
    } on Object {
      _streaming = false;
      return false;
    }
  }

  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    final video = _videoElement;
    final ctx = _ctx2d;
    if (!_streaming ||
        video == null ||
        ctx == null ||
        _width <= 0 ||
        _height <= 0) {
      return null;
    }
    try {
      ctx.drawImage(video, 0, 0, _width, _height);
      final imageData = ctx.getImageData(0, 0, _width, _height);
      final rgba = imageData.data.toDart;
      final pixelCount = _width * _height;
      final rgb = Uint8List(pixelCount * 3);
      var srcIdx = 0;
      var dstIdx = 0;
      for (var i = 0; i < pixelCount; i++) {
        rgb[dstIdx] = rgba[srcIdx];
        rgb[dstIdx + 1] = rgba[srcIdx + 1];
        rgb[dstIdx + 2] = rgba[srcIdx + 2];
        srcIdx += 4;
        dstIdx += 3;
      }
      return CapturedRgbCameraFrame(
        width: _width,
        height: _height,
        rgbBytes: rgb,
      );
    } on Object {
      return null;
    }
  }

  void stopVideoStream() {
    final tracks = _mediaStream?.getTracks().toDart;
    if (tracks != null) {
      for (final track in tracks) {
        track.stop();
      }
    }
    _mediaStream = null;
    _videoElement = null;
    _ctx2d = null;
    _streaming = false;
  }

  Future<bool> switchCamera() async => false;

  Future<bool> setFocusDistance(double distanceM) async => true;

  Future<bool> setAutoFocus() async => true;

  Future<bool> setFocusPoint({required double x, required double y}) async =>
      true;

  Future<bool> setZoomFactor(double factor) async => true;

  Future<NativePhotoCapture?> captureStillPhoto({bool isRaw = false}) async =>
      null;
}
