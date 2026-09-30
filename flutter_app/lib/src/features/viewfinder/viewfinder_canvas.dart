import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/scopes.dart';
import '../scopes/histogram_painter.dart';

/// Full-bleed phone camera viewfinder viewport with optional framing grid,
/// electronic horizon level, interactive A/B split curtain, floating focal-length pills,
/// and optional corner mini-histogram.
class ViewfinderCanvas extends StatelessWidget {
  const ViewfinderCanvas({
    super.key,
    required this.gradedBmpBytes,
    required this.ungradedBmpBytes,
    required this.gridMode,
    required this.lensPreset,
    required this.splitCompareEnabled,
    required this.splitCompareRatio,
    required this.falseColorEnabled,
    required this.focusDistanceM,
    required this.focusSharpnessScore,
    required this.stockCode,
    required this.onUpdateSplitRatio,
    this.stockName,
    this.scopes,
    this.showMiniHistogram = false,
    this.showLevelIndicator = false,
    this.rollAngleDegrees = 0.0,
    this.focusTapPoint,
    this.onSelectLens,
    this.onTapFocusPoint,
  });

  final Uint8List gradedBmpBytes;
  final Uint8List ungradedBmpBytes;
  final ViewfinderGridMode gridMode;
  final FocalLensPreset lensPreset;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final bool falseColorEnabled;
  final double focusDistanceM;
  final double focusSharpnessScore;
  final String stockCode;
  final String? stockName;
  final FrameScopes? scopes;
  final bool showMiniHistogram;
  final bool showLevelIndicator;
  final double rollAngleDegrees;
  final Offset? focusTapPoint;
  final ValueChanged<double> onUpdateSplitRatio;
  final ValueChanged<FocalLensPreset>? onSelectLens;
  final ValueChanged<Offset>? onTapFocusPoint;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
        vertical: LayoutConstants.space4,
      ),
      child: ClipRRect(
        borderRadius: BorderRadius.circular(LayoutConstants.radiusViewfinder),
        child: LayoutBuilder(
          builder: (context, constraints) {
            return GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTapUp: onTapFocusPoint != null
                  ? (details) {
                      if (constraints.maxWidth > 0 &&
                          constraints.maxHeight > 0) {
                        final nx = (details.localPosition.dx /
                                constraints.maxWidth)
                            .clamp(0.0, 1.0);
                        final ny = (details.localPosition.dy /
                                constraints.maxHeight)
                            .clamp(0.0, 1.0);
                        onTapFocusPoint!(Offset(nx, ny));
                      }
                    }
                  : null,
              onHorizontalDragUpdate: splitCompareEnabled
                  ? (details) {
                      if (constraints.maxWidth > 0) {
                        final next = splitCompareRatio +
                            (details.delta.dx / constraints.maxWidth);
                        onUpdateSplitRatio(next);
                      }
                    }
                  : null,
              child: Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  _buildBmpFrame(gradedBmpBytes),
                  if (splitCompareEnabled)
                    ClipRect(
                      clipper: _LeftCurtainClipper(
                        splitFraction: splitCompareRatio,
                      ),
                      child: _buildBmpFrame(ungradedBmpBytes),
                    ),
                  IgnorePointer(
                    child: CustomPaint(
                      painter: _ViewfinderGridPainter(
                        gridMode: gridMode,
                        splitCompareEnabled: splitCompareEnabled,
                        splitCompareRatio: splitCompareRatio,
                        showLevel: showLevelIndicator,
                        rollAngleDegrees: rollAngleDegrees,
                      ),
                    ),
                  ),
                  if (falseColorEnabled)
                    const Positioned(
                      left: LayoutConstants.space10,
                      top: LayoutConstants.space10,
                      child: _CompactIreLegendPill(),
                    ),
                  if (showMiniHistogram && scopes != null)
                    Positioned(
                      right: LayoutConstants.space10,
                      top: LayoutConstants.space10,
                      child: Container(
                        width: LayoutConstants.miniHistogramWidth,
                        height: LayoutConstants.miniHistogramHeight,
                        padding: const EdgeInsets.all(LayoutConstants.space4),
                        decoration: BoxDecoration(
                          color: FilmicColors.obsidianChassis
                              .withValues(alpha: 0.68),
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.radiusSmall,
                          ),
                          border: Border.all(
                            color: FilmicColors.hairlineDivider
                                .withValues(alpha: 0.7),
                          ),
                        ),
                        child: CustomPaint(
                          painter: HistogramPainter(scopes: scopes!),
                          child: const SizedBox.expand(),
                        ),
                      ),
                    ),
                  if (splitCompareEnabled) ...<Widget>[
                    const Positioned(
                      left: LayoutConstants.space10,
                      top: LayoutConstants.space10,
                      child: _CurtainPill(label: 'RAW'),
                    ),
                    Positioned(
                      right: LayoutConstants.space10,
                      top: LayoutConstants.space10,
                      child: _CurtainPill(label: stockName ?? stockCode),
                    ),
                  ],
                  if (focusTapPoint != null)
                    Positioned(
                      left: constraints.maxWidth * focusTapPoint!.dx - 28.0,
                      top: constraints.maxHeight * focusTapPoint!.dy - 28.0,
                      child: IgnorePointer(
                        child: Container(
                          width: 56.0,
                          height: 56.0,
                          decoration: BoxDecoration(
                            border: Border.all(
                              color: FilmicColors.brassDialAccent,
                              width: 1.5,
                            ),
                            borderRadius: BorderRadius.circular(
                              LayoutConstants.radiusSmall,
                            ),
                          ),
                          child: Center(
                            child: Container(
                              width: 4.0,
                              height: 4.0,
                              decoration: const BoxDecoration(
                                color: FilmicColors.brassDialAccent,
                                shape: BoxShape.circle,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  if (onSelectLens != null)
                    Positioned(
                      left: 0,
                      right: 0,
                      bottom: LayoutConstants.space12,
                      child: Center(
                        child: _FloatingFocalLengthSelector(
                          activeLens: lensPreset,
                          onSelectLens: onSelectLens!,
                        ),
                      ),
                    ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }

  Widget _buildBmpFrame(Uint8List bmpBytes) {
    if (bmpBytes.isEmpty) {
      return const ColoredBox(color: FilmicColors.obsidianChassis);
    }
    return Image.memory(
      bmpBytes,
      fit: BoxFit.cover,
      gaplessPlayback: true,
      filterQuality: FilterQuality.medium,
    );
  }
}

class _FloatingFocalLengthSelector extends StatelessWidget {
  const _FloatingFocalLengthSelector({
    required this.activeLens,
    required this.onSelectLens,
  });

  final FocalLensPreset activeLens;
  final ValueChanged<FocalLensPreset> onSelectLens;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
        vertical: LayoutConstants.space4,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(alpha: 0.65),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          for (final lens in FocalLensPreset.values)
            GestureDetector(
              key: Key('lens_pill_${lens.focalLengthMm}'),
              onTap: () => onSelectLens(lens),
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                  vertical: LayoutConstants.space4,
                ),
                decoration: BoxDecoration(
                  color: lens == activeLens
                      ? FilmicColors.elevatedRowSurface.withValues(alpha: 0.92)
                      : Colors.transparent,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                ),
                child: Text(
                  lens == activeLens ? lens.code : '${lens.focalLengthMm}',
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: lens == activeLens
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.silverHalidePrimary
                            .withValues(alpha: 0.8),
                    fontWeight:
                        lens == activeLens ? FontWeight.w700 : FontWeight.w500,
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _CurtainPill extends StatelessWidget {
  const _CurtainPill({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space4,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(alpha: 0.72),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      ),
      child: Text(
        label,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.silverHalidePrimary,
        ),
      ),
    );
  }
}

class _CompactIreLegendPill extends StatelessWidget {
  const _CompactIreLegendPill();

  static const List<(String, Color)> _zones = <(String, Color)>[
    ('<10', FilmicColors.ireZoneClippedBlack),
    ('25', FilmicColors.ireZoneUnderexposed),
    ('50', FilmicColors.ireZoneMiddleGrey),
    ('75', FilmicColors.ireZoneSkinHighlight),
    ('>90', FilmicColors.ireZoneClippedWhite),
  ];

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space4,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(alpha: 0.76),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          for (var i = 0; i < _zones.length; i++) ...<Widget>[
            if (i > 0) const SizedBox(width: LayoutConstants.space6),
            Container(
              width: 6.0,
              height: 6.0,
              decoration: BoxDecoration(
                color: _zones[i].$2,
                shape: BoxShape.circle,
              ),
            ),
            const SizedBox(width: LayoutConstants.space2),
            Text(
              _zones[i].$1,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class _LeftCurtainClipper extends CustomClipper<Rect> {
  const _LeftCurtainClipper({required this.splitFraction});

  final double splitFraction;

  @override
  Rect getClip(Size size) => Rect.fromLTWH(
        0.0,
        0.0,
        size.width * splitFraction.clamp(0.0, 1.0),
        size.height,
      );

  @override
  bool shouldReclip(covariant _LeftCurtainClipper oldClipper) =>
      oldClipper.splitFraction != splitFraction;
}

class _ViewfinderGridPainter extends CustomPainter {
  const _ViewfinderGridPainter({
    required this.gridMode,
    required this.splitCompareEnabled,
    required this.splitCompareRatio,
    this.showLevel = false,
    this.rollAngleDegrees = 0.0,
  });

  final ViewfinderGridMode gridMode;
  final bool splitCompareEnabled;
  final double splitCompareRatio;
  final bool showLevel;
  final double rollAngleDegrees;

  @override
  void paint(Canvas canvas, Size size) {
    final gridPaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.20)
      ..strokeWidth = 0.8;

    switch (gridMode) {
      case ViewfinderGridMode.ruleOfThirds:
        for (final frac in const <double>[1.0 / 3.0, 2.0 / 3.0]) {
          canvas.drawLine(
            Offset(size.width * frac, 0),
            Offset(size.width * frac, size.height),
            gridPaint,
          );
          canvas.drawLine(
            Offset(0, size.height * frac),
            Offset(size.width, size.height * frac),
            gridPaint,
          );
        }
      case ViewfinderGridMode.goldenRatio:
        for (final frac in const <double>[0.382, 0.618]) {
          canvas.drawLine(
            Offset(size.width * frac, 0),
            Offset(size.width * frac, size.height),
            gridPaint,
          );
          canvas.drawLine(
            Offset(0, size.height * frac),
            Offset(size.width, size.height * frac),
            gridPaint,
          );
        }
      case ViewfinderGridMode.crosshairLevel:
        final cx = size.width * 0.5;
        final cy = size.height * 0.5;
        canvas.drawLine(
          Offset(cx - 24.0, cy),
          Offset(cx + 24.0, cy),
          gridPaint,
        );
        canvas.drawLine(
          Offset(cx, cy - 16.0),
          Offset(cx, cy + 16.0),
          gridPaint,
        );
      case ViewfinderGridMode.aspect235Cinema:
        final targetHeight = size.width / 2.35;
        if (targetHeight < size.height) {
          final barHeight = (size.height - targetHeight) * 0.5;
          final maskPaint = Paint()
            ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.58);
          canvas.drawRect(
            Rect.fromLTWH(0, 0, size.width, barHeight),
            maskPaint,
          );
          canvas.drawRect(
            Rect.fromLTWH(0, size.height - barHeight, size.width, barHeight),
            maskPaint,
          );
          canvas.drawLine(
            Offset(0, barHeight),
            Offset(size.width, barHeight),
            gridPaint,
          );
          canvas.drawLine(
            Offset(0, size.height - barHeight),
            Offset(size.width, size.height - barHeight),
            gridPaint,
          );
        }
      case ViewfinderGridMode.none:
        break;
    }

    if (showLevel) {
      _paintElectronicHorizon(canvas, size);
    }

    if (splitCompareEnabled) {
      final splitX = size.width * splitCompareRatio.clamp(0.0, 1.0);
      canvas.drawLine(
        Offset(splitX, 0),
        Offset(splitX, size.height),
        Paint()
          ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.9)
          ..strokeWidth = 1.5,
      );
    }
  }

  void _paintElectronicHorizon(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final isLevel = rollAngleDegrees.abs() < 0.6;
    final levelColor = isLevel
        ? FilmicColors.rangefinderGreenOk
        : FilmicColors.silverHalidePrimary.withValues(alpha: 0.85);

    final horizonPaint = Paint()
      ..color = levelColor
      ..strokeWidth = isLevel ? 1.5 : 1.0
      ..strokeCap = StrokeCap.round;

    final rad = rollAngleDegrees * (3.141592653589793 / 180.0);
    canvas.save();
    canvas.translate(cx, cy);
    canvas.rotate(rad);

    // Left and right horizon wings with center gap for the target dot.
    canvas.drawLine(const Offset(-64.0, 0.0), const Offset(-14.0, 0.0), horizonPaint);
    canvas.drawLine(const Offset(14.0, 0.0), const Offset(64.0, 0.0), horizonPaint);

    // Center reticle ring & dot.
    final centerPaint = Paint()
      ..color = levelColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.0;
    canvas.drawCircle(Offset.zero, 6.0, centerPaint);

    final dotPaint = Paint()
      ..color = levelColor
      ..style = PaintingStyle.fill;
    canvas.drawCircle(Offset.zero, 1.5, dotPaint);

    // Pitch ticks (+5°, -5° marks)
    final tickPaint = Paint()
      ..color = levelColor.withValues(alpha: 0.6)
      ..strokeWidth = 0.8;
    canvas.drawLine(const Offset(-40.0, -8.0), const Offset(-40.0, 8.0), tickPaint);
    canvas.drawLine(const Offset(40.0, -8.0), const Offset(40.0, 8.0), tickPaint);

    canvas.restore();

    // Render digital readout below reticle
    final readoutText = isLevel
        ? 'LEVEL 0.0°'
        : '${rollAngleDegrees > 0 ? "+" : ""}${rollAngleDegrees.toStringAsFixed(1)}°';
    final textSpan = TextSpan(
      text: readoutText,
      style: TextStyle(
        fontFamily: 'monospace',
        fontSize: 9.0,
        fontWeight: FontWeight.w600,
        letterSpacing: 0.5,
        color: levelColor,
      ),
    );
    final textPainter = TextPainter(
      text: textSpan,
      textDirection: TextDirection.ltr,
    )..layout();
    textPainter.paint(
      canvas,
      Offset(cx - (textPainter.width * 0.5), cy + 18.0),
    );
  }

  @override
  bool shouldRepaint(covariant _ViewfinderGridPainter oldDelegate) =>
      oldDelegate.gridMode != gridMode ||
      oldDelegate.splitCompareEnabled != splitCompareEnabled ||
      oldDelegate.splitCompareRatio != splitCompareRatio ||
      oldDelegate.showLevel != showLevel ||
      oldDelegate.rollAngleDegrees != rollAngleDegrees;
}
