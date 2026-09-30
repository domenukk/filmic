import 'dart:typed_data';

import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import 'camera_state.dart';

/// Formats a [Duration] as `MM:SS` (`00:12`, `01:05`, etc.) for `S7` HUD and Darkroom badges.
String formatClipDurationMmSs(Duration duration) {
  final totalSeconds = duration.inSeconds < 0 ? 0 : duration.inSeconds;
  final minutes = (totalSeconds ~/ 60).toString().padLeft(2, '0');
  final seconds = (totalSeconds % 60).toString().padLeft(2, '0');
  return '$minutes:$seconds';
}

/// Shutter drive & capture format modes (`S6` still modes + `S7` photo/video mode toggle).
enum CaptureMode {
  singleRawDng(
    code: 'RAW+JPG',
    label: '16-Bit DNG + JPEG',
    frameCount: 1,
    includesDng: true,
  ),
  singleFilmJpeg(
    code: 'JPG',
    label: 'Film JPEG',
    frameCount: 1,
    includesDng: false,
  ),
  burstStack4x(
    code: '4× Burst',
    label: '4-Frame RAW Merge',
    frameCount: 4,
    includesDng: true,
  ),
  bracketHdr3x(
    code: 'HDR',
    label: '±1.5 EV Bracket',
    frameCount: 3,
    includesDng: false,
  ),
  photo(
    code: 'STILL',
    label: 'PHOTO',
    frameCount: 1,
    includesDng: true,
  ),
  video(
    code: 'CINE',
    label: 'VIDEO',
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

  /// True when the camera is in cinema video recording mode (`S7`).
  bool get isVideo => this == CaptureMode.video;

  /// True when the camera is in any still photography mode (`S6`/`S7`).
  bool get isPhoto => this != CaptureMode.video;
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

/// Video recorder is actively encoding frames (`● REC MM:SS`).
final class RecordingActive extends RecordingState {
  const RecordingActive({
    this.elapsed = Duration.zero,
    this.droppedFrames = 0,
  });

  final Duration elapsed;
  final int droppedFrames;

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

/// Unified Darkroom roll entry (`S7`): either a still [PhotoRollItem] or a recorded [VideoRollItem].
sealed class RollItem {
  const RollItem();

  String get id;
  DateTime get capturedAt;
}

/// Still photo entry in the unified Darkroom roll.
final class PhotoRollItem extends RollItem {
  const PhotoRollItem({
    required this.photo,
    required this.capturedAt,
  });

  final CapturedFrameRecord photo;

  @override
  final DateTime capturedAt;

  @override
  String get id => photo.id;
}

/// Recorded graded SDR or 10-bit Log video clip entry in the unified Darkroom roll (`S7` & `S7b`).
final class VideoRollItem extends RollItem {
  const VideoRollItem({
    required this.id,
    required this.capturedAt,
    required this.videoFilePath,
    required this.posterBmpBytes,
    required this.width,
    required this.height,
    required this.fps,
    required this.duration,
    required this.droppedFrames,
    required this.is10BitLog,
    required this.logSourceLabel,
    required this.stockId,
    required this.recipeSnapshot,
    this.xmpSidecarPath,
    this.isPlayingInline = false,
    this.developedFromLogClipId,
  });

  @override
  final String id;

  @override
  final DateTime capturedAt;

  final String videoFilePath;
  final String? xmpSidecarPath;
  final Uint8List posterBmpBytes;
  final int width;
  final int height;
  final int fps;
  final Duration duration;
  final int droppedFrames;
  final bool is10BitLog;
  final String logSourceLabel;
  final FilmStockId stockId;
  final FilmRecipe recipeSnapshot;
  final bool isPlayingInline;
  final String? developedFromLogClipId;

  String get resolutionLabel => '$width×$height';
  String get fpsLabel => '${fps}fps';
  String get durationLabel => formatClipDurationMmSs(duration);

  VideoRollItem copyWith({
    String? id,
    DateTime? capturedAt,
    String? videoFilePath,
    String? xmpSidecarPath,
    Uint8List? posterBmpBytes,
    int? width,
    int? height,
    int? fps,
    Duration? duration,
    int? droppedFrames,
    bool? is10BitLog,
    String? logSourceLabel,
    FilmStockId? stockId,
    FilmRecipe? recipeSnapshot,
    bool? isPlayingInline,
    String? developedFromLogClipId,
  }) {
    return VideoRollItem(
      id: id ?? this.id,
      capturedAt: capturedAt ?? this.capturedAt,
      videoFilePath: videoFilePath ?? this.videoFilePath,
      xmpSidecarPath: xmpSidecarPath ?? this.xmpSidecarPath,
      posterBmpBytes: posterBmpBytes ?? this.posterBmpBytes,
      width: width ?? this.width,
      height: height ?? this.height,
      fps: fps ?? this.fps,
      duration: duration ?? this.duration,
      droppedFrames: droppedFrames ?? this.droppedFrames,
      is10BitLog: is10BitLog ?? this.is10BitLog,
      logSourceLabel: logSourceLabel ?? this.logSourceLabel,
      stockId: stockId ?? this.stockId,
      recipeSnapshot: recipeSnapshot ?? this.recipeSnapshot,
      isPlayingInline: isPlayingInline ?? this.isPlayingInline,
      developedFromLogClipId:
          developedFromLogClipId ?? this.developedFromLogClipId,
    );
  }
}
