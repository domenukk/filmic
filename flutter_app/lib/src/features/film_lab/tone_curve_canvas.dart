import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/optical_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../services/haptic_service.dart';
import 'film_lab_interactive_edit_scope.dart';

export '../../core/widgets/filmic_edge_fade_mask.dart'
    show FilmicDialRowPadding;

/// Common padding for curve tactile dial rows.
typedef CurveDialPadding = FilmicDialRowPadding;

/// Interactive zones on [ToneCurveCanvasCard] for direct finger/mouse shaping.
enum ToneCurveDragZone {
  shadows(anchorX: 0.25),
  midtones(anchorX: 0.50),
  highlights(anchorX: 0.75);

  const ToneCurveDragZone({required this.anchorX});

  final double anchorX;
}

/// Active curve channel selected for direct manipulation on [ToneCurveCanvasCard].
enum ToneCurveEditTarget {
  master,
  red,
  green,
  blue;

  Color get handleAccent => switch (this) {
    ToneCurveEditTarget.master => FilmicColors.silverHalidePrimary,
    ToneCurveEditTarget.red => FilmicColors.scopeRedChannel,
    ToneCurveEditTarget.green => FilmicColors.scopeGreenChannel,
    ToneCurveEditTarget.blue => FilmicColors.scopeBlueChannel,
  };
}

/// Interactive tone curve canvas rendering the exact 64-point Rust/WGSL
/// transfer curves (`masterLuma`, `red`, `green`, `blue`) with direct touch and
/// mouse dragging for shadow toe, midtone gamma/pivot, and highlight shoulder,
/// plus double-tap reset to the active stock's defaults.
class ToneCurveCanvasCard extends StatefulWidget {
  const ToneCurveCanvasCard({
    super.key,
    required this.curveSamples,
    required this.midpointPivot,
    required this.toner,
    this.recipe,
    this.baselineRecipe,
    this.onUpdateRecipe,
    this.editTarget = ToneCurveEditTarget.master,
  });

  static const Key interactiveCanvasKey =
      FilmicFilmLabKeys.toneCurveInteractiveCanvas;

  final ToneCurveSamples curveSamples;
  final double midpointPivot;
  final ChemicalTonerType toner;
  final FilmRecipe? recipe;
  final FilmRecipe? baselineRecipe;
  final ValueChanged<FilmRecipe>? onUpdateRecipe;
  final ToneCurveEditTarget editTarget;

  @override
  State<ToneCurveCanvasCard> createState() => _ToneCurveCanvasCardState();
}

class _ToneCurveCanvasCardState extends State<ToneCurveCanvasCard> {
  static const double _shadowSplitX = 0.375;
  static const double _highlightSplitX = 0.625;
  static const double _channelSplitX = 0.50;
  static const double _shadowDragSensitivity = 2.2;
  static const double _gammaDragSensitivity = 1.6;
  static const double _pivotDragSensitivity = 0.75;
  static const double _highlightDragSensitivity = 1.8;
  static const double _channelDragSensitivity = 2.2;
  static const double _minShadowLift = -1.0;
  static const double _maxShadowLift = 1.0;
  static const double _minGamma = 0.5;
  static const double _maxGamma = 2.0;
  static const double _defaultGamma = 1.0;
  static const double _minPivot = 0.12;
  static const double _maxPivot = 0.88;
  static const double _defaultPivot = 0.5;
  static const double _defaultHighlightRolloff = 0.15;
  static const double _minChannelOffset = -1.0;
  static const double _maxChannelOffset = 1.0;
  static const String _canvasSemanticsLabel =
      'Tone Curve — drag shadows, midtones, or highlights, double-tap to reset';

  ToneCurveDragZone? _activeZone;
  Offset? _lastLocalPosition;

  bool get _isInteractive =>
      widget.recipe != null && widget.onUpdateRecipe != null;

  ToneCurveDragZone _pickZone(double normalizedX) {
    if (widget.editTarget != ToneCurveEditTarget.master) {
      return normalizedX < _channelSplitX
          ? ToneCurveDragZone.shadows
          : ToneCurveDragZone.highlights;
    }
    if (normalizedX < _shadowSplitX) {
      return ToneCurveDragZone.shadows;
    }
    if (normalizedX > _highlightSplitX) {
      return ToneCurveDragZone.highlights;
    }
    return ToneCurveDragZone.midtones;
  }

  void _beginDrag(Offset localPosition, Size size) {
    if (!_isInteractive || size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final nx = (localPosition.dx / size.width).clamp(0.0, 1.0);
    final wasIdle = _activeZone == null;
    setState(() {
      _activeZone = _pickZone(nx);
      _lastLocalPosition = localPosition;
    });
    if (wasIdle) {
      FilmLabInteractiveEditTracker.begin(FilmLabInteractiveEditKind.toneCurve);
    }
    unawaited(FilmicHapticService.instance.triggerDetent());
  }

  void _updateDrag(Offset localPosition, Size size) {
    final recipe = widget.recipe;
    final onUpdate = widget.onUpdateRecipe;
    final zone = _activeZone;
    final prev = _lastLocalPosition;
    if (recipe == null ||
        onUpdate == null ||
        zone == null ||
        prev == null ||
        size.width <= 0.0 ||
        size.height <= 0.0) {
      return;
    }
    final delta = localPosition - prev;
    _lastLocalPosition = localPosition;
    // Screen Y grows downward; curve output grows upward.
    final dyUp = -delta.dy / size.height;
    final dxRight = delta.dx / size.width;
    if (dyUp == 0.0 && dxRight == 0.0) {
      return;
    }

    final updated = switch (widget.editTarget) {
      ToneCurveEditTarget.master => _applyMasterDrag(
        recipe,
        zone,
        dxRight,
        dyUp,
      ),
      ToneCurveEditTarget.red =>
        zone == ToneCurveDragZone.shadows
            ? recipe.copyWith(
                curvesToeR: (recipe.curvesToeR + dyUp * _channelDragSensitivity)
                    .clamp(_minChannelOffset, _maxChannelOffset),
              )
            : recipe.copyWith(
                curvesShoulderR:
                    (recipe.curvesShoulderR + dyUp * _channelDragSensitivity)
                        .clamp(_minChannelOffset, _maxChannelOffset),
              ),
      ToneCurveEditTarget.green =>
        zone == ToneCurveDragZone.shadows
            ? recipe.copyWith(
                curvesToeG: (recipe.curvesToeG + dyUp * _channelDragSensitivity)
                    .clamp(_minChannelOffset, _maxChannelOffset),
              )
            : recipe.copyWith(
                curvesShoulderG:
                    (recipe.curvesShoulderG + dyUp * _channelDragSensitivity)
                        .clamp(_minChannelOffset, _maxChannelOffset),
              ),
      ToneCurveEditTarget.blue =>
        zone == ToneCurveDragZone.shadows
            ? recipe.copyWith(
                curvesToeB: (recipe.curvesToeB + dyUp * _channelDragSensitivity)
                    .clamp(_minChannelOffset, _maxChannelOffset),
              )
            : recipe.copyWith(
                curvesShoulderB:
                    (recipe.curvesShoulderB + dyUp * _channelDragSensitivity)
                        .clamp(_minChannelOffset, _maxChannelOffset),
              ),
    };
    if (updated != recipe) {
      onUpdate(updated);
    }
  }

  FilmRecipe _applyMasterDrag(
    FilmRecipe recipe,
    ToneCurveDragZone zone,
    double dxRight,
    double dyUp,
  ) {
    return switch (zone) {
      ToneCurveDragZone.shadows => recipe.copyWith(
        shadowLift: (recipe.shadowLift + dyUp * _shadowDragSensitivity).clamp(
          _minShadowLift,
          _maxShadowLift,
        ),
      ),
      ToneCurveDragZone.midtones => recipe.copyWith(
        // In apply_hd_zone_curve_scalar, lower hdGamma lifts midtones upward.
        hdGamma: (recipe.hdGamma - dyUp * _gammaDragSensitivity).clamp(
          _minGamma,
          _maxGamma,
        ),
        curvesMidpoint:
            (recipe.curvesMidpoint + dxRight * _pivotDragSensitivity).clamp(
              _minPivot,
              _maxPivot,
            ),
      ),
      ToneCurveDragZone.highlights =>
        dyUp >= 0.0 && recipe.hdShoulder > 0.0
            ? recipe.copyWith(
                hdShoulder:
                    (recipe.hdShoulder - dyUp * _highlightDragSensitivity)
                        .clamp(0.0, 1.0),
              )
            : (dyUp < 0.0 && recipe.highlightRolloff <= 0.001
                  ? recipe.copyWith(
                      hdShoulder:
                          (recipe.hdShoulder +
                                  (-dyUp) * _highlightDragSensitivity)
                              .clamp(0.0, 1.0),
                    )
                  : recipe.copyWith(
                      highlightRolloff:
                          (recipe.highlightRolloff +
                                  dyUp * _highlightDragSensitivity)
                              .clamp(0.0, 1.0),
                    )),
    };
  }

  void _endScrub() {
    _lastLocalPosition = null;
    if (_activeZone != null) {
      setState(() => _activeZone = null);
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.toneCurve);
    }
  }

  void _handleDoubleTap() {
    final recipe = widget.recipe;
    final onUpdate = widget.onUpdateRecipe;
    if (recipe == null || onUpdate == null) {
      return;
    }
    final base = widget.baselineRecipe;
    final reset = switch (widget.editTarget) {
      ToneCurveEditTarget.master => recipe.copyWith(
        shadowLift: base?.shadowLift ?? 0.0,
        highlightRolloff: base?.highlightRolloff ?? _defaultHighlightRolloff,
        hdGamma: base?.hdGamma ?? _defaultGamma,
        hdToe: base?.hdToe ?? 0.0,
        hdShoulder: base?.hdShoulder ?? 0.0,
        curvesMidpoint: base?.curvesMidpoint ?? _defaultPivot,
      ),
      ToneCurveEditTarget.red => recipe.copyWith(
        curvesToeR: base?.curvesToeR ?? 0.0,
        curvesShoulderR: base?.curvesShoulderR ?? 0.0,
      ),
      ToneCurveEditTarget.green => recipe.copyWith(
        curvesToeG: base?.curvesToeG ?? 0.0,
        curvesShoulderG: base?.curvesShoulderG ?? 0.0,
      ),
      ToneCurveEditTarget.blue => recipe.copyWith(
        curvesToeB: base?.curvesToeB ?? 0.0,
        curvesShoulderB: base?.curvesShoulderB ?? 0.0,
      ),
    };
    if (reset != recipe) {
      unawaited(FilmicHapticService.instance.triggerDetent());
      onUpdate(reset);
    }
  }

  @override
  void dispose() {
    if (_activeZone != null) {
      _activeZone = null;
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.toneCurve);
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final isCompactPhone =
        MediaQuery.sizeOf(context).shortestSide <
        LayoutConstants.tabletViewportBreakpoint;
    final curveHeight = isCompactPhone
        ? LayoutConstants.filmLabCompactToneCurveHeight
        : LayoutConstants.toneCurveCanvasSize;
    return Padding(
      padding: EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: isCompactPhone
            ? LayoutConstants.space2
            : LayoutConstants.space6,
      ),
      child: SizedBox(
        height: curveHeight,
        child: LayoutBuilder(
          builder: (context, constraints) {
            final canvasSize = Size(
              constraints.maxWidth,
              constraints.maxHeight,
            );
            final painted = RepaintBoundary(
              child: CustomPaint(
                painter: ToneCurveGraphPainter(
                  samples: widget.curveSamples,
                  midpointPivot: widget.midpointPivot,
                  toner: widget.toner,
                  editTarget: widget.editTarget,
                  activeZone: _activeZone,
                  showControlHandles: _isInteractive,
                ),
                child: const SizedBox.expand(),
              ),
            );
            if (!_isInteractive) {
              return painted;
            }
            return Semantics(
              key: ToneCurveCanvasCard.interactiveCanvasKey,
              label: _canvasSemanticsLabel,
              slider: true,
              child: MouseRegion(
                cursor: _activeZone != null
                    ? SystemMouseCursors.grabbing
                    : SystemMouseCursors.grab,
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  dragStartBehavior: DragStartBehavior.down,
                  onDoubleTap: _handleDoubleTap,
                  onVerticalDragStart: (d) =>
                      _beginDrag(d.localPosition, canvasSize),
                  onVerticalDragUpdate: (d) =>
                      _updateDrag(d.localPosition, canvasSize),
                  onVerticalDragEnd: (_) => _endScrub(),
                  onVerticalDragCancel: _endScrub,
                  onHorizontalDragStart: (d) =>
                      _beginDrag(d.localPosition, canvasSize),
                  onHorizontalDragUpdate: (d) =>
                      _updateDrag(d.localPosition, canvasSize),
                  onHorizontalDragEnd: (_) => _endScrub(),
                  onHorizontalDragCancel: _endScrub,
                  child: painted,
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}

/// CustomPainter for the 64-point Rust tone curve response (`masterLuma`,
/// `red`, `green`, `blue`) with subtle quarter-zone guides and interactive
/// shadow, midtone, and highlight control handles.
class ToneCurveGraphPainter extends CustomPainter {
  const ToneCurveGraphPainter({
    required this.samples,
    required this.midpointPivot,
    this.toner = ChemicalTonerType.none,
    this.editTarget = ToneCurveEditTarget.master,
    this.activeZone,
    this.showControlHandles = false,
  });

  static const double _handleIdleRadius = 3.6;
  static const double _handleActiveRadius = 5.2;
  static const double _handleRingStroke = 1.5;
  static const double _inactiveChannelAlpha = 0.45;
  static const double _activeChannelBoostStroke = 2.0;
  static const double _canvasEdgePadding = 5.0;

  final ToneCurveSamples samples;
  final double midpointPivot;
  final ChemicalTonerType toner;
  final ToneCurveEditTarget editTarget;
  final ToneCurveDragZone? activeZone;
  final bool showControlHandles;

  static final Paint _bgPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
    );
  static final Paint _gridPaint = Paint()
    ..color = FilmicColors.scopeGraticuleLine
    ..strokeWidth = LayoutConstants.toneCurveGridStroke;
  static final Paint _identityDiagonalPaint = Paint()
    ..color = FilmicColors.engravingMuted.withValues(
      alpha: LayoutConstants.toneCurveIdentityDiagonalAlpha,
    )
    ..strokeWidth = LayoutConstants.toneCurveGridStroke;
  static final Paint _pivotPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(
      alpha: LayoutConstants.toneCurvePivotAlpha,
    )
    ..strokeWidth = LayoutConstants.toneCurveGridStroke;
  static final Paint _curveStrokePaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  static final Path _curvePath = Path();

  Rect _plotRect(Size size) {
    if (size.width <= 2 * _canvasEdgePadding ||
        size.height <= 2 * _canvasEdgePadding) {
      return Offset.zero & size;
    }
    return Rect.fromLTWH(
      _canvasEdgePadding,
      _canvasEdgePadding,
      size.width - 2 * _canvasEdgePadding,
      size.height - 2 * _canvasEdgePadding,
    );
  }

  @override
  void paint(Canvas canvas, Size size) {
    _drawBackgroundAndTints(canvas, size);
    final plot = _plotRect(size);
    _drawGraticulesAndPivots(canvas, plot);
    _drawAllChannelCurves(canvas, plot);
    if (showControlHandles) {
      _drawControlHandles(canvas, plot);
    }
  }

  void _drawBackgroundAndTints(Canvas canvas, Size size) {
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Offset.zero & size,
        const Radius.circular(LayoutConstants.radiusMedium),
      ),
      _bgPaint,
    );

    if (toner != ChemicalTonerType.none) {
      final tonerGlowPaint = Paint()
        ..shader = RadialGradient(
          center: Alignment.bottomCenter,
          radius: LayoutConstants.toneCurveTonerGlowRadius,
          colors: <Color>[
            toner.accentColor.withValues(
              alpha: LayoutConstants.toneCurveTonerGlowAlpha,
            ),
            toner.accentColor.withValues(alpha: 0.0),
          ],
        ).createShader(Offset.zero & size);
      canvas.drawRect(Offset.zero & size, tonerGlowPaint);
    }
  }

  void _drawGraticulesAndPivots(Canvas canvas, Rect plot) {
    for (final frac in LayoutConstants.toneCurveQuarterGridStops) {
      final x = plot.left + plot.width * frac;
      final y = plot.top + plot.height * frac;
      canvas
        ..drawLine(Offset(x, plot.top), Offset(x, plot.bottom), _gridPaint)
        ..drawLine(Offset(plot.left, y), Offset(plot.right, y), _gridPaint);
    }

    canvas.drawLine(
      Offset(plot.left, plot.bottom),
      Offset(plot.right, plot.top),
      _identityDiagonalPaint,
    );

    if ((midpointPivot - 0.5).abs() > LayoutConstants.floatComparisonEpsilon) {
      final pivotX = plot.left + midpointPivot.clamp(0.0, 1.0) * plot.width;
      canvas.drawLine(
        Offset(pivotX, plot.top),
        Offset(pivotX, plot.bottom),
        _pivotPaint,
      );
    }
  }

  List<double> _activeSeries() => switch (editTarget) {
    ToneCurveEditTarget.master => samples.masterLuma,
    ToneCurveEditTarget.red => samples.red,
    ToneCurveEditTarget.green => samples.green,
    ToneCurveEditTarget.blue => samples.blue,
  };

  void _drawAllChannelCurves(Canvas canvas, Rect plot) {
    final masterColor = toner != ChemicalTonerType.none
        ? toner.accentColor
        : FilmicColors.scopeLumaSilver;
    final channelSpecs = <(ToneCurveEditTarget, List<double>, Color, double)>[
      (
        ToneCurveEditTarget.red,
        samples.red,
        FilmicColors.scopeRedChannel,
        LayoutConstants.toneCurveChannelStroke,
      ),
      (
        ToneCurveEditTarget.green,
        samples.green,
        FilmicColors.scopeGreenChannel,
        LayoutConstants.toneCurveChannelStroke,
      ),
      (
        ToneCurveEditTarget.blue,
        samples.blue,
        FilmicColors.scopeBlueChannel,
        LayoutConstants.toneCurveChannelStroke,
      ),
      (
        ToneCurveEditTarget.master,
        samples.masterLuma,
        masterColor,
        LayoutConstants.toneCurveMasterStroke,
      ),
    ];
    for (final (target, ys, color, strokeWidth) in channelSpecs) {
      if (target == editTarget) {
        continue;
      }
      _drawCurve(
        canvas,
        plot,
        samples.xAxis,
        ys,
        color.withValues(alpha: _inactiveChannelAlpha),
        strokeWidth,
      );
    }
    for (final (target, ys, color, strokeWidth) in channelSpecs) {
      if (target == editTarget) {
        _drawCurve(
          canvas,
          plot,
          samples.xAxis,
          ys,
          color,
          target == ToneCurveEditTarget.master
              ? strokeWidth
              : _activeChannelBoostStroke,
        );
      }
    }
  }

  void _drawCurve(
    Canvas canvas,
    Rect plot,
    List<double> xs,
    List<double> ys,
    Color color,
    double width,
  ) {
    final len = xs.length < ys.length ? xs.length : ys.length;
    if (len < 2) {
      return;
    }
    _curvePath.reset();
    for (var i = 0; i < len; i++) {
      final x = plot.left + xs[i].clamp(0.0, 1.0) * plot.width;
      final y = plot.bottom - ys[i].clamp(0.0, 1.0) * plot.height;
      if (i == 0) {
        _curvePath.moveTo(x, y);
      } else {
        _curvePath.lineTo(x, y);
      }
    }
    _curveStrokePaint
      ..color = color
      ..strokeWidth = width;
    canvas.drawPath(_curvePath, _curveStrokePaint);
  }

  double _sampleCurveAt(List<double> ys, double nx) {
    if (ys.isEmpty) {
      return nx;
    }
    if (ys.length == 1) {
      return ys.first.clamp(0.0, 1.0);
    }
    final scaled = nx.clamp(0.0, 1.0) * (ys.length - 1);
    final lo = scaled.floor().clamp(0, ys.length - 1);
    final hi = (lo + 1).clamp(0, ys.length - 1);
    final t = scaled - lo;
    return (ys[lo] + (ys[hi] - ys[lo]) * t).clamp(0.0, 1.0);
  }

  void _drawControlHandles(Canvas canvas, Rect plot) {
    final ys = _activeSeries();
    if (ys.length < 2) {
      return;
    }
    final zones = editTarget == ToneCurveEditTarget.master
        ? ToneCurveDragZone.values
        : const <ToneCurveDragZone>[
            ToneCurveDragZone.shadows,
            ToneCurveDragZone.highlights,
          ];
    final fillPaint = Paint()
      ..color = FilmicColors.obsidianChassis
      ..style = PaintingStyle.fill;
    final ringPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = _handleRingStroke;

    for (final zone in zones) {
      final nx = zone == ToneCurveDragZone.midtones
          ? midpointPivot.clamp(0.0, 1.0)
          : zone.anchorX;
      final ny = _sampleCurveAt(ys, nx);
      final center = Offset(
        plot.left + nx * plot.width,
        plot.bottom - ny * plot.height,
      );
      final isActive = activeZone == zone;
      final radius = isActive ? _handleActiveRadius : _handleIdleRadius;
      ringPaint.color = isActive && editTarget == ToneCurveEditTarget.master
          ? FilmicColors.brassDialAccent
          : editTarget.handleAccent;
      canvas
        ..drawCircle(center, radius, fillPaint)
        ..drawCircle(center, radius, ringPaint);
    }
  }

  @override
  bool shouldRepaint(covariant ToneCurveGraphPainter oldDelegate) =>
      oldDelegate.samples != samples ||
      oldDelegate.midpointPivot != midpointPivot ||
      oldDelegate.toner != toner ||
      oldDelegate.editTarget != editTarget ||
      oldDelegate.activeZone != activeZone ||
      oldDelegate.showControlHandles != showControlHandles;
}
