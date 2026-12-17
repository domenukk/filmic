import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Custom SVG-backed counter-clockwise Undo arrow icon (`viewBox="0 0 24 24"`).
class UndoVectorIcon extends StatelessWidget {
  const UndoVectorIcon({
    super.key,
    this.size = LayoutConstants.settingsIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => _buildSingleSvgPathIcon(
        FilmicEditorSvgPaths.historyUndoArrowPath,
        size,
        color,
      );
}

/// Custom SVG-backed clockwise Redo arrow icon (`viewBox="0 0 24 24"`).
class RedoVectorIcon extends StatelessWidget {
  const RedoVectorIcon({
    super.key,
    this.size = LayoutConstants.toolbarIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => _buildSingleSvgPathIcon(
        FilmicEditorSvgPaths.historyRedoArrowPath,
        size,
        color,
      );
}

/// Custom SVG-backed History stack / timeline icon (`viewBox="0 0 24 24"`).
class HistoryStackVectorIcon extends StatelessWidget {
  const HistoryStackVectorIcon({
    super.key,
    this.size = LayoutConstants.toolbarIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  static const String _svgPath =
      'M 4.50 7.00 L 19.50 7.00 M 4.50 12.00 L 19.50 12.00 M 4.50 17.00 L 14.50 17.00 M 17.20 15.00 L 19.50 17.00 L 17.20 19.00';

  @override
  Widget build(BuildContext context) =>
      _buildSingleSvgPathIcon(_svgPath, size, color);
}

class _SingleSvgPathPainter extends CustomPainter {
  const _SingleSvgPathPainter({
    required this.svgPath,
    required this.color,
    required this.strokeWidth,
  });

  final String svgPath;
  final Color color;
  final double strokeWidth;

  static final Paint _strokePaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final path = FilmicSvgPathSpecs.parseToScaledPath(svgPath, size);
    _strokePaint
      ..color = color
      ..strokeWidth = strokeWidth;
    canvas.drawPath(path, _strokePaint);
  }

  @override
  bool shouldRepaint(covariant _SingleSvgPathPainter oldDelegate) =>
      oldDelegate.svgPath != svgPath ||
      oldDelegate.color != color ||
      oldDelegate.strokeWidth != strokeWidth;
}

Widget _buildSingleSvgPathIcon(String svgPath, double size, Color color) =>
    RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _SingleSvgPathPainter(
          svgPath: svgPath,
          color: color,
          strokeWidth: LayoutConstants.vectorIconStrokeWidth,
        ),
      ),
    );
