part of 'filmic_recipe_vector_icons.dart';

// ---------------------------------------------------------------------------
// 5. Clipboard Paste Vector Icon (Animated Clipboard + Recipe Lines)
// ---------------------------------------------------------------------------

/// Animated SVG vector icon for pasting a `filmic://` link or JSON from clipboard.
class ClipboardPasteVectorIcon extends StatelessWidget {
  const ClipboardPasteVectorIcon({
    super.key,
    this.size = 14.0,
    this.color,
    this.accentColor,
    this.pulseProgress = 0.0,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final double pulseProgress;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _ClipboardPasteVectorPainter(
          color: effectiveColor,
          accentColor: effectiveAccent,
          progress: pulseProgress,
        ),
      ),
    );
  }
}

class _ClipboardPasteVectorPainter extends CustomPainter {
  const _ClipboardPasteVectorPainter({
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
    final boardPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.clipboardBoardPath,
        size,
      ),
      boardPaint,
    );
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.clipboardClipPath,
        size,
      ),
      boardPaint,
    );

    final linePaint = Paint()
      ..color = Color.lerp(color, accentColor, progress) ?? color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.45
      ..strokeCap = StrokeCap.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.clipboardLinesPath,
        size,
      ),
      linePaint,
    );
  }

  @override
  bool shouldRepaint(covariant _ClipboardPasteVectorPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.progress != progress;
  }
}

// ---------------------------------------------------------------------------
// 6. Photo XMP Extract Vector Icon (Photo Frame + Horizon + Embedded Spark)
// ---------------------------------------------------------------------------

/// Animated SVG vector icon for extracting an embedded XMP recipe from a photo.
class PhotoXmpExtractVectorIcon extends StatelessWidget {
  const PhotoXmpExtractVectorIcon({
    super.key,
    this.size = 14.0,
    this.color,
    this.accentColor,
    this.pulseProgress = 0.0,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final double pulseProgress;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _PhotoXmpExtractVectorPainter(
          color: effectiveColor,
          accentColor: effectiveAccent,
          progress: pulseProgress,
        ),
      ),
    );
  }
}

class _PhotoXmpExtractVectorPainter extends CustomPainter {
  const _PhotoXmpExtractVectorPainter({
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
      ..strokeWidth = 1.45
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicRecipeSvgPaths.photoXmpFramePath,
        size,
      ),
      framePaint,
    );

    final clampedProgress = progress.clamp(0.0, 1.0);
    final sunColor = clampedProgress <= 0.0
        ? color
        : (Color.lerp(color, accentColor, clampedProgress) ?? color);
    final sunPaint = Paint()
      ..color = sunColor
      ..style = PaintingStyle.fill;
    final radius =
        size.width * (0.095 + 0.03 * math.sin(clampedProgress * math.pi));
    canvas.drawCircle(
      Offset(size.width * 0.68, size.height * 0.38),
      radius,
      sunPaint,
    );
  }

  @override
  bool shouldRepaint(covariant _PhotoXmpExtractVectorPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.progress != progress;
  }
}

// ---------------------------------------------------------------------------
// 7. Close Panel Vector Icon
// ---------------------------------------------------------------------------

/// Clean ribbon-bookmark vector icon for saving a reusable preset.
class PresetBookmarkVectorIcon extends StatelessWidget {
  const PresetBookmarkVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
    this.isActive = false,
  });

  static const double _activeFillAlpha = 0.18;

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _PresetBookmarkPainter(
          color: effectiveColor,
          isActive: isActive,
        ),
      ),
    );
  }
}

class _PresetBookmarkPainter extends CustomPainter {
  const _PresetBookmarkPainter({
    required this.color,
    required this.isActive,
  });

  final Color color;
  final bool isActive;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final path = FilmicSvgPathSpecs.parseToScaledPath(
      FilmicRecipeSvgPaths.presetBookmarkPath,
      size,
    );
    if (isActive) {
      canvas.drawPath(
        path,
        Paint()
          ..color = color.withValues(
            alpha: PresetBookmarkVectorIcon._activeFillAlpha,
          )
          ..style = PaintingStyle.fill,
      );
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(covariant _PresetBookmarkPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.isActive != isActive;
}

/// Clean overlapping-squares vector icon for `Copy Edits`.
class CopyEditsVectorIcon extends StatelessWidget {
  const CopyEditsVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[
            FilmicRecipeSvgPaths.copyRearBracketPath,
            FilmicRecipeSvgPaths.copyFrontSquarePath,
          ],
          color: effectiveColor,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}

/// Clean folder vector icon for importing preset or LUT files.
class FileOpenVectorIcon extends StatelessWidget {
  const FileOpenVectorIcon({
    super.key,
    this.size = LayoutConstants.menuIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.seleniumSecondary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[FilmicRecipeSvgPaths.folderOpenPath],
          color: effectiveColor,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}

/// Animated SVG vector icon for closing a studio or LUT drawer.
class ClosePanelVectorIcon extends StatelessWidget {
  const ClosePanelVectorIcon({
    super.key,
    this.size = LayoutConstants.inlineIconSize,
    this.color,
  });

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: const <String>[FilmicRecipeSvgPaths.closeCrossPath],
          color: effectiveColor,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
  }
}
