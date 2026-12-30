import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/foundation.dart';

import '../hardware_camera_models.dart';

/// Shared timeout-reaped subprocess helper and persistent single-process
/// `ffmpeg` `rgb24` live preview stream for Linux V4L2 and Windows DirectShow.
abstract final class DesktopProcessRunner {
  static const Duration _sigtermGrace = Duration(milliseconds: 250);
  static const Duration _streamDrainTimeout = Duration(seconds: 2);

  /// Gracefully terminates [process] (`SIGTERM` -> `SIGKILL` on POSIX; `kill()` on Windows).
  static Future<void> terminateProcess(Process process, String label) async {
    try {
      if (Platform.isWindows) {
        process.kill();
        await process.exitCode
            .timeout(_sigtermGrace)
            .then((_) => true, onError: (_) => false);
        return;
      }
      if (process.kill(ProcessSignal.sigterm)) {
        final exited = await process.exitCode
            .timeout(_sigtermGrace)
            .then((_) => true, onError: (_) => false);
        if (exited) {
          return;
        }
      }
    } on Object catch (err, st) {
      debugPrint(
        '$label: SIGTERM termination failed for pid ${process.pid}: $err\n$st',
      );
    }
    try {
      if (!Platform.isWindows && !process.kill(ProcessSignal.sigkill)) {
        debugPrint('$label: SIGKILL returned false for pid ${process.pid}');
      }
    } on Object catch (err, st) {
      debugPrint(
        '$label: SIGKILL termination failed for pid ${process.pid}: $err\n$st',
      );
    }
  }

  /// Runs [executable] with [arguments] and reaps the child process on [timeout] or error.
  ///
  /// When [binaryStdout] is `true`, `ProcessResult.stdout` is returned as a `Uint8List`;
  /// otherwise UTF-8 text is returned.
  static Future<ProcessResult> runWithTermination(
    String executable,
    List<String> arguments, {
    required Duration timeout,
    bool binaryStdout = false,
    String logLabel = 'DesktopProcessRunner',
  }) async {
    final process = await Process.start(executable, arguments);
    try {
      await process.stdin.close();
    } on Object catch (err) {
      debugPrint('$logLabel: stdin close ignored for $executable: $err');
    }
    final stdoutBytes = BytesBuilder(copy: false);
    final stdoutText = StringBuffer();
    final stderrText = StringBuffer();
    final stdoutDone = Completer<void>();
    final stderrDone = Completer<void>();

    final stdoutSub = binaryStdout
        ? process.stdout.listen(
            stdoutBytes.add,
            onDone: () => stdoutDone.isCompleted ? null : stdoutDone.complete(),
            onError: (Object err, StackTrace st) {
              debugPrint('$logLabel: stdout error for $executable: $err\n$st');
              if (!stdoutDone.isCompleted) {
                stdoutDone.complete();
              }
            },
          )
        : process.stdout
              .transform(const Utf8Decoder(allowMalformed: true))
              .listen(
                stdoutText.write,
                onDone: () =>
                    stdoutDone.isCompleted ? null : stdoutDone.complete(),
                onError: (Object err, StackTrace st) {
                  debugPrint(
                    '$logLabel: stdout decode error for $executable: $err\n$st',
                  );
                  if (!stdoutDone.isCompleted) {
                    stdoutDone.complete();
                  }
                },
              );
    final stderrSub = process.stderr
        .transform(const Utf8Decoder(allowMalformed: true))
        .listen(
          stderrText.write,
          onDone: () => stderrDone.isCompleted ? null : stderrDone.complete(),
          onError: (Object err, StackTrace st) {
            debugPrint(
              '$logLabel: stderr decode error for $executable: $err\n$st',
            );
            if (!stderrDone.isCompleted) {
              stderrDone.complete();
            }
          },
        );

    try {
      final exitCode = await process.exitCode.timeout(timeout);
      await Future.wait<void>(<Future<void>>[
        stdoutDone.future,
        stderrDone.future,
      ]).timeout(_streamDrainTimeout, onTimeout: () => const <void>[]);
      return ProcessResult(
        process.pid,
        exitCode,
        binaryStdout ? stdoutBytes.takeBytes() : stdoutText.toString(),
        stderrText.toString(),
      );
    } on Object catch (err, st) {
      await terminateProcess(process, logLabel);
      debugPrint('$logLabel: $executable failed: $err\n$st');
      rethrow;
    } finally {
      await Future.wait<void>(<Future<void>>[
        stdoutSub.cancel(),
        stderrSub.cancel(),
      ]);
    }
  }
}

/// Persistent single-process `ffmpeg` `rawvideo` `rgb24` preview reader that
/// eliminates per-frame subprocess forks and releases the camera node cleanly
/// before still captures or camera switches.
final class DesktopFfmpegPreviewStream {
  DesktopFfmpegPreviewStream({
    required this.deviceKey,
    required this.executable,
    required this.arguments,
    required this.width,
    required this.height,
    required this.logLabel,
  }) : _frameByteCount = width * height * _rgbBytesPerPixel;

  static const int _rgbBytesPerPixel = 3;
  static const Duration _firstFrameTimeout = Duration(seconds: 4);
  static const int _maxStderrLogChars = 512;

  final String deviceKey;
  final String executable;
  final List<String> arguments;
  final int width;
  final int height;
  final String logLabel;
  final int _frameByteCount;

  Process? _process;
  StreamSubscription<List<int>>? _stdoutSub;
  StreamSubscription<String>? _stderrSub;
  late Uint8List _assemblingFrame = Uint8List(_frameByteCount);
  int _assembledOffset = 0;
  Uint8List? _latestFrame;
  int _latestFrameSeq = 0;
  int _lastConsumedSeq = 0;
  Completer<void>? _firstFrameReady;
  final StringBuffer _stderrTail = StringBuffer();
  bool _closed = false;

  bool get isRunning => !_closed && _process != null;

  bool matchesGeometry(int targetWidth, int targetHeight) =>
      isRunning && width == targetWidth && height == targetHeight;

  Future<bool> start() async {
    if (_closed || _frameByteCount <= 0) {
      return false;
    }
    final firstReady = Completer<void>();
    _firstFrameReady = firstReady;
    try {
      final proc = await Process.start(executable, arguments);
      _process = proc;
      try {
        await proc.stdin.close();
      } on Object catch (err) {
        debugPrint('$logLabel: preview stdin close ignored: $err');
      }
      _stdoutSub = proc.stdout.listen(
        _onStdoutChunk,
        onDone: _handleStreamExit,
        onError: (Object err, StackTrace st) {
          debugPrint('$logLabel: preview stdout error ($deviceKey): $err\n$st');
          _handleStreamExit();
        },
      );
      _stderrSub = proc.stderr
          .transform(const Utf8Decoder(allowMalformed: true))
          .listen(
            (chunk) {
              if (_stderrTail.length < _maxStderrLogChars) {
                _stderrTail.write(chunk);
              }
            },
            onError: (Object err) {
              debugPrint('$logLabel: preview stderr error ($deviceKey): $err');
            },
          );
      unawaited(
        proc.exitCode.then((code) {
          if (!_closed && code != 0) {
            debugPrint(
              '$logLabel: preview ffmpeg exited ($code) for $deviceKey: ${_stderrTail.toString().trim()}',
            );
          }
          _handleStreamExit();
        }),
      );
      await firstReady.future.timeout(_firstFrameTimeout);
      return _latestFrame != null && !_closed;
    } on Object catch (err, st) {
      debugPrint(
        '$logLabel: preview stream start failed for $deviceKey: $err (${_stderrTail.toString().trim()})\n$st',
      );
      await stop();
      return false;
    }
  }

  void _onStdoutChunk(List<int> chunk) {
    if (_closed || chunk.isEmpty) {
      return;
    }
    var srcOffset = 0;
    while (srcOffset < chunk.length) {
      final needed = _frameByteCount - _assembledOffset;
      final available = chunk.length - srcOffset;
      final toCopy = available < needed ? available : needed;
      _assemblingFrame.setRange(
        _assembledOffset,
        _assembledOffset + toCopy,
        chunk,
        srcOffset,
      );
      _assembledOffset += toCopy;
      srcOffset += toCopy;
      if (_assembledOffset == _frameByteCount) {
        _latestFrame = _assemblingFrame;
        _latestFrameSeq += 1;
        _assemblingFrame = Uint8List(_frameByteCount);
        _assembledOffset = 0;
        final ready = _firstFrameReady;
        if (ready != null && !ready.isCompleted) {
          ready.complete();
        }
      }
    }
  }

  void _handleStreamExit() {
    _closed = true;
    _process = null;
    final ready = _firstFrameReady;
    if (ready != null && !ready.isCompleted) {
      ready.complete();
    }
  }

  /// Returns the newest unconsumed RGB24 frame, or `null` if no new frame arrived yet.
  CapturedRgbCameraFrame? takeLatestFrame({bool allowRepeat = false}) {
    final bytes = _latestFrame;
    if (bytes == null) {
      return null;
    }
    if (!allowRepeat && _latestFrameSeq == _lastConsumedSeq) {
      return null;
    }
    _lastConsumedSeq = _latestFrameSeq;
    return CapturedRgbCameraFrame(
      width: width,
      height: height,
      rgbBytes: bytes,
      cameraId: deviceKey,
      activePhysicalCameraId: deviceKey,
    );
  }

  /// Terminates the preview `ffmpeg` process and releases the camera node.
  Future<void> stop() async {
    _closed = true;
    final proc = _process;
    _process = null;
    final ready = _firstFrameReady;
    if (ready != null && !ready.isCompleted) {
      ready.complete();
    }
    final outSub = _stdoutSub;
    final errSub = _stderrSub;
    _stdoutSub = null;
    _stderrSub = null;
    if (proc != null) {
      await DesktopProcessRunner.terminateProcess(proc, logLabel);
    }
    await Future.wait<void>(<Future<void>>[
      if (outSub != null) outSub.cancel(),
      if (errSub != null) errSub.cancel(),
    ]);
    _latestFrame = null;
  }
}
