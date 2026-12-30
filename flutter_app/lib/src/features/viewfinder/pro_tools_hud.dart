import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'capture_format_menu.dart';
import 'pro_tool_tile.dart';
import 'viewfinder_chrome_placement.dart';

/// Camera tools sheet: one evenly spaced row of the labelled tools a
/// photographer changes while shooting (`Format`, `Flash`, `Timer`, `Scopes`,
/// `Zebra`, `Peaking`, `Settings`) — a clear icon over a short
/// caption, active tools tinted. Set-and-forget options (framing grid, horizon
/// level, framing view, frame, AF light, AF tracking) live in Settings.
class ProToolsHudBar extends StatelessWidget {
  const ProToolsHudBar({
    super.key = FilmicViewfinderKeys.proToolsHudBar,
    required this.studioState,
    required this.peakingActive,
    required this.showLiveScopes,
    required this.onToggleZebra,
    required this.onToggleFocusPeaking,
    required this.onToggleLiveScopes,
    this.onCycleSelfTimer,
    this.onOpenSettings,
    this.onCycleFlashMode,
    this.onDisableFlashMode,
    this.onCycleCaptureMode,
    this.onOpenFormatSheet,
    this.onReturnToSinglePhoto,
    this.transparentSurface = false,
  });

  final FilmicStudioState studioState;
  final bool peakingActive;
  final bool showLiveScopes;
  final bool transparentSurface;
  final VoidCallback onToggleZebra;
  final VoidCallback onToggleFocusPeaking;
  final VoidCallback onToggleLiveScopes;
  final VoidCallback? onCycleSelfTimer;
  final VoidCallback? onOpenSettings;
  final VoidCallback? onCycleFlashMode;
  final VoidCallback? onDisableFlashMode;
  final VoidCallback? onCycleCaptureMode;
  final VoidCallback? onOpenFormatSheet;
  final VoidCallback? onReturnToSinglePhoto;

  static const double _hudIconSize = LayoutConstants.proToolsIconSize;

  static bool _canUseFlashOrTorch(FilmicStudioState studioState) {
    final caps = studioState.hardwareCapabilities;
    return studioState.feedSourceMode ==
            CameraFeedSourceMode.calibrationBench ||
        (!studioState.captureMode.isVideo && caps.supportsFlash) ||
        caps.supportsTorch;
  }

  /// Height of the tools sheet as built by the viewfinder deck (one row).
  static double estimateDeckHeight({required FilmicStudioState studioState}) =>
      LayoutConstants.proToolsLabeledRowHeight;

  void _invokeControllerIfScoped(
    BuildContext context,
    void Function(FilmicStudioController controller) action,
  ) {
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() ==
        null) {
      return;
    }
    action(
      ProviderScope.containerOf(
        context,
        listen: false,
      ).read(filmicStudioControllerProvider.notifier),
    );
  }

  void _cycleFlashMode(BuildContext context) {
    final callback = onCycleFlashMode;
    if (callback != null) {
      callback();
      return;
    }
    _invokeControllerIfScoped(context, (c) => c.cycleFlashMode());
  }

  void _disableFlashMode(BuildContext context) {
    final callback = onDisableFlashMode;
    if (callback != null) {
      callback();
      return;
    }
    _invokeControllerIfScoped(context, (c) => c.setFlashMode(FlashMode.off));
  }

  double _counterRotationTurns(BuildContext context) =>
      resolveViewfinderUiCounterRotationTurnsForContext(context, studioState);

  Widget _buildCaptureFormatTile(BuildContext context, double turns) {
    final returnCallback =
        onReturnToSinglePhoto ??
        () => _invokeControllerIfScoped(
          context,
          (c) => c.returnToSinglePhotoMode(),
        );
    return CaptureFormatMenuButton(
      studioState: studioState,
      badgeText: CaptureFormatMenuButton.formatBadgeFor(studioState),
      counterRotationTurns: turns,
      caption: StringConstants.proToolFormatCaption,
      onCycleCaptureMode:
          onCycleCaptureMode ??
          () => _invokeControllerIfScoped(
            context,
            (c) => c.cycleDriveCaptureMode(),
          ),
      onOpenFormatSheet: onOpenFormatSheet,
      onReturnToSinglePhoto: returnCallback,
    );
  }

  List<Widget> _buildCoreTools(BuildContext context) {
    final turns = _counterRotationTurns(context);
    final recipe = studioState.activeRecipe;
    final effectiveFlash = studioState.effectiveFlashMode;
    final timerActive = studioState.selfTimer != SelfTimerDuration.off;
    return <Widget>[
      _buildCaptureFormatTile(context, turns),
      if (_canUseFlashOrTorch(studioState))
        TelemetryHeaderButton(
          pillKey: FilmicViewfinderKeys.assistCycleFlashMode,
          iconWidget: FlashModeVectorIcon(
            mode: effectiveFlash,
            size: _hudIconSize,
            color: effectiveFlash.isActive
                ? FilmicColors.brassDialAccent
                : FilmicColors.seleniumSecondary,
          ),
          label: '',
          caption: StringConstants.settingToastFlash,
          semanticsLabel:
              '${StringConstants.proToolFlashPrefix}${effectiveFlash.label}',
          tooltipMessage: StringConstants.flashCycleTooltip,
          isActive: effectiveFlash.isActive,
          activeColor: FilmicColors.brassDialAccent,
          counterRotationTurns: turns,
          onTap: () => _cycleFlashMode(context),
          onLongPress: () => _disableFlashMode(context),
        ),
      if (onCycleSelfTimer != null)
        TelemetryHeaderButton(
          pillKey: FilmicViewfinderKeys.cycleSelfTimerButton,
          svgKind: ProToolVectorKind.selfTimer,
          label: '',
          caption: timerActive
              ? studioState.selfTimer.code
              : StringConstants.settingToastTimer,
          semanticsLabel:
              '${StringConstants.proToolSelfTimerPrefix}${studioState.selfTimer.label}',
          isActive: timerActive,
          activeColor: FilmicColors.brassDialAccent,
          counterRotationTurns: turns,
          onTap: onCycleSelfTimer!,
        ),
      TelemetryHeaderButton(
        pillKey: FilmicViewfinderKeys.assistToggleScopesHud,
        svgKind: ProToolVectorKind.scopes,
        label: '',
        caption: StringConstants.proToolScopesLabel,
        semanticsLabel: StringConstants.proToolLiveScopesSemantics,
        isActive: showLiveScopes,
        activeColor: FilmicColors.brassDialAccent,
        counterRotationTurns: turns,
        onTap: onToggleLiveScopes,
      ),
      TelemetryHeaderButton(
        pillKey: FilmicViewfinderKeys.assistToggleZebra,
        svgKind: ProToolVectorKind.zebra,
        label: '',
        caption: StringConstants.settingToastZebra,
        semanticsLabel: StringConstants.proToolZebraSemantics,
        isActive: recipe.zebraStripesEnabled,
        activeColor: FilmicColors.brassDialAccent,
        counterRotationTurns: turns,
        onTap: onToggleZebra,
      ),
      TelemetryHeaderButton(
        pillKey: FilmicViewfinderKeys.assistTogglePeaking,
        svgKind: ProToolVectorKind.peaking,
        label: '',
        caption: StringConstants.settingToastPeaking,
        semanticsLabel: StringConstants.proToolFocusPeakingSemantics,
        isActive: peakingActive,
        activeColor: FilmicColors.brassDialAccent,
        counterRotationTurns: turns,
        onTap: onToggleFocusPeaking,
      ),
      if (onOpenSettings != null)
        TelemetryHeaderButton(
          pillKey: FilmicViewfinderKeys.assistOpenSettingsButton,
          iconWidget: const SettingsGearVectorIcon(
            size: _hudIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
          label: '',
          caption: StringConstants.proToolSettingsLabel,
          semanticsLabel: StringConstants.settingsTitle,
          isActive: false,
          activeColor: FilmicColors.silverHalidePrimary,
          counterRotationTurns: turns,
          onTap: onOpenSettings!,
        ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final dividerColor = transparentSurface
        ? FilmicColors.silverHalidePrimary.withValues(
            alpha: LayoutConstants.frostedOverlayBorderAlpha,
          )
        : FilmicColors.hairlineDivider;
    final bgColor = transparentSurface
        ? Colors.transparent
        : FilmicColors.dialDeckSurface;
    return Container(
      color: bgColor,
      foregroundDecoration: BoxDecoration(
        border: Border(
          bottom: BorderSide(
            color: dividerColor,
            width: LayoutConstants.fineHairlineThickness,
          ),
        ),
      ),
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          // Every core tool gets an equal share of one row, so nothing hides
          // behind a scroll edge and the sheet reads like a camera quick menu.
          SizedBox(
            height: LayoutConstants.proToolsLabeledRowHeight,
            child: Row(
              children: <Widget>[
                for (final tool in _buildCoreTools(context))
                  Expanded(child: Center(child: tool)),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Sleek rangefinder circular/capsule HUD toggle with guaranteed `44x44dp`
/// touch target size, custom SVG icon, `Semantics`, and upward `Tooltip`.
class TelemetryHeaderButton extends StatelessWidget {
  const TelemetryHeaderButton({
    super.key,
    required this.label,
    required this.isActive,
    required this.activeColor,
    required this.onTap,
    this.onLongPress,
    this.svgKind,
    this.iconWidget,
    this.pillKey,
    this.semanticsLabel,
    this.tooltipMessage,
    this.counterRotationTurns = 0.0,
    this.caption,
    this.flat = false,
  });

  static const double _tallyWidth = 10.0;

  final Key? pillKey;
  final ProToolVectorKind? svgKind;
  final Widget? iconWidget;
  final String label;
  final String? semanticsLabel;
  final String? tooltipMessage;
  final bool isActive;
  final Color activeColor;
  final VoidCallback onTap;
  final VoidCallback? onLongPress;
  final double counterRotationTurns;

  /// Optional short caption rendered under an icon-only button (camera tools
  /// sheet); the whole icon + caption tile is the tap target.
  final String? caption;

  /// Telemetry-row badge style: icon (+ short code) in the active colour with
  /// no bubble, pill or border — consistent with the rest of the top row.
  final bool flat;

  Widget? _resolveLeadingIcon(Color iconColor) {
    if (iconWidget != null) {
      return iconWidget;
    }
    if (svgKind != null) {
      return ProToolChipVectorIcon(
        kind: svgKind!,
        size: caption != null
            ? LayoutConstants.proToolsIconSize
            : LayoutConstants.space14,
        isActive: isActive,
        color: iconColor,
      );
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final iconColor = isActive ? activeColor : FilmicColors.seleniumSecondary;
    final leadingIcon = _resolveLeadingIcon(iconColor);
    final isIconOnly = leadingIcon != null && label.isEmpty;
    final resolvedSemantics = semanticsLabel ?? tooltipMessage ?? label;
    final resolvedTooltip = tooltipMessage ?? semanticsLabel ?? '';

    final rotatedIcon = leadingIcon == null
        ? null
        : AnimatedRotation(
            turns: counterRotationTurns,
            duration: const Duration(
              milliseconds: LayoutConstants.counterRotationDurationMs,
            ),
            child: leadingIcon,
          );

    final labeledRow = Row(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: <Widget>[
        if (rotatedIcon != null) ...<Widget>[
          rotatedIcon,
          const SizedBox(width: LayoutConstants.telemetryHeaderPillIconSpacing),
        ],
        Text(
          label,
          maxLines: 1,
          softWrap: false,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.captionMonoStyle.copyWith(
            fontSize: LayoutConstants.telemetryHeaderPillFontSize,
            color: isActive
                ? (activeColor == FilmicColors.safelightRedAccent
                      ? FilmicColors.silverHalidePrimary
                      : activeColor)
                : FilmicColors.seleniumSecondary,
            fontWeight: isActive ? FontWeight.w700 : FontWeight.w500,
            letterSpacing: LayoutConstants.titleLetterSpacing,
          ),
        ),
      ],
    );

    final Widget content;
    if (isIconOnly && caption != null) {
      content = ProToolTileBody(
        icon: rotatedIcon!,
        caption: caption!,
        isActive: isActive,
      );
    } else if (isIconOnly) {
      content = flat
          ? rotatedIcon!
          : Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const SizedBox(
                  height:
                      LayoutConstants.proToolsTallyGap +
                      LayoutConstants.proToolsTallyThickness,
                ),
                rotatedIcon!,
                const SizedBox(height: LayoutConstants.proToolsTallyGap),
                FilmicBrassTally(isActive: isActive, width: _tallyWidth),
              ],
            );
    } else {
      content = Padding(
        padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
        child: flat
            ? labeledRow
            : Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const SizedBox(
                    height:
                        LayoutConstants.proToolsTallyGap +
                        LayoutConstants.proToolsTallyThickness,
                  ),
                  labeledRow,
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(isActive: isActive),
                ],
              ),
      );
    }

    Widget button = InkWell(
      key: pillKey,
      customBorder: isIconOnly && caption == null ? const CircleBorder() : null,
      borderRadius: isIconOnly && caption == null
          ? null
          : BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      onLongPress: onLongPress,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Center(
          widthFactor: LayoutConstants.unscaledCropFactor,
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: content,
        ),
      ),
    );

    if (isIconOnly && resolvedSemantics.isNotEmpty) {
      button = Semantics(
        button: true,
        toggled: isActive,
        label: resolvedSemantics,
        child: button,
      );
    }
    if (resolvedTooltip.isNotEmpty) {
      return Tooltip(
        message: resolvedTooltip,
        excludeFromSemantics: !isIconOnly || resolvedSemantics.isNotEmpty,
        preferBelow: false,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: button,
      );
    }
    return button;
  }
}
