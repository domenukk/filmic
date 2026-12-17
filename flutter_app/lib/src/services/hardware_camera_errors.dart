/// Typed failures of the hardware camera stack.
///
/// The controller surfaces these to the UI (`CaptureStatusFailed`); nothing
/// is replaced by preview or synthetic frames.
sealed class HardwareCameraException implements Exception {
  const HardwareCameraException(this.message);

  final String message;

  /// Short, user-readable category shown before [message].
  String get category;

  @override
  String toString() => '$category: $message';
}

/// The platform channel returned a payload that violates the channel contract.
final class HardwareCameraProtocolException extends HardwareCameraException {
  const HardwareCameraProtocolException(super.message);

  @override
  String get category => 'Camera protocol error';
}

/// The native camera stack reported a capture failure.
final class HardwareCaptureFailedException extends HardwareCameraException {
  const HardwareCaptureFailedException({
    required this.code,
    required String message,
  }) : super(message);

  /// Native error code (for example `CAPTURE_FAILED`).
  final String code;

  @override
  String get category => 'Camera capture failed ($code)';
}

/// No camera stack can take a full-resolution photo on this device/browser.
final class HardwareCaptureUnavailableException
    extends HardwareCameraException {
  const HardwareCaptureUnavailableException(super.message);

  @override
  String get category => 'Camera unavailable';
}

/// Polling the live preview failed.
final class PreviewFramePollException extends HardwareCameraException {
  const PreviewFramePollException(super.message);

  @override
  String get category => 'Preview frame error';
}

/// The gravity / accelerometer stream failed or is unavailable.
final class GravitySensorException extends HardwareCameraException {
  const GravitySensorException(super.message);

  @override
  String get category => 'Gravity sensor error';
}

/// Web-specific W3C MediaDevices / getUserMedia DOM exceptions.
sealed class WebCameraMediaException extends HardwareCameraException {
  const WebCameraMediaException(super.message, {this.rawDetails});

  final String? rawDetails;
}

final class WebCameraPermissionDeniedException extends WebCameraMediaException {
  const WebCameraPermissionDeniedException([
    super.message = 'Camera permission was denied in browser settings.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera permission denied';
}

final class WebCameraNotFoundException extends WebCameraMediaException {
  const WebCameraNotFoundException([
    super.message = 'No camera hardware detected on this device.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'No camera detected';
}

final class WebCameraBusyException extends WebCameraMediaException {
  const WebCameraBusyException([
    super.message =
        'The camera device is already in use by another application or tab.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera busy';
}

final class WebCameraOverconstrainedException extends WebCameraMediaException {
  const WebCameraOverconstrainedException([
    super.message =
        'The requested resolution or framerate is not supported by this camera.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Requested resolution unavailable';
}

final class WebCameraInsecureContextException extends WebCameraMediaException {
  const WebCameraInsecureContextException([
    super.message =
        'Camera access requires a secure HTTPS connection or localhost.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera requires HTTPS';
}

final class WebCameraAbortException extends WebCameraMediaException {
  const WebCameraAbortException([
    super.message = 'Camera stream or capture operation was aborted.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera operation aborted';
}

final class WebCameraNotSupportedException extends WebCameraMediaException {
  const WebCameraNotSupportedException([
    super.message =
        'The requested format or camera feature is not supported by this browser.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera feature unsupported';
}

final class WebCameraInvalidStateException extends WebCameraMediaException {
  const WebCameraInvalidStateException([
    super.message =
        'The camera or video recorder is in an invalid state for this operation.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera state invalid';
}

final class WebCameraTimeoutException extends WebCameraMediaException {
  const WebCameraTimeoutException([
    super.message = 'Camera device or frame capture timed out.',
    String? rawDetails,
  ]) : super(rawDetails: rawDetails);

  @override
  String get category => 'Camera timed out';
}

final class WebCameraGeneralException extends WebCameraMediaException {
  const WebCameraGeneralException(
    super.message, {
    this.errorName = 'UnknownError',
    super.rawDetails,
  });

  final String errorName;

  @override
  String get category => 'Web camera error';
}

/// Helper function to strip recursive JS prefixes (`DOMException:`, `Error:`, `Uncaught ...`).
String cleanJsErrorDetails(String rawError, [String? knownPrefix]) {
  var s = rawError.trim();
  final prefixes = <RegExp>[
    RegExp(r'^Uncaught\s+\(in\s+promise\)\s*', caseSensitive: false),
    RegExp(r'^DOMException:\s*', caseSensitive: false),
    RegExp(r'^Error:\s*', caseSensitive: false),
    RegExp(r'^JsError:\s*', caseSensitive: false),
    if (knownPrefix != null)
      RegExp('^${RegExp.escape(knownPrefix)}:\\s*', caseSensitive: false),
    RegExp(
      r'^(NotAllowedError|PermissionDeniedError|NotFoundError|DevicesNotFoundError|'
      r'NotReadableError|TrackStartError|OverconstrainedError|ConstraintNotSatisfiedError|'
      r'SecurityError|AbortError|NotSupportedError|InvalidStateError|TimeoutError|'
      r'TypeError|UnknownError):\s*',
      caseSensitive: false,
    ),
  ];

  var changed = true;
  while (changed) {
    changed = false;
    for (final prefix in prefixes) {
      if (prefix.hasMatch(s)) {
        s = s.replaceFirst(prefix, '').trim();
        changed = true;
      }
    }
  }
  return s.isNotEmpty ? s : rawError;
}

/// Helper function to map JS DOMExceptions/Error strings to strong typed exceptions.
HardwareCameraException mapJsMediaError(Object? error) {
  if (error == null) {
    return const WebCameraGeneralException('Unknown media error');
  }
  final errorStr = error.toString().trim();
  final lower = errorStr.toLowerCase();

  if (lower.contains('notallowed') || lower.contains('permissiondenied')) {
    return WebCameraPermissionDeniedException(
      'Camera permission was denied in browser settings.',
      cleanJsErrorDetails(errorStr, 'NotAllowedError'),
    );
  }
  if (lower.contains('notfound') || lower.contains('devicesnotfound')) {
    return WebCameraNotFoundException(
      'No camera hardware detected on this device.',
      cleanJsErrorDetails(errorStr, 'NotFoundError'),
    );
  }
  if (lower.contains('notreadable') || lower.contains('trackstart')) {
    return WebCameraBusyException(
      'The camera device is already in use by another application or tab.',
      cleanJsErrorDetails(errorStr, 'NotReadableError'),
    );
  }
  if (lower.contains('overconstrained') ||
      lower.contains('constraintnotsatisfied')) {
    return WebCameraOverconstrainedException(
      'The requested resolution or framerate is not supported by this camera.',
      cleanJsErrorDetails(errorStr, 'OverconstrainedError'),
    );
  }
  if (lower.contains('security') || lower.contains('insecure')) {
    return WebCameraInsecureContextException(
      'Camera access requires a secure HTTPS connection or localhost.',
      cleanJsErrorDetails(errorStr, 'SecurityError'),
    );
  }
  if (lower.contains('aborterror') || lower.contains('operation aborted')) {
    return WebCameraAbortException(
      'Camera stream or capture operation was aborted.',
      cleanJsErrorDetails(errorStr, 'AbortError'),
    );
  }
  if (lower.contains('notsupportederror') || lower.contains('not supported')) {
    return WebCameraNotSupportedException(
      'The requested format or camera feature is not supported by this browser.',
      cleanJsErrorDetails(errorStr, 'NotSupportedError'),
    );
  }
  if (lower.contains('invalidstateerror')) {
    return WebCameraInvalidStateException(
      'The camera or video recorder is in an invalid state for this operation.',
      cleanJsErrorDetails(errorStr, 'InvalidStateError'),
    );
  }
  if (lower.contains('timeouterror')) {
    return WebCameraTimeoutException(
      'Camera device or frame capture timed out.',
      cleanJsErrorDetails(errorStr, 'TimeoutError'),
    );
  }
  return WebCameraGeneralException(
    errorStr,
    rawDetails: cleanJsErrorDetails(errorStr),
  );
}
