/// Centralized string, numeric, and camera domain constants for the Filmic Flutter UI.
///
/// All UI labels, FFI library paths, exposure stops, and protocol constants live here
/// so feature widgets contain zero inline magic numbers or hardcoded strings.
library;

abstract final class AppConstants {
  static const String appTitle = 'Filmic';
  static const String appShortTitle = 'Filmic';
  static const String appSubtitle = '16-Bit RAW Camera & Film Lab';

  // FFI library candidate paths for Linux/macOS/Windows desktop & test environments.
  static const String rustLibBaseName = 'filmic_engine';
  static const String linuxSoName = 'libfilmic_engine.so';
  static const String macosDylibName = 'libfilmic_engine.dylib';
  static const String windowsDllName = 'filmic_engine.dll';
  static const String iosFrameworkRelativePath =
      'Frameworks/filmic_engine.framework/filmic_engine';
  static const String iosFrameworkLoaderPath =
      'filmic_engine.framework/filmic_engine';

  static const String envLibPathKey = 'FILMIC_ENGINE_LIB_PATH';

  // Native hardware camera platform channels & method names.
  static const String cameraMethodChannel = 'co.dmnk.filmic/camera';
  static const String cameraFramesMessageChannel =
      'co.dmnk.filmic/camera_frames';
  static const String methodStartCamera = 'startCamera';
  static const String methodStopCamera = 'stopCamera';
  static const String methodSwitchCamera = 'switchCamera';
  static const String methodIsCameraAvailable = 'isAvailable';
  static const String methodSetFocusDistance = 'setFocusDistance';
  static const String methodSetAutoFocus = 'setAutoFocus';
  static const String methodSetFocusPoint = 'setFocusPoint';
  static const String methodSetZoomFactor = 'setZoomFactor';
  static const String methodCaptureStillPhoto = 'captureStillPhoto';
  static const String methodShareFiles = 'shareFiles';
  static const String methodShareText = 'shareText';
  static const String methodSaveImageToPhotos = 'saveImageToPhotos';
  static const String argSharePaths = 'paths';
  static const String argShareText = 'text';
  static const String argShareSubject = 'subject';
  static const String argShareSavePath = 'path';

  static const List<String> desktopLibrarySearchPaths = <String>[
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
  ];

  // Live viewfinder rendering defaults (3:4 portrait smartphone sensor aspect ratio).
  static const int viewfinderDefaultWidth = 360;
  static const int viewfinderDefaultHeight = 480;
  static const int darkroomRenderWidth = 480;
  static const int darkroomRenderHeight = 640;
  static const int videoPosterDefaultWidth = 16;
  static const int videoPosterDefaultHeight = 9;
  static const int log10BitMidGrayValue = 512;
  static const int defaultJpegQuality = 95;
  static const int toneCurveSamplePoints = 64;
  static const int burstFrameCount = 4;
  static const int hdrBracketFrameCount = 3;

  /// Simulated time advanced per viewfinder refresh (drives grain animation).
  static const double viewfinderTimeStepS = 0.08;

  /// JPEG quality passed when grading live preview frames; 0 skips JPEG
  /// encoding because the viewfinder only shows the BMP preview.
  static const int livePreviewJpegQuality = 0;

  /// Nominal processing time reported in ms when saving exported capture bundles.
  static const double defaultExportProcessingTimeMs = 0.8;

  // Exposure & sensor bounds matching Rust sanitize_recipe.
  static const int minIso = 25;
  static const int maxIso = 25600;
  static const int defaultIso = 100;

  static const List<int> standardIsoStops = <int>[
    25,
    50,
    100,
    160,
    200,
    400,
    800,
    1600,
    3200,
    6400,
    12800,
  ];

  static const List<double> standardShutterSeconds = <double>[
    1.0 / 8000.0,
    1.0 / 4000.0,
    1.0 / 2000.0,
    1.0 / 1000.0,
    1.0 / 500.0,
    1.0 / 250.0,
    1.0 / 125.0,
    1.0 / 60.0,
    1.0 / 30.0,
    1.0 / 15.0,
    1.0 / 8.0,
    1.0 / 4.0,
    1.0 / 2.0,
    1.0,
  ];

  static const double defaultShutterSpeedS = 1.0 / 125.0;
  static const double minFocusDistanceM = 0.3;
  static const double maxFocusDistanceM = 10.0;
  static const double defaultFocusDistanceM = 1.2;

  static const double minExposureCompEv = -4.0;
  static const double maxExposureCompEv = 4.0;
  static const double minTemperatureK = 2000.0;
  static const double maxTemperatureK = 12000.0;
  static const double minTint = -100.0;
  static const double maxTint = 100.0;
  static const double minContrast = 0.2;
  static const double maxContrast = 2.5;
  static const double minSaturation = 0.0;
  static const double maxSaturation = 2.5;

  static const double defaultSplitCompareRatio = 0.5;
  static const double minSplitCompareRatio = 0.05;
  static const double maxSplitCompareRatio = 0.95;

  // Deep link & .filmic file format constants.
  static const String filmicFileExtension = '.filmic';
  static const String jpegFileExtension = '.jpg';
  static const String dngFileExtension = '.dng';
  static const String filmicFormatVersion = 'filmic-recipe-v1';
  static const String defaultRecipeAuthor = 'Camera Zero';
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
      final isAlphaNum = (rune >= 48 && rune <= 57) ||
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

  static const String sampleWarmCineCubeLut = '''
TITLE "Filmic Warm Amber 2x2x2"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
0.02 0.01 0.00
0.95 0.04 0.02
0.02 0.92 0.03
0.98 0.94 0.05
0.03 0.02 0.88
0.96 0.06 0.90
0.04 0.94 0.92
1.00 0.97 0.92
''';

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

  /// Formats focus distance in meters (`1.2m`, `∞`).
  static String formatFocusDistance(double meters) {
    if (meters >= 9.5) {
      return '∞';
    }
    return '${meters.toStringAsFixed(2)}m';
  }
}
