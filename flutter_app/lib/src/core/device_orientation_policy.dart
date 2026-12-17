import 'package:flutter/services.dart';

import 'constants/layout_constants.dart';

/// Orientations Flutter should request via `SystemChrome.setPreferredOrientations`,
/// or `null` when the platform host owns the orientation policy.
///
/// - Android: `null`. `MainActivity` locks phones (`smallestScreenWidthDp < 600`) to portrait
///   and frees tablets / unfolded foldables, re-evaluating on every configuration change. A
///   second request from Dart would race it and can replace the portrait lock with
///   `SCREEN_ORIENTATION_FULL_USER` (all rotations).
/// - Other platforms: portrait-only when the display's shortest side is below
///   [LayoutConstants.tabletViewportBreakpoint], otherwise all orientations. The *display*
///   size is used because a `FlutterView` may still report `Size.zero` before the first frame.
List<DeviceOrientation>? preferredDeviceOrientationsFor({
  required TargetPlatform platform,
  required bool isWeb,
  required double? displayShortestSideDp,
}) {
  if (!isWeb && platform == TargetPlatform.android) {
    return null;
  }
  if (displayShortestSideDp != null &&
      displayShortestSideDp > 0.0 &&
      displayShortestSideDp < LayoutConstants.tabletViewportBreakpoint) {
    return const <DeviceOrientation>[DeviceOrientation.portraitUp];
  }
  return const <DeviceOrientation>[
    DeviceOrientation.portraitUp,
    DeviceOrientation.landscapeLeft,
    DeviceOrientation.landscapeRight,
    DeviceOrientation.portraitDown,
  ];
}
