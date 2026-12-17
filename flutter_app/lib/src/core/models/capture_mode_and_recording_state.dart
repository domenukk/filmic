const int _secondsPerMinute = 60;
const int _mmSsPadWidth = 2;
const String _mmSsPadChar = '0';

/// Formats a [Duration] as `MM:SS` (`00:12`, `01:05`, etc.) for `S7` HUD and Darkroom badges.
String formatClipDurationMmSs(Duration duration) {
  final totalSeconds = duration.inSeconds < 0 ? 0 : duration.inSeconds;
  final minutes = (totalSeconds ~/ _secondsPerMinute)
      .toString()
      .padLeft(_mmSsPadWidth, _mmSsPadChar);
  final seconds = (totalSeconds % _secondsPerMinute)
      .toString()
      .padLeft(_mmSsPadWidth, _mmSsPadChar);
  return '$minutes:$seconds';
}

/// Shutter drive & capture format modes (`S6` still modes + `S7` photo/video mode toggle).
enum CaptureMode {
  singleRawDng(
    code: 'JPEG + DNG',
    label: '16-Bit DNG + JPEG',
    frameCount: 1,
    includesDng: true,
  ),
  singleFilmJpeg(
    code: 'JPEG Only',
    label: 'Film JPEG',
    frameCount: 1,
    includesDng: false,
  ),
  burstStack4x(
    code: 'Low-Light 4×',
    label: '4-Frame RAW Merge',
    frameCount: 4,
    includesDng: true,
  ),
  bracketHdr3x(
    code: 'Bracket 3×',
    label: '±1.5 EV Bracket',
    frameCount: 3,
    includesDng: false,
  ),
  multiExposure2x(
    code: 'Double Exp',
    label: '2-Frame Double Exposure',
    frameCount: 2,
    includesDng: true,
  ),
  photo(
    code: 'JPEG + DNG',
    label: '16-Bit DNG + JPEG',
    frameCount: 1,
    includesDng: true,
  ),
  video(
    code: 'Video',
    label: 'Cinema Video',
    frameCount: 1,
    includesDng: false,
  );

  const CaptureMode({
    required this.code,
    required this.label,
    this.frameCount = 1,
    this.includesDng = false,
  });

  final String code;
  final String label;
  final int frameCount;
  final bool includesDng;

  /// Still photo formats (`S6` still shutter drive modes).
  static const List<CaptureMode> stillModes = <CaptureMode>[
    CaptureMode.singleRawDng,
    CaptureMode.singleFilmJpeg,
    CaptureMode.burstStack4x,
    CaptureMode.bracketHdr3x,
    CaptureMode.multiExposure2x,
  ];

  /// Still photo formats supported by the current hardware/feed source.
  /// When RAW sensor capture is unavailable and the user is not on the
  /// synthetic calibration bench, only JPEG-compatible still modes are offered.
  static List<CaptureMode> availableStillModes({
    required bool supportsRawSensor,
    required bool isCalibrationBench,
  }) {
    if (supportsRawSensor || isCalibrationBench) {
      return stillModes;
    }
    return const <CaptureMode>[
      CaptureMode.singleFilmJpeg,
      CaptureMode.multiExposure2x,
    ];
  }

  /// Effective HUD format badge for this mode given runtime sensor capabilities.
  /// Both [CaptureMode.photo] and [CaptureMode.singleRawDng] save 16-bit DNG +
  /// graded JPEG on RAW-capable sensors (`JPG+DNG`), and fall back to `JPG` on
  /// JPEG-only hardware.
  String effectiveBadge({
    required bool supportsRawSensor,
    required bool isCalibrationBench,
  }) {
    if (supportsRawSensor || isCalibrationBench) {
      return switch (this) {
        CaptureMode.photo || CaptureMode.singleRawDng => 'JPG+DNG',
        CaptureMode.singleFilmJpeg => 'JPG',
        CaptureMode.burstStack4x => '4× RAW',
        CaptureMode.bracketHdr3x => '3× EV',
        CaptureMode.multiExposure2x => '2× EXP',
        CaptureMode.video => 'VIDEO',
      };
    }
    return switch (this) {
      CaptureMode.multiExposure2x => '2× EXP',
      CaptureMode.video => 'VIDEO',
      CaptureMode.photo ||
      CaptureMode.singleRawDng ||
      CaptureMode.singleFilmJpeg ||
      CaptureMode.burstStack4x ||
      CaptureMode.bracketHdr3x =>
        'JPG',
    };
  }

  /// Media capture modes (`S7` photo vs video toggle).
  static const List<CaptureMode> mediaModes = <CaptureMode>[
    CaptureMode.photo,
    CaptureMode.video,
  ];

  /// True when the camera is in cinema video recording mode (`S7`).
  bool get isVideo => this == CaptureMode.video;

  /// True when the camera is in any still photography mode (`S6`/`S7`).
  bool get isPhoto => this != CaptureMode.video;

  /// True when the camera is in normal single-exposure photo mode (`JPEG + DNG` or `JPEG Only`).
  bool get isSingleShotPhoto =>
      this == CaptureMode.photo ||
      this == CaptureMode.singleRawDng ||
      this == CaptureMode.singleFilmJpeg;

  /// True when a multi-frame computational mode or cinema video mode is active.
  bool get isSpecialDriveOrVideoMode => !isSingleShotPhoto;
}

/// Sealed state machine for `S7` / `S7b` video recording lifecycle.
sealed class RecordingState {
  const RecordingState();
}

/// Video recorder is idle and ready to arm.
final class RecordingIdle extends RecordingState {
  const RecordingIdle();
}

/// Video recorder is arming the encoder and audio/muxer pipeline.
final class RecordingArming extends RecordingState {
  const RecordingArming();
}

/// Video recorder is actively encoding frames (`REC MM:SS`).
final class RecordingActive extends RecordingState {
  const RecordingActive({
    this.elapsed = Duration.zero,
    this.droppedFrames = 0,
    this.audioMutedByPermission = false,
  });

  final Duration elapsed;
  final int droppedFrames;
  final bool audioMutedByPermission;

  String get formattedElapsed => formatClipDurationMmSs(elapsed);
}

/// Video recorder is finalizing the MP4/MOV container and XMP sidecar.
final class RecordingFinalizing extends RecordingState {
  const RecordingFinalizing();
}

/// Video clip has been finalized and saved to the roll & system library.
final class RecordingSaved extends RecordingState {
  const RecordingSaved({required this.clipId});

  final String clipId;
}

/// Video recording failed with an explicit diagnostic reason.
final class RecordingFailed extends RecordingState {
  const RecordingFailed({required this.reason});

  final String reason;
}
