part of 'web_video_media_service.dart';

/// Browser video development output paired with actual encoded geometry/timing.
final class WebDevelopedVideoResult {
  const WebDevelopedVideoResult({
    required this.clip,
    required this.width,
    required this.height,
    required this.fps,
    required this.durationMs,
  });

  final DevelopedVideoClip clip;
  final int width;
  final int height;
  final int fps;
  final int durationMs;
}

final class _ParsedWebTrimRange {
  const _ParsedWebTrimRange({
    required this.startMs,
    required this.endMs,
    required this.playbackSpeed,
    required this.hasCustomSpeed,
  });

  final int startMs;
  final int? endMs;
  final double playbackSpeed;
  final bool hasCustomSpeed;

  factory _ParsedWebTrimRange.fromRecipeJson(String recipeJson) {
    if (!hasWasmVideoMediaBindings()) {
      return _fallbackParseTrim(recipeJson);
    }
    final raw = wasmParseVideoTrimRangeJson(recipeJson);
    final decoded = jsonDecode(raw) as Map<String, Object?>;
    final startMs = (decoded['start_ms'] as num?)?.toInt() ?? 0;
    final endMs = (decoded['end_ms'] as num?)?.toInt();
    final speed = (decoded['playback_speed'] as num?)?.toDouble() ?? 1.0;
    final hasCustom = decoded['has_custom_speed'] == true;
    return _ParsedWebTrimRange(
      startMs: startMs < 0 ? 0 : startMs,
      endMs: endMs,
      playbackSpeed: speed.isFinite && speed > 0 ? speed : 1.0,
      hasCustomSpeed: hasCustom,
    );
  }

  static _ParsedWebTrimRange _fallbackParseTrim(String recipeJson) {
    try {
      final decoded = jsonDecode(recipeJson);
      if (decoded is Map<String, Object?>) {
        final startMs = (decoded['video_trim_start_ms'] as num?)?.toInt() ?? 0;
        final endMs = (decoded['video_trim_end_ms'] as num?)?.toInt();
        final rawSpeed =
            (decoded['video_playback_speed'] as num?)?.toDouble() ?? 1.0;
        final speed = rawSpeed.isFinite && rawSpeed > 0
            ? rawSpeed.clamp(0.25, 4.0)
            : 1.0;
        return _ParsedWebTrimRange(
          startMs: startMs < 0 ? 0 : startMs,
          endMs: endMs != null && endMs > startMs ? endMs : null,
          playbackSpeed: speed,
          hasCustomSpeed: (speed - 1.0).abs() > 1e-3,
        );
      }
    } on Object catch (err) {
      debugPrint('[WebVideoMediaService] fallback trim parse note: $err');
    }
    return const _ParsedWebTrimRange(
      startMs: 0,
      endMs: null,
      playbackSpeed: 1.0,
      hasCustomSpeed: false,
    );
  }
}

final class _LoadedWebVideo {
  const _LoadedWebVideo({
    required this.element,
    required this.width,
    required this.height,
    required this.durationSec,
  });

  final web.HTMLVideoElement element;
  final int width;
  final int height;
  final double durationSec;

  void dispose() {
    element.pause();
    element.removeAttribute('src');
    element.load();
  }
}

final class _DecodedTrimmedAudio {
  const _DecodedTrimmedAudio({
    required this.interleaved,
    required this.sampleRateHz,
    required this.channels,
  });

  final Float32List interleaved;
  final int sampleRateHz;
  final int channels;
}

final class _DevelopCancelledException implements Exception {
  const _DevelopCancelledException(this.jobId);
  final String jobId;

  @override
  String toString() => 'Web video development cancelled ($jobId)';
}
