import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../rust/recipe/local_layers.dart';
import '../theme/filmic_colors.dart';

const double _defaultGradingIconSize = 16.0;
const double _strokeRatio = 0.085;

/// Minimalist handcrafted pipette / eyedropper vector icon for White Balance
/// and Targeted Color Editor sampling.
class EyedropperVectorIcon extends StatelessWidget {
  const EyedropperVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _EyedropperPainter(color: color),
        ),
      );
}

class _EyedropperPainter extends CustomPainter {
  const _EyedropperPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.2)
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final body = Path()
      ..moveTo(s * 0.16, s * 0.84)
      ..lineTo(s * 0.24, s * 0.64)
      ..lineTo(s * 0.56, s * 0.32)
      ..lineTo(s * 0.68, s * 0.44)
      ..lineTo(s * 0.36, s * 0.76)
      ..close();
    canvas.drawPath(body, stroke);

    // Collar crossbar.
    canvas.drawLine(
      Offset(s * 0.48, s * 0.24),
      Offset(s * 0.76, s * 0.52),
      stroke,
    );

    // Bulb handle.
    final bulb = Path()
      ..moveTo(s * 0.58, s * 0.30)
      ..lineTo(s * 0.69, s * 0.19)
      ..arcToPoint(
        Offset(s * 0.81, s * 0.31),
        radius: Radius.circular(s * 0.10),
      )
      ..lineTo(s * 0.70, s * 0.42);
    canvas.drawPath(bulb, stroke);
  }

  @override
  bool shouldRepaint(_EyedropperPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Clean circular patch-retouch vector icon for Non-Destructive Object Removal.
class SpotHealVectorIcon extends StatelessWidget {
  const SpotHealVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _SpotHealPainter(color: color),
        ),
      );
}

class _SpotHealPainter extends CustomPainter {
  const _SpotHealPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.2)
      ..strokeCap = StrokeCap.round;

    final center = Offset(s * 0.50, s * 0.50);
    final radius = s * 0.34;
    const segments = 6;
    const sweep = (math.pi * 2.0 / segments) * 0.58;
    final rect = Rect.fromCircle(center: center, radius: radius);
    for (var i = 0; i < segments; i++) {
      final start = i * (math.pi * 2.0 / segments);
      canvas.drawArc(rect, start, sweep, false, stroke);
    }

    // Subtle central plus / retouch crosshair.
    canvas.drawLine(
      Offset(center.dx - s * 0.13, center.dy),
      Offset(center.dx + s * 0.13, center.dy),
      stroke,
    );
    canvas.drawLine(
      Offset(center.dx, center.dy - s * 0.13),
      Offset(center.dx, center.dy + s * 0.13),
      stroke,
    );
  }

  @override
  bool shouldRepaint(_SpotHealPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Minimalist eye icon for toggling "Show Selected Range" isolation preview.
class RangeMaskEyeVectorIcon extends StatelessWidget {
  const RangeMaskEyeVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
    this.isActive = false,
  });

  final double size;
  final Color color;
  final bool isActive;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _RangeMaskEyePainter(color: color, isActive: isActive),
        ),
      );
}

class _RangeMaskEyePainter extends CustomPainter {
  const _RangeMaskEyePainter({required this.color, required this.isActive});

  final Color color;
  final bool isActive;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.2)
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final almond = Path()
      ..moveTo(s * 0.12, s * 0.50)
      ..quadraticBezierTo(s * 0.50, s * 0.16, s * 0.88, s * 0.50)
      ..quadraticBezierTo(s * 0.50, s * 0.84, s * 0.12, s * 0.50)
      ..close();
    canvas.drawPath(almond, stroke);

    final pupilCenter = Offset(s * 0.50, s * 0.50);
    if (isActive) {
      canvas.drawCircle(
        pupilCenter,
        s * 0.14,
        Paint()
          ..color = color
          ..style = PaintingStyle.fill,
      );
    } else {
      canvas.drawCircle(pupilCenter, s * 0.13, stroke);
    }
  }

  @override
  bool shouldRepaint(_RangeMaskEyePainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.isActive != isActive;
}

/// Minimalist dual-frame swatch icon for "Match Photo Look" reference extraction.
class PhotoLookMatchVectorIcon extends StatelessWidget {
  const PhotoLookMatchVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _PhotoLookMatchPainter(color: color),
        ),
      );
}

class _PhotoLookMatchPainter extends CustomPainter {
  const _PhotoLookMatchPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.2)
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(s * 0.14, s * 0.18, s * 0.52, s * 0.44),
        Radius.circular(s * 0.08),
      ),
      stroke,
    );
    // Three tonal swatch dots below-right representing Shadows / Midtones / Highlights.
    final fill = Paint()
      ..color = color
      ..style = PaintingStyle.fill;
    final dotR = s * 0.065;
    canvas.drawCircle(Offset(s * 0.46, s * 0.78), dotR, stroke);
    canvas.drawCircle(Offset(s * 0.64, s * 0.78), dotR, fill);
    canvas.drawCircle(Offset(s * 0.82, s * 0.78), dotR, stroke);
  }

  @override
  bool shouldRepaint(_PhotoLookMatchPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Split-frame vector icon for fitting a 3D `.cube` LUT from a Before/After photo pair.
class BeforeAfterPairVectorIcon extends StatelessWidget {
  const BeforeAfterPairVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _BeforeAfterPairPainter(color: color),
        ),
      );
}

class _BeforeAfterPairPainter extends CustomPainter {
  const _BeforeAfterPairPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.2)
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(s * 0.14, s * 0.22, s * 0.72, s * 0.56),
        Radius.circular(s * 0.08),
      ),
      stroke,
    );
    // Vertical split divider.
    canvas.drawLine(
      Offset(s * 0.50, s * 0.14),
      Offset(s * 0.50, s * 0.86),
      stroke,
    );
    // Subtle tonal fill on the right ("After") half.
    canvas.drawRRect(
      RRect.fromRectAndCorners(
        Rect.fromLTWH(s * 0.50, s * 0.22, s * 0.36, s * 0.56),
        topRight: Radius.circular(s * 0.08),
        bottomRight: Radius.circular(s * 0.08),
      ),
      Paint()
        ..color = color.withValues(alpha: 0.24)
        ..style = PaintingStyle.fill,
    );
  }

  @override
  bool shouldRepaint(_BeforeAfterPairPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Crisp monochrome vector icon for each [LocalMaskKind] (`Magic`, `Sky`,
/// `Skin`, `Linear`, `Radial`, `Luma`).
class LocalMaskKindVectorIcon extends StatelessWidget {
  const LocalMaskKindVectorIcon({
    super.key,
    required this.kind,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final LocalMaskKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _LocalMaskKindPainter(kind: kind, color: color),
        ),
      );
}

class _LocalMaskKindPainter extends CustomPainter {
  const _LocalMaskKindPainter({required this.kind, required this.color});

  final LocalMaskKind kind;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.1)
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (kind) {
      case LocalMaskKind.magicSelect:
        // Four-point optical selection star + subtle corner reticle ticks.
        final star = Path()
          ..moveTo(s * 0.50, s * 0.14)
          ..quadraticBezierTo(s * 0.54, s * 0.46, s * 0.86, s * 0.50)
          ..quadraticBezierTo(s * 0.54, s * 0.54, s * 0.50, s * 0.86)
          ..quadraticBezierTo(s * 0.46, s * 0.54, s * 0.14, s * 0.50)
          ..quadraticBezierTo(s * 0.46, s * 0.46, s * 0.50, s * 0.14)
          ..close();
        canvas.drawPath(star, stroke);
      case LocalMaskKind.skyAuto:
        // Horizon line + upper cloud/sun arc.
        canvas.drawLine(
          Offset(s * 0.12, s * 0.74),
          Offset(s * 0.88, s * 0.74),
          stroke,
        );
        final cloud = Path()
          ..moveTo(s * 0.22, s * 0.56)
          ..arcToPoint(
            Offset(s * 0.44, s * 0.36),
            radius: Radius.circular(s * 0.16),
          )
          ..arcToPoint(
            Offset(s * 0.72, s * 0.44),
            radius: Radius.circular(s * 0.18),
          )
          ..arcToPoint(
            Offset(s * 0.78, s * 0.56),
            radius: Radius.circular(s * 0.10),
          )
          ..close();
        canvas.drawPath(cloud, stroke);
      case LocalMaskKind.skinAuto:
        // Minimalist portrait head + shoulders silhouette.
        canvas.drawCircle(Offset(s * 0.50, s * 0.34), s * 0.16, stroke);
        final shoulders = Path()
          ..moveTo(s * 0.20, s * 0.82)
          ..quadraticBezierTo(s * 0.50, s * 0.56, s * 0.80, s * 0.82);
        canvas.drawPath(shoulders, stroke);
      case LocalMaskKind.linearGradient:
        // Three graduated horizontal density bars.
        canvas.drawLine(
          Offset(s * 0.14, s * 0.24),
          Offset(s * 0.86, s * 0.24),
          stroke,
        );
        canvas.drawLine(
          Offset(s * 0.22, s * 0.50),
          Offset(s * 0.78, s * 0.50),
          stroke,
        );
        canvas.drawLine(
          Offset(s * 0.34, s * 0.76),
          Offset(s * 0.66, s * 0.76),
          stroke,
        );
      case LocalMaskKind.radialGradient:
        // Concentric elliptical spotlight + center dot.
        canvas.drawOval(
          Rect.fromCenter(
            center: Offset(s * 0.50, s * 0.50),
            width: s * 0.74,
            height: s * 0.56,
          ),
          stroke,
        );
        canvas.drawCircle(
          Offset(s * 0.50, s * 0.50),
          s * 0.09,
          Paint()
            ..color = color
            ..style = PaintingStyle.fill,
        );
      case LocalMaskKind.lumaRange:
        // Half-toned luminance circle (split dark/light).
        final center = Offset(s * 0.50, s * 0.50);
        final r = s * 0.34;
        canvas.drawCircle(center, r, stroke);
        final rightHalf = Path()
          ..addArc(
            Rect.fromCircle(center: center, radius: r),
            -math.pi * 0.5,
            math.pi,
          )
          ..close();
        canvas.drawPath(
          rightHalf,
          Paint()
            ..color = color.withValues(alpha: 0.35)
            ..style = PaintingStyle.fill,
        );
    }
  }

  @override
  bool shouldRepaint(_LocalMaskKindPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}

/// Minimalist spirit-level / horizon-plumb vector icon for `Auto Level`.
class AutoLevelVectorIcon extends StatelessWidget {
  const AutoLevelVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _AutoLevelPainter(color: color),
        ),
      );
}

class _AutoLevelPainter extends CustomPainter {
  const _AutoLevelPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.1)
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(
      Offset(s * 0.12, s * 0.56),
      Offset(s * 0.88, s * 0.56),
      stroke,
    );
    canvas.drawLine(
      Offset(s * 0.50, s * 0.22),
      Offset(s * 0.50, s * 0.78),
      stroke,
    );
    canvas.drawArc(
      Rect.fromCircle(center: Offset(s * 0.50, s * 0.56), radius: s * 0.24),
      -math.pi * 0.85,
      math.pi * 0.70,
      false,
      stroke,
    );
  }

  @override
  bool shouldRepaint(_AutoLevelPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Minimalist sensor-dust detector vector icon (`Auto Dust`).
class AutoDustVectorIcon extends StatelessWidget {
  const AutoDustVectorIcon({
    super.key,
    this.size = _defaultGradingIconSize,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        child: CustomPaint(
          size: Size.square(size),
          painter: _AutoDustPainter(color: color),
        ),
      );
}

class _AutoDustPainter extends CustomPainter {
  const _AutoDustPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = (s * _strokeRatio).clamp(1.15, 2.1)
      ..strokeCap = StrokeCap.round;
    final fill = Paint()
      ..color = color
      ..style = PaintingStyle.fill;

    canvas.drawCircle(Offset(s * 0.38, s * 0.58), s * 0.22, stroke);
    canvas.drawCircle(Offset(s * 0.38, s * 0.58), s * 0.05, fill);
    // Small sparkle top-right indicating automatic detection.
    canvas.drawLine(
      Offset(s * 0.74, s * 0.16),
      Offset(s * 0.74, s * 0.40),
      stroke,
    );
    canvas.drawLine(
      Offset(s * 0.62, s * 0.28),
      Offset(s * 0.86, s * 0.28),
      stroke,
    );
  }

  @override
  bool shouldRepaint(_AutoDustPainter oldDelegate) =>
      oldDelegate.color != color;
}
