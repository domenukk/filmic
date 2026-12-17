part of 'filmic_bridge_service.dart';

const int _defaultFallbackVideoFps = 24;
const double _millisecondsPerSecond = 1000.0;

/// Video resolution & frame-rate mode descriptor (`S13.1` / `S16.2`).
class VideoResolutionMode {
  const VideoResolutionMode({
    required this.width,
    required this.height,
    required this.fps,
  });

  final int width;
  final int height;
  final int fps;

  double get targetFrameBudgetMs =>
      _millisecondsPerSecond / (fps <= 0 ? _defaultFallbackVideoFps : fps);
}

/// Benchmark report for real-time filmic grading at a given [VideoResolutionMode] (`S13.1` / `S16.2`).
class VideoBenchmarkReport {
  const VideoBenchmarkReport({
    required this.mode,
    required this.avgFrameMs,
    required this.maxFrameMs,
    required this.budgetMs,
    required this.meetsRealtimeBudget,
  });

  final VideoResolutionMode mode;
  final double avgFrameMs;
  final double maxFrameMs;
  final double budgetMs;
  final bool meetsRealtimeBudget;
}

List<VideoModeOption> _filterBenchmarkCandidateModesImpl(
  List<VideoModeOption> candidates, {
  required bool onlySustainable,
}) {
  final evaluated = candidates
      .map(
        (c) => VideoModeOption(
          resolution: c.resolution,
          fps: c.fps,
          isSustainable: c.isSustainable &&
              c.measuredFrameMs <= c.fps.frameBudgetMs &&
              c.droppedFrames == 0,
          measuredFrameMs: c.measuredFrameMs,
          droppedFrames: c.droppedFrames,
        ),
      )
      .toList(growable: false);
  return onlySustainable
      ? evaluated.where((m) => m.isSustainable).toList(growable: false)
      : evaluated;
}

/// Video benchmark, 10-bit Log grading, temporal grain seed, and BMP scope
/// helpers on [FilmicBridgeService].
extension FilmicBridgeVideoX on FilmicBridgeService {
  /// Computes full [FrameScopes] (256-bin RGB/Luma histograms, 64-col IRE
  /// waveform, RGB Parade, 2D OKab Vectorscope) from an encoded preview/BMP buffer
  /// directly in Rust via [rust_api.computeScopesFromEncodedBytes].
  FrameScopes? computeScopesFromBmpBytes(
    Uint8List bmpBytes, {
    AwbAlgorithm awbAlgorithm = AwbAlgorithm.grayWorld,
  }) {
    if (bmpBytes.isEmpty) {
      return null;
    }
    return rust_api.computeScopesFromEncodedBytes(
      encodedBytes: bmpBytes,
      awbAlgorithm: awbAlgorithm,
    );
  }

  /// Grades a 10-bit hardware Log video frame buffer to an 8-bit RGB image buffer (`S13.3`).
  Uint8List developLogVideoFrame({
    required Uint16List logFrame10Bit,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
  }) =>
      rust_api.developLogVideoFrame(
        logFrame10Bit: logFrame10Bit,
        width: width,
        height: height,
        recipe: recipe,
        source: source,
      );

  /// Computes the canonical 180-degree shutter denominator (`2 * fps`) in Rust (`S13.2` / `S16.2`).
  int default180DegreeShutterDenominator(int fps) =>
      rust_api.default180DegreeShutterForFps(fps: fps < 0 ? 0 : fps);

  /// Computes a deterministic per-frame `SplitMix64` grain seed in `(0.0, 1000.0)` in Rust (`S7`, `S60.2c`).
  double nextVideoGrainSeed({
    required int baseSeed,
    required int frameIndex,
  }) =>
      rust_api.nextVideoGrainSeed(
        baseSeed: BigInt.from(baseSeed < 0 ? 0 : baseSeed),
        frameIndex: BigInt.from(frameIndex < 0 ? 0 : frameIndex),
      );

  /// Builds a deterministic 10-bit Log test pattern (`0..1023`) in Rust (`S13.1` / `S16.2`).
  Uint16List buildSynthetic10BitLogFrame({
    required int width,
    required int height,
    int frameIndex = 0,
  }) =>
      rust_api.buildSynthetic10BitLogFrameSamples(
        width: width < 0 ? 0 : width,
        height: height < 0 ? 0 : height,
        frameIndex: frameIndex < 0 ? 0 : frameIndex,
      );

  /// Benchmarks real-time filmic video grading for [mode] by executing the Rust
  /// `developLogVideoFrame` pipeline across sample frames (`S13.1` / `S16.2`).
  Future<VideoBenchmarkReport> benchmarkVideoGradingMode({
    required VideoResolutionMode mode,
    FilmRecipe? recipe,
    rust_api.HardwareLogSource source =
        rust_api.HardwareLogSource.filmicLogFromRaw,
    int sampleWidth = FilmicBridgeService._benchmarkDefaultWidth,
    int sampleHeight = FilmicBridgeService._benchmarkDefaultHeight,
    int sampleFrames = FilmicBridgeService._benchmarkSampleFrames,
  }) async {
    await FilmicBridgeService.ensureInitialized();
    final activeRecipe = recipe ?? defaultRecipe();
    final effectiveSource = FilmicBridgeService._effectiveLogSource(source);
    final effectiveFrames = sampleFrames < 1 ? 1 : sampleFrames;
    final sw = Stopwatch();
    var totalMs = 0.0;
    var maxMs = 0.0;

    for (var f = 0; f < effectiveFrames; f++) {
      final logFrame = buildSynthetic10BitLogFrame(
        width: sampleWidth,
        height: sampleHeight,
        frameIndex: f,
      );
      sw
        ..reset()
        ..start();
      final graded = developLogVideoFrame(
        logFrame10Bit: logFrame,
        width: sampleWidth,
        height: sampleHeight,
        recipe: activeRecipe,
        source: effectiveSource,
      );
      sw.stop();
      final frameMs = (sw.elapsedMicroseconds /
              FilmicBridgeService._microsecondsPerMillisecond)
          .clamp(FilmicBridgeService._minMeasuredFrameMs, double.infinity);
      if (graded.isEmpty) {
        throw StateError('benchmarkVideoGradingMode produced empty frame');
      }
      totalMs += frameMs;
      if (frameMs > maxMs) {
        maxMs = frameMs;
      }
    }

    final avgFrameMs = totalMs / effectiveFrames;
    final budgetMs = mode.targetFrameBudgetMs;
    return VideoBenchmarkReport(
      mode: mode,
      avgFrameMs: avgFrameMs,
      maxFrameMs: maxMs,
      budgetMs: budgetMs,
      meetsRealtimeBudget: avgFrameMs <= budgetMs,
    );
  }

  /// Benchmarks a list of `(VideoResolutionPreset, VideoFrameRate)` pairs through
  /// [benchmarkVideoGradingMode] and optionally filters to sustainable modes (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoPresets(
    List<(VideoResolutionPreset, VideoFrameRate)> presets, {
    required bool onlySustainable,
  }) async {
    await FilmicBridgeService.ensureInitialized();
    final benchmarkRecipe = defaultRecipe();
    final evaluated = <VideoModeOption>[];
    for (final (res, fps) in presets) {
      final sampleWidth =
          (res.width ~/ FilmicBridgeService._benchmarkModeDownscaleFactor)
              .clamp(
        FilmicBridgeService._benchmarkMinSampleWidth,
        FilmicBridgeService._benchmarkMaxSampleWidth,
      );
      final sampleHeight =
          (res.height ~/ FilmicBridgeService._benchmarkModeDownscaleFactor)
              .clamp(
        FilmicBridgeService._benchmarkMinSampleHeight,
        FilmicBridgeService._benchmarkMaxSampleHeight,
      );
      final report = await benchmarkVideoGradingMode(
        mode: VideoResolutionMode(
          width: res.width,
          height: res.height,
          fps: fps.fps,
        ),
        recipe: benchmarkRecipe,
        sampleWidth: sampleWidth,
        sampleHeight: sampleHeight,
      );
      final measuredMs = report.avgFrameMs;
      final budgetMs = fps.frameBudgetMs;
      final dropped = measuredMs > budgetMs ? 1 : 0;
      evaluated.add(
        VideoModeOption(
          resolution: res,
          fps: fps,
          isSustainable: report.meetsRealtimeBudget && dropped == 0,
          measuredFrameMs: measuredMs,
          droppedFrames: dropped,
        ),
      );
    }
    return onlySustainable
        ? evaluated.where((m) => m.isSustainable).toList(growable: false)
        : evaluated;
  }

  /// Grades a batch of 10-bit hardware Log frames synchronously in Rust into 8-bit RGB frames
  /// with per-frame temporal grain seed progression (`S13.3` / `S16.2` / `S60.2`).
  List<Uint8List> developLogClipFramesSync({
    required List<Uint16List> logFrames10Bit,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    FilmStockId? stockId,
  }) {
    if (logFrames10Bit.isEmpty) {
      return const <Uint8List>[];
    }
    return rust_api.developLogVideoClipFrames(
      logFrames10Bit: logFrames10Bit,
      width: width,
      height: height,
      recipe: recipe,
      source: FilmicBridgeService._effectiveLogSource(source),
      stockId: stockId,
    );
  }

  /// Develops a 10-bit Log poster BMP (or synthetic 10-bit Log frame) into a graded 24-bit BMP (`S13.3` / `S60.2`).
  Uint8List developLogPosterBmp({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    FilmStockId? stockId,
  }) {
    final decoded = decodeBmpTo10BitLogFrame(sourcePosterBmp);
    if (decoded == null &&
        sourcePosterBmp.isNotEmpty &&
        !FilmicBridgeSsotX.isBmpBuffer(sourcePosterBmp)) {
      return developEncodedPhoto(
        encodedBytes: sourcePosterBmp,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: AppConstants.livePreviewGradedOnlyQuality,
      ).previewBmpBytes;
    }
    final int frameWidth;
    final int frameHeight;
    final Uint16List frame10Bit;
    final rust_api.HardwareLogSource decodeSource;
    if (decoded != null) {
      frameWidth = decoded.width;
      frameHeight = decoded.height;
      frame10Bit = decoded.logFrame10Bit;
      // `decodeBmpTo10BitLogFrame` always encodes 24-bit sRGB BMPs into 10-bit ACEScct AP1;
      // decode with the matching transfer curve instead of misinterpreting ACEScct as HLG10/AppleLog.
      decodeSource = rust_api.HardwareLogSource.filmicLogFromRaw;
    } else {
      frameWidth = AppConstants.videoPosterDefaultWidth;
      frameHeight = AppConstants.videoPosterDefaultHeight;
      frame10Bit = buildSynthetic10BitLogFrame(
        width: frameWidth,
        height: frameHeight,
      );
      decodeSource = FilmicBridgeService._effectiveLogSource(source);
    }

    final gradedFrames = developLogClipFramesSync(
      logFrames10Bit: <Uint16List>[frame10Bit],
      width: frameWidth,
      height: frameHeight,
      recipe: recipe,
      source: decodeSource,
      stockId: stockId,
    );
    if (gradedFrames.isEmpty || gradedFrames.first.isEmpty) {
      throw StateError('developLogClipFramesSync returned empty RGB output');
    }
    return encodeRgb8ToBmp(
      rgbBytes: gradedFrames.first,
      width: frameWidth,
      height: frameHeight,
    );
  }

  /// Develops an interactive 10-bit Log video preview frame (plus optional
  /// display-neutral Log baseline and hydrated [FrameScopes]) in a single
  /// off-UI-thread worker call.
  ({
    Uint8List gradedBmpBytes,
    Uint8List? neutralBmpBytes,
    FrameScopes? scopes,
  }) developLogVideoPreviewSync({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  }) {
    final effectiveSource = FilmicBridgeService._effectiveLogSource(source);
    final gradedBmp = developLogPosterBmp(
      sourcePosterBmp: sourcePosterBmp,
      recipe: recipe,
      source: effectiveSource,
      stockId: stockId,
    );
    Uint8List? neutralBmp;
    if (includeNeutralBaseline) {
      final neutralRecipe = presetForStock(FilmStockId.standard).recipe;
      neutralBmp = developLogPosterBmp(
        sourcePosterBmp: sourcePosterBmp,
        recipe: neutralRecipe,
        source: effectiveSource,
        stockId: FilmStockId.standard,
      );
    }
    final scopes = computeScopesFromBmpBytes(
      gradedBmp,
      awbAlgorithm: awbAlgorithm,
    );
    return (
      gradedBmpBytes: gradedBmp,
      neutralBmpBytes: neutralBmp,
      scopes: scopes,
    );
  }

  /// Ensures the Rust bridge is initialized, parses [recipeJson] (falling back to the default
  /// recipe), and grades [sourcePosterBmp] via [developLogPosterBmp].
  Future<Uint8List> developRecipeLogPosterBmp({
    required Uint8List sourcePosterBmp,
    required String recipeJson,
    required rust_api.HardwareLogSource source,
  }) async {
    await FilmicBridgeService.ensureInitialized();
    final recipe = resolveRecipeOrDefault(recipeJson);
    return developLogPosterBmp(
      sourcePosterBmp: sourcePosterBmp,
      recipe: recipe,
      source: source,
    );
  }
}
