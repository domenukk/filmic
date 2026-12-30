import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../core/constants/app_constants.dart';
import '../rust/api.dart' as rust_api;
import '../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../rust/capture/af_tracking.dart';
import '../rust/capture/photo_frame.dart';
import '../rust/color_science/photo_encoder.dart';
import '../rust/pipeline/multi_exposure.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'filmic_bridge_service.dart';
import 'filmic_web_worker_session_state.dart';

export 'filmic_web_worker_session_state.dart'
    show
        FilmicWebWorkerCustomLutSyncState,
        FilmicWebWorkerDomainException,
        FilmicWebWorkerErrorKind,
        FilmicWebWorkerTimeoutException,
        runWebWorkerWithSafeFallback;

const String _workerScriptPath = 'filmic_wasm_worker.js';
const String _missingExportMarker = 'does not export filmicWorker';
const Duration _workerJobTimeout = Duration(
  seconds: AppConstants.heavyCaptureJobTimeoutSeconds,
);

/// Raised when a queued interactive preview grade tick is superseded by a newer
/// slider tick before entering the Web Worker (must never trigger fallback).
final class FilmicWebWorkerSupersededException implements Exception {
  const FilmicWebWorkerSupersededException(this.operationName);
  final String operationName;

  @override
  String toString() =>
      'Dropped superseded Web Worker preview tick ($operationName)';
}

/// Strongly-typed RPC operation names accepted by `filmic_wasm_worker.js`.
enum FilmicWebWorkerOp {
  warmUp('warmUp'),
  developEncoded('developEncoded'),
  developDng('developDng'),
  developBayerRaw('developBayerRaw'),
  mergeBurst('mergeBurst'),
  compositeFrames('compositeFrames'),
  renderFramedPhoto('renderFramedPhoto'),
  parseCustomLut('parseCustomLut'),
  evaluateAfSubjectTracking('evaluateAfSubjectTracking'),
  openDngPreviewSession('openDngPreviewSession'),
  gradeDngPreviewSession('gradeDngPreviewSession'),
  closeDngPreviewSession('closeDngPreviewSession'),
  renderEncodedPhotoRoiCropBmp('renderEncodedPhotoRoiCropBmp'),
  renderDngFullResRoiCropBmp('renderDngFullResRoiCropBmp'),
  developLogVideoPreview('developLogVideoPreview'),
  computePreviewScopes('computePreviewScopes'),
  renderSimulatedViewfinder('renderSimulatedViewfinder'),
  developLiveViewfinder('developLiveViewfinder'),
  exportSyntheticDng('exportSyntheticDng');

  const FilmicWebWorkerOp(this.wireName);
  final String wireName;
}

/// Coalescing lanes for rapid interactive slider preview grades on Web.
enum FilmicWebPreviewLane {
  encodedPhoto,
  dngSession,
  logVideo,
  simulatedViewfinder,
  liveViewfinder,
}

final class _PendingPreviewTick {
  _PendingPreviewTick({
    required this.op,
    required this.requestJson,
    required this.recipeJson,
    required this.bytes,
  });

  final FilmicWebWorkerOp op;
  final String requestJson;
  final String recipeJson;
  final Uint8List? bytes;
  final Completer<JSObject?> completer = Completer<JSObject?>();
}

abstract final class _WorkerWireKeys {
  static const String id = 'id';
  static const String op = 'op';
  static const String ok = 'ok';
  static const String error = 'error';
  static const String errorKind = 'errorKind';
  static const String requestJson = 'requestJson';
  static const String recipeJson = 'recipeJson';
  static const String buffer = 'buffer';
  static const String frameLengths = 'frameLengths';
  static const String cubeText = 'cubeText';
  static const String metaJson = 'metaJson';
  static const String jpegBytes = 'jpegBytes';
  static const String previewBmpBytes = 'previewBmpBytes';
  static const String ungradedBmpBytes = 'ungradedBmpBytes';
  static const String dngBytes = 'dngBytes';
  static const String bytes = 'bytes';
  static const String json = 'json';
}

typedef WorkerPhotoAndMeta = ({
  rust_api.DevelopedPhotoResult developed,
  rust_api.RawMetadataInfo? metadata,
});

/// Off-main-thread Web Worker host for all `wasm32` capture, DNG preview,
/// 1:1 loupe ROI, 10-bit Log preview, scope, AF tracking, framing, and `.cube`
/// LUT workloads using zero-copy `ArrayBuffer` transfers and latest-wins
/// preview coalescing.
final class FilmicWebWasmWorkerHost {
  web.Worker? _worker;
  bool _permanentlyDisabled = false;
  int _nextRequestId = 1;
  final Map<int, Completer<JSObject>> _pending = <int, Completer<JSObject>>{};
  final Set<FilmicWebPreviewLane> _inFlightLanes = <FilmicWebPreviewLane>{};
  final Map<FilmicWebPreviewLane, _PendingPreviewTick> _queuedTicks =
      <FilmicWebPreviewLane, _PendingPreviewTick>{};
  final FilmicWebWorkerCustomLutSyncState _lutSync =
      FilmicWebWorkerCustomLutSyncState();
  Future<bool>? _pendingLutReplayFuture;
  String? _pendingMainThreadCubeText;

  bool get isDisabled => _permanentlyDisabled;

  /// Latest validated `.cube` LUT text cached for dedicated video-render workers.
  String get activeCustomLutCubeText => _lutSync.activeCubeText ?? '';

  /// Records active `.cube` LUT text for worker respawn replay and lazy
  /// main-thread sync (avoiding synchronous UI-thread double-parse).
  void rememberActiveCustomCubeLut(
    String cubeText, {
    required bool appliedOnActiveWorker,
    required bool appliedOnMainThread,
  }) {
    _lutSync.recordAppliedCustomCubeLut(
      cubeText,
      appliedOnActiveWorker: appliedOnActiveWorker,
    );
    _pendingMainThreadCubeText =
        (appliedOnMainThread || cubeText.trim().isEmpty) ? null : cubeText;
  }

  /// Lazily parses any pending `.cube` LUT onto main-thread WASM only when a
  /// main-thread fallback or live viewfinder consumer runs.
  void syncMainThreadCustomLutIfDirty(FilmicBridgeService bridge) {
    final pending = _pendingMainThreadCubeText;
    if (pending == null) {
      return;
    }
    _pendingMainThreadCubeText = null;
    try {
      bridge.parseCustomCubeLut(pending);
    } on Object catch (err) {
      debugPrint(
        '[FilmicWebWasmWorkerHost] lazy main-thread LUT sync failed: $err',
      );
    }
  }

  web.Worker? _ensureWorker() {
    if (_permanentlyDisabled) return null;
    if (_worker != null) return _worker;
    try {
      final worker = web.Worker(_workerScriptPath.toJS);
      worker.onmessage = ((web.MessageEvent event) {
        _handleMessage(event);
      }).toJS;
      worker.onerror = ((web.Event event) {
        debugPrint('[FilmicWebWasmWorkerHost] worker error: $event');
        _disableAndFailPending('Web Worker failed to load or execute');
      }).toJS;
      _worker = worker;
      _lutSync.onWorkerSpawned();
      return worker;
    } on Object catch (err) {
      debugPrint('[FilmicWebWasmWorkerHost] Web Worker unavailable: $err');
      _permanentlyDisabled = true;
      return null;
    }
  }

  void _handleMessage(web.MessageEvent event) {
    final data = event.data;
    if (data == null || !data.isA<JSObject>()) return;
    final obj = data as JSObject;
    final idVal = obj.getProperty<JSAny?>(_WorkerWireKeys.id.toJS);
    if (idVal == null || !idVal.isA<JSNumber>()) return;
    final completer = _pending.remove((idVal as JSNumber).toDartInt);
    if (completer == null || completer.isCompleted) return;
    final okVal = obj.getProperty<JSAny?>(_WorkerWireKeys.ok.toJS);
    final isOk =
        okVal != null && okVal.isA<JSBoolean>() && (okVal as JSBoolean).toDart;
    if (!isOk) {
      final errVal = obj.getProperty<JSAny?>(_WorkerWireKeys.error.toJS);
      final errText = errVal != null && errVal.isA<JSString>()
          ? (errVal as JSString).toDart
          : 'Unknown Web Worker error';
      final kindVal = obj.getProperty<JSAny?>(_WorkerWireKeys.errorKind.toJS);
      final kindWire = kindVal != null && kindVal.isA<JSString>()
          ? (kindVal as JSString).toDart
          : null;
      if (FilmicWebWorkerErrorKind.fromWire(kindWire) ==
          FilmicWebWorkerErrorKind.domain) {
        completer.completeError(FilmicWebWorkerDomainException(errText));
        return;
      }
      if (errText.contains(_missingExportMarker)) {
        _disableAndFailPending(errText);
      }
      completer.completeError(StateError(errText));
      return;
    }
    completer.complete(obj);
  }

  void _resetWorker(Object failureError, {required bool permanent}) {
    FilmicBridgeService.noteDecodedPhotoCacheWrite();
    if (permanent) _permanentlyDisabled = true;
    _pendingLutReplayFuture = null;
    _lutSync.onWorkerReset();
    final oldWorker = _worker;
    _worker = null;
    if (oldWorker != null) {
      try {
        oldWorker.terminate();
      } on Object catch (err) {
        debugPrint('[FilmicWebWasmWorkerHost] terminate warning: $err');
      }
    }
    final queued = _queuedTicks.values.toList(growable: false);
    _queuedTicks.clear();
    _inFlightLanes.clear();
    for (final tick in queued) {
      if (!tick.completer.isCompleted) {
        permanent
            ? tick.completer.complete(null)
            : tick.completer.completeError(failureError);
      }
    }
    final pendingEntries = _pending.values.toList(growable: false);
    _pending.clear();
    for (final c in pendingEntries) {
      if (!c.isCompleted) c.completeError(failureError);
    }
  }

  void _disableAndFailPending(String reason) =>
      _resetWorker(StateError(reason), permanent: true);

  static bool isLivePreviewQuality(int quality) =>
      quality == AppConstants.livePreviewJpegQuality ||
      quality == AppConstants.livePreviewGradedOnlyQuality;

  static JSArrayBuffer? _copyBufferOrNull(Uint8List? bytes) =>
      (bytes == null || bytes.isEmpty)
      ? null
      : Uint8List.fromList(bytes).buffer.toJS;

  static JSArrayBuffer _packFrameLengthsBuffer(List<Uint8List> frames) {
    final lengths = Uint32List(frames.length);
    for (var i = 0; i < frames.length; i++) {
      lengths[i] = frames[i].length;
    }
    return lengths.buffer.toJS;
  }

  static JSArrayBuffer _concatFramesBuffer(List<Uint8List> frames) {
    var total = 0;
    for (final f in frames) {
      total += f.length;
    }
    final packed = Uint8List(total);
    var offset = 0;
    for (final f in frames) {
      packed.setRange(offset, offset + f.length, f);
      offset += f.length;
    }
    return packed.buffer.toJS;
  }

  Future<bool> _ensureCustomLutReplayed() async {
    if (!_lutSync.needsReplayForCurrentWorker) return true;
    final inFlight = _pendingLutReplayFuture;
    if (inFlight != null) return inFlight;
    final cachedText = _lutSync.activeCubeText;
    if (cachedText == null || cachedText.isEmpty) return true;
    final targetGen = _lutSync.workerGeneration;
    final future = () async {
      try {
        final reply = await _sendRequest(
          op: FilmicWebWorkerOp.parseCustomLut,
          cubeText: cachedText,
          skipLutReplay: true,
        );
        if (reply == null) return false;
        _lutSync.markReplayedForGeneration(targetGen);
        return true;
      } on FilmicWebWorkerDomainException {
        _lutSync.clearCachedCubeLut();
        rethrow;
      }
    }();
    _pendingLutReplayFuture = future;
    try {
      return await future;
    } finally {
      if (identical(_pendingLutReplayFuture, future)) {
        _pendingLutReplayFuture = null;
      }
    }
  }

  Future<JSObject?> _sendCoalesced({
    required FilmicWebPreviewLane lane,
    required FilmicWebWorkerOp op,
    required String requestJson,
    required String recipeJson,
    Uint8List? bytes,
  }) {
    if (_permanentlyDisabled) return SynchronousFuture<JSObject?>(null);
    if (_inFlightLanes.contains(lane)) {
      final prev = _queuedTicks[lane];
      final merged =
          (bytes == null || bytes.isEmpty) &&
              prev?.bytes != null &&
              prev!.bytes!.isNotEmpty
          ? prev.bytes
          : bytes;
      final next = _PendingPreviewTick(
        op: op,
        requestJson: requestJson,
        recipeJson: recipeJson,
        bytes: merged,
      );
      _queuedTicks[lane] = next;
      if (prev != null && !prev.completer.isCompleted) {
        prev.completer.completeError(
          FilmicWebWorkerSupersededException(prev.op.wireName),
        );
      }
      return next.completer.future;
    }
    return _drainPreviewLane(
      lane: lane,
      op: op,
      requestJson: requestJson,
      recipeJson: recipeJson,
      bytes: bytes,
    );
  }

  Future<JSObject?> _drainPreviewLane({
    required FilmicWebPreviewLane lane,
    required FilmicWebWorkerOp op,
    required String requestJson,
    required String recipeJson,
    required Uint8List? bytes,
  }) async {
    _inFlightLanes.add(lane);
    try {
      return await _sendRequest(
        op: op,
        requestJson: requestJson,
        recipeJson: recipeJson,
        buffer: _copyBufferOrNull(bytes),
      );
    } finally {
      _inFlightLanes.remove(lane);
      final next = _queuedTicks.remove(lane);
      if (next != null && !next.completer.isCompleted) {
        unawaited(
          _drainPreviewLane(
            lane: lane,
            op: next.op,
            requestJson: next.requestJson,
            recipeJson: next.recipeJson,
            bytes: next.bytes,
          ).then(
            next.completer.complete,
            onError: next.completer.completeError,
          ),
        );
      }
    }
  }

  Future<JSObject?> _sendRequest({
    required FilmicWebWorkerOp op,
    String? requestJson,
    String? recipeJson,
    JSArrayBuffer? buffer,
    JSArrayBuffer? frameLengths,
    String? cubeText,
    bool skipLutReplay = false,
  }) async {
    var worker = _ensureWorker();
    if (worker == null) return null;
    if (!skipLutReplay &&
        op != FilmicWebWorkerOp.warmUp &&
        op != FilmicWebWorkerOp.parseCustomLut &&
        _lutSync.needsReplayForCurrentWorker) {
      if (!await _ensureCustomLutReplayed()) return null;
      worker = _ensureWorker();
      if (worker == null) return null;
    }
    final id = _nextRequestId++;
    final completer = Completer<JSObject>();
    _pending[id] = completer;

    final msg = JSObject()
      ..setProperty(_WorkerWireKeys.id.toJS, id.toJS)
      ..setProperty(_WorkerWireKeys.op.toJS, op.wireName.toJS);
    if (requestJson != null) {
      msg.setProperty(_WorkerWireKeys.requestJson.toJS, requestJson.toJS);
    }
    if (recipeJson != null) {
      msg.setProperty(_WorkerWireKeys.recipeJson.toJS, recipeJson.toJS);
    }
    final transfers = <JSAny>[];
    if (buffer != null) {
      msg.setProperty(_WorkerWireKeys.buffer.toJS, buffer);
      transfers.add(buffer);
    }
    if (frameLengths != null) {
      msg.setProperty(_WorkerWireKeys.frameLengths.toJS, frameLengths);
      transfers.add(frameLengths);
    }
    if (cubeText != null) {
      msg.setProperty(_WorkerWireKeys.cubeText.toJS, cubeText.toJS);
    }
    try {
      worker.postMessage(msg, transfers.toJS);
    } on Object catch (err) {
      _pending.remove(id);
      _disableAndFailPending('postMessage failed (${op.wireName}): $err');
      return null;
    }
    try {
      return await completer.future.timeout(_workerJobTimeout);
    } on FilmicWebWorkerDomainException {
      _pending.remove(id);
      rethrow;
    } on FilmicWebWorkerTimeoutException {
      _pending.remove(id);
      rethrow;
    } on TimeoutException {
      _pending.remove(id);
      final err = FilmicWebWorkerTimeoutException(
        operationName: op.wireName,
        timeout: _workerJobTimeout,
      );
      _resetWorker(err, permanent: false);
      throw err;
    } on Object catch (err) {
      _pending.remove(id);
      debugPrint('[FilmicWebWasmWorkerHost] ${op.wireName} fallback: $err');
      return null;
    }
  }

  /// Dispatches a typed JSON-reply worker RPC.
  Future<String?> dispatchJsonOp({
    required FilmicWebWorkerOp op,
    required String requestJson,
    String? recipeJson,
    Uint8List? bytes,
    bool skipLutReplay = false,
  }) async {
    final reply = await _sendRequest(
      op: op,
      requestJson: requestJson,
      recipeJson: recipeJson,
      buffer: _copyBufferOrNull(bytes),
      skipLutReplay: skipLutReplay,
    );
    return _extractJsonString(reply);
  }

  /// Dispatches a photo-reply worker RPC (with optional latest-wins [lane]).
  Future<rust_api.DevelopedPhotoResult?> dispatchPhotoOp({
    required FilmicWebWorkerOp op,
    required String requestJson,
    required String recipeJson,
    Uint8List? bytes,
    FilmicWebPreviewLane? lane,
  }) async {
    final reply = lane != null
        ? await _sendCoalesced(
            lane: lane,
            op: op,
            requestJson: requestJson,
            recipeJson: recipeJson,
            bytes: bytes,
          )
        : await _sendRequest(
            op: op,
            requestJson: requestJson,
            recipeJson: recipeJson,
            buffer: _copyBufferOrNull(bytes),
          );
    return reply == null ? null : _decodePhotoReply(reply).developed;
  }

  /// Dispatches a raw-bytes-reply worker RPC (e.g. `exportSyntheticDng`).
  Future<Uint8List?> dispatchBytesOp({
    required FilmicWebWorkerOp op,
    required String requestJson,
    bool skipLutReplay = false,
  }) async {
    final reply = await _sendRequest(
      op: op,
      requestJson: requestJson,
      skipLutReplay: skipLutReplay,
    );
    return reply == null ? null : _extractBytes(reply, _WorkerWireKeys.bytes);
  }

  /// Dispatches a simulated Calibration Bench viewfinder frame, rangefinder patch,
  /// and optional AF subject tracking pass off the browser UI thread.
  Future<
    ({
      rust_api.LiveViewfinderFrame liveFrame,
      RangefinderPatchState patchState,
      AfTrackingUpdate? afTrackingUpdate,
    })?
  >
  renderSimulatedViewfinder({
    required FilmicBridgeService bridge,
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required bool useBayerRawPipeline,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
    required AfTrackingRequest? afTrackingRequest,
    required bool coalesceWithLivePreview,
  }) async {
    final reqJson = jsonEncode(<String, Object?>{
      'scene': scenePresetToRustSerde(scene),
      'width': width,
      'height': height,
      'stock_id': stockIdToRustSerde(stockId),
      'iso': iso,
      'shutter_speed_s': shutterSpeedS,
      'focus_distance_m': focusDistanceM,
      'time_sec': timeSec,
      'use_bayer_raw_pipeline': useBayerRawPipeline,
      'prev_peak_sharpness': prevPeakSharpness,
      'prev_sharpness': prevSharpness,
      'dial_delta_m': dialDeltaM,
      'af_tracking_request': afRequestToRustMap(afTrackingRequest),
    });
    final recipeJson = bridge.toJson(recipe);
    final reply = coalesceWithLivePreview
        ? await _sendCoalesced(
            lane: FilmicWebPreviewLane.simulatedViewfinder,
            op: FilmicWebWorkerOp.renderSimulatedViewfinder,
            requestJson: reqJson,
            recipeJson: recipeJson,
          )
        : await _sendRequest(
            op: FilmicWebWorkerOp.renderSimulatedViewfinder,
            requestJson: reqJson,
            recipeJson: recipeJson,
          );
    if (reply == null) return null;
    final decoded = _decodePhotoReplyWithViewfinderMeta(reply);
    final patch =
        decoded.patchState ??
        const RangefinderPatchState(
          offsetNorm: 0.0,
          currentSharpness: 0.0,
          peakSharpness: 0.0,
          aligned: true,
        );
    return (
      liveFrame: rust_api.LiveViewfinderFrame(
        width: decoded.photo.developed.width,
        height: decoded.photo.developed.height,
        gradedBmpBytes: decoded.photo.developed.previewBmpBytes,
        ungradedBmpBytes: decoded.photo.developed.ungradedBmpBytes,
        scopes: decoded.photo.developed.scopes,
        executionBackend: decoded.photo.developed.executionBackend,
        processingTimeMs: decoded.photo.developed.processingTimeMs,
      ),
      patchState: patch,
      afTrackingUpdate: decoded.afTrackingUpdate,
    );
  }

  /// Dispatches a live RGB camera frame develop + optional rangefinder/AF pass off the UI thread.
  Future<
    ({
      rust_api.DevelopedPhotoResult developed,
      RangefinderPatchState? computedPatch,
      AfTrackingUpdate? afTrackingUpdate,
    })?
  >
  developLiveViewfinder({
    required FilmicBridgeService bridge,
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
    required AfTrackingRequest? afTrackingRequest,
    required bool coalesceWithLivePreview,
  }) async {
    final reqJson = jsonEncode(<String, Object?>{
      'width': width,
      'height': height,
      'stock_id': stockIdToRustSerde(stockId),
      'quality': jpegQuality,
      'compute_rangefinder': computeRangefinder,
      'prev_peak_sharpness': prevPeakSharpness,
      'prev_sharpness': prevSharpness,
      'dial_delta_m': dialDeltaM,
      'af_tracking_request': afRequestToRustMap(afTrackingRequest),
    });
    final recipeJson = bridge.toJson(recipe);
    final reply = coalesceWithLivePreview
        ? await _sendCoalesced(
            lane: FilmicWebPreviewLane.liveViewfinder,
            op: FilmicWebWorkerOp.developLiveViewfinder,
            requestJson: reqJson,
            recipeJson: recipeJson,
            bytes: rgbBytes,
          )
        : await _sendRequest(
            op: FilmicWebWorkerOp.developLiveViewfinder,
            requestJson: reqJson,
            recipeJson: recipeJson,
            buffer: _copyBufferOrNull(rgbBytes),
          );
    if (reply == null) return null;
    final decoded = _decodePhotoReplyWithViewfinderMeta(reply);
    return (
      developed: decoded.photo.developed,
      computedPatch: decoded.patchState,
      afTrackingUpdate: decoded.afTrackingUpdate,
    );
  }

  /// Dispatches a zero-copy 1:1 ROI loupe crop RPC.
  Future<LoupeRoiCropResult?> dispatchLoupeOp({
    required FilmicWebWorkerOp op,
    required String requestJson,
    String? recipeJson,
    required Uint8List bytes,
    bool skipLutReplay = false,
  }) async {
    final reply = await _sendRequest(
      op: op,
      requestJson: requestJson,
      recipeJson: recipeJson,
      buffer: _copyBufferOrNull(bytes),
      skipLutReplay: skipLutReplay,
    );
    if (reply == null) return null;
    final metaVal = reply.getProperty<JSAny?>(_WorkerWireKeys.metaJson.toJS);
    final m = requireJsonObject(
      jsonDecode((metaVal! as JSString).toDart),
      'worker loupe metaJson',
    );
    return LoupeRoiCropResult(
      width: (m['width']! as num).toInt(),
      height: (m['height']! as num).toInt(),
      fullWidth: (m['full_width']! as num).toInt(),
      fullHeight: (m['full_height']! as num).toInt(),
      bmpBytes: _extractBytes(reply, _WorkerWireKeys.bytes),
    );
  }

  /// Warms up the background WASM worker if supported by this browser context.
  Future<void> warmUp() async {
    try {
      await _sendRequest(op: FilmicWebWorkerOp.warmUp);
    } on FilmicWebWorkerTimeoutException catch (err) {
      debugPrint('[FilmicWebWasmWorkerHost] warmUp timed out: $err');
    }
  }

  Future<WorkerPhotoAndMeta?> developSingleBuffer({
    required FilmicBridgeService bridge,
    required FilmicWebWorkerOp op,
    required Uint8List bytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
    required double cropFactor,
    bool inspectMetadata = false,
  }) async {
    if (op == FilmicWebWorkerOp.developEncoded && bytes.isNotEmpty) {
      FilmicBridgeService.noteDecodedPhotoCacheWrite();
    }
    final reqJson = jsonEncode(<String, Object?>{
      'stock_id': stockIdToRustSerde(stockId),
      'format': _formatToRustSerde(format),
      'quality': quality,
      'crop_factor': cropFactor,
      'inspect_metadata': inspectMetadata,
    });
    final recipeJson = bridge.toJson(recipe);
    final coalesce =
        op == FilmicWebWorkerOp.developEncoded &&
        isLivePreviewQuality(quality) &&
        !inspectMetadata;
    final reply = coalesce
        ? await _sendCoalesced(
            lane: FilmicWebPreviewLane.encodedPhoto,
            op: op,
            requestJson: reqJson,
            recipeJson: recipeJson,
            bytes: bytes,
          )
        : await _sendRequest(
            op: op,
            requestJson: reqJson,
            recipeJson: recipeJson,
            buffer: _copyBufferOrNull(bytes),
          );
    return reply == null ? null : _decodePhotoReply(reply);
  }

  Future<WorkerPhotoAndMeta?> developBayerRaw({
    required FilmicBridgeService bridge,
    required Uint8List rawBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
    required bool includeDng,
    required double cropFactor,
    bool inspectMetadata = false,
  }) async {
    final reqJson = jsonEncode(<String, Object?>{
      'width': width,
      'height': height,
      'stock_id': stockIdToRustSerde(stockId),
      'format': _formatToRustSerde(format),
      'quality': quality,
      'include_dng': includeDng,
      'crop_factor': cropFactor,
      'inspect_metadata': inspectMetadata,
    });
    final reply = await _sendRequest(
      op: FilmicWebWorkerOp.developBayerRaw,
      requestJson: reqJson,
      recipeJson: bridge.toJson(recipe),
      buffer: Uint8List.fromList(rawBytes).buffer.toJS,
    );
    return reply == null ? null : _decodePhotoReply(reply);
  }

  Future<WorkerPhotoAndMeta?> mergeBurst({
    required FilmicBridgeService bridge,
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
    required double cropFactor,
  }) async {
    final reqJson = jsonEncode(<String, Object?>{
      'width': width,
      'height': height,
      'stock_id': stockIdToRustSerde(stockId),
      'format': _formatToRustSerde(format),
      'quality': quality,
      'crop_factor': cropFactor,
    });
    final reply = await _sendRequest(
      op: FilmicWebWorkerOp.mergeBurst,
      requestJson: reqJson,
      recipeJson: bridge.toJson(recipe),
      buffer: _concatFramesBuffer(frames),
      frameLengths: _packFrameLengthsBuffer(frames),
    );
    return reply == null ? null : _decodePhotoReply(reply);
  }

  Future<WorkerPhotoAndMeta?> compositeFrames({
    required FilmicBridgeService bridge,
    required List<Uint8List> frames,
    required MultiExposureBlendMode blendMode,
    required bool autoEv,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
    required double cropFactor,
  }) async {
    final reqJson = jsonEncode(<String, Object?>{
      'blend_mode': _blendModeToRustSerde(blendMode),
      'auto_ev': autoEv,
      'stock_id': stockIdToRustSerde(stockId),
      'format': _formatToRustSerde(format),
      'quality': quality,
      'crop_factor': cropFactor,
    });
    final reply = await _sendRequest(
      op: FilmicWebWorkerOp.compositeFrames,
      requestJson: reqJson,
      recipeJson: bridge.toJson(recipe),
      buffer: _concatFramesBuffer(frames),
      frameLengths: _packFrameLengthsBuffer(frames),
    );
    return reply == null ? null : _decodePhotoReply(reply);
  }

  Future<Uint8List?> renderFramedPhoto({
    required FilmicBridgeService bridge,
    required Uint8List photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) async {
    final reqJson = jsonEncode(<String, Object?>{
      'spec': _frameSpecToRustSerde(spec),
      'stock_id': stockIdToRustSerde(stockId),
      'format': _formatToRustSerde(format),
      'quality': quality,
    });
    final reply = await _sendRequest(
      op: FilmicWebWorkerOp.renderFramedPhoto,
      requestJson: reqJson,
      recipeJson: bridge.toJson(recipe),
      buffer: Uint8List.fromList(photoBytes).buffer.toJS,
    );
    return reply == null ? null : _extractBytes(reply, _WorkerWireKeys.bytes);
  }

  Future<CustomLutSummary?> parseCustomCubeLut(String cubeText) async {
    final reply = await _sendRequest(
      op: FilmicWebWorkerOp.parseCustomLut,
      cubeText: cubeText,
    );
    final raw = _extractJsonString(reply);
    if (raw == null) return null;
    final map = requireJsonObject(jsonDecode(raw), 'parseCustomLut reply');
    return CustomLutSummary(
      title: map['title'] as String? ?? '',
      dimension: (map['dimension'] as num?)?.toInt() ?? 0,
      latticePoints: (map['lattice_points'] as num?)?.toInt() ?? 0,
      domainMin: _toFloat32List(map['domain_min']),
      domainMax: _toFloat32List(map['domain_max']),
    );
  }

  static String? _extractJsonString(JSObject? reply) {
    if (reply == null) return null;
    final val = reply.getProperty<JSAny?>(_WorkerWireKeys.json.toJS);
    return (val != null && val.isA<JSString>())
        ? (val as JSString).toDart
        : null;
  }

  static Map<String, Object?> requireJsonObject(Object? raw, String context) {
    if (raw is Map<String, Object?>) return raw;
    if (raw is Map<Object?, Object?>) {
      return <String, Object?>{
        for (final entry in raw.entries) entry.key.toString(): entry.value,
      };
    }
    throw FormatException('Expected JSON object for $context');
  }

  static Uint8List _extractBytes(JSObject obj, String field) {
    final prop = obj.getProperty<JSAny?>(field.toJS);
    if (prop == null || !prop.isA<JSArrayBuffer>()) return Uint8List(0);
    return (prop as JSArrayBuffer).toDart.asUint8List();
  }

  static WorkerPhotoAndMeta _decodePhotoReply(JSObject reply) =>
      _decodePhotoReplyWithViewfinderMeta(reply).photo;

  static ({
    WorkerPhotoAndMeta photo,
    RangefinderPatchState? patchState,
    AfTrackingUpdate? afTrackingUpdate,
  })
  _decodePhotoReplyWithViewfinderMeta(JSObject reply) {
    final metaJsonVal = reply.getProperty<JSAny?>(
      _WorkerWireKeys.metaJson.toJS,
    );
    final metaMap = requireJsonObject(
      jsonDecode((metaJsonVal! as JSString).toDart),
      'worker photo metaJson',
    );
    final rawDngBytes = _extractBytes(reply, _WorkerWireKeys.dngBytes);
    final hasDng = metaMap['has_dng'] == true && rawDngBytes.isNotEmpty;
    final rawMetaRaw = metaMap['raw_metadata'];
    final patchRaw = metaMap['patch_state'];
    final afRaw = metaMap['af_tracking_update'];
    return (
      photo: (
        developed: rust_api.DevelopedPhotoResult(
          width: (metaMap['width'] as num).toInt(),
          height: (metaMap['height'] as num).toInt(),
          jpegBytes: _extractBytes(reply, _WorkerWireKeys.jpegBytes),
          previewBmpBytes: _extractBytes(
            reply,
            _WorkerWireKeys.previewBmpBytes,
          ),
          ungradedBmpBytes: _extractBytes(
            reply,
            _WorkerWireKeys.ungradedBmpBytes,
          ),
          dngBytes: hasDng ? rawDngBytes : null,
          scopes: decodeScopesMap(
            requireJsonObject(metaMap['scopes'], 'worker photo scopes'),
          ),
          executionBackend:
              metaMap['execution_backend'] as String? ?? 'WebWorker',
          processingTimeMs:
              (metaMap['processing_time_ms'] as num?)?.toDouble() ?? 0.0,
        ),
        metadata: rawMetaRaw is Map<Object?, Object?>
            ? _decodeRawMetadata(
                requireJsonObject(rawMetaRaw, 'worker raw_metadata'),
              )
            : null,
      ),
      patchState: patchRaw is Map<Object?, Object?>
          ? _decodeRangefinderPatch(
              requireJsonObject(patchRaw, 'worker patch_state'),
            )
          : null,
      afTrackingUpdate: afRaw is Map<Object?, Object?>
          ? decodeAfTrackingUpdate(
              requireJsonObject(afRaw, 'worker af_tracking_update'),
            )
          : null,
    );
  }

  static RangefinderPatchState _decodeRangefinderPatch(
    Map<String, Object?> m,
  ) => RangefinderPatchState(
    offsetNorm: (m['offset_norm']! as num).toDouble(),
    currentSharpness: (m['current_sharpness']! as num).toDouble(),
    peakSharpness: (m['peak_sharpness']! as num).toDouble(),
    aligned: m['aligned'] == true,
  );

  static AfTrackingUpdate decodeAfTrackingUpdate(Map<String, Object?> m) =>
      AfTrackingUpdate(
        mode: switch (m['mode'] as String?) {
          'FacePriority' => AfTrackingMode.facePriority,
          'ObjectTracking' => AfTrackingMode.objectTracking,
          'FaceAndObject' => AfTrackingMode.faceAndObject,
          _ => AfTrackingMode.off,
        },
        subjectKind: switch (m['subject_kind'] as String?) {
          'Face' => TrackedSubjectKind.face,
          'Object' => TrackedSubjectKind.object,
          _ => TrackedSubjectKind.none,
        },
        trackingLocked: m['tracking_locked'] == true,
        centerXNorm: (m['center_x_norm']! as num).toDouble(),
        centerYNorm: (m['center_y_norm']! as num).toDouble(),
        widthNorm: (m['width_norm']! as num).toDouble(),
        heightNorm: (m['height_norm']! as num).toDouble(),
        confidence: (m['confidence']! as num).toDouble(),
        estimatedDistanceM: (m['estimated_distance_m']! as num).toDouble(),
      );

  static Map<String, Object?>? afRequestToRustMap(AfTrackingRequest? request) {
    if (request == null) return null;
    return <String, Object?>{
      'mode': switch (request.mode) {
        AfTrackingMode.off => 'Off',
        AfTrackingMode.facePriority => 'FacePriority',
        AfTrackingMode.objectTracking => 'ObjectTracking',
        AfTrackingMode.faceAndObject => 'FaceAndObject',
      },
      'width': request.width,
      'height': request.height,
      'hardware_faces': <Map<String, Object?>>[
        for (final face in request.hardwareFaces)
          <String, Object?>{
            'center_x_norm': face.centerXNorm,
            'center_y_norm': face.centerYNorm,
            'width_norm': face.widthNorm,
            'height_norm': face.heightNorm,
            'confidence': face.confidence,
          },
      ],
      'has_anchor_point': request.hasAnchorPoint,
      'anchor_x_norm': request.anchorXNorm,
      'anchor_y_norm': request.anchorYNorm,
      'has_previous_track': request.hasPreviousTrack,
      'prev_center_x_norm': request.prevCenterXNorm,
      'prev_center_y_norm': request.prevCenterYNorm,
      'prev_width_norm': request.prevWidthNorm,
      'prev_height_norm': request.prevHeightNorm,
    };
  }

  static String scenePresetToRustSerde(SyntheticScenePreset scene) =>
      switch (scene) {
        SyntheticScenePreset.colorCheckerStudio => 'ColorCheckerStudio',
        SyntheticScenePreset.neonNightStreet => 'NeonNightStreet',
        SyntheticScenePreset.goldenHourPortrait => 'GoldenHourPortrait',
        SyntheticScenePreset.highContrastArchitecture =>
          'HighContrastArchitecture',
        SyntheticScenePreset.monochromeStillLife => 'MonochromeStillLife',
      };

  static Uint32List _toUint32List(Object? raw) {
    if (raw is! List<Object?>) return Uint32List(0);
    final out = Uint32List(raw.length);
    for (var i = 0; i < raw.length; i++) {
      out[i] = (raw[i]! as num).toInt();
    }
    return out;
  }

  static Uint16List _toUint16List(Object? raw) {
    if (raw is! List<Object?>) return Uint16List(0);
    final out = Uint16List(raw.length);
    for (var i = 0; i < raw.length; i++) {
      out[i] = (raw[i]! as num).toInt();
    }
    return out;
  }

  static Float32List _toFloat32List(Object? raw) {
    if (raw is! List<Object?>) return Float32List(0);
    final out = Float32List(raw.length);
    for (var i = 0; i < raw.length; i++) {
      out[i] = (raw[i]! as num).toDouble();
    }
    return out;
  }

  static FrameScopes decodeScopesMap(Map<String, Object?> m) {
    final colsRaw = m['waveform_columns'] is List<Object?>
        ? m['waveform_columns']! as List<Object?>
        : const <Object?>[];
    final cols = <WaveformColumn>[
      for (final item in colsRaw)
        if (item is Map<Object?, Object?>)
          () {
            final col = requireJsonObject(item, 'waveform_column');
            return WaveformColumn(
              xNorm: (col['x_norm']! as num).toDouble(),
              minIre: (col['min_ire']! as num).toDouble(),
              p10Ire: (col['p10_ire']! as num).toDouble(),
              medianIre: (col['median_ire']! as num).toDouble(),
              p90Ire: (col['p90_ire']! as num).toDouble(),
              maxIre: (col['max_ire']! as num).toDouble(),
              meanRIre: (col['mean_r_ire']! as num).toDouble(),
              meanGIre: (col['mean_g_ire']! as num).toDouble(),
              meanBIre: (col['mean_b_ire']! as num).toDouble(),
            );
          }(),
    ];
    return FrameScopes(
      lumaHistogram: _toUint32List(m['luma_histogram']),
      redHistogram: _toUint32List(m['red_histogram']),
      greenHistogram: _toUint32List(m['green_histogram']),
      blueHistogram: _toUint32List(m['blue_histogram']),
      waveformColumns: cols,
      shadowClippingRatio: (m['shadow_clipping_ratio']! as num).toDouble(),
      highlightClippingRatio: (m['highlight_clipping_ratio']! as num)
          .toDouble(),
      meanLumaIre: (m['mean_luma_ire']! as num).toDouble(),
      dynamicRangeStops: (m['dynamic_range_stops']! as num).toDouble(),
      focusSharpnessScore: (m['focus_sharpness_score']! as num).toDouble(),
      estimatedTemperatureK: (m['estimated_temperature_k']! as num).toDouble(),
      estimatedTint: (m['estimated_tint']! as num).toDouble(),
      vectorscopeBins: _toFloat32List(m['vectorscope_bins']),
      rgbParadeBins: _toFloat32List(m['rgb_parade_bins']),
    );
  }

  static rust_api.RawMetadataInfo _decodeRawMetadata(Map<String, Object?> m) =>
      rust_api.RawMetadataInfo(
        make: m['make'] as String? ?? '',
        model: m['model'] as String? ?? '',
        width: (m['width']! as num).toInt(),
        height: (m['height']! as num).toInt(),
        cfaPattern: m['cfa_pattern'] as String? ?? '',
        wbCoeffs: _toFloat32List(m['wb_coeffs']),
        blackLevels: _toUint16List(m['black_levels']),
        whiteLevels: _toUint16List(m['white_levels']),
      );

  static String? stockIdToRustSerde(FilmStockId? stockId) => switch (stockId) {
    null => null,
    FilmStockId.standard => 'Standard',
    FilmStockId.fadedNewsprint => 'FadedNewsprint',
    FilmStockId.sundayMorning => 'SundayMorning',
    FilmStockId.ironAndSilver => 'IronAndSilver',
    FilmStockId.nostalgicSun => 'NostalgicSun',
    FilmStockId.vivid400 => 'Vivid400',
    FilmStockId.golden200 => 'Golden200',
    FilmStockId.classicBw => 'ClassicBw',
    FilmStockId.chrome64 => 'Chrome64',
    FilmStockId.tungsten800T => 'Tungsten800T',
    FilmStockId.compactCcd => 'CompactCcd',
    FilmStockId.streetNeg => 'StreetNeg',
  };

  static String _formatToRustSerde(PhotoDeliveryFormat format) =>
      switch (format) {
        PhotoDeliveryFormat.jpeg => 'Jpeg',
        PhotoDeliveryFormat.webp => 'Webp',
        PhotoDeliveryFormat.jxl => 'Jxl',
      };

  static String _blendModeToRustSerde(MultiExposureBlendMode mode) =>
      switch (mode) {
        MultiExposureBlendMode.additive => 'Additive',
        MultiExposureBlendMode.average => 'Average',
        MultiExposureBlendMode.darken => 'Darken',
        MultiExposureBlendMode.lighten => 'Lighten',
        MultiExposureBlendMode.screen => 'Screen',
        MultiExposureBlendMode.multiply => 'Multiply',
        MultiExposureBlendMode.photometric => 'Photometric',
      };

  static Map<String, Object?> _frameSpecToRustSerde(PhotoFrameSpec spec) =>
      <String, Object?>{
        'style': switch (spec.style) {
          PhotoFrameStyle.none => 'None',
          PhotoFrameStyle.galleryWhite => 'GalleryWhite',
          PhotoFrameStyle.obsidianMatte => 'ObsidianMatte',
          PhotoFrameStyle.instantCaption => 'InstantCaption',
          PhotoFrameStyle.filmRebate35Mm => 'FilmRebate35mm',
        },
        'film_simulation': spec.filmSimulation,
        'stock_code': spec.stockCode,
        'focal_length_mm': spec.focalLengthMm,
        'aperture_f_number': spec.apertureFNumber,
        'shutter_speed_s': spec.shutterSpeedS,
        'iso': spec.iso,
        'caption_label': spec.captionLabel,
        'show_film_simulation': spec.showFilmSimulation,
        'show_exposure_metadata': spec.showExposureMetadata,
        'show_caption_label': spec.showCaptionLabel,
      };
}
