import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';

/// Auto-exposure switch at the start of the dial tabs: reads `AUTO` in bright
/// silver while the camera meters and dims in manual exposure. It intentionally
/// omits a brass underline so only the actively selected dial parameter carries
/// the amber tally (never two underlines at once).
class DialAutoModeToggle extends StatelessWidget {
  const DialAutoModeToggle({
    super.key,
    required this.buttonKey,
    required this.isAuto,
    required this.semanticsLabel,
    required this.onTap,
    this.exposureControlMode = ExposureControlMode.auto,
    this.onLongPress,
  });

  final Key buttonKey;
  final bool isAuto;
  final ExposureControlMode exposureControlMode;
  final String semanticsLabel;
  final VoidCallback onTap;
  final VoidCallback? onLongPress;

  String get _displayLabel => switch (exposureControlMode) {
        ExposureControlMode.shutterPriority =>
          FilmicQrAndExposureStrings.exposureModeShutterPriorityCode,
        ExposureControlMode.isoPriority =>
          FilmicQrAndExposureStrings.exposureModeIsoPriorityCode,
        ExposureControlMode.auto ||
        ExposureControlMode.manual =>
          StringConstants.dialAutoModeLabel,
      };

  bool get _isPriorityMode =>
      exposureControlMode == ExposureControlMode.shutterPriority ||
      exposureControlMode == ExposureControlMode.isoPriority;

  @override
  Widget build(BuildContext context) {
    final textColor = _isPriorityMode
        ? FilmicColors.brassDialAccent
        : (isAuto
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary);
    return Semantics(
      button: true,
      toggled: isAuto,
      label: semanticsLabel,
      excludeSemantics: true,
      child: InkWell(
        key: buttonKey,
        onTap: onTap,
        onLongPress: onLongPress,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
            ),
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Text(
                    _displayLabel,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: textColor,
                      fontWeight: isAuto ? FontWeight.w700 : FontWeight.w500,
                      letterSpacing: LayoutConstants.chipLetterSpacing,
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  const FilmicBrassTally(isActive: false),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Selectable parameter tab cell in the horizontal manual dials strip.
///
/// Shutter, exposure, and temperature tabs omit redundant `SS`, `EV`, and `WB`
/// text prefixes beside their SVG icons (`[icon] 1/15`, `[icon] +0.3`,
/// `[icon] 5600K`) while keeping `ISO` and full [Semantics] labels so all six
/// tabs fit phone portrait screens without clipping `Tint`.
class DialSelectorCell extends StatelessWidget {
  const DialSelectorCell({
    super.key,
    required this.dial,
    required this.valueText,
    required this.isSelected,
    this.isBounded = false,
    this.hasManualOverride = false,
    this.limitTag,
    this.toggleModeCue,
    this.toggleSemanticsHint,
    required this.onTap,
  });

  final ManualDialParameter dial;
  final String valueText;
  final bool isSelected;
  final bool isBounded;
  final bool hasManualOverride;
  final String? limitTag;

  /// Optional concise secondary mode badge (e.g. `MF`/`AF` on focus or
  /// `K`/`AWB` on white balance) shown while selected to cue tap-again toggle.
  final String? toggleModeCue;

  /// Optional screen-reader hint describing the tap-again auto/manual toggle.
  final String? toggleSemanticsHint;
  final VoidCallback onTap;

  static const double _dialCellIconSize = 10.5;
  static const double _compactTabMinWidth = 36.0;
  static const double _modeCueAlpha = 0.68;

  Color get _foregroundTint {
    if (!isSelected) {
      return (hasManualOverride || isBounded)
          ? FilmicColors.silverHalidePrimary
          : FilmicColors.seleniumSecondary;
    }
    return (isBounded || hasManualOverride)
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;
  }

  String _stripRedundantUnitSuffix(String raw) {
    if (dial.unit.isEmpty) {
      return raw;
    }
    final unitSuffix = ' ${dial.unit}';
    return raw.endsWith(unitSuffix)
        ? raw.substring(0, raw.length - unitSuffix.length)
        : raw;
  }

  String get _tabLabel {
    return switch (dial) {
      ManualDialParameter.shutterSpeed => valueText,
      ManualDialParameter.isoSensitivity => '${dial.code} $valueText',
      ManualDialParameter.exposureComp => _stripRedundantUnitSuffix(valueText),
      ManualDialParameter.focusDistance => valueText,
      ManualDialParameter.whiteBalanceK => valueText,
      ManualDialParameter.whiteBalanceTint => '${dial.code} $valueText',
      ManualDialParameter.grainAmount ||
      ManualDialParameter.grainRoughness ||
      ManualDialParameter.halationAmount ||
      ManualDialParameter.contrast ||
      ManualDialParameter.saturation ||
      ManualDialParameter.vignetteAmount =>
        '${dial.code} $valueText',
    };
  }

  String get _semanticsLabel {
    final base = '${dial.label} $valueText';
    final limit = limitTag;
    final withLimit =
        (limit != null && limit.isNotEmpty) ? '$base $limit' : base;
    final hint = isSelected ? toggleSemanticsHint : null;
    if (hint != null && hint.isNotEmpty) {
      return '$withLimit${StringConstants.readoutSeparator}$hint';
    }
    return withLimit;
  }

  @override
  Widget build(BuildContext context) {
    final activeLimitTag = limitTag;
    final modeCue = isSelected ? toggleModeCue : null;
    final showBrassDot = hasManualOverride || (isBounded && !isSelected);
    return Semantics(
      button: true,
      selected: isSelected,
      label: _semanticsLabel,
      excludeSemantics: true,
      child: InkWell(
        key: FilmicViewfinderKeys.dialTab(dial.name),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: _compactTabMinWidth,
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Container(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
            ),
            alignment: Alignment.center,
            child: FilmicTallyChoice(
              isSelected: isSelected,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  DialParameterVectorIcon(
                    label: dial.label,
                    size: _dialCellIconSize,
                    color: _foregroundTint,
                  ),
                  const SizedBox(width: LayoutConstants.space2),
                  Text(
                    _tabLabel,
                    maxLines: 1,
                    softWrap: false,
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: _foregroundTint,
                      fontWeight:
                          isSelected ? FontWeight.w600 : FontWeight.w500,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                      letterSpacing: LayoutConstants.chipLetterSpacing,
                    ),
                  ),
                  if (modeCue != null && modeCue.isNotEmpty)
                    Text(
                      '${StringConstants.dialFocusToggleCueSeparator}$modeCue',
                      maxLines: 1,
                      softWrap: false,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.seleniumSecondary.withValues(
                          alpha: _modeCueAlpha,
                        ),
                        fontWeight: FontWeight.w500,
                        letterSpacing: LayoutConstants.chipLetterSpacing,
                      ),
                    ),
                  if (activeLimitTag != null &&
                      activeLimitTag.isNotEmpty) ...<Widget>[
                    const SizedBox(width: LayoutConstants.space2),
                    Text(
                      activeLimitTag,
                      maxLines: 1,
                      softWrap: false,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w600,
                        fontFeatures: const <FontFeature>[
                          FontFeature.tabularFigures(),
                        ],
                        letterSpacing: LayoutConstants.chipLetterSpacing,
                      ),
                    ),
                  ],
                  if (showBrassDot) ...<Widget>[
                    const SizedBox(width: LayoutConstants.space4),
                    Container(
                      key: FilmicViewfinderKeys.dialOverrideDot(dial.name),
                      width: LayoutConstants.space4,
                      height: LayoutConstants.space4,
                      decoration: const BoxDecoration(
                        color: FilmicColors.brassDialAccent,
                        shape: BoxShape.circle,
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

/// Optional secondary guardrail segment rendered inline inside
/// [DialGuardrailTallyRow] (e.g., `MIN` ISO alongside `MAX` ISO, or `MAX`
/// Shutter alongside `MIN` Shutter) within the same 44 dp horizontal rail.
final class DialGuardrailSecondarySection<U> {
  const DialGuardrailSecondarySection({
    required this.prefixLabel,
    required this.values,
    required this.selectedValue,
    required this.offValue,
    required this.labelBuilder,
    required this.keyBuilder,
    required this.onSelect,
  });

  final String prefixLabel;
  final List<U> values;
  final U selectedValue;
  final U offValue;
  final String Function(U value) labelBuilder;
  final Key Function(U value) keyBuilder;
  final ValueChanged<U> onSelect;
}

/// Compact borderless lock toggle (`Tv` or `ISO`) anchored at the leading edge
/// of [DialGuardrailTallyRow] to enter Shutter Priority or ISO Priority in 1 tap.
class DialExposurePriorityLockButton extends StatelessWidget {
  const DialExposurePriorityLockButton({
    super.key,
    required this.buttonKey,
    required this.label,
    required this.isLocked,
    required this.onTap,
  });

  static const double _tallyWidth = 10.0;

  final Key buttonKey;
  final String label;
  final bool isLocked;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      toggled: isLocked,
      label: label,
      excludeSemantics: true,
      child: InkWell(
        key: buttonKey,
        canRequestFocus: false,
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.dialGuardrailChipMinWidth,
            minHeight: LayoutConstants.dialGuardrailRowHeight,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  FilmicTallyChoice.text(
                    label,
                    isSelected: isLocked,
                    selectedColor: FilmicColors.brassDialAccent,
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(
                    isActive: isLocked,
                    width: _tallyWidth,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Borderless single-line Exposure Priority switcher (`AE · Tv · ISO · M`)
/// occupying the exact 44 dp contextual row above the dial tabs whenever a
/// priority lock (`Tv` or `ISO`) is active on its locked axis.
class DialExposurePriorityRow extends StatelessWidget {
  const DialExposurePriorityRow({
    super.key,
    required this.activeMode,
    required this.onSelectMode,
  });

  static const double _tallyWidth = 10.0;

  final ExposureControlMode activeMode;
  final ValueChanged<ExposureControlMode> onSelectMode;

  static Key _keyForMode(ExposureControlMode mode) => switch (mode) {
        ExposureControlMode.auto =>
          FilmicQrAndExposureKeys.dialExposureModeAutoChip,
        ExposureControlMode.shutterPriority =>
          FilmicQrAndExposureKeys.dialExposureModeTvChip,
        ExposureControlMode.isoPriority =>
          FilmicQrAndExposureKeys.dialExposureModeIsoChip,
        ExposureControlMode.manual =>
          FilmicQrAndExposureKeys.dialExposureModeManualChip,
      };

  static String _codeForMode(ExposureControlMode mode) => switch (mode) {
        ExposureControlMode.auto =>
          FilmicQrAndExposureStrings.exposureModeAutoCode,
        ExposureControlMode.shutterPriority =>
          FilmicQrAndExposureStrings.exposureModeShutterPriorityCode,
        ExposureControlMode.isoPriority =>
          FilmicQrAndExposureStrings.exposureModeIsoPriorityCode,
        ExposureControlMode.manual =>
          FilmicQrAndExposureStrings.exposureModeManualCode,
      };

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: LayoutConstants.dialGuardrailRowHeight,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.center,
          children: <Widget>[
            for (final mode in ExposureControlMode.values) ...<Widget>[
              Semantics(
                button: true,
                selected: activeMode == mode,
                label: _codeForMode(mode),
                excludeSemantics: true,
                child: InkWell(
                  key: _keyForMode(mode),
                  canRequestFocus: false,
                  onTap: () => onSelectMode(mode),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minWidth: LayoutConstants.minTouchTargetSize,
                      minHeight: LayoutConstants.dialGuardrailRowHeight,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space8,
                      ),
                      child: Center(
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            FilmicTallyChoice.text(
                              _codeForMode(mode),
                              isSelected: activeMode == mode,
                              selectedColor: (mode ==
                                          ExposureControlMode.shutterPriority ||
                                      mode == ExposureControlMode.isoPriority)
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.silverHalidePrimary,
                            ),
                            const SizedBox(
                              height: LayoutConstants.proToolsTallyGap,
                            ),
                            FilmicBrassTally(
                              isActive: activeMode == mode,
                              width: _tallyWidth,
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

/// Borderless single-line Auto-Exposure guardrail tally row (`MAX` / `MIN`)
/// rendered directly above the dial selector tabs when `ISO` or `SS` is active
/// in `AUTO`, with optional inline Exposure Priority lock and secondary limit rail.
class DialGuardrailTallyRow<T, U> extends StatefulWidget {
  const DialGuardrailTallyRow({
    super.key,
    required this.prefixLabel,
    required this.values,
    required this.selectedValue,
    required this.offValue,
    required this.labelBuilder,
    required this.keyBuilder,
    required this.onSelect,
    this.leadingControl,
    this.secondarySection,
  });

  final String prefixLabel;
  final List<T> values;
  final T selectedValue;
  final T offValue;
  final String Function(T value) labelBuilder;
  final Key Function(T value) keyBuilder;
  final ValueChanged<T> onSelect;
  final Widget? leadingControl;
  final DialGuardrailSecondarySection<U>? secondarySection;

  @override
  State<DialGuardrailTallyRow<T, U>> createState() =>
      _DialGuardrailTallyRowState<T, U>();
}

class _DialGuardrailTallyRowState<T, U>
    extends State<DialGuardrailTallyRow<T, U>> {
  static const double _tallyWidth = 10.0;
  static const double _leftFadeStop = 0.025;
  static const double _rightFadeStop = 0.90;
  static const double _sectionDividerHeight = 14.0;

  final ScrollController _scrollController = ScrollController();

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  Widget _buildPrefixLabel(String text, {required bool isLocked}) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
      ),
      child: Text(
        text,
        maxLines: 1,
        softWrap: false,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: isLocked
              ? FilmicColors.brassDialAccent
              : FilmicColors.seleniumSecondary,
          fontWeight: FontWeight.w700,
          letterSpacing: LayoutConstants.headerLetterSpacing,
        ),
      ),
    );
  }

  Widget _buildTypedChip<V>({
    required String prefix,
    required V value,
    required V selectedValue,
    required V offValue,
    required String Function(V) labelBuilder,
    required Key Function(V) keyBuilder,
    required ValueChanged<V> onSelect,
  }) {
    final isSelected = value == selectedValue;
    final isNonOffSelected = isSelected && value != offValue;
    final label = labelBuilder(value);
    return Semantics(
      button: true,
      selected: isSelected,
      label: '$prefix $label',
      excludeSemantics: true,
      child: InkWell(
        key: keyBuilder(value),
        canRequestFocus: false,
        onTap: () => onSelect(
          (isSelected && value != offValue) ? offValue : value,
        ),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.dialGuardrailChipMinWidth,
            minHeight: LayoutConstants.dialGuardrailRowHeight,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  FilmicTallyChoice.text(
                    label,
                    isSelected: isSelected,
                    selectedColor: isNonOffSelected
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.silverHalidePrimary,
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(
                    isActive: isNonOffSelected,
                    width: _tallyWidth,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final isLocked = widget.selectedValue != widget.offValue;
    final secondary = widget.secondarySection;
    final scrollChild = SingleChildScrollView(
      controller: _scrollController,
      scrollDirection: Axis.horizontal,
      physics: const BouncingScrollPhysics(),
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space4,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          for (final value in widget.values)
            _buildTypedChip<T>(
              prefix: widget.prefixLabel,
              value: value,
              selectedValue: widget.selectedValue,
              offValue: widget.offValue,
              labelBuilder: widget.labelBuilder,
              keyBuilder: widget.keyBuilder,
              onSelect: widget.onSelect,
            ),
          if (secondary != null) ...<Widget>[
            Container(
              width: LayoutConstants.fineHairlineThickness,
              height: _sectionDividerHeight,
              margin: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
              ),
              color: FilmicColors.hairlineDivider,
            ),
            _buildPrefixLabel(
              secondary.prefixLabel,
              isLocked: secondary.selectedValue != secondary.offValue,
            ),
            for (final secVal in secondary.values)
              _buildTypedChip<U>(
                prefix: secondary.prefixLabel,
                value: secVal,
                selectedValue: secondary.selectedValue,
                offValue: secondary.offValue,
                labelBuilder: secondary.labelBuilder,
                keyBuilder: secondary.keyBuilder,
                onSelect: secondary.onSelect,
              ),
          ],
        ],
      ),
    );
    return SizedBox(
      height: LayoutConstants.dialGuardrailRowHeight,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
        child: Row(
          children: <Widget>[
            if (widget.leadingControl != null) ...<Widget>[
              widget.leadingControl!,
              Container(
                width: LayoutConstants.fineHairlineThickness,
                height: _sectionDividerHeight,
                margin: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space4,
                ),
                color: FilmicColors.hairlineDivider,
              ),
            ],
            _buildPrefixLabel(widget.prefixLabel, isLocked: isLocked),
            Expanded(
              child: NotificationListener<ScrollMetricsNotification>(
                onNotification: (notification) {
                  if (notification.metrics.axis == Axis.horizontal && mounted) {
                    setState(() {});
                  }
                  return false;
                },
                child: ListenableBuilder(
                  listenable: _scrollController,
                  child: scrollChild,
                  builder: (context, child) {
                    final hasClients = _scrollController.hasClients &&
                        _scrollController.position.hasContentDimensions;
                    final fadeLeft = hasClients &&
                        _scrollController.offset >
                            LayoutConstants.floatComparisonEpsilon;
                    final fadeRight = hasClients &&
                        (_scrollController.position.maxScrollExtent -
                                _scrollController.offset) >
                            LayoutConstants.floatComparisonEpsilon;
                    return HorizontalEdgeFadeMask(
                      stops: <double>[
                        0.0,
                        fadeLeft ? _leftFadeStop : 0.0,
                        fadeRight ? _rightFadeStop : 1.0,
                        1.0,
                      ],
                      child: child!,
                    );
                  },
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
