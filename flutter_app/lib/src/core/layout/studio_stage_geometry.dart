import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';

/// Pure immutable layout solver computing the canonical camera/studio stage
/// rectangle across Viewfinder, Darkroom, Film Lab, and ShutterSnapOverlay so
/// switching workspaces exhibits `0.0dp` spatial jump across every viewport.
@immutable
final class StudioStageGeometry {
  const StudioStageGeometry({
    required this.viewport,
    required this.sensorStageRect,
    required this.isLandscape,
    required this.sensorPortraitAspect,
    required this.sensorLandscapeAspect,
  });

  /// Full workspace viewport dimensions in logical pixels.
  final Size viewport;

  /// Canonical native `3:4` (portrait) or `4:3` (landscape) sensor frame
  /// rectangle in workspace coordinates.
  final Rect sensorStageRect;

  /// Whether [viewport] is wider than tall (`viewport.width > viewport.height`).
  final bool isLandscape;

  /// Upright portrait sensor width/height aspect ratio (default `3:4`).
  final double sensorPortraitAspect;

  /// Landscape sensor width/height aspect ratio (default `4:3`).
  final double sensorLandscapeAspect;

  /// Solves the canonical stage geometry for [viewport].
  static StudioStageGeometry solve(
    Size viewport, {
    double sensorPortraitAspect = LayoutConstants.defaultSensorAspectRatio,
    double sensorLandscapeAspect =
        LayoutConstants.defaultSensorLandscapeAspectRatio,
  }) {
    final width = viewport.width.isFinite && viewport.width > 0.0
        ? viewport.width
        : LayoutConstants.darkroomFallbackViewportWidth;
    final height = viewport.height.isFinite && viewport.height > 0.0
        ? viewport.height
        : LayoutConstants.darkroomFallbackViewportHeight;
    final resolvedViewport = Size(width, height);
    final isLandscape = width > height;

    if (isLandscape) {
      final aspect = sensorLandscapeAspect.isFinite && sensorLandscapeAspect > 0
          ? sensorLandscapeAspect
          : LayoutConstants.defaultSensorLandscapeAspectRatio;
      final stageWidth = math.min(width, height * aspect);
      final stageHeight = stageWidth / aspect;
      final stageRect = Rect.fromCenter(
        center: resolvedViewport.center(Offset.zero),
        width: stageWidth,
        height: stageHeight,
      );
      return StudioStageGeometry(
        viewport: resolvedViewport,
        sensorStageRect: stageRect,
        isLandscape: true,
        sensorPortraitAspect: sensorPortraitAspect,
        sensorLandscapeAspect: aspect,
      );
    }

    final aspect = sensorPortraitAspect.isFinite && sensorPortraitAspect > 0
        ? sensorPortraitAspect
        : LayoutConstants.defaultSensorAspectRatio;
    final maxStageHeight = math.max(
      LayoutConstants.minStudioStageExtent,
      height -
          LayoutConstants.portraitStageDarkroomBottomClearance -
          LayoutConstants.portraitStageCompactTopMinInset,
    );
    final stageWidth = math.min(width, maxStageHeight * aspect);
    final stageHeight = stageWidth / aspect;
    final stageLeft = (width - stageWidth) * 0.5;

    final spareAboveCameraDeck =
        height - LayoutConstants.portraitStageCameraDeckReserve - stageHeight;
    final double stageTop;
    if (spareAboveCameraDeck >= LayoutConstants.portraitStageTallSpareMin) {
      stageTop = (spareAboveCameraDeck * 0.5).clamp(
        LayoutConstants.rangefinderTopPlateMinBandHeight,
        LayoutConstants.portraitStageMaxTopInset,
      );
    } else if (spareAboveCameraDeck >= 0.0) {
      // Modern notch/Dynamic Island portrait viewports (e.g. iPhone 14/15/16 Pro
      // inside SafeArea) fit the full 3:4 frame above the resting deck with a
      // compact top margin; center within that slack so bottom brightlines stay
      // completely clear of TopTelemetryPlate.
      stageTop = spareAboveCameraDeck * 0.5;
    } else {
      final spareAboveRestingDeck = math.max(
        0.0,
        height - LayoutConstants.portraitStageRestingDeckHeight - stageHeight,
      );
      final minInset = math.min(
        LayoutConstants.portraitStageCompactTopMinInset,
        spareAboveRestingDeck,
      );
      stageTop = (spareAboveRestingDeck * 0.5).clamp(
        minInset,
        LayoutConstants.rangefinderTopPlateMinBandHeight,
      );
    }

    return StudioStageGeometry(
      viewport: resolvedViewport,
      sensorStageRect: Rect.fromLTWH(
        stageLeft,
        stageTop,
        stageWidth,
        stageHeight,
      ),
      isLandscape: false,
      sensorPortraitAspect: aspect,
      sensorLandscapeAspect: sensorLandscapeAspect,
    );
  }

  /// Returns the exact centered sub-rectangle inside [sensorStageRect] for a
  /// frame of [contentAspect] (`width / height`), matching Viewfinder's optical
  /// crop gate (`ViewfinderGridPainter.framingGuideRect`) 1:1.
  Rect contentRectForAspect(double contentAspect) {
    if (!contentAspect.isFinite ||
        contentAspect <= 0.0 ||
        sensorStageRect.isEmpty) {
      return sensorStageRect;
    }
    final stageAspect = sensorStageRect.width / sensorStageRect.height;
    final fitWidth = contentAspect > stageAspect
        ? sensorStageRect.width
        : sensorStageRect.height * contentAspect;
    final fitHeight = contentAspect > stageAspect
        ? sensorStageRect.width / contentAspect
        : sensorStageRect.height;
    return Rect.fromCenter(
      center: sensorStageRect.center,
      width: fitWidth,
      height: fitHeight,
    );
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is StudioStageGeometry &&
          other.viewport == viewport &&
          other.sensorStageRect == sensorStageRect &&
          other.isLandscape == isLandscape &&
          other.sensorPortraitAspect == sensorPortraitAspect &&
          other.sensorLandscapeAspect == sensorLandscapeAspect;

  @override
  int get hashCode => Object.hash(
        viewport,
        sensorStageRect,
        isLandscape,
        sensorPortraitAspect,
        sensorLandscapeAspect,
      );
}

/// Positions [child] inside [StudioStageGeometry.sensorStageRect] at rest
/// (`!isChromeHidden`) and expands smoothly to the full viewport in immersive
/// chrome-hidden mode (`isChromeHidden`), while keeping the outer box
/// full-bleed so pinch-to-zoom spans edge-to-edge across the entire screen.
///
/// When a right-hand landscape studio drawer is open (`rightOverlayClearance > 0`),
/// pillarboxed photos smoothly slide left into any unused left screen space so
/// more of the photo remains completely clear of the drawer without shrinking.
class StudioStagePositionedFrame extends StatelessWidget {
  const StudioStagePositionedFrame({
    super.key,
    required this.isChromeHidden,
    required this.child,
    this.sensorPortraitAspect = LayoutConstants.defaultSensorAspectRatio,
    this.sensorLandscapeAspect =
        LayoutConstants.defaultSensorLandscapeAspectRatio,
    this.leftOverlayClearance = 0.0,
    this.rightOverlayClearance = 0.0,
    this.contentAspectRatio,
    this.transparentBackground = false,
    this.centerInAvailableBounds = false,
  });

  final bool isChromeHidden;
  final double sensorPortraitAspect;
  final double sensorLandscapeAspect;
  final double leftOverlayClearance;
  final double rightOverlayClearance;
  final double? contentAspectRatio;
  final bool transparentBackground;
  final bool centerInAvailableBounds;
  final Widget child;

  static const double _minPortraitClearanceScale = 0.72;

  static Rect _shiftStageForSideOverlay({
    required Size viewport,
    required Rect baseRect,
    required double clearance,
    required bool isLeftOverlay,
    double? contentAspectRatio,
  }) {
    if (viewport.isEmpty ||
        viewport.width <= viewport.height ||
        clearance <= 0.0 ||
        baseRect.isEmpty) {
      return baseRect;
    }
    final stageAspect = baseRect.width / baseRect.height;
    final effectiveAspect = (contentAspectRatio != null &&
            contentAspectRatio.isFinite &&
            contentAspectRatio > 0.0)
        ? contentAspectRatio
        : stageAspect;
    final fittedPhotoWidth = effectiveAspect > stageAspect
        ? baseRect.width
        : baseRect.height * effectiveAspect;
    const edgeMargin = LayoutConstants.studioFloatingEdgeMargin;
    final availableWidth = viewport.width - clearance - edgeMargin;
    if (effectiveAspect < 1.0 &&
        fittedPhotoWidth > availableWidth &&
        availableWidth >= LayoutConstants.minStudioStageExtent) {
      final scale = availableWidth / fittedPhotoWidth;
      if (scale >= _minPortraitClearanceScale) {
        final centerX = isLeftOverlay
            ? clearance + availableWidth * 0.5
            : edgeMargin + availableWidth * 0.5;
        return Rect.fromCenter(
          center: Offset(centerX, baseRect.center.dy),
          width: baseRect.width * scale,
          height: baseRect.height * scale,
        );
      }
    }
    final currentPhotoMargin = (viewport.width - fittedPhotoWidth) * 0.5;
    final maxShift = math.max(0.0, currentPhotoMargin - edgeMargin);
    if (maxShift <= 0.0) {
      return baseRect;
    }
    final actualShift = math.min(clearance * 0.5, maxShift);
    return baseRect
        .shift(Offset(isLeftOverlay ? actualShift : -actualShift, 0.0));
  }

  /// Shifts [baseRect] left into unused pillarbox space when [rightClearance]
  /// is active, gently scaling portrait frames on near-square unfolded
  /// foldables so their right edge clears the floating side drawer without
  /// vertical center drift.
  static Rect shiftStageIntoUnusedLeftSpace({
    required Size viewport,
    required Rect baseRect,
    required double rightClearance,
    double? contentAspectRatio,
  }) =>
      _shiftStageForSideOverlay(
        viewport: viewport,
        baseRect: baseRect,
        clearance: rightClearance,
        isLeftOverlay: false,
        contentAspectRatio: contentAspectRatio,
      );

  /// Symmetric mirror of [shiftStageIntoUnusedLeftSpace] for left-docked
  /// floating studio sidebars (`leftClearance > 0`).
  static Rect shiftStageIntoUnusedRightSpace({
    required Size viewport,
    required Rect baseRect,
    required double leftClearance,
    double? contentAspectRatio,
  }) =>
      _shiftStageForSideOverlay(
        viewport: viewport,
        baseRect: baseRect,
        clearance: leftClearance,
        isLeftOverlay: true,
        contentAspectRatio: contentAspectRatio,
      );

  /// Resolves the active stage rectangle for [constraints].
  Rect resolveStageRect(BoxConstraints constraints) {
    final viewport = Size(
      constraints.maxWidth > 0.0
          ? constraints.maxWidth
          : LayoutConstants.darkroomFallbackViewportWidth,
      constraints.maxHeight > 0.0
          ? constraints.maxHeight
          : LayoutConstants.darkroomFallbackViewportHeight,
    );
    if (isChromeHidden || centerInAvailableBounds) {
      return Offset.zero & viewport;
    }
    final baseRect = StudioStageGeometry.solve(
      viewport,
      sensorPortraitAspect: sensorPortraitAspect,
      sensorLandscapeAspect: sensorLandscapeAspect,
    ).sensorStageRect;
    if (leftOverlayClearance > 0.0 && rightOverlayClearance <= 0.0) {
      return shiftStageIntoUnusedRightSpace(
        viewport: viewport,
        baseRect: baseRect,
        leftClearance: leftOverlayClearance,
        contentAspectRatio: contentAspectRatio,
      );
    }
    return shiftStageIntoUnusedLeftSpace(
      viewport: viewport,
      baseRect: baseRect,
      rightClearance: rightOverlayClearance,
      contentAspectRatio: contentAspectRatio,
    );
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final targetRect = resolveStageRect(constraints);
        final stageStack = Stack(
          fit: StackFit.expand,
          children: <Widget>[
            AnimatedPositioned.fromRect(
              duration: const Duration(
                milliseconds: LayoutConstants.studioImmersiveChromeDurationMs,
              ),
              curve: Curves.easeOutCubic,
              rect: targetRect,
              child: child,
            ),
          ],
        );
        if (transparentBackground) {
          return stageStack;
        }
        return ColoredBox(
          color: FilmicColors.obsidianChassis,
          child: stageStack,
        );
      },
    );
  }
}
