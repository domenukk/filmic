import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/utils/capture_orientation_geometry.dart'
    show normalizeDisplayRotationDegrees, resolveResidualHorizonTurns;
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/capture/orientation.dart'
    show CaptureOrientation, HorizonLevelMode;
import '../../rust/scopes.dart';
import 'viewfinder_canvas.dart';
part 'viewfinder_grid_horizon_painter.dart';

/// Stage-relative occlusion reported by floating side shutter/zoom docks so
/// viewfinder brightlines hide corners that fall behind overlapping chrome.
@immutable
final class ViewfinderSideOverlayOcclusion {
  const ViewfinderSideOverlayOcclusion({
    this.leftInset = 0.0,
    this.rightInset = 0.0,
    this.bandTop,
    this.bandBottom,
  });

  static const ViewfinderSideOverlayOcclusion none =
      ViewfinderSideOverlayOcclusion();

  final double leftInset;
  final double rightInset;
  final double? bandTop;
  final double? bandBottom;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is ViewfinderSideOverlayOcclusion &&
          other.leftInset == leftInset &&
          other.rightInset == rightInset &&
          other.bandTop == bandTop &&
          other.bandBottom == bandBottom;

  @override
  int get hashCode => Object.hash(leftInset, rightInset, bandTop, bandBottom);
}

/// Propagates [ViewfinderSideOverlayOcclusion] from side-dock layout containers
/// into `ViewfinderCanvas` without plumbing extra parameters through wrappers.
class ViewfinderSideOverlayOcclusionScope extends InheritedWidget {
  const ViewfinderSideOverlayOcclusionScope({
    super.key,
    required this.occlusion,
    required super.child,
  });

  final ViewfinderSideOverlayOcclusion occlusion;

  static ViewfinderSideOverlayOcclusion of(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<
            ViewfinderSideOverlayOcclusionScope
          >()
          ?.occlusion ??
      ViewfinderSideOverlayOcclusion.none;

  @override
  bool updateShouldNotify(ViewfinderSideOverlayOcclusionScope oldWidget) =>
      oldWidget.occlusion != occlusion;
}

/// Custom painter for viewfinder compositional grids, aspect framing guide lines,
/// brightlines, electronic horizon / plumb spirit level, and A/B split curtain guides.
class ViewfinderGridPainter extends CustomPainter {
  const ViewfinderGridPainter({
    required this.gridMode,
    required this.framingViewMode,
    required this.cropFactor,
    required this.focusDistanceM,
    required this.splitCompareEnabled,
    required this.splitCompareRatio,
    this.rangefinderPatch,
    this.showRangefinderBrightlines = false,
    this.showBottomCenterTick = true,
    this.showCoupledRangefinderPatch = true,
    this.showLevel = false,
    this.rollAngleDegrees = 0.0,
    this.horizonLevelMode = HorizonLevelMode.horizon,
    this.isHorizonLevel,
    this.isHorizonLevelSettled = false,
    this.plumbXNorm = 0.0,
    this.plumbYNorm = 0.0,
    this.baseOrientationTurns = 0.0,
    this.captureOrientation,
    this.displayRotationDegrees = 0,
    this.framingAspectRatio = FramingAspectRatio.openGate,
    this.desqueezeFactor = AnamorphicDesqueezeFactor.spherical1_0x,
    this.opticalAspectMaskInFullSensor = false,
    this.visibleBottomInset = 0.0,
    this.visibleLeftInset = 0.0,
    this.visibleRightInset = 0.0,
    this.visibleSideInsetTop,
    this.visibleSideInsetBottom,
    this.visibleSafeInsets = EdgeInsets.zero,
    this.paintHorizonOnly = false,
  });

  final ViewfinderGridMode gridMode;
  final FramingViewMode framingViewMode;
  final double cropFactor;
  final double focusDistanceM;
  final RangefinderPatchState? rangefinderPatch;
  final bool showRangefinderBrightlines;
  final bool showBottomCenterTick;
  final bool showCoupledRangefinderPatch;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final bool showLevel;
  final bool paintHorizonOnly;
  final double rollAngleDegrees;
  final HorizonLevelMode horizonLevelMode;
  final bool? isHorizonLevel;
  final bool isHorizonLevelSettled;
  final double plumbXNorm;
  final double plumbYNorm;
  final double baseOrientationTurns;
  final CaptureOrientation? captureOrientation;
  final int displayRotationDegrees;
  final FramingAspectRatio framingAspectRatio;
  final AnamorphicDesqueezeFactor desqueezeFactor;
  final bool opticalAspectMaskInFullSensor;
  final double visibleBottomInset;
  final double visibleLeftInset;
  final double visibleRightInset;
  final double? visibleSideInsetTop;
  final double? visibleSideInsetBottom;
  final EdgeInsets visibleSafeInsets;

  bool _sideBracketVerticallyOccluded(
    Rect rect,
    double arm, {
    required bool includeBottom,
  }) {
    final bandTop = visibleSideInsetTop;
    final bandBottom = visibleSideInsetBottom;
    if (bandTop == null || bandBottom == null) {
      return true;
    }
    final topOverlaps = rect.top + arm >= bandTop && rect.top <= bandBottom;
    final bottomOverlaps =
        includeBottom &&
        rect.bottom >= bandTop &&
        rect.bottom - arm <= bandBottom;
    return topOverlaps || bottomOverlaps;
  }

  /// Whether the live full-sensor darkened optical crop mask is active.
  bool get drawsOpticalCropMask =>
      opticalAspectMaskInFullSensor && _hasActiveFramingMask();

  /// Whether an active live electronic horizon or 2D plumb level is rendered.
  bool get drawsActiveHorizonOrPlumb =>
      showLevel &&
      (horizonLevelMode == HorizonLevelMode.horizon ||
          horizonLevelMode == HorizonLevelMode.dutchAngle ||
          horizonLevelMode == HorizonLevelMode.plumb);

  static const double _gridOverlayAlpha = 0.20;
  static const double _gridStrokeWidth = 0.8;
  static const List<double> _ruleOfThirdsFractions = <double>[
    1.0 / 3.0,
    2.0 / 3.0,
  ];
  static const List<double> _goldenRatioFractions = <double>[0.382, 0.618];
  static const double _crosshairHalfWidth = 24.0;
  static const double _crosshairHalfHeight = 16.0;
  static const double _splitDividerAlpha = 0.85;
  static const double _splitDividerShadowAlpha = 0.75;
  static const double _splitDividerStrokeWidth = 1.2;
  static const double _splitDividerShadowStrokeWidth = 2.6;
  static const double _splitHandleWidth = 28.0;
  static const double _splitHandleHeight = 20.0;
  static const double _splitHandleRadius = 10.0;
  static const double _splitHandleBgAlpha = 0.88;
  static const double _splitHandleBorderAlpha = 0.78;
  static const double _splitHandleChevronSpreadDx = 5.5;
  static const double _splitHandleChevronTipDx = 8.5;
  static const double _splitHandleChevronHalfDy = 3.2;
  static const double _splitHandleCenterBarHalfDy = 4.2;
  static const double _insetGateDetectionEpsilon = 1.5;
  static const double _minFrameScale = 0.1;
  static const double _croppedFrameScaleThreshold = 0.999;
  static const double _minBrightlineArmMultiplier = 2.5;
  static const double _restPatchCornerAlpha = 0.18;
  static const double _restPatchCornerStrokeWidth = 0.9;
  static const double _restPatchCornerLength = 5.0;
  static const double _activePatchFillAlpha = 0.10;
  static const double _activePatchBorderAlpha = 0.68;
  static const double _activePatchCornerRadius = 2.0;
  static const double _patchBarAlpha = 0.88;
  static const double _patchBarStrokeWidth = 1.4;
  static const double _patchBarInset = 4.0;
  static const double _patchCenterRuleAlpha = 0.35;
  static const double _patchCenterRuleStrokeWidth = 0.7;
  static const double _maxGhostShiftPx = 14.0;
  static const double _levelThresholdDegrees = 0.6;
  static const double _plumbFallbackThresholdNorm = 0.025;
  static const double _horizonRefOuterHalfSpan = 64.0;
  static const double _horizonRefInnerHalfSpan = 54.0;
  static const double _horizonLevelStrokeWidth = 1.4;
  static const double _horizonWingOuterHalfSpan = 50.0;
  static const double _horizonWingInnerHalfSpan = 18.0;
  static const double _horizonInnerTickAlpha = 0.65;
  static const double _horizonInnerTickStrokeWidth = 0.9;
  static const double _horizonInnerTickHalfLen = 3.5;
  static const double _degreesToRadians = math.pi / 180.0;

  static final Paint _gridPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: _gridOverlayAlpha,
    )
    ..strokeWidth = _gridStrokeWidth;
  static final Paint _opticalCropMaskPaint = Paint()
    ..color = Colors.black.withValues(
      alpha: LayoutConstants.opticalCropMaskAlpha,
    );
  static final Path _maskPath = Path();
  static final Map<FramingAspectRatio, TextPainter> _framingLabelPainters =
      <FramingAspectRatio, TextPainter>{};

  static TextPainter _cachedFramingLabelPainter(FramingAspectRatio ratio) =>
      _framingLabelPainters.putIfAbsent(
        ratio,
        () => TextPainter(
          text: TextSpan(
            text: ratio.shortLabel,
            style: TextStyle(
              fontFamily: FilmRebateConstants.imprintFontFamily,
              fontSize: LayoutConstants.framingGuideLabelFontSize,
              fontWeight: FontWeight.w700,
              letterSpacing: LayoutConstants.framingGuideLabelLetterSpacing,
              color: FilmicColors.silverHalidePrimary.withValues(
                alpha: LayoutConstants.framingGuideLabelAlpha,
              ),
            ),
          ),
          textDirection: TextDirection.ltr,
        )..layout(),
      );

  static Paint _strokePaint(
    Color color,
    double alpha,
    double width, [
    StrokeCap cap = StrokeCap.butt,
  ]) => Paint()
    ..color = color.withValues(alpha: alpha)
    ..strokeWidth = width
    ..style = PaintingStyle.stroke
    ..strokeCap = cap;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    if (paintHorizonOnly) {
      if (drawsActiveHorizonOrPlumb) {
        switch (horizonLevelMode) {
          case HorizonLevelMode.horizon:
          case HorizonLevelMode.dutchAngle:
            _paintElectronicHorizon(canvas, size);
          case HorizonLevelMode.plumb:
            _paintPlumbSpiritLevel(canvas, size);
          case HorizonLevelMode.unavailable:
            break;
        }
      }
      return;
    }
    _paintFramingGuides(canvas, size);
    final gridRect = _activeGridRect(size);
    final clipToFramingGate = _hasActiveFramingMask();
    if (clipToFramingGate && gridMode != ViewfinderGridMode.none) {
      canvas.save();
      canvas.clipRect(gridRect);
    }

    switch (gridMode) {
      case ViewfinderGridMode.ruleOfThirds:
        _paintFractionGrid(
          canvas,
          gridRect,
          _ruleOfThirdsFractions,
          _gridPaint,
        );
      case ViewfinderGridMode.goldenRatio:
        _paintFractionGrid(canvas, gridRect, _goldenRatioFractions, _gridPaint);
      case ViewfinderGridMode.crosshairLevel:
        if (!drawsActiveHorizonOrPlumb) {
          final cx = gridRect.center.dx;
          final cy = gridRect.center.dy;
          canvas.drawLine(
            Offset(cx - _crosshairHalfWidth, cy),
            Offset(cx + _crosshairHalfWidth, cy),
            _gridPaint,
          );
          canvas.drawLine(
            Offset(cx, cy - _crosshairHalfHeight),
            Offset(cx, cy + _crosshairHalfHeight),
            _gridPaint,
          );
        }
      case ViewfinderGridMode.none:
        break;
    }

    if (clipToFramingGate && gridMode != ViewfinderGridMode.none) {
      canvas.restore();
    }

    if (showRangefinderBrightlines) {
      _paintRangefinderBrightlines(canvas, size);
      if (showCoupledRangefinderPatch) {
        _paintCoupledRangefinderPatch(canvas, size);
      }
    }
    if (drawsActiveHorizonOrPlumb) {
      switch (horizonLevelMode) {
        case HorizonLevelMode.horizon:
        case HorizonLevelMode.dutchAngle:
          _paintElectronicHorizon(canvas, size);
        case HorizonLevelMode.plumb:
          _paintPlumbSpiritLevel(canvas, size);
        case HorizonLevelMode.unavailable:
          break;
      }
    }
    if (splitCompareEnabled) {
      _paintSplitCompareDividerAndHandle(canvas, size);
    }
  }

  void _paintSplitCompareDividerAndHandle(Canvas canvas, Size size) {
    final clampedRatio = splitCompareRatio.clamp(0.0, 1.0);
    if (clampedRatio <= LayoutConstants.splitCompareEdgeEpsilon ||
        clampedRatio >= 1.0 - LayoutConstants.splitCompareEdgeEpsilon) {
      return;
    }
    final splitX = size.width * clampedRatio;
    final bottomY = showBottomCenterTick
        ? size.height
        : (size.height -
                  LayoutConstants.minTouchTargetSize -
                  LayoutConstants.space4)
              .clamp(0.0, size.height);
    final shadowLinePaint = _strokePaint(
      FilmicColors.obsidianChassis,
      _splitDividerShadowAlpha,
      _splitDividerShadowStrokeWidth,
    );
    final linePaint = _strokePaint(
      FilmicColors.silverHalidePrimary,
      _splitDividerAlpha,
      _splitDividerStrokeWidth,
    );

    final showHandle =
        clampedRatio > LayoutConstants.splitCompareHandleMinRatio &&
        clampedRatio < LayoutConstants.splitCompareHandleMaxRatio &&
        bottomY >= _splitHandleHeight * 2.0;
    if (!showHandle) {
      canvas.drawLine(
        Offset(splitX, 0),
        Offset(splitX, bottomY),
        shadowLinePaint,
      );
      canvas.drawLine(Offset(splitX, 0), Offset(splitX, bottomY), linePaint);
      return;
    }

    final handleCy = bottomY * 0.5;
    final handleTop = handleCy - (_splitHandleHeight * 0.5);
    final handleBottom = handleCy + (_splitHandleHeight * 0.5);

    for (final (y0, y1) in <(double, double)>[
      (0.0, handleTop),
      (handleBottom, bottomY),
    ]) {
      canvas.drawLine(Offset(splitX, y0), Offset(splitX, y1), shadowLinePaint);
      canvas.drawLine(Offset(splitX, y0), Offset(splitX, y1), linePaint);
    }

    final handleRRect = RRect.fromRectAndRadius(
      Rect.fromCenter(
        center: Offset(splitX, handleCy),
        width: _splitHandleWidth,
        height: _splitHandleHeight,
      ),
      const Radius.circular(_splitHandleRadius),
    );
    canvas.drawRRect(
      handleRRect,
      Paint()
        ..color = FilmicColors.obsidianChassis.withValues(
          alpha: _splitHandleBgAlpha,
        )
        ..style = PaintingStyle.fill,
    );
    canvas.drawRRect(
      handleRRect,
      _strokePaint(
        FilmicColors.silverHalidePrimary,
        _splitHandleBorderAlpha,
        LayoutConstants.hairlineThickness,
      ),
    );

    final glyphPaint = _strokePaint(
      FilmicColors.silverHalidePrimary,
      _splitDividerAlpha,
      LayoutConstants.hairlineThickness,
      StrokeCap.round,
    )..strokeJoin = StrokeJoin.round;

    // Center `|` rule inside `‹|›` capsule handle.
    canvas.drawLine(
      Offset(splitX, handleCy - _splitHandleCenterBarHalfDy),
      Offset(splitX, handleCy + _splitHandleCenterBarHalfDy),
      glyphPaint,
    );
    // Left `‹` and right `›` chevrons.
    for (final sign in const <double>[-1.0, 1.0]) {
      final chevronPath = Path()
        ..moveTo(
          splitX + sign * _splitHandleChevronSpreadDx,
          handleCy - _splitHandleChevronHalfDy,
        )
        ..lineTo(splitX + sign * _splitHandleChevronTipDx, handleCy)
        ..lineTo(
          splitX + sign * _splitHandleChevronSpreadDx,
          handleCy + _splitHandleChevronHalfDy,
        );
      canvas.drawPath(chevronPath, glyphPaint);
    }
  }

  void _paintFractionGrid(
    Canvas canvas,
    Rect bounds,
    List<double> fractions,
    Paint gridPaint,
  ) {
    if (bounds.width <= 0.0 || bounds.height <= 0.0) {
      return;
    }
    for (final frac in fractions) {
      final x = bounds.left + bounds.width * frac;
      final y = bounds.top + bounds.height * frac;
      canvas.drawLine(
        Offset(x, bounds.top),
        Offset(x, bounds.bottom),
        gridPaint,
      );
      canvas.drawLine(
        Offset(bounds.left, y),
        Offset(bounds.right, y),
        gridPaint,
      );
    }
  }

  Rect _activeGridRect(Size size) {
    if (!_hasActiveFramingMask()) {
      return Offset.zero & size;
    }
    return framingGuideRect(size).intersect(Offset.zero & size);
  }

  static Rect _computeAspectGateRect({
    required Size size,
    required FramingAspectRatio framingAspectRatio,
    AnamorphicDesqueezeFactor desqueezeFactor =
        AnamorphicDesqueezeFactor.spherical1_0x,
    double baseOrientationTurns = 0.0,
  }) {
    final rawTarget = framingAspectRatio.targetAspect;
    if (size.width <= 0.0 ||
        size.height <= 0.0 ||
        framingAspectRatio == FramingAspectRatio.openGate ||
        rawTarget <= 0.0) {
      return Offset.zero & size;
    }
    final currentAspect = size.width / size.height;
    final targetAspect =
        ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
          constraints: BoxConstraints.tight(size),
          framingAspectRatio: framingAspectRatio,
          desqueezeFactor: desqueezeFactor,
          counterRotationTurns: baseOrientationTurns,
        );
    return Rect.fromCenter(
      center: size.center(Offset.zero),
      width: targetAspect > currentAspect
          ? size.width
          : size.height * targetAspect,
      height: targetAspect > currentAspect
          ? size.width / targetAspect
          : size.height,
    );
  }

  /// Computes the on-screen rectangle of the active framing window, mirroring
  /// Rust `display_crop_rect` across both [FramingViewMode.cropView] and
  /// [FramingViewMode.frameLines].
  static Rect computeFramingGuideRect({
    required Size size,
    required FramingAspectRatio framingAspectRatio,
    FramingViewMode framingViewMode = FramingViewMode.cropView,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    AnamorphicDesqueezeFactor desqueezeFactor =
        AnamorphicDesqueezeFactor.spherical1_0x,
    double baseOrientationTurns = 0.0,
  }) {
    final sensorRect = _computeAspectGateRect(
      size: size,
      framingAspectRatio: framingAspectRatio,
      desqueezeFactor: desqueezeFactor,
      baseOrientationTurns: baseOrientationTurns,
    );
    if (framingViewMode != FramingViewMode.frameLines) {
      return sensorRect;
    }
    final clampedCrop = cropFactor.clamp(
      LayoutConstants.unscaledCropFactor,
      LayoutConstants.maxViewfinderCropScale,
    );
    final frameScale = (1.0 / clampedCrop).clamp(_minFrameScale, 1.0);
    return Rect.fromCenter(
      center: sensorRect.center,
      width: sensorRect.width * frameScale,
      height: sensorRect.height * frameScale,
    );
  }

  Rect _aspectGateRect(Size size) => _computeAspectGateRect(
    size: size,
    framingAspectRatio: framingAspectRatio,
    desqueezeFactor: desqueezeFactor,
    baseOrientationTurns: baseOrientationTurns,
  );

  /// Returns the on-screen rectangle of the active framing window, mirroring
  /// Rust `display_crop_rect` across both [FramingViewMode.cropView] and
  /// [FramingViewMode.frameLines].
  Rect framingGuideRect(Size size) => computeFramingGuideRect(
    size: size,
    framingAspectRatio: framingAspectRatio,
    framingViewMode: framingViewMode,
    cropFactor: cropFactor,
    desqueezeFactor: desqueezeFactor,
    baseOrientationTurns: baseOrientationTurns,
  );

  bool _hasActiveFramingMask() =>
      framingAspectRatio != FramingAspectRatio.openGate &&
      framingAspectRatio.targetAspect > 0.0 &&
      (opticalAspectMaskInFullSensor ||
          !(framingAspectRatio == FramingAspectRatio.ratio1x1 &&
              framingViewMode == FramingViewMode.cropView));

  bool _isInsetInsideViewport(Size size, Rect gateRect) =>
      (size.width - gateRect.width) > _insetGateDetectionEpsilon ||
      (size.height - gateRect.height) > _insetGateDetectionEpsilon;

  void _paintFramingGuides(Canvas canvas, Size size) {
    if (!_hasActiveFramingMask()) {
      return;
    }
    final activeRect = framingGuideRect(size).intersect(Offset.zero & size);
    if (activeRect.width <= 0.0 || activeRect.height <= 0.0) {
      return;
    }
    if (opticalAspectMaskInFullSensor) {
      _maskPath
        ..reset()
        ..fillType = PathFillType.evenOdd
        ..addRect(Offset.zero & size)
        ..addRect(activeRect);
      canvas.drawPath(_maskPath, _opticalCropMaskPaint);
      canvas.drawRect(
        activeRect,
        _strokePaint(
          FilmicColors.silverHalidePrimary,
          LayoutConstants.framingGuideBorderAlpha,
          LayoutConstants.framingGuideBorderWidth,
        ),
      );
      _paintOpticalGateBrightlines(canvas, size, activeRect);
      _cachedFramingLabelPainter(framingAspectRatio).paint(
        canvas,
        activeRect.topLeft + LayoutConstants.framingGuideLabelInset,
      );
      return;
    }
    final brightlinesOwnBorder =
        showRangefinderBrightlines &&
        framingViewMode == FramingViewMode.frameLines;
    if (!brightlinesOwnBorder) {
      canvas.drawRect(
        activeRect,
        _strokePaint(
          FilmicColors.silverHalidePrimary,
          LayoutConstants.framingGuideBorderAlpha,
          LayoutConstants.framingGuideBorderWidth,
        ),
      );
      if (!showRangefinderBrightlines) {
        _drawRectCornerTicks(
          canvas,
          activeRect,
          LayoutConstants.framingGuideTickLength,
          _strokePaint(
            FilmicColors.silverHalidePrimary,
            LayoutConstants.framingGuideTickAlpha,
            LayoutConstants.framingGuideTickWidth,
            StrokeCap.square,
          ),
        );
      }
    }

    _cachedFramingLabelPainter(framingAspectRatio).paint(
      canvas,
      activeRect.topLeft + LayoutConstants.framingGuideLabelInset,
    );
  }

  void _paintOpticalGateBrightlines(Canvas canvas, Size size, Rect activeRect) {
    final minDimension = math.min(activeRect.width, activeRect.height);
    final bracketLen = math.min(
      LayoutConstants.rangefinderCornerBracketLength,
      minDimension * LayoutConstants.opticalCropCornerMaxFraction,
    );
    if (bracketLen <= 0.0) {
      return;
    }
    const edgeInset = LayoutConstants.fineHairlineThickness;
    final left = activeRect.left <= edgeInset
        ? activeRect.left + edgeInset
        : activeRect.left;
    final top = activeRect.top <= edgeInset
        ? activeRect.top + edgeInset
        : activeRect.top;
    final right = activeRect.right >= size.width - edgeInset
        ? activeRect.right - edgeInset
        : activeRect.right;
    final bottom = activeRect.bottom >= size.height - edgeInset
        ? activeRect.bottom - edgeInset
        : activeRect.bottom;
    if (right - left < bracketLen * _minBrightlineArmMultiplier ||
        bottom - top < bracketLen * 2.0) {
      return;
    }
    final clampedBottomInset = visibleBottomInset.clamp(0.0, size.height);
    final visibleBottom = size.height - clampedBottomInset;
    final bottomOccludedByDeck =
        clampedBottomInset > LayoutConstants.floatComparisonEpsilon &&
        activeRect.bottom > visibleBottom - LayoutConstants.space4;
    final clampedLeftInset = visibleLeftInset.clamp(0.0, size.width);
    final clampedRightInset = visibleRightInset.clamp(0.0, size.width);
    final sideBandOverlaps = _sideBracketVerticallyOccluded(
      activeRect,
      bracketLen,
      includeBottom: !bottomOccludedByDeck,
    );
    final leftOccludedByDock =
        sideBandOverlaps &&
        clampedLeftInset > LayoutConstants.floatComparisonEpsilon &&
        activeRect.left < clampedLeftInset + LayoutConstants.space4;
    final rightOccludedByDock =
        sideBandOverlaps &&
        clampedRightInset > LayoutConstants.floatComparisonEpsilon &&
        activeRect.right >
            size.width - clampedRightInset - LayoutConstants.space4;
    final paint = _strokePaint(
      FilmicColors.silverHalidePrimary,
      RangefinderFramelinesConstants.croppedBrightlineAlpha,
      LayoutConstants.framingGuideTickWidth,
      StrokeCap.square,
    );

    if (!leftOccludedByDock) {
      canvas.drawLine(Offset(left, top), Offset(left + bracketLen, top), paint);
      canvas.drawLine(Offset(left, top), Offset(left, top + bracketLen), paint);
    }
    if (!rightOccludedByDock) {
      canvas.drawLine(
        Offset(right - bracketLen, top),
        Offset(right, top),
        paint,
      );
      canvas.drawLine(
        Offset(right, top),
        Offset(right, top + bracketLen),
        paint,
      );
    }

    final cx = activeRect.center.dx;
    const halfTick = RangefinderFramelinesConstants.centerIndexTickHalfLength;
    const tickDepth = RangefinderFramelinesConstants.centerIndexTickDepth;
    canvas.drawLine(
      Offset(cx - halfTick, top),
      Offset(cx + halfTick, top),
      paint,
    );
    canvas.drawLine(Offset(cx, top), Offset(cx, top + tickDepth), paint);

    if (!bottomOccludedByDeck) {
      if (!leftOccludedByDock) {
        canvas.drawLine(
          Offset(left, bottom - bracketLen),
          Offset(left, bottom),
          paint,
        );
        canvas.drawLine(
          Offset(left, bottom),
          Offset(left + bracketLen, bottom),
          paint,
        );
      }
      if (!rightOccludedByDock) {
        canvas.drawLine(
          Offset(right - bracketLen, bottom),
          Offset(right, bottom),
          paint,
        );
        canvas.drawLine(
          Offset(right, bottom - bracketLen),
          Offset(right, bottom),
          paint,
        );
      }
      final clearOfBottomChrome =
          activeRect.bottom <=
          visibleBottom - LayoutConstants.hudBottomSafeInset;
      if (showBottomCenterTick || clearOfBottomChrome) {
        canvas.drawLine(
          Offset(cx - halfTick, bottom),
          Offset(cx + halfTick, bottom),
          paint,
        );
        canvas.drawLine(
          Offset(cx, bottom),
          Offset(cx, bottom - tickDepth),
          paint,
        );
      }
    }
  }

  void _drawRectCornerTicks(
    Canvas canvas,
    Rect rect,
    double tickLen,
    Paint paint,
  ) {
    for (final (corner, direction) in <(Offset, Offset)>[
      (rect.topLeft, const Offset(1.0, 1.0)),
      (rect.topRight, const Offset(-1.0, 1.0)),
      (rect.bottomLeft, const Offset(1.0, -1.0)),
      (rect.bottomRight, const Offset(-1.0, -1.0)),
    ]) {
      canvas.drawLine(
        corner,
        corner + Offset(direction.dx * tickLen, 0.0),
        paint,
      );
      canvas.drawLine(
        corner,
        corner + Offset(0.0, direction.dy * tickLen),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant ViewfinderGridPainter oldDelegate) =>
      oldDelegate.gridMode != gridMode ||
      oldDelegate.framingViewMode != framingViewMode ||
      oldDelegate.cropFactor != cropFactor ||
      oldDelegate.focusDistanceM != focusDistanceM ||
      oldDelegate.rangefinderPatch != rangefinderPatch ||
      oldDelegate.showRangefinderBrightlines != showRangefinderBrightlines ||
      oldDelegate.showBottomCenterTick != showBottomCenterTick ||
      oldDelegate.showCoupledRangefinderPatch != showCoupledRangefinderPatch ||
      oldDelegate.splitCompareEnabled != splitCompareEnabled ||
      oldDelegate.splitCompareRatio != splitCompareRatio ||
      oldDelegate.showLevel != showLevel ||
      oldDelegate.paintHorizonOnly != paintHorizonOnly ||
      oldDelegate.rollAngleDegrees != rollAngleDegrees ||
      oldDelegate.horizonLevelMode != horizonLevelMode ||
      oldDelegate.isHorizonLevel != isHorizonLevel ||
      oldDelegate.isHorizonLevelSettled != isHorizonLevelSettled ||
      oldDelegate.plumbXNorm != plumbXNorm ||
      oldDelegate.plumbYNorm != plumbYNorm ||
      oldDelegate.baseOrientationTurns != baseOrientationTurns ||
      oldDelegate.captureOrientation != captureOrientation ||
      oldDelegate.displayRotationDegrees != displayRotationDegrees ||
      oldDelegate.framingAspectRatio != framingAspectRatio ||
      oldDelegate.desqueezeFactor != desqueezeFactor ||
      oldDelegate.opticalAspectMaskInFullSensor !=
          opticalAspectMaskInFullSensor ||
      oldDelegate.visibleBottomInset != visibleBottomInset ||
      oldDelegate.visibleLeftInset != visibleLeftInset ||
      oldDelegate.visibleRightInset != visibleRightInset ||
      oldDelegate.visibleSideInsetTop != visibleSideInsetTop ||
      oldDelegate.visibleSideInsetBottom != visibleSideInsetBottom ||
      oldDelegate.visibleSafeInsets != visibleSafeInsets;
}
