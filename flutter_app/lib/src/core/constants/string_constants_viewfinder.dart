/// User-facing copy dedicated to the Viewfinder workspace and recording HUD.
library;

abstract final class FilmicViewfinderStrings {
  // Mid-recording still snapshot & disabled shutter deck action tooltips.
  static const String shutterTakePhotoTooltip = 'Take Photo';
  static const String shutterPhotoUnavailableWhileRecordingTooltip =
      'Photo unavailable while recording';
  static const String shutterCameraSwitchUnavailableWhileRecordingTooltip =
      'Camera switch unavailable while recording';

  // Read-only tooltips for Pro-AV HUD controls locked during live recording.
  static const String proVideoFpsLockedTooltip =
      'Video Frame Rate (locked while recording)';
  static const String proVideoStabilizationLockedTooltip =
      'Video Stabilization (locked while recording)';
  static const String proAudioInputModeLockedTooltip =
      'Microphone Input (locked while recording)';
}
