import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/api.dart';
import '../../state/filmic_controller.dart';
import '../viewfinder/viewfinder_canvas.dart';
import '../viewfinder/viewfinder_plate.dart';
import 'film_stock_carousel.dart';
import 'grain_and_optics_panel.dart';
import 'hsl_color_mixer_panel.dart';
import 'raw_sensor_panel.dart';
import 'tone_curves_panel.dart';

/// Phone-first Film Lab view:
/// - Top bar with `← Camera` back button, active stock name, `A/B` split, and `Reset`
/// - Upper half: Large live viewfinder preview
/// - Middle: Single-line category tabs (`Stocks`, `Tone`, `Color`, `Split`, `Grain`, `Sensor`)
/// - Lower half: Compact, understated parameter controls
class FilmLabWorkspace extends ConsumerWidget {
  const FilmLabWorkspace({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildTopBar(studioState, controller),
        Expanded(
          flex: 11,
          child: switch (studioState.liveFrame) {
            final LiveViewfinderFrame frame => ViewfinderCanvas(
                gradedBmpBytes: frame.gradedBmpBytes,
                ungradedBmpBytes: frame.ungradedBmpBytes,
                gridMode: ViewfinderGridMode.none,
                lensPreset: studioState.lensPreset,
                splitCompareEnabled: studioState.splitCompareEnabled,
                splitCompareRatio: studioState.splitCompareRatio,
                falseColorEnabled: studioState.activeRecipe.falseColorEnabled,
                focusDistanceM: studioState.focusDistanceM,
                focusSharpnessScore: frame.scopes.focusSharpnessScore,
                stockCode: studioState.activeStockPreset.code,
                stockName: studioState.activeStockPreset.name,
                onUpdateSplitRatio: controller.setSplitCompareRatio,
              ),
            null => ViewfinderPlate.forLiveState(
                studioState,
                onRetry: controller.connectLiveCamera,
              ),
          },
        ),
        _buildSectionTabs(studioState, controller),
        const Divider(height: 1),
        Expanded(
          flex: 10,
          child: SingleChildScrollView(
            child: _buildActiveSectionBody(studioState, controller),
          ),
        ),
      ],
    );
  }

  Widget _buildTopBar(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return Container(
      height: LayoutConstants.topTelemetryPlateHeight,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space10),
      child: Row(
        children: <Widget>[
          InkWell(
            key: const Key('workspace_nav_viewfinder'),
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => controller.selectWorkspace(WorkspaceTab.viewfinder),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space4,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const Icon(
                    Icons.arrow_back_ios_new,
                    size: 13.0,
                    color: FilmicColors.silverHalidePrimary,
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  Text(
                    'Camera',
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                    ),
                  ),
                ],
              ),
            ),
          ),
          Expanded(
            child: Text(
              studioState.activeStockPreset.name,
              textAlign: TextAlign.center,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.bodyMonoStyle.copyWith(
                color: FilmicColors.brassDialAccent,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          InkWell(
            key: const Key('film_lab_toggle_split_button'),
            onTap: controller.toggleSplitCompare,
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space4,
              ),
              child: Text(
                'A/B',
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: studioState.splitCompareEnabled
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                  fontWeight: studioState.splitCompareEnabled
                      ? FontWeight.w600
                      : FontWeight.w400,
                ),
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space4),
          InkWell(
            key: const Key('reset_recipe_button'),
            onTap: controller.resetRecipeToActiveStockDefault,
            child: const Padding(
              padding: EdgeInsets.symmetric(
                horizontal: LayoutConstants.space6,
                vertical: LayoutConstants.space4,
              ),
              child: Text(
                'Reset',
                style: FilmicTheme.microEngravedStyle,
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space6),
          InkWell(
            key: const Key('workspace_nav_diagnostics'),
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => controller.selectWorkspace(WorkspaceTab.diagnostics),
            child: const Padding(
              padding: EdgeInsets.all(LayoutConstants.space4),
              child: Icon(
                Icons.settings_outlined,
                size: 16.0,
                color: FilmicColors.seleniumSecondary,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildSectionTabs(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return SizedBox(
      height: 36.0,
      child: Row(
        children: <Widget>[
          for (final section in FilmLabSection.values)
            Expanded(
              child: InkWell(
                key: Key('film_lab_section_${section.code}'),
                onTap: () => controller.selectFilmLabSection(section),
                child: Container(
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    border: Border(
                      bottom: BorderSide(
                        color: studioState.activeFilmLabSection == section
                            ? FilmicColors.brassDialAccent
                            : Colors.transparent,
                        width: LayoutConstants.activeIndicatorThickness,
                      ),
                    ),
                  ),
                  child: Text(
                    section.title,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: studioState.activeFilmLabSection == section
                          ? FilmicColors.silverHalidePrimary
                          : FilmicColors.seleniumSecondary,
                      fontWeight: studioState.activeFilmLabSection == section
                          ? FontWeight.w600
                          : FontWeight.w400,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildActiveSectionBody(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return switch (studioState.activeFilmLabSection) {
      FilmLabSection.filmStocks => FilmStockCatalogPanel(
          catalog: studioState.filmStockCatalog,
          activeStockId: studioState.activeStockId,
          customLutSummary: studioState.customLutSummary,
          recipe: studioState.activeRecipe,
          onUpdateGrainAmount: controller.setGrainAmount,
          onSelectStock: controller.selectFilmStock,
          onImportCustomCubeLut: controller.importCustomCubeLut,
          onClearCustomCubeLut: controller.clearCustomCubeLut,
          onImportCustomCubeLutFromFile: controller.importCustomCubeLutFromFile,
        ),
      FilmLabSection.toneCurves => ToneCurvesPanel(
          recipe: studioState.activeRecipe,
          curveSamples: studioState.toneCurveSamples,
          onUpdateRecipe: controller.updateRecipe,
        ),
      FilmLabSection.hslColorMixer => HslColorMixerPanel(
          recipe: studioState.activeRecipe,
          showSplitToningOnly: false,
          onUpdateRecipe: controller.updateRecipe,
        ),
      FilmLabSection.splitToning => HslColorMixerPanel(
          recipe: studioState.activeRecipe,
          showSplitToningOnly: true,
          onUpdateRecipe: controller.updateRecipe,
        ),
      FilmLabSection.grainAndOptics => GrainAndOpticsPanel(
          recipe: studioState.activeRecipe,
          onUpdateRecipe: controller.updateRecipe,
        ),
      FilmLabSection.rawSensorPreDemosaic => RawSensorPanel(
          recipe: studioState.activeRecipe,
          onUpdateRecipe: controller.updateRecipe,
        ),
    };
  }
}
