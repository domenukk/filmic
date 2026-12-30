import 'dart:math' as math;

import 'package:flutter/material.dart';

/// Canonical SVG `<path d="..."/>` specifications (`viewBox="0 0 24 24"`)
/// and lightweight SVG path parser for Filmic's SVG-first vector icons.
abstract final class FilmicSvgPathSpecs {
  static const double viewBoxSize = 24.0;

  /// `<svg viewBox="0 0 24 24">` path for `BackChevronVectorIcon`.
  static const String backChevronPath =
      'M 14.60 5.00 L 7.60 12.00 L 14.60 19.00';

  /// `<svg viewBox="0 0 24 24">` canonical Filmic cursive sensitometric S-curve `ƒ`
  /// stem matching `assets/icons/filmic_app_icon.svg` (`cx=110, cy=117, r=22.5`).
  static const String filmicCursiveFStemPath =
      'M 4.80 19.65 C 7.65 21.10 9.46 19.15 10.50 15.25 '
      'L 13.24 8.75 C 14.28 4.85 16.23 2.90 19.22 4.33';

  /// `<svg viewBox="0 0 24 24">` horizontal crossbar for Filmic's cursive `ƒ` mark.
  static const String filmicCursiveFCrossbarPath = 'M 7.15 11.75 L 16.65 11.75';

  /// `<svg viewBox="0 0 24 24">` path for the Film Roll canister spindle cap.
  static const String canisterSpindlePath =
      'M 6.72 3.36 L 12.96 3.36 M 9.84 3.36 L 9.84 5.76';

  /// `<svg viewBox="0 0 24 24">` path for the Import Photo frame & mountain horizon.
  static const String importPhotoFramePath =
      'M 13.50 4.50 L 5.20 4.50 Q 3.50 4.50 3.50 6.20 L 3.50 17.80 '
      'Q 3.50 19.50 5.20 19.50 L 17.80 19.50 Q 19.50 19.50 19.50 17.80 '
      'L 19.50 10.50 '
      'M 4.50 16.80 L 9.20 11.80 L 13.00 15.20 L 15.80 12.60 L 18.60 16.80';

  /// `<svg viewBox="0 0 24 24">` path for the Import Photo corner `+` badge.
  static const String importPhotoPlusBadgePath =
      'M 18.20 3.20 L 18.20 8.80 M 15.40 6.00 L 21.00 6.00';

  static final RegExp _tokenRegex = RegExp(
    r'([MLHVCSQTAZmlhvcsqtaz])|(-?\d+(?:\.\d+)?)',
  );

  static const int _maxScaledPathCacheEntries = 256;

  /// Cache of parsed 24×24 unit-space [Path] objects keyed by `svgPathData`.
  static final Map<String, Path> _unitPathCache = <String, Path>{};

  /// Cache of scaled [Path] objects keyed by `(svgPathData, width, height, viewBox)`
  /// so `CustomPainter.paint()` never re-runs regular expressions or rebuilds paths
  /// across repaints and animation frames.
  static final Map<(String, double, double, double), Path> _scaledPathCache =
      <(String, double, double, double), Path>{};

  static bool _isCommandToken(String token) {
    if (token.length != 1) {
      return false;
    }
    final code = token.codeUnitAt(0);
    return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  }

  static Path _parseUnitPath(String svgPathData) {
    final cached = _unitPathCache[svgPathData];
    if (cached != null) {
      return cached;
    }
    final path = Path();
    final tokens = _tokenRegex
        .allMatches(svgPathData)
        .map((m) => m.group(0)!)
        .toList(growable: false);

    var index = 0;
    var cmd = '';
    var curX = 0.0;
    var curY = 0.0;
    var subpathStartX = 0.0;
    var subpathStartY = 0.0;

    double nextNum() =>
        index < tokens.length ? (double.tryParse(tokens[index++]) ?? 0.0) : 0.0;

    while (index < tokens.length) {
      final token = tokens[index];
      if (_isCommandToken(token)) {
        cmd = token;
        index++;
      }
      final isRel = cmd.isNotEmpty && cmd.codeUnitAt(0) >= 97;
      switch (cmd.toUpperCase()) {
        case 'M':
          curX = (isRel ? curX : 0.0) + nextNum();
          curY = (isRel ? curY : 0.0) + nextNum();
          subpathStartX = curX;
          subpathStartY = curY;
          path.moveTo(curX, curY);
          cmd = isRel ? 'l' : 'L';
        case 'L':
          curX = (isRel ? curX : 0.0) + nextNum();
          curY = (isRel ? curY : 0.0) + nextNum();
          path.lineTo(curX, curY);
        case 'H':
          curX = (isRel ? curX : 0.0) + nextNum();
          path.lineTo(curX, curY);
        case 'V':
          curY = (isRel ? curY : 0.0) + nextNum();
          path.lineTo(curX, curY);
        case 'C':
          final ox = isRel ? curX : 0.0;
          final oy = isRel ? curY : 0.0;
          final x1 = ox + nextNum();
          final y1 = oy + nextNum();
          final x2 = ox + nextNum();
          final y2 = oy + nextNum();
          curX = ox + nextNum();
          curY = oy + nextNum();
          path.cubicTo(x1, y1, x2, y2, curX, curY);
        case 'Q':
          final ox = isRel ? curX : 0.0;
          final oy = isRel ? curY : 0.0;
          final x1 = ox + nextNum();
          final y1 = oy + nextNum();
          curX = ox + nextNum();
          curY = oy + nextNum();
          path.quadraticBezierTo(x1, y1, curX, curY);
        case 'A':
          final rx = nextNum().abs();
          final ry = nextNum().abs();
          final xAxisRotation = nextNum();
          final largeArc = nextNum() != 0.0;
          final sweepClockwise = nextNum() != 0.0;
          curX = (isRel ? curX : 0.0) + nextNum();
          curY = (isRel ? curY : 0.0) + nextNum();
          path.arcToPoint(
            Offset(curX, curY),
            radius: Radius.elliptical(rx, ry),
            rotation: xAxisRotation,
            largeArc: largeArc,
            clockwise: sweepClockwise,
          );
        case 'Z':
          path.close();
          curX = subpathStartX;
          curY = subpathStartY;
          cmd = '';
        default:
          index++;
      }
    }
    if (_unitPathCache.length < _maxScaledPathCacheEntries) {
      _unitPathCache[svgPathData] = path;
    }
    return path;
  }

  /// Parses an SVG `<path d="..."/>` string (`M`, `L`, `H`, `V`, `C`, `Q`, `A`, `Z`)
  /// once into a cached unit [Path] and returns a cached [size]-scaled [Path].
  static Path parseToScaledPath(
    String svgPathData,
    Size size, {
    double viewBox = viewBoxSize,
  }) {
    if (size.width <= 0 || size.height <= 0 || viewBox <= 0) {
      return Path();
    }
    final cacheKey = (svgPathData, size.width, size.height, viewBox);
    final cachedScaled = _scaledPathCache[cacheKey];
    if (cachedScaled != null) {
      return cachedScaled;
    }
    final unitPath = _parseUnitPath(svgPathData);
    final sx = size.width / viewBox;
    final sy = size.height / viewBox;
    final scaledPath = unitPath.transform(
      Matrix4.diagonal3Values(sx, sy, 1.0).storage,
    );
    if (_scaledPathCache.length >= _maxScaledPathCacheEntries) {
      _scaledPathCache.remove(_scaledPathCache.keys.first);
    }
    _scaledPathCache[cacheKey] = scaledPath;
    return scaledPath;
  }

  /// Draws a two-wing arrowhead at [tip] aligned to [tangentAngle] without
  /// allocating a temporary [Path].
  static void drawArcArrowhead(
    Canvas canvas,
    Offset tip,
    double tangentAngle,
    double headLength,
    Paint paint, {
    double spread = 0.58,
  }) {
    final p1 = Offset(
      tip.dx - headLength * math.cos(tangentAngle - spread),
      tip.dy - headLength * math.sin(tangentAngle - spread),
    );
    final p2 = Offset(
      tip.dx - headLength * math.cos(tangentAngle + spread),
      tip.dy - headLength * math.sin(tangentAngle + spread),
    );
    canvas.drawLine(p1, tip, paint);
    canvas.drawLine(tip, p2, paint);
  }
}

/// Canonical SVG `<path d="..."/>` specifications (`viewBox="0 0 24 24"`)
/// for Film Sim export, import, sharing, and library vector icons.
abstract final class FilmicRecipeSvgPaths {
  /// Canister / archive tray body for `RecipeSaveVectorIcon`.
  static const String saveTrayPath =
      'M 4.50 13.80 L 4.50 18.20 Q 4.50 19.80 6.10 19.80 L 17.90 19.80 Q 19.50 19.80 19.50 18.20 L 19.50 13.80';

  /// Downward archive arrow for `RecipeSaveVectorIcon`.
  static const String saveArrowPath =
      'M 12.00 3.80 L 12.00 14.20 M 8.30 10.60 L 12.00 14.30 L 15.70 10.60';

  /// 35mm film frame outer border for `FilmSimExtractVectorIcon`.
  static const String filmSimFramePath =
      'M 3.50 5.50 L 20.50 5.50 L 20.50 18.50 L 3.50 18.50 Z';

  /// 35mm film sprocket perforations for `FilmSimExtractVectorIcon`.
  static const String filmSimSprocketsPath =
      'M 6.50 5.50 L 6.50 7.30 M 10.20 5.50 L 10.20 7.30 M 13.80 5.50 L 13.80 7.30 M 17.50 5.50 L 17.50 7.30 '
      'M 6.50 16.70 L 6.50 18.50 M 10.20 16.70 L 10.20 18.50 M 13.80 16.70 L 13.80 18.50 M 17.50 16.70 L 17.50 18.50';

  /// Left and right JSON braces for `RecipeFileExportVectorIcon`.
  static const String jsonBracesPath =
      'M 8.20 5.20 Q 5.20 5.20 5.20 8.00 L 5.20 10.30 Q 5.20 12.00 3.60 12.00 Q 5.20 12.00 5.20 13.70 L 5.20 16.00 Q 5.20 18.80 8.20 18.80 '
      'M 15.80 5.20 Q 18.80 5.20 18.80 8.00 L 18.80 10.30 Q 18.80 12.00 20.40 12.00 Q 18.80 12.00 18.80 13.70 L 18.80 16.00 Q 18.80 18.80 15.80 18.80';

  /// Outward export arrow inside `RecipeFileExportVectorIcon`.
  static const String exportUpArrowPath =
      'M 12.00 15.60 L 12.00 7.40 M 9.10 10.30 L 12.00 7.40 L 14.90 10.30';

  /// Clipboard clip header for `ClipboardPasteVectorIcon`.
  static const String clipboardClipPath =
      'M 9.00 3.80 L 15.00 3.80 L 15.00 6.60 L 9.00 6.60 Z';

  /// Clipboard board outline for `ClipboardPasteVectorIcon`.
  static const String clipboardBoardPath =
      'M 9.00 5.20 L 6.60 5.20 Q 5.00 5.20 5.00 6.80 L 5.00 18.60 Q 5.00 20.20 6.60 20.20 L 17.40 20.20 Q 19.00 20.20 19.00 18.60 L 19.00 6.80 Q 19.00 5.20 17.40 5.20 L 15.00 5.20';

  /// Clipboard text lines for `ClipboardPasteVectorIcon`.
  static const String clipboardLinesPath =
      'M 8.40 11.20 L 15.60 11.20 M 8.40 14.80 L 13.40 14.80';

  /// Photo frame with horizon for `PhotoXmpExtractVectorIcon`.
  static const String photoXmpFramePath =
      'M 3.60 5.60 L 20.40 5.60 L 20.40 18.40 L 3.60 18.40 Z '
      'M 4.80 16.20 L 9.40 11.60 L 13.20 15.00 L 16.20 12.40 L 19.20 16.20';

  /// Close cross `×` for `ClosePanelVectorIcon`.
  static const String closeCrossPath =
      'M 6.80 6.80 L 17.20 17.20 M 17.20 6.80 L 6.80 17.20';

  /// Ribbon bookmark outline for `PresetBookmarkVectorIcon`.
  static const String presetBookmarkPath =
      'M 6.50 4.20 L 17.50 4.20 Q 18.50 4.20 18.50 5.20 '
      'L 18.50 19.80 L 12.00 15.60 L 5.50 19.80 L 5.50 5.20 '
      'Q 5.50 4.20 6.50 4.20 Z';

  /// Overlapping rounded squares for `CopyEditsVectorIcon`.
  static const String copyFrontSquarePath =
      'M 10.20 8.80 L 18.30 8.80 Q 19.80 8.80 19.80 10.30 '
      'L 19.80 18.30 Q 19.80 19.80 18.30 19.80 L 10.20 19.80 '
      'Q 8.70 19.80 8.70 18.30 L 8.70 10.30 Q 8.70 8.80 10.20 8.80 Z';

  /// Rear offset square bracket for `CopyEditsVectorIcon`.
  static const String copyRearBracketPath =
      'M 15.30 8.80 L 15.30 5.70 Q 15.30 4.20 13.80 4.20 '
      'L 5.70 4.20 Q 4.20 4.20 4.20 5.70 L 4.20 13.80 '
      'Q 4.20 15.30 5.70 15.30 L 8.70 15.30';

  /// Folder outline for `FileOpenVectorIcon`.
  static const String folderOpenPath =
      'M 3.80 7.20 Q 3.80 5.60 5.40 5.60 L 9.40 5.60 L 11.40 7.80 '
      'L 18.60 7.80 Q 20.20 7.80 20.20 9.40 L 20.20 17.40 '
      'Q 20.20 19.00 18.60 19.00 L 5.40 19.00 Q 3.80 19.00 3.80 17.40 Z';

  /// Lower-left interlocking chain capsule for `RecipeLinkVectorIcon`.
  static const String recipeChainLinkLowerPath =
      'M 10.20 13.80 L 8.20 15.80 Q 6.20 17.80 4.80 16.40 '
      'Q 3.40 15.00 5.40 13.00 L 8.80 9.60 Q 10.80 7.60 12.20 9.00';

  /// Upper-right interlocking chain capsule for `RecipeLinkVectorIcon`.
  static const String recipeChainLinkUpperPath =
      'M 13.80 10.20 L 15.80 8.20 Q 17.80 6.20 19.20 7.60 '
      'Q 20.60 9.00 18.60 11.00 L 15.20 14.40 Q 13.20 16.40 11.80 15.00';
}

/// Builds a [RepaintBoundary]-wrapped [TweenAnimationBuilder] vector icon that
/// smoothly interpolates `0.0 <-> 1.0` when [isActive] changes.
Widget buildAnimatedVectorIcon({
  required double size,
  required bool isActive,
  required CustomPainter Function(double progress) painterBuilder,
  int durationMs = 200,
  Curve curve = Curves.easeOutCubic,
}) {
  return RepaintBoundary(
    child: TweenAnimationBuilder<double>(
      tween: Tween<double>(
        begin: isActive ? 1.0 : 0.0,
        end: isActive ? 1.0 : 0.0,
      ),
      duration: Duration(milliseconds: durationMs),
      curve: curve,
      builder: (context, progress, _) => CustomPaint(
        size: Size.square(size),
        painter: painterBuilder(progress),
      ),
    ),
  );
}

/// Reusable [CustomPainter] that strokes one or more 24×24 SVG `<path d="..."/>`
/// specs from [FilmicSvgPathSpecs].
class FilmicStaticSvgStrokePainter extends CustomPainter {
  const FilmicStaticSvgStrokePainter({
    required this.color,
    required this.svgPaths,
    this.strokeWidth = 1.5,
  });

  final Color color;
  final List<String> svgPaths;
  final double strokeWidth;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    for (final pathSpec in svgPaths) {
      canvas.drawPath(
        FilmicSvgPathSpecs.parseToScaledPath(pathSpec, size),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant FilmicStaticSvgStrokePainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.strokeWidth != strokeWidth ||
      oldDelegate.svgPaths != svgPaths;
}
