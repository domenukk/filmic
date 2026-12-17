import 'dart:async';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../camera_feed_web_interop.dart';
import '../filmic_bridge_service.dart';
import '../hardware_camera_models.dart';
import '../video_recording_models.dart';
import 'web_stream_constraints.dart';

export 'web_stream_constraints.dart' show WebVideoRecorderErrorCodes;

/// Active video recording session state in browser.
class ActiveWebVideoRecording {
  ActiveWebVideoRecording({
    required this.request,
    required this.startedAt,
    required this.mediaRecorder,
    required this.recordedChunks,
    required this.mimeType,
    required this.initialPosterBmp,
  });

  final VideoRecordingRequest request;
  final DateTime startedAt;
  final JsMediaRecorder mediaRecorder;
  final List<web.Blob> recordedChunks;
  final String mimeType;
  final Uint8List initialPosterBmp;
  int droppedFrames = 0;
}

/// Manages web MediaRecorder recording, object URLs with revocation,
/// and video recording lifecycle.
class WebVideoRecorderService {
  static const String _mediaRecorderGlobal = 'MediaRecorder';
  static const int _mediaRecorderTimesliceMs = 250;
  static const int _mediaRecorderStopTimeoutMs = 500;
  static const Duration _minValidRecordingDuration = Duration(milliseconds: 33);
  static const Duration _maxValidRecordingDuration = Duration(hours: 1);

  static const String stateRecording = WebVideoRecorderConstants.stateRecording;
  static const String statePaused = WebVideoRecorderConstants.statePaused;
  static const String stateInactive = WebVideoRecorderConstants.stateInactive;
  static const String extMp4 = WebVideoRecorderConstants.extMp4;
  static const String extWebm = WebVideoRecorderConstants.extWebm;
  static const String defaultFallbackMimeType =
      WebVideoRecorderConstants.defaultFallbackMimeType;
  static const String downloadFileNamePrefix =
      WebVideoRecorderConstants.downloadFileNamePrefix;

  static const List<String> _candidateVideoMimeTypes = <String>[
    'video/webm;codecs=vp9,opus',
    'video/webm;codecs=vp8,opus',
    'video/webm;codecs=vp9',
    'video/webm;codecs=vp8',
    'video/webm',
    'video/mp4;codecs=avc1',
    'video/mp4',
  ];

  final List<String> _activeBlobUrls = <String>[];
  ActiveWebVideoRecording? _activeVideoRecording;

  bool get isRecording => _activeVideoRecording != null;

  static String selectSupportedVideoMimeType() {
    if (!globalContext.has(_mediaRecorderGlobal)) {
      return '';
    }
    for (final candidate in _candidateVideoMimeTypes) {
      try {
        if (JsMediaRecorder.isTypeSupported(candidate)) {
          return candidate;
        }
      } on Object catch (err, stackTrace) {
        debugPrint(
          '[WebVideoRecorderService] candidate format check error ($candidate): $err\n$stackTrace',
        );
        continue;
      }
    }
    return '';
  }

  static int calculateVideoBitrateBitsPerSec(VideoRecordingRequest request) =>
      request.targetBitrateBitsPerSec;

  bool startRecording({
    required VideoRecordingRequest request,
    required web.MediaStream? mediaStream,
    required Uint8List initialPosterBmp,
  }) {
    if (_activeVideoRecording != null) {
      throw StateError('A video recording session is already active');
    }
    if (mediaStream == null) {
      throw const HardwareCaptureUnavailableException(
        'MediaStream is null; cannot start MediaRecorder video recording',
      );
    }
    if (!globalContext.has(_mediaRecorderGlobal)) {
      throw const HardwareCaptureUnavailableException(
        'MediaRecorder is not supported in this browser',
      );
    }

    final recordedChunks = <web.Blob>[];
    var selectedMimeType = selectSupportedVideoMimeType();
    final JsMediaRecorder mediaRecorder;

    try {
      final bitrate = calculateVideoBitrateBitsPerSec(request);
      final options = selectedMimeType.isNotEmpty
          ? JsMediaRecorderOptions(
              mimeType: selectedMimeType,
              videoBitsPerSecond: bitrate,
            )
          : JsMediaRecorderOptions(
              videoBitsPerSecond: bitrate,
            );
      mediaRecorder = JsMediaRecorder(
        mediaStream,
        options,
      );
      if (selectedMimeType.isEmpty && mediaRecorder.mimeType.isNotEmpty) {
        selectedMimeType = mediaRecorder.mimeType;
      }
      mediaRecorder.ondataavailable = ((JsBlobEvent event) {
        final chunk = event.data;
        if (chunk != null && chunk.size > 0) {
          recordedChunks.add(chunk);
        }
      }).toJS;
      mediaRecorder.onerror = ((web.Event event) {
        debugPrint(
          '[WebVideoRecorderService] MediaRecorder runtime error: $event',
        );
      }).toJS;
      mediaRecorder.start(_mediaRecorderTimesliceMs);
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebVideoRecorderService] MediaRecorder initialization failed: $err\n$stackTrace',
      );
      throw HardwareCaptureFailedException(
        code: WebVideoRecorderErrorCodes.mediaRecorderInitFailed,
        message: 'Failed to start MediaRecorder: $err',
      );
    }

    _activeVideoRecording = ActiveWebVideoRecording(
      request: request,
      startedAt: DateTime.now(),
      mediaRecorder: mediaRecorder,
      recordedChunks: recordedChunks,
      mimeType: selectedMimeType.isNotEmpty
          ? selectedMimeType
          : defaultFallbackMimeType,
      initialPosterBmp: initialPosterBmp,
    );
    return true;
  }

  void recordDroppedFrame([int count = 1]) {
    final active = _activeVideoRecording;
    if (active != null && count > 0) {
      active.droppedFrames += count;
    }
  }

  Future<RecordedVideoClip> stopRecording({
    required int fallbackWidth,
    required int fallbackHeight,
  }) async {
    final active = _activeVideoRecording;
    _activeVideoRecording = null;
    if (active == null) {
      throw StateError('No active web video recording session to stop');
    }

    await _finalizeMediaRecorder(active.mediaRecorder);

    final req = active.request;
    final totalElapsed = DateTime.now().difference(active.startedAt);
    final elapsedMs = totalElapsed.inMilliseconds.clamp(
      _minValidRecordingDuration.inMilliseconds,
      _maxValidRecordingDuration.inMilliseconds,
    );
    final timestampMs = DateTime.now().millisecondsSinceEpoch;
    final videoUrl = _createPlayableBlobUrl(active);

    return RecordedVideoClip(
      videoFilePath: videoUrl,
      xmpSidecarPath: req.record10BitLog
          ? '${WebVideoRecorderConstants.xmpSidecarBlobPrefix}$timestampMs.${WebVideoRecorderConstants.extXmp}'
          : null,
      posterBmpBytes: active.initialPosterBmp,
      width: fallbackWidth,
      height: fallbackHeight,
      fps: req.fpsValue,
      durationMs: elapsedMs,
      droppedFrames: active.droppedFrames,
      orientationDegrees: req.orientationDegrees,
      is10BitLog: req.record10BitLog,
      logSource: req.record10BitLog ? req.logSource : HardwareLogSource.none,
      mp4ColrBoxBytes:
          req.record10BitLog ? buildMp4ColrBox10Bit(req.logSource) : null,
    );
  }

  Future<void> _finalizeMediaRecorder(JsMediaRecorder recorder) async {
    final stopCompleter = Completer<void>();
    recorder.onstop = ((web.Event _) {
      if (!stopCompleter.isCompleted) {
        stopCompleter.complete();
      }
    }).toJS;

    try {
      if (recorder.state == stateRecording || recorder.state == statePaused) {
        try {
          recorder.requestData();
        } on Object catch (err, stackTrace) {
          debugPrint(
            '[WebVideoRecorderService] requestData flush error: $err\n$stackTrace',
          );
        }
        recorder.stop();
      } else if (!stopCompleter.isCompleted) {
        stopCompleter.complete();
      }
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebVideoRecorderService] finalize stop error: $err\n$stackTrace',
      );
      if (!stopCompleter.isCompleted) {
        stopCompleter.complete();
      }
    }

    await stopCompleter.future.timeout(
      const Duration(milliseconds: _mediaRecorderStopTimeoutMs),
      onTimeout: () {
        debugPrint(
          '[WebVideoRecorderService] MediaRecorder stopCompleter timed out after ${_mediaRecorderStopTimeoutMs}ms',
        );
      },
    );

    _clearRecorderListeners(recorder);
  }

  static void _clearRecorderListeners(JsMediaRecorder recorder) {
    recorder.ondataavailable = null;
    recorder.onstop = null;
    recorder.onerror = null;
  }

  static void _revokeObjectUrlSafely(String url, String contextLabel) {
    try {
      web.URL.revokeObjectURL(url);
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebVideoRecorderService] $contextLabel blob URL revocation error: $err\n$stackTrace',
      );
    }
  }

  String _createPlayableBlobUrl(ActiveWebVideoRecording active) {
    if (active.recordedChunks.isEmpty) {
      throw const HardwareCaptureFailedException(
        code: WebVideoRecorderErrorCodes.emptyVideoChunks,
        message: 'No video frames were captured by MediaRecorder',
      );
    }
    String? videoUrl;
    try {
      final jsParts = <JSAny>[
        for (final chunk in active.recordedChunks) chunk,
      ].toJS;
      final blob = web.Blob(
        jsParts,
        web.BlobPropertyBag(type: active.mimeType),
      );
      videoUrl = web.URL.createObjectURL(blob);
      _activeBlobUrls.add(videoUrl);
      return videoUrl;
    } on Object catch (err, stackTrace) {
      if (videoUrl != null) {
        _activeBlobUrls.remove(videoUrl);
        _revokeObjectUrlSafely(videoUrl, 'unreturned');
      }
      debugPrint(
        '[WebVideoRecorderService] Failed to create playable video blob: $err\n$stackTrace',
      );
      throw HardwareCaptureFailedException(
        code: WebVideoRecorderErrorCodes.videoBlobExportFailed,
        message: 'Failed to create playable video blob: $err',
      );
    }
  }

  /// Registers an externally created video `blob:` [url] (e.g. from drag-and-drop
  /// import or browser video development) so [revokeUrl] and [dispose] release it.
  void trackBlobUrl(String url) {
    final trimmed = url.trim();
    if (trimmed.startsWith('blob:') && !_activeBlobUrls.contains(trimmed)) {
      _activeBlobUrls.add(trimmed);
    }
  }

  /// Explicitly revokes a specific object [url] and removes it from tracking.
  void revokeUrl(String url) {
    if (_activeBlobUrls.remove(url)) {
      _revokeObjectUrlSafely(url, 'single');
    }
  }

  void revokeAllCreatedUrls() {
    for (final url in _activeBlobUrls) {
      _revokeObjectUrlSafely(url, 'batch');
    }
    _activeBlobUrls.clear();
  }

  /// Benchmarks candidate `(resolution, fps)` modes on web (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoModes({
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) async {
    if (candidates != null) {
      return FilmicBridgeService.filterBenchmarkCandidateModes(
        candidates,
        onlySustainable: onlySustainable,
      );
    }

    const presets = <(VideoResolutionPreset, VideoFrameRate)>[
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps24),
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps25),
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps30),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps24),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps25),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps30),
    ];

    return const FilmicBridgeService().benchmarkVideoPresets(
      presets,
      onlySustainable: onlySustainable,
    );
  }

  /// Develops a 10-bit Log clip into a new graded SDR clip on web (`S7b`).
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
  }) async {
    if (!sourceClip.is10BitLog ||
        sourceClip.logSource == HardwareLogSource.none) {
      throw StateError(
        'S7b: Source video clip is not a 10-bit Log recording '
        '(is10BitLog=${sourceClip.is10BitLog}, logSource=${sourceClip.logSource.wire})',
      );
    }
    final gradedPoster =
        await const FilmicBridgeService().developRecipeLogPosterBmp(
      sourcePosterBmp: sourceClip.posterBmpBytes,
      recipeJson: recipeJson,
      source: sourceClip.logSource,
    );
    final gradedPath =
        outputDirectoryPath != null && outputDirectoryPath.isNotEmpty
            ? outputDirectoryPath
            : '${sourceClip.videoFilePath}#graded';
    return RecordedVideoClip(
      videoFilePath: gradedPath,
      posterBmpBytes: gradedPoster,
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      durationMs: sourceClip.durationMs,
      droppedFrames: sourceClip.droppedFrames,
      orientationDegrees: sourceClip.orientationDegrees,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }

  /// Cancels any active `MediaRecorder` session without revoking previously
  /// recorded Darkroom `blob:` video URLs.
  void cancelActiveRecording() {
    final active = _activeVideoRecording;
    _activeVideoRecording = null;
    if (active != null) {
      final recorder = active.mediaRecorder;
      _clearRecorderListeners(recorder);
      if (recorder.state == stateRecording || recorder.state == statePaused) {
        try {
          recorder.stop();
        } on Object catch (err, stackTrace) {
          debugPrint(
            '[WebVideoRecorderService] recorder stop on cancel error: $err\n$stackTrace',
          );
        }
      }
    }
  }

  void dispose() {
    cancelActiveRecording();
    revokeAllCreatedUrls();
  }
}
