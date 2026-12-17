part of 'filmic_editor_vector_icons.dart';

// ---------------------------------------------------------------------------
// 2. Darkroom Bottom Action Bar Animated SVG Vector Icons
// ---------------------------------------------------------------------------

/// Custom animated SVG vector icon for `Apply` / `Re-develop` in Darkroom.
class RedevelopSparkVectorIcon extends StatelessWidget {
  const RedevelopSparkVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.accentColor,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _RedevelopSparkVectorPainter(
        color: effectiveColor,
        accentColor: effectiveAccent,
        progress: progress,
      ),
    );
  }
}

class _RedevelopSparkVectorPainter extends CustomPainter {
  const _RedevelopSparkVectorPainter({
    required this.color,
    required this.accentColor,
    required this.progress,
  });

  static const double _outerRimRadiusFactor = 0.41;
  static const double _innerTrackRadiusFactor = 0.27;
  static const double _hubRadiusFactor = 0.10;
  static const int _spokeCount = 3;
  static const double _spokeStartAngle = -math.pi * 0.5;
  static const double _strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double _innerStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;

  final Color color;
  final Color accentColor;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    // Single-color monochrome analog film developing reel (outer flange, film
    // spiral track, center hub, and 3 radial spokes) — zero two-tone AI sparkle.
    final effectiveColor = Color.lerp(color, accentColor, progress) ?? color;
    final center = Offset(size.width * 0.5, size.height * 0.5);
    final dim = math.min(size.width, size.height);
    final outerR = dim * _outerRimRadiusFactor;
    final innerR = dim * _innerTrackRadiusFactor;
    final hubR = dim * _hubRadiusFactor;

    final rimPaint = Paint()
      ..color = effectiveColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidth
      ..strokeCap = StrokeCap.round;

    final innerPaint = Paint()
      ..color = effectiveColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = _innerStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawCircle(center, outerR, rimPaint);
    canvas.drawCircle(center, innerR, innerPaint);
    canvas.drawCircle(
      center,
      hubR,
      Paint()
        ..color = effectiveColor
        ..style = PaintingStyle.fill,
    );

    const step = (math.pi * 2.0) / _spokeCount;
    for (var i = 0; i < _spokeCount; i++) {
      final angle = _spokeStartAngle + step * i;
      final cosA = math.cos(angle);
      final sinA = math.sin(angle);
      canvas.drawLine(
        Offset(center.dx + cosA * hubR, center.dy + sinA * hubR),
        Offset(center.dx + cosA * outerR, center.dy + sinA * outerR),
        innerPaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _RedevelopSparkVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.progress != progress;
}

/// Clean geometric Share vector icon (upward arrow `↑` rising from open tray).
class ShareVectorIcon extends StatelessWidget {
  const ShareVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _ExportShareVectorPainter(
        color: effectiveColor,
        liftProgress: progress,
      ),
    );
  }
}

/// Backwards-compatible alias for [ShareVectorIcon].
typedef ExportShareVectorIcon = ShareVectorIcon;

class _ExportShareVectorPainter extends CustomPainter {
  const _ExportShareVectorPainter({
    required this.color,
    required this.liftProgress,
  });

  final Color color;
  final double liftProgress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.exportTrayPath,
        size,
      ),
      paint,
    );

    canvas.save();
    canvas.translate(0.0, -size.height * 0.06 * liftProgress);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.exportUpArrowPath,
        size,
      ),
      paint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _ExportShareVectorPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.liftProgress != liftProgress;
}

/// Custom animated SVG vector icon for multi-frame `Composite` blending in Darkroom.
class CompositeStackVectorIcon extends StatelessWidget {
  const CompositeStackVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _CompositeStackVectorPainter(
        color: effectiveColor,
        spreadProgress: progress,
      ),
    );
  }
}

class _CompositeStackVectorPainter extends CustomPainter {
  const _CompositeStackVectorPainter({
    required this.color,
    required this.spreadProgress,
  });

  static const double _circleRadiusFraction = 0.27;
  static const double _baseOffsetFraction = 0.13;
  static const double _activeSpreadFraction = 0.03;
  static const double _centerYFraction = 0.50;
  static const double _activeFillAlpha = 0.16;
  static const double _activeThreshold = 0.05;

  final Color color;
  final double spreadProgress;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    if (w <= 0 || h <= 0) {
      return;
    }

    final radius = math.min(w, h) * _circleRadiusFraction;
    final dx =
        w * (_baseOffsetFraction + _activeSpreadFraction * spreadProgress);
    final cy = h * _centerYFraction;
    final leftCenter = Offset(w * _centerYFraction - dx, cy);
    final rightCenter = Offset(w * _centerYFraction + dx, cy);

    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth;

    if (spreadProgress > _activeThreshold) {
      canvas.drawCircle(
        rightCenter,
        radius,
        Paint()
          ..color = color.withValues(alpha: _activeFillAlpha * spreadProgress)
          ..style = PaintingStyle.fill,
      );
    }
    canvas
      ..drawCircle(leftCenter, radius, strokePaint)
      ..drawCircle(rightCenter, radius, strokePaint);
  }

  @override
  bool shouldRepaint(covariant _CompositeStackVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.spreadProgress != spreadProgress;
}

/// Custom isometric SVG vector icon for 3D `.cube` LUT controls.
class CubeLut3dVectorIcon extends StatelessWidget {
  const CubeLut3dVectorIcon({
    super.key,
    this.size = 14.0,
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
        painter: _CubeLut3dVectorPainter(color: effectiveColor),
      ),
    );
  }
}

class _CubeLut3dVectorPainter extends CustomPainter {
  const _CubeLut3dVectorPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final outerPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeJoin = StrokeJoin.round;
    final innerPaint = Paint()
      ..color = color.withValues(alpha: 0.72)
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconDetailStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.cubeLutOuterPath,
        size,
      ),
      outerPaint,
    );
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.cubeLutInnerPath,
        size,
      ),
      innerPaint,
    );
  }

  @override
  bool shouldRepaint(covariant _CubeLut3dVectorPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Custom animated SVG vector icon for Darkroom `Trash` / soft-delete bin.
class TrashCanVectorIcon extends StatelessWidget {
  const TrashCanVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.accentColor,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.safelightRedAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _TrashCanVectorPainter(
        color: effectiveColor,
        accentColor: effectiveAccent,
        lidLiftProgress: progress,
      ),
    );
  }
}

class _TrashCanVectorPainter extends CustomPainter {
  const _TrashCanVectorPainter({
    required this.color,
    required this.accentColor,
    required this.lidLiftProgress,
  });

  static const double _lidLiftFraction = 0.05;
  static const double _flutesAlpha = 0.78;
  static const double _outerStrokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double _fluteStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;

  final Color color;
  final Color accentColor;
  final double lidLiftProgress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final clamped = lidLiftProgress.clamp(0.0, 1.0);
    final activeColor = clamped <= 0.0
        ? color
        : (Color.lerp(color, accentColor, clamped) ?? color);
    final outerPaint = Paint()
      ..color = activeColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = _outerStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final flutePaint = Paint()
      ..color = activeColor.withValues(alpha: _flutesAlpha)
      ..style = PaintingStyle.stroke
      ..strokeWidth = _fluteStrokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.trashBodyPath,
        size,
      ),
      outerPaint,
    );
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.trashFlutesPath,
        size,
      ),
      flutePaint,
    );

    canvas.save();
    canvas.translate(0.0, -size.height * _lidLiftFraction * clamped);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.trashLidPath,
        size,
      ),
      outerPaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _TrashCanVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.lidLiftProgress != lidLiftProgress;
}

/// Custom animated SVG vector icon for restoring an item out of Darkroom Trash.
class RestoreFromTrashVectorIcon extends StatelessWidget {
  const RestoreFromTrashVectorIcon({
    super.key,
    this.size = 18.0,
    this.color,
    this.accentColor,
    this.isActive = false,
  });

  final double size;
  final Color? color;
  final Color? accentColor;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    final effectiveAccent = accentColor ?? FilmicColors.brassDialAccent;
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _RestoreFromTrashVectorPainter(
        color: effectiveColor,
        accentColor: effectiveAccent,
        liftProgress: progress,
      ),
    );
  }
}

class _RestoreFromTrashVectorPainter extends CustomPainter {
  const _RestoreFromTrashVectorPainter({
    required this.color,
    required this.accentColor,
    required this.liftProgress,
  });

  static const double _arrowLiftFraction = 0.06;
  static const double _strokeWidth = LayoutConstants.vectorIconStrokeWidth;

  final Color color;
  final Color accentColor;
  final double liftProgress;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final clamped = liftProgress.clamp(0.0, 1.0);
    final arrowColor = clamped <= 0.0
        ? color
        : (Color.lerp(color, accentColor, clamped) ?? color);
    final trayPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final arrowPaint = Paint()
      ..color = arrowColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.restoreTrayPath,
        size,
      ),
      trayPaint,
    );

    canvas.save();
    canvas.translate(0.0, -size.height * _arrowLiftFraction * clamped);
    canvas.drawPath(
      FilmicSvgPathSpecs.parseToScaledPath(
        FilmicEditorSvgPaths.restoreArcUpArrowPath,
        size,
      ),
      arrowPaint,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _RestoreFromTrashVectorPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor ||
      oldDelegate.liftProgress != liftProgress;
}

/// Custom SVG vector icon for Undo (`isUndo: true`) and Redo (`isUndo: false`)
/// quick actions in Darkroom and Film Lab.
class HistoryArrowVectorIcon extends StatelessWidget {
  const HistoryArrowVectorIcon({
    super.key,
    required this.isUndo,
    this.size = 18.0,
    this.color,
  });

  static const double _strokeWidth = 1.5;

  final bool isUndo;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? FilmicColors.silverHalidePrimary;
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: FilmicStaticSvgStrokePainter(
          svgPaths: isUndo
              ? const <String>[FilmicEditorSvgPaths.historyUndoArrowPath]
              : const <String>[FilmicEditorSvgPaths.historyRedoArrowPath],
          color: effectiveColor,
          strokeWidth: _strokeWidth,
        ),
      ),
    );
  }
}
