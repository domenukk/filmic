import 'dart:io' if (dart.library.js_interop) 'camera_feed_web.dart' as host_io;

import '../core/models/live_stream_size.dart';

/// Host platform, selecting the camera backend (injectable for channel tests).
enum HostCameraPlatform {
  android,
  ios,
  macos,
  linux,
  windows,
  other;

  static const String _osAndroid = 'android';
  static const String _osIos = 'ios';
  static const String _osMacos = 'macos';
  static const String _osLinux = 'linux';
  static const String _osWindows = 'windows';

  static HostCameraPlatform get current =>
      switch (host_io.Platform.operatingSystem) {
        _osAndroid => android,
        _osIos => ios,
        _osMacos => macos,
        _osLinux => linux,
        _osWindows => windows,
        _ => other,
      };

  /// Android Camera2 / AVFoundation plugins behind the method channel.
  bool get usesNativeChannel => switch (this) {
        android || ios || macos => true,
        linux || windows || other => false,
      };

  /// Phones/tablets with a gravity sensor; everything else is fixed upright.
  bool get hasGravitySensor => switch (this) {
        android || ios => true,
        macos || linux || windows || other => false,
      };

  /// Native preview paths that resample camera buffers on the GPU (Android
  /// Vulkan `PreviewPipeline` `SurfaceProducer` and iOS/macOS Metal / Core
  /// Image Lanczos), streaming a crisp high-resolution viewfinder texture.
  bool get resamplesLivePreviewOnGpu => switch (this) {
        android || ios || macos => true,
        linux || windows || other => false,
      };

  /// Native preview paths that present live graded frames directly via a
  /// zero-copy GPU `FlutterTexture` rather than copying graded BMP bitmaps
  /// through `engineFrameStream`.
  bool get usesZeroCopyGradedPreviewTexture => switch (this) {
        android => true,
        ios || macos || linux || windows || other => false,
      };

  /// Live viewfinder dimensions tuned for this host's preview surface.
  LiveStreamSize liveStreamSize({
    required bool isLandscape,
    bool hasDriverOverride = false,
  }) =>
      liveViewfinderStreamSize(
        highRes: !hasDriverOverride && resamplesLivePreviewOnGpu,
        isLandscape: isLandscape,
        zeroCopyTexture: usesZeroCopyGradedPreviewTexture,
      );
}
