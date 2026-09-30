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
