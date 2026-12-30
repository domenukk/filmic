import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../rust/api.dart' show LensRoute;
import '../../rust/capture/orientation.dart' show HorizonLevelMode;
import '../../state/filmic_controller.dart';
import 'viewfinder_grid_painter.dart';
import 'viewfinder_rangefinder_top_plate.dart';

/// Isolated `RepaintBoundary` leaf painting only the electronic horizon / plumb
/// spirit level from [WorkspaceSelectors.selectViewfinderHorizonSlice], keeping
/// 15–60 Hz IMU hand-tremor ticks completely out of [ViewfinderCanvas] rebuilds.
class ViewfinderHorizonLevelConsumer extends ConsumerWidget {
  const ViewfinderHorizonLevelConsumer({
    super.key,
    required this.counterRotationTurns,
  });

  final double counterRotationTurns;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final studioState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectViewfinderHorizonSlice,
          ),
        )
        .state;
    final mode = studioState.horizonLevel.mode;
    final visible =
        studioState.showLevelIndicator &&
        studioState.canUseHorizonLevel &&
        !studioState.activeRecipe.falseColorEnabled &&
        !studioState.splitCompareEnabled &&
        !studioState.holdingOriginalCompare &&
        (mode == HorizonLevelMode.horizon ||
            mode == HorizonLevelMode.dutchAngle ||
            mode == HorizonLevelMode.plumb);
    final suppressed =
        studioState.focusExposureHud.isMfDialActive ||
        studioState.focusExposureHud.overlapsCentralHorizonRegion(
          isAutoFocus: studioState.isAutoFocus,
        );
    if (!visible || suppressed) {
      return const SizedBox.shrink();
    }
    final framingMask = studioState.isRecordingVideo
        ? FramingAspectRatio.openGate
        : studioState.activeRecipe.typedFramingMask;
    return IgnorePointer(
      child: RepaintBoundary(
        child: CustomPaint(
          painter: ViewfinderGridPainter(
            gridMode: ViewfinderGridMode.none,
            framingViewMode: studioState.framingViewMode,
            cropFactor: studioState.displayedViewfinderCropFactor,
            focusDistanceM: studioState.focusDistanceM,
            splitCompareEnabled: false,
            splitCompareRatio: 0.0,
            showRangefinderBrightlines: false,
            showBottomCenterTick: false,
            showCoupledRangefinderPatch: false,
            showLevel: true,
            paintHorizonOnly: true,
            rollAngleDegrees: studioState.horizonRollDegrees,
            horizonLevelMode: studioState.horizonLevel.mode,
            isHorizonLevel: studioState.horizonLevel.isLevel,
            isHorizonLevelSettled: studioState.isHorizonLevelSettled,
            plumbXNorm: studioState.horizonLevel.plumbXNorm,
            plumbYNorm: studioState.horizonLevel.plumbYNorm,
            baseOrientationTurns: counterRotationTurns,
            captureOrientation: studioState.captureOrientation,
            displayRotationDegrees: studioState.displayRotationDegrees,
            framingAspectRatio: framingMask,
            desqueezeFactor: studioState.activeRecipe.typedDesqueezeRatio,
            opticalAspectMaskInFullSensor: true,
          ),
        ),
      ),
    );
  }
}

/// Scoped consumer for the rangefinder top-plate band so live histogram scopes
/// never trigger outer `ViewfinderWorkspace` shell rebuilds.
class ViewfinderRangefinderTopPlateConsumer extends ConsumerWidget {
  const ViewfinderRangefinderTopPlateConsumer({
    super.key,
    required this.activeStop,
    required this.apertureFNumber,
    required this.showHistogramMode,
    required this.showLiveScopes,
    required this.onToggleMode,
  });

  final LensRoute? activeStop;
  final double? apertureFNumber;
  final bool showHistogramMode;
  final bool showLiveScopes;
  final VoidCallback onToggleMode;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final scopes = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX
                .selectViewfinderRangefinderTopPlateScopes,
          ),
        )
        .state
        .liveFrame
        ?.scopes;
    return ViewfinderRangefinderTopPlateBand(
      activeStop: activeStop,
      apertureFNumber: apertureFNumber,
      scopes: scopes,
      showHistogramMode: showHistogramMode,
      showLiveScopes: showLiveScopes,
      onToggleMode: onToggleMode,
    );
  }
}
