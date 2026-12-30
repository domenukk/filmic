import '../constants/string_constants.dart';
import '../../rust/capture/error.dart';
import '../../services/hardware_camera_errors.dart';

/// Readable `kind: detail` text for a Rust [CaptureError] (its generated class
/// has no `toString`, so it would otherwise print `Instance of 'CaptureError'`).
String describeCaptureError(CaptureError error) {
  final detail = error.detail.trim();
  return detail.isEmpty ? error.kind.name : '${error.kind.name}: $detail';
}

/// Central user-facing error sanitizer for Filmic.
///
/// Strips raw Dart exception prefixes (`Bad state:`, `Exception:`, `StateError:`,
/// `PlatformException(...)`, `AssertionError:`) and translates internal runtime or
/// hardware failure states into concise, actionable photographer copy.
abstract final class FilmicErrorSanitizer {
  static const String _defaultError = 'Unexpected error.';
  static const String _defaultIssue = 'Unexpected issue.';
  static const String _offlineMessage = StringConstants.liveCameraNotStreaming;
  static const String _webGpuUnavailableMessage =
      StringConstants.webGpuViewfinderUnavailableReason;
  static const String _webGpuUnavailableWithDetailPrefix =
      '${StringConstants.webGpuViewfinderUnavailableReason} (';
  static const String _captureFailedMessage = 'Capture failed.';
  static const String _hardwareCaptureFailedPrefix = 'Camera capture failed (';
  static const String _storageFullMessage =
      StringConstants.captureErrorStorageFullMessage;
  static const String _timedOutMessage =
      StringConstants.captureErrorTimedOutMessage;
  static const String _noCameraMessage = 'No camera detected.';
  static const String _permissionDeniedMessage = 'Camera access denied.';
  static const String _cameraBusyMessage = 'Camera in use by another app.';
  static const String _resolutionUnavailableMessage =
      'Unsupported camera resolution.';
  static const String _httpsRequiredMessage =
      'Camera requires HTTPS or localhost.';
  static const String _outOfMemoryMessage = 'Low memory during processing.';

  static const List<String> _runtimeExceptionPrefixes = <String>[
    'Bad state:',
    'StateError:',
    'Exception:',
    'AssertionError:',
    'Error:',
    'DOMException:',
  ];

  static const List<String> _knownCategoryPrefixes = <String>[
    'Camera start failed:',
    'No camera detected:',
    'Camera permission denied:',
    'Camera busy:',
    'Requested resolution unavailable:',
    'Camera requires HTTPS:',
    'Camera operation aborted:',
    'Camera feature unsupported:',
    'Camera state invalid:',
    'Camera timed out:',
    'Web camera error:',
    'Not connected:',
  ];

  static const List<String> _offlineNeedles = <String>[
    'camera_not_active',
    'camera not active',
    'camera is not streaming',
    'not streaming',
    'feed is offline',
    'no live camera session',
    'startlivestream',
    'session is not active',
    'camera session is not active',
  ];

  static const String _cameraNotActiveCode = 'CAMERA_NOT_ACTIVE';
  static const String _genericCaptureFailedCode = 'CAPTURE_FAILED';
  static const String _genericHardwareCaptureFailedPrefix =
      'Camera capture failed (CAPTURE_FAILED):';
  static const String _timeoutExceptionPrefix = 'timeoutexception';
  static final RegExp _platformExceptionPattern = RegExp(
    r'^PlatformException\([^,]+,\s*([^,]+)',
  );

  static const List<String> _storageFullNeedles = <String>[
    'no space left on device',
    'enospc',
    'quotaexceedederror',
    'quota exceeded',
    'insufficient storage',
  ];

  static const List<String> _noCameraNeedles = <String>[
    'notfound',
    'devicesnotfound',
    'no video capture hardware found',
    'requested device not found',
    'no back camera',
    'no front camera',
    'no_camera',
  ];

  static const List<String> _permissionDeniedNeedles = <String>[
    'notallowed',
    'permission was denied',
    'permission denied',
    'permission required',
  ];

  static const List<String> _cameraBusyNeedles = <String>[
    'notreadable',
    'trackstart',
    'device in use',
    'camera_in_use',
  ];

  static const List<String> _resolutionUnavailableNeedles = <String>[
    'overconstrained',
    'constraintnotsatisfied',
  ];

  static const List<String> _httpsRequiredNeedles = <String>[
    'securityerror',
    'insecure context',
  ];

  static const List<String> _outOfMemoryNeedles = <String>[
    'out of memory',
    'oom',
  ];

  static const List<String> _webGpuUnavailableNeedles = <String>[
    'no webgpu adapter',
    'noop not requested',
    'no suitable graphics adapter',
    'webgpu found no adapters',
    'webgpu unavailable',
  ];

  static bool _containsAny(String lower, List<String> needles) =>
      needles.any(lower.contains);

  /// Whether [rawMessage] describes a missing or unsupported WebGPU / `wgpu`
  /// graphics adapter (including verbose backend probe dumps).
  static bool isWebGpuAdapterUnavailable(String rawMessage) {
    final trimmed = rawMessage.trim();
    if (trimmed.startsWith(_webGpuUnavailableWithDetailPrefix)) {
      return true;
    }
    return _containsAny(trimmed.toLowerCase(), _webGpuUnavailableNeedles);
  }

  /// Alias for [sanitize] providing explicit copy sanitization for SnackBar and HUD readouts.
  static String sanitizeMessage(Object? error) => sanitize(error);

  /// Transforms any [error] into a polished, polite, non-technical message.
  static String sanitize(Object? error) {
    if (error == null) {
      return _defaultIssue;
    }

    if (error is HardwareCameraException) {
      final sanitizedHardware = _sanitizeHardwareException(error);
      if (sanitizedHardware != null) {
        return sanitizedHardware;
      }
    }

    final message = _cleanRawErrorMessage(error);
    return _matchErrorMessagePattern(message);
  }

  static String? _sanitizeHardwareException(HardwareCameraException error) {
    if (isWebGpuAdapterUnavailable(error.message)) {
      return _webGpuUnavailableMessage;
    }
    final msgLower = error.message.toLowerCase();
    final isOffline =
        _containsAny(msgLower, _offlineNeedles) ||
        msgLower.contains('not active') ||
        msgLower.contains('offline');

    if (error is HardwareCaptureFailedException) {
      final codeUpper = error.code.trim().toUpperCase();
      final cleanedDetail = _cleanRawErrorMessage(error.message).trim();
      final detailLower = cleanedDetail.toLowerCase();
      if (codeUpper == _cameraNotActiveCode ||
          isOffline ||
          _containsAny(detailLower, _offlineNeedles)) {
        return _offlineMessage;
      }
      final matchedKnown =
          _matchActionableHardwareNeedles(detailLower) ??
          _matchActionableHardwareNeedles(msgLower);
      if (matchedKnown != null) {
        return matchedKnown;
      }
      final isBareDetail =
          cleanedDetail.isEmpty || _isBareCaptureFailureMessage(detailLower);
      if (isBareDetail &&
          (codeUpper.isEmpty || codeUpper == _genericCaptureFailedCode)) {
        return _captureFailedMessage;
      }
      if (isBareDetail) {
        return 'Camera capture failed ($codeUpper).';
      }
      return 'Camera capture failed ($codeUpper): $cleanedDetail';
    }

    if (isOffline) {
      return _offlineMessage;
    }
    final cleanedDetail = _cleanRawErrorMessage(error.message).trim();
    final detailLower = cleanedDetail.toLowerCase();
    if (_containsAny(detailLower, _offlineNeedles)) {
      return _offlineMessage;
    }
    final matchedKnown =
        _matchActionableHardwareNeedles(detailLower) ??
        _matchActionableHardwareNeedles(msgLower);
    if (matchedKnown != null) {
      return matchedKnown;
    }
    if (detailLower.startsWith(_timeoutExceptionPrefix)) {
      return _timedOutMessage;
    }
    if (cleanedDetail.isEmpty) {
      return '${error.category}.';
    }
    return '${error.category}: $cleanedDetail';
  }

  static String? _matchActionableHardwareNeedles(String lower) {
    if (_containsAny(lower, _storageFullNeedles)) {
      return _storageFullMessage;
    }
    if (_containsAny(lower, _noCameraNeedles)) {
      return _noCameraMessage;
    }
    if (_containsAny(lower, _permissionDeniedNeedles)) {
      return _permissionDeniedMessage;
    }
    if (_containsAny(lower, _cameraBusyNeedles)) {
      return _cameraBusyMessage;
    }
    if (_containsAny(lower, _resolutionUnavailableNeedles)) {
      return _resolutionUnavailableMessage;
    }
    if (_containsAny(lower, _httpsRequiredNeedles)) {
      return _httpsRequiredMessage;
    }
    if (_containsAny(lower, _outOfMemoryNeedles)) {
      return _outOfMemoryMessage;
    }
    return null;
  }

  static String _cleanRawErrorMessage(Object error) {
    var message = error is CaptureError
        ? describeCaptureError(error)
        : error.toString().trim();
    final stackTraceIdx = message.indexOf('\n#0');
    if (stackTraceIdx >= 0) {
      message = message.substring(0, stackTraceIdx).trimRight();
    }
    final newlineIdx = message.indexOf('\n');
    if (newlineIdx >= 0) {
      message = message.substring(0, newlineIdx).trimRight();
    }
    message = message.replaceAll('\r', '').trim();

    for (final prefix in _runtimeExceptionPrefixes) {
      message = _stripPrefix(message, prefix);
    }

    for (final prefix in _knownCategoryPrefixes) {
      message = _stripPrefix(message, prefix);
    }

    if (message.startsWith('PlatformException(')) {
      message = _extractPlatformExceptionMessage(message);
    }
    return message;
  }

  static const List<String> _bareCaptureFailureMessages = <String>[
    'capture failed',
    'capture failed.',
    'capture_failed',
    'failed to capture photo',
    'failed to capture photo.',
  ];

  static bool _isBareCaptureFailureMessage(String lower) =>
      _bareCaptureFailureMessages.contains(lower.trim());

  static String _matchErrorMessagePattern(String message) {
    final trimmed = message.trim();
    final lower = trimmed.toLowerCase();
    if (_containsAny(lower, _webGpuUnavailableNeedles)) {
      return _webGpuUnavailableMessage;
    }
    if (_containsAny(lower, _offlineNeedles)) {
      return _offlineMessage;
    }
    if (trimmed.startsWith(_hardwareCaptureFailedPrefix)) {
      if (trimmed.startsWith(_genericHardwareCaptureFailedPrefix)) {
        final suffix = trimmed
            .substring(_genericHardwareCaptureFailedPrefix.length)
            .trim();
        if (suffix.isEmpty ||
            _isBareCaptureFailureMessage(suffix.toLowerCase())) {
          return _captureFailedMessage;
        }
      }
      return trimmed;
    }
    if (_isBareCaptureFailureMessage(lower)) {
      return _captureFailedMessage;
    }
    if (_containsAny(lower, _storageFullNeedles)) {
      return _storageFullMessage;
    }
    if (lower.startsWith(_timeoutExceptionPrefix)) {
      return _timedOutMessage;
    }

    final matchedActionable = _matchActionableHardwareNeedles(lower);
    if (matchedActionable != null) {
      return matchedActionable;
    }

    return trimmed.isNotEmpty ? trimmed : _defaultError;
  }

  static String _stripPrefix(String text, String prefix) {
    if (text.startsWith(prefix)) {
      return text.substring(prefix.length).trim();
    }
    return text;
  }

  static String _extractPlatformExceptionMessage(String text) {
    final match = _platformExceptionPattern.firstMatch(text);
    if (match != null) {
      final extracted = match.group(1)?.trim();
      if (extracted != null && extracted.isNotEmpty && extracted != 'null') {
        return extracted;
      }
    }
    return text;
  }
}
