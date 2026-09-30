/// User-facing copy for the live camera plates, Calibration Bench, and roll.
library;

abstract final class StringConstants {
  // Viewfinder plates.
  static const String plateConnectingTitle = 'Starting camera…';
  static const String plateNoCameraTitle = 'No camera connected';
  static const String plateWaitingForFrameTitle = 'Waiting for the first frame';
  static const String plateEmptyRollTitle = 'No photos yet';
  static const String plateEmptyRollDetail =
      'Photos you take appear here and stay after the app restarts.';
  static const String plateRetryLabel = 'Retry';
  static const String plateBenchHint =
      'Testing without a camera? Settings → Calibration Bench.';

  // Live camera failure reasons.
  static const String liveCameraStartFailed = 'The camera did not start.';
  static const String liveCameraStreamEnded = 'The camera stopped sending frames.';
  static const String liveCameraNotStreaming =
      'The camera is not streaming. Connect a camera and tap Retry.';
  static const String noLiveFrameForAwb =
      'No live frame yet: white balance can only be measured from a frame.';

  // Settings → Calibration Bench.
  static const String settingsCameraSourceSection = 'CAMERA SOURCE';
  static const String settingsBenchSceneLabel = 'Bench Scene';
  static const String settingsLiveStatusLabel = 'Camera';
  static const String liveStatusIdle = 'Off (bench active)';
  static const String liveStatusConnecting = 'Connecting';
  static const String liveStatusStreaming = 'Streaming';
  static const String liveStatusUnavailable = 'Not connected';
  static const String sensorModeNoFrame = 'no frame';

  // Persistent roll.
  static const String rollSaveFailed =
      'was developed but could not be saved to the roll:';
  static const String rollDamagedTitle = 'Damaged';

  // S2 Output resolution selector.
  static const String settingsOutputResolutionLabel = 'Resolution';
  static const String outputResolutionNativeCode = 'Native';
  static const String outputResolutionNativeLabel = 'Full Sensor';
  static const String outputResolutionMp24Code = '24 MP';
  static const String outputResolutionMp24Label = '24 Megapixels';
  static const String outputResolutionMp16Code = '16 MP';
  static const String outputResolutionMp16Label = '16 Megapixels';
  static const String outputResolutionMp12Code = '12 MP';
  static const String outputResolutionMp12Label = '12 Megapixels';

  // S3 Lens routing, framing view mode, and Darkroom full negative.
  static const String defaultMainCameraId = '0';
  static const String megapixelUnitSuffix = 'MP';
  static const String framingModeCropCode = 'Crop';
  static const String framingModeCropLabel = 'Crop View';
  static const String framingModeLinesCode = 'Lines';
  static const String framingModeLinesLabel = 'Frame Lines';
  static const String darkroomFullNegativeLabel = 'Full Negative';

  // S8 Focus action telemetry.
  static const String focusLockedSummaryPrefix = 'AF Lock · ';
}

