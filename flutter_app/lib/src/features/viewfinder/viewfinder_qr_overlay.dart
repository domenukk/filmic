import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/qr_and_exposure_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/hardware_camera_models.dart';

const double _qrReticleStrokeWidth = 2.0;
const double _qrReticleShadowExtraWidth = 1.6;
const double _qrReticleMinArmDp = 12.0;
const double _qrReticleMaxArmDp = 24.0;
const double _qrReticleArmBoxFraction = 0.24;
const double _qrReticlePaddingFraction = 0.012;
const double _qrReticleShadowAlpha = 0.52;
const double _qrPillMaxWidthDp = 320.0;
const double _qrPillSurfaceAlpha = 0.84;
const double _qrPillLeadingIconSize = 16.0;
const double _qrPillDismissIconSize = 14.0;
const Duration _qrOverlayAnimDuration = Duration(milliseconds: 180);

/// Subtle brass optical corner-bracket reticle framing a detected QR code
/// directly over the live camera image.
class ViewfinderQrReticleOverlay extends StatelessWidget {
  const ViewfinderQrReticleOverlay({
    super.key = FilmicQrAndExposureKeys.viewfinderQrReticle,
    required this.detection,
    required this.lensFacing,
  });

  final QrScanDetection detection;
  final CameraLensFacing lensFacing;

  @override
  Widget build(BuildContext context) {
    final bounds = detection.boundsNorm;
    final rawMinX = bounds[0].clamp(0.0, 1.0);
    final rawMinY = bounds[1].clamp(0.0, 1.0);
    final rawMaxX = bounds[2].clamp(0.0, 1.0);
    final rawMaxY = bounds[3].clamp(0.0, 1.0);
    final isFront = lensFacing == CameraLensFacing.front;
    final minX = isFront ? (1.0 - rawMaxX).clamp(0.0, 1.0) : rawMinX;
    final maxX = isFront ? (1.0 - rawMinX).clamp(0.0, 1.0) : rawMaxX;
    final normRect = Rect.fromLTRB(
      math.min(minX, maxX),
      math.min(rawMinY, rawMaxY),
      math.max(minX, maxX),
      math.max(rawMinY, rawMaxY),
    );
    return IgnorePointer(
      child: RepaintBoundary(
        child: CustomPaint(
          size: Size.infinite,
          painter: _QrCornerBracketPainter(
            normalizedRect: normRect,
            accentColor: detection.kind == QrPayloadKind.filmicRecipe
                ? FilmicColors.brassDialAccent
                : FilmicColors.silverHalidePrimary,
          ),
        ),
      ),
    );
  }
}

class _QrCornerBracketPainter extends CustomPainter {
  const _QrCornerBracketPainter({
    required this.normalizedRect,
    required this.accentColor,
  });

  final Rect normalizedRect;
  final Color accentColor;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 ||
        size.height <= 0.0 ||
        normalizedRect.width <= 0.0 ||
        normalizedRect.height <= 0.0) {
      return;
    }
    final padX = size.width * _qrReticlePaddingFraction;
    final padY = size.height * _qrReticlePaddingFraction;
    final rect = Rect.fromLTRB(
      (normalizedRect.left * size.width - padX).clamp(0.0, size.width),
      (normalizedRect.top * size.height - padY).clamp(0.0, size.height),
      (normalizedRect.right * size.width + padX).clamp(0.0, size.width),
      (normalizedRect.bottom * size.height + padY).clamp(0.0, size.height),
    );
    final arm = (math.min(rect.width, rect.height) * _qrReticleArmBoxFraction)
        .clamp(_qrReticleMinArmDp, _qrReticleMaxArmDp);

    final path = Path()
      ..moveTo(rect.left, rect.top + arm)
      ..lineTo(rect.left, rect.top)
      ..lineTo(rect.left + arm, rect.top)
      ..moveTo(rect.right - arm, rect.top)
      ..lineTo(rect.right, rect.top)
      ..lineTo(rect.right, rect.top + arm)
      ..moveTo(rect.left, rect.bottom - arm)
      ..lineTo(rect.left, rect.bottom)
      ..lineTo(rect.left + arm, rect.bottom)
      ..moveTo(rect.right - arm, rect.bottom)
      ..lineTo(rect.right, rect.bottom)
      ..lineTo(rect.right, rect.bottom - arm);

    final shadowPaint = Paint()
      ..color = FilmicColors.obsidianChassis.withValues(
        alpha: _qrReticleShadowAlpha,
      )
      ..style = PaintingStyle.stroke
      ..strokeWidth = _qrReticleStrokeWidth + _qrReticleShadowExtraWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final bracketPaint = Paint()
      ..color = accentColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = _qrReticleStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(path, shadowPaint);
    canvas.drawPath(path, bracketPaint);
  }

  @override
  bool shouldRepaint(covariant _QrCornerBracketPainter oldDelegate) =>
      oldDelegate.normalizedRect != normalizedRect ||
      oldDelegate.accentColor != accentColor;
}

/// Calm, borderless floating viewfinder QR action pill that lets photographers
/// apply a scanned Film Sim live, open a safe web/mail/tel link, or copy plain
/// text in a single tap without interrupting framing.
class ViewfinderQrActionPill extends StatelessWidget {
  const ViewfinderQrActionPill({
    super.key = FilmicQrAndExposureKeys.viewfinderQrPill,
    required this.detection,
    required this.onActivate,
    required this.onDismiss,
    this.counterRotationTurns = 0.0,
  });

  final QrScanDetection detection;
  final VoidCallback onActivate;
  final VoidCallback onDismiss;
  final double counterRotationTurns;

  String get _primaryActionLabel {
    final base = detection.displayLabel.trim();
    return switch (detection.kind) {
      QrPayloadKind.filmicRecipe =>
        '${FilmicQrAndExposureStrings.viewfinderQrApplyPrefix} $base',
      QrPayloadKind.webUrl || QrPayloadKind.mailto || QrPayloadKind.tel =>
        base.isNotEmpty
            ? base
            : FilmicQrAndExposureStrings.viewfinderQrOpenPrefix,
      QrPayloadKind.plainText =>
        base.isNotEmpty
            ? base
            : FilmicQrAndExposureStrings.viewfinderQrCopyPrefix,
    };
  }

  Widget _buildLeadingGlyph() {
    final isRecipe = detection.kind == QrPayloadKind.filmicRecipe;
    final color = isRecipe
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;
    return switch (detection.kind) {
      QrPayloadKind.filmicRecipe => _QrKindGlyph(
        kind: _QrGlyphKind.qrBadge,
        size: _qrPillLeadingIconSize,
        color: color,
      ),
      QrPayloadKind.webUrl ||
      QrPayloadKind.mailto ||
      QrPayloadKind.tel => _QrKindGlyph(
        kind: _QrGlyphKind.externalLink,
        size: _qrPillLeadingIconSize,
        color: color,
      ),
      QrPayloadKind.plainText => CopyEditsVectorIcon(
        size: _qrPillLeadingIconSize,
        color: color,
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final isRecipe = detection.kind == QrPayloadKind.filmicRecipe;
    final pill = ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: _qrPillMaxWidthDp),
      child: FilmicFrostedOverlaySurface(
        useBlur: false,
        surfaceAlpha: _qrPillSurfaceAlpha,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Flexible(
              child: Semantics(
                button: true,
                label: '$_primaryActionLabel · ${detection.subtitle}',
                excludeSemantics: true,
                onTap: onActivate,
                child: InkWell(
                  key: FilmicQrAndExposureKeys.viewfinderQrActionButton,
                  canRequestFocus: false,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  onTap: onActivate,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minHeight: LayoutConstants.minTouchTargetSize,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.only(
                        left: LayoutConstants.space14,
                        right: LayoutConstants.space8,
                        top: LayoutConstants.space6,
                        bottom: LayoutConstants.space6,
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          _buildLeadingGlyph(),
                          const SizedBox(width: LayoutConstants.space8),
                          Flexible(
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text(
                                  _primaryActionLabel,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: FilmicTheme.captionMonoStyle.copyWith(
                                    color: isRecipe
                                        ? FilmicColors.brassDialAccent
                                        : FilmicColors.silverHalidePrimary,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                                if (detection.subtitle.trim().isNotEmpty)
                                  Text(
                                    detection.subtitle,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: FilmicTheme.microEngravedStyle
                                        .copyWith(
                                          color: FilmicColors.seleniumSecondary,
                                        ),
                                  ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
            Semantics(
              button: true,
              label: FilmicQrAndExposureStrings.viewfinderQrDismissTooltip,
              excludeSemantics: true,
              onTap: onDismiss,
              child: Tooltip(
                message: FilmicQrAndExposureStrings.viewfinderQrDismissTooltip,
                excludeFromSemantics: true,
                child: InkWell(
                  key: FilmicQrAndExposureKeys.viewfinderQrDismissButton,
                  canRequestFocus: false,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  onTap: onDismiss,
                  child: const SizedBox(
                    width: LayoutConstants.minTouchTargetSize,
                    height: LayoutConstants.minTouchTargetSize,
                    child: Center(
                      child: HudAuxiliaryVectorIcon(
                        kind: HudAuxiliaryVectorKind.close,
                        size: _qrPillDismissIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
    if (counterRotationTurns.abs() <=
        LayoutConstants.fineFloatComparisonEpsilon) {
      return pill;
    }
    return AnimatedRotation(
      turns: counterRotationTurns,
      duration: _qrOverlayAnimDuration,
      curve: Curves.easeOutCubic,
      child: pill,
    );
  }
}

enum _QrGlyphKind { qrBadge, externalLink }

class _QrKindGlyph extends StatelessWidget {
  const _QrKindGlyph({
    required this.kind,
    required this.size,
    required this.color,
  });

  final _QrGlyphKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: Size.square(size),
      painter: _QrKindGlyphPainter(kind: kind, color: color),
    );
  }
}

class _QrKindGlyphPainter extends CustomPainter {
  const _QrKindGlyphPainter({required this.kind, required this.color});

  final _QrGlyphKind kind;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    switch (kind) {
      case _QrGlyphKind.qrBadge:
        final finder = s * 0.34;
        final inset = s * 0.08;
        final far = s - inset - finder;
        canvas.drawRect(Rect.fromLTWH(inset, inset, finder, finder), stroke);
        canvas.drawRect(Rect.fromLTWH(far, inset, finder, finder), stroke);
        canvas.drawRect(Rect.fromLTWH(inset, far, finder, finder), stroke);
        final fill = Paint()
          ..color = color
          ..style = PaintingStyle.fill;
        final dot = s * 0.14;
        canvas.drawRect(Rect.fromLTWH(far, far, dot, dot), fill);
        canvas.drawRect(
          Rect.fromLTWH(far + finder - dot, far + finder - dot, dot, dot),
          fill,
        );
      case _QrGlyphKind.externalLink:
        final inset = s * 0.14;
        final boxRight = s * 0.72;
        final boxTop = s * 0.28;
        final boxBottom = s - inset;
        final boxPath = Path()
          ..moveTo(s * 0.46, boxTop)
          ..lineTo(inset, boxTop)
          ..lineTo(inset, boxBottom)
          ..lineTo(boxRight, boxBottom)
          ..lineTo(boxRight, s * 0.54);
        canvas.drawPath(boxPath, stroke);
        canvas.drawLine(
          Offset(s * 0.46, s * 0.54),
          Offset(s - inset, inset),
          stroke,
        );
        final arrowPath = Path()
          ..moveTo(s * 0.62, inset)
          ..lineTo(s - inset, inset)
          ..lineTo(s - inset, s * 0.38);
        canvas.drawPath(arrowPath, stroke);
    }
  }

  @override
  bool shouldRepaint(covariant _QrKindGlyphPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}
