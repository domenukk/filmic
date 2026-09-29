import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'src/app.dart';
import 'src/services/filmic_bridge_service.dart';

export 'src/app.dart';
export 'src/core/constants/app_constants.dart';
export 'src/core/constants/layout_constants.dart';
export 'src/core/models/camera_enums.dart';
export 'src/core/models/camera_state.dart';
export 'src/core/models/recipe_extensions.dart';
export 'src/core/theme/filmic_colors.dart';
export 'src/core/theme/filmic_theme.dart';
export 'src/rust/api.dart';
export 'src/rust/presets.dart';
export 'src/rust/recipe.dart';
export 'src/rust/scopes.dart';
export 'src/services/filmic_bridge_service.dart';
export 'src/state/filmic_controller.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await FilmicBridgeService.ensureInitialized();
  runApp(
    const ProviderScope(
      child: FilmicCameraApp(),
    ),
  );
}
