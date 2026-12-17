import 'package:flutter/foundation.dart'
    show
        LicenseEntryWithLineBreaks,
        LicenseRegistry,
        defaultTargetPlatform,
        kIsWeb;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;

import 'src/app.dart';
import 'src/core/device_orientation_policy.dart';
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
];

bool _fontLicensesRegistered = false;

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

Future<void> main() async {
  StartupTrace.begin();
  WidgetsFlutterBinding.ensureInitialized();
  registerBundledFontLicenses();
  final storageFuture = resolveStorageLocations();
  final orientations = preferredDeviceOrientationsFor(
    platform: defaultTargetPlatform,
    isWeb: kIsWeb,
    displayShortestSideDp: _displayShortestSideDp(),
  );
  final isMobileSystemUiPlatform = !kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.android ||
          defaultTargetPlatform == TargetPlatform.iOS);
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
