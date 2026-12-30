part of 'color_balance_wheels_widget.dart';

class _PolarColorDisc extends StatefulWidget {
  const _PolarColorDisc({
    required this.wheelKey,
    required this.semanticsLabel,
    required this.diameter,
    required this.hueDeg,
    required this.saturation,
    required this.baselineHueDeg,
    required this.baselineSaturation,
    required this.isDeviatedFromBaseline,
    required this.onChanged,
    required this.onStartExpand,
    required this.onEndExpand,
  });

  final Key wheelKey;
  final String semanticsLabel;
  final double diameter;
  final double hueDeg;
  final double saturation;
  final double baselineHueDeg;
  final double baselineSaturation;
  final bool isDeviatedFromBaseline;
  final ColorWheelVectorCallback onChanged;
  final double Function(Offset touchGlobal) onStartExpand;
  final VoidCallback onEndExpand;

  @override
  State<_PolarColorDisc> createState() => _PolarColorDiscState();
}

class _PolarColorDiscState extends State<_PolarColorDisc> {
  static const double _puckRadiusDp = 5.0;
  static const double _rimInsetDp = 1.2;
  static const double _centerDetentRadius = 0.045;
  static const double _baselineSnapDist = 0.036;
  static const double _baselineMinSat = 0.01;
  static const double _holdMicroMoveThresholdDp = 1.5;
  static const Duration _holdExpandDelay = Duration(milliseconds: 140);

  Timer? _holdTimer;
  Offset? _dragAnchorGlobal;
  Offset _dragStartVec = Offset.zero;
  double _activeExpandedDiameter = 208.0;
  bool _isPanning = false;
  bool _isHoldExpanded = false;
  bool _ownsScrubEdit = false;
  bool _movedDuringHold = false;
  bool _suppressNextTapOnUp = false;
  _WheelDetentKind _lastDetent = _WheelDetentKind.none;

  void _setScrubEditActive(bool active) {
    if (_ownsScrubEdit == active) {
      return;
    }
    _ownsScrubEdit = active;
    if (active) {
      FilmLabInteractiveEditTracker.begin(
        FilmLabInteractiveEditKind.colorWheel,
      );
    } else {
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.colorWheel);
    }
  }

  @override
  void dispose() {
    _holdTimer?.cancel();
    _setScrubEditActive(false);
    super.dispose();
  }

  Offset _displayVecFor(double hueDeg, double sat) {
    final r = colorWheelDisplayRadiusFromSaturation(sat);
    final rad = hueDeg * math.pi / _wheelHalfCircleDeg;
    return Offset(math.cos(rad) * r, math.sin(rad) * r);
  }

  void _emitDisplayVec(Offset rawVec, {required bool allowBaselineSnap}) {
    final rawDist = rawVec.distance;
    final clampedVec = rawDist > 1.0 ? rawVec / rawDist : rawVec;
    final dist = clampedVec.distance;

    if (dist < _centerDetentRadius) {
      if (_lastDetent != _WheelDetentKind.neutral) {
        _lastDetent = _WheelDetentKind.neutral;
        unawaited(FilmicHapticService.instance.triggerDetent());
      }
      widget.onChanged(0.0, 0.0);
      return;
    }

    if (allowBaselineSnap && widget.baselineSaturation > _baselineMinSat) {
      final homeVec = _displayVecFor(
        widget.baselineHueDeg,
        widget.baselineSaturation,
      );
      if ((clampedVec - homeVec).distance < _baselineSnapDist) {
        if (_lastDetent != _WheelDetentKind.baseline) {
          _lastDetent = _WheelDetentKind.baseline;
          unawaited(FilmicHapticService.instance.triggerDetent());
        }
        widget.onChanged(widget.baselineHueDeg, widget.baselineSaturation);
        return;
      }
    }

    _lastDetent = _WheelDetentKind.none;
    final sat = colorWheelSaturationFromDisplayRadius(dist);
    final angleDeg =
        (math.atan2(clampedVec.dy, clampedVec.dx) *
            _wheelHalfCircleDeg /
            math.pi) %
        _wheelFullCircleDeg;
    widget.onChanged(
      angleDeg < 0.0 ? angleDeg + _wheelFullCircleDeg : angleDeg,
      sat,
    );
  }

  void _applyDirectTap(Offset localPosition) {
    final radius = widget.diameter * 0.5;
    final travel = radius - _puckRadiusDp - _rimInsetDp;
    if (travel <= 1.0) {
      return;
    }
    final vec = Offset(
      (localPosition.dx - radius) / travel,
      (localPosition.dy - radius) / travel,
    );
    _emitDisplayVec(vec, allowBaselineSnap: false);
  }

  void _applyRelativeDelta(Offset currentGlobal) {
    final anchor = _dragAnchorGlobal;
    if (anchor == null) {
      return;
    }
    final expandedTravel = math.max(
      1.0,
      _activeExpandedDiameter * 0.5 -
          _sharedExpandedPuckRadiusDp -
          _sharedExpandedRimStrokeWidthDp * 0.5,
    );
    final delta = (currentGlobal - anchor) / expandedTravel;
    _emitDisplayVec(_dragStartVec + delta, allowBaselineSnap: true);
  }

  void _handlePanDown(DragDownDetails details) {
    _holdTimer?.cancel();
    _dragAnchorGlobal = details.globalPosition;
    _dragStartVec = _displayVecFor(widget.hueDeg, widget.saturation);
    _isPanning = false;
    _isHoldExpanded = false;
    _movedDuringHold = false;
    _suppressNextTapOnUp = false;
    _lastDetent = widget.saturation <= _baselineMinSat
        ? _WheelDetentKind.neutral
        : _WheelDetentKind.none;
    final touchDown = details.globalPosition;
    _holdTimer = Timer(_holdExpandDelay, () {
      if (!mounted || _isPanning) {
        return;
      }
      setState(() => _isHoldExpanded = true);
      _suppressNextTapOnUp = true;
      _setScrubEditActive(true);
      _activeExpandedDiameter = widget.onStartExpand(touchDown);
    });
  }

  void _handlePanStart(DragStartDetails details) {
    _holdTimer?.cancel();
    _suppressNextTapOnUp = true;
    if (!_isHoldExpanded) {
      // Anchor at drag-start so overcoming touch slop never jumps the puck.
      _dragAnchorGlobal = details.globalPosition;
      _dragStartVec = _displayVecFor(widget.hueDeg, widget.saturation);
      _setScrubEditActive(true);
      _activeExpandedDiameter = widget.onStartExpand(details.globalPosition);
    }
    setState(() => _isPanning = true);
  }

  void _handlePanUpdate(DragUpdateDetails details) {
    _applyRelativeDelta(details.globalPosition);
  }

  void _finishInteraction() {
    _holdTimer?.cancel();
    final wasOpen = _isPanning || _isHoldExpanded;
    if (wasOpen && mounted) {
      setState(() {
        _isPanning = false;
        _isHoldExpanded = false;
      });
    } else {
      _isPanning = false;
      _isHoldExpanded = false;
    }
    _dragAnchorGlobal = null;
    _setScrubEditActive(false);
    if (wasOpen) {
      widget.onEndExpand();
    }
  }

  @override
  Widget build(BuildContext context) {
    return Semantics(
      label: widget.semanticsLabel,
      hint: GradingToolsStrings.wheelDoubleTapHint,
      child: MouseRegion(
        cursor: (_isPanning || _isHoldExpanded)
            ? SystemMouseCursors.grabbing
            : SystemMouseCursors.grab,
        child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerMove: (e) {
            if (_isHoldExpanded && !_isPanning) {
              final anchor = _dragAnchorGlobal;
              if (anchor != null &&
                  (e.position - anchor).distance > _holdMicroMoveThresholdDp) {
                _movedDuringHold = true;
              }
              _applyRelativeDelta(e.position);
            }
          },
          onPointerUp: (e) {
            _holdTimer?.cancel();
            final suppress = _suppressNextTapOnUp;
            _suppressNextTapOnUp = false;
            if (_isPanning) {
              return;
            }
            if (_isHoldExpanded) {
              _finishInteraction();
              return;
            }
            if (!suppress && !_movedDuringHold) {
              _applyDirectTap(e.localPosition);
            }
            _movedDuringHold = false;
          },
          onPointerCancel: (_) {
            if (!_isPanning) {
              _finishInteraction();
            }
          },
          child: GestureDetector(
            key: widget.wheelKey,
            behavior: HitTestBehavior.opaque,
            onPanDown: _handlePanDown,
            onPanStart: _handlePanStart,
            onPanUpdate: _handlePanUpdate,
            onPanEnd: (_) => _finishInteraction(),
            onPanCancel: _finishInteraction,
            onDoubleTap: () {
              _finishInteraction();
              unawaited(FilmicHapticService.instance.triggerDetent());
              widget.onChanged(
                widget.baselineHueDeg,
                widget.baselineSaturation,
              );
            },
            child: SizedBox.square(
              dimension: widget.diameter,
              child: Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  const RepaintBoundary(
                    child: CustomPaint(
                      isComplex: true,
                      painter: _PolarColorDiscFacePainter(
                        puckRadius: _puckRadiusDp,
                      ),
                    ),
                  ),
                  CustomPaint(
                    willChange: true,
                    painter: _PolarColorDiscPuckPainter(
                      hueDeg: widget.hueDeg,
                      saturation: widget.saturation,
                      baselineHueDeg: widget.baselineHueDeg,
                      baselineSaturation: widget.baselineSaturation,
                      isDeviatedFromBaseline: widget.isDeviatedFromBaseline,
                      puckRadius: _puckRadiusDp,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _VerticalLumaBar extends StatefulWidget {
  const _VerticalLumaBar({
    required this.barKey,
    required this.semanticsLabel,
    required this.height,
    required this.width,
    required this.luma,
    required this.baselineLuma,
    required this.isDeviatedFromBaseline,
    required this.onChanged,
    required this.onStartExpand,
    required this.onEndExpand,
  });

  final Key barKey;
  final String semanticsLabel;
  final double height;
  final double width;
  final double luma;
  final double baselineLuma;
  final bool isDeviatedFromBaseline;
  final ValueChanged<double> onChanged;
  final double Function(Offset touchGlobal) onStartExpand;
  final VoidCallback onEndExpand;

  @override
  State<_VerticalLumaBar> createState() => _VerticalLumaBarState();
}

class _VerticalLumaBarState extends State<_VerticalLumaBar> {
  static const double _centerDetentSnap = 0.008;
  static const double _baselineDetentSnap = 0.008;
  static const double _verticalInsetDp = _sharedExpandedLumaVerticalInsetDp;
  static const double _holdMicroMoveThresholdDp = 1.5;
  static const double _wheelStepLuma = 0.02;
  static const double _wheelFineScale = 0.2;
  static const Duration _holdExpandDelay = Duration(milliseconds: 140);

  Timer? _holdTimer;
  double? _dragAnchorGlobalY;
  double _dragStartLuma = 0.0;
  double _activeExpandedHeight = 184.0;
  bool _isDragging = false;
  bool _isHoldExpanded = false;
  bool _ownsScrubEdit = false;
  bool _movedDuringHold = false;
  bool _suppressNextTapOnUp = false;
  _WheelDetentKind _lastDetent = _WheelDetentKind.none;

  void _setScrubEditActive(bool active) {
    if (_ownsScrubEdit == active) {
      return;
    }
    _ownsScrubEdit = active;
    if (active) {
      FilmLabInteractiveEditTracker.begin(
        FilmLabInteractiveEditKind.lumaVernier,
      );
    } else {
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.lumaVernier);
    }
  }

  @override
  void dispose() {
    _holdTimer?.cancel();
    _setScrubEditActive(false);
    super.dispose();
  }

  void _emitLuma(double rawLuma, {required bool allowBaselineSnap}) {
    final maxLuma = GradingToolsBounds.maxThreeWayLuma;
    final clamped = rawLuma.clamp(-maxLuma, maxLuma);
    if (clamped.abs() < _centerDetentSnap) {
      if (_lastDetent != _WheelDetentKind.neutral) {
        _lastDetent = _WheelDetentKind.neutral;
        unawaited(FilmicHapticService.instance.triggerDetent());
      }
      widget.onChanged(0.0);
      return;
    }
    if (allowBaselineSnap &&
        widget.baselineLuma.abs() >= _centerDetentSnap &&
        (clamped - widget.baselineLuma).abs() < _baselineDetentSnap) {
      if (_lastDetent != _WheelDetentKind.baseline) {
        _lastDetent = _WheelDetentKind.baseline;
        unawaited(FilmicHapticService.instance.triggerDetent());
      }
      widget.onChanged(widget.baselineLuma);
      return;
    }
    _lastDetent = _WheelDetentKind.none;
    widget.onChanged(clamped);
  }

  void _applyDirectTap(double localY) {
    final usable = math.max(1.0, widget.height - _verticalInsetDp * 2.0);
    final norm = (1.0 - ((localY - _verticalInsetDp) / usable)).clamp(0.0, 1.0);
    final mapped = (norm * 2.0 - 1.0) * GradingToolsBounds.maxThreeWayLuma;
    _emitLuma(mapped, allowBaselineSnap: false);
  }

  void _applyRelativeY(double globalY) {
    final anchorY = _dragAnchorGlobalY;
    if (anchorY == null) {
      return;
    }
    final maxLuma = GradingToolsBounds.maxThreeWayLuma;
    final travel = math.max(
      1.0,
      _activeExpandedHeight - _verticalInsetDp * 2.0,
    );
    final deltaNorm = (anchorY - globalY) / travel;
    _emitLuma(
      _dragStartLuma + deltaNorm * (maxLuma * 2.0),
      allowBaselineSnap: true,
    );
  }

  void _finishInteraction() {
    _holdTimer?.cancel();
    final wasOpen = _isDragging || _isHoldExpanded;
    _isDragging = false;
    _isHoldExpanded = false;
    _dragAnchorGlobalY = null;
    _setScrubEditActive(false);
    if (wasOpen) {
      widget.onEndExpand();
    }
  }

  void _handleWheelSignal(PointerSignalEvent event) {
    if (event is! PointerScrollEvent) {
      return;
    }
    final rawDelta = event.scrollDelta.dy != 0.0
        ? -event.scrollDelta.dy
        : event.scrollDelta.dx;
    if (rawDelta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(event, (resolved) {
      if (!mounted || resolved is! PointerScrollEvent) {
        return;
      }
      final delta = resolved.scrollDelta.dy != 0.0
          ? -resolved.scrollDelta.dy
          : resolved.scrollDelta.dx;
      if (delta == 0.0) {
        return;
      }
      final step =
          _wheelStepLuma *
          (HardwareKeyboard.instance.isShiftPressed ? _wheelFineScale : 1.0);
      final maxLuma = GradingToolsBounds.maxThreeWayLuma;
      final next = (widget.luma + (delta > 0.0 ? step : -step)).clamp(
        -maxLuma,
        maxLuma,
      );
      unawaited(FilmicHapticService.instance.triggerDetent());
      widget.onChanged(next);
    });
  }

  @override
  Widget build(BuildContext context) {
    final maxLuma = GradingToolsBounds.maxThreeWayLuma;
    final norm = ((widget.luma / maxLuma) * 0.5 + 0.5).clamp(0.0, 1.0);
    final baselineNorm = ((widget.baselineLuma / maxLuma) * 0.5 + 0.5).clamp(
      0.0,
      1.0,
    );
    return Semantics(
      label: widget.semanticsLabel,
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeUpDown,
        child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerSignal: _handleWheelSignal,
          onPointerMove: (e) {
            if (_isHoldExpanded && !_isDragging) {
              final anchorY = _dragAnchorGlobalY;
              if (anchorY != null &&
                  (e.position.dy - anchorY).abs() > _holdMicroMoveThresholdDp) {
                _movedDuringHold = true;
              }
              _applyRelativeY(e.position.dy);
            }
          },
          onPointerUp: (e) {
            _holdTimer?.cancel();
            final suppress = _suppressNextTapOnUp;
            _suppressNextTapOnUp = false;
            if (_isDragging) {
              return;
            }
            if (_isHoldExpanded) {
              _finishInteraction();
              return;
            }
            if (!suppress && !_movedDuringHold) {
              _applyDirectTap(e.localPosition.dy);
            }
            _movedDuringHold = false;
          },
          onPointerCancel: (_) {
            if (!_isDragging) {
              _finishInteraction();
            }
          },
          child: GestureDetector(
            key: widget.barKey,
            behavior: HitTestBehavior.opaque,
            onVerticalDragDown: (details) {
              _holdTimer?.cancel();
              _dragAnchorGlobalY = details.globalPosition.dy;
              _dragStartLuma = widget.luma;
              _isDragging = false;
              _isHoldExpanded = false;
              _movedDuringHold = false;
              _suppressNextTapOnUp = false;
              _lastDetent = widget.luma.abs() < _centerDetentSnap
                  ? _WheelDetentKind.neutral
                  : _WheelDetentKind.none;
              final touchDown = details.globalPosition;
              _holdTimer = Timer(_holdExpandDelay, () {
                if (!mounted || _isDragging) {
                  return;
                }
                _isHoldExpanded = true;
                _suppressNextTapOnUp = true;
                _setScrubEditActive(true);
                _activeExpandedHeight = widget.onStartExpand(touchDown);
              });
            },
            onVerticalDragStart: (details) {
              _holdTimer?.cancel();
              _suppressNextTapOnUp = true;
              if (!_isHoldExpanded) {
                _dragAnchorGlobalY = details.globalPosition.dy;
                _dragStartLuma = widget.luma;
                _setScrubEditActive(true);
                _activeExpandedHeight = widget.onStartExpand(
                  details.globalPosition,
                );
              }
              _isDragging = true;
            },
            onVerticalDragUpdate: (details) =>
                _applyRelativeY(details.globalPosition.dy),
            onVerticalDragEnd: (_) => _finishInteraction(),
            onVerticalDragCancel: _finishInteraction,
            onDoubleTap: () {
              _finishInteraction();
              unawaited(FilmicHapticService.instance.triggerDetent());
              widget.onChanged(widget.baselineLuma);
            },
            child: SizedBox(
              width: widget.width,
              height: widget.height,
              child: CustomPaint(
                painter: _VerticalLumaBarPainter(
                  norm: norm,
                  baselineNorm: baselineNorm,
                  isDeviatedFromBaseline: widget.isDeviatedFromBaseline,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
