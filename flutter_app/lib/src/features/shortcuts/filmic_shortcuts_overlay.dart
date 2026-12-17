import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'shortcut_model.dart';
import 'speed_key_scrub_controller.dart';

/// Shows the [FilmicShortcutsOverlay] modal dialog.
Future<void> showFilmicShortcutsOverlay(BuildContext context) {
  SpeedKeyScrubController.cancelAllActiveHolds();
  return showDialog<void>(
    context: context,
    useRootNavigator: true,
    barrierDismissible: true,
    barrierColor: FilmicColors.modalBarrierColor,
    builder: (dialogContext) => const FilmicShortcutsOverlay(),
  );
}

/// Borderless modal cheatsheet displaying keyboard shortcuts in clean groups.
class FilmicShortcutsOverlay extends StatefulWidget {
  const FilmicShortcutsOverlay({super.key});

  static const double _twoColumnBreakpointWidth = 540.0;

  @override
  State<FilmicShortcutsOverlay> createState() => _FilmicShortcutsOverlayState();
}

class _FilmicShortcutsOverlayState extends State<FilmicShortcutsOverlay> {
  final ScrollController _scrollController = ScrollController();

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  static bool get _showsMobileVolumeShutterBadge =>
      !kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.android ||
          defaultTargetPlatform == TargetPlatform.iOS);

  static const List<ShortcutItem> _workspaceNavigationItems = <ShortcutItem>[
    ShortcutItem(
        keys: <String>['C', 'V'], label: StringConstants.cameraNavLabel),
    ShortcutItem(keys: <String>['L'], label: StringConstants.filmLabTitle),
    ShortcutItem(
      keys: <String>['D'],
      label: FilmicDarkroomStrings.darkroomWorkspaceTitle,
    ),
    ShortcutItem(keys: <String>['S'], label: StringConstants.settingsTitle),
    ShortcutItem(
      keys: <String>['Tab'],
      label: StringConstants.shortcutsToggleChromeLabel,
    ),
    ShortcutItem(
      keys: <String>['Esc'],
      label: FilmicFilmLabStrings.filmLabBackToCameraTooltip,
    ),
    ShortcutItem(
      keys: <String>['?', 'F1'],
      label: StringConstants.shortcutsOverlayTitle,
    ),
  ];

  static const ShortcutItem _rawSingleItem =
      ShortcutItem(keys: <String>['1'], label: 'Single RAW DNG');
  static const ShortcutItem _burstStackItem = ShortcutItem(
    keys: <String>['3'],
    label: StringConstants.formatMenuLowLightStackLabel,
  );
  static const ShortcutItem _bracketHdrItem = ShortcutItem(
    keys: <String>['4'],
    label: StringConstants.formatMenuHdrBracketLabel,
  );
  static const ShortcutItem _bayerRawToggleItem =
      ShortcutItem(keys: <String>['R'], label: 'Sensor Grid');
  static const ShortcutItem _focusActionItem =
      ShortcutItem(keys: <String>['F'], label: 'Auto-Focus');
  static const ShortcutItem _horizonLevelItem = ShortcutItem(
    keys: <String>['H'],
    label: StringConstants.proToolHorizonLevelSemantics,
  );

  static List<ShortcutItem> _captureDriveItemsFor({
    required bool canUseRawCaptureModes,
  }) =>
      <ShortcutItem>[
        ShortcutItem(
          keys: <String>[
            'Space',
            if (_showsMobileVolumeShutterBadge) 'Vol',
          ],
          label: 'Shutter',
        ),
        if (canUseRawCaptureModes) _rawSingleItem,
        const ShortcutItem(keys: <String>['2'], label: 'Single JPEG'),
        if (canUseRawCaptureModes) _burstStackItem,
        if (canUseRawCaptureModes) _bracketHdrItem,
        const ShortcutItem(
          keys: <String>['5'],
          label: StringConstants.formatMenuDoubleExposureLabel,
        ),
      ];

  static List<ShortcutItem> _filmRecipeItemsFor({
    required bool canToggleBayerRawBench,
  }) =>
      <ShortcutItem>[
        const ShortcutItem(
          keys: <String>['Left', '['],
          label: 'Previous Stock',
        ),
        const ShortcutItem(
          keys: <String>['Right', ']'],
          label: 'Next Stock',
        ),
        const ShortcutItem(keys: <String>['B'], label: 'Split Compare'),
        if (canToggleBayerRawBench) _bayerRawToggleItem,
        const ShortcutItem(
          keys: <String>['Ctrl+R', 'Cmd+R'],
          label: 'Reset Preset',
        ),
        const ShortcutItem(
          keys: <String>['Ctrl+S', 'Cmd+S'],
          label: StringConstants.savePresetLabel,
        ),
        const ShortcutItem(
          keys: <String>[
            StringConstants.shortcutsEditInFilmLabEnterKey,
            StringConstants.shortcutsEditInFilmLabEKey,
          ],
          label: StringConstants.shortcutsEditInFilmLabLabel,
        ),
        const ShortcutItem(
          keys: <String>['Ctrl+Shift+C', 'Cmd+Shift+C'],
          label: StringConstants.shortcutsCopyLookLabel,
        ),
        const ShortcutItem(
          keys: <String>['Ctrl+Shift+V', 'Cmd+Shift+V'],
          label: StringConstants.shortcutsPasteLookLabel,
        ),
        const ShortcutItem(
          keys: <String>[
            StringConstants.shortcutsSelectivePasteCtrlKey,
            StringConstants.shortcutsSelectivePasteCmdKey,
          ],
          label: StringConstants.shortcutsSelectivePasteLookLabel,
        ),
        const ShortcutItem(
          keys: <String>['Ctrl+E', 'Cmd+E'],
          label: FilmicDarkroomStrings.darkroomExportSaveLabel,
        ),
        const ShortcutItem(
          keys: <String>['Ctrl+Z', 'Cmd+Z'],
          label: StringConstants.shortcutsQuickUndoLabel,
        ),
        const ShortcutItem(
          keys: <String>['Ctrl+Shift+Z', 'Cmd+Shift+Z'],
          label: StringConstants.shortcutsRedoEditLabel,
        ),
        const ShortcutItem(
          keys: <String>['Del', 'Bksp'],
          label: StringConstants.shortcutsDarkroomTrashLabel,
        ),
        const ShortcutItem(keys: <String>['T'], label: 'Chemical Toner'),
        const ShortcutItem(keys: <String>['I'], label: 'Infrared Filter'),
        const ShortcutItem(keys: <String>['E'], label: 'Bleach Bypass'),
      ];

  static List<ShortcutItem> _manualDialItemsFor({
    required bool canControlAnyFocus,
    required bool canUseHorizonLevel,
  }) =>
      <ShortcutItem>[
        if (canControlAnyFocus) _focusActionItem,
        const ShortcutItem(
          keys: <String>['Z'],
          label: StringConstants.settingToastZebra,
        ),
        const ShortcutItem(
          keys: <String>['W'],
          label: StringConstants.proToolScopesLabel,
        ),
        const ShortcutItem(
          keys: <String>['P'],
          label: StringConstants.proToolFocusPeakingSemantics,
        ),
        if (canUseHorizonLevel) _horizonLevelItem,
        const ShortcutItem(
          keys: <String>[StringConstants.shortcutsCornerHistogramKey],
          label: StringConstants.shortcutsCornerHistogramLabel,
        ),
        const ShortcutItem(keys: <String>['G'], label: 'Ghost Overlay'),
        const ShortcutItem(keys: <String>['M'], label: 'Blend Mode'),
        const ShortcutItem(
          keys: <String>['A'],
          label: StringConstants.deckPanelTitleAspectPicker,
        ),
        const ShortcutItem(
          keys: <String>['X'],
          label: FilmicFilmLabStrings.opticsDesqueezeLabel,
        ),
        const ShortcutItem(
          keys: <String>['+', '-'],
          label: StringConstants.shortcutsZoomInOutLabel,
        ),
        const ShortcutItem(
          keys: <String>['0'],
          label: StringConstants.shortcutsZoomResetLabel,
        ),
        const ShortcutItem(keys: <String>['Up', 'Right'], label: 'Dial Up'),
        const ShortcutItem(keys: <String>['Down', 'Left'], label: 'Dial Down'),
        const ShortcutItem(keys: <String>['Bksp', 'Del'], label: 'Reset Dial'),
      ];

  static ({
    bool canControlAnyFocus,
    bool canUseHorizonLevel,
    bool canUseRawCaptureModes,
    bool canToggleBayerRawBench,
  }) _resolveCapabilities(BuildContext context) {
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() ==
        null) {
      return (
        canControlAnyFocus: true,
        canUseHorizonLevel: true,
        canUseRawCaptureModes: true,
        canToggleBayerRawBench: kDebugMode,
      );
    }
    final state = ProviderScope.containerOf(context, listen: false)
        .read(filmicStudioControllerProvider);
    return (
      canControlAnyFocus: state.canControlAnyFocus,
      canUseHorizonLevel: state.canUseHorizonLevel,
      canUseRawCaptureModes: state.canUseRawCaptureModes,
      canToggleBayerRawBench: state.canToggleBayerRawBench,
    );
  }

  static void _dismiss(BuildContext context) =>
      Navigator.of(context, rootNavigator: true).pop();

  @override
  Widget build(BuildContext context) {
    void dismiss() => _dismiss(context);
    return CallbackShortcuts(
      bindings: <ShortcutActivator, VoidCallback>{
        const SingleActivator(LogicalKeyboardKey.escape): dismiss,
        const SingleActivator(
          LogicalKeyboardKey.f1,
          includeRepeats: false,
        ): dismiss,
        const SingleActivator(
          LogicalKeyboardKey.slash,
          shift: true,
          includeRepeats: false,
        ): dismiss,
        const SingleActivator(
          LogicalKeyboardKey.question,
          includeRepeats: false,
        ): dismiss,
        const SingleActivator(
          LogicalKeyboardKey.question,
          shift: true,
          includeRepeats: false,
        ): dismiss,
      },
      child: Focus(
        autofocus: true,
        child: Dialog(
          backgroundColor: Colors.transparent,
          insetPadding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space16,
            vertical: LayoutConstants.space24,
          ),
          child: Center(
            child: Container(
              constraints: const BoxConstraints(
                maxWidth: LayoutConstants.tabletControlDeckMaxWidth,
                maxHeight: LayoutConstants.shortcutsOverlayMaxHeight,
              ),
              decoration: BoxDecoration(
                color: FilmicColors.dialDeckSurface,
                borderRadius: BorderRadius.circular(
                  LayoutConstants.radiusViewfinder,
                ),
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  _buildHeader(context),
                  _buildSectionsScrollable(context),
                  _buildFooter(),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  static const List<ShortcutItem> _speedKeyItems = <ShortcutItem>[
    ShortcutItem(
      keys: <String>[StringConstants.shortcutsSpeedKeysRow1Key],
      label: StringConstants.shortcutsSpeedKeysRow1Label,
    ),
    ShortcutItem(
      keys: <String>[StringConstants.shortcutsSpeedKeysRow2Key],
      label: StringConstants.shortcutsSpeedKeysRow2Label,
    ),
    ShortcutItem(
      keys: <String>[StringConstants.shortcutsSpeedKeysRow3Key],
      label: StringConstants.shortcutsSpeedKeysRow3Label,
    ),
    ShortcutItem(
      keys: <String>[StringConstants.shortcutsSpeedKeysFineKey],
      label: StringConstants.shortcutsSpeedKeysFineLabel,
    ),
    ShortcutItem(
      keys: <String>[StringConstants.shortcutsSpeedKeysResetKey],
      label: StringConstants.shortcutsSpeedKeysResetLabel,
    ),
  ];

  Widget _buildSectionsScrollable(BuildContext context) {
    final caps = _resolveCapabilities(context);
    final navSection = _buildSection(
      title: StringConstants.shortcutsNavSection,
      items: _workspaceNavigationItems,
    );
    final captureSection = _buildSection(
      title: StringConstants.shortcutsCaptureSection,
      items: _captureDriveItemsFor(
        canUseRawCaptureModes: caps.canUseRawCaptureModes,
      ),
    );
    final speedKeysSection = _buildSection(
      title: StringConstants.shortcutsSpeedKeysSection,
      items: _speedKeyItems,
    );
    final recipeSection = _buildSection(
      title: StringConstants.shortcutsRecipeSection,
      items: _filmRecipeItemsFor(
        canToggleBayerRawBench: caps.canToggleBayerRawBench,
      ),
    );
    final dialsSection = _buildSection(
      title: StringConstants.shortcutsDialsSection,
      items: _manualDialItemsFor(
        canControlAnyFocus: caps.canControlAnyFocus,
        canUseHorizonLevel: caps.canUseHorizonLevel,
      ),
    );

    return Flexible(
      child: VerticalEdgeFadeMask(
        child: RawScrollbar(
          controller: _scrollController,
          thumbColor: FilmicColors.silverHalidePrimary.withValues(
            alpha: LayoutConstants.scrollbarThumbAlpha,
          ),
          radius: const Radius.circular(LayoutConstants.radiusSharp),
          thickness: LayoutConstants.scrollbarThickness,
          thumbVisibility: true,
          child: LayoutBuilder(
            builder: (context, constraints) {
              final useTwoColumns = constraints.maxWidth >=
                  FilmicShortcutsOverlay._twoColumnBreakpointWidth;
              return SingleChildScrollView(
                controller: _scrollController,
                primary: false,
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space20,
                  vertical: LayoutConstants.space8,
                ),
                child: useTwoColumns
                    ? Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                navSection,
                                const SizedBox(height: LayoutConstants.space20),
                                captureSection,
                                const SizedBox(height: LayoutConstants.space20),
                                speedKeysSection,
                              ],
                            ),
                          ),
                          const SizedBox(width: LayoutConstants.space24),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                recipeSection,
                                const SizedBox(height: LayoutConstants.space20),
                                dialsSection,
                              ],
                            ),
                          ),
                        ],
                      )
                    : Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          navSection,
                          const SizedBox(height: LayoutConstants.space20),
                          captureSection,
                          const SizedBox(height: LayoutConstants.space20),
                          speedKeysSection,
                          const SizedBox(height: LayoutConstants.space20),
                          recipeSection,
                          const SizedBox(height: LayoutConstants.space20),
                          dialsSection,
                        ],
                      ),
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _buildHeader(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space20,
        LayoutConstants.space12,
        LayoutConstants.space12,
        LayoutConstants.space4,
      ),
      child: Row(
        children: <Widget>[
          const HudAuxiliaryVectorIcon(
            kind: HudAuxiliaryVectorKind.keyboard,
            size: LayoutConstants.settingsIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(
            child: Text(
              StringConstants.shortcutsOverlayTitle,
              style: FilmicTheme.bodyMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          Tooltip(
            message: StringConstants.shortcutsDismissLabel,
            child: InkWell(
              key: FilmicViewfinderKeys.shortcutsOverlayCloseButton,
              customBorder: const CircleBorder(),
              onTap: () => _dismiss(context),
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minWidth: LayoutConstants.minTouchTargetSize,
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: const Center(
                  child: HudAuxiliaryVectorIcon(
                    kind: HudAuxiliaryVectorKind.close,
                    size: LayoutConstants.settingsIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildSection({
    required String title,
    required List<ShortcutItem> items,
  }) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Text(
          title,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: FilmicColors.seleniumSecondary,
            fontWeight: FontWeight.w700,
            letterSpacing: LayoutConstants.shortcutsSectionLetterSpacing,
          ),
        ),
        const SizedBox(height: LayoutConstants.space8),
        for (final item in items) _buildRow(item),
      ],
    );
  }

  Widget _buildRow(ShortcutItem item) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: LayoutConstants.space4),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              item.label,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Flexible(
            child: Wrap(
              alignment: WrapAlignment.end,
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: LayoutConstants.space4,
              runSpacing: LayoutConstants.space2,
              children: <Widget>[
                for (final keyText in item.keys) _buildKeyBadge(keyText),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildKeyBadge(String keyText) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
        vertical: LayoutConstants.space2,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.silverHalidePrimary.withValues(
          alpha: LayoutConstants.borderlessActionChipRestingAlpha,
        ),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      ),
      child: Text(
        keyText,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.seleniumSecondary,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }

  Widget _buildFooter() {
    return const Padding(
      padding: EdgeInsets.fromLTRB(
        LayoutConstants.space20,
        LayoutConstants.space8,
        LayoutConstants.space20,
        LayoutConstants.space14,
      ),
      child: Text(
        StringConstants.shortcutsPausedNotice,
        style: FilmicTheme.microEngravedStyle,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
      ),
    );
  }
}
