part of 'filmic_pro_tools_vector_icons.dart';

/// Semantic vector icon kinds for video playback & transport controls.
enum VideoTransportIconKind { play, pause, replay, volumeOn, volumeMuted }

/// Canonical `<svg viewBox="0 0 24 24">` path specifications for video transport
/// and auxiliary HUD actions.
abstract final class _VideoAndHudSvgPaths {
  static const String playTrianglePath =
      'M 7.50 5.20 L 18.80 12.00 L 7.50 18.80 Z';

  static const String pauseBarsPath =
      'M 8.20 5.50 L 8.20 18.50 M 15.80 5.50 L 15.80 18.50';

  static const String speakerHornPath =
      'M 5.00 9.50 L 8.80 9.50 L 13.50 5.50 L 13.50 18.50 '
      'L 8.80 14.50 L 5.00 14.50 Z';

  static const String speakerWavesPath =
      'M 16.50 9.20 Q 18.80 12.00 16.50 14.80 '
      'M 18.60 7.00 Q 21.80 12.00 18.60 17.00';

  static const String speakerMuteCrossPath =
      'M 16.50 9.50 L 20.50 14.50 M 20.50 9.50 L 16.50 14.50';

  static const String checkMarkPath = 'M 5.20 12.50 L 9.80 17.00 L 19.00 7.20';

  static const String closeCrossPath =
      'M 6.50 6.50 L 17.50 17.50 M 17.50 6.50 L 6.50 17.50';

  static const String eyeContourPath =
      'M 2.80 12.00 Q 12.00 4.50 21.20 12.00 Q 12.00 19.50 2.80 12.00 Z';

  static const String eyeSlashPath = 'M 4.50 4.50 L 19.50 19.50';

  static const String dropdownChevronPath =
      'M 7.20 9.80 L 12.00 14.60 L 16.80 9.80';

  static const String keyboardFramePath =
      'M 3.00 6.50 L 21.00 6.50 L 21.00 17.50 L 3.00 17.50 Z '
      'M 6.50 10.00 L 8.00 10.00 M 11.20 10.00 L 12.80 10.00 M 16.00 10.00 L 17.50 10.00 '
      'M 7.50 14.20 L 16.50 14.20';

  static const String damagedFramePath =
      'M 4.00 5.00 L 20.00 5.00 L 20.00 19.00 L 4.00 19.00 Z '
      'M 4.00 14.50 L 9.20 10.20 L 13.50 14.00 L 16.80 11.40 L 20.00 14.50 '
      'M 7.00 7.00 L 17.00 17.00';

  static const String cameraShakePath =
      'M 6.50 8.50 L 9.00 8.50 L 10.20 6.80 L 13.80 6.80 L 15.00 8.50 '
      'L 17.50 8.50 L 17.50 17.20 L 6.50 17.20 Z '
      'M 3.20 8.00 Q 1.80 12.50 3.20 17.00 '
      'M 20.80 8.00 Q 22.20 12.50 20.80 17.00';

  static const String alertTrianglePath =
      'M 12.00 4.00 L 20.50 19.00 L 3.50 19.00 Z '
      'M 12.00 9.60 L 12.00 13.80 '
      'M 12.00 16.40 L 12.01 16.40';

  static const String swapCyclePath =
      'M 4.50 9.00 L 19.50 9.00 M 15.80 5.50 L 19.50 9.00 L 15.80 12.50 '
      'M 19.50 15.00 L 4.50 15.00 M 8.20 11.50 L 4.50 15.00 L 8.20 18.50';

  static const String blendPlusPath =
      'M 12.00 7.60 L 12.00 16.40 M 7.60 12.00 L 16.40 12.00';

  static const String blendWavePath =
      'M 3.50 10.20 Q 7.75 6.80 12.00 10.20 Q 16.25 13.60 20.50 10.20 '
      'M 3.50 14.60 Q 7.75 11.20 12.00 14.60 Q 16.25 18.00 20.50 14.60';

  static const String blendCrescentPath =
      'M 14.80 4.60 Q 8.20 5.40 8.20 12.00 Q 8.20 18.60 14.80 19.40 '
      'Q 11.80 16.60 11.80 12.00 Q 11.80 7.40 14.80 4.60 Z';

  static const String blendSunRaysPath =
      'M 12.00 3.40 L 12.00 5.40 M 12.00 18.60 L 12.00 20.60 '
      'M 3.40 12.00 L 5.40 12.00 M 18.60 12.00 L 20.60 12.00 '
      'M 5.90 5.90 L 7.30 7.30 M 16.70 16.70 L 18.10 18.10 '
      'M 18.10 5.90 L 16.70 7.30 M 7.30 16.70 L 5.90 18.10';

  static const String blendLayersPath =
      'M 12.00 4.50 L 20.00 9.00 L 12.00 13.50 L 4.00 9.00 Z '
      'M 4.00 13.20 L 12.00 17.70 L 20.00 13.20 '
      'M 4.00 16.80 L 12.00 20.50 L 20.00 16.80';

  static const String blendFlarePath =
      'M 12.00 3.20 L 13.80 10.20 L 20.80 12.00 L 13.80 13.80 '
      'L 12.00 20.80 L 10.20 13.80 L 3.20 12.00 L 10.20 10.20 Z';
}

/// Custom `<svg viewBox="0 0 24 24">` vector icon for video playback & audio
/// transport controls in `DarkroomVideoPreview` and `VideoClipPlayerCard`.
class VideoTransportVectorIcon extends StatelessWidget {
  const VideoTransportVectorIcon({
    super.key,
    required this.kind,
    this.size = 18.0,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final VideoTransportIconKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _VideoTransportVectorPainter(kind: kind, color: color),
      ),
    );
  }
}

class _VideoTransportVectorPainter extends CustomPainter {
  const _VideoTransportVectorPainter({required this.kind, required this.color});

  final VideoTransportIconKind kind;
  final Color color;

  void _drawScaledPath(Canvas canvas, Size size, String spec, Paint stroke) {
    canvas.drawPath(FilmicSvgPathSpecs.parseToScaledPath(spec, size), stroke);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final strokeW = (size.shortestSide * 0.095).clamp(1.35, 2.4);
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeW
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (kind) {
      case VideoTransportIconKind.play:
        final triPath = FilmicSvgPathSpecs.parseToScaledPath(
          _VideoAndHudSvgPaths.playTrianglePath,
          size,
        );
        canvas.drawPath(
          triPath,
          Paint()
            ..color = color.withValues(alpha: 0.22)
            ..style = PaintingStyle.fill,
        );
        canvas.drawPath(triPath, stroke);
      case VideoTransportIconKind.pause:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.pauseBarsPath,
          stroke,
        );
      case VideoTransportIconKind.replay:
        final cx = size.width * 0.5;
        final cy = size.height * 0.5;
        final r = math.min(cx, cy) * 0.72;
        const startAngle = -2.35;
        const sweepAngle = 4.65;
        canvas.drawArc(
          Rect.fromCircle(center: Offset(cx, cy), radius: r),
          startAngle,
          sweepAngle,
          false,
          stroke,
        );
        final tip = Offset(
          cx + r * math.cos(startAngle),
          cy + r * math.sin(startAngle),
        );
        FilmicSvgPathSpecs.drawArcArrowhead(
          canvas,
          tip,
          startAngle - (math.pi * 0.5),
          r * 0.42,
          stroke,
          spread: 0.60,
        );
      case VideoTransportIconKind.volumeOn:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.speakerHornPath,
          stroke,
        );
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.speakerWavesPath,
          stroke,
        );
      case VideoTransportIconKind.volumeMuted:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.speakerHornPath,
          stroke,
        );
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.speakerMuteCrossPath,
          stroke,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _VideoTransportVectorPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}

/// Semantic vector icon kinds for auxiliary HUD/menu actions (`check`, `close`,
/// `ghostEyeOn`, `ghostEyeOff`, `dropdownChevron`, `keyboard`, `damagedFrame`,
/// `radioChecked`, `radioUnchecked`, `cameraShake`, `alertTriangle`).
enum HudAuxiliaryVectorKind {
  check,
  close,
  ghostEyeOn,
  ghostEyeOff,
  dropdownChevron,
  keyboard,
  damagedFrame,
  radioChecked,
  radioUnchecked,
  cameraShake,
  alertTriangle,
  swapCycle,
}

/// Custom `<svg viewBox="0 0 24 24">` vector icon for auxiliary HUD and menu actions.
class HudAuxiliaryVectorIcon extends StatelessWidget {
  const HudAuxiliaryVectorIcon({
    super.key,
    required this.kind,
    this.size = 16.0,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final HudAuxiliaryVectorKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _HudAuxiliaryVectorPainter(kind: kind, color: color),
      ),
    );
  }
}

class _HudAuxiliaryVectorPainter extends CustomPainter {
  const _HudAuxiliaryVectorPainter({required this.kind, required this.color});

  final HudAuxiliaryVectorKind kind;
  final Color color;

  void _drawScaledPath(Canvas canvas, Size size, String spec, Paint stroke) {
    canvas.drawPath(FilmicSvgPathSpecs.parseToScaledPath(spec, size), stroke);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final strokeW = (size.shortestSide * 0.095).clamp(1.15, 1.85);
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeW
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (kind) {
      case HudAuxiliaryVectorKind.check:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.checkMarkPath,
          stroke,
        );
      case HudAuxiliaryVectorKind.close:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.closeCrossPath,
          stroke,
        );
      case HudAuxiliaryVectorKind.ghostEyeOn:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.eyeContourPath,
          stroke,
        );
        canvas.drawCircle(
          Offset(size.width * 0.5, size.height * 0.5),
          size.shortestSide * 0.14,
          stroke,
        );
      case HudAuxiliaryVectorKind.ghostEyeOff:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.eyeContourPath,
          stroke,
        );
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.eyeSlashPath,
          stroke,
        );
      case HudAuxiliaryVectorKind.dropdownChevron:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.dropdownChevronPath,
          stroke,
        );
      case HudAuxiliaryVectorKind.keyboard:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.keyboardFramePath,
          stroke,
        );
      case HudAuxiliaryVectorKind.damagedFrame:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.damagedFramePath,
          stroke,
        );
      case HudAuxiliaryVectorKind.radioChecked:
        final center = Offset(size.width * 0.5, size.height * 0.5);
        final r = size.shortestSide * 0.38;
        canvas.drawCircle(center, r, stroke);
        canvas.drawCircle(
          center,
          r * 0.52,
          Paint()
            ..color = color
            ..style = PaintingStyle.fill,
        );
      case HudAuxiliaryVectorKind.radioUnchecked:
        canvas.drawCircle(
          Offset(size.width * 0.5, size.height * 0.5),
          size.shortestSide * 0.38,
          stroke,
        );
      case HudAuxiliaryVectorKind.cameraShake:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.cameraShakePath,
          stroke,
        );
      case HudAuxiliaryVectorKind.alertTriangle:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.alertTrianglePath,
          stroke,
        );
      case HudAuxiliaryVectorKind.swapCycle:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.swapCyclePath,
          stroke,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _HudAuxiliaryVectorPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}

/// Custom `<svg viewBox="0 0 24 24">` vector icon for [CompositeBlendMode] in
/// `MultiExposureHudBar` and `DarkroomCompositeBar`.
class CompositeBlendModeVectorIcon extends StatelessWidget {
  const CompositeBlendModeVectorIcon({
    super.key,
    required this.mode,
    this.size = 14.0,
    this.color = FilmicColors.silverHalidePrimary,
  });

  final CompositeBlendMode mode;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _CompositeBlendModeVectorPainter(mode: mode, color: color),
      ),
    );
  }
}

class _CompositeBlendModeVectorPainter extends CustomPainter {
  const _CompositeBlendModeVectorPainter({
    required this.mode,
    required this.color,
  });

  final CompositeBlendMode mode;
  final Color color;

  void _drawScaledPath(Canvas canvas, Size size, String spec, Paint stroke) {
    canvas.drawPath(FilmicSvgPathSpecs.parseToScaledPath(spec, size), stroke);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final strokeW = (size.shortestSide * 0.10).clamp(1.25, 2.0);
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeW
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (mode) {
      case CompositeBlendMode.additive:
        canvas.drawCircle(
          Offset(size.width * 0.5, size.height * 0.5),
          size.shortestSide * 0.38,
          stroke,
        );
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.blendPlusPath,
          stroke,
        );
      case CompositeBlendMode.average:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.blendWavePath,
          stroke,
        );
      case CompositeBlendMode.darken:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.blendCrescentPath,
          stroke,
        );
      case CompositeBlendMode.lighten:
        canvas.drawCircle(
          Offset(size.width * 0.5, size.height * 0.5),
          size.shortestSide * 0.22,
          stroke,
        );
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.blendSunRaysPath,
          stroke,
        );
      case CompositeBlendMode.screen:
        final r = size.shortestSide * 0.28;
        canvas.drawCircle(
          Offset(size.width * 0.38, size.height * 0.5),
          r,
          stroke,
        );
        canvas.drawCircle(
          Offset(size.width * 0.62, size.height * 0.5),
          r,
          stroke,
        );
      case CompositeBlendMode.multiply:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.blendLayersPath,
          stroke,
        );
      case CompositeBlendMode.photometric:
        _drawScaledPath(
          canvas,
          size,
          _VideoAndHudSvgPaths.blendFlarePath,
          stroke,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _CompositeBlendModeVectorPainter oldDelegate) =>
      oldDelegate.mode != mode || oldDelegate.color != color;
}
