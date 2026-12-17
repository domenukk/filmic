import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_aspect_frame_vector_icon.dart';
import '../../core/widgets/filmic_brass_tally.dart';

/// Canonical rangefinder aspect presets surfaced in
/// [RangefinderAspectPickerStrip] (`Full`, `3:2`, `1:1`, `4:5`, `16:9`, `65:24`).
const List<FramingAspectRatio> kRangefinderAspectPresets = <FramingAspectRatio>[
  FramingAspectRatio.openGate,
  FramingAspectRatio.ratio3x2,
  FramingAspectRatio.ratio1x1,
  FramingAspectRatio.ratio4x5,
  FramingAspectRatio.ratio16x9,
  FramingAspectRatio.ratio65x24,
];

/// Custom `<svg viewBox="0 0 24 24">` rangefinder aspect-gate vector icon:
/// renders the outer native sensor frame and an inner optical crop gate
/// proportioned to [aspect] (monochrome when `Full`, warm brass when cropped).
class RangefinderAspectGateVectorIcon extends StatelessWidget {
  const RangefinderAspectGateVectorIcon({
    super.key,
    required this.aspect,
    this.size = LayoutConstants.settingsIconSize,
    this.color,
    this.accentColor = FilmicColors.brassDialAccent,
  });

  final FramingAspectRatio aspect;
  final double size;
  final Color? color;
  final Color accentColor;

  @override
  Widget build(BuildContext context) {
    final isCropped = aspect != FramingAspectRatio.openGate;
    final effectiveColor = color ??
        (isCropped
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary);
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _RangefinderAspectGatePainter(
          aspect: aspect,
          color: effectiveColor,
          accentColor: accentColor,
        ),
      ),
    );
  }
}

class _RangefinderAspectGatePainter extends CustomPainter {
  const _RangefinderAspectGatePainter({
    required this.aspect,
    required this.color,
    required this.accentColor,
  });

  static const double _outerLeftFrac = 0.14;
  static const double _outerTopFrac = 0.18;
  static const double _outerWidthFrac = 0.72;
  static const double _outerHeightFrac = 0.64;
  static const double _cornerRadiusFrac = 0.07;
  static const double _outerCroppedAlpha = 0.42;
  static const double _innerFillAlpha = 0.20;
  static const double _openGateBracketInsetFrac = 0.11;
  static const double _openGateBracketArmFrac = 0.14;
  static const double _strokeWidth = LayoutConstants.vectorIconStrokeWidth;
  static const double _fineStrokeWidth = 1.15;
  static const double _defaultSensorGateRatio = 4.0 / 3.0;

  final FramingAspectRatio aspect;
  final Color color;
  final Color accentColor;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final w = size.width;
    final h = size.height;
    final outerRect = Rect.fromLTWH(
      w * _outerLeftFrac,
      h * _outerTopFrac,
      w * _outerWidthFrac,
      h * _outerHeightFrac,
    );
    final outerRadius = Radius.circular(w * _cornerRadiusFrac);
    final isCropped = aspect != FramingAspectRatio.openGate;

    canvas.drawRRect(
      RRect.fromRectAndRadius(outerRect, outerRadius),
      Paint()
        ..color =
            isCropped ? color.withValues(alpha: _outerCroppedAlpha) : color
        ..style = PaintingStyle.stroke
        ..strokeWidth = isCropped ? _fineStrokeWidth : _strokeWidth,
    );

    if (!isCropped) {
      final inset = w * _openGateBracketInsetFrac;
      final arm = w * _openGateBracketArmFrac;
      final inner = outerRect.deflate(inset);
      final bracketPaint = Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = _fineStrokeWidth
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round;
      for (final (corner, dir) in <(Offset, Offset)>[
        (inner.topLeft, const Offset(1.0, 1.0)),
        (inner.topRight, const Offset(-1.0, 1.0)),
        (inner.bottomLeft, const Offset(1.0, -1.0)),
        (inner.bottomRight, const Offset(-1.0, -1.0)),
      ]) {
        canvas.drawLine(
          corner,
          corner + Offset(dir.dx * arm, 0.0),
          bracketPaint,
        );
        canvas.drawLine(
          corner,
          corner + Offset(0.0, dir.dy * arm),
          bracketPaint,
        );
      }
      return;
    }

    final rawRatio = aspect.targetAspect > 0.0
        ? aspect.targetAspect
        : _defaultSensorGateRatio;
    final normalizedLandscapeRatio = rawRatio < 1.0 ? 1.0 / rawRatio : rawRatio;
    final outerRatio = outerRect.width / outerRect.height;
    final innerW = normalizedLandscapeRatio >= outerRatio
        ? outerRect.width
        : outerRect.height * normalizedLandscapeRatio;
    final innerH = normalizedLandscapeRatio >= outerRatio
        ? outerRect.width / normalizedLandscapeRatio
        : outerRect.height;
    final innerRect = RRect.fromRectAndRadius(
      Rect.fromCenter(
        center: outerRect.center,
        width: innerW,
        height: innerH,
      ),
      Radius.circular(w * (_cornerRadiusFrac * 0.7)),
    );
    canvas.drawRRect(
      innerRect,
      Paint()
        ..color = accentColor.withValues(alpha: _innerFillAlpha)
        ..style = PaintingStyle.fill,
    );
    canvas.drawRRect(
      innerRect,
      Paint()
        ..color = accentColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = _strokeWidth,
    );
  }

  @override
  bool shouldRepaint(covariant _RangefinderAspectGatePainter oldDelegate) =>
      oldDelegate.aspect != aspect ||
      oldDelegate.color != color ||
      oldDelegate.accentColor != accentColor;
}

/// Top-bar Rangefinder Aspect Selector trigger button (`top_aspect_selector_button`).
class RangefinderAspectSelectorButton extends StatelessWidget {
  const RangefinderAspectSelectorButton({
    super.key = FilmicViewfinderKeys.topAspectSelectorButton,
    required this.activeAspect,
    required this.isPickerOpen,
    required this.counterRotationTurns,
    required this.onTap,
    this.onLongPressReset,
  });

  final FramingAspectRatio activeAspect;
  final bool isPickerOpen;
  final double counterRotationTurns;
  final VoidCallback onTap;
  final VoidCallback? onLongPressReset;

  @override
  Widget build(BuildContext context) {
    final isCropped = activeAspect != FramingAspectRatio.openGate;
    final statusLabel = isCropped
        ? activeAspect.shortLabel
        : StringConstants.aspectFullSensorShortLabel;
    final tooltipText =
        '${StringConstants.aspectSelectorTooltipPrefix}$statusLabel'
        '${isCropped ? StringConstants.aspectSelectorResetHint : ''}';

    final rotatedIcon = AnimatedRotation(
      turns: counterRotationTurns,
      duration: const Duration(
        milliseconds: LayoutConstants.counterRotationDurationMs,
      ),
      child: RangefinderAspectGateVectorIcon(
        aspect: activeAspect,
        size: LayoutConstants.settingsIconSize,
        color: isPickerOpen ? FilmicColors.brassDialAccent : null,
      ),
    );

    return Semantics(
      button: true,
      toggled: isCropped || isPickerOpen,
      label: tooltipText,
      child: Tooltip(
        message: tooltipText,
        excludeFromSemantics: true,
        preferBelow: false,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: InkWell(
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          onLongPress: isCropped ? onLongPressReset : null,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              heightFactor: LayoutConstants.unscaledCropFactor,
              // Plain trigger (no circle / pill): a cropped gate shows its
              // ratio in brass next to the icon.
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  rotatedIcon,
                  if (isCropped) ...<Widget>[
                    const SizedBox(
                      width: LayoutConstants.telemetryHeaderPillIconSpacing,
                    ),
                    Text(
                      activeAspect.shortLabel,
                      maxLines: 1,
                      softWrap: false,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        fontSize: LayoutConstants.telemetryHeaderPillFontSize,
                        color: FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w700,
                        letterSpacing: LayoutConstants.titleLetterSpacing,
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Aspect-ratio choices (`top_aspect_picker_strip`): one evenly spaced row of
/// `Full`, `3:2`, `1:1`, `4:5`, `16:9`, `65:24` using the shared brass-tally
/// selection mark — no pills or capsules.
class RangefinderAspectPickerStrip extends StatelessWidget {
  const RangefinderAspectPickerStrip({
    super.key = FilmicViewfinderKeys.topAspectPickerStrip,
    required this.activeAspect,
    required this.onSelectAspect,
  });

  final FramingAspectRatio activeAspect;
  final ValueChanged<FramingAspectRatio> onSelectAspect;

  static String _labelFor(FramingAspectRatio ratio) =>
      ratio == FramingAspectRatio.openGate
          ? StringConstants.aspectFullSensorShortLabel
          : ratio.shortLabel;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      container: true,
      label: StringConstants.aspectPickerSemanticsLabel,
      child: SizedBox(
        height: LayoutConstants.topAssistRowHeight,
        child: Row(
          children: <Widget>[
            for (final preset in kRangefinderAspectPresets)
              Expanded(child: _buildOption(preset)),
          ],
        ),
      ),
    );
  }

  Widget _buildOption(FramingAspectRatio preset) {
    final isSelected = preset == activeAspect;
    final label = _labelFor(preset);
    final glyphColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    return Semantics(
      button: true,
      selected: isSelected,
      label: '${StringConstants.aspectSelectorTooltipPrefix}$label',
      excludeSemantics: true,
      child: InkWell(
        key: FilmicViewfinderKeys.topAspectOption(preset.name),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: () => onSelectAspect(preset),
        child: Center(
          child: FilmicTallyChoice(
            isSelected: isSelected,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                AspectFrameVectorIcon.forAspect(
                  preset,
                  color: glyphColor,
                ),
                const SizedBox(height: LayoutConstants.space2),
                FilmicTallyChoice.text(label, isSelected: isSelected),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
