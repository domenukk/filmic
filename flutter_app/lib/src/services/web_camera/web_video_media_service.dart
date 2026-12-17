import 'dart:async';
import 'dart:convert';
import 'dart:js_interop';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../camera_feed_web_interop.dart';
import '../filmic_capture_worker_web.dart' show activeWebCustomLutCubeText;
import '../hardware_camera_models.dart';
import '../video_recording_models.dart';
import 'web_video_grade_pool.dart';
import 'web_video_media_interop.dart';
import 'web_video_recorder_service.dart';
import 'web_video_render_worker.dart';

const String _canvasContext2d = '2d';
const String _mp4MimeType = 'video/mp4';
const String _webmMimeToken = 'webm';
const String _preloadAuto = 'auto';
const String _audioStateSuspended = 'suspended';

const int _defaultWebVideoFps = 24;
const int _defaultPosterMaxEdge = 720;
const int _maxDevelopLongEdge = 1280;
const int _maxProbeSliceBytes = 256 * 1024;
const int _minVideoEdge = 2;
const int _minDurationMs = 33;
const int _defaultDurationFallbackMs = 1000;
const int _metadataTimeoutSeconds = 10;
const int _infinityDurationSeekSeconds = 2;
const int _seekTimeoutSeconds = 4;
const int _audioResumeTimeoutSeconds = 2;
const int _recorderTimesliceMs = 200;
const int _recorderStopTimeoutMs = 2500;
const int _defaultDevelopVideoBitrateBps = 10000000;
const int _maxAudioChannels = 8;
const int _minStretchSampleRateHz = 8000;
const int _maxStretchSampleRateHz = 192000;
const int _offlineDecodeDummyChannels = 2;
const int _offlineDecodeDummyFrames = 1;
const int _offlineDecodeDefaultRateHz = 48000;
const double _infinityProbeSeekSec = 1.0e7;
const double _posterProbeFraction = 0.1;
const double _posterProbeMaxSec = 0.1;
const double _progressAfterAudio = 0.12;
const double _progressAfterFrames = 0.94;
const double _minTrimSpanSec = 0.05;

/// Browser video development output paired with actual encoded geometry/timing.
final class WebDevelopedVideoResult {
  const WebDevelopedVideoResult({
    required this.clip,
    required this.width,
    required this.height,
    required this.fps,
    required this.durationMs,
  });

  final DevelopedVideoClip clip;
  final int width;
  final int height;
  final int fps;
  final int durationMs;
}

final class _ParsedWebTrimRange {
  const _ParsedWebTrimRange({
    required this.startMs,
    required this.endMs,
    required this.playbackSpeed,
    required this.hasCustomSpeed,
  });

  final int startMs;
  final int? endMs;
  final double playbackSpeed;
  final bool hasCustomSpeed;

  factory _ParsedWebTrimRange.fromRecipeJson(String recipeJson) {
    if (!hasWasmVideoMediaBindings()) {
      return _fallbackParseTrim(recipeJson);
    }
    final raw = wasmParseVideoTrimRangeJson(recipeJson);
    final decoded = jsonDecode(raw) as Map<String, Object?>;
    final startMs = (decoded['start_ms'] as num?)?.toInt() ?? 0;
    final endMs = (decoded['end_ms'] as num?)?.toInt();
    final speed = (decoded['playback_speed'] as num?)?.toDouble() ?? 1.0;
    final hasCustom = decoded['has_custom_speed'] == true;
    return _ParsedWebTrimRange(
      startMs: startMs < 0 ? 0 : startMs,
      endMs: endMs,
      playbackSpeed: speed.isFinite && speed > 0 ? speed : 1.0,
      hasCustomSpeed: hasCustom,
    );
  }

  static _ParsedWebTrimRange _fallbackParseTrim(String recipeJson) {
    try {
      final decoded = jsonDecode(recipeJson);
      if (decoded is Map<String, Object?>) {
        final startMs = (decoded['video_trim_start_ms'] as num?)?.toInt() ?? 0;
        final endMs = (decoded['video_trim_end_ms'] as num?)?.toInt();
        final rawSpeed =
            (decoded['video_playback_speed'] as num?)?.toDouble() ?? 1.0;
        final speed =
            rawSpeed.isFinite && rawSpeed > 0 ? rawSpeed.clamp(0.25, 4.0) : 1.0;
        return _ParsedWebTrimRange(
          startMs: startMs < 0 ? 0 : startMs,
          endMs: endMs != null && endMs > startMs ? endMs : null,
          playbackSpeed: speed,
          hasCustomSpeed: (speed - 1.0).abs() > 1e-3,
        );
      }
    } on Object catch (err) {
      debugPrint('[WebVideoMediaService] fallback trim parse note: $err');
    }
    return const _ParsedWebTrimRange(
      startMs: 0,
      endMs: null,
      playbackSpeed: 1.0,
      hasCustomSpeed: false,
    );
  }
}

final class _LoadedWebVideo {
  const _LoadedWebVideo({
    required this.element,
    required this.width,
    required this.height,
    required this.durationSec,
  });

  final web.HTMLVideoElement element;
  final int width;
  final int height;
  final double durationSec;

  void dispose() {
    element.pause();
    element.removeAttribute('src');
    element.load();
  }
}

final class _DecodedTrimmedAudio {
  const _DecodedTrimmedAudio({
    required this.interleaved,
    required this.sampleRateHz,
    required this.channels,
  });

  final Float32List interleaved;
  final int sampleRateHz;
  final int channels;
}

final class _DevelopCancelledException implements Exception {
  const _DevelopCancelledException(this.jobId);
  final String jobId;

  @override
  String toString() => 'Web video development cancelled ($jobId)';
}

/// Browser video inspection, crisp HD scrub-frame extraction, and isolated
/// off-main-thread video development (dedicated Web Worker SIMD128 film-stock
/// grading + `tonband` audio time-stretching + WebCodecs H.264/AAC fast-start
/// `.mp4` muxing, with `captureStream(0)` manual-step fallback).
class WebVideoMediaService {
  final Map<String, double> _progressByJobId = <String, double>{};
  final Set<String> _cancelledJobIds = <String>{};
  final Map<String, WebVideoRenderWorker> _activeWorkersByJobId =
      <String, WebVideoRenderWorker>{};
  final Map<String, WebVideoCpuGradePool> _activeGradePoolsByJobId =
      <String, WebVideoCpuGradePool>{};

  bool get isSupported => hasBrowserVideoDevelopSupport();

  double? progressForJob(String jobId) => _progressByJobId[jobId];

  void cancelJob(String jobId) {
    if (_progressByJobId.containsKey(jobId)) {
      _cancelledJobIds.add(jobId);
    }
    _activeGradePoolsByJobId.remove(jobId)?.dispose();
    _activeWorkersByJobId.remove(jobId)?.dispose();
  }

  /// Captures an immediate crisp BMP poster directly from a live `<video>`
  /// element (up to [maxEdge]) without falling back to the `256px` scope readback.
  static Uint8List captureImmediateElementBmp(
    web.HTMLVideoElement video, {
    int maxEdge = _defaultPosterMaxEdge,
  }) {
    if (!hasWasmVideoMediaBindings() ||
        video.readyState < 2 ||
        video.videoWidth <= 0 ||
        video.videoHeight <= 0) {
      return Uint8List(0);
    }
    try {
      final (outW, outH) = _scaledEvenDims(
        video.videoWidth,
        video.videoHeight,
        maxEdge,
      );
      final canvas = web.HTMLCanvasElement()
        ..width = outW
        ..height = outH;
      final ctx = _openCanvas2d(canvas);
      if (ctx == null) {
        return Uint8List(0);
      }
      return _captureCanvasBmp(video, ctx, outW, outH);
    } on Object catch (err) {
      debugPrint(
          '[WebVideoMediaService] captureImmediateElementBmp note: $err');
      return Uint8List(0);
    }
  }

  /// Inspects a browser `blob:` / `http(s):` video URL using an offscreen
  /// `<video>` element and returns real dimensions, finite duration (including
  /// WebM `Infinity` duration recovery), crisp BMP poster thumbnail, and ISO BMFF
  /// `HLG10` / `Apple Log` transfer metadata.
  Future<RecoveredVideoClipInspection> inspectVideoClip(
    String videoUrl, {
    int posterMaxEdge = _defaultPosterMaxEdge,
  }) async {
    final trimmed = videoUrl.trim();
    if (trimmed.isEmpty) {
      return RecoveredVideoClipInspection.invalid();
    }
    _LoadedWebVideo? loaded;
    try {
      loaded = await _loadVideoElement(trimmed);
      if (loaded == null || loaded.width <= 0 || loaded.height <= 0) {
        return RecoveredVideoClipInspection.invalid();
      }
      final durationMs = loaded.durationSec.isFinite && loaded.durationSec > 0
          ? (loaded.durationSec * 1000.0).round().clamp(_minDurationMs, 3600000)
          : _defaultDurationFallbackMs;
      final probeTimeSec = loaded.durationSec.isFinite && loaded.durationSec > 0
          ? math.min(
              _posterProbeMaxSec, loaded.durationSec * _posterProbeFraction)
          : 0.0;
      Uint8List posterBmp = Uint8List(0);
      if (hasWasmVideoMediaBindings()) {
        final (outW, outH) = _scaledEvenDims(
          loaded.width,
          loaded.height,
          posterMaxEdge,
        );
        final canvas = web.HTMLCanvasElement()
          ..width = outW
          ..height = outH;
        final ctx = _openCanvas2d(canvas);
        if (ctx != null) {
          await _seekVideo(loaded.element, probeTimeSec);
          posterBmp = _captureCanvasBmp(loaded.element, ctx, outW, outH);
        }
      }
      final logSource = await _probeContainerLogSource(trimmed);
      return RecoveredVideoClipInspection(
        valid: true,
        width: loaded.width,
        height: loaded.height,
        fps: _defaultWebVideoFps,
        durationMs: durationMs,
        posterBmpBytes: posterBmp,
        is10BitLog: logSource != HardwareLogSource.none,
        logSource: logSource,
      );
    } on Object catch (err, st) {
      debugPrint('[WebVideoMediaService] inspectVideoClip failed: $err\n$st');
      return RecoveredVideoClipInspection.invalid();
    } finally {
      loaded?.dispose();
    }
  }

  /// Extracts a single BMP frame at [timeMs] scaled within [maxEdge].
  Future<Uint8List?> extractVideoFrameAtMs({
    required String videoUrl,
    required int timeMs,
    int maxEdge = 1080,
  }) async {
    final trimmed = videoUrl.trim();
    if (trimmed.isEmpty || !hasWasmVideoMediaBindings()) {
      return null;
    }
    _LoadedWebVideo? loaded;
    try {
      loaded = await _loadVideoElement(trimmed);
      if (loaded == null) {
        return null;
      }
      final (outW, outH) =
          _scaledEvenDims(loaded.width, loaded.height, maxEdge);
      final canvas = web.HTMLCanvasElement()
        ..width = outW
        ..height = outH;
      final ctx = _openCanvas2d(canvas);
      if (ctx == null) {
        return null;
      }
      final maxSec = loaded.durationSec > 0 ? loaded.durationSec : 0.0;
      final targetSec = (timeMs / 1000.0).clamp(0.0, maxSec);
      await _seekVideo(loaded.element, targetSec);
      final bmp = _captureCanvasBmp(loaded.element, ctx, outW, outH);
      return bmp.isEmpty ? null : bmp;
    } on Object catch (err, st) {
      debugPrint(
          '[WebVideoMediaService] extractVideoFrameAtMs failed: $err\n$st');
      return null;
    } finally {
      loaded?.dispose();
    }
  }

  /// Extracts [frameCount] evenly spaced BMP scrub thumbnails reusing one offscreen `<video>`.
  Future<List<Uint8List>> extractVideoScrubFrames({
    required String videoUrl,
    int frameCount = 16,
    int maxEdge = _defaultPosterMaxEdge,
  }) async {
    final trimmed = videoUrl.trim();
    if (trimmed.isEmpty || frameCount <= 0 || !hasWasmVideoMediaBindings()) {
      return const <Uint8List>[];
    }
    _LoadedWebVideo? loaded;
    try {
      loaded = await _loadVideoElement(trimmed);
      if (loaded == null) {
        return const <Uint8List>[];
      }
      final (outW, outH) =
          _scaledEvenDims(loaded.width, loaded.height, maxEdge);
      final canvas = web.HTMLCanvasElement()
        ..width = outW
        ..height = outH;
      final ctx = _openCanvas2d(canvas);
      if (ctx == null) {
        return const <Uint8List>[];
      }
      final safeSpan = math.max(0.0, loaded.durationSec - 0.02);
      final frames = <Uint8List>[];
      for (var i = 0; i < frameCount; i++) {
        final frac = frameCount == 1 ? 0.0 : i / (frameCount - 1);
        await _seekVideo(loaded.element, frac * safeSpan);
        final bmp = _captureCanvasBmp(loaded.element, ctx, outW, outH);
        if (bmp.isNotEmpty) {
          frames.add(bmp);
        }
        await Future<void>.delayed(Duration.zero);
      }
      return frames;
    } on Object catch (err, st) {
      debugPrint(
          '[WebVideoMediaService] extractVideoScrubFrames failed: $err\n$st');
      return const <Uint8List>[];
    } finally {
      loaded?.dispose();
    }
  }

  /// Develops a browser video clip end-to-end inside an isolated dedicated Web Worker.
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String recipeJson,
    required String stockName,
    required void Function(String url) onTrackBlobUrl,
    HardwareLogSource logSource = HardwareLogSource.none,
    int maxLongEdge = _maxDevelopLongEdge,
  }) async {
    final result = await developVideoClipDetailed(
      jobId: jobId,
      sourcePath: sourcePath,
      recipeJson: recipeJson,
      stockName: stockName,
      onTrackBlobUrl: onTrackBlobUrl,
      logSource: logSource,
      maxLongEdge: maxLongEdge,
    );
    return result.clip;
  }

  /// Develops [sourcePath] off the UI thread in a dedicated Web Worker:
  /// 1. Decodes trimmed audio via autoplay-exempt `OfflineAudioContext`.
  /// 2. Spawns an isolated [WebVideoRenderWorker] with its own WASM linear memory
  ///    & custom `.cube` LUT state (zero contention with live preview or Film Lab).
  /// 3. Time-stretches audio off-thread via `tonband` (`AudioStretchSession`).
  /// 4. Streams video frames one-by-one (`O(1)` pixel RAM, zero 96 MB truncation)
  ///    into SIMD128 Rust grading + WebCodecs H.264/AAC -> fast-start `video/mp4`,
  ///    falling back to `captureStream(0)` manual-frame `MediaRecorder` only when
  ///    WebCodecs is unavailable.
  Future<WebDevelopedVideoResult> developVideoClipDetailed({
    required String jobId,
    required String sourcePath,
    required String recipeJson,
    required String stockName,
    required void Function(String url) onTrackBlobUrl,
    HardwareLogSource logSource = HardwareLogSource.none,
    int maxLongEdge = _maxDevelopLongEdge,
  }) async {
    if (!isSupported) {
      throw const HardwareCaptureUnavailableException(
        'Browser video development requires WebCodecs or MediaRecorder plus WASM support',
      );
    }
    final cleanUrl = sourcePath.trim().split('#').first;
    if (cleanUrl.isEmpty) {
      throw const HardwareCaptureUnavailableException(
        'Source video URL is empty',
      );
    }
    final sw = Stopwatch()..start();
    _cancelledJobIds.remove(jobId);
    _progressByJobId[jobId] = 0.0;
    _LoadedWebVideo? loaded;
    WebVideoRenderWorker? renderWorker;
    WebVideoCpuGradePool? cpuPool;
    try {
      final trim = _ParsedWebTrimRange.fromRecipeJson(recipeJson);
      loaded = await _loadVideoElement(cleanUrl);
      if (loaded == null || loaded.width <= 0 || loaded.height <= 0) {
        throw HardwareCaptureFailedException(
          code: 'web_video_decode_failed',
          message: 'Failed to decode browser video source ($cleanUrl)',
        );
      }
      _throwIfCancelled(jobId);

      final srcDurationSec = loaded.durationSec > _minTrimSpanSec
          ? loaded.durationSec
          : _defaultDurationFallbackMs / 1000.0;
      final startSec = (trim.startMs / 1000.0)
          .clamp(0.0, math.max(0.0, srcDurationSec - _minTrimSpanSec))
          .toDouble();
      final rawEndSec =
          trim.endMs != null ? trim.endMs! / 1000.0 : srcDurationSec;
      final endSec = rawEndSec
          .clamp(startSec + _minTrimSpanSec, srcDurationSec)
          .toDouble();
      final trimmedSpanSec = math.max(_minTrimSpanSec, endSec - startSec);
      final outDurationSec =
          math.max(_minTrimSpanSec, trimmedSpanSec / trim.playbackSpeed);

      final (outW, outH) = _scaledEvenDims(
        loaded.width,
        loaded.height,
        maxLongEdge,
      );
      const targetFps = _defaultWebVideoFps;
      final frameCount = math.max(1, (outDurationSec * targetFps).round());
      final effectiveRecipeJson = _withTotalFrames(recipeJson, frameCount);

      final decodedAudio = await _decodeTrimmedAudioInterleaved(
        sourceUrl: cleanUrl,
        startSec: startSec,
        endSec: endSec,
      );
      _throwIfCancelled(jobId);

      renderWorker = WebVideoRenderWorker.trySpawn();
      if (renderWorker == null) {
        throw const HardwareCaptureUnavailableException(
          'Dedicated Web Worker unavailable for browser video development',
        );
      }
      _activeWorkersByJobId[jobId] = renderWorker;

      final customLutText = activeWebCustomLutCubeText();
      final initResult = await renderWorker.initSession(
        width: outW,
        height: outH,
        fps: targetFps,
        bitrateBps: _defaultDevelopVideoBitrateBps,
        orientationDegrees: 0,
        recipeJson: effectiveRecipeJson,
        stockName: stockName,
        logSourceWire: logSource.wire,
        customLutCubeText: customLutText,
        trimmedInterleavedAudio: decodedAudio?.interleaved,
        audioSampleRateHz: decodedAudio?.sampleRateHz ?? 0,
        audioChannels: decodedAudio?.channels ?? 0,
        playbackSpeed: trim.playbackSpeed,
        hasCustomSpeed: trim.hasCustomSpeed,
      );
      _throwIfCancelled(jobId);
      _progressByJobId[jobId] = _progressAfterAudio;

      final decodeCanvas = web.HTMLCanvasElement()
        ..width = outW
        ..height = outH;
      final decodeCtx = _openCanvas2d(decodeCanvas);
      if (decodeCtx == null) {
        throw const HardwareCaptureUnavailableException(
          'Canvas 2D context unavailable for browser video frame extraction',
        );
      }

      if (initResult.mode == WebVideoRenderBackendMode.webCodecsMp4) {
        if (initResult.gradeBackend == WebVideoGradeBackend.cpuWasm) {
          final targetWorkers = recommendedCpuGradePoolSize(
            hardwareConcurrency: browserHardwareConcurrency(),
            frameCount: frameCount,
          );
          cpuPool = await WebVideoCpuGradePool.tryStart(
            targetWorkers: targetWorkers,
            width: outW,
            height: outH,
            recipeJson: effectiveRecipeJson,
            stockName: stockName,
            logSourceWire: logSource.wire,
            customLutCubeText: customLutText,
          );
          if (cpuPool != null) {
            _activeGradePoolsByJobId[jobId] = cpuPool;
          }
          _throwIfCancelled(jobId);
        }
        debugPrint(
          '[WebVideoMediaService] job=$jobId backend=${initResult.gradeBackend.name}'
          '${initResult.gpuBackendName.isNotEmpty ? ' (${initResult.gpuBackendName})' : ''}'
          '${cpuPool != null ? ' pool=${cpuPool.workerCount}w' : ''}'
          ' audio=${initResult.audioCodec.name} ${outW}x$outH $frameCount frames',
        );
        final activeVideo = loaded;
        final posterBmp = await pumpWebCodecsMp4Frames(
          frameCount: frameCount,
          renderWorker: renderWorker,
          cpuPool: cpuPool,
          checkCancelled: () => _throwIfCancelled(jobId),
          extractFrame: (int i) async {
            final frac = frameCount == 1 ? 0.0 : i / (frameCount - 1);
            final srcSec = (startSec + frac * trimmedSpanSec)
                .clamp(startSec, math.max(startSec, endSec - 0.005))
                .toDouble();
            await _seekVideo(activeVideo.element, srcSec);
            return _extractOwnedFrameRgbaBuffer(
              activeVideo.element,
              decodeCtx,
              outW,
              outH,
            );
          },
          onFrameEncoded: (int completedCount) {
            _progressByJobId[jobId] = _progressAfterAudio +
                (completedCount / frameCount) *
                    (_progressAfterFrames - _progressAfterAudio);
          },
        );
        _activeGradePoolsByJobId.remove(jobId);
        cpuPool?.dispose();
        cpuPool = null;
        loaded.dispose();
        loaded = null;
        _throwIfCancelled(jobId);

        final mp4Bytes = await renderWorker.finalizeMp4();
        if (mp4Bytes.isEmpty) {
          throw const HardwareCaptureFailedException(
            code: 'web_video_empty_mp4',
            message: 'Off-thread MP4 muxer returned empty output',
          );
        }
        final outBlob = web.Blob(
          <JSAny>[mp4Bytes.toJS].toJS,
          web.BlobPropertyBag(type: _mp4MimeType),
        );
        final outBlobUrl = web.URL.createObjectURL(outBlob);
        onTrackBlobUrl(outBlobUrl);
        _progressByJobId[jobId] = 1.0;
        sw.stop();
        return WebDevelopedVideoResult(
          clip: DevelopedVideoClip(
            videoFilePath: outBlobUrl,
            frames: frameCount,
            elapsed: sw.elapsed,
            posterBmpBytes: posterBmp,
          ),
          width: outW,
          height: outH,
          fps: targetFps,
          durationMs: math.max(
            _minDurationMs,
            (outDurationSec * 1000.0).round(),
          ),
        );
      }

      // Fallback path when WebCodecs H.264/AAC is unavailable: frames are still
      // graded 100% inside the dedicated Web Worker and streamed one-by-one via
      // manual `captureStream(0)` without buffering 96 MB of JPEG blobs.
      final fallbackOut = await _streamWorkerGradedFramesViaMediaRecorder(
        jobId: jobId,
        loadedVideo: loaded,
        decodeCtx: decodeCtx,
        renderWorker: renderWorker,
        initResult: initResult,
        startSec: startSec,
        endSec: endSec,
        trimmedSpanSec: trimmedSpanSec,
        outDurationSec: outDurationSec,
        width: outW,
        height: outH,
        fps: targetFps,
        frameCount: frameCount,
      );
      loaded.dispose();
      loaded = null;
      onTrackBlobUrl(fallbackOut.blobUrl);
      _progressByJobId[jobId] = 1.0;
      sw.stop();
      return WebDevelopedVideoResult(
        clip: DevelopedVideoClip(
          videoFilePath: fallbackOut.blobUrl,
          frames: frameCount,
          elapsed: sw.elapsed,
          posterBmpBytes: fallbackOut.posterBmp,
        ),
        width: outW,
        height: outH,
        fps: targetFps,
        durationMs: math.max(
          _minDurationMs,
          (outDurationSec * 1000.0).round(),
        ),
      );
    } finally {
      loaded?.dispose();
      _activeGradePoolsByJobId.remove(jobId);
      cpuPool?.dispose();
      _activeWorkersByJobId.remove(jobId);
      renderWorker?.dispose();
      _progressByJobId.remove(jobId);
      _cancelledJobIds.remove(jobId);
    }
  }

  void _throwIfCancelled(String jobId) {
    if (_cancelledJobIds.contains(jobId)) {
      throw _DevelopCancelledException(jobId);
    }
  }

  static JSArrayBuffer _extractOwnedFrameRgbaBuffer(
    web.HTMLVideoElement video,
    web.CanvasRenderingContext2D ctx,
    int width,
    int height,
  ) {
    JsCanvasContext2D(ctx as JSObject)
        .drawImageScaled(video, 0, 0, width, height);
    final imgData = ctx.getImageData(0, 0, width, height);
    final clamped = imgData.data.toDart;
    if (clamped.offsetInBytes == 0 &&
        clamped.lengthInBytes == clamped.buffer.lengthInBytes) {
      return clamped.buffer.toJS;
    }
    final copy = Uint8List.fromList(Uint8List.sublistView(clamped));
    return copy.buffer.toJS;
  }

  static String _withTotalFrames(String recipeJson, int totalFrames) {
    final trimmed = recipeJson.trim();
    if (trimmed.isEmpty) {
      return jsonEncode(<String, Object?>{'video_total_frames': totalFrames});
    }
    try {
      final decoded = jsonDecode(trimmed);
      if (decoded is Map<String, Object?>) {
        decoded['video_total_frames'] = totalFrames;
        return jsonEncode(decoded);
      }
    } on Object catch (err) {
      debugPrint('[WebVideoMediaService] recipe JSON decode note: $err');
    }
    return recipeJson;
  }

  static (int, int) _scaledEvenDims(int srcW, int srcH, int maxEdge) {
    final safeSrcW = srcW < _minVideoEdge ? _minVideoEdge : srcW;
    final safeSrcH = srcH < _minVideoEdge ? _minVideoEdge : srcH;
    final safeCap = maxEdge < _minVideoEdge ? _minVideoEdge : maxEdge;
    if (hasWasmVideoMediaBindings()) {
      final dims =
          wasmComputeScaledVideoDimensions(safeSrcW, safeSrcH, safeCap).toDart;
      final w = dims[0] >= _minVideoEdge ? (dims[0] & ~1) : _minVideoEdge;
      final h = dims[1] >= _minVideoEdge ? (dims[1] & ~1) : _minVideoEdge;
      return (w, h);
    }
    final longest = math.max(safeSrcW, safeSrcH);
    final scale = longest > safeCap ? safeCap / longest : 1.0;
    final w = math.max(_minVideoEdge, (safeSrcW * scale).round() & ~1);
    final h = math.max(_minVideoEdge, (safeSrcH * scale).round() & ~1);
    return (w, h);
  }

  static web.CanvasRenderingContext2D? _openCanvas2d(
    web.HTMLCanvasElement canvas,
  ) =>
      canvas.getContext(
        _canvasContext2d,
        <String, Object?>{'willReadFrequently': true}.jsify(),
      ) as web.CanvasRenderingContext2D?;

  static Uint8List _captureCanvasBmp(
    web.HTMLVideoElement video,
    web.CanvasRenderingContext2D ctx,
    int width,
    int height,
  ) {
    JsCanvasContext2D(ctx as JSObject)
        .drawImageScaled(video, 0, 0, width, height);
    final imgData = ctx.getImageData(0, 0, width, height);
    final rgba = Uint8List.sublistView(imgData.data.toDart);
    return wasmEncodeRgba8ToBmp(rgba.toJS, width, height).toDart;
  }

  static Future<HardwareLogSource> _probeContainerLogSource(String url) async {
    if (!hasWasmVideoMediaBindings()) {
      return HardwareLogSource.none;
    }
    try {
      final response = await web.window.fetch(url.split('#').first.toJS).toDart;
      if (!response.ok) {
        return HardwareLogSource.none;
      }
      final blob = await response.blob().toDart;
      if (blob.type.toLowerCase().contains(_webmMimeToken) || blob.size <= 0) {
        return HardwareLogSource.none;
      }
      final headEnd = math.min(blob.size, _maxProbeSliceBytes);
      final headBuf = await blob.slice(0, headEnd).arrayBuffer().toDart;
      final headWire = wasmDetectMp4LogTransfer(
        headBuf.toDart.asUint8List().toJS,
      );
      final headSource = HardwareLogSource.fromWire(headWire);
      if (headSource != HardwareLogSource.none || blob.size <= headEnd) {
        return headSource;
      }
      final tailStart = math.max(headEnd, blob.size - _maxProbeSliceBytes);
      final tailBuf =
          await blob.slice(tailStart, blob.size).arrayBuffer().toDart;
      final tailWire = wasmDetectMp4LogTransfer(
        tailBuf.toDart.asUint8List().toJS,
      );
      return HardwareLogSource.fromWire(tailWire);
    } on Object catch (err) {
      debugPrint('[WebVideoMediaService] Log container probe note: $err');
      return HardwareLogSource.none;
    }
  }

  static Future<_LoadedWebVideo?> _loadVideoElement(String url) async {
    final video = web.HTMLVideoElement()
      ..muted = true
      ..playsInline = true
      ..preload = _preloadAuto
      ..crossOrigin = 'anonymous';
    final ready = Completer<bool>();
    late final JSFunction onMeta;
    late final JSFunction onErr;
    onMeta = ((web.Event _) {
      if (!ready.isCompleted) {
        ready.complete(true);
      }
    }).toJS;
    onErr = ((web.Event _) {
      if (!ready.isCompleted) {
        ready.complete(false);
      }
    }).toJS;
    video.addEventListener('loadedmetadata', onMeta);
    video.addEventListener('error', onErr);
    video.src = url;
    video.load();
    final ok = await ready.future.timeout(
      const Duration(seconds: _metadataTimeoutSeconds),
      onTimeout: () => false,
    );
    video.removeEventListener('loadedmetadata', onMeta);
    video.removeEventListener('error', onErr);
    if (!ok || video.videoWidth <= 0 || video.videoHeight <= 0) {
      video.removeAttribute('src');
      video.load();
      return null;
    }
    var durationSec = video.duration;
    if (!durationSec.isFinite || durationSec <= 0) {
      durationSec = await _resolveInfiniteWebmDuration(video);
    }
    return _LoadedWebVideo(
      element: video,
      width: video.videoWidth,
      height: video.videoHeight,
      durationSec: durationSec.isFinite && durationSec > 0 ? durationSec : 0.0,
    );
  }

  static Future<double> _resolveInfiniteWebmDuration(
    web.HTMLVideoElement video,
  ) async {
    final completer = Completer<double>();
    late final JSFunction onUpdated;
    onUpdated = ((web.Event _) {
      if (video.duration.isFinite &&
          video.duration > 0 &&
          !completer.isCompleted) {
        completer.complete(video.duration);
      }
    }).toJS;
    video.addEventListener('durationchange', onUpdated);
    video.addEventListener('timeupdate', onUpdated);
    video.addEventListener('seeked', onUpdated);
    try {
      video.currentTime = _infinityProbeSeekSec;
      final resolved = await completer.future.timeout(
        const Duration(seconds: _infinityDurationSeekSeconds),
        onTimeout: () => video.duration.isFinite ? video.duration : 0.0,
      );
      await _seekVideo(video, 0.0);
      return resolved;
    } finally {
      video.removeEventListener('durationchange', onUpdated);
      video.removeEventListener('timeupdate', onUpdated);
      video.removeEventListener('seeked', onUpdated);
    }
  }

  static Future<void> _seekVideo(
    web.HTMLVideoElement video,
    double targetSec,
  ) async {
    final clamped = targetSec.isFinite && targetSec > 0 ? targetSec : 0.0;
    if ((video.currentTime - clamped).abs() < 0.001 && video.readyState >= 2) {
      return;
    }
    final completer = Completer<void>();
    late final JSFunction onSeeked;
    late final JSFunction onErr;
    onSeeked = ((web.Event _) {
      if (!completer.isCompleted) {
        completer.complete();
      }
    }).toJS;
    onErr = ((web.Event _) {
      if (!completer.isCompleted) {
        completer.complete();
      }
    }).toJS;
    video.addEventListener('seeked', onSeeked);
    video.addEventListener('error', onErr);
    try {
      video.currentTime = clamped;
      await completer.future.timeout(
        const Duration(seconds: _seekTimeoutSeconds),
        onTimeout: () {},
      );
    } finally {
      video.removeEventListener('seeked', onSeeked);
      video.removeEventListener('error', onErr);
    }
  }

  /// Decodes trimmed interleaved `f32` audio using autoplay-exempt
  /// `OfflineAudioContext` (falling back to `AudioContext` only when absent).
  static Future<_DecodedTrimmedAudio?> _decodeTrimmedAudioInterleaved({
    required String sourceUrl,
    required double startSec,
    required double endSec,
  }) async {
    final hasOffline = hasBrowserOfflineAudioContext();
    if (!hasOffline && !hasBrowserAudioContext()) {
      return null;
    }
    JsAudioContext? fallbackLiveCtx;
    try {
      final response = await web.window.fetch(sourceUrl.toJS).toDart;
      if (!response.ok) {
        return null;
      }
      final arrayBuf = await response.arrayBuffer().toDart;
      final JsAudioBuffer decoded;
      if (hasOffline) {
        final offline = JsOfflineAudioContext(
          _offlineDecodeDummyChannels,
          _offlineDecodeDummyFrames,
          _offlineDecodeDefaultRateHz,
        );
        decoded = await offline.decodeAudioData(arrayBuf).toDart;
      } else {
        fallbackLiveCtx = JsAudioContext();
        decoded = await fallbackLiveCtx.decodeAudioData(arrayBuf).toDart;
      }
      final channels = decoded.numberOfChannels.clamp(0, _maxAudioChannels);
      final sr = decoded.sampleRate.round();
      if (channels <= 0 ||
          decoded.length <= 0 ||
          sr < _minStretchSampleRateHz ||
          sr > _maxStretchSampleRateHz) {
        return null;
      }
      final startFrame = (startSec * sr).round().clamp(0, decoded.length);
      final endFrame = (endSec * sr).round().clamp(startFrame, decoded.length);
      final trimFrames = endFrame - startFrame;
      if (trimFrames <= 0) {
        return null;
      }
      final interleaved = Float32List(trimFrames * channels);
      for (var ch = 0; ch < channels; ch++) {
        final channelData = decoded.getChannelData(ch).toDart;
        for (var f = 0; f < trimFrames; f++) {
          interleaved[f * channels + ch] = channelData[startFrame + f];
        }
      }
      return _DecodedTrimmedAudio(
        interleaved: interleaved,
        sampleRateHz: sr,
        channels: channels,
      );
    } on Object catch (err) {
      debugPrint(
          '[WebVideoMediaService] Audio track absent or undecodable: $err');
      return null;
    } finally {
      if (fallbackLiveCtx != null) {
        try {
          await fallbackLiveCtx.close().toDart;
        } on Object catch (closeErr) {
          debugPrint(
              '[WebVideoMediaService] AudioContext cleanup note: $closeErr');
        }
      }
    }
  }

  Future<({String blobUrl, Uint8List? posterBmp})>
      _streamWorkerGradedFramesViaMediaRecorder({
    required String jobId,
    required _LoadedWebVideo loadedVideo,
    required web.CanvasRenderingContext2D decodeCtx,
    required WebVideoRenderWorker renderWorker,
    required WebVideoRenderInitResult initResult,
    required double startSec,
    required double endSec,
    required double trimmedSpanSec,
    required double outDurationSec,
    required int width,
    required int height,
    required int fps,
    required int frameCount,
  }) async {
    final outCanvas = web.HTMLCanvasElement()
      ..width = width
      ..height = height;
    final outCtx =
        outCanvas.getContext(_canvasContext2d) as web.CanvasRenderingContext2D?;
    if (outCtx == null) {
      throw const HardwareCaptureUnavailableException(
        'Canvas 2D context unavailable for fallback video muxing',
      );
    }

    // Use `captureStream(0)` so frames are emitted strictly on explicit
    // `requestFrame()` calls without free-running timer duplication.
    final canvasStream =
        JsCaptureCanvas(outCanvas as JSObject).captureStream(0);
    final videoTracks = canvasStream.getVideoTracks().toDart;
    final combined = web.MediaStream();
    for (final track in videoTracks) {
      combined.addTrack(track);
    }

    JsAudioContext? liveAudioCtx;
    JsAudioBufferSourceNode? audioSource;
    web.MediaStream? audioStream;
    JsMediaRecorder? recorder;
    final chunks = <web.Blob>[];
    final stopCompleter = Completer<void>();
    Uint8List? posterBmp;
    String? resolvedMime;
    Object? recorderError;
    var started = false;

    try {
      final stretched = initResult.stretchedAudio;
      final chCount = initResult.audioChannels;
      final sr = initResult.audioSampleRateHz;
      if (stretched.isNotEmpty &&
          chCount > 0 &&
          sr > 0 &&
          hasBrowserAudioContext()) {
        liveAudioCtx = JsAudioContext();
        if (liveAudioCtx.state == _audioStateSuspended) {
          try {
            await liveAudioCtx.resume().toDart.timeout(
                  const Duration(seconds: _audioResumeTimeoutSeconds),
                );
          } on Object catch (err) {
            debugPrint('[WebVideoMediaService] AudioContext resume note: $err');
          }
        }
        if (liveAudioCtx.state != _audioStateSuspended) {
          final outFrames = stretched.length ~/ chCount;
          if (outFrames > 0) {
            final audioBuf = liveAudioCtx.createBuffer(chCount, outFrames, sr);
            for (var ch = 0; ch < chCount; ch++) {
              final planar = Float32List(outFrames);
              for (var f = 0; f < outFrames; f++) {
                planar[f] = stretched[f * chCount + ch];
              }
              audioBuf.copyToChannel(planar.toJS, ch);
            }
            final dest = liveAudioCtx.createMediaStreamDestination();
            audioStream = dest.stream;
            for (final track in audioStream.getAudioTracks().toDart) {
              combined.addTrack(track);
            }
            audioSource = liveAudioCtx.createBufferSource()..buffer = audioBuf;
            audioSource.connect(dest);
          }
        }
      }

      final selectedMime =
          WebVideoRecorderService.selectSupportedVideoMimeType();
      final recorderOptions = selectedMime.isNotEmpty
          ? JsMediaRecorderOptions(
              mimeType: selectedMime,
              videoBitsPerSecond: _defaultDevelopVideoBitrateBps,
            )
          : JsMediaRecorderOptions(
              videoBitsPerSecond: _defaultDevelopVideoBitrateBps,
            );
      final activeRecorder = JsMediaRecorder(combined, recorderOptions);
      recorder = activeRecorder;
      resolvedMime = selectedMime.isNotEmpty
          ? selectedMime
          : (activeRecorder.mimeType.isNotEmpty
              ? activeRecorder.mimeType
              : WebVideoRecorderService.defaultFallbackMimeType);
      activeRecorder.ondataavailable = ((JsBlobEvent event) {
        final data = event.data;
        if (data != null && data.size > 0) {
          chunks.add(data);
        }
      }).toJS;
      activeRecorder.onstop = ((web.Event _) {
        if (!stopCompleter.isCompleted) {
          stopCompleter.complete();
        }
      }).toJS;
      activeRecorder.onerror = ((web.Event event) {
        recorderError ??= event;
        if (!stopCompleter.isCompleted) {
          stopCompleter.complete();
        }
      }).toJS;

      final wallClock = Stopwatch();
      final frameDurationUs = (1000000.0 / fps).round();
      final audioDurSec = (stretched.isNotEmpty && chCount > 0 && sr > 0)
          ? (stretched.length ~/ chCount) / sr
          : 0.0;

      for (var i = 0; i < frameCount; i++) {
        _throwIfCancelled(jobId);
        if (recorderError != null) {
          throw HardwareCaptureFailedException(
            code: 'web_video_recorder_error',
            message: 'Browser MediaRecorder failed: $recorderError',
          );
        }
        final frac = frameCount == 1 ? 0.0 : i / (frameCount - 1);
        final srcSec = (startSec + frac * trimmedSpanSec)
            .clamp(startSec, math.max(startSec, endSec - 0.005))
            .toDouble();
        await _seekVideo(loadedVideo.element, srcSec);
        final rawBuffer = _extractOwnedFrameRgbaBuffer(
          loadedVideo.element,
          decodeCtx,
          width,
          height,
        );
        final frameRes = await renderWorker.pushFrame(
          frameIndex: i,
          rawRgbaBuffer: rawBuffer,
        );
        if (posterBmp == null && frameRes.posterBmp.isNotEmpty) {
          posterBmp = frameRes.posterBmp;
        }
        final clamped = Uint8ClampedList.sublistView(frameRes.gradedRgba);
        JsVideoCanvas2d(outCtx as JSObject).putRgbaImageData(
          JsRgbaImageData(clamped.toJS, width, height),
          0,
          0,
        );
        if (!started) {
          activeRecorder.start(_recorderTimesliceMs);
          wallClock.start();
          audioSource?.start(0.0);
          started = true;
        }
        if (videoTracks.isNotEmpty) {
          requestCanvasTrackFrame(videoTracks.first);
        }
        _progressByJobId[jobId] = _progressAfterAudio +
            ((i + 1) / frameCount) *
                (_progressAfterFrames - _progressAfterAudio);
        final targetUs = (i + 1) * frameDurationUs;
        final remainUs = targetUs - wallClock.elapsedMicroseconds;
        if (remainUs > 1000) {
          await Future<void>.delayed(Duration(microseconds: remainUs));
        }
      }
      final totalTargetUs =
          (math.max(outDurationSec, audioDurSec) * 1000000.0).round();
      final tailUs = totalTargetUs - wallClock.elapsedMicroseconds;
      if (tailUs > 1000) {
        await Future<void>.delayed(Duration(microseconds: tailUs));
      }
    } finally {
      if (started) {
        try {
          audioSource?.stop();
        } on Object catch (err) {
          debugPrint('[WebVideoMediaService] audioSource.stop note: $err');
        }
      }
      final activeRecorder = recorder;
      if (activeRecorder != null) {
        if (activeRecorder.state == WebVideoRecorderService.stateRecording ||
            activeRecorder.state == WebVideoRecorderService.statePaused) {
          try {
            activeRecorder.requestData();
          } on Object catch (err) {
            debugPrint('[WebVideoMediaService] requestData note: $err');
          }
          activeRecorder.stop();
          await stopCompleter.future.timeout(
            const Duration(milliseconds: _recorderStopTimeoutMs),
            onTimeout: () {},
          );
        }
        activeRecorder.ondataavailable = null;
        activeRecorder.onstop = null;
        activeRecorder.onerror = null;
      }
      for (final track in videoTracks) {
        track.stop();
      }
      if (audioStream != null) {
        for (final track in audioStream.getAudioTracks().toDart) {
          track.stop();
        }
      }
      if (liveAudioCtx != null) {
        try {
          await liveAudioCtx.close().toDart;
        } on Object catch (err) {
          debugPrint('[WebVideoMediaService] liveAudioCtx close note: $err');
        }
      }
    }
    if (recorderError != null) {
      throw HardwareCaptureFailedException(
        code: 'web_video_recorder_error',
        message: 'Browser MediaRecorder failed: $recorderError',
      );
    }
    if (chunks.isEmpty) {
      throw const HardwareCaptureFailedException(
        code: 'web_video_empty_mux',
        message: 'Browser MediaRecorder produced empty developed video output',
      );
    }
    final outBlob = web.Blob(
      <JSAny>[for (final c in chunks) c].toJS,
      web.BlobPropertyBag(type: resolvedMime),
    );
    return (
      blobUrl: web.URL.createObjectURL(outBlob),
      posterBmp: posterBmp,
    );
  }
}
