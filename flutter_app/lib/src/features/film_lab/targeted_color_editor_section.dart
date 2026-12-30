import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../services/haptic_service.dart';
import '../dials/tactile_dial_row.dart';
import 'film_lab_canvas_tool_overlay.dart';
import 'film_lab_interactive_edit_scope.dart';

/// Targeted point-color `OKLCH` Color Editor embedded inside the `Color`
/// tab (`HslColorMixerPanel`): pick up to 6 colors directly from the photo and
/// adjust Hue, Saturation, Lightness, Smoothness, Uniformity (skin-tone
/// evenness), and Show Selected Range isolation preview.
class TargetedColorEditorSection extends StatelessWidget {
  const TargetedColorEditorSection({
    super.key,
    required this.recipe,
    required this.onUpdateRecipe,
    this.toolNotifier,
  });

  final FilmRecipe recipe;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final ValueNotifier<FilmLabCanvasToolState>? toolNotifier;

  static Color _oklchToSrgb(double l, double c, double hueDeg) {
    final rad = hueDeg * math.pi / 180.0;
    final clampedL = l.clamp(0.26, 0.90);
    final clampedC = c.clamp(0.03, 0.24);
    final a = clampedC * math.cos(rad);
    final b = clampedC * math.sin(rad);
    // Approximate OKLab -> sRGB swatch preview for slice dots & spectrum bar.
    final lRoot = clampedL + 0.39633778 * a + 0.21580376 * b;
    final mRoot = clampedL - 0.10556135 * a - 0.06385417 * b;
    final sRoot = clampedL - 0.08948418 * a - 1.2914855 * b;
    final lc = lRoot * lRoot * lRoot;
    final mc = mRoot * mRoot * mRoot;
    final sc = sRoot * sRoot * sRoot;
    int toByte(double lin) {
      final clamped = lin.clamp(0.0, 1.0);
      final encoded = clamped <= 0.0031308
          ? 12.92 * clamped
          : 1.055 * math.pow(clamped, 1.0 / 2.4) - 0.055;
      return (encoded.clamp(0.0, 1.0) * 255.0).round();
    }

    return Color.fromARGB(
      255,
      toByte(4.0767417 * lc - 3.3077116 * mc + 0.23096993 * sc),
      toByte(-1.268438 * lc + 2.6097574 * mc - 0.3413194 * sc),
      toByte(-0.0041960864 * lc - 0.7034186 * mc + 1.7076147 * sc),
    );
  }

  static Color _swatchColorForSlice(TargetedColorSlice slice) => _oklchToSrgb(
    slice.targetLightness,
    slice.targetChroma,
    slice.targetHueDeg,
  );

  static Color _shiftedColorForSlice(TargetedColorSlice slice) {
    final shiftedHue = (slice.targetHueDeg + slice.hueShiftDeg) % 360.0;
    final shiftedC =
        (slice.targetChroma * (1.0 + slice.saturationDelta).clamp(0.0, 2.0));
    final shiftedL = (slice.targetLightness + slice.lightnessDelta * 0.22);
    return _oklchToSrgb(
      shiftedL,
      shiftedC,
      shiftedHue < 0.0 ? shiftedHue + 360.0 : shiftedHue,
    );
  }

  void _updateSlice(int index, TargetedColorSlice updated) {
    final list = List<TargetedColorSlice>.of(recipe.colorSlices);
    if (index < 0 || index >= list.length) {
      return;
    }
    list[index] = updated;
    onUpdateRecipe(recipe.copyWith(colorSlices: list));
  }

  void _removeSlice(ValueNotifier<FilmLabCanvasToolState> notifier, int index) {
    final list = List<TargetedColorSlice>.of(recipe.colorSlices);
    if (index < 0 || index >= list.length) {
      return;
    }
    list.removeAt(index);
    onUpdateRecipe(recipe.copyWith(colorSlices: list));
    final nextIdx = list.isEmpty ? 0 : index.clamp(0, list.length - 1);
    notifier.value = notifier.value.copyWith(selectedSliceIndex: nextIdx);
  }

  @override
  Widget build(BuildContext context) {
    final notifier = toolNotifier ?? filmLabCanvasToolNotifier;
    return ValueListenableBuilder<FilmLabCanvasToolState>(
      valueListenable: notifier,
      builder: (context, toolState, _) {
        final isPicking =
            toolState.mode == FilmLabCanvasToolMode.colorSlicePicker;
        final slices = recipe.colorSlices;
        final selectedIndex = slices.isEmpty
            ? 0
            : toolState.selectedSliceIndex.clamp(0, slices.length - 1);
        final activeSlice = slices.isEmpty ? null : slices[selectedIndex];

        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Padding(
              padding: const EdgeInsets.fromLTRB(
                LayoutConstants.space12,
                LayoutConstants.space4,
                LayoutConstants.space4,
                0.0,
              ),
              child: Row(
                children: <Widget>[
                  Expanded(
                    child: Text(
                      GradingToolsStrings.targetedColorHeader,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                        letterSpacing:
                            LayoutConstants.sectionHeaderLetterSpacing,
                      ),
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  if (activeSlice != null)
                    Semantics(
                      button: true,
                      toggled: activeSlice.isolateRangePreview,
                      label: GradingToolsStrings.showRangeTooltip,
                      child: Tooltip(
                        message: GradingToolsStrings.showRangeTooltip,
                        excludeFromSemantics: true,
                        child: InkWell(
                          key: GradingToolsKeys.colorSliceIsolateToggle,
                          canRequestFocus: false,
                          customBorder: const CircleBorder(),
                          onTap: () => _updateSlice(
                            selectedIndex,
                            activeSlice.copyWith(
                              isolateRangePreview:
                                  !activeSlice.isolateRangePreview,
                            ),
                          ),
                          child: SizedBox.square(
                            dimension: LayoutConstants.minTouchTargetSize,
                            child: Center(
                              child: RangeMaskEyeVectorIcon(
                                size: LayoutConstants.settingsIconSize,
                                isActive: activeSlice.isolateRangePreview,
                                color: activeSlice.isolateRangePreview
                                    ? FilmicColors.brassDialAccent
                                    : FilmicColors.seleniumSecondary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  KeyedSubtree(
                    key: GradingToolsKeys.hslRowColorPickerShortcut,
                    child: Semantics(
                      button: true,
                      toggled: isPicking,
                      label: GradingToolsStrings.pickColorTooltip,
                      child: Tooltip(
                        message: GradingToolsStrings.pickColorTooltip,
                        excludeFromSemantics: true,
                        child: InkWell(
                          key: GradingToolsKeys.colorSlicePickerButton,
                          canRequestFocus: false,
                          customBorder: const CircleBorder(),
                          onTap: () => notifier.value = notifier.value.copyWith(
                            mode: isPicking
                                ? FilmLabCanvasToolMode.none
                                : FilmLabCanvasToolMode.colorSlicePicker,
                          ),
                          child: SizedBox.square(
                            dimension: LayoutConstants.minTouchTargetSize,
                            child: Center(
                              child: EyedropperVectorIcon(
                                size: LayoutConstants.settingsIconSize,
                                color: isPicking
                                    ? FilmicColors.brassDialAccent
                                    : FilmicColors.seleniumSecondary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            if (slices.isEmpty)
              const Padding(
                padding: EdgeInsets.fromLTRB(
                  LayoutConstants.space12,
                  LayoutConstants.space4,
                  LayoutConstants.space12,
                  LayoutConstants.space10,
                ),
                child: SizedBox(
                  height: LayoutConstants.space8,
                  child: CustomPaint(
                    painter: _TargetedHueRangePainter(
                      targetHueDeg: null,
                      smoothnessDeg: 0.0,
                    ),
                  ),
                ),
              )
            else ...<Widget>[
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space12,
                  vertical: LayoutConstants.space4,
                ),
                child: Wrap(
                  spacing: LayoutConstants.space8,
                  runSpacing: LayoutConstants.space4,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: <Widget>[
                    for (var i = 0; i < slices.length; i++)
                      _SliceSwatchChip(
                        index: i,
                        color: _swatchColorForSlice(slices[i]),
                        hueDeg: slices[i].targetHueDeg,
                        isSelected: i == selectedIndex,
                        onSelect: () => notifier.value = notifier.value
                            .copyWith(selectedSliceIndex: i),
                        onDelete: () => _removeSlice(notifier, i),
                      ),
                    if (slices.length > 1)
                      Semantics(
                        button: true,
                        label: GradingToolsStrings.clearSpotsLabel,
                        excludeSemantics: true,
                        child: InkWell(
                          key: GradingToolsKeys.colorSliceClearButton,
                          canRequestFocus: false,
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.radiusPill,
                          ),
                          onTap: () => onUpdateRecipe(
                            recipe.copyWith(
                              colorSlices: const <TargetedColorSlice>[],
                            ),
                          ),
                          child: ConstrainedBox(
                            constraints: const BoxConstraints(
                              minWidth: LayoutConstants.minTouchTargetSize,
                              minHeight: LayoutConstants.minTouchTargetSize,
                            ),
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: LayoutConstants.space6,
                              ),
                              child: Center(
                                widthFactor: LayoutConstants.unscaledCropFactor,
                                child: Text(
                                  GradingToolsStrings.clearSpotsLabel,
                                  style: FilmicTheme.microEngravedStyle
                                      .copyWith(
                                        color: FilmicColors.seleniumSecondary,
                                      ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(
                  LayoutConstants.space12,
                  LayoutConstants.space4,
                  LayoutConstants.space12,
                  LayoutConstants.space6,
                ),
                child: _TargetedHueRangeBar(
                  sliceIndex: selectedIndex,
                  sourceColor: _swatchColorForSlice(activeSlice!),
                  shiftedColor: _shiftedColorForSlice(activeSlice),
                  targetHueDeg: activeSlice.targetHueDeg,
                  smoothnessDeg: activeSlice.smoothnessDeg,
                  onHueChanged: (nextHue) => _updateSlice(
                    selectedIndex,
                    activeSlice.copyWith(targetHueDeg: nextHue),
                  ),
                ),
              ),
              ..._buildSliceDials(selectedIndex, activeSlice),
            ],
          ],
        );
      },
    );
  }

  List<Widget> _buildSliceDials(int index, TargetedColorSlice slice) {
    return <Widget>[
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: GradingToolsKeys.colorSliceHueDial,
          label: GradingToolsStrings.sliceHueLabel,
          iconKind: DialParameterIconKind.hueWheel,
          value: slice.hueShiftDeg,
          min: GradingToolsBounds.minSliceHueShiftDeg,
          max: GradingToolsBounds.maxSliceHueShiftDeg,
          step: 1.0,
          defaultValue: 0.0,
          accentColor: slice.hueShiftDeg.abs() > 0.2
              ? FilmicColors.brassDialAccent
              : FilmicColors.silverHalidePrimary,
          formatted: DialReadoutFormat.signedDegrees(slice.hueShiftDeg),
          formatValue: DialReadoutFormat.signedDegrees,
          onChanged: (val) =>
              _updateSlice(index, slice.copyWith(hueShiftDeg: val)),
        ),
      ),
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: GradingToolsKeys.colorSliceSatDial,
          label: GradingToolsStrings.sliceSaturationLabel,
          iconKind: DialParameterIconKind.saturation,
          value: slice.saturationDelta,
          min: -1.0,
          max: 1.0,
          step: LayoutConstants.hslDialStep,
          defaultValue: 0.0,
          accentColor: slice.saturationDelta.abs() > 0.005
              ? FilmicColors.brassDialAccent
              : FilmicColors.silverHalidePrimary,
          formatted: DialReadoutFormat.signedPercent(slice.saturationDelta),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) =>
              _updateSlice(index, slice.copyWith(saturationDelta: val)),
        ),
      ),
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: GradingToolsKeys.colorSliceLumaDial,
          label: GradingToolsStrings.sliceLightnessLabel,
          iconKind: DialParameterIconKind.exposure,
          value: slice.lightnessDelta,
          min: -1.0,
          max: 1.0,
          step: LayoutConstants.hslDialStep,
          defaultValue: 0.0,
          accentColor: slice.lightnessDelta.abs() > 0.005
              ? FilmicColors.brassDialAccent
              : FilmicColors.silverHalidePrimary,
          formatted: DialReadoutFormat.signedPercent(slice.lightnessDelta),
          formatValue: DialReadoutFormat.signedPercent,
          onChanged: (val) =>
              _updateSlice(index, slice.copyWith(lightnessDelta: val)),
        ),
      ),
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: GradingToolsKeys.colorSliceSmoothnessDial,
          label: GradingToolsStrings.sliceSmoothnessLabel,
          iconKind: DialParameterIconKind.contrast,
          value: slice.smoothnessDeg,
          min: GradingToolsBounds.minSliceSmoothnessDeg,
          max: GradingToolsBounds.maxSliceSmoothnessDeg,
          step: 1.0,
          defaultValue: GradingToolsBounds.defaultSliceSmoothnessDeg,
          formatted: '±${DialReadoutFormat.degrees(slice.smoothnessDeg)}',
          formatValue: (v) => '±${DialReadoutFormat.degrees(v)}',
          onChanged: (val) =>
              _updateSlice(index, slice.copyWith(smoothnessDeg: val)),
        ),
      ),
      FilmicDialRowPadding(
        verticalPadding: 0.0,
        child: TactileDialRow(
          dialKey: GradingToolsKeys.colorSliceUniformityDial,
          label: GradingToolsStrings.sliceUniformityLabel,
          iconKind: DialParameterIconKind.clarity,
          value: slice.uniformity,
          min: 0.0,
          max: 1.0,
          step: LayoutConstants.hslDialStep,
          defaultValue: 0.0,
          accentColor: slice.uniformity > 0.005
              ? FilmicColors.brassDialAccent
              : FilmicColors.silverHalidePrimary,
          formatted: DialReadoutFormat.percent(slice.uniformity),
          formatValue: DialReadoutFormat.percent,
          onChanged: (val) =>
              _updateSlice(index, slice.copyWith(uniformity: val)),
        ),
      ),
    ];
  }
}

class _SliceSwatchChip extends StatelessWidget {
  const _SliceSwatchChip({
    required this.index,
    required this.color,
    required this.hueDeg,
    required this.isSelected,
    required this.onSelect,
    required this.onDelete,
  });

  final int index;
  final Color color;
  final double hueDeg;
  final bool isSelected;
  final VoidCallback onSelect;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        InkWell(
          key: GradingToolsKeys.colorSliceSwatch(index),
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onSelect,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space4,
                vertical: LayoutConstants.space2,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Container(
                    width: LayoutConstants.targetedColorSwatchDiameter,
                    height: LayoutConstants.targetedColorSwatchDiameter,
                    decoration: BoxDecoration(
                      color: color,
                      shape: BoxShape.circle,
                      border: isSelected
                          ? Border.all(
                              color: FilmicColors.brassDialAccent,
                              width: LayoutConstants
                                  .targetedColorSwatchSelectedBorderWidth,
                            )
                          : null,
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  Text(
                    '${hueDeg.round()}°',
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: isSelected
                          ? FilmicColors.silverHalidePrimary
                          : FilmicColors.seleniumSecondary,
                      fontWeight: isSelected
                          ? FontWeight.w700
                          : FontWeight.w500,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
        if (isSelected)
          Semantics(
            button: true,
            label: GradingToolsStrings.deleteColorSliceTooltip,
            excludeSemantics: true,
            child: Tooltip(
              message: GradingToolsStrings.deleteColorSliceTooltip,
              excludeFromSemantics: true,
              child: InkWell(
                key: GradingToolsKeys.colorSliceDelete(index),
                customBorder: const CircleBorder(),
                canRequestFocus: false,
                onTap: onDelete,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: const Center(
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
    );
  }
}

class _TargetedHueRangeBar extends StatefulWidget {
  const _TargetedHueRangeBar({
    required this.sliceIndex,
    required this.sourceColor,
    required this.shiftedColor,
    required this.targetHueDeg,
    required this.smoothnessDeg,
    required this.onHueChanged,
  });

  final int sliceIndex;
  final Color sourceColor;
  final Color shiftedColor;
  final double targetHueDeg;
  final double smoothnessDeg;
  final ValueChanged<double> onHueChanged;

  @override
  State<_TargetedHueRangeBar> createState() => _TargetedHueRangeBarState();
}

class _TargetedHueRangeBarState extends State<_TargetedHueRangeBar> {
  static const double _barHeightDp = 14.0;
  static const double _swatchWidthDp = 16.0;
  static const double _swatchHeightDp = 14.0;
  static const double _swatchRadiusDp = 4.0;
  static const double _swatchBorderAlpha = 0.16;
  static const double _fullCircleDeg = 360.0;
  static const double _wheelStepDeg = 5.0;
  static const double _wheelFineStepDeg = 1.0;

  bool _ownsScrubEdit = false;
  late double _anchorTargetHueDeg;
  Duration? _latestPointerDownStamp;
  Duration? _lastTapDownStamp;
  Offset? _lastTapDownLocalPos;

  @override
  void initState() {
    super.initState();
    _anchorTargetHueDeg = widget.targetHueDeg;
  }

  @override
  void didUpdateWidget(covariant _TargetedHueRangeBar oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.sliceIndex != widget.sliceIndex) {
      _anchorTargetHueDeg = widget.targetHueDeg;
    }
  }

  void _setScrubEditActive(bool active) {
    if (_ownsScrubEdit == active) {
      return;
    }
    _ownsScrubEdit = active;
    if (active) {
      FilmLabInteractiveEditTracker.begin(
        FilmLabInteractiveEditKind.hueRangeBar,
      );
    } else {
      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.hueRangeBar);
    }
  }

  @override
  void dispose() {
    _setScrubEditActive(false);
    super.dispose();
  }

  void _emitHueForLocalX(double localX, double width) {
    if (width <= 1.0) {
      return;
    }
    final frac = (localX / width).clamp(0.0, 1.0);
    widget.onHueChanged((frac * _fullCircleDeg) % _fullCircleDeg);
  }

  void _handleWheelSignal(PointerSignalEvent event) {
    if (event is! PointerScrollEvent) {
      return;
    }
    final rawDelta = event.scrollDelta.dy != 0.0
        ? -event.scrollDelta.dy
        : event.scrollDelta.dx;
    if (rawDelta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(event, (resolved) {
      if (!mounted || resolved is! PointerScrollEvent) {
        return;
      }
      final delta = resolved.scrollDelta.dy != 0.0
          ? -resolved.scrollDelta.dy
          : resolved.scrollDelta.dx;
      if (delta == 0.0) {
        return;
      }
      final step = HardwareKeyboard.instance.isShiftPressed
          ? _wheelFineStepDeg
          : _wheelStepDeg;
      final wrapped =
          ((widget.targetHueDeg + (delta > 0.0 ? step : -step)) %
                  _fullCircleDeg +
              _fullCircleDeg) %
          _fullCircleDeg;
      unawaited(FilmicHapticService.instance.triggerDetent());
      widget.onHueChanged(wrapped);
    });
  }

  void _handleDoubleTapReset() {
    _setScrubEditActive(false);
    unawaited(FilmicHapticService.instance.triggerDetent());
    widget.onHueChanged(_anchorTargetHueDeg);
  }

  void _handleTapDown(TapDownDetails details, double barWidth) {
    final now = _latestPointerDownStamp;
    final prevStamp = _lastTapDownStamp;
    final prevPos = _lastTapDownLocalPos;
    final isDoubleTap =
        now != null &&
        prevStamp != null &&
        prevPos != null &&
        (now - prevStamp) <= kDoubleTapTimeout &&
        (details.localPosition - prevPos).distance <= kDoubleTapSlop;
    if (isDoubleTap) {
      _lastTapDownStamp = null;
      _lastTapDownLocalPos = null;
      _handleDoubleTapReset();
      return;
    }
    _lastTapDownStamp = now;
    _lastTapDownLocalPos = details.localPosition;
    _emitHueForLocalX(details.localPosition.dx, barWidth);
  }

  @override
  Widget build(BuildContext context) {
    return Row(
      children: <Widget>[
        Expanded(
          child: LayoutBuilder(
            builder: (context, constraints) => MouseRegion(
              cursor: SystemMouseCursors.resizeLeftRight,
              child: Listener(
                onPointerDown: (e) => _latestPointerDownStamp = e.timeStamp,
                onPointerSignal: _handleWheelSignal,
                child: GestureDetector(
                  key: GradingToolsKeys.colorSliceHueRangeBar,
                  behavior: HitTestBehavior.opaque,
                  onTapDown: (d) => _handleTapDown(d, constraints.maxWidth),
                  onHorizontalDragStart: (d) {
                    _lastTapDownStamp = null;
                    _lastTapDownLocalPos = null;
                    _setScrubEditActive(true);
                    _emitHueForLocalX(d.localPosition.dx, constraints.maxWidth);
                  },
                  onHorizontalDragUpdate: (d) => _emitHueForLocalX(
                    d.localPosition.dx,
                    constraints.maxWidth,
                  ),
                  onHorizontalDragEnd: (_) => _setScrubEditActive(false),
                  onHorizontalDragCancel: () => _setScrubEditActive(false),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      vertical: LayoutConstants.space4,
                    ),
                    child: SizedBox(
                      height: _barHeightDp,
                      child: CustomPaint(
                        painter: _TargetedHueRangePainter(
                          targetHueDeg: widget.targetHueDeg,
                          smoothnessDeg: widget.smoothnessDeg,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
        const SizedBox(width: LayoutConstants.space8),
        DecoratedBox(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(_swatchRadiusDp),
            border: Border.all(
              color: FilmicColors.silverHalidePrimary.withValues(
                alpha: _swatchBorderAlpha,
              ),
              width: LayoutConstants.fineHairlineThickness,
            ),
          ),
          child: ClipRRect(
            borderRadius: BorderRadius.circular(_swatchRadiusDp),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                ColoredBox(
                  color: widget.sourceColor,
                  child: const SizedBox(
                    width: _swatchWidthDp,
                    height: _swatchHeightDp,
                  ),
                ),
                ColoredBox(
                  color: widget.shiftedColor,
                  child: const SizedBox(
                    width: _swatchWidthDp,
                    height: _swatchHeightDp,
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _TargetedHueRangePainter extends CustomPainter {
  const _TargetedHueRangePainter({
    required this.targetHueDeg,
    required this.smoothnessDeg,
  });

  static const int _segmentCount = 72;
  static const double _fullCircleDeg = 360.0;
  static const double _halfCircleDeg = 180.0;
  static const double _previewLightness = 0.69;
  static const double _previewChroma = 0.195;
  static const double _emptyTrackAlpha = 0.68;
  static const double _outsideRangeAlpha = 0.36;
  static const double _activeRangeMinAlpha = 0.52;
  static const double _activeRangeSpanAlpha = 0.48;
  static const double _trackCornerFraction = 0.5;
  static const double _needleWidthDp = 2.0;
  static const double _needleHaloWidthDp = 3.4;
  static const double _needleHaloAlpha = 0.78;
  static const double _edgeTickAlpha = 0.48;
  static const double _edgeTickWidthDp = 1.0;

  final double? targetHueDeg;
  final double smoothnessDeg;

  static double _angularDistanceDeg(double a, double b) {
    final diff =
        ((b - a + _halfCircleDeg) % _fullCircleDeg + _fullCircleDeg) %
            _fullCircleDeg -
        _halfCircleDeg;
    return diff.abs();
  }

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    final radius = Radius.circular(size.height * _trackCornerFraction);
    canvas.save();
    canvas.clipRRect(RRect.fromRectAndRadius(rect, radius));
    canvas.drawRect(rect, Paint()..color = FilmicColors.vulcaniteSurface);

    final segW = size.width / _segmentCount;
    final target = targetHueDeg;
    final range = math.max(1.0, smoothnessDeg);
    for (var i = 0; i < _segmentCount; i++) {
      final hue = ((i + 0.5) / _segmentCount) * _fullCircleDeg;
      final baseColor = TargetedColorEditorSection._oklchToSrgb(
        _previewLightness,
        _previewChroma,
        hue,
      );
      final double alpha;
      if (target == null) {
        alpha = _emptyTrackAlpha;
      } else {
        final dHue = _angularDistanceDeg(target, hue);
        if (dHue >= range) {
          alpha = _outsideRangeAlpha;
        } else {
          final w = 0.5 * (1.0 + math.cos(math.pi * dHue / range));
          alpha = _activeRangeMinAlpha + w * _activeRangeSpanAlpha;
        }
      }
      canvas.drawRect(
        Rect.fromLTWH(i * segW, 0.0, segW + 0.5, size.height),
        Paint()..color = baseColor.withValues(alpha: alpha),
      );
    }

    if (target != null) {
      final normTarget =
          ((target % _fullCircleDeg) + _fullCircleDeg) % _fullCircleDeg;
      final edgePaint = Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(
          alpha: _edgeTickAlpha,
        )
        ..strokeWidth = _edgeTickWidthDp;
      for (final edgeDeg in <double>[
        (normTarget - range + _fullCircleDeg) % _fullCircleDeg,
        (normTarget + range) % _fullCircleDeg,
      ]) {
        final edgeX = (edgeDeg / _fullCircleDeg) * size.width;
        canvas.drawLine(
          Offset(edgeX, 0.0),
          Offset(edgeX, size.height),
          edgePaint,
        );
      }
      final needleX = (normTarget / _fullCircleDeg) * size.width;
      canvas.drawLine(
        Offset(needleX, 0.0),
        Offset(needleX, size.height),
        Paint()
          ..color = FilmicColors.obsidianChassis.withValues(
            alpha: _needleHaloAlpha,
          )
          ..strokeWidth = _needleHaloWidthDp,
      );
      canvas.drawLine(
        Offset(needleX, 0.0),
        Offset(needleX, size.height),
        Paint()
          ..color = FilmicColors.silverHalidePrimary
          ..strokeWidth = _needleWidthDp,
      );
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(_TargetedHueRangePainter oldDelegate) =>
      oldDelegate.targetHueDeg != targetHueDeg ||
      oldDelegate.smoothnessDeg != smoothnessDeg;
}
