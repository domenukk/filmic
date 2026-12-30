import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../services/filmic_bridge_grading_tools.dart';
import '../../services/filmic_bridge_service.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_canvas_tool_overlay.dart';

/// Optional callback hook for testing 1-tap `Auto Dust` without native FFI.
typedef AutoDustDetector =
    Future<List<SpotHealStroke>> Function(
      Uint8List photoBytes,
      List<SpotHealStroke> existingStrokes,
    );

/// Optional Layer-1 Undo-integrated Auto Dust solver callback returning the
/// count of newly added dust spot heal strokes (`null` on error/unavailable).
typedef Layer1AutoDustSolver = Future<int?> Function();

const String _singleSpotSuffix = 'spot';
const String _pluralSpotsSuffix = 'spots';
const String _addedCountPrefix = '+';
const double _spotRadiusDialStep = 0.004;
const double _spotFeatherDialStep = 0.02;

/// Non-destructive Object / Spot Removal (`Heal` & `Clone` + 1-tap `Auto Dust`)
/// controls embedded in `GrainAndOpticsPanel`.
class SpotHealRetouchSection extends StatefulWidget {
  const SpotHealRetouchSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.photoBytes,
    this.toolNotifier,
    this.autoDustDetector,
    this.onAutoSolveDust,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final Uint8List? photoBytes;
  final ValueNotifier<FilmLabCanvasToolState>? toolNotifier;
  final AutoDustDetector? autoDustDetector;
  final Layer1AutoDustSolver? onAutoSolveDust;

  @override
  State<SpotHealRetouchSection> createState() => _SpotHealRetouchSectionState();
}

class _SpotHealRetouchSectionState extends State<SpotHealRetouchSection> {
  bool _isDetectingDust = false;
  String? _autoDustStatus;

  ValueNotifier<FilmLabCanvasToolState> get _notifier =>
      widget.toolNotifier ?? filmLabCanvasToolNotifier;

  static String _formatAddedSpotsStatus(int count) {
    final suffix = count == 1 ? _singleSpotSuffix : _pluralSpotsSuffix;
    return '$_addedCountPrefix$count $suffix';
  }

  Future<void> _runAutoDust() async {
    if (_isDetectingDust) {
      return;
    }
    final bytes = widget.photoBytes;
    if ((bytes == null || bytes.isEmpty) && widget.onAutoSolveDust == null) {
      return;
    }
    final remainingBudget =
        GradingToolsBounds.maxSpotHealStrokes - widget.recipe.spotHeals.length;
    if (remainingBudget <= 0) {
      return;
    }
    setState(() {
      _isDetectingDust = true;
      _autoDustStatus = null;
    });
    try {
      if (widget.autoDustDetector == null && widget.onAutoSolveDust != null) {
        final addedCount = await widget.onAutoSolveDust!();
        if (!mounted || addedCount == null) {
          return;
        }
        setState(
          () => _autoDustStatus = addedCount <= 0
              ? GradingToolsStrings.autoDustNoneFoundStatus
              : _formatAddedSpotsStatus(addedCount),
        );
        return;
      }
      if (bytes == null || bytes.isEmpty) {
        return;
      }
      List<SpotHealStroke> detected = const <SpotHealStroke>[];
      if (widget.autoDustDetector != null) {
        detected = await widget.autoDustDetector!(
          bytes,
          widget.recipe.spotHeals,
        );
      } else if (FilmicBridgeService.isInitialized) {
        detected = await const FilmicBridgeService().detectSensorDustSpots(
          photoBytes: bytes,
          existingStrokes: widget.recipe.spotHeals,
          maxNewSpots: remainingBudget.clamp(
            1,
            GradingToolsBounds.defaultMaxAutoDustSpots,
          ),
        );
      }
      if (!mounted) {
        return;
      }
      if (detected.isEmpty) {
        setState(
          () => _autoDustStatus = GradingToolsStrings.autoDustNoneFoundStatus,
        );
        return;
      }
      final added = detected.take(remainingBudget).toList(growable: false);
      final merged = <SpotHealStroke>[...widget.recipe.spotHeals, ...added];
      widget.onUpdateRecipe(widget.recipe.copyWith(spotHeals: merged));
      setState(() => _autoDustStatus = _formatAddedSpotsStatus(added.length));
    } on Object catch (err) {
      debugPrint('Auto Dust detection failed: $err');
    } finally {
      if (mounted) {
        setState(() => _isDetectingDust = false);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final notifier = _notifier;
    final recipe = widget.recipe;
    final hasPhotoInput =
        (widget.photoBytes != null && widget.photoBytes!.isNotEmpty) ||
        widget.onAutoSolveDust != null;
    final canAutoDust =
        hasPhotoInput &&
        recipe.spotHeals.length < GradingToolsBounds.maxSpotHealStrokes;

    return ValueListenableBuilder<FilmLabCanvasToolState>(
      valueListenable: notifier,
      builder: (context, toolState, _) {
        final isActive = toolState.mode == FilmLabCanvasToolMode.spotHeal;
        final spotCount = recipe.spotHeals.length;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Padding(
              padding: const EdgeInsets.fromLTRB(
                LayoutConstants.space12,
                LayoutConstants.space8,
                LayoutConstants.space12,
                LayoutConstants.space4,
              ),
              child: Row(
                children: <Widget>[
                  Expanded(
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        Flexible(
                          child: Text(
                            GradingToolsStrings.objectRemovalHeader,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: FilmicColors.seleniumSecondary,
                              letterSpacing:
                                  LayoutConstants.sectionHeaderLetterSpacing,
                            ),
                          ),
                        ),
                        if (spotCount > 0) ...<Widget>[
                          const SizedBox(width: LayoutConstants.space6),
                          Text(
                            '$spotCount',
                            key: GradingToolsKeys.spotHealCountReadout,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: FilmicColors.brassDialAccent,
                              fontWeight: FontWeight.w700,
                              fontFeatures: const <FontFeature>[
                                FontFeature.tabularFigures(),
                              ],
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  InkWell(
                    key: GradingToolsKeys.spotHealToggleButton,
                    canRequestFocus: false,
                    borderRadius: BorderRadius.circular(
                      LayoutConstants.radiusPill,
                    ),
                    onTap: () => notifier.value = toolState.copyWith(
                      mode: isActive
                          ? FilmLabCanvasToolMode.none
                          : FilmLabCanvasToolMode.spotHeal,
                      clearSelectedSpotIndex: true,
                    ),
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minHeight: LayoutConstants.minTouchTargetSize,
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space6,
                          vertical: LayoutConstants.space6,
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            SpotHealVectorIcon(
                              size: LayoutConstants.inlineIconSize,
                              color: isActive
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.seleniumSecondary,
                            ),
                            const SizedBox(width: LayoutConstants.space4),
                            Text(
                              isActive
                                  ? GradingToolsStrings.retouchActiveLabel
                                  : GradingToolsStrings.retouchOnPhotoLabel,
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: isActive
                                    ? FilmicColors.brassDialAccent
                                    : FilmicColors.seleniumSecondary,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space12,
              ),
              child: Wrap(
                spacing: LayoutConstants.space8,
                runSpacing: LayoutConstants.space2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: <Widget>[
                  _buildModeTab(
                    key: GradingToolsKeys.spotHealModeHeal,
                    label: GradingToolsStrings.modeHealLabel,
                    mode: SpotHealMode.heal,
                    toolState: toolState,
                    notifier: notifier,
                  ),
                  _buildModeTab(
                    key: GradingToolsKeys.spotHealModeClone,
                    label: GradingToolsStrings.modeCloneLabel,
                    mode: SpotHealMode.clone,
                    toolState: toolState,
                    notifier: notifier,
                  ),
                  Semantics(
                    button: true,
                    enabled: canAutoDust && !_isDetectingDust,
                    label: GradingToolsStrings.autoDustTooltip,
                    child: InkWell(
                      key: GradingToolsKeys.autoDustButton,
                      canRequestFocus: false,
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                      onTap: canAutoDust && !_isDetectingDust
                          ? () => unawaited(_runAutoDust())
                          : null,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minHeight: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space6,
                            vertical: LayoutConstants.space6,
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              if (_isDetectingDust)
                                const SizedBox(
                                  width: LayoutConstants.inlineIconSize,
                                  height: LayoutConstants.inlineIconSize,
                                  child: CircularProgressIndicator(
                                    strokeWidth:
                                        LayoutConstants.fineProgressStroke,
                                    color: FilmicColors.brassDialAccent,
                                  ),
                                )
                              else
                                AutoDustVectorIcon(
                                  size: LayoutConstants.inlineIconSize,
                                  color: canAutoDust
                                      ? FilmicColors.seleniumSecondary
                                      : FilmicColors.engravingMuted,
                                ),
                              const SizedBox(width: LayoutConstants.space4),
                              Text(
                                GradingToolsStrings.autoDustLabel,
                                style: FilmicTheme.microEngravedStyle.copyWith(
                                  color: canAutoDust
                                      ? FilmicColors.seleniumSecondary
                                      : FilmicColors.engravingMuted,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                  if (spotCount > 0) ...<Widget>[
                    InkWell(
                      key: GradingToolsKeys.spotHealUndoButton,
                      canRequestFocus: false,
                      onTap: () {
                        final list = List<SpotHealStroke>.of(recipe.spotHeals)
                          ..removeLast();
                        widget.onUpdateRecipe(recipe.copyWith(spotHeals: list));
                        notifier.value = toolState.copyWith(
                          clearSelectedSpotIndex: true,
                        );
                      },
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minHeight: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space6,
                            vertical: LayoutConstants.space6,
                          ),
                          child: Center(
                            widthFactor: 1.0,
                            child: Text(
                              GradingToolsStrings.undoSpotLabel,
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: FilmicColors.seleniumSecondary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                    InkWell(
                      key: GradingToolsKeys.spotHealClearButton,
                      canRequestFocus: false,
                      onTap: () {
                        widget.onUpdateRecipe(
                          recipe.copyWith(spotHeals: const <SpotHealStroke>[]),
                        );
                        notifier.value = toolState.copyWith(
                          clearSelectedSpotIndex: true,
                        );
                      },
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minHeight: LayoutConstants.minTouchTargetSize,
                        ),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space6,
                            vertical: LayoutConstants.space6,
                          ),
                          child: Center(
                            widthFactor: 1.0,
                            child: Text(
                              GradingToolsStrings.clearSpotsLabel,
                              style: FilmicTheme.microEngravedStyle.copyWith(
                                color: FilmicColors.seleniumSecondary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ],
                  if (_autoDustStatus != null)
                    Text(
                      _autoDustStatus!,
                      key: GradingToolsKeys.autoDustStatusReadout,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                        fontFeatures: const <FontFeature>[
                          FontFeature.tabularFigures(),
                        ],
                      ),
                    ),
                ],
              ),
            ),
            FilmicDialRowPadding(
              verticalPadding: 0.0,
              child: TactileDialRow(
                dialKey: GradingToolsKeys.spotHealSizeDial,
                label: GradingToolsStrings.brushSizeLabel,
                iconKind: DialParameterIconKind.vignette,
                value: toolState.spotRadius,
                min: GradingToolsBounds.minSpotRadius,
                max: GradingToolsBounds.maxSpotRadius,
                step: _spotRadiusDialStep,
                defaultValue: GradingToolsBounds.defaultSpotRadius,
                accentColor:
                    (toolState.spotRadius -
                                GradingToolsBounds.defaultSpotRadius)
                            .abs() >
                        LayoutConstants.fineFloatComparisonEpsilon
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.silverHalidePrimary,
                formatted: DialReadoutFormat.percent(toolState.spotRadius),
                formatValue: DialReadoutFormat.percent,
                onChanged: (val) =>
                    notifier.value = toolState.copyWith(spotRadius: val),
              ),
            ),
            FilmicDialRowPadding(
              verticalPadding: 0.0,
              child: TactileDialRow(
                dialKey: GradingToolsKeys.spotHealFeatherDial,
                label: GradingToolsStrings.brushFeatherLabel,
                iconKind: DialParameterIconKind.clarity,
                value: toolState.spotFeather,
                min: 0.0,
                max: 1.0,
                step: _spotFeatherDialStep,
                defaultValue: GradingToolsBounds.defaultSpotFeather,
                accentColor:
                    (toolState.spotFeather -
                                GradingToolsBounds.defaultSpotFeather)
                            .abs() >
                        LayoutConstants.fineFloatComparisonEpsilon
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.silverHalidePrimary,
                formatted: DialReadoutFormat.percent(toolState.spotFeather),
                formatValue: DialReadoutFormat.percent,
                onChanged: (val) =>
                    notifier.value = toolState.copyWith(spotFeather: val),
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(
                LayoutConstants.space12,
                0.0,
                LayoutConstants.space12,
                LayoutConstants.space6,
              ),
              child: Text(
                GradingToolsStrings.spotsNonDestructiveNote,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _buildModeTab({
    required Key key,
    required String label,
    required SpotHealMode mode,
    required FilmLabCanvasToolState toolState,
    required ValueNotifier<FilmLabCanvasToolState> notifier,
  }) {
    final isSelected = toolState.spotMode == mode;
    return InkWell(
      key: key,
      canRequestFocus: false,
      onTap: () {
        notifier.value = toolState.copyWith(spotMode: mode);
        final idx = toolState.selectedSpotIndex;
        if (idx != null && idx >= 0 && idx < widget.recipe.spotHeals.length) {
          final updated = List<SpotHealStroke>.of(widget.recipe.spotHeals);
          updated[idx] = updated[idx].copyWith(mode: mode);
          widget.onUpdateRecipe(widget.recipe.copyWith(spotHeals: updated));
        }
      },
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space4,
            vertical: LayoutConstants.space6,
          ),
          child: Center(
            widthFactor: 1.0,
            child: FilmicTallyChoice(
              isSelected: isSelected,
              child: FilmicTallyChoice.text(label, isSelected: isSelected),
            ),
          ),
        ),
      ),
    );
  }
}
