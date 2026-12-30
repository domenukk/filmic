/// Centralized string, numeric, and camera domain constants for the Filmic Flutter UI.
///
/// All UI labels, FFI library paths, exposure stops, and protocol constants live here
/// so feature widgets contain zero inline magic numbers or hardcoded strings.
library;

abstract final class AppConstants {
  static const String appTitle = 'Filmic';

  // FFI library candidate paths for Linux/macOS/Windows desktop & test environments.
  static const String linuxSoName = 'libfilmic_engine.so';
  static const String macosDylibName = 'libfilmic_engine.dylib';
  static const String windowsDllName = 'filmic_engine.dll';
  static const String linuxBundledLibSubdir = 'lib';
  static const String macosBundledFrameworksSubdir = '../Frameworks';
  static const String iosFrameworkRelativePath =
      'Frameworks/filmic_engine.framework/filmic_engine';
  static const String iosFrameworkLoaderPath =
      'filmic_engine.framework/filmic_engine';

  static const String envLibPathKey = 'FILMIC_ENGINE_LIB_PATH';

  // Native share platform channel & method names.
  static const String cameraMethodChannel = 'co.dmnk.filmic/camera';
  static const String methodShareFiles = 'shareFiles';
  static const String methodShareText = 'shareText';
  static const String methodSaveImageToPhotos = 'saveImageToPhotos';
  static const String argSharePaths = 'paths';
  static const String argShareDisplayNames = 'displayNames';
  static const String argShareText = 'text';
  static const String argShareSubject = 'subject';
  static const String argShareSavePath = 'path';
  static const String mp4FileExtension = '.mp4';
  static const String movFileExtension = '.mov';
  static const String webmFileExtension = '.webm';
  static const String mkvFileExtension = '.mkv';

  static const List<String> desktopLibrarySearchPaths = <String>[
    'bundle/lib/libfilmic_engine.so',
    '../bundle/lib/libfilmic_engine.so',
    '../target/release/libfilmic_engine.so',
    '../target/debug/libfilmic_engine.so',
    'target/release/libfilmic_engine.so',
    'target/debug/libfilmic_engine.so',
    '../target/release/libfilmic_engine.dylib',
    '../target/debug/libfilmic_engine.dylib',
    'target/release/libfilmic_engine.dylib',
    'target/debug/libfilmic_engine.dylib',
    '../target/release/filmic_engine.dll',
    '../target/debug/filmic_engine.dll',
    'target/release/filmic_engine.dll',
    'target/debug/filmic_engine.dll',
  ];

  static const double nominalRecipeProcessingTimeMs = 0.4;
  static const double nominalFastActionProcessingTimeMs = 0.2;
  static const double nominalStateChangeProcessingTimeMs = 0.3;
  static const double nominalLutProcessingTimeMs = 0.5;
  static const double hdrMinThreshold = 0.05;
  static const double hdrDefaultIntensity = 0.65;
  static const double hdrDefaultLocalTonemapStrength = 0.55;
  static const double defaultTonerIntensity = 0.80;
  static const double defaultSolarizationIntensity = 0.50;
  static const double defaultBleachBypassIntensity = 1.00;
  static const double defaultInfraredIntensity = 1.00;
  static const double bleachBypassZeroEpsilon = 1e-4;
  static const int default10BitBlackLevel = 64;
  static const int default10BitWhiteLevel = 1023;
  static const List<int> tiffHeaderLittleEndian = <int>[0x49, 0x49, 0x2A, 0x00];
  static const List<int> tiffHeaderBigEndian = <int>[0x4D, 0x4D, 0x00, 0x2A];

  // Live viewfinder rendering defaults (3:4 portrait and 4:3 landscape sensor aspect ratio).
  static const int viewfinderDefaultWidth = 360;
  static const int viewfinderDefaultHeight = 480;
  static const int viewfinderDefaultLandscapeWidth = 480;
  static const int viewfinderDefaultLandscapeHeight = 360;
  // Live stream on hosts with zero-copy GPU graded texture presentation
  // (Android Vulkan AHB swapchain): crisp 1080×1440 / 1440×1080 texture while
  // the secondary CPU scope/AF buffer stays independently clamped (`<= 480px`).
  static const int viewfinderHighResWidth = 1080;
  static const int viewfinderHighResHeight = 1440;
  static const int viewfinderHighResLandscapeWidth = 1440;
  static const int viewfinderHighResLandscapeHeight = 1080;

  // Live stream on hosts that resample camera buffers on GPU (Core Image
  // Lanczos on iOS/macOS) but transfer graded bitmap frames (`engineFrameStream`):
  // 2.25× fewer pixels than 1080×1440 to lock 30 FPS without thermal throttling.
  static const int viewfinderBitmapHighResWidth = 720;
  static const int viewfinderBitmapHighResHeight = 960;
  static const int viewfinderBitmapHighResLandscapeWidth = 960;
  static const int viewfinderBitmapHighResLandscapeHeight = 720;
  static const int darkroomRenderWidth = 480;
  static const int darkroomRenderHeight = 640;
  static const int videoPosterDefaultWidth = 16;
  static const int videoPosterDefaultHeight = 9;
  static const int defaultJpegQuality = 95;
  static const int toneCurveSamplePoints = 64;
  static const int burstFrameCount = 4;
  static const int bytesPerKilobyte = 1024;
  static const String defaultBayerCfaPattern = 'RGGB';

  /// Simulated time advanced per viewfinder refresh (drives grain animation).
  static const double viewfinderTimeStepS = 0.08;

  /// Focus-distance change (m) below which autofocus keeps the last S5
  /// rangefinder patch instead of re-measuring sharpness.
  static const double rangefinderFocusEpsilonM = 1e-4;

  /// JPEG quality passed when grading live preview frames; 0 skips JPEG
  /// encoding because the viewfinder only shows the BMP preview.
  static const int livePreviewJpegQuality = 0;

  /// Sentinel JPEG quality (1) that skips both JPEG encoding and ungraded BMP
  /// encoding when split-compare and flat-log view are disabled.
  static const int livePreviewGradedOnlyQuality = 1;

  /// Sentinel JPEG quality (2) for zero-copy `FlutterTexture` scope/telemetry
  /// ticks: evaluates downscaled scopes + compact shutter-card BMP on CPU
  /// without contending on the shared GPU compute queue.
  static const int livePreviewTextureScopeQuality = 2;

  /// Maximum upright long-edge resolution (px) for cached linear DNG preview
  /// sessions during interactive Film Lab slider scrubbing.
  static const int dngPreviewSessionMaxLongEdgePx = 1280;

  /// Minimum clamped edge length (px) for Darkroom 1:1 full-res ROI loupe crops.
  static const int darkroomLoupeRoiMinEdgePx = 128;

  /// Maximum clamped edge length (px) for Darkroom 1:1 full-res ROI loupe crops.
  static const int darkroomLoupeRoiMaxEdgePx = 768;

  /// Default gyroscope weight for the 3D IMU complementary orientation filter.
  static const double defaultImuComplementaryAlpha = 0.96;

  /// Uncompressed 24-bit Windows BMP signature bytes (`'B'`, `'M'`) and header size.
  static const int bmpMagicByte0 = 0x42;
  static const int bmpMagicByte1 = 0x4D;
  static const int bmpHeaderMinBytes = 54;

  /// Nominal processing time reported in ms when saving exported capture bundles.
  static const double defaultExportProcessingTimeMs = 0.8;

  /// UTC epoch milliseconds used to synthesise roll order for photos
  /// persisted before `capturedAt` was recorded.
  static const int legacyRollEpochMs = 1700000000000;

  static const double defaultShutterSpeedS = 1.0 / 125.0;
  static const double minFocusDistanceM = 0.3;
  static const double maxFocusDistanceM = 100.0;
  static const double infinityFocusThresholdM = 99.5;
  static const double defaultFocusDistanceM = 1.2;

  static const double minExposureCompEv = -4.0;
  static const double maxExposureCompEv = 4.0;
  static const double minDefaultExposureEv = -2.0;
  static const double maxDefaultExposureEv = 2.0;
  static const double spotMeterPatchRadiusNorm = 0.06;
  static const double spotMeterMinRadiusNorm = 0.015;
  static const int nanosecondsPerSecond = 1000000000;
  static const double defaultTemperatureK = 5500.0;
  static const double minTemperatureK = 2000.0;
  static const double maxTemperatureK = 12000.0;
  static const double minAwbShiftKelvin = -2000.0;
  static const double maxAwbShiftKelvin = 2000.0;
  static const double minTint = -100.0;
  static const double maxTint = 100.0;
  static const double minAwbShiftTint = -50.0;
  static const double maxAwbShiftTint = 50.0;
  static const double minContrast = 0.2;
  static const double maxContrast = 2.5;
  static const double minSaturation = 0.0;
  static const double maxSaturation = 2.5;
  static const double maxGrainRoughness = 2.0;
  static const double minHslBandOffset = -1.0;
  static const double maxHslBandOffset = 1.0;
  static const double minHslBandHueDeg = -30.0;
  static const double maxHslBandHueDeg = 30.0;
  static const double minHorizonRollDeg = -15.0;
  static const double maxHorizonRollDeg = 15.0;
  static const double minKeystoneTilt = -0.5;
  static const double maxKeystoneTilt = 0.5;
  static const double minSplitToneSaturation = 0.0;
  static const double maxSplitToneSaturation = 1.0;
  static const double minSplitToneBalance = -1.0;
  static const double maxSplitToneBalance = 1.0;
  static const double minDehazeAmount = -0.5;
  static const double maxDehazeAmount = 1.0;
  static const double minFilmicHdrHeadroomStops = 0.0;
  static const double maxFilmicHdrHeadroomStops = 2.0;
  static const double filmicHdrHeadroomStepStops = 0.1;

  /// Decimal places of fractional dial readouts (`1.00×`, `-0.25`).
  static const int dialReadoutDecimalPlaces = 2;

  /// Decimal places for fine-step (`step < 0.01`) tactile dial readouts.
  static const int tactileDialFineStepDecimalPlaces = 3;

  /// Maximum index in the primary ordered dials list (`SS`, `ISO`, `EV`)
  /// treated as an initial exposure dial when auto-scrolling the dial strip.
  static const int initialExposureDialMaxIndex = 2;

  static const double defaultSplitCompareRatio = 0.5;
  static const double minSplitCompareRatio = 0.05;
  static const double maxSplitCompareRatio = 0.95;

  // Deep link & .filmic file format constants.
  static const String filmicFileExtension = '.filmic';
  static const String jpegFileExtension = '.jpg';
  static const String originalJpegFileSuffix = '_original.jpg';
  static const String webpFileExtension = '.webp';
  static const String originalWebpFileSuffix = '_original.webp';
  static const String jxlFileExtension = '.jxl';
  static const String originalJxlFileSuffix = '_original.jxl';
  static const String prunedDngFileSuffix = '.pruned.dng';
  static const String dngFileExtension = '.dng';
  static const String renderVariantIdInfix = '_r';

  /// Stem suffix of a developed capture; the extension follows the photo format.
  static const String developedOutputStemSuffix = '.developed';

  /// File-name prefix of the temporary JPEG a Darkroom re-develop writes
  /// before its bytes are persisted into the roll (deleted right after).
  static const String redevelopScratchFilePrefix = 'filmic_redevelop_';
  static const String recipeDeepLinkSchemePrefix = 'filmic://recipe?json=';

  /// Characters that are not safe in a file stem across platforms.
  static final RegExp unsafeFileStemChars = RegExp(r'[^A-Za-z0-9_-]');

  /// Replaces characters that are unsafe in file names (`FRM-0001` stays as is).
  static String safeFileStem(String name) =>
      name.replaceAll(unsafeFileStemChars, '_');

  /// Ensures a file path ends with `.filmic` (matching Rust `FilmRecipe::ensure_filmic_extension`).
  static String ensureFilmicExtension(String path) {
    final trimmed = path.trim();
    if (trimmed.isEmpty) {
      return 'recipe$filmicFileExtension';
    }
    if (trimmed.toLowerCase().endsWith(filmicFileExtension)) {
      return trimmed;
    }
    final base = trimmed.endsWith('.json')
        ? trimmed.substring(0, trimmed.length - 5)
        : trimmed;
    return '$base$filmicFileExtension';
  }

  /// Converts a recipe name into a canonical `<slug>.filmic` filename.
  static String slugifyFilmicFilename(String recipeName) {
    final buffer = StringBuffer();
    var lastWasDash = false;
    for (final rune in recipeName.trim().runes) {
      final ch = String.fromCharCode(rune).toLowerCase();
      final isAlphaNum =
          (rune >= 48 && rune <= 57) ||
          (rune >= 65 && rune <= 90) ||
          (rune >= 97 && rune <= 122);
      if (isAlphaNum) {
        buffer.write(ch);
        lastWasDash = false;
      } else if (!lastWasDash && buffer.isNotEmpty) {
        buffer.write('-');
        lastWasDash = true;
      }
    }
    var slug = buffer.toString();
    while (slug.endsWith('-')) {
      slug = slug.substring(0, slug.length - 1);
    }
    if (slug.isEmpty) {
      slug = 'custom-recipe';
    }
    return '$slug$filmicFileExtension';
  }

  /// Formats a shutter speed in seconds into traditional camera notation (`1/125`, `1/2000`, `1"`).
  static String formatShutterSpeed(double seconds) {
    if (seconds >= 0.95) {
      return '${seconds.toStringAsFixed(0)}"';
    }
    final denom = (1.0 / seconds).round();
    return '1/$denom';
  }

  /// Formats signed exposure compensation in EV (`+0.7 EV`, `-1.3 EV`, `0.0 EV`).
  static String formatSignedEv(double ev) {
    final sign = ev > 0.001 ? '+' : '';
    return '$sign${ev.toStringAsFixed(1)} EV';
  }

  /// Whether [meters] represents optical infinity (`∞`, `0.0 D` in Camera2).
  static bool isInfinityFocus(double meters) =>
      !meters.isFinite ||
      (meters >= infinityFocusThresholdM && meters <= maxFocusDistanceM + 1e-3);

  /// Maps focus distance in meters to a normalized `[0.0, 1.0]` lens-barrel position
  /// using reciprocal diopters (`1 / meters` down to `0.0 D` at `∞`).
  static double focusDistanceToNormalized(double meters) {
    if (isInfinityFocus(meters) || meters >= maxFocusDistanceM) {
      return 1.0;
    }
    final clamped = meters.clamp(minFocusDistanceM, maxFocusDistanceM);
    const maxDiopters = 1.0 / minFocusDistanceM;
    final diopters = 1.0 / clamped;
    return (1.0 - diopters / maxDiopters).clamp(0.0, 1.0);
  }

  /// Maps a normalized `[0.0, 1.0]` lens-barrel position back to meters (`[0.3, 100.0]`).
  static double focusDistanceFromNormalized(double normalized) {
    final t = normalized.clamp(0.0, 1.0);
    const maxDiopters = 1.0 / minFocusDistanceM;
    const minDiopters = 1.0 / maxFocusDistanceM;
    final diopters = (1.0 - t) * maxDiopters;
    if (diopters <= minDiopters) {
      return maxFocusDistanceM;
    }
    return (1.0 / diopters).clamp(minFocusDistanceM, maxFocusDistanceM);
  }

  /// Formats focus distance in meters (`1.20m`, `15.0m`, `∞`).
  static String formatFocusDistance(double meters) {
    if (isInfinityFocus(meters) || meters >= infinityFocusThresholdM) {
      return '∞';
    }
    if (meters >= 10.0) {
      return '${meters.toStringAsFixed(1)}m';
    }
    return '${meters.toStringAsFixed(2)}m';
  }

  /// Formats focus distance for HUD reticle and subject-tracking badges (`1.2 m`, `∞`).
  static String formatHudFocusDistance(double meters) {
    if (isInfinityFocus(meters) || meters >= infinityFocusThresholdM) {
      return '∞';
    }
    return '${meters.toStringAsFixed(1)} m';
  }

  /// Background absence threshold separating a quick app switch (`< 2 min`,
  /// preserving exact workspace, zoom, lens, and active edit session) from a
  /// fresh camera reopen (`>= 2 min`, returning to the main viewfinder at the
  /// rear main camera's uncropped `1.0x` focal length while keeping the last
  /// picked film simulation and recipe).
  static const Duration warmSessionResetThreshold = Duration(minutes: 2);

  // Unified Landscape & Sideways Studio geometry constants (S49.1).
  static const double landscapeStudioMinWidth = 560.0;
  static const double compactLandscapeMaxHeight = 500.0;
  static const double contactSheetVerticalRailWidth = 100.0;
  static const double landscapeSideDockWidthFactor = 0.45;
  static const double landscapeSideDockMinWidth = 280.0;
  static const double sideZoomDockSlotWidth = 56.0;
  static const double compactDialRowBreakpoint320 = 320.0;
  static const double compactDialLabelWidth320 = 92.0;
  static const double compactDialLabelWidth360 = 108.0;
  static const double menuViewportVerticalClearance = 56.0;
  static const double minPopupMenuMaxHeight = 148.0;
  static const int sectionTabTooltipWaitMs = 700;
  static const double compactDarkroomActionWidth = 36.0;
  static const double regularDarkroomBarWidthThreshold = 420.0;

  // S49.2 & S60.3 Physical-sensor DoF, Calibration Bench aperture, Macro auto-handoff & Live Worker Watchdog constants.
  static const double defaultBenchApertureFNumber = 1.8;
  static const double fullFrameSensorWidthMm = 36.0;
  static const double fullFrameSensorHeightMm = 24.0;
  static const double cocDiagonalDivisor = 1500.0;
  static const double minSensorFocusDistanceM = 0.02;
  static const double macroAutoHandoffExitDistanceM = 0.38;

  /// Cold GPU shader-compilation grace timeout for live viewfinder worker jobs until
  /// [liveFrameWarmupFastFramesRequired] consecutive GPU-graded frames complete under
  /// [liveFrameFastWarmupThresholdMs] (`S60.3` Problem C; 30 s accommodates first-time
  /// mobile Valhall SPIR-V specialization alongside an active Vulkan WSI preview).
  static const int liveFrameColdWarmupTimeoutMs = 30000;

  /// Steady-state live viewfinder worker job timeout once the GPU pipeline is warmed up.
  static const int liveFrameSteadyJobTimeoutMs = 5000;

  /// Maximum per-frame duration (ms) counted as a warmed-up fast live preview frame.
  static const int liveFrameFastWarmupThresholdMs = 250;

  /// Number of consecutive fast live frames (`<= 250 ms`) required before switching
  /// from [liveFrameColdWarmupTimeoutMs] to [liveFrameSteadyJobTimeoutMs].
  static const int liveFrameWarmupFastFramesRequired = 3;

  /// Consecutive steady-state live-frame timeouts tolerated before resetting `_previewHost`
  /// so a single mid-session stock/LUT shader compile never destroys the Vulkan context.
  static const int liveFrameMaxTransientTimeoutsBeforeReset = 2;

  /// Bootstrap timeout (seconds) for spawning + `RustLib.init` + initial 4×4 warm-up frame.
  static const int workerIsolateBootstrapTimeoutSeconds = 30;

  /// Timeout (seconds) for heavy photo capture, burst merge, and Darkroom RAW jobs.
  static const int heavyCaptureJobTimeoutSeconds = 25;

  /// Maximum difference (in EV stops) at which a discrete `1/3`-stop EV step
  /// (`±0.3333…`) snaps cleanly to a Film Simulation's exact `defaultExposureEv`
  /// (`±0.33`, `±0.67`) so returning to home clears `hasManualEvOverride`.
  static const double evHomeSnapEpsilon = 0.01;

  /// Time a macro handoff threshold must hold on settled autofocus before cameras switch.
  static const int macroAutoHandoffSustainMs = 400;

  /// Minimum time on a camera after an automatic macro handoff before the next one.
  static const int macroAutoHandoffMinDwellMs = 2500;

  /// A return to the main camera this soon after a macro handoff counts as a bounce.
  static const int macroAutoHandoffBounceWindowMs = 8000;

  /// Bounces after which macro auto-handoff stays off until a lens is picked by hand.
  static const int macroAutoHandoffMaxBounces = 2;

  /// Maximum number of video clips retaining in-memory `recordedFrameBmps` previews (LRU).
  static const int maxVideoRollInMemoryFrameClips = 3;

  /// Maximum total bytes of in-memory `recordedFrameBmps` retained across all video clips.
  static const int maxGlobalRecordedFrameBmpBytes =
      48 * bytesPerKilobyte * bytesPerKilobyte;

  /// Debounce window (milliseconds) for coalescing `camera_session.json` writes.
  static const int cameraSessionPersistDebounceMs = 220;

  /// Canonical stabilized `exposureTimeNs` (`8 ms` / `1/125s`) stamped onto live
  /// Vulkan `FlutterTexture` recipes so sensor micro-shutter jitter never forces
  /// per-frame `syncActiveRecipe` FFI syncs.
  static const int stabilizedLivePreviewExposureTimeNs = 8000000;
}
