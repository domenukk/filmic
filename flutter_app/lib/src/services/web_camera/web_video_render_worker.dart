import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data' show Float32List;

import 'package:flutter/foundation.dart' show Uint8List, debugPrint;
import 'package:web/web.dart' as web;

const String _videoWorkerScriptPath = 'filmic_wasm_worker.js';
const Duration _videoWorkerFrameTimeout = Duration(seconds: 60);
const Duration _videoWorkerSessionTimeout = Duration(seconds: 180);

/// Execution backend selected by the dedicated video-render Web Worker.
enum WebVideoRenderBackendMode {
  /// Hardware/WebCodecs H.264 + AAC/Opus encoded and muxed off-thread into fast-start `video/mp4`.
  webCodecsMp4,

  /// Worker grades frames & time-stretches audio off-thread; main thread streams via `captureStream(0)`.
  workerGradeOnly,
}

/// Pixel-grading accelerator selected inside the dedicated video render worker.
enum WebVideoGradeBackend {
  /// Headless hardware WebGPU (`WebVideoGpuGrader`) inside the Web Worker.
  webGpu,

  /// Single-threaded SIMD128 CPU WASM (eligible for [WebVideoCpuGradePool] fan-out).
  cpuWasm,
}

/// Audio elementary stream codec negotiated for offline WebCodecs MP4 muxing.
enum WebVideoAudioCodec { aac, opus, none }

/// Initialization outcome returned by [WebVideoRenderWorker.initSession].
final class WebVideoRenderInitResult {
  const WebVideoRenderInitResult({
    required this.mode,
    required this.gradeBackend,
    required this.gpuBackendName,
    required this.audioCodec,
    required this.stretchedAudio,
    required this.audioSampleRateHz,
    required this.audioChannels,
  });

  final WebVideoRenderBackendMode mode;
  final WebVideoGradeBackend gradeBackend;
  final String gpuBackendName;
  final WebVideoAudioCodec audioCodec;
  final Float32List stretchedAudio;
  final int audioSampleRateHz;
  final int audioChannels;
}

/// Per-frame result returned by [WebVideoRenderWorker.pushFrame] / [gradeStandaloneFrame].
final class WebVideoRenderFrameResult {
  const WebVideoRenderFrameResult({
    required this.gradedRgba,
    required this.posterBmp,
  });

  final Uint8List gradedRgba;
  final Uint8List posterBmp;
}

/// Dedicated per-job Web Worker (`filmic_wasm_worker.js`) isolating all video
/// frame grading (headless hardware WebGPU or SIMD128 CPU), `tonband` audio
/// time-stretching, custom `.cube` LUT state, WebCodecs H.264 + AAC/Opus
/// encoding, and pure-Rust fast-start `.mp4` muxing from both the browser UI
/// thread and interactive Film Lab / Darkroom previews.
final class WebVideoRenderWorker {
  WebVideoRenderWorker._(this._worker) {
    _worker.onmessage = ((web.MessageEvent event) {
      _onMessage(event);
    }).toJS;
    _worker.onerror = ((web.Event event) {
      _failAll(StateError('Dedicated video render Web Worker failed: $event'));
    }).toJS;
  }

  final web.Worker _worker;
  final Map<int, Completer<JSObject>> _pending = <int, Completer<JSObject>>{};
  int _nextId = 1;
  bool _disposed = false;

  /// Spawns a fresh isolated Web Worker instance, or returns `null` if `Worker` is unavailable.
  static WebVideoRenderWorker? trySpawn() {
    try {
      return WebVideoRenderWorker._(web.Worker(_videoWorkerScriptPath.toJS));
    } on Object catch (err) {
      debugPrint(
        '[WebVideoRenderWorker] Failed to spawn dedicated worker: $err',
      );
      return null;
    }
  }

  void _onMessage(web.MessageEvent event) {
    final data = event.data;
    if (data == null || !data.isA<JSObject>()) return;
    final obj = data as JSObject;
    final idVal = obj.getProperty<JSAny?>('id'.toJS);
    if (idVal == null || !idVal.isA<JSNumber>()) return;
    final completer = _pending.remove((idVal as JSNumber).toDartInt);
    if (completer == null || completer.isCompleted) return;
    final okVal = obj.getProperty<JSAny?>('ok'.toJS);
    final isOk =
        okVal != null && okVal.isA<JSBoolean>() && (okVal as JSBoolean).toDart;
    if (!isOk) {
      final errVal = obj.getProperty<JSAny?>('error'.toJS);
      final errMsg = errVal != null && errVal.isA<JSString>()
          ? (errVal as JSString).toDart
          : 'Dedicated video render worker error';
      completer.completeError(StateError(errMsg));
      return;
    }
    completer.complete(obj);
  }

  void _failAll(Object error) {
    final pendingList = _pending.values.toList(growable: false);
    _pending.clear();
    for (final c in pendingList) {
      if (!c.isCompleted) {
        c.completeError(error);
      }
    }
  }

  Future<JSObject> _send({
    required String op,
    String? requestJson,
    String? cubeText,
    JSArrayBuffer? transferBuffer,
    Duration timeout = _videoWorkerFrameTimeout,
  }) async {
    if (_disposed) {
      throw StateError('WebVideoRenderWorker already disposed ($op)');
    }
    final id = _nextId++;
    final completer = Completer<JSObject>();
    _pending[id] = completer;
    final msg = JSObject()
      ..setProperty('id'.toJS, id.toJS)
      ..setProperty('op'.toJS, op.toJS);
    if (requestJson != null) {
      msg.setProperty('requestJson'.toJS, requestJson.toJS);
    }
    if (cubeText != null) {
      msg.setProperty('cubeText'.toJS, cubeText.toJS);
    }
    final transfers = <JSAny>[];
    if (transferBuffer != null) {
      msg.setProperty('buffer'.toJS, transferBuffer);
      transfers.add(transferBuffer);
    }
    try {
      _worker.postMessage(msg, transfers.toJS);
    } on Object {
      _pending.remove(id);
      rethrow;
    }
    try {
      return await completer.future.timeout(timeout);
    } on Object {
      _pending.remove(id);
      rethrow;
    }
  }

  /// Instantiates WASM inside an auxiliary grader worker ahead of frame fan-out.
  Future<void> warmUp() async {
    await _send(op: 'warmUp', timeout: _videoWorkerSessionTimeout);
  }

  /// Loads a custom `.cube` LUT into an auxiliary grader worker's private heap.
  Future<void> parseCustomLut(String cubeText) async {
    await _send(
      op: 'parseCustomLut',
      cubeText: cubeText,
      timeout: _videoWorkerSessionTimeout,
    );
  }

  /// Initializes the off-thread video render session, probes hardware WebGPU
  /// (`WebVideoGpuGrader`), stretches trimmed audio via `tonband`, and configures
  /// WebCodecs H.264 + AAC/Opus -> `Mp4Muxer` when supported.
  Future<WebVideoRenderInitResult> initSession({
    required int width,
    required int height,
    required int fps,
    required int bitrateBps,
    required int orientationDegrees,
    required String recipeJson,
    required String stockName,
    required String logSourceWire,
    required String customLutCubeText,
    required Float32List? trimmedInterleavedAudio,
    required int audioSampleRateHz,
    required int audioChannels,
    required double playbackSpeed,
    required bool hasCustomSpeed,
  }) async {
    JSArrayBuffer? audioTransfer;
    if (trimmedInterleavedAudio != null && trimmedInterleavedAudio.isNotEmpty) {
      final ownsFullBuffer =
          trimmedInterleavedAudio.offsetInBytes == 0 &&
          trimmedInterleavedAudio.lengthInBytes ==
              trimmedInterleavedAudio.buffer.lengthInBytes;
      final owned = ownsFullBuffer
          ? trimmedInterleavedAudio
          : Float32List.fromList(trimmedInterleavedAudio);
      audioTransfer = owned.buffer.toJS;
    }
    final reply = await _send(
      op: 'videoRenderInit',
      requestJson: jsonEncode(<String, Object?>{
        'width': width,
        'height': height,
        'fps': fps,
        'bitrateBps': bitrateBps,
        'orientationDegrees': orientationDegrees,
        'recipeJson': recipeJson,
        'stockName': stockName,
        'logSourceWire': logSourceWire,
        'customLutCubeText': customLutCubeText,
        'audioSampleRateHz': audioSampleRateHz,
        'audioChannels': audioChannels,
        'playbackSpeed': playbackSpeed,
        'hasCustomSpeed': hasCustomSpeed,
      }),
      transferBuffer: audioTransfer,
      timeout: _videoWorkerSessionTimeout,
    );
    final modeStr = _extractString(
      reply,
      'mode',
      fallback: 'worker_grade_only',
    );
    final mode = modeStr == 'webcodecs_mp4'
        ? WebVideoRenderBackendMode.webCodecsMp4
        : WebVideoRenderBackendMode.workerGradeOnly;
    final gradeStr = _extractString(
      reply,
      'gradeBackend',
      fallback: 'cpu_wasm',
    );
    final gradeBackend = gradeStr == 'webgpu'
        ? WebVideoGradeBackend.webGpu
        : WebVideoGradeBackend.cpuWasm;
    final gpuBackendName = _extractString(reply, 'gpuBackendName');
    final audioCodec = switch (_extractString(reply, 'audioCodec')) {
      'aac' => WebVideoAudioCodec.aac,
      'opus' => WebVideoAudioCodec.opus,
      _ => WebVideoAudioCodec.none,
    };
    final audioProp = reply.getProperty<JSAny?>('audioBuffer'.toJS);
    final stretched = (audioProp != null && audioProp.isA<JSArrayBuffer>())
        ? (audioProp as JSArrayBuffer).toDart.asFloat32List()
        : Float32List(0);
    return WebVideoRenderInitResult(
      mode: mode,
      gradeBackend: gradeBackend,
      gpuBackendName: gpuBackendName,
      audioCodec: audioCodec,
      stretchedAudio: stretched,
      audioSampleRateHz: audioSampleRateHz,
      audioChannels: audioChannels,
    );
  }

  /// Transfers one ungraded `RGBA8` frame zero-copy to the primary worker for
  /// hardware WebGPU (or single-worker CPU) grading and immediate H.264 encoding.
  Future<WebVideoRenderFrameResult> pushFrame({
    required int frameIndex,
    required JSArrayBuffer rawRgbaBuffer,
  }) async {
    final reply = await _send(
      op: 'videoRenderPushFrame',
      requestJson: jsonEncode(<String, Object?>{'frameIndex': frameIndex}),
      transferBuffer: rawRgbaBuffer,
    );
    return WebVideoRenderFrameResult(
      gradedRgba: _extractBytes(reply, 'gradedRgba'),
      posterBmp: _extractBytes(reply, 'posterBmp'),
    );
  }

  /// Grades one ungraded `RGBA8` frame on an auxiliary SIMD128 CPU pool worker
  /// and transfers the graded `RGBA8` (plus optional poster BMP) back zero-copy.
  Future<WebVideoRenderFrameResult> gradeStandaloneFrame({
    required int frameIndex,
    required int width,
    required int height,
    required String recipeJson,
    required String stockName,
    required String logSourceWire,
    required bool includePosterBmp,
    required JSArrayBuffer rawRgbaBuffer,
  }) async {
    final reply = await _send(
      op: 'gradeVideoFrame',
      requestJson: jsonEncode(<String, Object?>{
        'frameIndex': frameIndex,
        'width': width,
        'height': height,
        'recipeJson': recipeJson,
        'stockName': stockName,
        'logSourceWire': logSourceWire,
        'includePosterBmp': includePosterBmp,
      }),
      transferBuffer: rawRgbaBuffer,
    );
    return WebVideoRenderFrameResult(
      gradedRgba: _extractBytes(reply, 'gradedRgba'),
      posterBmp: _extractBytes(reply, 'posterBmp'),
    );
  }

  /// Submits one already-graded `RGBA8` frame (from [WebVideoCpuGradePool])
  /// zero-copy directly into the primary worker's WebCodecs H.264 encoder.
  Future<void> encodeGradedFrame({
    required int frameIndex,
    required Uint8List gradedRgba,
  }) async {
    final ownsFullBuffer =
        gradedRgba.offsetInBytes == 0 &&
        gradedRgba.lengthInBytes == gradedRgba.buffer.lengthInBytes;
    final owned = ownsFullBuffer ? gradedRgba : Uint8List.fromList(gradedRgba);
    await _send(
      op: 'videoRenderEncodeGradedFrame',
      requestJson: jsonEncode(<String, Object?>{'frameIndex': frameIndex}),
      transferBuffer: owned.buffer.toJS,
    );
  }

  /// Flushes the hardware `VideoEncoder` and returns the finalized fast-start
  /// `video/mp4` bytes transferred zero-copy from the worker.
  Future<Uint8List> finalizeMp4() async {
    final reply = await _send(
      op: 'videoRenderFinalize',
      timeout: _videoWorkerSessionTimeout,
    );
    return _extractBytes(reply, 'bytes');
  }

  /// Terminates the dedicated Web Worker immediately, halting any in-flight
  /// WASM/WebGPU grade or WebCodecs encode and freeing its linear memory.
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _failAll(StateError('Video render cancelled'));
    try {
      _worker.terminate();
    } on Object catch (err) {
      debugPrint('[WebVideoRenderWorker] terminate note: $err');
    }
  }

  static String _extractString(
    JSObject obj,
    String key, {
    String fallback = '',
  }) {
    final prop = obj.getProperty<JSAny?>(key.toJS);
    return (prop != null && prop.isA<JSString>())
        ? (prop as JSString).toDart
        : fallback;
  }

  static Uint8List _extractBytes(JSObject obj, String key) {
    final prop = obj.getProperty<JSAny?>(key.toJS);
    if (prop == null || !prop.isA<JSArrayBuffer>()) {
      return Uint8List(0);
    }
    return (prop as JSArrayBuffer).toDart.asUint8List();
  }
}
