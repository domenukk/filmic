import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:web/web.dart' as web;

const String _wasmGlobalName = 'wasm_bindgen';
const String _mediaRecorderGlobalName = 'MediaRecorder';
const String _audioContextGlobalName = 'AudioContext';
const String _offlineAudioContextGlobalName = 'OfflineAudioContext';
const String _workerGlobalName = 'Worker';
const String _videoEncoderGlobalName = 'VideoEncoder';
const String _requestFrameMethodName = 'requestFrame';

const List<String> _requiredWasmVideoExports = <String>[
  'computeScaledDimensions',
  'timeStretchInterleavedF32',
  'AudioStretchSession',
  'parseVideoTrimRangeJson',
  'gradeVideoRgbaFrame',
  'encodeRgba8ToBmp',
  'detectMp4LogTransfer',
];

@JS('wasm_bindgen.computeScaledDimensions')
external JSUint32Array wasmComputeScaledVideoDimensions(
  int sourceWidth,
  int sourceHeight,
  int maxDimension,
);

@JS('wasm_bindgen.timeStretchInterleavedF32')
external JSFloat32Array wasmTimeStretchInterleavedF32(
  JSFloat32Array input,
  int sampleRateHz,
  int channels,
  double speed,
);

/// Stateful, zero-seam streaming `tonband` audio time-stretch session (`wasm_bindgen`).
@JS('wasm_bindgen.AudioStretchSession')
extension type JsAudioStretchSession._(JSObject _) implements JSObject {
  external factory JsAudioStretchSession(
    int sampleRateHz,
    int channels,
    double speed,
  );

  external void setSpeed(double speed);
  external JSFloat32Array pushF32(JSFloat32Array input);
  external JSFloat32Array flushF32();
  external void free();
}

@JS('wasm_bindgen.parseVideoTrimRangeJson')
external String wasmParseVideoTrimRangeJson(String recipeJson);

@JS('wasm_bindgen.gradeVideoRgbaFrame')
external JSUint8Array wasmGradeVideoRgbaFrame(
  JSUint8Array rgba,
  int width,
  int height,
  String recipeJson,
  String stockName,
  int frameIndex,
  String logSourceWire,
);

@JS('wasm_bindgen.encodeRgba8ToBmp')
external JSUint8Array wasmEncodeRgba8ToBmp(
  JSUint8Array rgba,
  int width,
  int height,
);

@JS('wasm_bindgen.detectMp4LogTransfer')
external String wasmDetectMp4LogTransfer(JSUint8Array headerBytes);

@JS('createImageBitmap')
external JSPromise<JsImageBitmap> jsCreateImageBitmap(web.Blob blob);

/// Whether the loaded `filmic_engine` WASM module exposes the video media bridge.
bool hasWasmVideoMediaBindings() {
  if (!globalContext.has(_wasmGlobalName)) {
    return false;
  }
  final raw = globalContext.getProperty<JSAny?>(_wasmGlobalName.toJS);
  if (raw == null || !raw.isA<JSObject>()) {
    return false;
  }
  final obj = raw as JSObject;
  for (final name in _requiredWasmVideoExports) {
    if (!obj.has(name)) {
      return false;
    }
  }
  return true;
}

/// Whether the browser supports offscreen WebCodecs MP4 or `MediaRecorder` + WASM video development.
bool hasBrowserVideoDevelopSupport() =>
    (globalContext.has(_videoEncoderGlobalName) ||
        globalContext.has(_mediaRecorderGlobalName)) &&
    globalContext.has(_workerGlobalName) &&
    hasWasmVideoMediaBindings();

/// Whether the browser exposes Web Audio `OfflineAudioContext` (autoplay-exempt offline decode).
bool hasBrowserOfflineAudioContext() =>
    globalContext.has(_offlineAudioContextGlobalName);

/// Whether the browser exposes Web Audio `AudioContext`.
bool hasBrowserAudioContext() => globalContext.has(_audioContextGlobalName);

/// Returns `navigator.hardwareConcurrency` clamped to `>= 1` (defaults to `1` when unavailable).
int browserHardwareConcurrency() {
  final cores = web.window.navigator.hardwareConcurrency;
  return cores >= 1 ? cores : 1;
}

/// Triggers an immediate frame grab when the browser's canvas video track exposes `requestFrame()`.
void requestCanvasTrackFrame(web.MediaStreamTrack track) {
  final obj = track as JSObject;
  if (obj.has(_requestFrameMethodName)) {
    (track as _JsCanvasCaptureTrack).requestFrame();
  }
}

extension type _JsCanvasCaptureTrack._(JSObject _) implements JSObject {
  external void requestFrame();
}

/// `HTMLCanvasElement.captureStream(fps)` binding.
extension type JsCaptureCanvas(JSObject _) implements JSObject {
  external web.MediaStream captureStream([int frameRequestRate]);
}

/// `ImageBitmap` handle decoded from a compressed frame `Blob`.
extension type JsImageBitmap._(JSObject _) implements JSObject {
  external void close();
}

/// `ImageData` constructor backed by tightly-packed `Uint8ClampedArray` RGBA bytes.
@JS('ImageData')
extension type JsRgbaImageData._(JSObject _) implements JSObject {
  external factory JsRgbaImageData(
    JSUint8ClampedArray data,
    int width,
    int height,
  );
}

/// Additional Canvas 2D bindings for writing graded `ImageData` and drawing `ImageBitmap`.
extension type JsVideoCanvas2d(JSObject _) implements JSObject {
  @JS('putImageData')
  external void putRgbaImageData(JsRgbaImageData data, int dx, int dy);

  @JS('drawImage')
  external void drawImageBitmapScaled(
    JsImageBitmap image,
    int dx,
    int dy,
    int dw,
    int dh,
  );
}

/// Web Audio `OfflineAudioContext` binding for autoplay-exempt audio track decoding.
@JS('OfflineAudioContext')
extension type JsOfflineAudioContext._(JSObject _) implements JSObject {
  external factory JsOfflineAudioContext(
    int numberOfChannels,
    int length,
    int sampleRate,
  );

  external JSPromise<JsAudioBuffer> decodeAudioData(JSArrayBuffer audioData);
}

/// Web Audio `AudioContext` binding scoped to offline decode + silent `MediaStream` playback.
@JS('AudioContext')
extension type JsAudioContext._(JSObject _) implements JSObject {
  external factory JsAudioContext();

  external String get state;
  external double get currentTime;

  external JSPromise<JSAny?> resume();
  external JSPromise<JSAny?> close();

  external JSPromise<JsAudioBuffer> decodeAudioData(JSArrayBuffer audioData);

  external JsAudioBuffer createBuffer(
    int numberOfChannels,
    int length,
    int sampleRate,
  );

  external JsAudioBufferSourceNode createBufferSource();
  external JsMediaStreamAudioDestinationNode createMediaStreamDestination();
}

/// Web Audio `AudioBuffer` binding.
extension type JsAudioBuffer._(JSObject _) implements JSObject {
  external int get numberOfChannels;
  external int get length;
  external double get sampleRate;

  external JSFloat32Array getChannelData(int channel);
  external void copyToChannel(JSFloat32Array source, int channelNumber);
}

/// Web Audio `AudioBufferSourceNode` binding.
extension type JsAudioBufferSourceNode._(JSObject _) implements JSObject {
  external set buffer(JsAudioBuffer? value);
  external void connect(JsMediaStreamAudioDestinationNode destination);
  external void start([double when]);
  external void stop();
}

/// Web Audio `MediaStreamAudioDestinationNode` binding.
extension type JsMediaStreamAudioDestinationNode._(JSObject _)
    implements JSObject {
  external web.MediaStream get stream;
}
