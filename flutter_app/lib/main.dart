import 'dart:async' show unawaited;
import 'dart:ui' show PlatformDispatcher;

import 'package:flutter/foundation.dart'
    show
        LicenseEntryWithLineBreaks,
        LicenseRegistry,
        defaultTargetPlatform,
        kIsWeb,
        kReleaseMode;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;

import 'src/app.dart';
import 'src/core/constants/app_constants.dart';
import 'src/core/constants/layout_constants.dart';
import 'src/core/constants/string_constants.dart';
import 'src/core/device_orientation_policy.dart';
import 'src/core/theme/filmic_colors.dart';
import 'src/core/theme/filmic_theme.dart';
import 'src/core/utils/startup_trace.dart';
import 'src/services/filmic_bridge_service.dart';
import 'src/services/gpu_cache_location.dart';
import 'src/services/storage_locations.dart';

export 'src/app.dart';
export 'src/core/constants/app_constants.dart';
export 'src/core/constants/filmic_widget_keys.dart';
export 'src/core/constants/layout_constants.dart';
export 'src/core/constants/string_constants.dart';
export 'src/core/models/camera_enums.dart';
export 'src/core/models/camera_state.dart';
export 'src/core/models/recipe_extensions.dart';
export 'src/core/theme/filmic_colors.dart';
export 'src/core/theme/filmic_theme.dart';
export 'src/rust/api.dart' hide blendCubeLutTextStrength;
export 'src/rust/presets.dart';
export 'src/rust/recipe.dart';
export 'src/rust/scopes.dart';
export 'src/services/filmic_bridge_service.dart';
export 'src/services/storage_locations.dart';
export 'src/state/filmic_controller.dart';

const List<(List<String>, String)> _bundledFontLicenseAssets =
    <(List<String>, String)>[
      (<String>['Roboto'], 'assets/fonts/Roboto/LICENSE.txt'),
      (<String>['Roboto Mono'], 'assets/fonts/Roboto_Mono/LICENSE.txt'),
      (
        <String>['Third-Party Licenses'],
        'assets/licenses/THIRD_PARTY_LICENSES.txt',
      ),
    ];

const TextStyle _renderErrorFallbackTextStyle = TextStyle(
  fontFamily: FilmicTheme.monospaceFontFamily,
  fontFamilyFallback: FilmicTheme.monospaceFallbacks,
  fontSize: LayoutConstants.fontCaption,
  fontWeight: FontWeight.w500,
  color: FilmicColors.seleniumSecondary,
  decoration: TextDecoration.none,
);

bool _fontLicensesRegistered = false;
bool _startupInFlight = false;

/// Registers the bundled Apache-2.0 `Roboto` and `Roboto Mono` font license
/// texts with Flutter's [LicenseRegistry] once per process.
void registerBundledFontLicenses() {
  if (_fontLicensesRegistered) {
    return;
  }
  _fontLicensesRegistered = true;
  LicenseRegistry.addLicense(() async* {
    for (final (packages, assetPath) in _bundledFontLicenseAssets) {
      try {
        final text = await rootBundle.loadString(assetPath);
        yield LicenseEntryWithLineBreaks(packages, text);
      } on Object catch (error, stackTrace) {
        debugPrint(
          'Filmic: failed to load bundled license $assetPath: $error\n$stackTrace',
        );
      }
    }
  });
}

void _installGlobalErrorHandlers() {
  if (kReleaseMode) {
    debugPrint = (String? message, {int? wrapWidth}) {};
  }
  FlutterError.onError = (FlutterErrorDetails details) {
    if (kReleaseMode) {
      debugPrint(
        'Filmic: unhandled Flutter error: ${details.exceptionAsString()}',
      );
    } else {
      FlutterError.presentError(details);
    }
  };
  PlatformDispatcher.instance.onError = (Object error, StackTrace stackTrace) {
    if (!kReleaseMode) {
      FlutterError.reportError(
        FlutterErrorDetails(
          exception: error,
          stack: stackTrace,
          library: 'filmic',
          context: ErrorDescription('during uncaught async platform callback'),
        ),
      );
    }
    return true;
  };
  ErrorWidget.builder = (FlutterErrorDetails details) {
    if (!kReleaseMode) {
      return ErrorWidget(details.exception);
    }
    return const ColoredBox(
      color: FilmicColors.obsidianChassis,
      child: Center(
        child: Padding(
          padding: EdgeInsets.all(LayoutConstants.space24),
          child: Text(
            StringConstants.renderErrorFallbackMessage,
            textAlign: TextAlign.center,
            textDirection: TextDirection.ltr,
            style: _renderErrorFallbackTextStyle,
          ),
        ),
      ),
    );
  };
}

Future<void> main() async {
  StartupTrace.begin();
  WidgetsFlutterBinding.ensureInitialized();
  _installGlobalErrorHandlers();
  registerBundledFontLicenses();
  await _launchFilmicApp();
}

Future<void> _launchFilmicApp() async {
  if (_startupInFlight) {
    return;
  }
  _startupInFlight = true;
  try {
    final orientations = preferredDeviceOrientationsFor(
      platform: defaultTargetPlatform,
      isWeb: kIsWeb,
      displayShortestSideDp: _displayShortestSideDp(),
    );
    final isMobileSystemUiPlatform =
        !kIsWeb &&
        (defaultTargetPlatform == TargetPlatform.android ||
            defaultTargetPlatform == TargetPlatform.iOS);
    final storageFuture = resolveStorageLocations();
    await Future.wait<Object?>(<Future<Object?>>[
      if (isMobileSystemUiPlatform) _configureMobileEdgeToEdgeSystemUi(),
      if (orientations != null)
        SystemChrome.setPreferredOrientations(orientations),
      _initializeEngine(),
      storageFuture,
    ]);
    final storageLocations = await storageFuture;
    StartupTrace.markOnce('engine + storage ready');
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => StartupTrace.markOnce('first Flutter frame'),
    );
    runApp(
      ProviderScope(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(storageLocations),
        ],
        child: const FilmicCameraApp(),
      ),
    );
  } on Object catch (error, stackTrace) {
    debugPrint('Filmic: startup failed: $error\n$stackTrace');
    runApp(
      _FilmicStartupErrorApp(onRetry: () => unawaited(_launchFilmicApp())),
    );
  } finally {
    _startupInFlight = false;
  }
}

class _FilmicStartupErrorApp extends StatelessWidget {
  const _FilmicStartupErrorApp({required this.onRetry});

  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: AppConstants.appTitle,
      debugShowCheckedModeBanner: false,
      supportedLocales: const <Locale>[Locale('en')],
      theme: FilmicTheme.buildDarkTheme(),
      home: Scaffold(
        backgroundColor: FilmicColors.obsidianChassis,
        body: SafeArea(
          child: Center(
            child: Padding(
              padding: const EdgeInsets.all(LayoutConstants.space24),
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  maxWidth: LayoutConstants.plateMaxTextWidth,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    const Text(
                      StringConstants.startupErrorTitle,
                      textAlign: TextAlign.center,
                      style: FilmicTheme.bodyMonoStyle,
                    ),
                    const SizedBox(height: LayoutConstants.space8),
                    const Text(
                      StringConstants.startupErrorDetail,
                      textAlign: TextAlign.center,
                      style: FilmicTheme.captionMonoStyle,
                    ),
                    const SizedBox(height: LayoutConstants.space20),
                    TextButton(
                      onPressed: onRetry,
                      style: TextButton.styleFrom(
                        foregroundColor: FilmicColors.silverHalidePrimary,
                        backgroundColor: FilmicColors.vulcaniteSurface,
                        minimumSize: const Size(
                          LayoutConstants.minTouchTargetSize,
                          LayoutConstants.minTouchTargetSize,
                        ),
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space20,
                          vertical: LayoutConstants.space10,
                        ),
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.sleekHudFrameRadius,
                          ),
                        ),
                      ),
                      child: const Text(StringConstants.plateRetryLabel),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Enables full edge-to-edge display on Android/iOS with transparent system
/// bars and light foreground icons over the dark camera canvas.
Future<void> _configureMobileEdgeToEdgeSystemUi() async {
  await SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
  SystemChrome.setSystemUIOverlayStyle(
    FilmicCameraApp.edgeToEdgeSystemUiOverlayStyle,
  );
}

/// Shortest side of the physical display in logical pixels, or `null` when unknown.
double? _displayShortestSideDp() {
  final display =
      WidgetsBinding.instance.platformDispatcher.displays.firstOrNull;
  if (display == null || display.devicePixelRatio <= 0.0) {
    return null;
  }
  return display.size.shortestSide / display.devicePixelRatio;
}

/// Starts the Rust bridge, then points its GPU caches at the app cache
/// directory before any frame reaches the GPU.
Future<void> _initializeEngine() async {
  await FilmicBridgeService.ensureInitialized();
  await configurePersistentGpuCache();
}
