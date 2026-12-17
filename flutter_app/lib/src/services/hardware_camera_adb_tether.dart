import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'hardware_camera_channel.dart';

/// Desktop ADB USB camera tether client binding [HardwareCameraChannelName.methods]
/// to an attached Android phone's `localabstract:co.dmnk.filmic.tether` socket.
///
/// Activated strictly when `FILMIC_ADB_TETHER=1` (or `FILMIC_ADB_TETHER=<serial>`)
/// is set on desktop Linux/macOS and no local V4L2/AVFoundation override is active.
/// Uses Flutter's native [StandardMethodCodec] over a 4-byte big-endian length
/// framing so full Camera2 multi-lens routing, live RGB preview, hardware VCM
/// tap-to-focus, hardware exposure compensation, and 16-bit RAW DNG still
/// captures tunnel with zero base64 overhead and zero duplicated channel models.
final class AdbTetherCameraBridge implements BinaryMessenger {
  AdbTetherCameraBridge._({
    required this.serial,
    required this.localPort,
    required Directory cacheDir,
  }) : _cacheDir = cacheDir;

  late final MethodChannel methodChannel = MethodChannel(
    HardwareCameraChannelName.methods,
    _codec,
    this,
  );

  static const String envKey = 'FILMIC_ADB_TETHER';
  static const String _enabledFlag = '1';
  static const String _trueFlag = 'true';
  static const String _flutterTestEnvKey = 'FLUTTER_TEST';
  static const String _adbExecutable = 'adb';
  static const String _abstractSocketSpec =
      'localabstract:co.dmnk.filmic.tether';
  static const String _tetherStartCommand =
      'input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; '
      'am start -n co.dmnk.filmic/.MainActivity --ez filmic_usb_tether true';
  static const String _tetherInlineBytesKey = 'tetherBytes';
  static const String _tetherFileNameKey = 'tetherFileName';
  static const String _negativesKey = 'negatives';
  static const String _pathKey = 'path';
  static const String _fallbackNegativeName = 'tether_capture.dng';
  static const String _cacheDirPrefix = 'filmic_adb_tether_';
  static const int _frameHeaderBytes = 4;
  static const int _maxResponseBytes = 134217728;
  static const int _exitSuccess = 0;
  static const Duration _adbCommandTimeout = Duration(seconds: 6);
  static const Duration _connectTimeout = Duration(seconds: 3);
  static const Duration _startupGraceDelay = Duration(milliseconds: 900);
  static const Duration _rpcTimeout = Duration(seconds: 25);
  static const StandardMethodCodec _codec = StandardMethodCodec();

  final String serial;
  final int localPort;
  final Directory _cacheDir;

  Socket? _socket;
  StreamSubscription<Uint8List>? _socketSub;
  final BytesBuilder _rxBuffer = BytesBuilder(copy: false);
  int? _expectedFrameBytes;
  Completer<ByteData>? _pendingReply;
  Future<void>? _sendQueue;
  int _fileCounter = 0;
  bool _closed = false;

  /// True when the process opted into USB tethering via [envKey] outside widget tests.
  static bool get isConfiguredInEnvironment {
    if (Platform.environment.containsKey(_flutterTestEnvKey) ||
        (!Platform.isLinux && !Platform.isMacOS)) {
      return false;
    }
    final rawSpec = Platform.environment[envKey]?.trim() ?? '';
    return rawSpec.isNotEmpty && rawSpec != '0';
  }

  /// Connects to an attached Android phone when [envKey] opts in; returns `null` otherwise.
  static Future<AdbTetherCameraBridge?> connectFromEnvironment({
    Directory? cacheDirOverride,
  }) async {
    if (!isConfiguredInEnvironment) {
      return null;
    }
    final rawSpec = Platform.environment[envKey]?.trim() ?? '';
    final explicitSerial =
        (rawSpec == _enabledFlag || rawSpec.toLowerCase() == _trueFlag)
            ? null
            : rawSpec;
    try {
      final resolvedSerial = explicitSerial ?? await _discoverFirstAdbSerial();
      if (resolvedSerial == null) {
        debugPrint('AdbTetherCameraBridge: no attached ADB device found');
        return null;
      }
      final startRes = await Process.run(
        _adbExecutable,
        <String>['-s', resolvedSerial, 'shell', _tetherStartCommand],
      ).timeout(_adbCommandTimeout);
      if (startRes.exitCode != _exitSuccess) {
        debugPrint(
          'AdbTetherCameraBridge: launch failed (${startRes.exitCode}): ${startRes.stderr}',
        );
        return null;
      }
      await Future<void>.delayed(_startupGraceDelay);
      final fwdRes = await Process.run(
        _adbExecutable,
        <String>[
          '-s',
          resolvedSerial,
          'forward',
          'tcp:0',
          _abstractSocketSpec,
        ],
      ).timeout(_adbCommandTimeout);
      final port = int.tryParse(fwdRes.stdout.toString().trim());
      if (fwdRes.exitCode != _exitSuccess || port == null || port <= 0) {
        debugPrint(
          'AdbTetherCameraBridge: adb forward failed: ${fwdRes.stdout} ${fwdRes.stderr}',
        );
        return null;
      }
      final cacheDir = cacheDirOverride ??
          await Directory.systemTemp.createTemp(_cacheDirPrefix);
      final bridge = AdbTetherCameraBridge._(
        serial: resolvedSerial,
        localPort: port,
        cacheDir: cacheDir,
      );
      await bridge._ensureConnected();
      debugPrint(
        'AdbTetherCameraBridge: connected to $resolvedSerial on 127.0.0.1:$port',
      );
      return bridge;
    } on Object catch (err, st) {
      debugPrint('AdbTetherCameraBridge: unavailable: $err\n$st');
      return null;
    }
  }

  static Future<String?> _discoverFirstAdbSerial() async {
    final result = await Process.run(
      _adbExecutable,
      const <String>['devices'],
    ).timeout(_adbCommandTimeout);
    if (result.exitCode != _exitSuccess) {
      return null;
    }
    for (final line in result.stdout.toString().split('\n')) {
      final parts = line.trim().split(RegExp(r'\s+'));
      if (parts.length >= 2 && parts[1] == 'device' && parts[0].isNotEmpty) {
        return parts[0];
      }
    }
    return null;
  }

  @override
  Future<void> handlePlatformMessage(
    String channel,
    ByteData? data,
    PlatformMessageResponseCallback? callback,
  ) async {
    callback?.call(null);
  }

  @override
  Future<ByteData?>? send(String channel, ByteData? message) {
    if (channel != HardwareCameraChannelName.methods) {
      return ServicesBinding.instance.defaultBinaryMessenger
          .send(channel, message);
    }
    return _handleOutgoingChannelMessage(message);
  }

  @override
  void setMessageHandler(String channel, MessageHandler? handler) {}

  Future<ByteData?> _handleOutgoingChannelMessage(ByteData? message) async {
    if (message == null || _closed) {
      return null;
    }
    final call = _codec.decodeMethodCall(message);
    final rawEnvelope = await _sendFramedPayload(message);
    if (call.method != HardwareCameraMethod.captureStillPhoto.wire &&
        call.method != HardwareCameraMethod.releaseShutterFromZslRing.wire) {
      return rawEnvelope;
    }
    try {
      final decoded = _codec.decodeEnvelope(rawEnvelope);
      final materialized = await _materializeCaptureFiles(decoded);
      return _codec.encodeSuccessEnvelope(materialized);
    } on PlatformException {
      return rawEnvelope;
    }
  }

  Future<Object?> _materializeCaptureFiles(Object? decoded) async {
    if (decoded is! Map<Object?, Object?>) {
      return decoded;
    }
    final negatives = decoded[_negativesKey];
    if (negatives is! List<Object?>) {
      return decoded;
    }
    final outNegs = <Object?>[];
    for (final entry in negatives) {
      if (entry is Map<Object?, Object?> &&
          entry[_tetherInlineBytesKey] is Uint8List) {
        final bytes = entry[_tetherInlineBytesKey]! as Uint8List;
        final rawName =
            (entry[_tetherFileNameKey] as String?) ?? _fallbackNegativeName;
        final safeName = rawName.replaceAll(RegExp(r'[^A-Za-z0-9._-]'), '_');
        final idx = ++_fileCounter;
        final outFile = File('${_cacheDir.path}/${idx}_$safeName');
        await outFile.writeAsBytes(bytes, flush: true);
        final rewritten = <Object?, Object?>{
          for (final kv in entry.entries)
            if (kv.key != _tetherInlineBytesKey && kv.key != _tetherFileNameKey)
              kv.key: kv.value,
          _pathKey: outFile.path,
        };
        outNegs.add(rewritten);
      } else {
        outNegs.add(entry);
      }
    }
    return <Object?, Object?>{
      ...decoded,
      _negativesKey: outNegs,
    };
  }

  Future<ByteData> _sendFramedPayload(ByteData payload) {
    final completer = Completer<ByteData>();
    final prev = _sendQueue;
    late final Future<void> step;
    step = () async {
      if (prev != null) {
        await prev;
      }
      try {
        final reply = await _roundTripOnce(payload);
        completer.complete(reply);
      } on Object catch (err, st) {
        _resetSocket();
        completer.completeError(err, st);
      } finally {
        if (identical(_sendQueue, step)) {
          _sendQueue = null;
        }
      }
    }();
    _sendQueue = step;
    return completer.future;
  }

  Future<ByteData> _roundTripOnce(ByteData payload) async {
    final sock = await _ensureConnected();
    final replyCompleter = Completer<ByteData>();
    _pendingReply = replyCompleter;
    final len = payload.lengthInBytes;
    final header = ByteData(_frameHeaderBytes)..setUint32(0, len);
    sock.add(header.buffer.asUint8List());
    sock.add(
      payload.buffer.asUint8List(payload.offsetInBytes, payload.lengthInBytes),
    );
    await sock.flush();
    return replyCompleter.future.timeout(_rpcTimeout);
  }

  Future<Socket> _ensureConnected() async {
    final existing = _socket;
    if (existing != null) {
      return existing;
    }
    final sock = await Socket.connect(
      InternetAddress.loopbackIPv4,
      localPort,
      timeout: _connectTimeout,
    );
    sock.setOption(SocketOption.tcpNoDelay, true);
    _socket = sock;
    _rxBuffer.clear();
    _expectedFrameBytes = null;
    _socketSub = sock.listen(
      _onSocketData,
      onError: (Object err, StackTrace st) {
        final pending = _pendingReply;
        _pendingReply = null;
        if (pending != null && !pending.isCompleted) {
          pending.completeError(err, st);
        }
        _resetSocket();
      },
      onDone: () {
        final pending = _pendingReply;
        _pendingReply = null;
        if (pending != null && !pending.isCompleted) {
          pending.completeError(
            const SocketException('ADB camera tether socket closed'),
          );
        }
        _resetSocket();
      },
      cancelOnError: true,
    );
    return sock;
  }

  void _onSocketData(Uint8List chunk) {
    _rxBuffer.add(chunk);
    while (true) {
      var needed = _expectedFrameBytes;
      if (needed == null) {
        if (_rxBuffer.length < _frameHeaderBytes) {
          return;
        }
        final all = _rxBuffer.takeBytes();
        final hdr = ByteData.sublistView(all, 0, _frameHeaderBytes);
        needed = hdr.getUint32(0);
        if (needed <= 0 || needed > _maxResponseBytes) {
          final pending = _pendingReply;
          _pendingReply = null;
          pending?.completeError(
            FormatException('Invalid tether frame size: $needed'),
          );
          _resetSocket();
          return;
        }
        _expectedFrameBytes = needed;
        if (all.length > _frameHeaderBytes) {
          _rxBuffer.add(Uint8List.sublistView(all, _frameHeaderBytes));
        }
      }
      if (_rxBuffer.length < needed) {
        return;
      }
      final all = _rxBuffer.takeBytes();
      final frame = Uint8List.fromList(Uint8List.sublistView(all, 0, needed));
      if (all.length > needed) {
        _rxBuffer.add(Uint8List.sublistView(all, needed));
      }
      _expectedFrameBytes = null;
      final pending = _pendingReply;
      _pendingReply = null;
      if (pending != null && !pending.isCompleted) {
        pending.complete(ByteData.sublistView(frame));
      }
    }
  }

  void _resetSocket() {
    final sub = _socketSub;
    _socketSub = null;
    if (sub != null) {
      unawaited(sub.cancel());
    }
    _socket?.destroy();
    _socket = null;
    _rxBuffer.clear();
    _expectedFrameBytes = null;
  }

  /// Releases the forwarded TCP socket and removes the ADB port forward.
  Future<void> close() async {
    if (_closed) {
      return;
    }
    _closed = true;
    _resetSocket();
    try {
      await Process.run(
        _adbExecutable,
        <String>['-s', serial, 'forward', '--remove', 'tcp:$localPort'],
      ).timeout(_adbCommandTimeout);
    } on Object catch (err) {
      debugPrint('AdbTetherCameraBridge: forward cleanup ignored: $err');
    }
  }
}
