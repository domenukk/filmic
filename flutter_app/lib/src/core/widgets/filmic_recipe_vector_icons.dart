import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';
import 'filmic_action_vector_icons.dart';
import 'filmic_brand_mark_vector_icon.dart';

export 'filmic_svg_path_specs.dart' show FilmicRecipeSvgPaths;
part 'filmic_recipe_action_pill_widgets.dart';

const int _recipeIconAnimDurationMs = 220;

Widget _buildAnimatedRecipeVectorPaint({
  required double size,
  required Color? color,
  required Color? accentColor,
  required bool isActive,
  required double pulseProgress,
  required CustomPainter Function(
    Color color,
    Color accentColor,
    double progress,
  )
  painterBuilder,
}) {
  final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
  final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
  if (pulseProgress > 0.0) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: painterBuilder(
          effectiveColor,
          effectiveAccent,
          isActive ? 1.0 : pulseProgress,
        ),
      ),
    );
  }
  return RepaintBoundary(
    child: TweenAnimationBuilder<double>(
      tween: Tween<double>(
        begin: isActive ? 1.0 : 0.0,
        end: isActive ? 1.0 : pulseProgress,
      ),
      duration: const Duration(milliseconds: _recipeIconAnimDurationMs),
      curve: Curves.easeOutCubic,
      builder: (context, progress, _) {
        return CustomPaint(
          size: Size.square(size),
          painter: painterBuilder(
            effectiveColor,
            effectiveAccent,
            math.max(progress, pulseProgress),
          ),
        );
      },
    ),
  );
}

// ---------------------------------------------------------------------------
// 1. Save (to Library / Save Recipe File) Vector Icon (Tray + Downward Arrow ↓)
// ---------------------------------------------------------------------------

/// Clean geometric Save vector icon (open tray with downward arrow `↓`).
class SaveToLibraryVectorIcon extends StatelessWidget {
  const SaveToLibraryVectorIcon({
    super.key,
    this.size = 16.0,
    this.color,
    this.accentColor,
    this.isActive = false,
    this.pulseProgress = 0.0,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;
  final double pulseProgress;

  @override
  Widget build(BuildContext context) {
    return _buildAnimatedRecipeVectorPaint(
      size: size,
      color: color,
      accentColor: accentColor,
      isActive: isActive,
      pulseProgress: pulseProgress,
      painterBuilder: (effectiveColor, effectiveAccent, progress) =>
          _RecipeSaveVectorPainter(
            color: effectiveColor,
            accentColor: effectiveAccent,
            progress: progress,
          ),
    );
  }
}

/// Animated SVG vector icon for saving a `.filmic` recipe to the library.
class RecipeSaveVectorIcon extends SaveToLibraryVectorIcon {
  const RecipeSaveVectorIcon({
    super.key,
    super.size = 14.0,
    super.color,
    super.accentColor,
    super.isActive = false,
    super.pulseProgress = 0.0,
  });
}

class _RecipeSaveVectorPainter extends CustomPainter {
  const _RecipeSaveVectorPainter({
    required this.color,
    required this.accentColor,
    required this.progress,
  });

  final Color color;
  final Color accentColor;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final blendedColor = Color.lerp(color, accentColor, progress) ?? color;
    final strokePaint = Paint()
      ..color = blendedColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.saveTrayPath,
        size,
      ),
      strokePaint,
    );

    final dropDy = size.height * 0.05 * math.sin(progress * math.pi);
    canvas.save();
    canvas.translate(0.0, dropDy);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.saveArrowPath,
        size,
      ),
      strokePaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _RecipeSaveVectorPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.progress != progress;
  }
}

// ---------------------------------------------------------------------------
// 2. Film Sim Extract Vector Icon (35mm Frame + Cursive Sensitometric `ƒ` Mark)
// ---------------------------------------------------------------------------

/// Animated SVG vector icon for extracting/saving a reusable Film Simulation.
class FilmSimExtractVectorIcon extends StatelessWidget {
  const FilmSimExtractVectorIcon({
    super.key,
    this.size = 14.0,
    this.color,
    this.accentColor,
    this.isActive = false,
    this.pulseProgress = 0.0,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;
  final double pulseProgress;

  @override
  Widget build(BuildContext context) {
    return _buildAnimatedRecipeVectorPaint(
      size: size,
      color: color,
      accentColor: accentColor,
      isActive: isActive,
      pulseProgress: pulseProgress,
      painterBuilder: (effectiveColor, effectiveAccent, progress) =>
          _FilmSimExtractVectorPainter(
            color: effectiveColor,
            accentColor: effectiveAccent,
            progress: progress,
          ),
    );
  }
}

class _FilmSimExtractVectorPainter extends CustomPainter {
  const _FilmSimExtractVectorPainter({
    required this.color,
    required this.accentColor,
    required this.progress,
  });

  final Color color;
  final Color accentColor;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final framePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.filmSimFramePath,
        size,
      ),
      framePaint,
    );

    final sprocketPaint = Paint()
      ..color = color.withValues(alpha: 0.65)
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.filmSimSprocketsPath,
        size,
      ),
      sprocketPaint,
    );

    final clampedProgress = progress.clamp(0.0, 1.0);
    final markColor = clampedProgress <= 0.0
        ? color
        : (Color.lerp(color, accentColor, clampedProgress) ?? color);
    final markScale = 0.46 + 0.05 * math.sin(clampedProgress * math.pi);
    paintFilmicCursiveF(
      canvas,
      size,
      color: markColor,
      insetScale: markScale,
      strokeWidth: LayoutConstants.vectorIconStrokeWidth,
    );
  }

  @override
  bool shouldRepaint(covariant _FilmSimExtractVectorPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.progress != progress;
  }
}

// ---------------------------------------------------------------------------
// 3. Recipe File / JSON Export Vector Icon (Animated Braces + Up Arrow)
// ---------------------------------------------------------------------------

/// Animated SVG vector icon for exporting `.filmic` JSON / recipe files.
class RecipeFileExportVectorIcon extends StatelessWidget {
  const RecipeFileExportVectorIcon({
    super.key,
    this.size = 14.0,
    this.color,
    this.accentColor,
    this.isActive = false,
    this.pulseProgress = 0.0,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;
  final double pulseProgress;

  @override
  Widget build(BuildContext context) {
    return _buildAnimatedRecipeVectorPaint(
      size: size,
      color: color,
      accentColor: accentColor,
      isActive: isActive,
      pulseProgress: pulseProgress,
      painterBuilder: (effectiveColor, effectiveAccent, progress) =>
          _RecipeFileExportVectorPainter(
            color: effectiveColor,
            accentColor: effectiveAccent,
            progress: progress,
          ),
    );
  }
}

class _RecipeFileExportVectorPainter extends CustomPainter {
  const _RecipeFileExportVectorPainter({
    required this.color,
    required this.accentColor,
    required this.progress,
  });

  final Color color;
  final Color accentColor;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final bracePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.jsonBracesPath,
        size,
      ),
      bracePaint,
    );

    final liftDy = -size.height * 0.06 * math.sin(progress * math.pi);
    final arrowPaint = Paint()
      ..color = Color.lerp(color, accentColor, progress) ?? color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.save();
    canvas.translate(0.0, liftDy);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.exportUpArrowPath,
        size,
      ),
      arrowPaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _RecipeFileExportVectorPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.progress != progress;
  }
}

// ---------------------------------------------------------------------------
// 4. Recipe Link / Load Vector Icon (Interlocking Chain-Link Glyph)
// ---------------------------------------------------------------------------

/// Clean geometric interlocking chain-link vector icon for Recipe Link / Load.
class RecipeLinkVectorIcon extends StatelessWidget {
  const RecipeLinkVectorIcon({
    super.key,
    this.size = 14.0,
    this.color,
    this.accentColor,
    this.isActive = false,
    this.pulseProgress = 0.0,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;
  final double pulseProgress;

  @override
  Widget build(BuildContext context) {
    return _buildAnimatedRecipeVectorPaint(
      size: size,
      color: color,
      accentColor: accentColor,
      isActive: isActive,
      pulseProgress: pulseProgress,
      painterBuilder: (effectiveColor, effectiveAccent, progress) =>
          _RecipeImportLoadVectorPainter(
            color: effectiveColor,
            accentColor: effectiveAccent,
            progress: progress,
          ),
    );
  }
}

class _RecipeImportLoadVectorPainter extends CustomPainter {
  const _RecipeImportLoadVectorPainter({
    required this.color,
    required this.accentColor,
    required this.progress,
  });

  final Color color;
  final Color accentColor;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final activeStrokeColor = Color.lerp(color, accentColor, progress) ?? color;
    final lowerPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final upperPaint = Paint()
      ..color = activeStrokeColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final shift = size.shortestSide * 0.03 * math.sin(progress * math.pi);
    canvas.save();
    canvas.translate(-shift, shift);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.recipeChainLinkLowerPath,
        size,
      ),
      lowerPaint,
    );
    canvas.restore();

    canvas.save();
    canvas.translate(shift, -shift);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.recipeChainLinkUpperPath,
        size,
      ),
      upperPaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _RecipeImportLoadVectorPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.progress != progress;
  }
}
