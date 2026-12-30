import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/film_format_gauge_enum.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../services/filmic_bridge_grading_tools.dart';
import '../../services/filmic_bridge_service.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'grain_and_optics_subsections.dart';

const double _filmGaugeIconSize = 12.0;

/// Physical film gate format selector (`Auto`, `8mm`, `Half`, `35mm`, `645`, `6×7`, `4×5`)
/// scaling emulsion silver-halide grain physics in Rust.
class FilmFormatGaugeSelectorRow extends StatelessWidget {
  const FilmFormatGaugeSelectorRow({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;

  @override
  Widget build(BuildContext context) {
    final selectedGauge = recipe.typedFilmFormatGauge;
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          SizedBox(
            width: LayoutConstants.opticsSelectorLabelWidth,
            child: Text(
              StringConstants.opticsFilmFormatLabel,
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle,
            ),
          ),
          Expanded(
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                padding: const EdgeInsets.only(
                  left: LayoutConstants.space2,
                  right: LayoutConstants.space12,
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    for (
                      var i = 0;
                      i < FilmFormatGaugeOption.values.length;
                      i++
                    ) ...<Widget>[
                      if (i > 0) const SizedBox(width: LayoutConstants.space4),
                      _buildGaugePill(
                        FilmFormatGaugeOption.values[i],
                        selectedGauge,
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildGaugePill(
    FilmFormatGaugeOption option,
    FilmFormatGaugeOption selectedGauge,
  ) {
    final isSelected = option == selectedGauge;
    final iconColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    return Semantics(
      button: true,
      selected: isSelected,
      label: '${StringConstants.opticsFilmFormatLabel}: ${option.label}',
      child: Tooltip(
        message: option.label,
        excludeFromSemantics: true,
        child: GrainAndOpticsOptionPill(
          pillKey: FilmicFilmLabKeys.filmFormatGauge(option.name),
          title: option.shortLabel,
          isSelected: isSelected,
          leadingIcon: AspectFrameVectorIcon.forFilmGauge(
            option,
            size: _filmGaugeIconSize,
            color: iconColor,
          ),
          onTap: () => onUpdateRecipe(recipe.withFilmFormatGauge(option)),
        ),
      ),
    );
  }
}

/// Broadcasts active video pinch-to-zoom, pan-drag, or `Zoom` slider scrubbing
/// so [PerspectiveAlignmentGridOverlay] appears transiently during framing and
/// hides immediately on release.
final ValueNotifier<bool> videoReframeAlignmentGridNotifier =
    ValueNotifier<bool>(false);

/// Optional callback hook for testing 1-tap `Auto Level` without native FFI.
typedef AutoGeometrySolver =
    Future<AutoGeometrySuggestion> Function(Uint8List photoBytes);

/// Optional Layer-1 Undo-integrated Auto Level solver returning the applied
/// `(horizonRollDeg, keystonePitch, confidence)` tuple, or `null` on failure.
typedef Layer1AutoLevelSolver =
    Future<({double horizonRollDeg, double keystonePitch, double confidence})?>
    Function();

const double _minRollChangeDeg = 0.08;
const double _minPitchChangeNorm = 0.01;

/// Crisp `1.5px` tilted reference-line icon with endpoint nodes for 2-point
/// `Draw Line` horizon/vertical leveling (distinct from [AutoLevelVectorIcon]).
class HorizonDrawLineVectorIcon extends StatelessWidget {
  const HorizonDrawLineVectorIcon({
    super.key,
    this.size = LayoutConstants.inlineIconSize,
    this.color = FilmicColors.seleniumSecondary,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: Size.square(size),
      painter: _HorizonDrawLineIconPainter(color: color),
    );
  }
}

class _HorizonDrawLineIconPainter extends CustomPainter {
  const _HorizonDrawLineIconPainter({required this.color});

  static const double _startXFrac = 0.16;
  static const double _startYFrac = 0.72;
  static const double _endXFrac = 0.84;
  static const double _endYFrac = 0.28;
  static const double _endpointRadiusFrac = 0.115;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final p0 = Offset(size.width * _startXFrac, size.height * _startYFrac);
    final p1 = Offset(size.width * _endXFrac, size.height * _endYFrac);
    final r = size.shortestSide * _endpointRadiusFrac;
    final delta = p1 - p0;
    final len = delta.distance;
    final strokePaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
      ..strokeCap = StrokeCap.round;
    if (len > 2.0 * r) {
      final dir = delta / len;
      canvas.drawLine(p0 + dir * r, p1 - dir * r, strokePaint);
    }
    canvas
      ..drawCircle(p0, r, strokePaint)
      ..drawCircle(p1, r, strokePaint);
  }

  @override
  bool shouldRepaint(covariant _HorizonDrawLineIconPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Horizon straighten (`-15°..+15°`) and vertical/horizontal perspective tilt (`-50%..+50%`)
/// tactile controls for photo and video grading with 1-tap `Auto Level`, interactive
/// 2-point `Draw Line`, and reset.
class HorizonAndKeystoneSubSection extends StatefulWidget {
  const HorizonAndKeystoneSubSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.isEditingPhoto = true,
    this.photoBytes,
    this.photoBytesAlreadyGraded = false,
    this.toolNotifier,
    this.autoGeometrySolver,
    this.onAutoSolveLevel,
  });

  static const String resetPerspectiveTooltip = 'Reset perspective';

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final bool isEditingPhoto;
  final Uint8List? photoBytes;
  final bool photoBytesAlreadyGraded;
  final ValueNotifier<FilmLabCanvasToolState>? toolNotifier;
  final AutoGeometrySolver? autoGeometrySolver;
  final Layer1AutoLevelSolver? onAutoSolveLevel;

  @override
  State<HorizonAndKeystoneSubSection> createState() =>
      _HorizonAndKeystoneSubSectionState();
}

class _HorizonAndKeystoneSubSectionState
    extends State<HorizonAndKeystoneSubSection> {
  bool _isSolvingAutoLevel = false;
  String? _statusNote;

  ValueNotifier<FilmLabCanvasToolState> get _notifier =>
      widget.toolNotifier ?? filmLabCanvasToolNotifier;

  static Color _perspectiveAccent(double value) =>
      value.abs() > LayoutConstants.fineFloatComparisonEpsilon
      ? FilmicColors.brassDialAccent
      : FilmicColors.silverHalidePrimary;

  Future<void> _runAutoLevel() async {
    if (_isSolvingAutoLevel) {
      return;
    }
    final bytes = widget.photoBytes;
    if ((bytes == null || bytes.isEmpty) && widget.onAutoSolveLevel == null) {
      return;
    }
    final prevRoll = widget.recipe.horizonRollDeg;
    final prevPitch = widget.recipe.keystonePitch;
    setState(() {
      _isSolvingAutoLevel = true;
      _statusNote = null;
    });
    try {
      if (widget.autoGeometrySolver == null &&
          widget.onAutoSolveLevel != null) {
        final solved = await widget.onAutoSolveLevel!();
        if (!mounted || solved == null) {
          return;
        }
        final changed =
            solved.confidence > 0.0 &&
            ((solved.horizonRollDeg - prevRoll).abs() >= _minRollChangeDeg ||
                (solved.keystonePitch - prevPitch).abs() >=
                    _minPitchChangeNorm);
        setState(
          () => _statusNote = changed
              ? DialReadoutFormat.signedTenthsDegrees(solved.horizonRollDeg)
              : GradingToolsStrings.autoLevelAlreadyLevelStatus,
        );
        return;
      }
      if (bytes == null || bytes.isEmpty) {
        return;
      }
      AutoGeometrySuggestion? suggestion;
      if (widget.autoGeometrySolver != null) {
        suggestion = await widget.autoGeometrySolver!(bytes);
      } else if (FilmicBridgeService.isInitialized) {
        suggestion = await const FilmicBridgeService()
            .estimateAutoHorizonAndKeystone(photoBytes: bytes);
      }
      if (!mounted) {
        return;
      }
      if (suggestion == null || suggestion.confidence <= 0.0) {
        setState(
          () => _statusNote = GradingToolsStrings.autoLevelAlreadyLevelStatus,
        );
        return;
      }
      final baseRoll = widget.photoBytesAlreadyGraded ? prevRoll : 0.0;
      final basePitch = widget.photoBytesAlreadyGraded ? prevPitch : 0.0;
      final nextRoll = (baseRoll + suggestion.horizonRollDeg).clamp(
        AppConstants.minHorizonRollDeg,
        AppConstants.maxHorizonRollDeg,
      );
      final nextPitch = (basePitch + suggestion.keystonePitch).clamp(
        AppConstants.minKeystoneTilt,
        AppConstants.maxKeystoneTilt,
      );
      final changed =
          (nextRoll - prevRoll).abs() >= _minRollChangeDeg ||
          (nextPitch - prevPitch).abs() >= _minPitchChangeNorm;
      if (!changed) {
        setState(
          () => _statusNote = GradingToolsStrings.autoLevelAlreadyLevelStatus,
        );
        return;
      }
      widget.onUpdateRecipe(
        widget.recipe.withHorizonRollDeg(nextRoll).withKeystonePitch(nextPitch),
      );
      setState(
        () => _statusNote = DialReadoutFormat.signedTenthsDegrees(nextRoll),
      );
    } on Object catch (err) {
      debugPrint('Auto Level failed: $err');
    } finally {
      if (mounted) {
        setState(() => _isSolvingAutoLevel = false);
      }
    }
  }

  Widget _buildHeaderRow() {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space8,
        LayoutConstants.space4,
        LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              FilmicFilmLabStrings.opticsPerspectiveHeader,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.seleniumSecondary,
                letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (widget.recipe.hasPerspectiveAdjustment)
            Semantics(
              button: true,
              label: HorizonAndKeystoneSubSection.resetPerspectiveTooltip,
              child: Tooltip(
                message: HorizonAndKeystoneSubSection.resetPerspectiveTooltip,
                excludeFromSemantics: true,
                preferBelow: false,
                child: InkWell(
                  key: FilmicFilmLabKeys.opticsResetPerspectiveButton,
                  canRequestFocus: false,
                  customBorder: const CircleBorder(),
                  onTap: () => widget.onUpdateRecipe(
                    widget.recipe.resetPerspectiveAndHorizon(),
                  ),
                  child: const SizedBox.square(
                    dimension: LayoutConstants.minTouchTargetSize,
                    child: Center(
                      child: ResetRecipeVectorIcon(
                        size: LayoutConstants.inlineIconSize,
                        color: FilmicColors.seleniumSecondary,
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

  Widget _buildQuickActionsRow() {
    final canAutoLevel =
        (widget.photoBytes != null && widget.photoBytes!.isNotEmpty) ||
        widget.onAutoSolveLevel != null;
    return ValueListenableBuilder<FilmLabCanvasToolState>(
      valueListenable: _notifier,
      builder: (context, toolState, _) {
        final isDrawingLine =
            toolState.mode == FilmLabCanvasToolMode.horizonLine;
        return Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space12,
          ),
          child: Wrap(
            spacing: LayoutConstants.space10,
            runSpacing: LayoutConstants.space2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: <Widget>[
              Semantics(
                button: true,
                enabled: canAutoLevel && !_isSolvingAutoLevel,
                label: GradingToolsStrings.autoLevelTooltip,
                child: InkWell(
                  key: GradingToolsKeys.autoLevelButton,
                  canRequestFocus: false,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  onTap: canAutoLevel && !_isSolvingAutoLevel
                      ? () => unawaited(_runAutoLevel())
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
                          if (_isSolvingAutoLevel)
                            const SizedBox(
                              width: LayoutConstants.inlineIconSize,
                              height: LayoutConstants.inlineIconSize,
                              child: CircularProgressIndicator(
                                strokeWidth: LayoutConstants.fineProgressStroke,
                                color: FilmicColors.brassDialAccent,
                              ),
                            )
                          else
                            AutoLevelVectorIcon(
                              size: LayoutConstants.inlineIconSize,
                              color: canAutoLevel
                                  ? FilmicColors.seleniumSecondary
                                  : FilmicColors.engravingMuted,
                            ),
                          const SizedBox(width: LayoutConstants.space4),
                          Text(
                            GradingToolsStrings.autoLevelLabel,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: canAutoLevel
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
              Semantics(
                button: true,
                selected: isDrawingLine,
                label: GradingToolsStrings.drawHorizonLineTooltip,
                child: InkWell(
                  key: GradingToolsKeys.drawHorizonLineButton,
                  canRequestFocus: false,
                  borderRadius: BorderRadius.circular(
                    LayoutConstants.radiusPill,
                  ),
                  onTap: () => _notifier.value = toolState.copyWith(
                    mode: isDrawingLine
                        ? FilmLabCanvasToolMode.none
                        : FilmLabCanvasToolMode.horizonLine,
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
                          HorizonDrawLineVectorIcon(
                            size: LayoutConstants.inlineIconSize,
                            color: isDrawingLine
                                ? FilmicColors.brassDialAccent
                                : FilmicColors.seleniumSecondary,
                          ),
                          const SizedBox(width: LayoutConstants.space4),
                          Text(
                            isDrawingLine
                                ? GradingToolsStrings.drawHorizonLineActiveLabel
                                : GradingToolsStrings.drawHorizonLineLabel,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: isDrawingLine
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
              ),
              if (_statusNote != null)
                Text(
                  _statusNote!,
                  key: GradingToolsKeys.autoLevelStatusReadout,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    fontFeatures: const <FontFeature>[
                      FontFeature.tabularFigures(),
                    ],
                  ),
                ),
            ],
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.isEditingPhoto) {
      return const SizedBox.shrink();
    }
    final recipe = widget.recipe;
    final onUpdateRecipe = widget.onUpdateRecipe;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildHeaderRow(),
        _buildQuickActionsRow(),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicFilmLabKeys.opticDialHorizonRoll,
            label: StringConstants.opticsHorizonLabel,
            iconKind: DialParameterIconKind.horizonLevel,
            value: recipe.horizonRollDeg,
            min: AppConstants.minHorizonRollDeg,
            max: AppConstants.maxHorizonRollDeg,
            step: LayoutConstants.horizonRollDialStepDeg,
            defaultValue: 0.0,
            accentColor: _perspectiveAccent(recipe.horizonRollDeg),
            showsAlignmentGridOnScrub: true,
            formatted: DialReadoutFormat.signedTenthsDegrees(
              recipe.horizonRollDeg,
            ),
            formatValue: DialReadoutFormat.signedTenthsDegrees,
            onChanged: (val) => onUpdateRecipe(recipe.withHorizonRollDeg(val)),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicFilmLabKeys.opticDialKeystonePitch,
            label: StringConstants.opticsVerticalTiltLabel,
            iconKind: DialParameterIconKind.verticalKeystone,
            value: recipe.keystonePitch,
            min: AppConstants.minKeystoneTilt,
            max: AppConstants.maxKeystoneTilt,
            step: LayoutConstants.keystoneTiltDialStep,
            defaultValue: 0.0,
            accentColor: _perspectiveAccent(recipe.keystonePitch),
            showsAlignmentGridOnScrub: true,
            formatted: DialReadoutFormat.signedPercent(recipe.keystonePitch),
            formatValue: DialReadoutFormat.signedPercent,
            onChanged: (val) => onUpdateRecipe(recipe.withKeystonePitch(val)),
          ),
        ),
        FilmicDialRowPadding(
          child: TactileDialRow(
            dialKey: FilmicFilmLabKeys.opticDialKeystoneYaw,
            label: StringConstants.opticsHorizontalTiltLabel,
            iconKind: DialParameterIconKind.horizontalKeystone,
            value: recipe.keystoneYaw,
            min: AppConstants.minKeystoneTilt,
            max: AppConstants.maxKeystoneTilt,
            step: LayoutConstants.keystoneTiltDialStep,
            defaultValue: 0.0,
            accentColor: _perspectiveAccent(recipe.keystoneYaw),
            showsAlignmentGridOnScrub: true,
            formatted: DialReadoutFormat.signedPercent(recipe.keystoneYaw),
            formatValue: DialReadoutFormat.signedPercent,
            onChanged: (val) => onUpdateRecipe(recipe.withKeystoneYaw(val)),
          ),
        ),
      ],
    );
  }
}

/// Architectural `6×6` straighten & plumb reference grid projected over the
/// framed image while actively scrubbing `Horizon`, `Vertical Tilt`,
/// `Horizontal Tilt`, or `Crop Zoom`.
class PerspectiveAlignmentGridOverlay extends StatelessWidget {
  const PerspectiveAlignmentGridOverlay({super.key});

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: RepaintBoundary(
        key: FilmicFilmLabKeys.filmLabPerspectiveGridOverlay,
        child: const CustomPaint(
          painter: _PerspectiveAlignmentGridPainter(),
          size: Size.infinite,
        ),
      ),
    );
  }
}

class _PerspectiveAlignmentGridPainter extends CustomPainter {
  const _PerspectiveAlignmentGridPainter();

  static const int _gridSubdivisions = 6;
  static const int _centerSubdivisionIndex = 3;
  static const double _minorLineAlpha = 0.24;
  static const double _centerAxisAlpha = 0.56;
  static const double _shadowLineAlpha = 0.34;
  static const double _minorStrokeWidth = 0.75;
  static const double _centerAxisStrokeWidth = 1.05;
  static const double _shadowStrokeWidth = 1.8;

  static final Paint _shadowPaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(alpha: _shadowLineAlpha)
    ..strokeWidth = _shadowStrokeWidth
    ..style = PaintingStyle.stroke;

  static final Paint _minorPaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: _minorLineAlpha,
    )
    ..strokeWidth = _minorStrokeWidth
    ..style = PaintingStyle.stroke;

  static final Paint _centerPaint = Paint()
    ..color = FilmicColors.brassDialAccent.withValues(alpha: _centerAxisAlpha)
    ..strokeWidth = _centerAxisStrokeWidth
    ..style = PaintingStyle.stroke;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    for (var i = 1; i < _gridSubdivisions; i++) {
      final frac = i / _gridSubdivisions;
      final x = size.width * frac;
      final y = size.height * frac;
      final isCenter = i == _centerSubdivisionIndex;
      final fgPaint = isCenter ? _centerPaint : _minorPaint;
      canvas
        ..drawLine(Offset(x, 0.0), Offset(x, size.height), _shadowPaint)
        ..drawLine(Offset(0.0, y), Offset(size.width, y), _shadowPaint)
        ..drawLine(Offset(x, 0.0), Offset(x, size.height), fgPaint)
        ..drawLine(Offset(0.0, y), Offset(size.width, y), fgPaint);
    }
  }

  @override
  bool shouldRepaint(covariant _PerspectiveAlignmentGridPainter oldDelegate) =>
      false;
}
