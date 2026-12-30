import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import 'filmic_dial_physics.dart';

/// Scope indicating whether non-active dial rows live inside an overlapping
/// overlay sheet (such as phone Film Lab) and should dim during active scrubbing
/// while keeping the actively dragged slider at 1.0 full opacity.
class FilmLabScrubDimScope extends InheritedWidget {
  const FilmLabScrubDimScope({
    super.key,
    required this.enableScrubDim,
    required super.child,
  });

  final bool enableScrubDim;

  static bool isEnabled(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<FilmLabScrubDimScope>()
          ?.enableScrubDim ??
      false;

  @override
  bool updateShouldNotify(FilmLabScrubDimScope oldWidget) =>
      oldWidget.enableScrubDim != enableScrubDim;
}

/// Monotonically incremented whenever a continuous slider drag gesture starts
/// so `FilmicStudioController` coalesces all updates within a single drag into
/// one Undo/Redo history entry.
int activeDialScrubSessionId = 0;

/// Non-null while a `TactileDialRow` drag gesture is actively in progress.
int? currentDialScrubSessionId;

/// Immutable snapshot of a `TactileDialRow` currently being dragged by hand.
@immutable
class ActiveDialScrubState {
  const ActiveDialScrubState({
    required this.label,
    required this.formatted,
    required this.normalized,
    required this.originNormalized,
    required this.accentColor,
    required this.valueColor,
    this.showAlignmentGrid = false,
    this.precisionScale = 1.0,
  });

  final String label;
  final String formatted;
  final double normalized;
  final double? originNormalized;
  final Color accentColor;
  final Color valueColor;
  final bool showAlignmentGrid;
  final double precisionScale;
}

/// Global notifier broadcasting the currently hand-scrubbed `TactileDialRow`
/// so `VernierScaleOverlayBar` projects a live rangefinder scale over the image.
final ValueNotifier<ActiveDialScrubState?> activeDialScrubNotifier =
    ValueNotifier<ActiveDialScrubState?>(null);

/// Refcounted count of non-dial interactive Film Lab edits (color wheels,
/// vertical Vernier luma rulers, tone curves, hue range bar, video timeline)
/// participating in unified scrub ghost-fade without upward package imports.
final ValueNotifier<int> externalScrubEditCountNotifier = ValueNotifier<int>(0);

/// Refcounted count of active debounced mouse scroll-wheel dial bursts so
/// rapid wheel ticks share interactive LOD + undo coalescing without flashing
/// the full-width hand-drag overlay bar or fighting [externalScrubEditCountNotifier].
final ValueNotifier<int> wheelScrubEditCountNotifier = ValueNotifier<int>(0);

ValueNotifier<bool> _createDerivedScrubbingNotifier(
  ValueNotifier<ActiveDialScrubState?> source,
  ValueNotifier<int> externalCount,
  ValueNotifier<int> wheelCount,
) {
  final derived = ValueNotifier<bool>(
    source.value != null || externalCount.value > 0 || wheelCount.value > 0,
  );
  void sync() {
    final next =
        source.value != null || externalCount.value > 0 || wheelCount.value > 0;
    if (derived.value != next) {
      derived.value = next;
    }
  }

  source.addListener(sync);
  externalCount.addListener(sync);
  wheelCount.addListener(sync);
  return derived;
}

/// Lightweight boolean notifier that fires only on `idle <-> active` transitions
/// across [activeDialScrubNotifier], [externalScrubEditCountNotifier], and
/// [wheelScrubEditCountNotifier], preventing frosted sheet rebuilds per tick.
final ValueNotifier<bool> isDialScrubbingNotifier =
    _createDerivedScrubbingNotifier(
      activeDialScrubNotifier,
      externalScrubEditCountNotifier,
      wheelScrubEditCountNotifier,
    );

/// Translucent rangefinder Vernier scrubbing HUD displayed over the bottom
/// edge of the image preview while the user is actively sliding a dial by hand.
class VernierScaleOverlayBar extends StatelessWidget {
  const VernierScaleOverlayBar({required this.scrubState, super.key});

  final ActiveDialScrubState scrubState;

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: Container(
        key: FilmicViewfinderKeys.filmLabActiveScrubOverlay,
        padding: const EdgeInsets.fromLTRB(
          LayoutConstants.space16,
          LayoutConstants.space10,
          LayoutConstants.space16,
          LayoutConstants.space10,
        ),
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: <Color>[
              Colors.transparent,
              FilmicColors.obsidianChassis.withValues(
                alpha: LayoutConstants.floatingOverlayMidGradientAlpha,
              ),
              FilmicColors.obsidianChassis.withValues(
                alpha: LayoutConstants.floatingOverlayBottomGradientAlpha,
              ),
            ],
          ),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: <Widget>[
                Text(
                  scrubState.label,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w600,
                    letterSpacing: LayoutConstants.titleLetterSpacing,
                  ),
                ),
                Text(
                  scrubState.formatted,
                  style: FilmicTheme.dialValueReadoutStyle.copyWith(
                    fontSize: LayoutConstants.fontSubhead,
                    color: scrubState.valueColor,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ],
            ),
            const SizedBox(height: LayoutConstants.space4),
            SizedBox(
              height: LayoutConstants.tactileDialVernierTrackHeight,
              child: RepaintBoundary(
                child: CustomPaint(
                  painter: VernierTrackPainter(
                    normalized: scrubState.normalized,
                    originNormalized: scrubState.originNormalized,
                    accentColor: scrubState.accentColor,
                    dragHighlightProgress: 1.0,
                    precisionScale: scrubState.precisionScale,
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Interactive Vernier scale track control for `TactileDialRow`.
class VernierTrackControl extends StatefulWidget {
  const VernierTrackControl({
    super.key,
    required this.normalized,
    required this.originNormalized,
    required this.accentColor,
    required this.isDragging,
    required this.onScrubStart,
    required this.onScrubEnd,
    required this.onNormalizedChanged,
    required this.onDeltaNormalized,
    required this.onStep,
    required this.onDoubleTap,
    this.precisionScale = 1.0,
    this.onPrecisionScaleChanged,
  });

  final double normalized;
  final double? originNormalized;
  final Color accentColor;
  final bool isDragging;
  final VoidCallback onScrubStart;
  final VoidCallback onScrubEnd;
  final ValueChanged<double> onNormalizedChanged;
  final ValueChanged<double> onDeltaNormalized;
  final void Function(int direction, {bool fine}) onStep;
  final VoidCallback onDoubleTap;
  final double precisionScale;
  final ValueChanged<double>? onPrecisionScaleChanged;

  @override
  State<VernierTrackControl> createState() => _VernierTrackControlState();
}

class _VernierTrackControlState extends State<VernierTrackControl> {
  static const double _fallbackTrackWidth = 160.0;
  static const int _dragHighlightAnimDurationMs = 140;

  double? _pointerDownLocalDx;
  Offset? _pointerDownGlobalPos;
  Offset? _latestPointerGlobalPos;
  PointerDeviceKind _activePointerKind = PointerDeviceKind.touch;
  bool _isHovered = false;
  Duration? _latestPointerUpTimeStamp;
  Duration? _prevTapUpTimeStamp;
  Offset? _prevTapUpLocalPos;

  double _resolvePrecisionScale(Offset fallbackGlobalPos) {
    final anchorY = _pointerDownGlobalPos?.dy;
    final perpScale = anchorY == null
        ? 1.0
        : FilmicDialPhysics.perpendicularPrecisionScale(
            (_latestPointerGlobalPos ?? fallbackGlobalPos).dy - anchorY,
          );
    final shiftScale = HardwareKeyboard.instance.isShiftPressed
        ? LayoutConstants.tactileDialMouseFinePrecisionScale
        : 1.0;
    return math.min(perpScale, shiftScale);
  }

  double _resolveDragSpan(double usableWidth) {
    if (_activePointerKind == PointerDeviceKind.mouse) {
      return usableWidth;
    }
    return math.max(
      usableWidth * LayoutConstants.tactileDialDragSpanMultiplier,
      LayoutConstants.tactileDialMinDragSpanPx,
    );
  }

  double _resolveDragSlop(BuildContext context) {
    if (_activePointerKind == PointerDeviceKind.mouse) {
      return LayoutConstants.tactileDialMouseDragSlopPx;
    }
    return MediaQuery.maybeGestureSettingsOf(context)?.touchSlop ?? kTouchSlop;
  }

  Widget _buildAnimatedVernierTrack() {
    final targetHighlight = widget.isDragging
        ? 1.0
        : (_isHovered
              ? LayoutConstants.tactileDialHoverHighlightProgress
              : 0.0);
    return ConstrainedBox(
      constraints: const BoxConstraints(
        minHeight: LayoutConstants.minTouchTargetSize,
      ),
      child: SizedBox(
        height: LayoutConstants.minTouchTargetSize,
        width: double.infinity,
        child: TweenAnimationBuilder<double>(
          tween: Tween<double>(begin: targetHighlight, end: targetHighlight),
          duration: const Duration(milliseconds: _dragHighlightAnimDurationMs),
          curve: Curves.easeOutCubic,
          builder: (context, dragProgress, _) {
            return RepaintBoundary(
              child: CustomPaint(
                painter: VernierTrackPainter(
                  normalized: widget.normalized,
                  originNormalized: widget.originNormalized,
                  accentColor: widget.accentColor,
                  dragHighlightProgress: dragProgress,
                  precisionScale: widget.precisionScale,
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  void _handleTrackTapUp(TapUpDetails details, double usableWidth) {
    final nowStamp = _latestPointerUpTimeStamp;
    final prevStamp = _prevTapUpTimeStamp;
    final prevPos = _prevTapUpLocalPos;
    final isDoubleTap =
        nowStamp != null &&
        prevStamp != null &&
        prevPos != null &&
        (nowStamp - prevStamp) >= Duration.zero &&
        (nowStamp - prevStamp) <= kDoubleTapTimeout &&
        (details.localPosition - prevPos).distance <= kDoubleTapSlop;
    if (isDoubleTap) {
      _prevTapUpTimeStamp = null;
      _prevTapUpLocalPos = null;
      activeDialScrubSessionId += 1;
      widget.onDoubleTap();
      return;
    }
    _prevTapUpTimeStamp = nowStamp;
    _prevTapUpLocalPos = details.localPosition;
    activeDialScrubSessionId += 1;
    final localX =
        details.localPosition.dx - LayoutConstants.vernierDialHorizontalInset;
    widget.onNormalizedChanged((localX / usableWidth).clamp(0.0, 1.0));
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final trackWidth = constraints.maxWidth > 1.0
            ? constraints.maxWidth
            : _fallbackTrackWidth;
        final usableWidth =
            (trackWidth - LayoutConstants.vernierDialHorizontalInset * 2.0)
                .clamp(1.0, trackWidth);

        return MouseRegion(
          onEnter: (_) {
            if (!_isHovered) {
              setState(() => _isHovered = true);
            }
          },
          onExit: (_) {
            if (_isHovered) {
              setState(() => _isHovered = false);
            }
          },
          child: Listener(
            onPointerDown: (event) {
              _activePointerKind = event.kind;
              _pointerDownLocalDx = event.localPosition.dx;
              _pointerDownGlobalPos = event.position;
              _latestPointerGlobalPos = event.position;
            },
            onPointerMove: (event) {
              _latestPointerGlobalPos = event.position;
              if (widget.isDragging) {
                widget.onPrecisionScaleChanged?.call(
                  _resolvePrecisionScale(event.position),
                );
              }
            },
            onPointerUp: (event) {
              _latestPointerUpTimeStamp = event.timeStamp;
              _pointerDownGlobalPos = null;
              _latestPointerGlobalPos = null;
            },
            onPointerCancel: (_) {
              _pointerDownGlobalPos = null;
              _latestPointerGlobalPos = null;
            },
            onPointerSignal: (event) {
              if (event is PointerScrollEvent && event.scrollDelta.dy != 0.0) {
                GestureBinding.instance.pointerSignalResolver.register(event, (
                  resolved,
                ) {
                  if (!mounted || resolved is! PointerScrollEvent) {
                    return;
                  }
                  final fine = HardwareKeyboard.instance.isShiftPressed;
                  if (resolved.scrollDelta.dy < 0.0) {
                    widget.onStep(1, fine: fine);
                  } else if (resolved.scrollDelta.dy > 0.0) {
                    widget.onStep(-1, fine: fine);
                  }
                });
              }
            },
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              dragStartBehavior: DragStartBehavior.start,
              onTapUp: (details) => _handleTrackTapUp(details, usableWidth),
              onHorizontalDragStart: (details) {
                _prevTapUpTimeStamp = null;
                _prevTapUpLocalPos = null;
                _pointerDownGlobalPos ??= details.globalPosition;
                widget.onScrubStart();
                final scale = _resolvePrecisionScale(details.globalPosition);
                widget.onPrecisionScaleChanged?.call(scale);
                final downDx = _pointerDownLocalDx;
                final dragSlop = _resolveDragSlop(context);
                if (downDx != null) {
                  final rawDx = details.localPosition.dx - downDx;
                  if (rawDx.abs() > dragSlop) {
                    final excessDx = rawDx - rawDx.sign * dragSlop;
                    widget.onDeltaNormalized(
                      (excessDx * scale) / _resolveDragSpan(usableWidth),
                    );
                  }
                }
              },
              onHorizontalDragUpdate: (details) {
                final scale = _resolvePrecisionScale(details.globalPosition);
                widget.onPrecisionScaleChanged?.call(scale);
                widget.onDeltaNormalized(
                  (details.delta.dx * scale) / _resolveDragSpan(usableWidth),
                );
              },
              onHorizontalDragEnd: (_) {
                _pointerDownGlobalPos = null;
                _latestPointerGlobalPos = null;
                widget.onScrubEnd();
              },
              onHorizontalDragCancel: () {
                _pointerDownGlobalPos = null;
                _latestPointerGlobalPos = null;
                widget.onScrubEnd();
              },
              child: _buildAnimatedVernierTrack(),
            ),
          ),
        );
      },
    );
  }
}

/// Custom painter for the rangefinder Vernier scale ticks, origin notch, and pointer needle.
class VernierTrackPainter extends CustomPainter {
  const VernierTrackPainter({
    required this.normalized,
    required this.originNormalized,
    required this.accentColor,
    this.dragHighlightProgress = 0.0,
    this.precisionScale = 1.0,
  });

  final double normalized;
  final double? originNormalized;
  final Color accentColor;
  final double dragHighlightProgress;
  final double precisionScale;

  static const int _tickCount = 32;
  static const int _fineTickCount = 64;
  static const double _fineTickOnsetScale = 0.85;
  static const double _fineTickHalfLen = 2.1;
  static const double _centerYFraction = 0.56;
  static const double _baseLineBaseAlpha = 0.65;
  static const double _baseLineDragAlphaGain = 0.35;
  static const double _majorTickBaseAlpha = 0.68;
  static const double _majorTickDragAlphaGain = 0.25;
  static const double _majorTickStrokeWidth = 1.1;
  static const double _minorTickBaseAlpha = 0.44;
  static const double _minorTickDragAlphaGain = 0.22;
  static const double _minorTickStrokeWidth = 0.9;
  static const int _majorTickModulo = 8;
  static const int _midTickModulo = 4;
  static const double _majorTickHalfLen = 7.2;
  static const double _midTickHalfLen = 5.0;
  static const double _minorTickHalfLen = 3.2;
  static const double _majorTickDragHalfLenGain = 1.2;
  static const double _minorTickDragHalfLenGain = 0.6;
  static const double _minActiveModulationSpanPx = 0.5;
  static const double _activeBarBaseAlpha = 0.78;
  static const double _activeBarDragAlphaGain = 0.22;
  static const double _activeBarBaseStrokeWidth = 2.2;
  static const double _activeBarDragStrokeWidthGain = 0.6;
  static const double _originNotchAlpha = 0.78;
  static const double _originNotchStrokeWidth = 1.2;
  static const double _originNotchHalfLen = 3.0;
  static const double _originDetentTopOffset = 9.0;
  static const double _originDetentBaseHalfWidth = 2.4;
  static const double _needleBaseStrokeWidth = 2.0;
  static const double _needleDragStrokeWidthGain = 0.5;
  static const double _needleTopOffset = 4.0;
  static const double _needleBottomOffset = 8.5;
  static const double _pointerBaseHalfWidth = 3.8;
  static const double _pointerDragHalfWidthGain = 0.8;
  static const double _pointerTipTopOffset = 4.5;
  static const double _pointerBaseTopOffset = 9.8;

  static final Paint _baseLinePaint = Paint()
    ..strokeWidth = LayoutConstants.hairlineThickness;
  static final Paint _majorTickPaint = Paint()
    ..strokeWidth = _majorTickStrokeWidth;
  static final Paint _minorTickPaint = Paint()
    ..strokeWidth = _minorTickStrokeWidth;
  static final Paint _activePaint = Paint()..strokeCap = StrokeCap.round;
  static final Paint _originPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(alpha: _originNotchAlpha)
    ..strokeWidth = _originNotchStrokeWidth;
  static final Paint _originDetentFillPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(alpha: _originNotchAlpha)
    ..style = PaintingStyle.fill;
  static final Paint _needlePaint = Paint()..strokeCap = StrokeCap.round;
  static final Paint _pointerPaint = Paint()..style = PaintingStyle.fill;
  static final Path _pointerPath = Path();
  static final Path _originDetentPath = Path();

  @override
  void paint(Canvas canvas, Size size) {
    final usableWidth =
        (size.width - LayoutConstants.vernierDialHorizontalInset * 2.0).clamp(
          1.0,
          size.width,
        );
    final centerY = size.height * _centerYFraction;

    _paintBaseline(canvas, usableWidth, centerY);
    _paintScaleTicks(canvas, usableWidth, centerY);
    _paintActiveModulation(canvas, usableWidth, centerY);
    _paintOriginNotch(canvas, usableWidth, centerY);
    _paintNeedleAndPointer(canvas, usableWidth, centerY);
  }

  void _paintBaseline(Canvas canvas, double usableWidth, double centerY) {
    _baseLinePaint.color = FilmicColors.hairlineDivider.withValues(
      alpha:
          _baseLineBaseAlpha + _baseLineDragAlphaGain * dragHighlightProgress,
    );
    canvas.drawLine(
      Offset(LayoutConstants.vernierDialHorizontalInset, centerY),
      Offset(LayoutConstants.vernierDialHorizontalInset + usableWidth, centerY),
      _baseLinePaint,
    );
  }

  static double _normalizedToX(double norm, double usableWidth) =>
      LayoutConstants.vernierDialHorizontalInset +
      norm.clamp(0.0, 1.0) * usableWidth;

  void _paintScaleTicks(Canvas canvas, double usableWidth, double centerY) {
    _majorTickPaint.color = FilmicColors.seleniumSecondary.withValues(
      alpha:
          _majorTickBaseAlpha + _majorTickDragAlphaGain * dragHighlightProgress,
    );
    _minorTickPaint.color = FilmicColors.engravingMuted.withValues(
      alpha:
          _minorTickBaseAlpha + _minorTickDragAlphaGain * dragHighlightProgress,
    );

    final origin = originNormalized;
    const originCoincidenceTolerance = 0.5 / _tickCount;
    for (var i = 0; i <= _tickCount; i++) {
      final tickNorm = i / _tickCount;
      if (origin != null &&
          (tickNorm - origin).abs() < originCoincidenceTolerance) {
        continue;
      }
      final x = _normalizedToX(tickNorm, usableWidth);
      final isMajor = i % _majorTickModulo == 0;
      final isMid = i % _midTickModulo == 0;
      final halfLen =
          (isMajor
              ? _majorTickHalfLen
              : (isMid ? _midTickHalfLen : _minorTickHalfLen)) +
          dragHighlightProgress *
              (isMajor ? _majorTickDragHalfLenGain : _minorTickDragHalfLenGain);
      canvas.drawLine(
        Offset(x, centerY - halfLen),
        Offset(x, centerY + halfLen),
        isMajor ? _majorTickPaint : _minorTickPaint,
      );
    }
    if (precisionScale < _fineTickOnsetScale && dragHighlightProgress > 0.0) {
      final fineProgress =
          ((_fineTickOnsetScale - precisionScale) /
                  (_fineTickOnsetScale -
                      FilmicDialPhysics.minPerpendicularPrecisionScale))
              .clamp(0.0, 1.0);
      final finePaint = Paint()
        ..strokeWidth = _minorTickStrokeWidth
        ..color = accentColor.withValues(
          alpha: 0.48 * fineProgress * dragHighlightProgress,
        );
      for (var i = 1; i < _fineTickCount; i += 2) {
        final tickNorm = i / _fineTickCount;
        if (origin != null &&
            (tickNorm - origin).abs() < originCoincidenceTolerance * 0.5) {
          continue;
        }
        final x = _normalizedToX(tickNorm, usableWidth);
        canvas.drawLine(
          Offset(x, centerY - _fineTickHalfLen),
          Offset(x, centerY + _fineTickHalfLen),
          finePaint,
        );
      }
    }
  }

  void _paintActiveModulation(
    Canvas canvas,
    double usableWidth,
    double centerY,
  ) {
    final startX = _normalizedToX(originNormalized ?? 0.0, usableWidth);
    final endX = _normalizedToX(normalized, usableWidth);

    if ((endX - startX).abs() > _minActiveModulationSpanPx) {
      _activePaint
        ..color = accentColor.withValues(
          alpha:
              _activeBarBaseAlpha +
              _activeBarDragAlphaGain * dragHighlightProgress,
        )
        ..strokeWidth =
            _activeBarBaseStrokeWidth +
            _activeBarDragStrokeWidthGain * dragHighlightProgress;
      canvas.drawLine(
        Offset(startX, centerY),
        Offset(endX, centerY),
        _activePaint,
      );
    }
  }

  void _paintOriginNotch(Canvas canvas, double usableWidth, double centerY) {
    if (originNormalized != null) {
      final startX = _normalizedToX(originNormalized ?? 0.0, usableWidth);
      canvas.drawLine(
        Offset(startX, centerY - _originNotchHalfLen),
        Offset(startX, centerY + _originNotchHalfLen),
        _originPaint,
      );
      _originDetentPath
        ..reset()
        ..moveTo(startX, centerY + _originNotchHalfLen + 1.0)
        ..lineTo(
          startX - _originDetentBaseHalfWidth,
          centerY + _originDetentTopOffset,
        )
        ..lineTo(
          startX + _originDetentBaseHalfWidth,
          centerY + _originDetentTopOffset,
        )
        ..close();
      canvas.drawPath(_originDetentPath, _originDetentFillPaint);
    }
  }

  void _paintNeedleAndPointer(
    Canvas canvas,
    double usableWidth,
    double centerY,
  ) {
    final endX = _normalizedToX(normalized, usableWidth);
    final isUntouchedDefault =
        dragHighlightProgress <= 0.0 &&
        originNormalized != null &&
        (normalized - originNormalized!).abs() <=
            LayoutConstants.fineFloatComparisonEpsilon;
    final needleColor = isUntouchedDefault
        ? FilmicColors.silverHalidePrimary
        : accentColor;

    _needlePaint
      ..color = needleColor
      ..strokeWidth =
          _needleBaseStrokeWidth +
          _needleDragStrokeWidthGain * dragHighlightProgress;
    canvas.drawLine(
      Offset(endX, centerY - _needleTopOffset),
      Offset(endX, centerY + _needleBottomOffset),
      _needlePaint,
    );

    final pointerSize =
        _pointerBaseHalfWidth +
        _pointerDragHalfWidthGain * dragHighlightProgress;
    _pointerPath
      ..reset()
      ..moveTo(endX, centerY - _pointerTipTopOffset)
      ..lineTo(endX - pointerSize, centerY - _pointerBaseTopOffset)
      ..lineTo(endX + pointerSize, centerY - _pointerBaseTopOffset)
      ..close();
    _pointerPaint.color = needleColor;
    canvas.drawPath(_pointerPath, _pointerPaint);
  }

  @override
  bool shouldRepaint(covariant VernierTrackPainter oldDelegate) {
    return oldDelegate.normalized != normalized ||
        oldDelegate.originNormalized != originNormalized ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.dragHighlightProgress != dragHighlightProgress ||
        oldDelegate.precisionScale != precisionScale;
  }
}
