/// Connection state of the live device camera and the viewfinder plates that
/// explain why no frame is shown.
library;

/// Connection state of the live device camera.
sealed class LiveCameraStatus {
  const LiveCameraStatus();
}

/// The live camera is not in use (the Calibration Bench is selected).
final class LiveCameraIdle extends LiveCameraStatus {
  const LiveCameraIdle();
}

/// Probing and starting the device camera.
final class LiveCameraConnecting extends LiveCameraStatus {
  const LiveCameraConnecting();
}

/// The device camera is streaming; the shutter can fire.
final class LiveCameraStreaming extends LiveCameraStatus {
  const LiveCameraStreaming();
}

/// No usable camera: missing hardware, permission denied, or start failure.
final class LiveCameraUnavailable extends LiveCameraStatus {
  const LiveCameraUnavailable({
    required this.reason,
    this.permissionDenied = false,
  });

  /// Human-readable cause reported by the camera stack.
  final String reason;

  /// The user has not granted camera access; only the system Settings can fix it.
  final bool permissionDenied;
}

/// Why a viewfinder surface shows a plate instead of an image.
enum ViewfinderPlateKind {
  /// Camera is starting up.
  connecting,

  /// No camera is connected (or it failed to start); offers Retry.
  noCamera,

  /// Camera is streaming but no frame has arrived yet.
  waitingForFrame,

  /// Darkroom has no photos to show yet.
  emptyRoll,
}
