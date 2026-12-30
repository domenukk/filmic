import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants_viewfinder.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_frosted_overlay_surface.dart';
import '../../services/hardware_camera_models.dart';
import '../../state/filmic_controller.dart';
import 'roll_thumbnail_button.dart';
import 'shutter_deck_buttons.dart';
import 'shutter_release_assembly.dart';
import 'viewfinder_chrome_placement.dart';

/// Inherited scope telling a vertical [ShutterControlDeck] whether it overlays
/// live viewfinder pixels (requiring a sleek smoked square frame) or rests in a
/// dark pillarbox gutter (where icons float directly on pure black chassis).
class ViewfinderSideShutterSurfaceScope extends InheritedWidget {
  const ViewfinderSideShutterSurfaceScope({
    super.key,
    required this.overlapsLiveImage,
    required super.child,
  });

  final bool overlapsLiveImage;

  static bool overlapsOf(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<
            ViewfinderSideShutterSurfaceScope
          >()
          ?.overlapsLiveImage ??
      true;

  @override
  bool updateShouldNotify(ViewfinderSideShutterSurfaceScope oldWidget) =>
      overlapsLiveImage != oldWidget.overlapsLiveImage;
}

/// Rangefinder bottom control deck containing:
/// - Left: 35mm sprocketed film-gate thumbnail + recessed mechanical frame counter (`31 LEFT` / `EXP 1`)
/// - Center: Threaded cable-release shutter plunger + coupled Film-Advance Ratchet Thumb Lever + dedicated Video Record button
/// - Right: Thumb-reachable Camera Flip (Selfie/Rear) button and Film Lab launcher
///   mirroring the left-wing video record and roll thumbnail slots.
class ShutterControlDeck extends StatelessWidget {
  const ShutterControlDeck({
    super.key,
    required this.studioState,
    required this.onOpenDarkroom,
    required this.onTriggerShutter,
    required this.onOpenFilmLab,
    this.onTriggerStillSnapshot,
    this.onBlockedShutterTap,
    this.onHalfPressShutter,
    this.onHalfPressCancelShutter,
    this.showManualDials = false,
    this.onToggleManualDials,
    this.onFlipCamera,
    this.onRewindRoll,
    this.shutterAnimation,
    this.rollThumbnailKey,
    this.inFlightSnappedRecord,
    this.previousCaptureBeforeSnap,
    this.previousRollCountBeforeSnap,
    this.deckHeight = LayoutConstants.bottomDeckHeight,
    this.shutterOuterDiameter = LayoutConstants.shutterButtonOuterDiameter,
    this.axis = Axis.horizontal,
    this.isPhoneLandscapeDock = false,
    this.showFilmLabLauncher = true,
  });

  final FilmicStudioState studioState;
  final VoidCallback onOpenDarkroom;

  /// `null` while no camera is live: the release is drawn dimmed and triggers [onBlockedShutterTap].
  final VoidCallback? onTriggerShutter;

  /// Optional override for mid-recording still capture in `CaptureMode.video`.
  /// Defaults to `controller.triggerStillCapture()` when mounted inside a
  /// `ProviderScope` (or [onTriggerShutter] in isolated widget tests) so
  /// tapping Take Photo during dedicated Video mode captures a still instead
  /// of stopping the recording.
  final VoidCallback? onTriggerStillSnapshot;
  final VoidCallback? onBlockedShutterTap;
  final VoidCallback? onHalfPressShutter;
  final VoidCallback? onHalfPressCancelShutter;
  final VoidCallback onOpenFilmLab;
  final bool showManualDials;
  final VoidCallback? onToggleManualDials;
  final VoidCallback? onFlipCamera;
  final VoidCallback? onRewindRoll;
  final Animation<double>? shutterAnimation;
  final GlobalKey? rollThumbnailKey;
  final CapturedFrameRecord? inFlightSnappedRecord;
  final CapturedFrameRecord? previousCaptureBeforeSnap;
  final int? previousRollCountBeforeSnap;
  final double deckHeight;
  final double shutterOuterDiameter;
  final Axis axis;
  final bool isPhoneLandscapeDock;

  /// Whether the deck shows its own Film Lab launcher. The viewfinder turns
  /// this off while the film stock strip is on screen, because the strip's
  /// pinned `Film Lab` button is then the single entry point.
  final bool showFilmLabLauncher;

  static const Key tabletSideShutterDockKey =
      FilmicViewfinderKeys.viewfinderTabletSideShutterDock;
  static const Key phoneLandscapeShutterDockKey =
      FilmicViewfinderKeys.viewfinderPhoneLandscapeShutterDock;
  static const String rollThumbnailSemanticsLabel = 'Open Darkroom Roll';
  static const double sideDockWidth =
      LayoutConstants.tabletSideShutterDockWidth +
      LayoutConstants.space12 +
      LayoutConstants.tabletSideShutterDockLeverClearance;
  static const double _rollCounterWingGap = 1.0;

  static FilmicStudioController _controllerOf(BuildContext context) =>
      ProviderScope.containerOf(
        context,
        listen: false,
      ).read(filmicStudioControllerProvider.notifier);

  static bool _hasProviderScope(BuildContext context) =>
      context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
          null ||
      context.findAncestorWidgetOfExactType<ProviderScope>() != null;

  @override
  Widget build(BuildContext context) {
    final inFlight =
        inFlightSnappedRecord ?? studioState.inFlightDevelopingCapture;
    final isShutterFlightActive =
        studioState.inFlightCaptureFrameId != null ||
        (shutterAnimation?.isAnimating ?? false);
    final isInFlightPendingRoll =
        isShutterFlightActive &&
        inFlight != null &&
        (studioState.capturedRoll.isEmpty ||
            studioState.capturedRoll.first.id != inFlight.id);
    final latestCapture = isInFlightPendingRoll
        ? inFlight
        : (studioState.capturedRoll.isNotEmpty
              ? studioState.capturedRoll.first
              : null);
    final effectiveRollCount = isInFlightPendingRoll
        ? (previousRollCountBeforeSnap ?? studioState.capturedRoll.length) + 1
        : studioState.capturedRoll.length;
    final isRecordingVideo = studioState.isRecordingVideo;
    final isVideoMode = studioState.captureMode == CaptureMode.video;

    VoidCallback? toggleVideoCallback;
    if (studioState.canReleaseShutter || isRecordingVideo) {
      toggleVideoCallback = () =>
          unawaited(_controllerOf(context).toggleVideoCapture());
    }

    // In video mode the main shutter starts/stops recording. In photo mode it
    // takes a still — also during a quick-video recording when the camera can
    // shoot stills mid-recording; otherwise it stops that recording.
    final hasProviderScope = _hasProviderScope(context);
    final canShootStillWhileRecording = studioState.canShootStillWhileRecording;
    final mainShutterStopsVideo =
        isRecordingVideo && (isVideoMode || !canShootStillWhileRecording);
    final VoidCallback? mainShutterCallback =
        isVideoMode || mainShutterStopsVideo
        ? toggleVideoCallback
        : onTriggerShutter;
    final VoidCallback? stillSnapshotCallback = canShootStillWhileRecording
        ? (onTriggerStillSnapshot ??
              (onTriggerShutter == null
                  ? null
                  : (hasProviderScope
                        ? () => unawaited(
                            _controllerOf(context).triggerStillCapture(),
                          )
                        : onTriggerShutter)))
        : null;
    final VoidCallback? blockedShutterCallback = mainShutterCallback == null
        ? (onBlockedShutterTap ??
              (hasProviderScope
                  ? () => unawaited(
                      _controllerOf(context).notifyBlockedShutterTap(),
                    )
                  : null))
        : null;
    final VoidCallback? halfPressCallback = isVideoMode || isRecordingVideo
        ? null
        : onHalfPressShutter;
    final VoidCallback? halfPressCancelCallback =
        isVideoMode || isRecordingVideo ? null : onHalfPressCancelShutter;

    if (axis == Axis.vertical) {
      return _buildVerticalThumbDock(
        context,
        latestCapture: latestCapture,
        rollCount: effectiveRollCount,
        isRecordingVideo: isRecordingVideo,
        isVideoMode: isVideoMode,
        mainShutterStopsVideo: mainShutterStopsVideo,
        mainShutterCallback: mainShutterCallback,
        blockedShutterCallback: blockedShutterCallback,
        halfPressCallback: halfPressCallback,
        halfPressCancelCallback: halfPressCancelCallback,
        toggleVideoCallback: toggleVideoCallback,
        stillSnapshotCallback: stillSnapshotCallback,
      );
    }

    final isNarrow =
        MediaQuery.sizeOf(context).width <=
        LayoutConstants.phoneMaxViewportWidth;
    final horizontalPad = isNarrow
        ? LayoutConstants.shutterDeckPhoneHorizontalPadding
        : LayoutConstants.shutterDeckWideHorizontalPadding;
    // Lift the shutter release slightly above the bottom edge so thumbs clear
    // the OS home indicator bar comfortably without overflowing tighter heights
    // or squeezing the 72 dp bezel inside the top hairline border.
    final totalVerticalSlack = math.max(0.0, deckHeight - shutterOuterDiameter);
    final topPad = math.min(
      LayoutConstants.space4,
      totalVerticalSlack * LayoutConstants.verticalCenterRatio,
    );
    final bottomPad = (totalVerticalSlack - topPad).clamp(
      0.0,
      LayoutConstants.shutterDeckBottomPadding,
    );
    return Container(
      height: deckHeight,
      clipBehavior: Clip.none,
      padding: EdgeInsets.fromLTRB(
        horizontalPad,
        topPad,
        horizontalPad,
        bottomPad,
      ),
      color: FilmicColors.obsidianChassis,
      child: Row(
        children: <Widget>[
          Expanded(
            child: _buildLeftWing(
              context,
              latestCapture: latestCapture,
              rollCount: effectiveRollCount,
              isRecordingVideo: isRecordingVideo,
              isVideoMode: isVideoMode,
              mainShutterStopsVideo: mainShutterStopsVideo,
              toggleVideoCallback: toggleVideoCallback,
              stillSnapshotCallback: stillSnapshotCallback,
            ),
          ),
          ShutterReleaseAssembly(
            isVideoMode: isVideoMode,
            isRecordingVideo: mainShutterStopsVideo,
            outerDiameter: shutterOuterDiameter,
            onPressed: mainShutterCallback,
            onBlockedTap: blockedShutterCallback,
            onHalfPress: halfPressCallback,
            onHalfPressCancel: halfPressCancelCallback,
            shutterAnimation: shutterAnimation,
          ),
          Expanded(
            child: _buildRightWing(context, isRecordingVideo: isRecordingVideo),
          ),
        ],
      ),
    );
  }

  bool get _canShowFlipCamera {
    if (!studioState.canFlipCamera) {
      return false;
    }
    final isNoCameraPlate =
        studioState.feedSourceMode != CameraFeedSourceMode.calibrationBench &&
        studioState.liveFrame == null &&
        studioState.missingFramePlate == ViewfinderPlateKind.noCamera &&
        !studioState.hardwareCapabilities.hasCameraHardware;
    return !isNoCameraPlate;
  }

  double _uiCounterRotationTurns(BuildContext context) =>
      resolveViewfinderUiCounterRotationTurnsForContext(context, studioState);

  Widget _buildFlipCameraButton(
    BuildContext context, {
    required bool isRecordingVideo,
  }) {
    if (!_canShowFlipCamera) {
      return const SizedBox.shrink();
    }
    final isFrontFacing =
        studioState.hardwareCapabilities.lensFacing == CameraLensFacing.front;
    final flipCallback =
        onFlipCamera ??
        () => unawaited(_controllerOf(context).flipCameraLensFacing());
    final canFlip =
        !isRecordingVideo || studioState.canSwitchCameraWhileRecording;
    // Keep the slot visible (grayed out and non-interactive when locked during
    // recording) so the deck never jumps and users see why flipping is paused.
    return Visibility(
      visible: true,
      child: FlipCameraDeckButton(
        isFrontFacing: isFrontFacing,
        counterRotationTurns: _uiCounterRotationTurns(context),
        disabledTooltip: isRecordingVideo
            ? FilmicViewfinderStrings
                  .shutterCameraSwitchUnavailableWhileRecordingTooltip
            : null,
        onTap: canFlip ? flipCallback : null,
      ),
    );
  }

  Widget _buildRollThumbnailButton(
    BuildContext context, {
    required CapturedFrameRecord? latestCapture,
    required int rollCount,
  }) {
    return Semantics(
      container: true,
      button: true,
      label: rollThumbnailSemanticsLabel,
      child: RollThumbnailButton(
        latestCapture: latestCapture,
        rollCount: rollCount,
        isRollRestoring: studioState.isRollRestoring,
        filmRollSession: studioState.filmRollSession,
        counterRotationTurns: _uiCounterRotationTurns(context),
        previousCapture: previousCaptureBeforeSnap,
        previousRollCount: previousRollCountBeforeSnap,
        shutterAnimation: shutterAnimation,
        thumbnailBoxKey: rollThumbnailKey,
        axis: axis,
        onTap: onOpenDarkroom,
        onRewindRoll:
            onRewindRoll ??
            () => unawaited(_controllerOf(context).rewindFilmRoll()),
      ),
    );
  }

  Widget _buildVerticalUpperControls(
    BuildContext context, {
    required bool isRecordingVideo,
  }) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        AnimatedSize(
          duration: const Duration(
            milliseconds: LayoutConstants.studioImmersiveChromeDurationMs,
          ),
          curve: Curves.easeOutCubic,
          child: showFilmLabLauncher
              ? Padding(
                  padding: const EdgeInsets.only(
                    bottom: LayoutConstants.space6,
                  ),
                  child: FilmLabLauncherButton(
                    counterRotationTurns: _uiCounterRotationTurns(context),
                    onTap: onOpenFilmLab,
                  ),
                )
              : const SizedBox.shrink(),
        ),
        if (_canShowFlipCamera)
          _buildFlipCameraButton(context, isRecordingVideo: isRecordingVideo)
        else
          // Preserve the absent flip-camera slot so `f` mirrors the outer roll
          // thumbnail distance and the shutter release stays dead-center.
          const SizedBox.square(dimension: LayoutConstants.minTouchTargetSize),
      ],
    );
  }

  Widget _buildSecondaryCaptureAction(
    BuildContext context, {
    required bool isRecordingVideo,
    required bool isVideoMode,
    required bool mainShutterStopsVideo,
    required VoidCallback? toggleVideoCallback,
    required VoidCallback? stillSnapshotCallback,
  }) {
    final counterRotationTurns = _uiCounterRotationTurns(context);
    if (isVideoMode && isRecordingVideo) {
      return StillSnapshotWhileRecordingButton(
        counterRotationTurns: counterRotationTurns,
        onTap: stillSnapshotCallback,
      );
    }
    return QuickVideoRecordButton(
      isRecording: isRecordingVideo,
      isVideoMode: isVideoMode,
      hideAsRedundantStop: mainShutterStopsVideo,
      counterRotationTurns: counterRotationTurns,
      onTap: toggleVideoCallback,
    );
  }

  Widget _buildVerticalLowerControls(
    BuildContext context, {
    required CapturedFrameRecord? latestCapture,
    required int rollCount,
    required bool isRecordingVideo,
    required bool isVideoMode,
    required bool mainShutterStopsVideo,
    required VoidCallback? toggleVideoCallback,
    required VoidCallback? stillSnapshotCallback,
  }) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildSecondaryCaptureAction(
          context,
          isRecordingVideo: isRecordingVideo,
          isVideoMode: isVideoMode,
          mainShutterStopsVideo: mainShutterStopsVideo,
          toggleVideoCallback: toggleVideoCallback,
          stillSnapshotCallback: stillSnapshotCallback,
        ),
        const SizedBox(height: LayoutConstants.space6),
        _buildRollThumbnailButton(
          context,
          latestCapture: latestCapture,
          rollCount: rollCount,
        ),
      ],
    );
  }

  Widget _buildVerticalThumbDock(
    BuildContext context, {
    required CapturedFrameRecord? latestCapture,
    required int rollCount,
    required bool isRecordingVideo,
    required bool isVideoMode,
    required bool mainShutterStopsVideo,
    required VoidCallback? mainShutterCallback,
    required VoidCallback? blockedShutterCallback,
    required VoidCallback? halfPressCallback,
    required VoidCallback? halfPressCancelCallback,
    required VoidCallback? toggleVideoCallback,
    required VoidCallback? stillSnapshotCallback,
  }) {
    final overlapsLiveImage = ViewfinderSideShutterSurfaceScope.overlapsOf(
      context,
    );
    const dockPadding = EdgeInsets.fromLTRB(
      LayoutConstants.space6,
      LayoutConstants.space10,
      LayoutConstants.space6 +
          LayoutConstants.tabletSideShutterDockLeverClearance,
      LayoutConstants.space10,
    );
    final column = Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildVerticalUpperControls(
          context,
          isRecordingVideo: isRecordingVideo,
        ),
        const SizedBox(height: LayoutConstants.space10),
        SizedBox(
          width:
              LayoutConstants.shutterButtonOuterDiameter +
              LayoutConstants.space24,
          child: ShutterReleaseAssembly(
            isVideoMode: isVideoMode,
            isRecordingVideo: mainShutterStopsVideo,
            inSideDock: true,
            onPressed: mainShutterCallback,
            onBlockedTap: blockedShutterCallback,
            onHalfPress: halfPressCallback,
            onHalfPressCancel: halfPressCancelCallback,
            shutterAnimation: shutterAnimation,
          ),
        ),
        const SizedBox(height: LayoutConstants.space10),
        _buildVerticalLowerControls(
          context,
          latestCapture: latestCapture,
          rollCount: rollCount,
          isRecordingVideo: isRecordingVideo,
          isVideoMode: isVideoMode,
          mainShutterStopsVideo: mainShutterStopsVideo,
          toggleVideoCallback: toggleVideoCallback,
          stillSnapshotCallback: stillSnapshotCallback,
        ),
      ],
    );
    return SizedBox(
      key: isPhoneLandscapeDock
          ? phoneLandscapeShutterDockKey
          : tabletSideShutterDockKey,
      width: sideDockWidth,
      child: overlapsLiveImage
          ? FilmicFrostedOverlaySurface(
              surfaceAlpha: LayoutConstants.viewfinderMatteOverlayAlpha,
              useBlur: false,
              borderRadius: BorderRadius.circular(
                LayoutConstants.sleekHudFrameRadius,
              ),
              padding: dockPadding,
              child: column,
            )
          : Padding(padding: dockPadding, child: column),
    );
  }

  // Both wings are equal-width `Expanded` flanks so the shutter release stays
  // dead-center on the viewport. Outer controls (`Roll` and `Film Lab`) align
  // with the deck's edge margins, while `Record Video` (or `Take Photo` while
  // filming in Video mode) and `Flip Camera` tuck closely around the shutter
  // release with optical clearance for the right-hand film-advance thumb lever.
  Widget _buildLeftWing(
    BuildContext context, {
    required CapturedFrameRecord? latestCapture,
    required int rollCount,
    required bool isRecordingVideo,
    required bool isVideoMode,
    required bool mainShutterStopsVideo,
    required VoidCallback? toggleVideoCallback,
    required VoidCallback? stillSnapshotCallback,
  }) {
    final rollButton = _buildRollThumbnailButton(
      context,
      latestCapture: latestCapture,
      rollCount: rollCount,
    );
    final secondaryAction = _buildSecondaryCaptureAction(
      context,
      isRecordingVideo: isRecordingVideo,
      isVideoMode: isVideoMode,
      mainShutterStopsVideo: mainShutterStopsVideo,
      toggleVideoCallback: toggleVideoCallback,
      stillSnapshotCallback: stillSnapshotCallback,
    );
    final rollMinWidth = studioState.filmRollSession.isLoaded
        ? (LayoutConstants.minTouchTargetSize * 2) + _rollCounterWingGap
        : LayoutConstants.bottomBarActionSize;
    final minContentWidth = rollMinWidth + LayoutConstants.minTouchTargetSize;
    return LayoutBuilder(
      builder: (context, constraints) {
        final maxWidth = constraints.maxWidth;
        if (maxWidth < minContentWidth) {
          return FittedBox(
            fit: BoxFit.scaleDown,
            alignment: Alignment.centerLeft,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[rollButton, secondaryAction],
            ),
          );
        }
        final availableGap = math.max(
          0.0,
          maxWidth -
              minContentWidth -
              LayoutConstants.shutterDeckMinRollToRecordGap,
        );
        final effectiveGap = availableGap.clamp(
          0.0,
          LayoutConstants.shutterDeckRecordToShutterGap,
        );
        return Row(
          children: <Widget>[
            rollButton,
            const Spacer(),
            secondaryAction,
            SizedBox(width: effectiveGap),
          ],
        );
      },
    );
  }

  Widget _buildRightWing(
    BuildContext context, {
    required bool isRecordingVideo,
  }) {
    final flipButton = _buildFlipCameraButton(
      context,
      isRecordingVideo: isRecordingVideo,
    );
    final labButton = showFilmLabLauncher
        ? FilmLabLauncherButton(
            counterRotationTurns: _uiCounterRotationTurns(context),
            onTap: onOpenFilmLab,
          )
        : const SizedBox.square(dimension: LayoutConstants.minTouchTargetSize);
    final minContentWidth =
        (_canShowFlipCamera ? LayoutConstants.minTouchTargetSize : 0.0) +
        LayoutConstants.minTouchTargetSize;
    return LayoutBuilder(
      builder: (context, constraints) {
        final maxWidth = constraints.maxWidth;
        if (maxWidth < minContentWidth) {
          return FittedBox(
            fit: BoxFit.scaleDown,
            alignment: Alignment.centerRight,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[flipButton, labButton],
            ),
          );
        }
        final effectiveGap = (maxWidth - minContentWidth).clamp(
          0.0,
          LayoutConstants.shutterDeckShutterToFlipGap,
        );
        return Row(
          children: <Widget>[
            SizedBox(width: effectiveGap),
            flipButton,
            const Spacer(),
            labButton,
          ],
        );
      },
    );
  }
}
