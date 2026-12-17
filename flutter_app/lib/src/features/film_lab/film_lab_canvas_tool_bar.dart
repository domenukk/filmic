import 'package:flutter/material.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../services/filmic_bridge_grading_tools.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'optics_perspective_and_format_widgets.dart'
    show HorizonDrawLineVectorIcon;

/// Removes the currently selected spot-heal stroke from [recipe] and clears the
/// active spot selection index on [toolNotifier].
void deleteSelectedSpotHeal({
  required FilmRecipe recipe,
  required ValueNotifier<FilmLabCanvasToolState> toolNotifier,
  required ValueChanged<FilmRecipe> onUpdateRecipe,
}) {
  final idx = toolNotifier.value.selectedSpotIndex;
  final strokes = List<SpotHealStroke>.of(recipe.spotHeals);
  if (idx == null || idx < 0 || idx >= strokes.length) {
    return;
  }
  strokes.removeAt(idx);
  onUpdateRecipe(recipe.copyWith(spotHeals: strokes));
  toolNotifier.value = toolNotifier.value.copyWith(
    clearSelectedSpotIndex: true,
  );
}

/// Bottom-anchored floating frosted control pill for active direct-on-canvas
/// Film Lab tools (`WB Eyedropper`, `Color Slice`, `Spot Heal`, `Magic Mask`,
/// `Linear Gradient`, `Radial Gradient`, and `Horizon Draw Line`).
class FilmLabCanvasToolBar extends StatelessWidget {
  const FilmLabCanvasToolBar({
    super.key,
    required this.toolState,
    required this.recipe,
    required this.toolNotifier,
    required this.onUpdateRecipe,
  });

  static const double _toolIconSize = LayoutConstants.inlineIconSize;
  static const double _polarityGlyphSize = 11.0;
  static const double _barButtonMinHeight = LayoutConstants.minTouchTargetSize;
  static const double _polarityMinWidth = 40.0;
  static const int _promptMaxLines = 2;
  static const int _horizonPreviewDecimals = 1;
  static const String _emptyPrompt = '';
  static const String _positiveSign = '+';
  static const String _asciiIncludePrefix = '+ ';
  static const String _minusSubtractPrefix = '− ';
  static const String _degreeSuffix = '°';

  final FilmLabCanvasToolState toolState;
  final FilmRecipe recipe;
  final ValueNotifier<FilmLabCanvasToolState> toolNotifier;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  String _resolvePrompt() {
    final previewDelta = toolState.horizonPreviewDeltaDeg;
    return switch (toolState.mode) {
      FilmLabCanvasToolMode.none => _emptyPrompt,
      FilmLabCanvasToolMode.wbEyedropper => GradingToolsStrings.bannerWbPrompt,
      FilmLabCanvasToolMode.colorSlicePicker =>
        GradingToolsStrings.bannerColorSlicePrompt,
      FilmLabCanvasToolMode.spotHeal =>
        GradingToolsStrings.bannerSpotHealPrompt,
      FilmLabCanvasToolMode.magicMaskSeed =>
        GradingToolsStrings.bannerMagicMaskPrompt,
      FilmLabCanvasToolMode.linearGradient =>
        GradingToolsStrings.bannerLinearMaskPrompt,
      FilmLabCanvasToolMode.radialGradient =>
        GradingToolsStrings.bannerRadialMaskPrompt,
      FilmLabCanvasToolMode.horizonLine => previewDelta != null
          ? '${previewDelta >= 0.0 ? _positiveSign : _emptyPrompt}'
              '${previewDelta.toStringAsFixed(_horizonPreviewDecimals)}'
              '$_degreeSuffix'
          : GradingToolsStrings.bannerHorizonLinePrompt,
    };
  }

  Widget _buildLeadingToolIcon(FilmLabCanvasToolMode mode) {
    return switch (mode) {
      FilmLabCanvasToolMode.spotHeal => const SpotHealVectorIcon(
          size: _toolIconSize,
          color: FilmicColors.brassDialAccent,
        ),
      FilmLabCanvasToolMode.magicMaskSeed => const LocalMaskKindVectorIcon(
          kind: LocalMaskKind.magicSelect,
          size: _toolIconSize,
          color: FilmicColors.brassDialAccent,
        ),
      FilmLabCanvasToolMode.linearGradient => const LocalMaskKindVectorIcon(
          kind: LocalMaskKind.linearGradient,
          size: _toolIconSize,
          color: FilmicColors.brassDialAccent,
        ),
      FilmLabCanvasToolMode.radialGradient => const LocalMaskKindVectorIcon(
          kind: LocalMaskKind.radialGradient,
          size: _toolIconSize,
          color: FilmicColors.brassDialAccent,
        ),
      FilmLabCanvasToolMode.horizonLine => const HorizonDrawLineVectorIcon(
          size: _toolIconSize,
          color: FilmicColors.brassDialAccent,
        ),
      FilmLabCanvasToolMode.none ||
      FilmLabCanvasToolMode.wbEyedropper ||
      FilmLabCanvasToolMode.colorSlicePicker =>
        const EyedropperVectorIcon(
          size: _toolIconSize,
          color: FilmicColors.brassDialAccent,
        ),
    };
  }

  static String _stripLeadingPolarityPrefix(String label) {
    if (label.startsWith(_asciiIncludePrefix)) {
      return label.substring(_asciiIncludePrefix.length);
    }
    if (label.startsWith(_minusSubtractPrefix)) {
      return label.substring(_minusSubtractPrefix.length);
    }
    return label;
  }

  Widget _buildPolarityToggle({
    required Key buttonKey,
    required String label,
    required bool isPositive,
    required bool isSelected,
    required Color activeColor,
    required VoidCallback onTap,
  }) {
    final fg = isSelected ? activeColor : FilmicColors.seleniumSecondary;
    final shortText = _stripLeadingPolarityPrefix(label);
    return Semantics(
      button: true,
      selected: isSelected,
      label: label,
      excludeSemantics: true,
      child: InkWell(
        key: buttonKey,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: _polarityMinWidth,
            minHeight: _barButtonMinHeight,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                CustomPaint(
                  size: const Size.square(_polarityGlyphSize),
                  painter: _PolarityStrokeGlyphPainter(
                    isPositive: isPositive,
                    color: fg,
                  ),
                ),
                const SizedBox(width: LayoutConstants.space4),
                Text(
                  shortText,
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: fg,
                    fontWeight: isSelected ? FontWeight.w700 : FontWeight.w500,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final errorMessage = toolState.errorMessage;
    final prompt = errorMessage ?? _resolvePrompt();
    final hasSelectedSpot = toolState.mode == FilmLabCanvasToolMode.spotHeal &&
        toolState.selectedSpotIndex != null &&
        toolState.selectedSpotIndex! < recipe.spotHeals.length;

    return FilmicFrostedOverlaySurface(
      key: GradingToolsKeys.canvasToolExitBar,
      borderRadius: BorderRadius.circular(
        LayoutConstants.frostedOverlayCompactRadius,
      ),
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space2,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          _buildLeadingToolIcon(toolState.mode),
          const SizedBox(width: LayoutConstants.space6),
          Flexible(
            child: Text(
              prompt,
              maxLines: _promptMaxLines,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: errorMessage == null
                    ? FilmicColors.silverHalidePrimary
                    : FilmicColors.safelightRedAccent,
                fontFeatures: const <FontFeature>[
                  FontFeature.tabularFigures(),
                ],
              ),
            ),
          ),
          if (toolState.mode ==
              FilmLabCanvasToolMode.magicMaskSeed) ...<Widget>[
            const SizedBox(width: LayoutConstants.space4),
            _buildPolarityToggle(
              buttonKey: GradingToolsKeys.magicSeedPolarityPositive,
              label: GradingToolsStrings.magicSeedIncludeLabel,
              isPositive: true,
              isSelected: toolState.magicSeedPositive,
              activeColor: FilmicColors.brassDialAccent,
              onTap: () => toolNotifier.value = toolState.copyWith(
                magicSeedPositive: true,
              ),
            ),
            const SizedBox(width: LayoutConstants.space2),
            _buildPolarityToggle(
              buttonKey: GradingToolsKeys.magicSeedPolarityNegative,
              label: GradingToolsStrings.magicSeedSubtractLabel,
              isPositive: false,
              isSelected: !toolState.magicSeedPositive,
              activeColor: FilmicColors.safelightRedAccent,
              onTap: () => toolNotifier.value = toolState.copyWith(
                magicSeedPositive: false,
              ),
            ),
          ],
          if (hasSelectedSpot) ...<Widget>[
            const SizedBox(width: LayoutConstants.space4),
            Semantics(
              button: true,
              label: FilmicFilmLabStrings.stocksDeletePresetLabel,
              excludeSemantics: true,
              child: Tooltip(
                message: FilmicFilmLabStrings.stocksDeletePresetLabel,
                excludeFromSemantics: true,
                child: InkWell(
                  canRequestFocus: false,
                  customBorder: const CircleBorder(),
                  onTap: () => deleteSelectedSpotHeal(
                    recipe: recipe,
                    toolNotifier: toolNotifier,
                    onUpdateRecipe: onUpdateRecipe,
                  ),
                  child: const SizedBox.square(
                    dimension: LayoutConstants.minTouchTargetSize,
                    child: Center(
                      child: HudAuxiliaryVectorIcon(
                        kind: HudAuxiliaryVectorKind.close,
                        size: LayoutConstants.inlineIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
          const SizedBox(width: LayoutConstants.space4),
          Semantics(
            button: true,
            label: GradingToolsStrings.bannerDoneLabel,
            excludeSemantics: true,
            child: InkWell(
              key: GradingToolsKeys.canvasToolDoneButton,
              canRequestFocus: false,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              onTap: () => toolNotifier.value = toolNotifier.value.copyWith(
                mode: FilmLabCanvasToolMode.none,
                clearSelectedSpotIndex: true,
                clearHorizonPreview: true,
                clearErrorMessage: true,
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minWidth: LayoutConstants.minTouchTargetSize,
                  minHeight: _barButtonMinHeight,
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space6,
                  ),
                  child: Center(
                    widthFactor: LayoutConstants.unscaledCropFactor,
                    child: Text(
                      GradingToolsStrings.bannerDoneLabel,
                      maxLines: 1,
                      softWrap: false,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _PolarityStrokeGlyphPainter extends CustomPainter {
  const _PolarityStrokeGlyphPainter({
    required this.isPositive,
    required this.color,
  });

  static const double _armInsetFraction = 0.16;

  final bool isPositive;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final inset = size.shortestSide * _armInsetFraction;
    final cy = size.height * LayoutConstants.verticalCenterRatio;
    final cx = size.width * LayoutConstants.verticalCenterRatio;
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(Offset(inset, cy), Offset(size.width - inset, cy), paint);
    if (isPositive) {
      canvas.drawLine(
        Offset(cx, inset),
        Offset(cx, size.height - inset),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _PolarityStrokeGlyphPainter oldDelegate) =>
      oldDelegate.isPositive != isPositive || oldDelegate.color != color;
}

/// Floating color-sampler swatch loupe shown above the user's touch point while
/// dragging `WB Eyedropper` or `Color Slice Picker` across the preview canvas.
class FilmLabCanvasSamplerLoupe extends StatelessWidget {
  const FilmLabCanvasSamplerLoupe({
    super.key,
    required this.mode,
    required this.sampledPreview,
  });

  static const double diameterDp = 56.0;
  static const double offsetYDp = 64.0;
  static const double horizontalEdgeMarginDp = 4.0;
  static const double _ringBorderWidthDp = 3.0;
  static const double _shadowAlpha = 0.65;
  static const double _shadowBlurRadiusDp = 10.0;
  static const double _centerDotSizeDp = 4.0;
  static const double _captionGapDp = 3.0;
  static const double _captionFontSizeDp = 10.0;
  static const int _opaqueAlphaByte = 255;
  static const String _kelvinSuffix = ' K';
  static const String _degreeSuffix = '°';
  static const String _emptyCaption = '';

  final FilmLabCanvasToolMode mode;
  final SampledPhotoColor? sampledPreview;

  @override
  Widget build(BuildContext context) {
    final sampled = sampledPreview;
    final swatch = sampled != null
        ? Color.fromARGB(
            _opaqueAlphaByte,
            sampled.srgbR,
            sampled.srgbG,
            sampled.srgbB,
          )
        : FilmicColors.silverHalidePrimary;
    final caption = sampled == null
        ? _emptyCaption
        : (mode == FilmLabCanvasToolMode.wbEyedropper
            ? '${sampled.suggestedTemperatureK.round()}$_kelvinSuffix'
            : '${sampled.oklchHDeg.round()}$_degreeSuffix');
    return IgnorePointer(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Container(
            width: diameterDp,
            height: diameterDp,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: swatch,
              border: Border.all(
                color: FilmicColors.silverHalidePrimary,
                width: _ringBorderWidthDp,
              ),
              boxShadow: <BoxShadow>[
                BoxShadow(
                  color: FilmicColors.obsidianChassis
                      .withValues(alpha: _shadowAlpha),
                  blurRadius: _shadowBlurRadiusDp,
                ),
              ],
            ),
            child: const Center(
              child: SizedBox(
                width: _centerDotSizeDp,
                height: _centerDotSizeDp,
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    color: FilmicColors.obsidianChassis,
                    shape: BoxShape.circle,
                  ),
                ),
              ),
            ),
          ),
          if (caption.isNotEmpty) ...<Widget>[
            const SizedBox(height: _captionGapDp),
            FilmicFrostedOverlaySurface(
              borderRadius: BorderRadius.circular(
                LayoutConstants.frostedOverlayCompactRadius,
              ),
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space2,
              ),
              child: Text(
                caption,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  fontSize: _captionFontSizeDp,
                  color: FilmicColors.silverHalidePrimary,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}
