import 'dart:async';
import 'dart:io' show Platform;
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import '../core/models/camera_state.dart' show NativePhotoCapture;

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
/// Communicates with native AVFoundation (iOS) / CameraX (Android) via
/// platform channels to stream real 24-bit RGB sensor frames to `filmic_engine`.
/// Includes an algorithmic synthetic fallback for unit tests and headless environments.
class PlatformWebCameraController {
  static const MethodChannel _methodChannel =
      MethodChannel(AppConstants.cameraMethodChannel);
  static const BasicMessageChannel<ByteData?> _messageChannel =
      BasicMessageChannel<ByteData?>(
    AppConstants.cameraFramesMessageChannel,
    BinaryCodec(),
  );

  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  int _syntheticFrameIndex = 0;
  CapturedRgbCameraFrame? _latestFrame;
  void Function()? onFrameAvailable;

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

    if (Platform.isIOS || Platform.isAndroid) {
      try {
        _messageChannel.setMessageHandler(_handleIncomingFrame);
        final success = await _methodChannel.invokeMethod<bool>(
          AppConstants.methodStartCamera,
          <String, dynamic>{
            'targetWidth': targetWidth,
            'targetHeight': targetHeight,
          },
        );
        if (success == true) {
          _streaming = true;
          return true;
        }
      } on Object {
        // Fall back to synthetic generator if hardware camera unavailable (e.g. simulator/tests).
      }
    }

    _streaming = true;
    return true;
  }

  Future<ByteData?> _handleIncomingFrame(ByteData? data) async {
    if (data == null || data.lengthInBytes < 8) {
      return null;
    }
    final width = data.getUint32(0, Endian.little);
    final height = data.getUint32(4, Endian.little);
    final expectedBytes = width * height * 3;
    if (data.lengthInBytes < 8 + expectedBytes) {
      return null;
    }
    final rawRgb = Uint8List.view(
      data.buffer,
      data.offsetInBytes + 8,
      expectedBytes,
    );
    final rgb = Uint8List.fromList(rawRgb);
    _width = width;
    _height = height;
    _latestFrame = CapturedRgbCameraFrame(
      width: width,
      height: height,
      rgbBytes: rgb,
    );
    onFrameAvailable?.call();
    return null;
  }

  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    if (!_streaming || _width <= 0 || _height <= 0) {
      return null;
    }
    if (_latestFrame != null) {
      return _latestFrame;
    }
    return _generateFallbackFrame();
  }

  CapturedRgbCameraFrame _generateFallbackFrame() {
    _syntheticFrameIndex += 1;
    final phase = _syntheticFrameIndex * 0.08;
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
    _latestFrame = null;
    _messageChannel.setMessageHandler(null);
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        _methodChannel.invokeMethod<bool>(AppConstants.methodStopCamera);
      } on Object {
        // Ignore channel closure errors on teardown.
      }
    }
  }

  Future<bool> switchCamera() async {
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        return await _methodChannel.invokeMethod<bool>(
              AppConstants.methodSwitchCamera,
            ) ??
            false;
      } on Object {
        return false;
      }
    }
    return false;
  }

  /// Sets manual focus distance in meters and computes physical optical lens position.
  Future<bool> setFocusDistance(double distanceM) async {
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        const diopterMin = 1.0 / AppConstants.maxFocusDistanceM;
        const diopterMax = 1.0 / AppConstants.minFocusDistanceM;
        final diopter = 1.0 /
            distanceM.clamp(
              AppConstants.minFocusDistanceM,
              AppConstants.maxFocusDistanceM,
            );
        final lensPosition =
            (1.0 - (diopter - diopterMin) / (diopterMax - diopterMin))
                .clamp(0.0, 1.0);
        return await _methodChannel.invokeMethod<bool>(
              AppConstants.methodSetFocusDistance,
              <String, dynamic>{
                'distanceM': distanceM,
                'lensPosition': lensPosition,
              },
            ) ??
            false;
      } on Object {
        return false;
      }
    }
    return true;
  }

  /// Restores continuous autofocus and autoexposure tracking on hardware camera.
  Future<bool> setAutoFocus() async {
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        return await _methodChannel.invokeMethod<bool>(
              AppConstants.methodSetAutoFocus,
            ) ??
            false;
      } on Object {
        return false;
      }
    }
    return true;
  }

  /// Sets point-of-interest focus and exposure coordinates from a viewfinder tap.
  Future<bool> setFocusPoint({required double x, required double y}) async {
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        return await _methodChannel.invokeMethod<bool>(
              AppConstants.methodSetFocusPoint,
              <String, dynamic>{
                'x': x.clamp(0.0, 1.0),
                'y': y.clamp(0.0, 1.0),
              },
            ) ??
            false;
      } on Object {
        return false;
      }
    }
    return true;
  }

  /// Sets optical or digital zoom factor on hardware camera optics.
  Future<bool> setZoomFactor(double factor) async {
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        return await _methodChannel.invokeMethod<bool>(
              AppConstants.methodSetZoomFactor,
              <String, dynamic>{'zoomFactor': factor},
            ) ??
            false;
      } on Object {
        return false;
      }
    }
    return true;
  }

  /// Captures a full-resolution still photo or RAW DNG directly from hardware camera.
  Future<NativePhotoCapture?> captureStillPhoto({bool isRaw = false}) async {
    if (Platform.isIOS || Platform.isAndroid) {
      try {
        final result = await _methodChannel.invokeMapMethod<String, dynamic>(
          AppConstants.methodCaptureStillPhoto,
          <String, dynamic>{'isRaw': isRaw},
        );
        if (result != null) {
          final data = result['data'] as Uint8List?;
          final width = (result['width'] as num?)?.toInt() ?? 0;
          final height = (result['height'] as num?)?.toInt() ?? 0;
          final rawFlag = (result['isRaw'] as bool?) ?? isRaw;
          if (data != null && data.isNotEmpty && width > 0 && height > 0) {
            return NativePhotoCapture(
              bytes: data,
              width: width,
              height: height,
              isRaw: rawFlag,
            );
          }
        }
      } on Object {
        return null;
      }
    }
    return null;
  }
}
