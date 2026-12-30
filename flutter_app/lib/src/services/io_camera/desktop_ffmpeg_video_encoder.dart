import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../gps_location_service.dart';
import '../hardware_camera_channel.dart' show formatIso6709VideoLocation;
import '../hardware_camera_models.dart';
import '../host_camera_platform.dart';
import 'desktop_ffmpeg_preview_stream.dart';

/// Real streaming `ffmpeg` H.264 (`yuv420p`, `+faststart`) MP4 encoder for
/// Linux and Windows desktop live video recording.
///
/// Consumes live `rgb24` frames over a bounded single-flight stdin pipe with
/// explicit backpressure frame-drop accounting, optional Linux system audio
/// capture (`pulse`), ISO-6709 container location metadata, and timeout-reaped
/// finalization.
final class DesktopFfmpegVideoEncoder {
  DesktopFfmpegVideoEncoder({
    required this.outputPath,
    required this.width,
    required this.height,
    required this.fps,
    required this.orientationDegrees,
    required this.enableAudio,
    required this.platform,
    this.gps,
    this.ffmpegExecutable = defaultFfmpegExecutable,
  }) : encodeWidth = _makeEvenDimension(width),
       encodeHeight = _makeEvenDimension(height);

  static const String defaultFfmpegExecutable = 'ffmpeg';
  static const String errorCodeEncodeFailed = 'DESKTOP_VIDEO_ENCODE_FAILED';
  static const int _rgbBytesPerPixel = 3;
  static const int _minEvenDimension = 2;
  static const int _defaultFps = 30;
  static const int _minFps = 1;
  static const int _maxFps = 120;
  static const int _maxStderrChars = 1024;
  static const int _fullCircleDegrees = 360;
  static const String _metadataFlag = '-metadata';
  static const String _locationMetadataPrefix = 'location=';
  static const Duration _versionProbeTimeout = Duration(seconds: 4);
  static const Duration _stdinDrainPoll = Duration(milliseconds: 5);
  static const Duration _finalizeTimeout = Duration(seconds: 12);
  static const Duration _audioStartupProbeDelay = Duration(milliseconds: 120);
  static const String _logLabel = 'DesktopFfmpegVideoEncoder';

  final String outputPath;
  final int width;
  final int height;
  final int encodeWidth;
  final int encodeHeight;
  final int fps;
  final int orientationDegrees;
  final bool enableAudio;
  final HostCameraPlatform platform;
  final GpsCoordinates? gps;
  final String ffmpegExecutable;

  Process? _process;
  StreamSubscription<String>? _stderrSub;
  final StringBuffer _stderrBuf = StringBuffer();
  int _exitCode = -1;
  bool _processExited = false;
  bool _writeInFlight = false;
  bool _stopping = false;
  int _writtenFrames = 0;
  int _droppedFrames = 0;
  int _inputWidth = 0;
  int _inputHeight = 0;
  Uint8List? _lastFrameBytes;
  bool _audioAttached = false;

  int get writtenFrames => _writtenFrames;
  int get droppedFrames => _droppedFrames;
  bool get hasAudioTrack => _audioAttached;

  static int _makeEvenDimension(int value) {
    final clamped = value < _minEvenDimension ? _minEvenDimension : value;
    return clamped.isEven ? clamped : clamped - 1;
  }

  List<String> _buildArgs({
    required int srcWidth,
    required int srcHeight,
    required bool withLinuxPulseAudio,
  }) {
    final safeFps = (fps > 0 ? fps : _defaultFps).clamp(_minFps, _maxFps);
    final needsScale = srcWidth != encodeWidth || srcHeight != encodeHeight;
    final normalizedRotation =
        ((orientationDegrees % _fullCircleDegrees) + _fullCircleDegrees) %
        _fullCircleDegrees;
    final isoLocation = formatIso6709VideoLocation(gps);
    return <String>[
      '-hide_banner',
      '-loglevel',
      'error',
      '-y',
      '-f',
      'rawvideo',
      '-pix_fmt',
      'rgb24',
      '-video_size',
      '${srcWidth}x$srcHeight',
      '-framerate',
      '$safeFps',
      '-i',
      'pipe:0',
      if (withLinuxPulseAudio) ...<String>[
        '-thread_queue_size',
        '256',
        '-f',
        'pulse',
        '-i',
        'default',
      ],
      if (needsScale) ...<String>[
        '-vf',
        'scale=$encodeWidth:$encodeHeight:flags=bilinear',
      ],
      '-c:v',
      'libx264',
      '-preset',
      'ultrafast',
      '-tune',
      'zerolatency',
      '-crf',
      '20',
      '-pix_fmt',
      'yuv420p',
      '-g',
      '$safeFps',
      if (withLinuxPulseAudio) ...<String>[
        '-c:a',
        'aac',
        '-ar',
        '48000',
        '-b:a',
        '128k',
        '-shortest',
      ] else
        '-an',
      if (normalizedRotation != 0) ...<String>[
        '-metadata:s:v:0',
        'rotate=$normalizedRotation',
      ],
      if (isoLocation != null) ...<String>[
        _metadataFlag,
        '$_locationMetadataPrefix$isoLocation',
      ],
      '-movflags',
      '+faststart',
      outputPath,
    ];
  }

  /// Exposes the resolved `ffmpeg` CLI invocation for contract verification.
  @visibleForTesting
  List<String> buildCommandArgsForTesting({
    required int srcWidth,
    required int srcHeight,
    bool withLinuxPulseAudio = false,
  }) => _buildArgs(
    srcWidth: srcWidth,
    srcHeight: srcHeight,
    withLinuxPulseAudio: withLinuxPulseAudio,
  );

  /// Verifies that `ffmpeg` is installed before arming a desktop recording.
  Future<void> verifyAvailable() async {
    try {
      final probe = await DesktopProcessRunner.runWithTermination(
        ffmpegExecutable,
        const <String>['-version'],
        timeout: _versionProbeTimeout,
        logLabel: _logLabel,
      );
      if (probe.exitCode != 0) {
        throw HardwareCaptureUnavailableException(
          'Desktop video recording requires a working $ffmpegExecutable encoder (exit ${probe.exitCode})',
        );
      }
    } on ProcessException catch (err, st) {
      debugPrint('$_logLabel: $ffmpegExecutable not available: $err\n$st');
      throw HardwareCaptureUnavailableException(
        'Desktop video recording requires $ffmpegExecutable on PATH: ${err.message}',
      );
    }
  }

  Future<bool> _spawnEncoder({
    required int srcWidth,
    required int srcHeight,
    required bool withLinuxPulseAudio,
  }) async {
    _stderrBuf.clear();
    _processExited = false;
    _exitCode = -1;
    final proc = await Process.start(
      ffmpegExecutable,
      _buildArgs(
        srcWidth: srcWidth,
        srcHeight: srcHeight,
        withLinuxPulseAudio: withLinuxPulseAudio,
      ),
    );
    _process = proc;
    unawaited(
      proc.stdout.drain<void>().catchError((Object err) {
        debugPrint('$_logLabel: stdout drain ignored: $err');
      }),
    );
    proc.stdin.done.catchError((Object err) {
      if (!_stopping) {
        debugPrint('$_logLabel: encoder stdin closed: $err');
      }
    });
    _stderrSub = proc.stderr
        .transform(const Utf8Decoder(allowMalformed: true))
        .listen(
          (chunk) {
            if (_stderrBuf.length < _maxStderrChars) {
              _stderrBuf.write(chunk);
            }
          },
          onError: (Object err) {
            debugPrint('$_logLabel: stderr read error: $err');
          },
        );
    unawaited(
      proc.exitCode.then((code) {
        _exitCode = code;
        _processExited = true;
      }),
    );
    if (withLinuxPulseAudio) {
      await Future<void>.delayed(_audioStartupProbeDelay);
      if (_processExited) {
        debugPrint(
          '$_logLabel: PulseAudio input unavailable (exit $_exitCode: ${_stderrBuf.toString().trim()}); retrying video-only',
        );
        await _cleanupProcess();
        return false;
      }
    }
    _inputWidth = srcWidth;
    _inputHeight = srcHeight;
    _audioAttached = withLinuxPulseAudio;
    return true;
  }

  /// Pushes a live `rgb24` [frame] into the running H.264 encoder.
  Future<void> ingestFrame(CapturedRgbCameraFrame frame) async {
    if (_stopping || frame.width <= 0 || frame.height <= 0) {
      return;
    }
    final expectedLen = frame.width * frame.height * _rgbBytesPerPixel;
    if (frame.rgbBytes.length < expectedLen) {
      return;
    }
    if (_writeInFlight) {
      _droppedFrames += 1;
      return;
    }
    _writeInFlight = true;
    try {
      if (_process == null) {
        final tryPulse = enableAudio && platform == HostCameraPlatform.linux;
        var started = false;
        if (tryPulse) {
          started = await _spawnEncoder(
            srcWidth: frame.width,
            srcHeight: frame.height,
            withLinuxPulseAudio: true,
          );
        }
        if (!started && !_stopping) {
          await _spawnEncoder(
            srcWidth: frame.width,
            srcHeight: frame.height,
            withLinuxPulseAudio: false,
          );
        }
      }
      final proc = _process;
      if (proc == null ||
          _processExited ||
          _stopping ||
          frame.width != _inputWidth ||
          frame.height != _inputHeight) {
        _droppedFrames += 1;
        return;
      }
      final slice = frame.rgbBytes.length == expectedLen
          ? frame.rgbBytes
          : Uint8List.sublistView(frame.rgbBytes, 0, expectedLen);
      proc.stdin.add(slice);
      await proc.stdin.flush();
      _writtenFrames += 1;
      _lastFrameBytes = slice;
    } on Object catch (err, st) {
      _droppedFrames += 1;
      debugPrint('$_logLabel: frame ingest error: $err\n$st');
    } finally {
      _writeInFlight = false;
    }
  }

  /// Finalizes the H.264 MP4 container (seeding [fallbackFrame] if stop arrived
  /// before the next preview tick) and verifies a playable output file exists.
  Future<void> finalize({CapturedRgbCameraFrame? fallbackFrame}) async {
    while (_writeInFlight) {
      await Future<void>.delayed(_stdinDrainPoll);
    }
    if (_writtenFrames == 0 && fallbackFrame != null) {
      await ingestFrame(fallbackFrame);
    }
    _stopping = true;
    while (_writeInFlight) {
      await Future<void>.delayed(_stdinDrainPoll);
    }
    final proc = _process;
    if (proc == null || _writtenFrames == 0) {
      if (proc != null) {
        await DesktopProcessRunner.terminateProcess(proc, _logLabel);
      }
      await _cleanupProcess();
      _deletePartialOutput();
      throw const HardwareCaptureFailedException(
        code: errorCodeEncodeFailed,
        message: 'Desktop video recording captured zero camera frames',
      );
    }
    try {
      // Duplicate the single frame on ultra-short taps so all players decode at least 2 samples.
      if (_writtenFrames == 1 && _lastFrameBytes != null && !_processExited) {
        proc.stdin.add(_lastFrameBytes!);
        await proc.stdin.flush();
        _writtenFrames += 1;
      }
      await proc.stdin.close();
      final code = await proc.exitCode.timeout(_finalizeTimeout);
      final outFile = File(outputPath);
      if (code != 0 || !outFile.existsSync() || outFile.lengthSync() == 0) {
        _deletePartialOutput();
        throw HardwareCaptureFailedException(
          code: errorCodeEncodeFailed,
          message:
              'Desktop ffmpeg encode failed (exit $code): ${_stderrBuf.toString().trim()}',
        );
      }
    } on TimeoutException catch (err, st) {
      debugPrint('$_logLabel: finalize timed out: $err\n$st');
      await DesktopProcessRunner.terminateProcess(proc, _logLabel);
      _deletePartialOutput();
      throw HardwareCaptureFailedException(
        code: errorCodeEncodeFailed,
        message: 'Desktop ffmpeg finalize timed out: $err',
      );
    } finally {
      await _cleanupProcess();
    }
  }

  /// Aborts the encoder immediately and removes any partial `.mp4` output.
  Future<void> abort() async {
    _stopping = true;
    final proc = _process;
    if (proc != null) {
      await DesktopProcessRunner.terminateProcess(proc, _logLabel);
    }
    await _cleanupProcess();
    _deletePartialOutput();
  }

  Future<void> _cleanupProcess() async {
    _process = null;
    final errSub = _stderrSub;
    _stderrSub = null;
    if (errSub != null) {
      await errSub.cancel();
    }
    _lastFrameBytes = null;
  }

  void _deletePartialOutput() {
    try {
      final file = File(outputPath);
      if (file.existsSync()) {
        file.deleteSync();
      }
    } on Object catch (err) {
      debugPrint('$_logLabel: partial output cleanup failed: $err');
    }
  }
}
