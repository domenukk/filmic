import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../rust/recipe.dart' show FilmRecipe;
import '../../rust/scopes.dart' show SyntheticScenePreset;
import '../../services/display_posture_service.dart';
import '../../services/haptic_service.dart';
import '../constants/layout_constants.dart';
import '../constants/s92_ui_simplification_constants.dart';
import '../theme/filmic_colors.dart';
import '../theme/filmic_theme.dart';
import 'filmic_concept_preview_renderer.dart';
import 'filmic_edge_fade_mask.dart';
import 'filmic_frosted_overlay_surface.dart';
import 'filmic_spectral_and_lut_vector_icons.dart';
import 'filmic_svg_path_specs.dart';

part 'filmic_concept_guide_sheet.dart';

const double _rowIconSize = 14.0;
const double _chevronSize = 13.0;
const double _infoIconSize = 13.5;
const double _rowHeight = LayoutConstants.minTouchTargetSize;
const double _trailingSlotWidth = LayoutConstants.minTouchTargetSize;
const double _infoTouchWidth = LayoutConstants.minTouchTargetSize;
const double _trailingEdgeCompOffset = 10.0;
const double _checkTallyWidth = 14.0;
const double _checkInactiveBarWidth = 12.0;
const double _checkBarThickness = 2.0;
const double _checkInactiveAlpha = 0.22;

/// Public trailing slot geometry so layout tests can assert exact axis parity
/// between [FilmicInlineCheckToggleRow] checkmarks and [FilmicAdvancedDisclosure] chevrons.
const double kFilmicDisclosureTrailingSlotWidth = _trailingSlotWidth;
const double kFilmicDisclosureTrailingEdgeInset =
    LayoutConstants.space12 - _trailingEdgeCompOffset;

const double _quarterTurn = 0.25;
const double _summaryMaxWidthFraction = 0.42;
const double _sheetMaxWidth = 440.0;
const Duration _disclosureAnimDuration = Duration(milliseconds: 180);

/// Borderless rangefinder index tally for inline toggles and modal option rows:
/// lights up as a crisp warm-brass machined bar when engaged and recedes to a
/// quiet engraved hairline slot when off (zero rounded-square form-checkbox box).
class FilmicCheckWell extends StatelessWidget {
  const FilmicCheckWell({super.key, required this.isChecked});

  final bool isChecked;

  @override
  Widget build(BuildContext context) {
    return AnimatedContainer(
      duration: _disclosureAnimDuration,
      curve: Curves.easeOutCubic,
      width: isChecked ? _checkTallyWidth : _checkInactiveBarWidth,
      height: _checkBarThickness,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(_checkBarThickness),
        color: isChecked
            ? FilmicColors.brassDialAccent
            : FilmicColors.engravingMuted.withValues(
                alpha: _checkInactiveAlpha,
              ),
      ),
    );
  }
}

/// Single-line borderless boolean toggle row replacing two-line `HEADER` +
/// `Off / On` chip blocks with a leading hairline SVG glyph, crisp label,
/// optional trailing action widget (e.g. eyedropper SVG), and a monochrome /
/// warm-brass SVG checkmark.
class FilmicInlineCheckToggleRow extends StatelessWidget {
  const FilmicInlineCheckToggleRow({
    super.key,
    required this.label,
    required this.svgPathData,
    required this.isChecked,
    required this.onChanged,
    this.toggleKey,
    this.trailingAction,
    this.infoButton,
    this.semanticsLabel,
  });

  final String label;
  final String svgPathData;
  final bool isChecked;
  final ValueChanged<bool> onChanged;
  final Key? toggleKey;
  final Widget? trailingAction;
  final Widget? infoButton;
  final String? semanticsLabel;

  @override
  Widget build(BuildContext context) {
    final activeColor = isChecked
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    void handleToggle() {
      unawaited(FilmicHapticService.instance.triggerDetent());
      onChanged(!isChecked);
    }

    return Padding(
      padding: const EdgeInsets.only(
        left: LayoutConstants.space12,
        right: LayoutConstants.space12 - _trailingEdgeCompOffset,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Semantics(
              toggled: isChecked,
              button: true,
              excludeSemantics: true,
              onTap: handleToggle,
              label: semanticsLabel ?? label,
              child: InkWell(
                key: toggleKey,
                canRequestFocus: false,
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: handleToggle,
                child: ColoredBox(
                  color: Colors.transparent,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: _rowHeight),
                    child: Row(
                      children: <Widget>[
                        FilmicHairlineSvgGlyph(
                          svgPathData: svgPathData,
                          size: _rowIconSize,
                          color: activeColor,
                        ),
                        const SizedBox(width: LayoutConstants.space8),
                        Flexible(
                          child: Text(
                            label,
                            maxLines: 1,
                            softWrap: false,
                            overflow: TextOverflow.ellipsis,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: isChecked
                                  ? FilmicColors.silverHalidePrimary
                                  : FilmicColors.seleniumSecondary,
                              fontWeight: isChecked
                                  ? FontWeight.w600
                                  : FontWeight.w500,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
          ?infoButton,
          ?trailingAction,
          ExcludeSemantics(
            child: InkWell(
              canRequestFocus: false,
              customBorder: const CircleBorder(),
              onTap: handleToggle,
              child: SizedBox(
                width: _trailingSlotWidth,
                height: _rowHeight,
                child: Center(child: FilmicCheckWell(isChecked: isChecked)),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Borderless local per-section collapsible disclosure for niche / technical
/// controls (no global "expert mode"). Defaults to collapsed and surfaces a
/// quiet warm-brass dot + short summary only when a contained control differs
/// from its sane default.
class FilmicAdvancedDisclosure extends StatefulWidget {
  const FilmicAdvancedDisclosure({
    super.key,
    required this.headerKey,
    required this.title,
    required this.svgPathData,
    required this.child,
    this.summary,
    this.hasNonDefaultValue = false,
    this.initiallyExpanded = false,
    this.infoButton,
  });

  final Key headerKey;
  final String title;
  final String svgPathData;
  final Widget child;
  final String? summary;
  final bool hasNonDefaultValue;
  final bool initiallyExpanded;
  final Widget? infoButton;

  @override
  State<FilmicAdvancedDisclosure> createState() =>
      _FilmicAdvancedDisclosureState();
}

class _FilmicAdvancedDisclosureState extends State<FilmicAdvancedDisclosure> {
  late bool _expanded = widget.initiallyExpanded;

  @override
  void didUpdateWidget(covariant FilmicAdvancedDisclosure oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.initiallyExpanded &&
        widget.initiallyExpanded &&
        !_expanded) {
      _expanded = true;
    }
  }

  void _toggle() {
    unawaited(FilmicHapticService.instance.triggerDetent());
    setState(() => _expanded = !_expanded);
  }

  Widget _buildTrailingChevronSlot(bool active) {
    return SizedBox(
      width: _trailingSlotWidth,
      height: _rowHeight,
      child: Center(
        child: AnimatedRotation(
          duration: _disclosureAnimDuration,
          turns: _expanded ? _quarterTurn : 0.0,
          child: FilmicHairlineSvgGlyph(
            svgPathData: FilmicSpectralAndLutSvgPaths.chevronRightPath,
            size: _chevronSize,
            color: active
                ? FilmicColors.brassDialAccent
                : FilmicColors.engravingMuted,
          ),
        ),
      ),
    );
  }

  Widget _buildSummaryText(String summaryText, {required bool active}) {
    return Text(
      summaryText,
      maxLines: 1,
      softWrap: false,
      overflow: TextOverflow.ellipsis,
      textAlign: TextAlign.end,
      style: FilmicTheme.microEngravedStyle.copyWith(
        color: active
            ? FilmicColors.brassDialAccent
            : FilmicColors.engravingMuted,
        fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final active = widget.hasNonDefaultValue;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.only(
            left: LayoutConstants.space12,
            right: LayoutConstants.space12 - _trailingEdgeCompOffset,
          ),
          child: widget.infoButton == null
              ? Row(
                  children: <Widget>[
                    Expanded(
                      child: Semantics(
                        button: true,
                        expanded: _expanded,
                        excludeSemantics: true,
                        onTap: _toggle,
                        label: widget.title,
                        value: widget.summary,
                        child: InkWell(
                          key: widget.headerKey,
                          canRequestFocus: false,
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.radiusPill,
                          ),
                          onTap: _toggle,
                          child: ColoredBox(
                            color: Colors.transparent,
                            child: ConstrainedBox(
                              constraints: const BoxConstraints(
                                minHeight: _rowHeight,
                              ),
                              child: Row(
                                children: <Widget>[
                                  FilmicHairlineSvgGlyph(
                                    svgPathData: widget.svgPathData,
                                    size: _rowIconSize,
                                    color: active || _expanded
                                        ? FilmicColors.brassDialAccent
                                        : FilmicColors.seleniumSecondary,
                                  ),
                                  const SizedBox(width: LayoutConstants.space8),
                                  Expanded(
                                    child: LayoutBuilder(
                                      builder: (context, constraints) => Row(
                                        children: <Widget>[
                                          Expanded(
                                            child: Text(
                                              widget.title,
                                              maxLines: 1,
                                              softWrap: false,
                                              overflow: TextOverflow.ellipsis,
                                              style: FilmicTheme
                                                  .captionMonoStyle
                                                  .copyWith(
                                                    color: active || _expanded
                                                        ? FilmicColors
                                                              .silverHalidePrimary
                                                        : FilmicColors
                                                              .seleniumSecondary,
                                                    fontWeight:
                                                        active || _expanded
                                                        ? FontWeight.w600
                                                        : FontWeight.w500,
                                                  ),
                                            ),
                                          ),
                                          if (widget.summary
                                              case final String summaryText
                                              when summaryText
                                                  .isNotEmpty) ...<Widget>[
                                            const SizedBox(
                                              width: LayoutConstants.space6,
                                            ),
                                            ConstrainedBox(
                                              constraints: BoxConstraints(
                                                maxWidth:
                                                    constraints.maxWidth *
                                                    _summaryMaxWidthFraction,
                                              ),
                                              child: _buildSummaryText(
                                                summaryText,
                                                active: active,
                                              ),
                                            ),
                                          ],
                                        ],
                                      ),
                                    ),
                                  ),
                                  _buildTrailingChevronSlot(active),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ],
                )
              : Row(
                  children: <Widget>[
                    Expanded(
                      child: LayoutBuilder(
                        builder: (context, constraints) {
                          final summaryText = widget.summary;
                          final hasSummary =
                              summaryText != null && summaryText.isNotEmpty;
                          return Row(
                            children: <Widget>[
                              Expanded(
                                child: Stack(
                                  alignment: Alignment.centerLeft,
                                  children: <Widget>[
                                    Positioned.fill(
                                      child: ExcludeSemantics(
                                        child: InkWell(
                                          canRequestFocus: false,
                                          borderRadius: BorderRadius.circular(
                                            LayoutConstants.radiusPill,
                                          ),
                                          onTap: _toggle,
                                        ),
                                      ),
                                    ),
                                    Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: <Widget>[
                                        Flexible(
                                          child: Semantics(
                                            button: true,
                                            expanded: _expanded,
                                            excludeSemantics: true,
                                            onTap: _toggle,
                                            label: widget.title,
                                            value: widget.summary,
                                            child: InkWell(
                                              key: widget.headerKey,
                                              canRequestFocus: false,
                                              borderRadius:
                                                  BorderRadius.circular(
                                                    LayoutConstants.radiusPill,
                                                  ),
                                              onTap: _toggle,
                                              child: ColoredBox(
                                                color: Colors.transparent,
                                                child: ConstrainedBox(
                                                  constraints:
                                                      const BoxConstraints(
                                                        minHeight: _rowHeight,
                                                      ),
                                                  child: Row(
                                                    mainAxisSize:
                                                        MainAxisSize.min,
                                                    children: <Widget>[
                                                      FilmicHairlineSvgGlyph(
                                                        svgPathData:
                                                            widget.svgPathData,
                                                        size: _rowIconSize,
                                                        color:
                                                            active || _expanded
                                                            ? FilmicColors
                                                                  .brassDialAccent
                                                            : FilmicColors
                                                                  .seleniumSecondary,
                                                      ),
                                                      const SizedBox(
                                                        width: LayoutConstants
                                                            .space8,
                                                      ),
                                                      Flexible(
                                                        child: Text(
                                                          widget.title,
                                                          maxLines: 1,
                                                          softWrap: false,
                                                          overflow: TextOverflow
                                                              .ellipsis,
                                                          style: FilmicTheme
                                                              .captionMonoStyle
                                                              .copyWith(
                                                                color:
                                                                    active ||
                                                                        _expanded
                                                                    ? FilmicColors
                                                                          .silverHalidePrimary
                                                                    : FilmicColors
                                                                          .seleniumSecondary,
                                                                fontWeight:
                                                                    active ||
                                                                        _expanded
                                                                    ? FontWeight
                                                                          .w600
                                                                    : FontWeight
                                                                          .w500,
                                                              ),
                                                        ),
                                                      ),
                                                    ],
                                                  ),
                                                ),
                                              ),
                                            ),
                                          ),
                                        ),
                                        widget.infoButton!,
                                      ],
                                    ),
                                  ],
                                ),
                              ),
                              if (hasSummary) ...<Widget>[
                                const SizedBox(width: LayoutConstants.space6),
                                ConstrainedBox(
                                  constraints: BoxConstraints(
                                    maxWidth:
                                        constraints.maxWidth *
                                        _summaryMaxWidthFraction,
                                  ),
                                  child: ExcludeSemantics(
                                    child: InkWell(
                                      canRequestFocus: false,
                                      borderRadius: BorderRadius.circular(
                                        LayoutConstants.radiusPill,
                                      ),
                                      onTap: _toggle,
                                      child: ConstrainedBox(
                                        constraints: const BoxConstraints(
                                          minHeight: _rowHeight,
                                        ),
                                        child: Row(
                                          mainAxisSize: MainAxisSize.min,
                                          children: <Widget>[
                                            Flexible(
                                              child: _buildSummaryText(
                                                summaryText,
                                                active: active,
                                              ),
                                            ),
                                          ],
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ],
                            ],
                          );
                        },
                      ),
                    ),
                    ExcludeSemantics(
                      child: InkWell(
                        canRequestFocus: false,
                        customBorder: const CircleBorder(),
                        onTap: _toggle,
                        child: _buildTrailingChevronSlot(active),
                      ),
                    ),
                  ],
                ),
        ),
        if (_expanded)
          Padding(
            padding: const EdgeInsets.only(bottom: LayoutConstants.space4),
            child: widget.child,
          ),
      ],
    );
  }
}

/// Monochrome `44×44dp` `(?)` hairline SVG icon button opening a visual concept
/// guide modal sheet.
class FilmicConceptInfoButton extends StatelessWidget {
  const FilmicConceptInfoButton({
    super.key,
    required this.buttonKey,
    required this.topicLabel,
    required this.onPressed,
  });

  final Key buttonKey;
  final String topicLabel;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final tooltip = '$topicLabel${S92UiPolishStrings.guideTooltipSuffix}';
    return Semantics(
      button: true,
      label: tooltip,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          customBorder: const CircleBorder(),
          onTap: () {
            unawaited(FilmicHapticService.instance.triggerDetent());
            onPressed();
          },
          child: const SizedBox(
            width: _infoTouchWidth,
            height: _rowHeight,
            child: Center(
              child: FilmicHairlineSvgGlyph(
                svgPathData: FilmicSpectralAndLutSvgPaths.infoQuestionPath,
                size: _infoIconSize,
                color: FilmicColors.engravingMuted,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Strongly-typed entry for [showFilmicConceptGuideSheet] pairing a mini SVG
/// response diagram (and optional real Rust-graded photo/sample preview via
/// [previewRecipe]) with a concise single-line label.
@immutable
class FilmicConceptGuideItem<T> {
  const FilmicConceptGuideItem({
    required this.value,
    required this.id,
    required this.title,
    required this.description,
    required this.diagramSvgPath,
    this.previewRecipe,
    this.isDefault = false,
    this.showAxes = true,
  });

  final T value;
  final String id;
  final String title;
  final String description;
  final String diagramSvgPath;
  final FilmRecipe? previewRecipe;
  final bool isDefault;
  final bool showAxes;
}

/// Shows a clean, borderless modal sheet explaining technical choices with
/// live Rust-graded photo/example thumbnails (plus SVG curve diagrams) and
/// direct tap-to-select.
Future<void> showFilmicConceptGuideSheet<T>({
  required BuildContext context,
  required String title,
  required String subtitle,
  required List<FilmicConceptGuideItem<T>> items,
  required T activeValue,
  required ValueChanged<T> onSelect,
  FilmicConceptPreviewSource? previewSource,
  SyntheticScenePreset? fallbackPreviewScene,
}) {
  final callerHasHorizontalHinge = hasHorizontalFoldHinge(context);
  return showModalBottomSheet<void>(
    context: context,
    // On a vertical (Book) fold, open over the controls pane the guide was
    // launched from so the photo preview on the other pane stays visible.
    anchorPoint: callerHasHorizontalHinge ? null : _globalCenterOf(context),
    backgroundColor: Colors.transparent,
    isScrollControlled: true,
    useSafeArea: true,
    builder: (sheetCtx) {
      final hasHorizontalHinge =
          callerHasHorizontalHinge || hasHorizontalFoldHinge(sheetCtx);
      final topClearance = hasHorizontalHinge
          ? LayoutConstants.topTelemetryPlateHeight + LayoutConstants.space8
          : 0.0;
      final bottomInset = hasHorizontalHinge
          ? 0.0
          : MediaQuery.paddingOf(sheetCtx).bottom;
      return Padding(
        padding: EdgeInsets.only(top: topClearance),
        child: Center(
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: _sheetMaxWidth),
            child: FilmicFrostedOverlaySurface(
              borderRadius: hasHorizontalHinge
                  ? BorderRadius.circular(
                      LayoutConstants.frostedOverlayCardRadius,
                    )
                  : const BorderRadius.vertical(
                      top: Radius.circular(
                        LayoutConstants.frostedOverlayCardRadius,
                      ),
                    ),
              padding: EdgeInsets.fromLTRB(
                LayoutConstants.space16,
                LayoutConstants.space10,
                LayoutConstants.space16,
                LayoutConstants.space12 + bottomInset,
              ),
              child: _ConceptGuideSheetContent<T>(
                title: title,
                subtitle: subtitle,
                items: items,
                activeValue: activeValue,
                previewSource: previewSource,
                fallbackPreviewScene: fallbackPreviewScene,
                onClose: () => Navigator.of(sheetCtx).pop(),
                onSelect: (value) {
                  onSelect(value);
                  Navigator.of(sheetCtx).pop();
                },
              ),
            ),
          ),
        ),
      );
    },
  );
}
