import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import 'darkroom_workspace_panels.dart';

export 'darkroom_workspace_panels.dart' show DarkroomZoomHudPill;

/// Paints an optical brass/silver-halide crescent glow along the left or right
/// roll boundary when the user pulls past the first or last frame in the roll.
class RollBoundaryCrescentPainter extends CustomPainter {
  const RollBoundaryCrescentPainter({
    required this.progress,
    required this.isLeftEdge,
    required this.focalYRatio,
  });

  static final Path _crescentPath = Path();
  static final Paint _crescentPaint = Paint();
  static final Paint _railPaint = Paint()
    ..strokeWidth = 2.0
    ..style = PaintingStyle.stroke;

  final double progress;
  final bool isLeftEdge;
  final double focalYRatio;

  @override
  void paint(Canvas canvas, Size size) {
    final p = progress.clamp(0.0, 1.0);
    if (p <= 0.01 || size.isEmpty) {
      return;
    }
    final maxWidth = (LayoutConstants.darkroomCrescentMaxSagittaWidth * p)
        .clamp(2.0, LayoutConstants.darkroomCrescentGlowWidth);
    final focalY = (size.height * focalYRatio).clamp(0.0, size.height);
    final path = _crescentPath..reset();
    if (isLeftEdge) {
      path
        ..moveTo(0.0, 0.0)
        ..quadraticBezierTo(maxWidth, focalY, 0.0, size.height)
        ..close();
    } else {
      path
        ..moveTo(size.width, 0.0)
        ..quadraticBezierTo(
          size.width - maxWidth,
          focalY,
          size.width,
          size.height,
        )
        ..close();
    }

    final gradientRect = isLeftEdge
        ? Rect.fromLTWH(0.0, 0.0, maxWidth, size.height)
        : Rect.fromLTWH(size.width - maxWidth, 0.0, maxWidth, size.height);
    _crescentPaint.shader = LinearGradient(
      begin: isLeftEdge ? Alignment.centerLeft : Alignment.centerRight,
      end: isLeftEdge ? Alignment.centerRight : Alignment.centerLeft,
      colors: <Color>[
        FilmicColors.brassDialAccent.withValues(alpha: 0.42 * p),
        FilmicColors.brassDialAccent.withValues(alpha: 0.0),
      ],
    ).createShader(gradientRect);
    canvas.drawPath(path, _crescentPaint);

    final edgeX = isLeftEdge ? 1.0 : size.width - 1.0;
    _railPaint.color = FilmicColors.brassDialAccent.withValues(alpha: 0.85 * p);
    canvas.drawLine(
      Offset(edgeX, size.height * 0.12),
      Offset(edgeX, size.height * 0.88),
      _railPaint,
    );
  }

  @override
  bool shouldRepaint(covariant RollBoundaryCrescentPainter oldDelegate) =>
      oldDelegate.progress != progress ||
      oldDelegate.isLeftEdge != isLeftEdge ||
      oldDelegate.focalYRatio != focalYRatio;
}

/// Paints luminous brass/silver-halide edge rails along whichever borders of the
/// zoomed frame are currently reached or pushed against during panning.
class ZoomBorderRailsPainter extends CustomPainter {
  const ZoomBorderRailsPainter({
    required this.leftIntensity,
    required this.rightIntensity,
    required this.topIntensity,
    required this.bottomIntensity,
  });

  static final Paint _glowPaint = Paint()
    ..strokeWidth = 2.5
    ..strokeCap = StrokeCap.round
    ..style = PaintingStyle.stroke;

  final double leftIntensity;
  final double rightIntensity;
  final double topIntensity;
  final double bottomIntensity;

  void _paintEdgeRail(
    Canvas canvas,
    Offset start,
    Offset end,
    double intensity,
  ) {
    final clamped = intensity.clamp(0.0, 1.0);
    if (clamped <= 0.01) {
      return;
    }
    _glowPaint.color =
        FilmicColors.brassDialAccent.withValues(alpha: 0.68 * clamped);
    canvas.drawLine(start, end, _glowPaint);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    const inset = 1.25;
    _paintEdgeRail(
      canvas,
      const Offset(inset, inset),
      Offset(inset, size.height - inset),
      leftIntensity,
    );
    _paintEdgeRail(
      canvas,
      Offset(size.width - inset, inset),
      Offset(size.width - inset, size.height - inset),
      rightIntensity,
    );
    _paintEdgeRail(
      canvas,
      const Offset(inset, inset),
      Offset(size.width - inset, inset),
      topIntensity,
    );
    _paintEdgeRail(
      canvas,
      Offset(inset, size.height - inset),
      Offset(size.width - inset, size.height - inset),
      bottomIntensity,
    );
  }

  @override
  bool shouldRepaint(covariant ZoomBorderRailsPainter oldDelegate) =>
      oldDelegate.leftIntensity != leftIntensity ||
      oldDelegate.rightIntensity != rightIntensity ||
      oldDelegate.topIntensity != topIntensity ||
      oldDelegate.bottomIntensity != bottomIntensity;
}

/// Miniature radar rectangle inside the Zoom HUD pill showing the active zoomed
/// viewport relative to the full frame and highlighting touched edges in brass.
class ZoomMinimapPainter extends CustomPainter {
  const ZoomMinimapPainter({
    required this.viewportRect,
    required this.leftContact,
    required this.rightContact,
    required this.topContact,
    required this.bottomContact,
  });

  static final Paint _framePaint = Paint()
    ..color = FilmicColors.seleniumSecondary.withValues(alpha: 0.55)
    ..strokeWidth = 1.0
    ..style = PaintingStyle.stroke;
  static final Paint _bgPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.24)
    ..style = PaintingStyle.fill;
  static final Paint _viewPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary
    ..strokeWidth = 1.2
    ..style = PaintingStyle.stroke;
  static final Paint _cornerPaint = Paint()
    ..color = FilmicColors.brassDialAccent
    ..strokeWidth = 1.8
    ..style = PaintingStyle.stroke;

  final Rect viewportRect;
  final bool leftContact;
  final bool rightContact;
  final bool topContact;
  final bool bottomContact;

  @override
  void paint(Canvas canvas, Size size) {
    final outer = Offset.zero & size;
    canvas.drawRect(outer, _framePaint);

    final inner = Rect.fromLTRB(
      (viewportRect.left * size.width).clamp(0.0, size.width),
      (viewportRect.top * size.height).clamp(0.0, size.height),
      (viewportRect.right * size.width).clamp(0.0, size.width),
      (viewportRect.bottom * size.height).clamp(0.0, size.height),
    );
    canvas
      ..drawRect(inner, _bgPaint)
      ..drawRect(inner, _viewPaint);

    if (leftContact) {
      canvas.drawLine(outer.topLeft, outer.bottomLeft, _cornerPaint);
    }
    if (rightContact) {
      canvas.drawLine(outer.topRight, outer.bottomRight, _cornerPaint);
    }
    if (topContact) {
      canvas.drawLine(outer.topLeft, outer.topRight, _cornerPaint);
    }
    if (bottomContact) {
      canvas.drawLine(outer.bottomLeft, outer.bottomRight, _cornerPaint);
    }
  }

  @override
  bool shouldRepaint(covariant ZoomMinimapPainter oldDelegate) =>
      oldDelegate.viewportRect != viewportRect ||
      oldDelegate.leftContact != leftContact ||
      oldDelegate.rightContact != rightContact ||
      oldDelegate.topContact != topContact ||
      oldDelegate.bottomContact != bottomContact;
}

/// Edge-bounce hint pill shown when swiping past the start or end of the roll.
class DarkroomRollBoundaryPill extends StatelessWidget {
  const DarkroomRollBoundaryPill({
    super.key,
    required this.pillKey,
    required this.isLeftEdge,
    required this.progress,
    required this.previousBoundaryLabel,
    required this.nextBoundaryLabel,
    this.currentItemIndex,
    this.totalItemCount,
  });

  final Key pillKey;
  final bool isLeftEdge;
  final double progress;
  final String previousBoundaryLabel;
  final String nextBoundaryLabel;
  final int? currentItemIndex;
  final int? totalItemCount;

  @override
  Widget build(BuildContext context) {
    final eased = Curves.easeOutCubic.transform(progress.clamp(0.0, 1.0));
    final count = totalItemCount;
    final idx = currentItemIndex;
    final positionSuffix = (count != null && count > 0 && idx != null)
        ? ' · ${idx + 1}/$count'
        : '';
    final label = isLeftEdge
        ? '$previousBoundaryLabel$positionSuffix'
        : '$nextBoundaryLabel$positionSuffix';

    return Align(
      alignment: isLeftEdge ? Alignment.centerLeft : Alignment.centerRight,
      child: Padding(
        padding: EdgeInsets.only(
          left: isLeftEdge ? LayoutConstants.space12 * eased : 0.0,
          right: !isLeftEdge ? LayoutConstants.space12 * eased : 0.0,
        ),
        child: Opacity(
          opacity: (0.25 + 0.75 * eased).clamp(0.0, 1.0),
          child: Container(
            key: pillKey,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
              vertical: LayoutConstants.space6,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(alpha: 0.88),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            ),
            child: Text(
              label,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.brassDialAccent,
                fontWeight: FontWeight.w700,
                fontFeatures: const <FontFeature>[
                  FontFeature.tabularFigures(),
                ],
                letterSpacing: LayoutConstants.titleLetterSpacing,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Renders the roll-boundary crescent glow, boundary pill, zoomed edge rails,
/// and top-right zoom minimap HUD pill for [DarkroomInteractiveViewer].
class DarkroomZoomAndBoundaryOverlayStack extends StatelessWidget {
  const DarkroomZoomAndBoundaryOverlayStack({
    super.key,
    required this.viewportWidth,
    required this.viewportHeight,
    required this.matrix,
    required this.rollBoundaryProgress,
    required this.lastLocalFocalPointDy,
    required this.zoomLeftPush,
    required this.zoomRightPush,
    required this.zoomTopPush,
    required this.zoomBottomPush,
    required this.previousBoundaryLabel,
    required this.nextBoundaryLabel,
    required this.currentItemIndex,
    required this.totalItemCount,
    required this.rollBoundaryHintKey,
    required this.rollBoundaryGlowLeftKey,
    required this.rollBoundaryGlowRightKey,
    required this.zoomBorderRailsKey,
    required this.zoomHudPillKey,
    required this.onTapResetZoom,
  });

  final double viewportWidth;
  final double viewportHeight;
  final Matrix4 matrix;
  final double rollBoundaryProgress;
  final double lastLocalFocalPointDy;
  final double zoomLeftPush;
  final double zoomRightPush;
  final double zoomTopPush;
  final double zoomBottomPush;
  final String previousBoundaryLabel;
  final String nextBoundaryLabel;
  final int? currentItemIndex;
  final int? totalItemCount;
  final Key rollBoundaryHintKey;
  final Key rollBoundaryGlowLeftKey;
  final Key rollBoundaryGlowRightKey;
  final Key zoomBorderRailsKey;
  final Key zoomHudPillKey;
  final VoidCallback onTapResetZoom;

  static const double _boundaryHintTriggerProgress = 0.04;
  static const double _zoomedEdgeContactEpsilon = 2.0;
  static const double _minEdgeContactIntensity = 0.28;
  static const double _maxZoomOutMarginFraction = 0.45;
  static const double _minFocalYRatio = 0.15;
  static const double _maxFocalYRatio = 0.85;
  static const double _hudContactThreshold = 0.1;

  static (double, double) _normalizedViewportBounds({
    required double scale,
    required double marginOut,
    required double translation,
    required double scaledSpan,
    required double viewportSpan,
  }) {
    if (scale < 1.0) {
      return (marginOut, 1.0 - marginOut);
    }
    if (scaledSpan <= 0.0) {
      return (0.0, 1.0);
    }
    return (
      (-translation / scaledSpan).clamp(0.0, 1.0),
      ((-translation + viewportSpan) / scaledSpan).clamp(0.0, 1.0),
    );
  }

  Rect _computeNormalizedViewportRect(double scale) {
    final tx = matrix.storage[12];
    final ty = matrix.storage[13];
    final marginOut =
        ((1.0 - scale) * 0.5).clamp(0.0, _maxZoomOutMarginFraction);
    final (normLeft, normRight) = _normalizedViewportBounds(
      scale: scale,
      marginOut: marginOut,
      translation: tx,
      scaledSpan: viewportWidth * scale,
      viewportSpan: viewportWidth,
    );
    final (normTop, normBottom) = _normalizedViewportBounds(
      scale: scale,
      marginOut: marginOut,
      translation: ty,
      scaledSpan: viewportHeight * scale,
      viewportSpan: viewportHeight,
    );
    return Rect.fromLTRB(normLeft, normTop, normRight, normBottom);
  }

  (double, double, double, double) _computeEdgeContactIntensities(
    double scale,
    bool isZoomedIn,
  ) {
    final tx = matrix.storage[12];
    final ty = matrix.storage[13];
    final minTx = -viewportWidth * (scale - 1.0);
    final minTy = -viewportHeight * (scale - 1.0);
    double contactIntensity(bool reached, double push) =>
        isZoomedIn && reached ? math.max(_minEdgeContactIntensity, push) : 0.0;
    return (
      contactIntensity(tx >= -_zoomedEdgeContactEpsilon, zoomLeftPush),
      contactIntensity(
        tx <= minTx + _zoomedEdgeContactEpsilon,
        zoomRightPush,
      ),
      contactIntensity(ty >= -_zoomedEdgeContactEpsilon, zoomTopPush),
      contactIntensity(
        ty <= minTy + _zoomedEdgeContactEpsilon,
        zoomBottomPush,
      ),
    );
  }

  List<Widget> _buildBoundaryHintLayers({
    required bool isLeftBoundary,
    required double boundaryAbs,
  }) {
    return <Widget>[
      IgnorePointer(
        child: RepaintBoundary(
          child: CustomPaint(
            key: isLeftBoundary
                ? rollBoundaryGlowLeftKey
                : rollBoundaryGlowRightKey,
            painter: RollBoundaryCrescentPainter(
              progress: boundaryAbs,
              isLeftEdge: isLeftBoundary,
              focalYRatio: (lastLocalFocalPointDy / viewportHeight)
                  .clamp(_minFocalYRatio, _maxFocalYRatio),
            ),
          ),
        ),
      ),
      IgnorePointer(
        child: DarkroomRollBoundaryPill(
          pillKey: rollBoundaryHintKey,
          isLeftEdge: isLeftBoundary,
          progress: boundaryAbs,
          previousBoundaryLabel: previousBoundaryLabel,
          nextBoundaryLabel: nextBoundaryLabel,
          currentItemIndex: currentItemIndex,
          totalItemCount: totalItemCount,
        ),
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final scale = matrix.getMaxScaleOnAxis();
    final isZoomedIn = scale >
        LayoutConstants.unscaledCropFactor + LayoutConstants.photoZoomDeadband;
    final isZoomed = (scale - LayoutConstants.unscaledCropFactor).abs() >
        LayoutConstants.photoZoomDeadband;

    final boundaryAbs = rollBoundaryProgress.abs();
    final showBoundaryHint =
        !isZoomed && boundaryAbs >= _boundaryHintTriggerProgress;
    final isLeftBoundary = rollBoundaryProgress > 0;

    final viewportRect = _computeNormalizedViewportRect(scale);
    final (leftContact, rightContact, topContact, bottomContact) =
        _computeEdgeContactIntensities(scale, isZoomedIn);
    final hasZoomBorderContact = leftContact > 0 ||
        rightContact > 0 ||
        topContact > 0 ||
        bottomContact > 0;

    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        if (showBoundaryHint)
          ..._buildBoundaryHintLayers(
            isLeftBoundary: isLeftBoundary,
            boundaryAbs: boundaryAbs,
          ),
        if (isZoomed && hasZoomBorderContact)
          IgnorePointer(
            child: RepaintBoundary(
              child: CustomPaint(
                key: zoomBorderRailsKey,
                painter: ZoomBorderRailsPainter(
                  leftIntensity: leftContact,
                  rightIntensity: rightContact,
                  topIntensity: topContact,
                  bottomIntensity: bottomContact,
                ),
              ),
            ),
          ),
        if (isZoomed)
          Positioned(
            top: MediaQuery.paddingOf(context).top + LayoutConstants.space10,
            right:
                MediaQuery.paddingOf(context).right + LayoutConstants.space10,
            child: DarkroomZoomHudPill(
              pillKey: zoomHudPillKey,
              scale: scale,
              viewportRect: viewportRect,
              leftContact: leftContact > _hudContactThreshold,
              rightContact: rightContact > _hudContactThreshold,
              topContact: topContact > _hudContactThreshold,
              bottomContact: bottomContact > _hudContactThreshold,
              onTapReset: onTapResetZoom,
            ),
          ),
      ],
    );
  }
}
