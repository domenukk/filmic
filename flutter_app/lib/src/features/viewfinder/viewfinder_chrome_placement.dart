import 'package:flutter/widgets.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/display_posture.dart';

/// Where the viewfinder canvas places the lens pills and DoF badge, and hence
/// how much of the image bottom the HUD gestures must keep clear.
enum ViewfinderChromePlacement {
  /// In the free band under the pinned frame; the whole image takes gestures.
  belowFrame(imageBottomInset: 0.0),

  /// Over the bottom of the image; gestures stop short of the lens pills.
  overFrame(imageBottomInset: LayoutConstants.hudBottomSafeInset);

  const ViewfinderChromePlacement({required this.imageBottomInset});

  /// Height at the bottom of the image reserved for the lens pills.
  final double imageBottomInset;
}

/// Propagates the active viewfinder viewport size and foldable split posture
/// (Tabletop or Book) so every descendant viewfinder control resolves
/// identical UI counter-rotation turns without disagreeing across rows.
class ViewfinderRotationScope extends InheritedWidget {
  const ViewfinderRotationScope({
    super.key,
    required this.viewportSize,
    required this.hasFoldableSplit,
    required super.child,
  });

  final Size viewportSize;
  final bool hasFoldableSplit;

  static ViewfinderRotationScope? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<ViewfinderRotationScope>();

  static bool hasFoldableSplitOf(BuildContext context) {
    final scoped = maybeOf(context);
    if (scoped != null) {
      return scoped.hasFoldableSplit;
    }
    final media = MediaQuery.maybeOf(context);
    if (media == null) {
      return false;
    }
    final posture = DisplayPosture.fromMediaQuery(media);
    return posture.resolveFoldLayoutMode(media.size) !=
        DisplayFoldLayoutMode.standard;
  }

  @override
  bool updateShouldNotify(covariant ViewfinderRotationScope oldWidget) =>
      oldWidget.viewportSize != viewportSize ||
      oldWidget.hasFoldableSplit != hasFoldableSplit;
}

/// Resolves the canonical viewfinder UI counter-rotation turns for [studioState]
/// in the current widget [context].
double resolveViewfinderUiCounterRotationTurnsForContext(
  BuildContext context,
  FilmicStudioState studioState, {
  Size? viewportSizeOverride,
  bool? hasFoldableSplitOverride,
}) {
  final scoped = ViewfinderRotationScope.maybeOf(context);
  final size =
      viewportSizeOverride ??
      scoped?.viewportSize ??
      MediaQuery.maybeSizeOf(context) ??
      Size.zero;
  final hasSplit =
      hasFoldableSplitOverride ??
      scoped?.hasFoldableSplit ??
      ViewfinderRotationScope.hasFoldableSplitOf(context);
  return resolveViewfinderUiCounterRotationTurns(
    captureOrientation: studioState.captureOrientation,
    displayRotationDegrees: studioState.displayRotationDegrees,
    viewportSize: size,
    hasFoldableSplit: hasSplit,
  );
}
