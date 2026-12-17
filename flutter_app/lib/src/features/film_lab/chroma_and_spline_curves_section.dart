import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show listEquals;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../services/filmic_bridge_service.dart';
import '../../services/haptic_service.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_interactive_edit_scope.dart';
import 'grain_and_optics_subsections.dart';

const double _splineCanvasHeight = 128.0;
const double _splineCanvasPad = 8.0;
const double _knotHitRadiusPx = 18.0;
const double _minInteriorKnotGap = 0.02;
const double _chromaGraphHeight = 52.0;
const double _chromaDialStep = 0.05;
const int _splineCurveSampleCount = 64;

bool _splinePointsEqual(
  List<SplineControlPoint> a,
  List<SplineControlPoint> b,
) {
  if (identical(a, b)) {
    return true;
  }
  if (a.length != b.length) {
    return false;
  }
  for (var i = 0; i < a.length; i++) {
    if (a[i].x != b[i].x || a[i].y != b[i].y) {
      return false;
    }
  }
  return true;
}

/// Borderless interactive multi-point Tone Curve (`Master`/`R`/`G`/`B`),
/// 8-band `Chroma by Luma` (`C/Y`) & `Chroma by Sat` (`C/C`) curve editor,
/// and `Chroma Smooth` (`guidedOklabChromaSmooth`) slider.
class ChromaAndSplineCurvesSection extends StatefulWidget {
  const ChromaAndSplineCurvesSection({
    super.key = S79GradingKeys.freeformCurvesSection,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  State<ChromaAndSplineCurvesSection> createState() =>
      _ChromaAndSplineCurvesSectionState();
}

class _ChromaAndSplineCurvesSectionState
    extends State<ChromaAndSplineCurvesSection> {
  FreeformCurveChannel _channel = FreeformCurveChannel.master;
  ChromaCurveMode _chromaMode = ChromaCurveMode.byLuma;
  int _selectedChromaBand = 4;
  int? _draggingKnotIndex;
  List<SplineControlPoint>? _cachedSplineKeyPoints;
  List<double>? _cachedSplineSamples;

  List<double>? _resolveCachedSplineSamples(List<SplineControlPoint> points) {
    if (points.length < 2 || !FilmicBridgeService.isInitialized) {
      return null;
    }
    final cachedKey = _cachedSplineKeyPoints;
    final cachedSamples = _cachedSplineSamples;
    if (cachedKey != null &&
        cachedSamples != null &&
        _splinePointsEqual(cachedKey, points)) {
      return cachedSamples;
    }
    final computed = List<double>.unmodifiable(
      const FilmicBridgeService().sampleFreeformSplineCurve(
        points: points,
        sampleCount: _splineCurveSampleCount,
      ),
    );
    _cachedSplineKeyPoints = List<SplineControlPoint>.unmodifiable(points);
    _cachedSplineSamples = computed;
    return computed;
  }

  ColorCurvesConfig get _curves => widget.recipe.effectiveColorCurves;

  void _commitCurves(ColorCurvesConfig next) {
    widget.onUpdateRecipe(widget.recipe.copyWith(colorCurves: next));
  }

  List<SplineControlPoint> _sortedPoints(FreeformSplineCurve spline) {
    final pts = List<SplineControlPoint>.of(spline.points)
      ..sort((a, b) => a.x.compareTo(b.x));
    if (pts.length < 2) {
      return List<SplineControlPoint>.of(
        ColorCurvesConfigCopyX.identitySpline.points,
      );
    }
    return pts;
  }

  ({double x, double y}) _localToNormalized(Offset local, Size size) {
    final plotW = math.max(1.0, size.width - 2.0 * _splineCanvasPad);
    final plotH = math.max(1.0, size.height - 2.0 * _splineCanvasPad);
    final nx = ((local.dx - _splineCanvasPad) / plotW).clamp(0.0, 1.0);
    final ny = (1.0 - (local.dy - _splineCanvasPad) / plotH).clamp(0.0, 1.0);
    return (x: nx, y: ny);
  }

  int? _hitTestKnot(List<SplineControlPoint> pts, Offset local, Size size) {
    final plotW = math.max(1.0, size.width - 2.0 * _splineCanvasPad);
    final plotH = math.max(1.0, size.height - 2.0 * _splineCanvasPad);
    int? bestIdx;
    var bestDist = _knotHitRadiusPx;
    for (var i = 0; i < pts.length; i++) {
      final px = _splineCanvasPad + pts[i].x * plotW;
      final py = _splineCanvasPad + (1.0 - pts[i].y) * plotH;
      final dist = (local - Offset(px, py)).distance;
      if (dist <= bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  void _handleSplineTap(Offset local, Size size) {
    final norm = _localToNormalized(local, size);
    final pts = _sortedPoints(_curves.effectiveSplineFor(_channel));
    final hit = _hitTestKnot(pts, local, size);
    if (hit != null) {
      return;
    }
    if (pts.length >= S79GradingBounds.maxSplinePoints) {
      return;
    }
    final nextPts = List<SplineControlPoint>.of(pts)
      ..add(SplineControlPoint(x: norm.x, y: norm.y))
      ..sort((a, b) => a.x.compareTo(b.x));
    unawaited(FilmicHapticService.instance.triggerDetent());
    _commitCurves(
      _curves.withSplineFor(_channel, FreeformSplineCurve(points: nextPts)),
    );
  }

  void _beginSplineDrag(Offset local, Size size) {
    final norm = _localToNormalized(local, size);
    final pts = _sortedPoints(_curves.effectiveSplineFor(_channel));
    var idx = _hitTestKnot(pts, local, size);
    if (idx == null) {
      if (pts.length < S79GradingBounds.maxSplinePoints) {
        final added = SplineControlPoint(x: norm.x, y: norm.y);
        pts
          ..add(added)
          ..sort((a, b) => a.x.compareTo(b.x));
        idx = pts.indexOf(added);
        _commitCurves(
          _curves.withSplineFor(_channel, FreeformSplineCurve(points: pts)),
        );
      } else {
        idx = 0;
        var bestDx = double.infinity;
        for (var i = 0; i < pts.length; i++) {
          final dx = (pts[i].x - norm.x).abs();
          if (dx < bestDx) {
            bestDx = dx;
            idx = i;
          }
        }
      }
    }
    final wasIdle = _draggingKnotIndex == null;
    setState(() => _draggingKnotIndex = idx);
    if (wasIdle) {
      FilmLabInteractiveEditTracker.begin(FilmLabInteractiveEditKind.toneCurve);
    }
    unawaited(FilmicHapticService.instance.triggerDetent());
  }

  void _updateSplineDrag(Offset local, Size size) {
    final idx = _draggingKnotIndex;
    if (idx == null) {
      return;
    }
    final pts = _sortedPoints(_curves.effectiveSplineFor(_channel));
    if (idx < 0 || idx >= pts.length) {
      return;
    }
    final norm = _localToNormalized(local, size);
    final double clampedX;
    if (idx == 0) {
      clampedX = 0.0;
    } else if (idx == pts.length - 1) {
      clampedX = 1.0;
    } else {
      final minX = pts[idx - 1].x + _minInteriorKnotGap;
      final maxX = pts[idx + 1].x - _minInteriorKnotGap;
      clampedX = minX <= maxX ? norm.x.clamp(minX, maxX) : pts[idx].x;
    }
    pts[idx] = SplineControlPoint(x: clampedX, y: norm.y);
    _commitCurves(
      _curves.withSplineFor(_channel, FreeformSplineCurve(points: pts)),
    );
  }

  void _endSplineDrag() {
    if (_draggingKnotIndex != null) {
      setState(() => _draggingKnotIndex = null);
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.toneCurve);
    }
  }

  void _resetActiveSpline() {
    unawaited(FilmicHapticService.instance.triggerDetent());
    _commitCurves(_curves.withSplineFor(_channel, null));
  }

  void _resetActiveChromaCurve() {
    unawaited(FilmicHapticService.instance.triggerDetent());
    _commitCurves(
      switch (_chromaMode) {
        ChromaCurveMode.byLuma => _curves.copyWith(clearChromaByLuma: true),
        ChromaCurveMode.bySat => _curves.copyWith(clearChromaByChroma: true),
      },
    );
  }

  @override
  void dispose() {
    if (_draggingKnotIndex != null) {
      _draggingKnotIndex = null;
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.toneCurve);
    }
    super.dispose();
  }

  static String _formatChromaMultiplier(double mult) =>
      '${(mult * LayoutConstants.percentScale).round()}${StringConstants.percentSuffix}';

  @override
  Widget build(BuildContext context) {
    final curves = _curves;
    final activeSpline = _sortedPoints(curves.effectiveSplineFor(_channel));
    final chromaBands = curves.effectiveChromaBands(_chromaMode);
    final bandIdx = _selectedChromaBand.clamp(
      0,
      S79GradingBounds.chromaCurveBandCount - 1,
    );
    final activeBandValue = chromaBands[bandIdx];
    final bandLabel = _chromaMode.bandLabels[bandIdx];
    final chromaSmooth = curves.guidedOklabChromaSmooth.clamp(0.0, 1.0);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildSplineHeader(),
        _buildSplineCanvas(activeSpline),
        const SizedBox(height: LayoutConstants.space8),
        _buildChromaHeader(),
        _buildChromaBarsPreview(chromaBands, bandIdx),
        _buildChromaBandSelector(chromaBands, bandIdx),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: S79GradingKeys.chromaCurveBandDial,
            label: bandLabel,
            iconKind: DialParameterIconKind.saturation,
            value: activeBandValue.clamp(
              S79GradingBounds.chromaCurveMinMult,
              S79GradingBounds.chromaCurveMaxMult,
            ),
            min: S79GradingBounds.chromaCurveMinMult,
            max: S79GradingBounds.chromaCurveMaxMult,
            step: _chromaDialStep,
            defaultValue: S79GradingBounds.chromaCurveNeutralMult,
            accentColor:
                (activeBandValue - S79GradingBounds.chromaCurveNeutralMult)
                            .abs() >
                        LayoutConstants.fineFloatComparisonEpsilon
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.silverHalidePrimary,
            formatted: _formatChromaMultiplier(activeBandValue),
            formatValue: _formatChromaMultiplier,
            onChanged: (val) => _commitCurves(
              curves.withChromaBand(_chromaMode, bandIdx, val),
            ),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: S79GradingKeys.guidedChromaSmoothDial,
            label: S79GradingStrings.chromaSmoothLabel,
            iconKind: DialParameterIconKind.chromaDenoise,
            value: chromaSmooth,
            min: 0.0,
            max: 1.0,
            step: S79GradingBounds.guidedChromaSmoothStep,
            defaultValue: 0.0,
            accentColor:
                chromaSmooth > LayoutConstants.fineFloatComparisonEpsilon
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.silverHalidePrimary,
            formatted: DialReadoutFormat.percent(chromaSmooth),
            formatValue: DialReadoutFormat.percent,
            onChanged: (val) => _commitCurves(
              curves.copyWith(guidedOklabChromaSmooth: val),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildSplineHeader() {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space8,
        LayoutConstants.space12,
        LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          Text(
            S79GradingStrings.freeformCurveHeader,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: FilmicColors.seleniumSecondary,
              letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    for (final (idx, ch)
                        in FreeformCurveChannel.values.indexed) ...<Widget>[
                      if (idx > 0)
                        const SizedBox(width: LayoutConstants.space2),
                      GrainAndOpticsOptionPill(
                        pillKey: S79GradingKeys.freeformCurveChannelPill(
                          ch.code,
                        ),
                        title: ch.label,
                        isSelected: _channel == ch,
                        dotColor: ch == FreeformCurveChannel.master
                            ? null
                            : ch.strokeColor,
                        useMicroTextStyle: true,
                        onTap: () => setState(() => _channel = ch),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          InkWell(
            key: S79GradingKeys.freeformCurveResetButton,
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: _resetActiveSpline,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LayoutConstants.minTouchTargetSize,
                minWidth: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                widthFactor: 1.0,
                child: Text(
                  S79GradingStrings.curveResetLabel,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildSplineCanvas(List<SplineControlPoint> points) {
    final samples = _resolveCachedSplineSamples(points);
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: SizedBox(
        height: _splineCanvasHeight,
        child: LayoutBuilder(
          builder: (context, constraints) {
            final size = Size(constraints.maxWidth, constraints.maxHeight);
            return Semantics(
              label: S79GradingStrings.freeformCurveSemantics,
              child: MouseRegion(
                cursor: _draggingKnotIndex != null
                    ? SystemMouseCursors.grabbing
                    : SystemMouseCursors.grab,
                child: GestureDetector(
                  key: S79GradingKeys.freeformCurveCanvas,
                  behavior: HitTestBehavior.opaque,
                  dragStartBehavior: DragStartBehavior.down,
                  onTapUp: (details) =>
                      _handleSplineTap(details.localPosition, size),
                  onDoubleTap: _resetActiveSpline,
                  onPanStart: (details) =>
                      _beginSplineDrag(details.localPosition, size),
                  onPanUpdate: (details) =>
                      _updateSplineDrag(details.localPosition, size),
                  onPanEnd: (_) => _endSplineDrag(),
                  onPanCancel: _endSplineDrag,
                  child: RepaintBoundary(
                    child: CustomPaint(
                      painter: _FreeformSplinePainter(
                        points: points,
                        samples: samples,
                        strokeColor: _channel.strokeColor,
                        activeIndex: _draggingKnotIndex,
                      ),
                      child: const SizedBox.expand(),
                    ),
                  ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  Widget _buildChromaHeader() {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space6,
        LayoutConstants.space12,
        LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    for (final (idx, mode)
                        in ChromaCurveMode.values.indexed) ...<Widget>[
                      if (idx > 0)
                        const SizedBox(width: LayoutConstants.space6),
                      GrainAndOpticsOptionPill(
                        pillKey: S79GradingKeys.chromaCurveModeTab(mode.code),
                        title: mode.label,
                        isSelected: _chromaMode == mode,
                        useMicroTextStyle: true,
                        onTap: () => setState(() => _chromaMode = mode),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          InkWell(
            key: S79GradingKeys.chromaCurvesResetButton,
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: _resetActiveChromaCurve,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LayoutConstants.minTouchTargetSize,
                minWidth: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                widthFactor: 1.0,
                child: Text(
                  S79GradingStrings.curveResetLabel,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildChromaBarsPreview(List<double> bands, int selectedIdx) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: SizedBox(
        height: _chromaGraphHeight,
        child: RepaintBoundary(
          child: CustomPaint(
            painter: _ChromaCurveBandsPainter(
              bands: bands,
              selectedIndex: selectedIdx,
            ),
            child: const SizedBox.expand(),
          ),
        ),
      ),
    );
  }

  Widget _buildChromaBandSelector(List<double> bands, int selectedIdx) {
    final labels = _chromaMode.bandLabels;
    return HorizontalEdgeFadeMask(
      stops: LayoutConstants.horizontalEdgeFadeShaderStops,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        physics: const BouncingScrollPhysics(),
        padding: const EdgeInsets.only(
          left: LayoutConstants.space12,
          right: LayoutConstants.space20,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            for (var i = 0; i < labels.length; i++) ...<Widget>[
              if (i > 0) const SizedBox(width: LayoutConstants.space2),
              _ChromaBandChip(
                chipKey: _chromaMode == ChromaCurveMode.byLuma
                    ? S79GradingKeys.chromaByLumaBandChip(i)
                    : S79GradingKeys.chromaBySatBandChip(i),
                label: labels[i],
                isSelected: i == selectedIdx,
                isModified:
                    (bands[i] - S79GradingBounds.chromaCurveNeutralMult).abs() >
                        LayoutConstants.fineFloatComparisonEpsilon,
                onTap: () => setState(() => _selectedChromaBand = i),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _ChromaBandChip extends StatelessWidget {
  const _ChromaBandChip({
    required this.chipKey,
    required this.label,
    required this.isSelected,
    required this.isModified,
    required this.onTap,
  });

  final Key chipKey;
  final String label;
  final bool isSelected;
  final bool isModified;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final fgColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    return InkWell(
      key: chipKey,
      canRequestFocus: false,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
          minWidth: LayoutConstants.minTouchTargetSize,
        ),
        child: Center(
          widthFactor: 1.0,
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Text(
                  label,
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: isModified && !isSelected
                        ? FilmicColors.brassDialAccent
                        : fgColor,
                    fontWeight: isSelected ? FontWeight.w700 : FontWeight.w500,
                  ),
                ),
                const SizedBox(height: LayoutConstants.proToolsTallyGap),
                FilmicBrassTally(isActive: isSelected),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _FreeformSplinePainter extends CustomPainter {
  const _FreeformSplinePainter({
    required this.points,
    required this.samples,
    required this.strokeColor,
    required this.activeIndex,
  });

  static const double _knotRadius = 4.0;
  static const double _activeKnotRadius = 5.5;
  static const double _knotStrokeWidth = 1.6;
  static const double _curveStrokeWidth = 1.8;

  final List<SplineControlPoint> points;
  final List<double>? samples;
  final Color strokeColor;
  final int? activeIndex;

  @override
  void paint(Canvas canvas, Size size) {
    final bgPaint = Paint()
      ..color = FilmicColors.obsidianChassis.withValues(
        alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
      );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Offset.zero & size,
        const Radius.circular(LayoutConstants.radiusMedium),
      ),
      bgPaint,
    );

    final plot = Rect.fromLTWH(
      _splineCanvasPad,
      _splineCanvasPad,
      math.max(1.0, size.width - 2.0 * _splineCanvasPad),
      math.max(1.0, size.height - 2.0 * _splineCanvasPad),
    );

    final gridPaint = Paint()
      ..color = FilmicColors.scopeGraticuleLine
      ..strokeWidth = LayoutConstants.toneCurveGridStroke;
    for (final frac in LayoutConstants.toneCurveQuarterGridStops) {
      final gx = plot.left + plot.width * frac;
      final gy = plot.top + plot.height * frac;
      canvas
        ..drawLine(Offset(gx, plot.top), Offset(gx, plot.bottom), gridPaint)
        ..drawLine(Offset(plot.left, gy), Offset(plot.right, gy), gridPaint);
    }

    canvas.drawLine(
      Offset(plot.left, plot.bottom),
      Offset(plot.right, plot.top),
      Paint()
        ..color = FilmicColors.engravingMuted.withValues(
          alpha: LayoutConstants.toneCurveIdentityDiagonalAlpha,
        )
        ..strokeWidth = LayoutConstants.toneCurveGridStroke,
    );

    if (points.length >= 2) {
      final path = Path();
      final precomputed = samples;
      if (precomputed != null && precomputed.isNotEmpty) {
        final lastIdx = math.max(1, precomputed.length - 1);
        for (var i = 0; i < precomputed.length; i++) {
          final px = plot.left + (i / lastIdx) * plot.width;
          final py = plot.bottom - precomputed[i].clamp(0.0, 1.0) * plot.height;
          if (i == 0) {
            path.moveTo(px, py);
          } else {
            path.lineTo(px, py);
          }
        }
      } else {
        for (var i = 0; i < points.length; i++) {
          final px = plot.left + points[i].x.clamp(0.0, 1.0) * plot.width;
          final py = plot.bottom - points[i].y.clamp(0.0, 1.0) * plot.height;
          if (i == 0) {
            path.moveTo(px, py);
          } else {
            path.lineTo(px, py);
          }
        }
      }
      canvas.drawPath(
        path,
        Paint()
          ..color = strokeColor
          ..style = PaintingStyle.stroke
          ..strokeWidth = _curveStrokeWidth
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round,
      );
    }

    final fillPaint = Paint()
      ..color = FilmicColors.obsidianChassis
      ..style = PaintingStyle.fill;
    final ringPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = _knotStrokeWidth;
    for (var i = 0; i < points.length; i++) {
      final center = Offset(
        plot.left + points[i].x.clamp(0.0, 1.0) * plot.width,
        plot.bottom - points[i].y.clamp(0.0, 1.0) * plot.height,
      );
      final isActive = i == activeIndex;
      final r = isActive ? _activeKnotRadius : _knotRadius;
      ringPaint.color = isActive ? FilmicColors.brassDialAccent : strokeColor;
      canvas
        ..drawCircle(center, r, fillPaint)
        ..drawCircle(center, r, ringPaint);
    }
  }

  @override
  bool shouldRepaint(covariant _FreeformSplinePainter oldDelegate) =>
      !_splinePointsEqual(oldDelegate.points, points) ||
      !listEquals(oldDelegate.samples, samples) ||
      oldDelegate.strokeColor != strokeColor ||
      oldDelegate.activeIndex != activeIndex;
}

class _ChromaCurveBandsPainter extends CustomPainter {
  const _ChromaCurveBandsPainter({
    required this.bands,
    required this.selectedIndex,
  });

  static const double _barPad = 6.0;
  static const double _dotRadius = 3.2;

  final List<double> bands;
  final int selectedIndex;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Offset.zero & size,
        const Radius.circular(LayoutConstants.radiusMedium),
      ),
      Paint()
        ..color = FilmicColors.obsidianChassis.withValues(
          alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
        ),
    );
    final plot = Rect.fromLTWH(
      _barPad,
      _barPad,
      math.max(1.0, size.width - 2.0 * _barPad),
      math.max(1.0, size.height - 2.0 * _barPad),
    );
    final midY = plot.top + plot.height * 0.5;
    canvas.drawLine(
      Offset(plot.left, midY),
      Offset(plot.right, midY),
      Paint()
        ..color = FilmicColors.scopeGraticuleLine
        ..strokeWidth = LayoutConstants.toneCurveGridStroke,
    );
    if (bands.isEmpty) {
      return;
    }
    final path = Path();
    final stepX = bands.length > 1 ? plot.width / (bands.length - 1) : 0.0;
    for (var i = 0; i < bands.length; i++) {
      final normY =
          (bands[i] / S79GradingBounds.chromaCurveMaxMult).clamp(0.0, 1.0);
      final x = plot.left + i * stepX;
      final y = plot.bottom - normY * plot.height;
      if (i == 0) {
        path.moveTo(x, y);
      } else {
        path.lineTo(x, y);
      }
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = FilmicColors.silverHalidePrimary
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
    for (var i = 0; i < bands.length; i++) {
      final normY =
          (bands[i] / S79GradingBounds.chromaCurveMaxMult).clamp(0.0, 1.0);
      final c =
          Offset(plot.left + i * stepX, plot.bottom - normY * plot.height);
      final isSelected = i == selectedIndex;
      canvas.drawCircle(
        c,
        isSelected ? _dotRadius + 1.2 : _dotRadius,
        Paint()
          ..color = isSelected
              ? FilmicColors.brassDialAccent
              : FilmicColors.silverHalidePrimary,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _ChromaCurveBandsPainter oldDelegate) =>
      !listEquals(oldDelegate.bands, bands) ||
      oldDelegate.selectedIndex != selectedIndex;
}
