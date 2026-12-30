import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../models/exposure_and_frame_settings.dart';
import '../theme/filmic_colors.dart';
import 'filmic_svg_path_specs.dart';

/// Canonical `<svg viewBox="0 0 24 24">` path specifications for photo frame
/// HUD chips and [PhotoFramePresetVectorIcon] presets.
abstract final class FilmicPhotoFrameSvgPaths {
  static const double defaultPresetIconSize = LayoutConstants.inlineIconSize;
  static const double strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double detailStrokeWidth =
      LayoutConstants.vectorIconDetailStrokeWidth;
  static const double activeMatFillAlpha = 0.22;
  static const double idleMatFillAlpha = 0.10;

  /// Matted gallery print frame for `ProToolVectorKind.photoFrame`:
  /// outer print sheet + inset matted photo window + subtle bottom caption line.
  static const String hudMattedFrameOuterPath =
      'M 4.00 3.50 L 20.00 3.50 L 20.00 20.50 L 4.00 20.50 Z';

  static const String hudMattedFrameInnerWindowPath =
      'M 7.20 6.40 L 16.80 6.40 L 16.80 15.20 L 7.20 15.20 Z';

  static const String hudMattedFrameCaptionPath = 'M 9.20 17.85 L 14.80 17.85';

  /// `PhotoFramePreset.off`: clean frame outline with diagonal off-slash.
  static const String presetOffFramePath =
      'M 4.50 4.50 L 19.50 4.50 L 19.50 19.50 L 4.50 19.50 Z';

  static const String presetOffSlashPath = 'M 3.40 20.60 L 20.60 3.40';

  /// `PhotoFramePreset.galleryWhite`: symmetric gallery mat border with inner window.
  static const String presetGalleryOuterPath =
      'M 3.80 3.80 L 20.20 3.80 L 20.20 20.20 L 3.80 20.20 Z';

  static const String presetGalleryInnerPath =
      'M 7.50 7.50 L 16.50 7.50 L 16.50 16.50 L 7.50 16.50 Z';

  /// `PhotoFramePreset.obsidianMatte`: double hairline dark-mat border with corner bevels.
  static const String presetObsidianDoubleBorderPath =
      'M 3.80 3.80 L 20.20 3.80 L 20.20 20.20 L 3.80 20.20 Z '
      'M 6.80 6.80 L 17.20 6.80 L 17.20 17.20 L 6.80 17.20 Z';

  static const String presetObsidianCornerAccentsPath =
      'M 3.80 3.80 L 6.80 6.80 M 20.20 3.80 L 17.20 6.80 '
      'M 3.80 20.20 L 6.80 17.20 M 20.20 20.20 L 17.20 17.20';

  /// `PhotoFramePreset.instantCaption`: Instant print proportions
  /// (thin top/side borders, generous bottom caption chin with horizontal tick).
  static const String presetInstantOuterAndWindowPath =
      'M 4.60 3.40 L 19.40 3.40 L 19.40 20.60 L 4.60 20.60 Z '
      'M 6.50 5.20 L 17.50 5.20 L 17.50 14.80 L 6.50 14.80 Z';

  static const String presetInstantCaptionTickPath =
      'M 8.80 17.75 L 15.20 17.75';

  /// `PhotoFramePreset.filmRebate35mm`: 35mm film gate with top & bottom perforation ticks.
  static const String presetRebate35mmGatePath =
      'M 3.20 4.60 L 20.80 4.60 L 20.80 19.40 L 3.20 19.40 Z '
      'M 3.20 7.80 L 20.80 7.80 M 3.20 16.20 L 20.80 16.20';

  static const String presetRebate35mmPerforationsPath =
      'M 6.40 4.60 L 6.40 7.80 M 10.10 4.60 L 10.10 7.80 '
      'M 13.90 4.60 L 13.90 7.80 M 17.60 4.60 L 17.60 7.80 '
      'M 6.40 16.20 L 6.40 19.40 M 10.10 16.20 L 10.10 19.40 '
      'M 13.90 16.20 L 13.90 19.40 M 17.60 16.20 L 17.60 19.40';
}

/// Custom `<svg viewBox="0 0 24 24">` vector icon for each [PhotoFramePreset]
/// (`Off`, `Gallery`, `Obsidian`, `Instant`, `35mm`).
class PhotoFramePresetVectorIcon extends StatelessWidget {
  const PhotoFramePresetVectorIcon({
    super.key,
    required this.preset,
    this.size = FilmicPhotoFrameSvgPaths.defaultPresetIconSize,
    this.color,
    this.isActive = false,
  });

  final PhotoFramePreset preset;
  final double size;
  final Color? color;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final effectiveColor =
        color ??
        (isActive
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary);
    return buildAnimatedVectorIcon(
      size: size,
      isActive: isActive,
      painterBuilder: (progress) => _PhotoFramePresetVectorPainter(
        preset: preset,
        color: effectiveColor,
        progress: progress,
      ),
    );
  }
}

class _PhotoFramePresetVectorPainter extends CustomPainter {
  const _PhotoFramePresetVectorPainter({
    required this.preset,
    required this.color,
    required this.progress,
  });

  final PhotoFramePreset preset;
  final Color color;
  final double progress;

  void _drawPath(Canvas canvas, Size size, String spec, Paint paint) {
    canvas.drawPath(FilmicSvgPathSpecs.parseToScaledPath(spec, size), paint);
  }

  void _paintGalleryWhite(Canvas canvas, Size size, Paint stroke) {
    final outer = FilmicSvgPathSpecs.parseToScaledPath(
      FilmicPhotoFrameSvgPaths.presetGalleryOuterPath,
      size,
    );
    final inner = FilmicSvgPathSpecs.parseToScaledPath(
      FilmicPhotoFrameSvgPaths.presetGalleryInnerPath,
      size,
    );
    final matRing = Path()
      ..fillType = PathFillType.evenOdd
      ..addPath(outer, Offset.zero)
      ..addPath(inner, Offset.zero);
    final matAlpha =
        FilmicPhotoFrameSvgPaths.idleMatFillAlpha +
        (FilmicPhotoFrameSvgPaths.activeMatFillAlpha -
                FilmicPhotoFrameSvgPaths.idleMatFillAlpha) *
            progress;
    canvas.drawPath(
      matRing,
      Paint()
        ..color = color.withValues(alpha: matAlpha)
        ..style = PaintingStyle.fill,
    );
    canvas.drawPath(outer, stroke);
    canvas.drawPath(inner, stroke);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicPhotoFrameSvgPaths.strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final detailStroke = Paint()
      ..color = color.withValues(alpha: 0.72 + 0.28 * progress)
      ..style = PaintingStyle.stroke
      ..strokeWidth = FilmicPhotoFrameSvgPaths.detailStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (preset) {
      case PhotoFramePreset.off:
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetOffFramePath,
          detailStroke,
        );
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetOffSlashPath,
          stroke,
        );
      case PhotoFramePreset.galleryWhite:
        _paintGalleryWhite(canvas, size, stroke);
      case PhotoFramePreset.obsidianMatte:
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetObsidianDoubleBorderPath,
          stroke,
        );
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetObsidianCornerAccentsPath,
          detailStroke,
        );
      case PhotoFramePreset.instantCaption:
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetInstantOuterAndWindowPath,
          stroke,
        );
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetInstantCaptionTickPath,
          detailStroke,
        );
      case PhotoFramePreset.filmRebate35mm:
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetRebate35mmGatePath,
          stroke,
        );
        _drawPath(
          canvas,
          size,
          FilmicPhotoFrameSvgPaths.presetRebate35mmPerforationsPath,
          detailStroke,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _PhotoFramePresetVectorPainter oldDelegate) =>
      oldDelegate.preset != preset ||
      oldDelegate.color != color ||
      oldDelegate.progress != progress;
}
