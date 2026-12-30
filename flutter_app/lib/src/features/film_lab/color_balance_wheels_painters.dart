part of 'color_balance_wheels_widget.dart';

String _formatWheelReadout(ColorBalanceWheelValue value) {
  final satPct = (value.saturation * _wheelPercentScale).round();
  final hueInt = value.hueDeg.round() % _wheelFullCircleInt;
  final lumaInt = (value.luma * _wheelPercentScale).round();
  final signedLuma = lumaInt > 0 ? '+$lumaInt' : '$lumaInt';
  if (satPct == 0) {
    return lumaInt == 0 ? GradingToolsStrings.wheelNeutralLabel : signedLuma;
  }
  final lumaSuffix = lumaInt == 0 ? '' : ' $signedLuma';
  return '$hueInt° · $satPct%$lumaSuffix';
}

String _formatLumaReadout(double luma) {
  final lumaInt = (luma * _wheelPercentScale).round();
  if (lumaInt == 0) {
    return GradingToolsStrings.wheelNeutralLabel;
  }
  return lumaInt > 0 ? '+$lumaInt' : '$lumaInt';
}

class _ExpandedColorWheelOverlay extends StatelessWidget {
  const _ExpandedColorWheelOverlay({
    required this.snapshotNotifier,
    required this.visibleNotifier,
  });

  static const Duration _animDuration = Duration(milliseconds: 140);
  static const double _collapsedScale = 0.84;
  static const double _glassSurfaceAlpha = 0.78;
  static const double _glassBlurSigma = 16.0;
  static const double _stripCornerRadiusDp = 2.0;
  static const double _shadowAlpha = 0.42;
  static const double _shadowBlurRadius = 22.0;
  static const double _shadowOffsetY = 5.0;
  static const double _expandedLumaBarWidthDp = 26.0;

  final ValueNotifier<_ExpandedWheelSnapshot?> snapshotNotifier;
  final ValueNotifier<bool> visibleNotifier;

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<_ExpandedWheelSnapshot?>(
      valueListenable: snapshotNotifier,
      builder: (context, snapshot, _) {
        if (snapshot == null) {
          return const SizedBox.shrink();
        }
        final isDeviated = snapshot.value.differsFrom(snapshot.baseline);
        final isLuma = snapshot.control == _WheelPrecisionControl.luma;
        final lumaDeviated =
            (snapshot.value.luma - snapshot.baseline.luma).abs() >
            LayoutConstants.floatComparisonEpsilon;
        final maxLuma = GradingToolsBounds.maxThreeWayLuma;
        final norm = ((snapshot.value.luma / maxLuma) * 0.5 + 0.5).clamp(
          0.0,
          1.0,
        );
        final baselineNorm = ((snapshot.baseline.luma / maxLuma) * 0.5 + 0.5)
            .clamp(0.0, 1.0);
        final stripRadius = BorderRadius.circular(_stripCornerRadiusDp);

        final Widget floatingInstrument = isLuma
            ? DecoratedBox(
                key: GradingToolsKeys.colorWheelExpandedOverlay,
                decoration: BoxDecoration(
                  borderRadius: stripRadius,
                  boxShadow: <BoxShadow>[
                    BoxShadow(
                      color: FilmicColors.obsidianChassis.withValues(
                        alpha: _shadowAlpha,
                      ),
                      blurRadius: _shadowBlurRadius,
                      offset: const Offset(0.0, _shadowOffsetY),
                    ),
                  ],
                ),
                child: ClipRRect(
                  borderRadius: stripRadius,
                  child: BackdropFilter(
                    filter: ui.ImageFilter.blur(
                      sigmaX: _glassBlurSigma,
                      sigmaY: _glassBlurSigma,
                    ),
                    child: ColoredBox(
                      color: FilmicColors.vulcaniteSurface.withValues(
                        alpha: _glassSurfaceAlpha,
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          vertical: _sharedExpandedLumaStripPadYDp,
                        ),
                        child: Center(
                          child: SizedBox(
                            key: GradingToolsKeys.colorWheelExpandedLuma,
                            width: _expandedLumaBarWidthDp,
                            height: snapshot.instrumentExtent,
                            child: CustomPaint(
                              painter: _VerticalLumaBarPainter(
                                norm: norm,
                                baselineNorm: baselineNorm,
                                isDeviatedFromBaseline: lumaDeviated,
                                isExpandedPrecision: true,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              )
            : DecoratedBox(
                key: GradingToolsKeys.colorWheelExpandedOverlay,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  boxShadow: <BoxShadow>[
                    BoxShadow(
                      color: FilmicColors.obsidianChassis.withValues(
                        alpha: _shadowAlpha,
                      ),
                      blurRadius: _shadowBlurRadius,
                      offset: const Offset(0.0, _shadowOffsetY),
                    ),
                  ],
                ),
                child: ClipOval(
                  child: BackdropFilter(
                    filter: ui.ImageFilter.blur(
                      sigmaX: _glassBlurSigma,
                      sigmaY: _glassBlurSigma,
                    ),
                    child: SizedBox.square(
                      key: GradingToolsKeys.colorWheelExpandedDisc,
                      dimension: snapshot.instrumentExtent,
                      child: Stack(
                        fit: StackFit.expand,
                        children: <Widget>[
                          const RepaintBoundary(
                            child: CustomPaint(
                              isComplex: true,
                              painter: _PolarColorDiscFacePainter(
                                puckRadius: _sharedExpandedPuckRadiusDp,
                                isExpandedPrecision: true,
                              ),
                            ),
                          ),
                          CustomPaint(
                            willChange: true,
                            painter: _PolarColorDiscPuckPainter(
                              hueDeg: snapshot.value.hueDeg,
                              saturation: snapshot.value.saturation,
                              baselineHueDeg: snapshot.baseline.hueDeg,
                              baselineSaturation: snapshot.baseline.saturation,
                              isDeviatedFromBaseline: isDeviated,
                              puckRadius: _sharedExpandedPuckRadiusDp,
                              isExpandedPrecision: true,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              );

        return Positioned.fromRect(
          rect: snapshot.instrumentRect,
          child: IgnorePointer(
            child: Material(
              type: MaterialType.transparency,
              child: ValueListenableBuilder<bool>(
                valueListenable: visibleNotifier,
                builder: (context, visible, child) => AnimatedOpacity(
                  duration: _animDuration,
                  curve: Curves.easeOutCubic,
                  opacity: visible ? 1.0 : 0.0,
                  child: AnimatedScale(
                    duration: _animDuration,
                    curve: Curves.easeOutCubic,
                    alignment: snapshot.scaleAlignment,
                    scale: visible ? 1.0 : _collapsedScale,
                    child: child,
                  ),
                ),
                child: floatingInstrument,
              ),
            ),
          ),
        );
      },
    );
  }
}

abstract final class _PolarColorDiscPainter {
  static const Color _wellCenterColor = Color(0xFF1A1C22);
  static const Color _wellMidColor = Color(0xFF1F222A);
  static const Color _wellEdgeColor = Color(0xFF262A33);
  static const Color _expandedWellCenterColor = Color(0xD81C1F26);
  static const Color _expandedWellMidColor = Color(0xDE22262F);
  static const Color _expandedWellEdgeColor = Color(0xE6282C36);
  static const List<double> _wellStops = <double>[0.0, 0.65, 1.0];

  static const List<Color> _hueSpectrum = <Color>[
    Color(0xFFFF4B4B),
    Color(0xFFFFC238),
    Color(0xFF42D66A),
    Color(0xFF28CBE8),
    Color(0xFF4D79FF),
    Color(0xFFD654FF),
    Color(0xFFFF4B4B),
  ];

  static const double _ambientTintAlpha = 0.78;
  static const double _expandedAmbientTintAlpha = 0.84;
  static const List<double> _ambientMaskStops = <double>[
    0.0,
    0.14,
    0.48,
    0.82,
    1.0,
  ];
  static const double _ambientMaskInnerAlpha = 0.18;
  static const double _ambientMaskMidAlpha = 0.56;
  static const double _ambientMaskOuterAlpha = 0.86;
  static const double _rimStrokeWidth = 3.0;
  static const double _expandedRimStrokeWidth = _sharedExpandedRimStrokeWidthDp;
  static const double _rimAlpha = 0.96;
  static const double _innerBevelStrokeWidth = 0.75;
  static const double _innerBevelAlpha = 0.36;
  static const double _specularRimAlpha = 0.11;

  static const List<double> _restingRingSaturations = <double>[0.20, 0.55];
  static const List<double> _expandedRingSaturations = <double>[
    0.10,
    0.25,
    0.50,
    0.75,
  ];
  static const double _ringAlpha = 0.16;
  static const double _expandedRingAlpha = 0.20;
  static const double _reticleStrokeWidth = 0.65;
  static const double _crosshairExtentFraction = 0.85;
  static const double _crosshairCenterGapDp = 4.5;
  static const double _crosshairAlpha = 0.20;
  static const int _degreeTickCount = 12;
  static const int _cardinalTickStride = 3;
  static const double _restingTickLengthDp = 2.2;
  static const double _restingMajorTickLengthDp = 3.6;
  static const double _restingTickInsetDp = 2.8;
  static const double _restingTickAlpha = 0.22;
  static const double _minorTickLengthDp = 4.5;
  static const double _majorTickLengthDp = 7.5;
  static const double _tickInsetDp = 4.5;
  static const double _tickAlpha = 0.30;
  static const double _originPipRadiusDp = 1.3;
  static const double _originPipAlpha = 0.58;

  static const double _baselineMarkerRadiusDp = 2.3;
  static const double _expandedBaselineMarkerRadiusDp = 3.1;
  static const double _baselineMarkerAlpha = 0.52;
  static const double _baselineMarkerStrokeWidth = 0.95;

  static const double _activeSatThreshold = 0.01;
  static const double _tetherStartAlpha = 0.24;
  static const double _tetherEndAlpha = 0.80;
  static const double _tetherStrokeWidth = 1.15;
  static const double _puckShadowSpreadDp = 3.5;
  static const double _puckShadowAlpha = 0.54;
  static const double _puckShadowMidAlpha = 0.24;
  static const List<double> _puckShadowStops = <double>[0.0, 0.55, 1.0];
  static const double _wellMidStop = 0.65;
  static const double _puckCoreInsetDp = 1.45;
  static const double _puckRimStrokeWidth = 1.35;
  static const double _puckRestingRimAlpha = 0.90;
  static const double _puckExpandedHaloExpandDp = 4.0;
  static const double _puckExpandedHaloAlpha = 0.22;
  static const double _puckTintMinSat = 0.38;
  static const double _puckTintMaxSat = 0.96;
  static const double _puckTintValue = 0.98;

  /// Evaluates the opaque resting well color at radial fraction [t] in `[0, 1]`.
  static Color _restingWellColorAt(double t) {
    if (t <= _wellMidStop) {
      return Color.lerp(
        _wellCenterColor,
        _wellMidColor,
        (t / _wellMidStop).clamp(0.0, 1.0),
      )!;
    }
    return Color.lerp(
      _wellMidColor,
      _wellEdgeColor,
      ((t - _wellMidStop) / (1.0 - _wellMidStop)).clamp(0.0, 1.0),
    )!;
  }

  /// Precomputed radial veil colors (`wellColor(t)` with alpha `1 - tintAlpha * maskAlpha(t)`)
  /// so compositing over an opaque [SweepGradient] yields the exact same OKab tint wash as
  /// `saveLayer` + `BlendMode.dstIn` with zero offscreen render pass.
  static final List<Color> _restingWellVeilColors = <Color>[
    _restingWellColorAt(
      _ambientMaskStops[0],
    ).withValues(alpha: 1.0 - _ambientTintAlpha * 0.0),
    _restingWellColorAt(
      _ambientMaskStops[1],
    ).withValues(alpha: 1.0 - _ambientTintAlpha * _ambientMaskInnerAlpha),
    _restingWellColorAt(
      _ambientMaskStops[2],
    ).withValues(alpha: 1.0 - _ambientTintAlpha * _ambientMaskMidAlpha),
    _restingWellColorAt(
      _ambientMaskStops[3],
    ).withValues(alpha: 1.0 - _ambientTintAlpha * _ambientMaskOuterAlpha),
    _restingWellColorAt(
      _ambientMaskStops[4],
    ).withValues(alpha: 1.0 - _ambientTintAlpha),
  ];

  static final List<Color> _restingRimSpectrum = _hueSpectrum
      .map((c) => c.withValues(alpha: _rimAlpha))
      .toList(growable: false);

  static final List<Color> _expandedTintSpectrum = _hueSpectrum
      .map((c) => c.withValues(alpha: _expandedAmbientTintAlpha))
      .toList(growable: false);

  static Offset pointFor({
    required Offset center,
    required double travel,
    required double deg,
    required double sat,
  }) {
    final rad = deg * math.pi / _wheelHalfCircleDeg;
    final displayR = colorWheelDisplayRadiusFromSaturation(sat);
    return Offset(
      center.dx + math.cos(rad) * displayR * travel,
      center.dy + math.sin(rad) * displayR * travel,
    );
  }

  static void paintStaticDiscFace(
    Canvas canvas,
    Size size, {
    required double puckRadius,
    required bool isExpandedPrecision,
  }) {
    final radius = size.shortestSide * 0.5;
    final center = Offset(size.width * 0.5, size.height * 0.5);
    final rect = Rect.fromCircle(center: center, radius: radius);
    final rimWidth = isExpandedPrecision
        ? _expandedRimStrokeWidth
        : _rimStrokeWidth;

    if (isExpandedPrecision) {
      // Translucent frosted glass well + chromatic wash for the floating overlay.
      canvas.drawCircle(
        center,
        radius,
        Paint()
          ..shader = const RadialGradient(
            colors: <Color>[
              _expandedWellCenterColor,
              _expandedWellMidColor,
              _expandedWellEdgeColor,
            ],
            stops: _wellStops,
          ).createShader(rect),
      );
      canvas.saveLayer(rect, Paint());
      canvas.drawCircle(
        center,
        radius - rimWidth * 0.5,
        Paint()
          ..shader = SweepGradient(
            colors: _expandedTintSpectrum,
          ).createShader(rect),
      );
      canvas.drawCircle(
        center,
        radius,
        Paint()
          ..blendMode = BlendMode.dstIn
          ..shader = RadialGradient(
            colors: <Color>[
              FilmicColors.obsidianChassis.withValues(alpha: 0.0),
              FilmicColors.obsidianChassis.withValues(
                alpha: _ambientMaskInnerAlpha,
              ),
              FilmicColors.obsidianChassis.withValues(
                alpha: _ambientMaskMidAlpha,
              ),
              FilmicColors.obsidianChassis.withValues(
                alpha: _ambientMaskOuterAlpha,
              ),
              FilmicColors.obsidianChassis,
            ],
            stops: _ambientMaskStops,
          ).createShader(rect),
      );
      canvas.restore();
    } else {
      // Resting disc: draw opaque well base, full chromatic sweep, and the
      // mathematically equivalent radial graphite veil — zero `saveLayer` / offscreen pass.
      canvas.drawCircle(center, radius, Paint()..color = _wellEdgeColor);
      canvas.drawCircle(
        center,
        radius - rimWidth * 0.5,
        Paint()
          ..shader = const SweepGradient(
            colors: _hueSpectrum,
          ).createShader(rect),
      );
      canvas.drawCircle(
        center,
        radius - rimWidth * 0.5,
        Paint()
          ..shader = RadialGradient(
            colors: _restingWellVeilColors,
            stops: _ambientMaskStops,
          ).createShader(rect),
      );
    }

    // 3. Crisp precision chromatic rim halo + subtle anodized bevel highlight.
    canvas.drawCircle(
      center,
      radius - rimWidth * 0.5,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = rimWidth
        ..isAntiAlias = true
        ..shader = SweepGradient(
          colors: isExpandedPrecision ? _hueSpectrum : _restingRimSpectrum,
        ).createShader(rect),
    );
    canvas.drawCircle(
      center,
      radius - rimWidth,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = _innerBevelStrokeWidth
        ..color = FilmicColors.obsidianChassis.withValues(
          alpha: _innerBevelAlpha,
        ),
    );
    canvas.drawCircle(
      center,
      radius - _innerBevelStrokeWidth * 0.5,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = _innerBevelStrokeWidth
        ..shader = LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: <Color>[
            FilmicColors.silverHalidePrimary.withValues(
              alpha: _specularRimAlpha,
            ),
            FilmicColors.silverHalidePrimary.withValues(alpha: 0.0),
            FilmicColors.silverHalidePrimary.withValues(
              alpha: _specularRimAlpha * 0.5,
            ),
          ],
        ).createShader(rect),
    );

    final travel = (radius - puckRadius - rimWidth * 0.5).clamp(1.0, radius);

    // 4. Perceptual concentric reticle rings, crosshairs & 12-hour 30° ticks.
    final ringPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = _reticleStrokeWidth
      ..color = FilmicColors.silverHalidePrimary.withValues(
        alpha: isExpandedPrecision ? _expandedRingAlpha : _ringAlpha,
      );
    final ringSats = isExpandedPrecision
        ? _expandedRingSaturations
        : _restingRingSaturations;
    for (final ringSat in ringSats) {
      final ringR = colorWheelDisplayRadiusFromSaturation(ringSat) * travel;
      canvas.drawCircle(center, ringR, ringPaint);
    }

    final tickPaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(
        alpha: isExpandedPrecision ? _tickAlpha : _restingTickAlpha,
      )
      ..strokeWidth = _reticleStrokeWidth
      ..strokeCap = StrokeCap.round;
    final tickInset = isExpandedPrecision ? _tickInsetDp : _restingTickInsetDp;
    final outerTickR = radius - rimWidth - tickInset;
    for (var i = 0; i < _degreeTickCount; i++) {
      final angle = (i * 2.0 * math.pi) / _degreeTickCount;
      final isCardinal = i % _cardinalTickStride == 0;
      final len = isExpandedPrecision
          ? (isCardinal ? _majorTickLengthDp : _minorTickLengthDp)
          : (isCardinal ? _restingMajorTickLengthDp : _restingTickLengthDp);
      final innerTickR = outerTickR - len;
      final cosA = math.cos(angle);
      final sinA = math.sin(angle);
      canvas.drawLine(
        Offset(center.dx + cosA * innerTickR, center.dy + sinA * innerTickR),
        Offset(center.dx + cosA * outerTickR, center.dy + sinA * outerTickR),
        tickPaint,
      );
    }

    final guidePaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(
        alpha: _crosshairAlpha,
      )
      ..strokeWidth = _reticleStrokeWidth;
    final extent = radius * _crosshairExtentFraction;
    if (extent > _crosshairCenterGapDp) {
      canvas.drawLine(
        Offset(center.dx - extent, center.dy),
        Offset(center.dx - _crosshairCenterGapDp, center.dy),
        guidePaint,
      );
      canvas.drawLine(
        Offset(center.dx + _crosshairCenterGapDp, center.dy),
        Offset(center.dx + extent, center.dy),
        guidePaint,
      );
      canvas.drawLine(
        Offset(center.dx, center.dy - extent),
        Offset(center.dx, center.dy - _crosshairCenterGapDp),
        guidePaint,
      );
      canvas.drawLine(
        Offset(center.dx, center.dy + _crosshairCenterGapDp),
        Offset(center.dx, center.dy + extent),
        guidePaint,
      );
    }
    canvas.drawCircle(
      center,
      _originPipRadiusDp,
      Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(
          alpha: _originPipAlpha,
        ),
    );
  }

  static void paintDynamicPuck(
    Canvas canvas,
    Size size, {
    required double hueDeg,
    required double saturation,
    required double baselineHueDeg,
    required double baselineSaturation,
    required bool isDeviatedFromBaseline,
    required double puckRadius,
    required bool isExpandedPrecision,
  }) {
    final radius = size.shortestSide * 0.5;
    final center = Offset(size.width * 0.5, size.height * 0.5);
    final rimWidth = isExpandedPrecision
        ? _expandedRimStrokeWidth
        : _rimStrokeWidth;
    final travel = (radius - puckRadius - rimWidth * 0.5).clamp(1.0, radius);

    final sat = saturation.clamp(0.0, 1.0);
    final puck = pointFor(
      center: center,
      travel: travel,
      deg: hueDeg,
      sat: sat,
    );

    // Subtle ghost ring marking the stock's home position when deviated.
    if (isDeviatedFromBaseline && baselineSaturation > _activeSatThreshold) {
      final home = pointFor(
        center: center,
        travel: travel,
        deg: baselineHueDeg,
        sat: baselineSaturation,
      );
      canvas.drawCircle(
        home,
        isExpandedPrecision
            ? _expandedBaselineMarkerRadiusDp
            : _baselineMarkerRadiusDp,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = _baselineMarkerStrokeWidth
          ..color = FilmicColors.silverHalidePrimary.withValues(
            alpha: _baselineMarkerAlpha,
          ),
      );
    }

    // 5. Gradient hairline vector tether from origin to active puck.
    final puckFill = sat > _activeSatThreshold
        ? HSVColor.fromAHSV(
            1.0,
            hueDeg % _wheelFullCircleDeg,
            colorWheelDisplayRadiusFromSaturation(
              sat,
            ).clamp(_puckTintMinSat, _puckTintMaxSat),
            _puckTintValue,
          ).toColor()
        : FilmicColors.silverHalidePrimary;
    if (sat > _activeSatThreshold) {
      final delta = puck - center;
      final dist = delta.distance;
      if (dist > puckRadius + _originPipRadiusDp) {
        final dir = delta / dist;
        final start = center + dir * _originPipRadiusDp;
        final end = puck - dir * puckRadius;
        canvas.drawLine(
          start,
          end,
          Paint()
            ..shader = LinearGradient(
              colors: <Color>[
                FilmicColors.silverHalidePrimary.withValues(
                  alpha: _tetherStartAlpha,
                ),
                puckFill.withValues(alpha: _tetherEndAlpha),
              ],
            ).createShader(Rect.fromPoints(start, end))
            ..strokeWidth = _tetherStrokeWidth
            ..strokeCap = StrokeCap.round,
        );
      }
    }

    // 6. Tactile precision puck (soft radial shadow — zero Gaussian blur shader).
    if (isExpandedPrecision) {
      canvas.drawCircle(
        puck,
        puckRadius + _puckExpandedHaloExpandDp,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = _reticleStrokeWidth
          ..color =
              (isDeviatedFromBaseline
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.silverHalidePrimary)
                  .withValues(alpha: _puckExpandedHaloAlpha),
      );
    }
    final shadowRadius = puckRadius + _puckShadowSpreadDp;
    canvas.drawCircle(
      puck,
      shadowRadius,
      Paint()
        ..shader = RadialGradient(
          colors: <Color>[
            FilmicColors.obsidianChassis.withValues(alpha: _puckShadowAlpha),
            FilmicColors.obsidianChassis.withValues(alpha: _puckShadowMidAlpha),
            FilmicColors.obsidianChassis.withValues(alpha: 0.0),
          ],
          stops: _puckShadowStops,
        ).createShader(Rect.fromCircle(center: puck, radius: shadowRadius)),
    );
    canvas.drawCircle(
      puck,
      puckRadius,
      Paint()..color = FilmicColors.obsidianChassis,
    );
    canvas.drawCircle(
      puck,
      puckRadius - _puckCoreInsetDp,
      Paint()..color = puckFill,
    );
    canvas.drawCircle(
      puck,
      puckRadius,
      Paint()
        ..color = isDeviatedFromBaseline
            ? FilmicColors.brassDialAccent
            : FilmicColors.silverHalidePrimary.withValues(
                alpha: _puckRestingRimAlpha,
              )
        ..style = PaintingStyle.stroke
        ..strokeWidth = _puckRimStrokeWidth
        ..isAntiAlias = true,
    );
  }
}

/// Static background face painter for resting color wheels so dragging the puck
/// never re-rasterizes the chromatic sweep or tick rings.
class _PolarColorDiscFacePainter extends CustomPainter {
  const _PolarColorDiscFacePainter({
    required this.puckRadius,
    this.isExpandedPrecision = false,
  });

  final double puckRadius;
  final bool isExpandedPrecision;

  @override
  void paint(Canvas canvas, Size size) {
    _PolarColorDiscPainter.paintStaticDiscFace(
      canvas,
      size,
      puckRadius: puckRadius,
      isExpandedPrecision: isExpandedPrecision,
    );
  }

  @override
  bool shouldRepaint(_PolarColorDiscFacePainter oldDelegate) =>
      oldDelegate.puckRadius != puckRadius ||
      oldDelegate.isExpandedPrecision != isExpandedPrecision;
}

/// Lightweight foreground puck & tether painter layered over [_PolarColorDiscFacePainter].
class _PolarColorDiscPuckPainter extends CustomPainter {
  const _PolarColorDiscPuckPainter({
    required this.hueDeg,
    required this.saturation,
    required this.baselineHueDeg,
    required this.baselineSaturation,
    required this.isDeviatedFromBaseline,
    required this.puckRadius,
    this.isExpandedPrecision = false,
  });

  final double hueDeg;
  final double saturation;
  final double baselineHueDeg;
  final double baselineSaturation;
  final bool isDeviatedFromBaseline;
  final double puckRadius;
  final bool isExpandedPrecision;

  @override
  void paint(Canvas canvas, Size size) {
    _PolarColorDiscPainter.paintDynamicPuck(
      canvas,
      size,
      hueDeg: hueDeg,
      saturation: saturation,
      baselineHueDeg: baselineHueDeg,
      baselineSaturation: baselineSaturation,
      isDeviatedFromBaseline: isDeviatedFromBaseline,
      puckRadius: puckRadius,
      isExpandedPrecision: isExpandedPrecision,
    );
  }

  @override
  bool shouldRepaint(_PolarColorDiscPuckPainter oldDelegate) =>
      oldDelegate.hueDeg != hueDeg ||
      oldDelegate.saturation != saturation ||
      oldDelegate.baselineHueDeg != baselineHueDeg ||
      oldDelegate.baselineSaturation != baselineSaturation ||
      oldDelegate.isDeviatedFromBaseline != isDeviatedFromBaseline ||
      oldDelegate.puckRadius != puckRadius ||
      oldDelegate.isExpandedPrecision != isExpandedPrecision;
}

/// Machined vertical Vernier luminance scale matching `VernierTrackPainter`.
class _VerticalLumaBarPainter extends CustomPainter {
  const _VerticalLumaBarPainter({
    required this.norm,
    required this.baselineNorm,
    required this.isDeviatedFromBaseline,
    this.isExpandedPrecision = false,
  });

  static const double _verticalInsetDp = _sharedExpandedLumaVerticalInsetDp;
  static const int _restingTickCount = 16;
  static const int _expandedTickCount = 32;
  static const int _restingMajorModulo = 8;
  static const int _restingMidModulo = 4;
  static const int _expandedMajorModulo = 8;
  static const int _expandedMidModulo = 4;
  static const double _restingMajorHalfLenDp = 3.6;
  static const double _restingMidHalfLenDp = 2.5;
  static const double _restingMinorHalfLenDp = 1.6;
  static const double _expandedMajorHalfLenDp = 7.0;
  static const double _expandedMidHalfLenDp = 4.8;
  static const double _expandedMinorHalfLenDp = 2.9;
  static const double _spineAlpha = 0.62;
  static const double _expandedSpineAlpha = 0.85;
  static const double _majorTickAlpha = 0.66;
  static const double _expandedMajorTickAlpha = 0.88;
  static const double _minorTickAlpha = 0.40;
  static const double _expandedMinorTickAlpha = 0.58;
  static const double _majorTickStrokeWidth = 0.95;
  static const double _minorTickStrokeWidth = 0.75;
  static const double _activeLineStrokeWidth = 1.5;
  static const double _expandedActiveLineStrokeWidth = 2.0;
  static const double _activeLineAlpha = 0.85;
  static const double _originNotchAlpha = 0.78;
  static const double _originNotchStrokeWidth = 1.05;
  static const double _originNotchHalfLenDp = 2.8;
  static const double _originTriangleOffsetDp = 7.6;
  static const double _originTriangleHalfBaseDp = 2.1;
  static const double _restingNeedleHalfLeftDp = 3.2;
  static const double _restingNeedleHalfRightDp = 4.5;
  static const double _expandedNeedleHalfLeftDp = 3.8;
  static const double _expandedNeedleHalfRightDp = 8.0;
  static const double _restingNeedleStrokeWidth = 1.6;
  static const double _expandedNeedleStrokeWidth = 2.0;
  static const double _expandedPointerTipOffsetDp = 4.2;
  static const double _expandedPointerBaseOffsetDp = 9.0;
  static const double _expandedPointerHalfWidthDp = 3.4;
  static const double _restingPointerTipOffsetDp = 2.6;
  static const double _restingPointerBaseOffsetDp = 5.2;
  static const double _restingPointerHalfWidthDp = 2.1;
  static const double _minFillSpanDp = 0.5;
  static const double _spineXFractionResting = 0.54;
  static const double _spineXFractionExpanded = 0.56;

  final double norm;
  final double baselineNorm;
  final bool isDeviatedFromBaseline;
  final bool isExpandedPrecision;

  static double _normToY(double n, double trackTop, double trackHeight) =>
      trackTop + (1.0 - n.clamp(0.0, 1.0)) * trackHeight;

  @override
  void paint(Canvas canvas, Size size) {
    final centerX =
        size.width *
        (isExpandedPrecision
            ? _spineXFractionExpanded
            : _spineXFractionResting);
    final trackTop = _verticalInsetDp;
    final trackHeight = math.max(1.0, size.height - _verticalInsetDp * 2.0);
    final accent = isDeviatedFromBaseline
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;

    // 1. Hairline vertical spine rule.
    canvas.drawLine(
      Offset(centerX, trackTop),
      Offset(centerX, trackTop + trackHeight),
      Paint()
        ..strokeWidth = LayoutConstants.hairlineThickness
        ..color = FilmicColors.hairlineDivider.withValues(
          alpha: isExpandedPrecision ? _expandedSpineAlpha : _spineAlpha,
        ),
    );

    // 2. Graduated horizontal Vernier ticks (16 resting, 32 expanded).
    final tickCount = isExpandedPrecision
        ? _expandedTickCount
        : _restingTickCount;
    final majorMod = isExpandedPrecision
        ? _expandedMajorModulo
        : _restingMajorModulo;
    final midMod = isExpandedPrecision ? _expandedMidModulo : _restingMidModulo;
    final majorPaint = Paint()
      ..strokeWidth = _majorTickStrokeWidth
      ..color = FilmicColors.seleniumSecondary.withValues(
        alpha: isExpandedPrecision ? _expandedMajorTickAlpha : _majorTickAlpha,
      );
    final minorPaint = Paint()
      ..strokeWidth = _minorTickStrokeWidth
      ..color = FilmicColors.engravingMuted.withValues(
        alpha: isExpandedPrecision ? _expandedMinorTickAlpha : _minorTickAlpha,
      );
    final originTol = 0.5 / tickCount;
    for (var i = 0; i <= tickCount; i++) {
      final t = i / tickCount;
      if ((t - baselineNorm).abs() < originTol) {
        continue;
      }
      final y = _normToY(t, trackTop, trackHeight);
      final isMajor = i % majorMod == 0;
      final isMid = i % midMod == 0;
      final halfLen = isExpandedPrecision
          ? (isMajor
                ? _expandedMajorHalfLenDp
                : (isMid ? _expandedMidHalfLenDp : _expandedMinorHalfLenDp))
          : (isMajor
                ? _restingMajorHalfLenDp
                : (isMid ? _restingMidHalfLenDp : _restingMinorHalfLenDp));
      canvas.drawLine(
        Offset(centerX - halfLen, y),
        Offset(centerX + halfLen, y),
        isMajor ? majorPaint : minorPaint,
      );
    }

    // 3. Thin straight active modulation hairline from baseline to current value.
    final baseY = _normToY(baselineNorm, trackTop, trackHeight);
    final needleY = _normToY(norm, trackTop, trackHeight);
    if ((needleY - baseY).abs() > _minFillSpanDp) {
      canvas.drawLine(
        Offset(centerX, baseY),
        Offset(centerX, needleY),
        Paint()
          ..color = accent.withValues(alpha: _activeLineAlpha)
          ..strokeWidth = isExpandedPrecision
              ? _expandedActiveLineStrokeWidth
              : _activeLineStrokeWidth
          ..strokeCap = StrokeCap.square,
      );
    }

    // 4. Engraved brass baseline detent notch (plus tiny triangle when expanded).
    final originColor = FilmicColors.brassDialAccent.withValues(
      alpha: _originNotchAlpha,
    );
    canvas.drawLine(
      Offset(centerX - _originNotchHalfLenDp, baseY),
      Offset(centerX + _originNotchHalfLenDp, baseY),
      Paint()
        ..color = originColor
        ..strokeWidth = _originNotchStrokeWidth,
    );
    if (isExpandedPrecision) {
      final detentTri = Path()
        ..moveTo(centerX + _originNotchHalfLenDp + 1.0, baseY)
        ..lineTo(
          centerX + _originTriangleOffsetDp,
          baseY - _originTriangleHalfBaseDp,
        )
        ..lineTo(
          centerX + _originTriangleOffsetDp,
          baseY + _originTriangleHalfBaseDp,
        )
        ..close();
      canvas.drawPath(detentTri, Paint()..color = originColor);
    }

    // 5. Machined thin straight horizontal needle + engraved triangle pointer wedge.
    final leftSpan = isExpandedPrecision
        ? _expandedNeedleHalfLeftDp
        : _restingNeedleHalfLeftDp;
    final rightSpan = isExpandedPrecision
        ? _expandedNeedleHalfRightDp
        : _restingNeedleHalfRightDp;
    canvas.drawLine(
      Offset(centerX - leftSpan, needleY),
      Offset(centerX + rightSpan, needleY),
      Paint()
        ..color = accent
        ..strokeWidth = isExpandedPrecision
            ? _expandedNeedleStrokeWidth
            : _restingNeedleStrokeWidth
        ..strokeCap = StrokeCap.square,
    );
    final tipOff = isExpandedPrecision
        ? _expandedPointerTipOffsetDp
        : _restingPointerTipOffsetDp;
    final baseOff = isExpandedPrecision
        ? _expandedPointerBaseOffsetDp
        : _restingPointerBaseOffsetDp;
    final halfW = isExpandedPrecision
        ? _expandedPointerHalfWidthDp
        : _restingPointerHalfWidthDp;
    final pointerTri = Path()
      ..moveTo(centerX - tipOff, needleY)
      ..lineTo(centerX - baseOff, needleY - halfW)
      ..lineTo(centerX - baseOff, needleY + halfW)
      ..close();
    canvas.drawPath(pointerTri, Paint()..color = accent);
  }

  @override
  bool shouldRepaint(_VerticalLumaBarPainter oldDelegate) =>
      oldDelegate.norm != norm ||
      oldDelegate.baselineNorm != baselineNorm ||
      oldDelegate.isDeviatedFromBaseline != isDeviatedFromBaseline ||
      oldDelegate.isExpandedPrecision != isExpandedPrecision;
}
