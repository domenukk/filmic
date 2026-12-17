part of 'viewfinder_workspace_builders.dart';

/// Isolated `ConsumerWidget` + `RepaintBoundary` wrapper around the live
/// viewfinder canvas (mirroring `FilmLabLivePreviewConsumer`) so 30–60 FPS
/// `liveFrame`, corner mini-histogram scopes, 60 Hz horizon/plumb IMU updates,
/// and rangefinder patch ticks only rebuild the live preview stage without
/// rebuilding `ViewfinderWorkspace`'s outer shell, bottom deck, shutter deck,
/// or film stock strip.
class ViewfinderLivePreviewConsumer extends ConsumerWidget {
  const ViewfinderLivePreviewConsumer({
    super.key,
    required this.controller,
    required this.viewfinderBoxKey,
    required this.showMiniHistogram,
    required this.showLiveScopes,
    required this.dofBadge,
    required this.canvasOverlayBottomInset,
    required this.externalBelowFrameChrome,
    required this.forceOverFrameChrome,
    required this.centerInStage,
    this.overlaySafeInsets = EdgeInsets.zero,
    this.pinFrameToTop = false,
  });

  final FilmicStudioController controller;
  final GlobalKey viewfinderBoxKey;
  final bool showMiniHistogram;
  final bool showLiveScopes;
  final Widget? dofBadge;
  final double canvasOverlayBottomInset;
  final EdgeInsets overlaySafeInsets;
  final bool externalBelowFrameChrome;
  final bool forceOverFrameChrome;
  final bool pinFrameToTop;
  final bool centerInStage;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final liveState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice,
          ),
        )
        .state;
    return ViewfinderWorkspaceBuilders._buildViewfinderSurfaceOrPlate(
      studioState: liveState,
      controller: controller,
      liveFrame: liveState.effectiveLiveViewfinderFrame,
      viewfinderBoxKey: viewfinderBoxKey,
      showMiniHistogram: showMiniHistogram,
      showLiveScopes: showLiveScopes,
      dofBadge: dofBadge,
      canvasOverlayBottomInset: canvasOverlayBottomInset,
      overlaySafeInsets: overlaySafeInsets,
      externalBelowFrameChrome: externalBelowFrameChrome,
      forceOverFrameChrome: forceOverFrameChrome,
      pinFrameToTop: pinFrameToTop,
      centerInStage: centerInStage,
      uiCounterRotationTurns: resolveViewfinderUiCounterRotationTurnsForContext(
        context,
        liveState,
      ),
      useHorizonConsumer: true,
    );
  }
}
