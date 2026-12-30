import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';

/// Collapsible borderless Darkroom frame template & imprint SVG icon bar.
class DarkroomFrameStyleBar extends StatelessWidget {
  const DarkroomFrameStyleBar({
    super.key,
    required this.studioState,
    required this.controller,
  });

  static const double _presetIconSize = LayoutConstants.menuIconSize;
  static const double _fieldIconSize = LayoutConstants.inlineIconSize;

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final frameConfig = controller.effectivePhotoFrameConfig;
    return Container(
      key: FilmicDarkroomKeys.darkroomFrameStyleBar,
      color: Colors.transparent,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
        vertical: LayoutConstants.space4,
      ),
      child: HorizontalEdgeFadeMask(
        stops: LayoutConstants.horizontalEdgeFadeShaderStops,
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          primary: false,
          physics: const BouncingScrollPhysics(),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.center,
            children: <Widget>[
              for (final preset in PhotoFramePreset.values)
                _FrameIconTile(
                  buttonKey: FilmicDarkroomKeys.darkroomFramePreset(
                    preset.name,
                  ),
                  semanticsLabel: preset.label,
                  isSelected: frameConfig.preset == preset,
                  showActiveTally:
                      frameConfig.preset == preset &&
                      preset != PhotoFramePreset.off,
                  onTap: () => controller.setPhotoFramePreset(preset),
                  icon: PhotoFramePresetVectorIcon(
                    preset: preset,
                    size: _presetIconSize,
                    isActive: frameConfig.preset == preset,
                    color: frameConfig.preset == preset
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
              if (frameConfig.isEnabled) ...<Widget>[
                const SizedBox(width: LayoutConstants.space4),
                _FrameIconTile(
                  buttonKey: FilmicDarkroomKeys.darkroomFrameFieldFilmSim,
                  semanticsLabel:
                      FilmicDarkroomStrings.frameFieldFilmSimTooltip,
                  isSelected: frameConfig.showFilmSimulation,
                  showActiveTally: frameConfig.showFilmSimulation,
                  onTap: () => controller.setPhotoFrameShowFilmSimulation(
                    !frameConfig.showFilmSimulation,
                  ),
                  icon: FilmicBrandMarkVectorIcon(
                    size: _fieldIconSize,
                    color: frameConfig.showFilmSimulation
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
                _FrameIconTile(
                  buttonKey: FilmicDarkroomKeys.darkroomFrameFieldExif,
                  semanticsLabel: FilmicDarkroomStrings.frameFieldExifTooltip,
                  isSelected: frameConfig.showExposureMetadata,
                  showActiveTally: frameConfig.showExposureMetadata,
                  onTap: () => controller.setPhotoFrameShowExposureMetadata(
                    !frameConfig.showExposureMetadata,
                  ),
                  icon: ApertureIrisIcon(
                    size: _fieldIconSize,
                    color: frameConfig.showExposureMetadata
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
                _FrameIconTile(
                  buttonKey: FilmicDarkroomKeys.darkroomFrameFieldCaption,
                  semanticsLabel:
                      FilmicDarkroomStrings.frameFieldCaptionTooltip,
                  isSelected: frameConfig.showCaptionLabel,
                  showActiveTally: frameConfig.showCaptionLabel,
                  onTap: () => controller.setPhotoFrameShowCaptionLabel(
                    !frameConfig.showCaptionLabel,
                  ),
                  icon: CalendarRollHashVectorIcon(
                    size: _fieldIconSize,
                    color: frameConfig.showCaptionLabel
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _FrameIconTile extends StatelessWidget {
  const _FrameIconTile({
    required this.buttonKey,
    required this.semanticsLabel,
    required this.isSelected,
    required this.showActiveTally,
    required this.icon,
    required this.onTap,
  });

  final Key buttonKey;
  final String semanticsLabel;
  final bool isSelected;
  final bool showActiveTally;
  final Widget icon;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel,
      excludeSemantics: true,
      onTap: onTap,
      child: Tooltip(
        message: semanticsLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: SizedBox.square(
            dimension: LayoutConstants.minTouchTargetSize,
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                icon,
                const SizedBox(height: LayoutConstants.proToolsTallyGap),
                FilmicBrassTally(isActive: showActiveTally),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
