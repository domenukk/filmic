import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../dials/tactile_dial_row.dart';

/// Compact Tone Curve editor displaying the live curve graph alongside
/// tactile Vernier dials for Contrast, Pivot, Shadows, Highlights, and RGB Toe/Shoulder.
class ToneCurvesPanel extends StatelessWidget {
  const ToneCurvesPanel({
    super.key,
    required this.recipe,
    required this.curveSamples,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ToneCurveSamples curveSamples;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Container(
          color: FilmicColors.obsidianChassis,
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space12,
            vertical: LayoutConstants.space8,
          ),
          child: SizedBox(
            height: LayoutConstants.toneCurveCanvasSize,
            child: CustomPaint(
              painter: ToneCurveGraphPainter(
                samples: curveSamples,
                midpointPivot: recipe.curvesMidpoint,
              ),
              child: const SizedBox.expand(),
            ),
          ),
        ),
        const Divider(height: 1),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Contrast',
            value: recipe.contrast,
            min: AppConstants.minContrast,
            max: AppConstants.maxContrast,
            step: 0.02,
            defaultValue: 1.0,
            formatted: '${recipe.contrast.toStringAsFixed(2)}×',
            onChanged: (val) => onUpdateRecipe(recipe.copyWith(contrast: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Pivot',
            value: recipe.curvesMidpoint,
            min: 0.1,
            max: 0.9,
            step: 0.02,
            defaultValue: 0.5,
            formatted: recipe.curvesMidpoint.toStringAsFixed(2),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesMidpoint: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Shadows',
            value: recipe.shadowLift,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.shadowLift.toStringAsFixed(2),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(shadowLift: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Highlights',
            value: recipe.highlightRolloff,
            min: 0.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.15,
            formatted: recipe.highlightRolloff.toStringAsFixed(2),
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(highlightRolloff: val)),
          ),
        ),
        const Divider(height: 1),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Red Toe',
            value: recipe.curvesToeR,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.curvesToeR.toStringAsFixed(2),
            accentColor: FilmicColors.scopeRedChannel,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesToeR: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Red Shldr',
            value: recipe.curvesShoulderR,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.curvesShoulderR.toStringAsFixed(2),
            accentColor: FilmicColors.scopeRedChannel,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesShoulderR: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Green Toe',
            value: recipe.curvesToeG,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.curvesToeG.toStringAsFixed(2),
            accentColor: FilmicColors.scopeGreenChannel,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesToeG: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Green Shldr',
            value: recipe.curvesShoulderG,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.curvesShoulderG.toStringAsFixed(2),
            accentColor: FilmicColors.scopeGreenChannel,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesShoulderG: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Blue Toe',
            value: recipe.curvesToeB,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.curvesToeB.toStringAsFixed(2),
            accentColor: FilmicColors.scopeBlueChannel,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesToeB: val)),
          ),
        ),
        _CurveDialPadding(
          child: TactileDialRow(
            label: 'Blue Shldr',
            value: recipe.curvesShoulderB,
            min: -1.0,
            max: 1.0,
            step: 0.02,
            defaultValue: 0.0,
            formatted: recipe.curvesShoulderB.toStringAsFixed(2),
            accentColor: FilmicColors.scopeBlueChannel,
            onChanged: (val) =>
                onUpdateRecipe(recipe.copyWith(curvesShoulderB: val)),
          ),
        ),
      ],
    );
  }
}

class _CurveDialPadding extends StatelessWidget {
  const _CurveDialPadding({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: child,
    );
  }
}

/// CustomPainter for the 64-point Rust tone curve response (`masterLuma`, `red`, `green`, `blue`).
class ToneCurveGraphPainter extends CustomPainter {
  const ToneCurveGraphPainter({
    required this.samples,
    required this.midpointPivot,
  });

  final ToneCurveSamples samples;
  final double midpointPivot;

  @override
  void paint(Canvas canvas, Size size) {
    final bgPaint = Paint()..color = FilmicColors.vulcaniteSurface;
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Offset.zero & size,
        const Radius.circular(LayoutConstants.radiusSmall),
      ),
      bgPaint,
    );

    final gridPaint = Paint()
      ..color = FilmicColors.scopeGraticuleLine
      ..strokeWidth = 0.8;

    for (final frac in const <double>[0.25, 0.50, 0.75]) {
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

    canvas.drawLine(
      Offset(0, size.height),
      Offset(size.width, 0),
      Paint()
        ..color = FilmicColors.engravingMuted.withValues(alpha: 0.35)
        ..strokeWidth = 0.8,
    );

    final pivotX = (midpointPivot.clamp(0.0, 1.0)) * size.width;
    canvas.drawLine(
      Offset(pivotX, 0),
      Offset(pivotX, size.height),
      Paint()
        ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.30)
        ..strokeWidth = 0.8,
    );

    _drawCurve(
      canvas,
      size,
      samples.xAxis,
      samples.red,
      FilmicColors.scopeRedChannel,
      1.2,
    );
    _drawCurve(
      canvas,
      size,
      samples.xAxis,
      samples.green,
      FilmicColors.scopeGreenChannel,
      1.2,
    );
    _drawCurve(
      canvas,
      size,
      samples.xAxis,
      samples.blue,
      FilmicColors.scopeBlueChannel,
      1.2,
    );
    _drawCurve(
      canvas,
      size,
      samples.xAxis,
      samples.masterLuma,
      FilmicColors.scopeLumaSilver,
      1.8,
    );
  }

  void _drawCurve(
    Canvas canvas,
    Size size,
    List<double> xs,
    List<double> ys,
    Color color,
    double width,
  ) {
    final len = xs.length < ys.length ? xs.length : ys.length;
    if (len < 2) {
      return;
    }
    final path = Path();
    for (var i = 0; i < len; i++) {
      final x = xs[i].clamp(0.0, 1.0) * size.width;
      final y = size.height - (ys[i].clamp(0.0, 1.0) * size.height);
      if (i == 0) {
        path.moveTo(x, y);
      } else {
        path.lineTo(x, y);
      }
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..strokeWidth = width
        ..style = PaintingStyle.stroke,
    );
  }

  @override
  bool shouldRepaint(covariant ToneCurveGraphPainter oldDelegate) =>
      oldDelegate.samples != samples ||
      oldDelegate.midpointPivot != midpointPivot;
}
