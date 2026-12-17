import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/display_posture_service.dart';
import '../../services/haptic_service.dart';
import '../dials/tactile_dial_row.dart';

/// Strongly-typed heading + concise explanation entry for a Settings `(?)`
/// explanation sheet.
@immutable
final class SettingsInfoEntry {
  const SettingsInfoEntry({
    required this.heading,
    required this.body,
  });

  final String heading;
  final String body;
}

/// Strongly-typed specification for a calm borderless Settings `(?)` bottom
/// explanation sheet.
@immutable
final class SettingsRowInfoSpec {
  const SettingsRowInfoSpec({
    required this.title,
    required this.entries,
    this.footnote,
  });

  final String title;
  final List<SettingsInfoEntry> entries;
  final String? footnote;
}

/// Canonical `(?)` explanation sheet specs attached to Settings rows.
abstract final class DiagnosticsSettingsInfoSpecs {
  static const SettingsRowInfoSpec photoFormat = SettingsRowInfoSpec(
    title: StringConstants.settingsPhotoDeliveryFormatLabel,
    entries: <SettingsInfoEntry>[
      SettingsInfoEntry(
        heading: StringConstants.photoFormatJpegLabel,
        body: StringConstants.settingsInfoPhotoFormatJpegBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.photoFormatWebpLabel,
        body: StringConstants.settingsInfoPhotoFormatWebpBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.photoFormatJxlLabel,
        body: StringConstants.settingsInfoPhotoFormatJxlBody,
      ),
    ],
  );

  static const SettingsRowInfoSpec photoQuality = SettingsRowInfoSpec(
    title: StringConstants.settingsPhotoQualityLabel,
    entries: <SettingsInfoEntry>[
      SettingsInfoEntry(
        heading: StringConstants.settingsInfoPhotoQualityStandardHeading,
        body: StringConstants.settingsInfoPhotoQualityStandardBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.settingsInfoPhotoQualityMaximumHeading,
        body: StringConstants.settingsInfoPhotoQualityMaximumBody,
      ),
    ],
    footnote: StringConstants.settingsInfoPhotoQualityFootnote,
  );

  static const SettingsRowInfoSpec captureMode = SettingsRowInfoSpec(
    title: StringConstants.settingsCaptureModeLabel,
    entries: <SettingsInfoEntry>[
      SettingsInfoEntry(
        heading: StringConstants.settingsCaptureModeSingleLabel,
        body: StringConstants.settingsInfoCaptureModeSingleBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.settingsInfoCaptureModeLowLightHeading,
        body: StringConstants.settingsInfoCaptureModeLowLightBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.settingsInfoCaptureModeHdrHeading,
        body: StringConstants.settingsInfoCaptureModeHdrBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.formatMenuDoubleExposureLabel,
        body: StringConstants.settingsInfoCaptureModeDoubleBody,
      ),
    ],
  );

  static const SettingsRowInfoSpec saveRawToPhotos = SettingsRowInfoSpec(
    title: StringConstants.settingsSaveRawDngLabel,
    entries: <SettingsInfoEntry>[
      SettingsInfoEntry(
        heading: StringConstants.settingsGpsOffLabel,
        body: StringConstants.settingsInfoSaveRawOffBody,
      ),
      SettingsInfoEntry(
        heading: StringConstants.settingsGpsOnLabel,
        body: StringConstants.settingsInfoSaveRawOnBody,
      ),
    ],
  );
}

/// Presents a calm, borderless frosted obsidian explanation sheet for a
/// Settings row.
Future<void> showSettingsRowInfoSheet({
  required BuildContext context,
  required SettingsRowInfoSpec spec,
}) {
  const bodyLineHeight = 1.38;
  final callerHasHorizontalHinge = hasHorizontalFoldHinge(context);
  return showModalBottomSheet<void>(
    context: context,
    backgroundColor: Colors.transparent,
    isScrollControlled: true,
    useSafeArea: true,
    builder: (sheetCtx) {
      final hasHorizontalHinge =
          callerHasHorizontalHinge || hasHorizontalFoldHinge(sheetCtx);
      final topClearance = hasHorizontalHinge
          ? LayoutConstants.topTelemetryPlateHeight + LayoutConstants.space8
          : 0.0;
      return Padding(
        padding: EdgeInsets.only(top: topClearance),
        child: Center(
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              maxWidth: LayoutConstants.settingsInfoSheetMaxWidth,
            ),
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
              padding: const EdgeInsets.fromLTRB(
                LayoutConstants.space16,
                LayoutConstants.space10,
                LayoutConstants.space16,
                LayoutConstants.space20,
              ),
              child: SingleChildScrollView(
                key: FilmicSettingsKeys.settingsInfoSheet,
                primary: false,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: <Widget>[
                    Center(
                      child: Container(
                        width: LayoutConstants.darkroomSheetDragHandleWidth,
                        height: LayoutConstants.darkroomSheetDragHandleHeight,
                        decoration: BoxDecoration(
                          color: FilmicColors.silverHalidePrimary.withValues(
                            alpha: LayoutConstants.darkroomSheetDragHandleAlpha,
                          ),
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.radiusPill,
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(height: LayoutConstants.space10),
                    Row(
                      children: <Widget>[
                        Expanded(
                          child: Text(
                            spec.title,
                            style: FilmicTheme.sectionHeaderStyle.copyWith(
                              color: FilmicColors.silverHalidePrimary,
                              letterSpacing: LayoutConstants.titleLetterSpacing,
                            ),
                          ),
                        ),
                        InkWell(
                          key: FilmicSettingsKeys.settingsInfoSheetCloseButton,
                          canRequestFocus: false,
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.radiusPill,
                          ),
                          onTap: () => Navigator.of(sheetCtx).pop(),
                          child: ConstrainedBox(
                            constraints: const BoxConstraints(
                              minWidth: LayoutConstants.minTouchTargetSize,
                              minHeight: LayoutConstants.minTouchTargetSize,
                            ),
                            child: Center(
                              widthFactor: LayoutConstants.unscaledCropFactor,
                              child: Padding(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: LayoutConstants.space8,
                                ),
                                child: Text(
                                  StringConstants.settingsInfoCloseLabel,
                                  style: FilmicTheme.captionMonoStyle.copyWith(
                                    color: FilmicColors.brassDialAccent,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: LayoutConstants.space8),
                    for (final (idx, entry)
                        in spec.entries.indexed) ...<Widget>[
                      if (idx > 0)
                        const SizedBox(height: LayoutConstants.space12),
                      Text(
                        entry.heading,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: LayoutConstants.space2),
                      Text(
                        entry.body,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.seleniumSecondary,
                          height: bodyLineHeight,
                        ),
                      ),
                    ],
                    if (spec.footnote
                        case final String footnoteText) ...<Widget>[
                      const Padding(
                        padding: EdgeInsets.symmetric(
                          vertical: LayoutConstants.space12,
                        ),
                        child: Divider(
                          height: LayoutConstants.fineHairlineThickness,
                          thickness: LayoutConstants.fineHairlineThickness,
                          color: FilmicColors.subtleRule,
                        ),
                      ),
                      Text(
                        footnoteText,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.engravingMuted,
                          height: bodyLineHeight,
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
    },
  );
}

/// Formats a live camera unavailability reason into a user-facing status string.
String formatDiagnosticsUnavailableReason(String reason) {
  final trimmed = reason.trim();
  if (trimmed.isEmpty) {
    return StringConstants.liveStatusUnavailable;
  }
  return FilmicErrorSanitizer.sanitize(trimmed);
}

/// Top navigation bar for `DiagnosticsWorkspace` with back-to-camera action.
class DiagnosticsHeaderBar extends StatelessWidget {
  const DiagnosticsHeaderBar({
    super.key,
    required this.onNavigateBack,
  });

  final VoidCallback onNavigateBack;

  @override
  Widget build(BuildContext context) {
    return Container(
      height: LayoutConstants.topTelemetryPlateHeight,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space10),
      child: Row(
        children: <Widget>[
          Semantics(
            button: true,
            label: StringConstants.backToCameraLabel,
            child: Tooltip(
              message: StringConstants.backToCameraLabel,
              excludeFromSemantics: true,
              child: InkWell(
                key: FilmicWidgetKeys.workspaceNavViewfinder,
                customBorder: const CircleBorder(),
                onTap: onNavigateBack,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Center(
                    child: Container(
                      width: LayoutConstants.toolsButtonSize,
                      height: LayoutConstants.toolsButtonSize,
                      alignment: Alignment.center,
                      child: const BackChevronVectorIcon(
                        size: LayoutConstants.toolbarIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
          const Spacer(),
          Text(
            StringConstants.settingsTitle,
            style: FilmicTheme.bodyMonoStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w600,
            ),
          ),
          const Spacer(),
          const SizedBox(width: LayoutConstants.space48),
        ],
      ),
    );
  }
}

/// Percent-formatted tactile dial row used inside `DiagnosticsWorkspace`.
class DiagnosticsDialRow extends StatelessWidget {
  const DiagnosticsDialRow({
    super.key,
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.step,
    required this.defaultValue,
    required this.formatted,
    required this.onChanged,
    this.accentColor = FilmicColors.silverHalidePrimary,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final double step;
  final double defaultValue;
  final String formatted;
  final ValueChanged<double> onChanged;
  final Color accentColor;

  @override
  Widget build(BuildContext context) {
    final nextHigher = (value + step).clamp(min, max);
    final nextLower = (value - step).clamp(min, max);
    return Semantics(
      container: true,
      excludeSemantics: true,
      slider: true,
      label: label,
      value: formatted,
      increasedValue: DialReadoutFormat.percent(nextHigher),
      decreasedValue: DialReadoutFormat.percent(nextLower),
      onIncrease: value < max ? () => onChanged(nextHigher) : null,
      onDecrease: value > min ? () => onChanged(nextLower) : null,
      child: Padding(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
          vertical: LayoutConstants.space2,
        ),
        child: TactileDialRow(
          label: label,
          labelWidth: LayoutConstants.settingsLabelColumnWidth,
          value: value,
          min: min,
          max: max,
          step: step,
          defaultValue: defaultValue,
          accentColor: accentColor,
          formatted: formatted,
          formatValue: DialReadoutFormat.percent,
          onChanged: onChanged,
        ),
      ),
    );
  }
}

/// Engraved section header label inside `DiagnosticsWorkspace`.
class DiagnosticsSectionLabel extends StatelessWidget {
  const DiagnosticsSectionLabel({
    super.key,
    required this.title,
  });

  final String title;

  @override
  Widget build(BuildContext context) {
    return Container(
      color: FilmicColors.obsidianChassis,
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space8,
        LayoutConstants.space12,
        LayoutConstants.space4,
      ),
      child: Text(
        title,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.seleniumSecondary,
          letterSpacing: LayoutConstants.headerLetterSpacing,
        ),
      ),
    );
  }
}

/// Multi-line wrapped settings choice pill row inside `DiagnosticsWorkspace`.
class DiagnosticsSettingsPillRow extends StatelessWidget {
  const DiagnosticsSettingsPillRow({
    super.key,
    required this.label,
    required this.children,
    this.compactLabelColumn = false,
    this.infoSpec,
    this.infoButtonKey,
  });

  static const double _phoneSingleLineMinAvailableWidth = 360.0;
  static const double _wideRowMinAvailableWidth = 420.0;
  static const double _phoneLabelColumnWidth = 148.0;
  static const double _expandedLabelColumnWidth = 186.0;
  static const double _maxLabelWidthFraction = 0.54;
  static const double _labelSafetyPaddingPx = 2.0;
  static const int _maxLabelLines = 2;

  final String label;
  final List<Widget> children;
  final bool compactLabelColumn;
  final SettingsRowInfoSpec? infoSpec;
  final Key? infoButtonKey;

  double _resolveLabelWidth({
    required double availableWidth,
    required double naturalLabelWidth,
    required bool inlineInfoButton,
  }) {
    if (compactLabelColumn ||
        availableWidth < _phoneSingleLineMinAvailableWidth) {
      return LayoutConstants.settingsPillRowLabelWidth;
    }
    final baseColumnWidth = availableWidth >= _wideRowMinAvailableWidth
        ? _expandedLabelColumnWidth
        : _phoneLabelColumnWidth;
    final maxAllowedLabelWidth = math.max(
      baseColumnWidth,
      availableWidth * _maxLabelWidthFraction,
    );
    final infoReserve =
        inlineInfoButton ? LayoutConstants.minTouchTargetSize : 0.0;
    return math.min(
      maxAllowedLabelWidth,
      math.max(
        baseColumnWidth,
        naturalLabelWidth.ceilToDouble() + _labelSafetyPaddingPx + infoReserve,
      ),
    );
  }

  double _measureNaturalLabelWidth(BuildContext context, TextStyle style) {
    final painter = TextPainter(
      text: TextSpan(text: label, style: style),
      maxLines: 1,
      textDirection: Directionality.of(context),
      textScaler: MediaQuery.textScalerOf(context),
    )..layout();
    final width = painter.width;
    painter.dispose();
    return width;
  }

  Widget _buildInfoButton(
    BuildContext context, {
    required SettingsRowInfoSpec spec,
    required bool alignLeading,
  }) {
    final tooltip = '${StringConstants.settingsInfoAboutPrefix}$label';
    return Semantics(
      button: true,
      label: tooltip,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        child: InkWell(
          key: infoButtonKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: () {
            unawaited(FilmicHapticService.instance.triggerDetent());
            unawaited(showSettingsRowInfoSheet(context: context, spec: spec));
          },
          child: SizedBox.square(
            dimension: LayoutConstants.minTouchTargetSize,
            child: alignLeading
                ? const Padding(
                    padding: EdgeInsets.only(left: LayoutConstants.space6),
                    child: Align(
                      alignment: Alignment.centerLeft,
                      child: InfoCircleVectorIcon(
                        size: LayoutConstants.settingsInfoIconSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  )
                : const Center(
                    child: InfoCircleVectorIcon(
                      size: LayoutConstants.settingsInfoIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final labelStyle =
        DefaultTextStyle.of(context).style.merge(FilmicTheme.captionMonoStyle);
    final naturalLabelWidth = _measureNaturalLabelWidth(context, labelStyle);
    final spec = infoSpec;
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space4,
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final isNarrowLabelColumn = compactLabelColumn ||
              constraints.maxWidth < _phoneSingleLineMinAvailableWidth;
          final inlineInfoButton = spec != null && !isNarrowLabelColumn;
          final labelWidth = _resolveLabelWidth(
            availableWidth: constraints.maxWidth,
            naturalLabelWidth: naturalLabelWidth,
            inlineInfoButton: inlineInfoButton,
          );
          final labelText = Text(
            label,
            maxLines: _maxLabelLines,
            overflow: TextOverflow.ellipsis,
            style: FilmicTheme.captionMonoStyle,
          );
          return Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: <Widget>[
              SizedBox(
                width: labelWidth,
                child: inlineInfoButton
                    ? Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          Flexible(child: labelText),
                          _buildInfoButton(
                            context,
                            spec: spec,
                            alignLeading: true,
                          ),
                        ],
                      )
                    : labelText,
              ),
              if (spec != null && isNarrowLabelColumn)
                _buildInfoButton(context, spec: spec, alignLeading: false),
              const SizedBox(width: LayoutConstants.space6),
              Expanded(
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: Wrap(
                    spacing: LayoutConstants.space2,
                    children: children,
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}

/// Key/value status readout row inside `DiagnosticsWorkspace`.
class DiagnosticsSummaryRow extends StatelessWidget {
  const DiagnosticsSummaryRow({
    super.key,
    required this.label,
    required this.value,
    this.valueColor = FilmicColors.silverHalidePrimary,
    this.onDismiss,
    this.dismissKey,
    this.dismissTooltip,
  });

  static const double _dismissIconSize = 14.0;

  final String label;
  final String value;
  final Color valueColor;
  final VoidCallback? onDismiss;
  final Key? dismissKey;
  final String? dismissTooltip;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space10,
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: <Widget>[
          ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.summaryRowLabelWidth,
            ),
            child: Text(
              label,
              maxLines: 1,
              softWrap: false,
              style: FilmicTheme.captionMonoStyle,
            ),
          ),
          const SizedBox(width: LayoutConstants.space12),
          Expanded(
            child: Text(
              value,
              textAlign: TextAlign.right,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: valueColor,
                fontWeight: FontWeight.w600,
                fontFeatures: const <ui.FontFeature>[
                  ui.FontFeature.tabularFigures(),
                ],
              ),
            ),
          ),
          if (onDismiss != null) ...<Widget>[
            const SizedBox(width: LayoutConstants.space6),
            Tooltip(
              message: dismissTooltip ?? '',
              child: InkWell(
                key: dismissKey,
                customBorder: const CircleBorder(),
                onTap: onDismiss,
                child: const SizedBox(
                  width: LayoutConstants.minTouchTargetSize,
                  height: LayoutConstants.minTouchTargetSize,
                  child: Center(
                    child: ClosePanelVectorIcon(
                      size: _dismissIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// Selectable camera feed source row inside `DiagnosticsWorkspace`.
class DiagnosticsFeedSourceRow extends StatelessWidget {
  const DiagnosticsFeedSourceRow({
    super.key,
    required this.mode,
    required this.isSelected,
    required this.onSelect,
  });

  final CameraFeedSourceMode mode;
  final bool isSelected;
  final VoidCallback onSelect;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: isSelected
          ? FilmicColors.vulcaniteSurface
          : FilmicColors.obsidianChassis,
      child: InkWell(
        key: FilmicSettingsKeys.feedSource(mode.name),
        mouseCursor: SystemMouseCursors.click,
        onTap: onSelect,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space12,
              vertical: LayoutConstants.space6,
            ),
            child: Row(
              children: <Widget>[
                HudAuxiliaryVectorIcon(
                  kind: isSelected
                      ? HudAuxiliaryVectorKind.radioChecked
                      : HudAuxiliaryVectorKind.radioUnchecked,
                  size: LayoutConstants.radioIconSize,
                  color: isSelected
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.engravingMuted,
                ),
                const SizedBox(width: LayoutConstants.space10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        mode.label,
                        style: FilmicTheme.bodyMonoStyle.copyWith(
                          color: isSelected
                              ? FilmicColors.silverHalidePrimary
                              : FilmicColors.seleniumSecondary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      Text(
                        mode.description,
                        style: FilmicTheme.microEngravedStyle,
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
