import 'dart:js_interop';

import 'package:web/web.dart' as web;

/// Photo dimensions and fill-light modes resolved from web camera capabilities.
final class WebPhotoSize {
  const WebPhotoSize(
    this.width,
    this.height, {
    this.supportedFillLightModes = const <String>{},
  });

  final int width;
  final int height;
  final Set<String> supportedFillLightModes;
}

/// Options dictionary for W3C `MediaRecorder`.
extension type JsMediaRecorderOptions._(JSObject _) implements JSObject {
  external factory JsMediaRecorderOptions({
    String? mimeType,
    int? audioBitsPerSecond,
    int? videoBitsPerSecond,
    int? bitsPerSecond,
  });
}

/// `MediaRecorder` W3C binding for browser video stream capture.
@JS('MediaRecorder')
extension type JsMediaRecorder._(JSObject _) implements JSObject {
  external factory JsMediaRecorder(
    web.MediaStream stream, [
    JsMediaRecorderOptions? options,
  ]);

  external String get mimeType;

  external String get state;

  external set ondataavailable(JSFunction? callback);

  external set onstop(JSFunction? callback);

  external set onerror(JSFunction? callback);

  external void start([int timeslice]);

  external void pause();

  external void resume();

  external void requestData();

  external void stop();

  @JS('isTypeSupported')
  external static bool isTypeSupported(String type);
}

/// Blob event emitted by `MediaRecorder.ondataavailable`.
extension type JsBlobEvent._(JSObject _) implements web.Event {
  external web.Blob? get data;
}

/// `ImageCapture` (W3C Image Capture); not bound by `package:web`.
@JS('ImageCapture')
extension type JsImageCapture._(JSObject _) implements JSObject {
  external factory JsImageCapture(web.MediaStreamTrack track);

  external JSPromise<JsPhotoCapabilities> getPhotoCapabilities();

  external JSPromise<web.Blob> takePhoto([JsPhotoSettings? settings]);
}

/// Photo capabilities returned by `ImageCapture.getPhotoCapabilities()`.
extension type JsPhotoCapabilities._(JSObject _) implements JSObject {
  external web.MediaSettingsRange? get imageWidth;

  external web.MediaSettingsRange? get imageHeight;

  external JSArray<JSString>? get fillLightMode;
}

/// Photo settings supplied to `ImageCapture.takePhoto()`.
extension type JsPhotoSettings._(JSObject _) implements JSObject {
  external factory JsPhotoSettings({
    int? imageWidth,
    int? imageHeight,
    String? fillLightMode,
  });
}

/// `MediaTrackSettings.facingMode` is absent on desktop webcams.
extension type TrackFacing(JSObject _) implements JSObject {
  external String? get facingMode;
}

/// Supported constraint flags returned by `navigator.mediaDevices.getSupportedConstraints()`.
extension type JsMediaTrackSupportedConstraints(JSObject _)
    implements JSObject {
  external JSBoolean? get pointsOfInterest;
  external JSBoolean? get focusMode;
  external JSBoolean? get focusDistance;
  external JSBoolean? get exposureMode;
}

/// Advanced constraints and capability introspection for `MediaStreamTrack`.
extension type JsConstraintTrack(JSObject _) implements JSObject {
  external JSPromise<JSAny?> applyConstraints(JSAny? constraints);

  external JsMediaTrackCapabilities? getCapabilities();
}

/// W3C `MediaTrackCapabilities` dictionary returned by `MediaStreamTrack.getCapabilities()`.
extension type JsMediaTrackCapabilities._(JSObject _) implements JSObject {
  /// Exposure time range in W3C 100 µs units (`1e-4` seconds = `100,000` ns).
  external web.MediaSettingsRange? get exposureTime;

  /// Sensor ISO sensitivity range.
  external web.MediaSettingsRange? get iso;

  /// Exposure compensation range in EV stops.
  external web.MediaSettingsRange? get exposureCompensation;

  /// Focus distance range in meters.
  external web.MediaSettingsRange? get focusDistance;

  /// Supported exposure modes (`'continuous'`, `'manual'`, etc.).
  external JSArray<JSString>? get exposureMode;

  /// Supported focus modes (`'continuous'`, `'manual'`, `'single-shot'`, etc.).
  external JSArray<JSString>? get focusMode;

  /// Supported white balance modes (`'continuous'`, `'manual'`, etc.).
  external JSArray<JSString>? get whiteBalanceMode;

  /// Zoom range in scale factor multiplier.
  external web.MediaSettingsRange? get zoom;

  /// Continuous LED torch capability (`true` on supported mobile browser tracks).
  external JSBoolean? get torch;
}

/// 2D canvas context draw helper for video elements.
extension type JsCanvasContext2D(JSObject _) implements JSObject {
  @JS('drawImage')
  external void drawImageScaled(
    web.HTMLVideoElement image,
    int dx,
    int dy,
    int dw,
    int dh,
  );

  @JS('drawImage')
  external void drawImageCropped(
    web.HTMLVideoElement image,
    double sx,
    double sy,
    double sw,
    double sh,
    int dx,
    int dy,
    int dw,
    int dh,
  );
}
