import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../state/filmic_controller.dart';
import 'manual_dials_widgets.dart';
import 'rotary_dial_wheel.dart';

export 'manual_dials_widgets.dart';

/// Compact manual exposure, focus & white-balance strip (`Shutter`, `ISO`,
/// `Exposure`, `Focus`, `White Balance`, `Tint`) paired with the `AUTO`
/// exposure switch, guardrail row, and tactile [RotaryDialWheel].
class ManualDialsStrip extends StatefulWidget {
  const ManualDialsStrip({
    super.key,
    required this.studioState,
    required this.onSelectDial,
    required this.onStepDial,
    required this.onResetActiveDial,
    this.onChangedNormalized,
    this.onToggleAutoExposure,
    this.onToggleAutoFocus,
    this.onSelectIso,
    this.onSelectShutterSpeed,
    this.onSelectFocusDistance,
    this.onSelectExposureComp,
    this.onSelectWhiteBalanceK,
    this.onSelectWhiteBalanceTint,
    this.onSelectAwbShiftK,
    this.onSelectAwbShiftTint,
    this.onSelectAutoWhiteBalance,
    this.onToggleSmartAwbMode,
    this.onOpenAutoExposureLimits,
    this.onSelectMaxIsoPreset,
    this.onSelectMinIsoPreset,
    this.onSelectMinShutterPreset,
    this.onSelectMaxShutterPreset,
    this.onSelectExposureControlMode,
  });

  final FilmicStudioState studioState;
  final ValueChanged<ManualDialParameter> onSelectDial;
  final ValueChanged<int> onStepDial;
  final VoidCallback onResetActiveDial;
  final ValueChanged<double>? onChangedNormalized;
  final VoidCallback? onToggleAutoExposure;
  final VoidCallback? onToggleAutoFocus;
  final ValueChanged<int>? onSelectIso;
  final ValueChanged<double>? onSelectShutterSpeed;
  final ValueChanged<double>? onSelectFocusDistance;
  final ValueChanged<double>? onSelectExposureComp;
  final ValueChanged<double>? onSelectWhiteBalanceK;
  final ValueChanged<double>? onSelectWhiteBalanceTint;
  final ValueChanged<double>? onSelectAwbShiftK;
  final ValueChanged<double>? onSelectAwbShiftTint;
  final VoidCallback? onSelectAutoWhiteBalance;
  final VoidCallback? onToggleSmartAwbMode;
  final VoidCallback? onOpenAutoExposureLimits;
  final ValueChanged<MaxIsoPreset>? onSelectMaxIsoPreset;
  final ValueChanged<MinIsoPreset>? onSelectMinIsoPreset;
  final ValueChanged<MinShutterPreset>? onSelectMinShutterPreset;
  final ValueChanged<MaxShutterPreset>? onSelectMaxShutterPreset;
  final ValueChanged<ExposureControlMode>? onSelectExposureControlMode;

  @override
  State<ManualDialsStrip> createState() => _ManualDialsStripState();
}

class _ManualDialsStripState extends State<ManualDialsStrip> {
  static const List<ManualDialParameter> _primaryOrderedDials =
      <ManualDialParameter>[
    ManualDialParameter.shutterSpeed,
    ManualDialParameter.isoSensitivity,
    ManualDialParameter.exposureComp,
    ManualDialParameter.focusDistance,
    ManualDialParameter.whiteBalanceK,
    ManualDialParameter.whiteBalanceTint,
  ];

  static const double _dialTabLeftFadeStop = 0.025;
  static const double _dialTabRightFadeStop = 0.90;
  static const double _scrollOffsetSnapEpsilon = 0.5;

  final ScrollController _tabScrollController = ScrollController();
  final Map<ManualDialParameter, GlobalKey> _tabKeys =
      <ManualDialParameter, GlobalKey>{
    for (final dial in _primaryOrderedDials) dial: GlobalKey(),
  };

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _scrollToActiveDial(animate: false);
    });
  }

  @override
  void dispose() {
    _tabScrollController.dispose();
    super.dispose();
  }

  void _scrollHorizontallyFromWheel(
    ScrollController controller,
    PointerSignalEvent event,
  ) {
    if (event is! PointerScrollEvent || !controller.hasClients) {
      return;
    }
    final delta = event.scrollDelta.dx != 0.0
        ? event.scrollDelta.dx
        : event.scrollDelta.dy;
    if (delta == 0.0) {
      return;
    }
    GestureBinding.instance.pointerSignalResolver.register(event, (resolved) {
      if (!mounted ||
          resolved is! PointerScrollEvent ||
          !controller.hasClients) {
        return;
      }
      final step = resolved.scrollDelta.dx != 0.0
          ? resolved.scrollDelta.dx
          : resolved.scrollDelta.dy;
      final pos = controller.position;
      controller.jumpTo(
        (pos.pixels + step).clamp(pos.minScrollExtent, pos.maxScrollExtent),
      );
    });
  }

  @override
  void didUpdateWidget(covariant ManualDialsStrip oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.studioState.activeDial != widget.studioState.activeDial) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _scrollToActiveDial(animate: true);
      });
    }
  }

  (double, double)? _measureContentSpan(
    GlobalKey key,
    RenderBox scrollBox,
    double currentOffset,
  ) {
    final box = key.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) {
      return null;
    }
    final left =
        box.localToGlobal(Offset.zero, ancestor: scrollBox).dx + currentOffset;
    return (left, left + box.size.width);
  }

  double _computeSnappedTabScrollOffset({
    required RenderBox scrollBox,
    required List<ManualDialParameter> available,
    required ManualDialParameter activeDial,
    required double currentOffset,
    required double maxExtent,
  }) {
    final activeSpan = _measureContentSpan(
      _tabKeys[activeDial]!,
      scrollBox,
      currentOffset,
    );
    if (activeSpan == null) {
      return currentOffset;
    }
    final (targetLeft, targetRight) = activeSpan;
    final vw = scrollBox.size.width;
    final leftFadePx = vw * _dialTabLeftFadeStop + LayoutConstants.space4;
    final maxAllowedRight = vw - LayoutConstants.space4;
    var offset =
        (((targetLeft + targetRight) * 0.5) - vw * 0.5).clamp(0.0, maxExtent);
    if (targetRight > offset + maxAllowedRight) {
      offset = (targetRight - maxAllowedRight).clamp(0.0, maxExtent);
    }
    if (targetLeft < offset + leftFadePx) {
      offset = math.max(0.0, targetLeft - leftFadePx);
    }
    if (offset > 0.0) {
      for (final dial in available) {
        final span = _measureContentSpan(
          _tabKeys[dial]!,
          scrollBox,
          currentOffset,
        );
        if (span == null) {
          continue;
        }
        final (cLeft, cRight) = span;
        if (offset + leftFadePx > cLeft && offset < cRight) {
          final pulledLeft = cLeft <= LayoutConstants.space4 + 1.0
              ? 0.0
              : math.max(0.0, cLeft - leftFadePx);
          if (targetRight <= pulledLeft + maxAllowedRight) {
            offset = pulledLeft;
          } else if (cRight <= maxExtent && targetLeft >= cRight + leftFadePx) {
            offset = cRight;
          }
          break;
        }
      }
    }
    return offset;
  }

  void _scrollToActiveDial({required bool animate}) {
    if (!mounted ||
        !_tabScrollController.hasClients ||
        !_tabScrollController.position.hasContentDimensions) {
      return;
    }
    final available = _availableDials(widget.studioState);
    if (available.isEmpty) {
      return;
    }
    final maxExtent = _tabScrollController.position.maxScrollExtent;
    if (maxExtent <= 0.0) {
      return;
    }
    final activeIndex = available.indexOf(widget.studioState.activeDial);
    final effectivePos = activeIndex < 0 ? 0 : activeIndex;
    final currentOffset = _tabScrollController.offset;
    final scrollBox = _tabScrollController.position.context.storageContext
        .findRenderObject() as RenderBox?;
    if (scrollBox == null || !scrollBox.hasSize) {
      return;
    }
    final activeSpan = _measureContentSpan(
      _tabKeys[available[effectivePos]]!,
      scrollBox,
      currentOffset,
    );
    final fitsFromOrigin =
        effectivePos <= AppConstants.initialExposureDialMaxIndex &&
            (effectivePos == 0 ||
                (activeSpan != null &&
                    activeSpan.$2 <=
                        scrollBox.size.width - LayoutConstants.space4));
    final double targetOffset = fitsFromOrigin
        ? 0.0
        : _computeSnappedTabScrollOffset(
            scrollBox: scrollBox,
            available: available,
            activeDial: available[effectivePos],
            currentOffset: currentOffset,
            maxExtent: maxExtent,
          );
    if ((targetOffset - currentOffset).abs() < _scrollOffsetSnapEpsilon) {
      return;
    }
    if (animate) {
      _tabScrollController.animateTo(
        targetOffset,
        duration: const Duration(
          milliseconds: LayoutConstants.dialAutoScrollDurationMs,
        ),
        curve: Curves.easeOutCubic,
      );
    } else {
      _tabScrollController.jumpTo(targetOffset);
    }
  }

  static double _normalizeRange(double value, double min, double max) =>
      ((value - min) / (max - min)).clamp(0.0, 1.0);

  static String _formatSignedTint(double value) {
    final rounded = value.round();
    if (rounded == 0) {
      return StringConstants.tintNeutralReadout;
    }
    return rounded > 0 ? '+$rounded' : '$rounded';
  }

  static String _formatSmartAwbShift(double shiftKelvin) {
    final rounded = shiftKelvin.round();
    if (rounded == 0) {
      return StringConstants.modeAutoWhiteBalanceShort;
    }
    final signed = rounded > 0 ? '+$rounded' : '$rounded';
    return '${StringConstants.awbShiftPrefix}${signed}K';
  }

  String _formatDialValue(
    ManualDialParameter dial, {
    double? shutterSpeedOverride,
    int? isoOverride,
  }) {
    final studioState = widget.studioState;
    final recipe = studioState.activeRecipe;
    return switch (dial) {
      ManualDialParameter.shutterSpeed => AppConstants.formatShutterSpeed(
          shutterSpeedOverride ?? studioState.displayedShutterSpeedS,
        ),
      ManualDialParameter.isoSensitivity =>
        '${isoOverride ?? studioState.displayedExposureIso}',
      ManualDialParameter.exposureComp => AppConstants.formatSignedEv(
          recipe.exposureCompensation,
        ),
      ManualDialParameter.whiteBalanceK => recipe.smartAwb
          ? _formatSmartAwbShift(recipe.awbShiftKelvin)
          : '${recipe.temperature.round()}K',
      ManualDialParameter.whiteBalanceTint => recipe.smartAwb
          ? _formatSignedTint(recipe.awbShiftTint)
          : _formatSignedTint(recipe.tint),
      ManualDialParameter.focusDistance => studioState.isAutoFocus
          ? StringConstants.modeAutoFocusShort
          : AppConstants.formatFocusDistance(studioState.focusDistanceM),
      ManualDialParameter.grainAmount ||
      ManualDialParameter.grainRoughness ||
      ManualDialParameter.halationAmount ||
      ManualDialParameter.contrast ||
      ManualDialParameter.saturation ||
      ManualDialParameter.vignetteAmount =>
        '',
    };
  }

  double _normalizedDialPosition(
    ManualDialParameter dial, {
    double? shutterSpeedOverride,
    int? isoOverride,
  }) {
    final studioState = widget.studioState;
    final recipe = studioState.activeRecipe;
    return switch (dial) {
      ManualDialParameter.shutterSpeed => _shutterNormalized(
          shutterSpeedOverride ?? studioState.displayedShutterSpeedS,
          studioState
              .hardwareCapabilities.exposureTimeRangeNs.effectiveStopsSeconds,
        ),
      ManualDialParameter.isoSensitivity => _isoNormalized(
          isoOverride ?? studioState.displayedExposureIso,
          studioState.hardwareCapabilities.isoRange.effectiveStops,
        ),
      ManualDialParameter.exposureComp => _normalizeRange(
          recipe.exposureCompensation,
          AppConstants.minExposureCompEv,
          AppConstants.maxExposureCompEv,
        ),
      ManualDialParameter.whiteBalanceK => recipe.smartAwb
          ? _normalizeRange(
              recipe.awbShiftKelvin,
              AppConstants.minAwbShiftKelvin,
              AppConstants.maxAwbShiftKelvin,
            )
          : _normalizeRange(
              recipe.temperature,
              AppConstants.minTemperatureK,
              AppConstants.maxTemperatureK,
            ),
      ManualDialParameter.whiteBalanceTint => recipe.smartAwb
          ? _normalizeRange(
              recipe.awbShiftTint,
              AppConstants.minAwbShiftTint,
              AppConstants.maxAwbShiftTint,
            )
          : _normalizeRange(
              recipe.tint,
              AppConstants.minTint,
              AppConstants.maxTint,
            ),
      ManualDialParameter.focusDistance =>
        AppConstants.focusDistanceToNormalized(studioState.focusDistanceM),
      ManualDialParameter.grainAmount ||
      ManualDialParameter.grainRoughness ||
      ManualDialParameter.halationAmount ||
      ManualDialParameter.contrast ||
      ManualDialParameter.saturation ||
      ManualDialParameter.vignetteAmount =>
        0.0,
    };
  }

  double? _defaultNormalizedPosition(ManualDialParameter dial) {
    final studioState = widget.studioState;
    final recipe = studioState.activeRecipe;
    final stockBase = studioState.activeStockPreset.recipe;
    return switch (dial) {
      ManualDialParameter.exposureComp => _normalizeRange(
          recipe.defaultExposureEv +
              studioState.activePushPullStop.exposureEvOffset,
          AppConstants.minExposureCompEv,
          AppConstants.maxExposureCompEv,
        ),
      ManualDialParameter.whiteBalanceK => recipe.smartAwb
          ? _normalizeRange(
              stockBase.awbShiftKelvin,
              AppConstants.minAwbShiftKelvin,
              AppConstants.maxAwbShiftKelvin,
            )
          : _normalizeRange(
              AppConstants.defaultTemperatureK,
              AppConstants.minTemperatureK,
              AppConstants.maxTemperatureK,
            ),
      ManualDialParameter.whiteBalanceTint => recipe.smartAwb
          ? _normalizeRange(
              stockBase.awbShiftTint,
              AppConstants.minAwbShiftTint,
              AppConstants.maxAwbShiftTint,
            )
          : _normalizeRange(0.0, AppConstants.minTint, AppConstants.maxTint),
      ManualDialParameter.shutterSpeed ||
      ManualDialParameter.isoSensitivity ||
      ManualDialParameter.grainAmount ||
      ManualDialParameter.grainRoughness ||
      ManualDialParameter.halationAmount ||
      ManualDialParameter.contrast ||
      ManualDialParameter.saturation ||
      ManualDialParameter.vignetteAmount ||
      ManualDialParameter.focusDistance =>
        null,
    };
  }

  double _shutterNormalized(double seconds, List<double> stops) {
    if (stops.length <= 1) {
      return 0.0;
    }
    for (var i = 0; i < stops.length; i++) {
      if ((stops[i] - seconds).abs() <
              LayoutConstants.fineFloatComparisonEpsilon ||
          seconds <= stops[i]) {
        return i / (stops.length - 1);
      }
    }
    return 1.0;
  }

  double _isoNormalized(int iso, List<int> stops) {
    if (stops.length <= 1) {
      return 0.0;
    }
    for (var i = 0; i < stops.length; i++) {
      if (iso <= stops[i]) {
        return i / (stops.length - 1);
      }
    }
    return 1.0;
  }

  List<ManualDialParameter> _availableDials(FilmicStudioState studioState) {
    if (studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      return _primaryOrderedDials;
    }
    final hasShutter = studioState.canControlShutterSpeed;
    final hasIso = studioState.canControlIso;
    final hasManualFocus = studioState.hardwareCapabilities.supportsManualFocus;
    return <ManualDialParameter>[
      for (final dial in _primaryOrderedDials)
        if ((dial != ManualDialParameter.shutterSpeed || hasShutter) &&
            (dial != ManualDialParameter.isoSensitivity || hasIso) &&
            (dial != ManualDialParameter.focusDistance || hasManualFocus))
          dial,
    ];
  }

  @override
  Widget build(BuildContext context) {
    final studioState = widget.studioState;
    final availableDials = _availableDials(studioState);
    final hasShutter =
        availableDials.contains(ManualDialParameter.shutterSpeed);
    final hasIso = availableDials.contains(ManualDialParameter.isoSensitivity);
    final activeDial = availableDials.contains(studioState.activeDial)
        ? studioState.activeDial
        : availableDials.first;
    if (activeDial != studioState.activeDial) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          widget.onSelectDial(activeDial);
        }
      });
    }
    return DecoratedBox(
      // Transparent: the viewfinder deck provides the surface (solid, or
      // smoked glass while floating over the live image).
      decoration: const BoxDecoration(
        border: Border(
          top: BorderSide(
            color: FilmicColors.hairlineDivider,
            width: LayoutConstants.fineHairlineThickness,
          ),
        ),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          if (_buildGuardrailRow(studioState, activeDial)
              case final guardrailRow?)
            guardrailRow,
          _buildDialSelectorRow(
            studioState: studioState,
            availableDials: availableDials,
            activeDial: activeDial,
            hasShutter: hasShutter,
            hasIso: hasIso,
          ),
          // One control per value: the vernier wheel (drag, ± steps,
          // double-tap resets). No duplicate row of preset pills.
          _buildScopedRotaryDialWheel(context, activeDial),
        ],
      ),
    );
  }

  Widget _buildScopedRotaryDialWheel(
    BuildContext context,
    ManualDialParameter activeDial,
  ) {
    Widget buildWheel({double? shutterS, int? iso}) => RotaryDialWheel(
          parameterCode: activeDial.code,
          parameterLabel: activeDial.label,
          formattedValue: _formatDialValue(
            activeDial,
            shutterSpeedOverride: shutterS,
            isoOverride: iso,
          ),
          normalizedPosition: _normalizedDialPosition(
            activeDial,
            shutterSpeedOverride: shutterS,
            isoOverride: iso,
          ),
          defaultNormalizedPosition: _defaultNormalizedPosition(activeDial),
          onStepDelta: widget.onStepDial,
          onChangedNormalized: widget.onChangedNormalized,
          onResetDefault: widget.onResetActiveDial,
        );

    final hasScope =
        context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
            null;
    if (!hasScope) {
      return buildWheel();
    }
    if (activeDial == ManualDialParameter.shutterSpeed) {
      return Consumer(
        builder: (context, ref, _) => buildWheel(
          shutterS: ref.watch(
            filmicStudioControllerProvider
                .select((s) => s.displayedShutterSpeedS),
          ),
        ),
      );
    }
    if (activeDial == ManualDialParameter.isoSensitivity) {
      return Consumer(
        builder: (context, ref, _) => buildWheel(
          iso: ref.watch(
            filmicStudioControllerProvider
                .select((s) => s.displayedExposureIso),
          ),
        ),
      );
    }
    return buildWheel();
  }

  Widget? _buildGuardrailRow(
    FilmicStudioState studioState,
    ManualDialParameter activeDial,
  ) {
    if (!studioState.isAutoExposure) {
      return null;
    }
    final modeSelector = widget.onSelectExposureControlMode;
    if (activeDial == ManualDialParameter.isoSensitivity) {
      if (studioState.exposureControlMode == ExposureControlMode.isoPriority &&
          modeSelector != null) {
        return DialExposurePriorityRow(
          activeMode: studioState.exposureControlMode,
          onSelectMode: modeSelector,
        );
      }
      if (widget.onSelectMaxIsoPreset != null) {
        return DialGuardrailTallyRow<MaxIsoPreset, MinIsoPreset>(
          prefixLabel: StringConstants.dialGuardrailMaxPrefix,
          values: MaxIsoPreset.values,
          selectedValue: studioState.autoExposureGuardrails.maxIso,
          offValue: MaxIsoPreset.off,
          labelBuilder: (preset) => preset.label,
          keyBuilder: (preset) =>
              FilmicViewfinderKeys.dialsMaxIsoChip(preset.name),
          onSelect: widget.onSelectMaxIsoPreset!,
          leadingControl: modeSelector != null &&
                  studioState.canControlShutterSpeed
              ? DialExposurePriorityLockButton(
                  buttonKey: FilmicQrAndExposureKeys.dialExposureModeIsoChip,
                  label: FilmicQrAndExposureStrings.exposureModeIsoPriorityCode,
                  isLocked: studioState.exposureControlMode ==
                      ExposureControlMode.isoPriority,
                  onTap: () => modeSelector(ExposureControlMode.isoPriority),
                )
              : null,
          secondarySection: widget.onSelectMinIsoPreset != null
              ? DialGuardrailSecondarySection<MinIsoPreset>(
                  prefixLabel:
                      FilmicQrAndExposureStrings.dialGuardrailMinIsoPrefix,
                  values: MinIsoPreset.values,
                  selectedValue: studioState.autoExposureGuardrails.minIso,
                  offValue: MinIsoPreset.off,
                  labelBuilder: (preset) => preset.label,
                  keyBuilder: (preset) =>
                      FilmicQrAndExposureKeys.dialsMinIsoChip(preset.name),
                  onSelect: widget.onSelectMinIsoPreset!,
                )
              : null,
        );
      }
    }
    if (activeDial == ManualDialParameter.shutterSpeed) {
      if (studioState.exposureControlMode ==
              ExposureControlMode.shutterPriority &&
          modeSelector != null) {
        return DialExposurePriorityRow(
          activeMode: studioState.exposureControlMode,
          onSelectMode: modeSelector,
        );
      }
      if (widget.onSelectMinShutterPreset != null) {
        return DialGuardrailTallyRow<MinShutterPreset, MaxShutterPreset>(
          prefixLabel: StringConstants.dialGuardrailMinPrefix,
          values: MinShutterPreset.values,
          selectedValue: studioState.autoExposureGuardrails.minShutter,
          offValue: MinShutterPreset.off,
          labelBuilder: (preset) => preset.label,
          keyBuilder: (preset) =>
              FilmicViewfinderKeys.dialsMinShutterChip(preset.name),
          onSelect: widget.onSelectMinShutterPreset!,
          leadingControl: modeSelector != null && studioState.canControlIso
              ? DialExposurePriorityLockButton(
                  buttonKey: FilmicQrAndExposureKeys.dialExposureModeTvChip,
                  label: FilmicQrAndExposureStrings
                      .exposureModeShutterPriorityCode,
                  isLocked: studioState.exposureControlMode ==
                      ExposureControlMode.shutterPriority,
                  onTap: () =>
                      modeSelector(ExposureControlMode.shutterPriority),
                )
              : null,
          secondarySection: widget.onSelectMaxShutterPreset != null
              ? DialGuardrailSecondarySection<MaxShutterPreset>(
                  prefixLabel:
                      FilmicQrAndExposureStrings.dialGuardrailMaxShutterPrefix,
                  values: MaxShutterPreset.values,
                  selectedValue: studioState.autoExposureGuardrails.maxShutter,
                  offValue: MaxShutterPreset.off,
                  labelBuilder: (preset) => preset.label,
                  keyBuilder: (preset) =>
                      FilmicQrAndExposureKeys.dialsMaxShutterChip(preset.name),
                  onSelect: widget.onSelectMaxShutterPreset!,
                )
              : null,
        );
      }
    }
    return null;
  }

  String? _activeGuardrailTagForDial(
    FilmicStudioState studioState,
    ManualDialParameter dial,
  ) {
    if (!studioState.isAutoExposure) {
      return null;
    }
    final guardrails = studioState.autoExposureGuardrails;
    return switch (dial) {
      ManualDialParameter.isoSensitivity => studioState.exposureControlMode ==
              ExposureControlMode.isoPriority
          ? FilmicQrAndExposureStrings.exposureAxisLockLabel
          : (guardrails.maxIso != MaxIsoPreset.off
              ? '${StringConstants.dialIsoLimitPrefix}${guardrails.maxIso.label}'
              : (guardrails.minIso != MinIsoPreset.off
                  ? '${StringConstants.dialShutterLimitPrefix}${guardrails.minIso.label}'
                  : null)),
      ManualDialParameter.shutterSpeed => studioState.exposureControlMode ==
              ExposureControlMode.shutterPriority
          ? FilmicQrAndExposureStrings.exposureAxisLockLabel
          : (guardrails.minShutter != MinShutterPreset.off
              ? '${StringConstants.dialShutterLimitPrefix}${guardrails.minShutter.label}'
              : (guardrails.maxShutter != MaxShutterPreset.off
                  ? '${StringConstants.dialIsoLimitPrefix}${guardrails.maxShutter.label}'
                  : null)),
      ManualDialParameter.exposureComp ||
      ManualDialParameter.grainAmount ||
      ManualDialParameter.grainRoughness ||
      ManualDialParameter.halationAmount ||
      ManualDialParameter.contrast ||
      ManualDialParameter.saturation ||
      ManualDialParameter.vignetteAmount ||
      ManualDialParameter.whiteBalanceK ||
      ManualDialParameter.whiteBalanceTint ||
      ManualDialParameter.focusDistance =>
        null,
    };
  }

  String? _toggleModeCueForDial(
    FilmicStudioState studioState,
    ManualDialParameter dial, {
    required bool hasWbToggle,
  }) {
    if (dial == ManualDialParameter.focusDistance &&
        widget.onToggleAutoFocus != null) {
      return studioState.isAutoFocus
          ? ManualDialParameter.focusDistance.code
          : StringConstants.modeAutoFocusShort;
    }
    if (dial == ManualDialParameter.whiteBalanceK && hasWbToggle) {
      return studioState.activeRecipe.smartAwb
          ? StringConstants.dialKelvinModeCue
          : StringConstants.modeAutoWhiteBalanceShort;
    }
    return null;
  }

  String? _toggleSemanticsHintForDial(
    ManualDialParameter dial, {
    required bool hasWbToggle,
  }) {
    if (dial == ManualDialParameter.focusDistance &&
        widget.onToggleAutoFocus != null) {
      return StringConstants.dialTapToggleFocusHint;
    }
    if (dial == ManualDialParameter.whiteBalanceK && hasWbToggle) {
      return StringConstants.dialTapToggleWbHint;
    }
    return null;
  }

  Widget _buildScopedDialSelectorCell({
    required BuildContext context,
    required FilmicStudioState studioState,
    required ManualDialParameter dial,
    required ManualDialParameter activeDial,
    required VoidCallback? wbToggle,
  }) {
    final hasWbToggle = wbToggle != null;
    Widget buildCell({double? shutterS, int? iso}) => DialSelectorCell(
          dial: dial,
          valueText: _formatDialValue(
            dial,
            shutterSpeedOverride: shutterS,
            isoOverride: iso,
          ),
          isSelected: dial == activeDial,
          limitTag: _activeGuardrailTagForDial(studioState, dial),
          toggleModeCue: _toggleModeCueForDial(
            studioState,
            dial,
            hasWbToggle: hasWbToggle,
          ),
          toggleSemanticsHint: _toggleSemanticsHintForDial(
            dial,
            hasWbToggle: hasWbToggle,
          ),
          isBounded: studioState.isAutoExposure &&
              ((dial == ManualDialParameter.shutterSpeed &&
                      studioState.isAutoExposureShutterBounded) ||
                  (dial == ManualDialParameter.isoSensitivity &&
                      studioState.isAutoExposureIsoBounded)),
          hasManualOverride: (dial == ManualDialParameter.exposureComp &&
                  studioState.hasManualEvOverride) ||
              ((dial == ManualDialParameter.whiteBalanceK ||
                      dial == ManualDialParameter.whiteBalanceTint) &&
                  studioState.hasManualWbOverride),
          onTap: () {
            // Tapping the already-selected focus / white-balance tab
            // flips its auto mode (AF ↔ MF, AWB ↔ Kelvin).
            if (dial == ManualDialParameter.focusDistance &&
                dial == activeDial &&
                widget.onToggleAutoFocus != null) {
              widget.onToggleAutoFocus!();
              return;
            }
            if (dial == ManualDialParameter.whiteBalanceK &&
                dial == activeDial &&
                wbToggle != null) {
              wbToggle();
              return;
            }
            widget.onSelectDial(dial);
            WidgetsBinding.instance.addPostFrameCallback((_) {
              _scrollToActiveDial(animate: true);
            });
          },
        );

    final hasScope =
        context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
            null;
    if (!hasScope) {
      return buildCell();
    }
    if (dial == ManualDialParameter.shutterSpeed) {
      return Consumer(
        builder: (context, ref, _) => buildCell(
          shutterS: ref.watch(
            filmicStudioControllerProvider
                .select((s) => s.displayedShutterSpeedS),
          ),
        ),
      );
    }
    if (dial == ManualDialParameter.isoSensitivity) {
      return Consumer(
        builder: (context, ref, _) => buildCell(
          iso: ref.watch(
            filmicStudioControllerProvider
                .select((s) => s.displayedExposureIso),
          ),
        ),
      );
    }
    return buildCell();
  }

  Widget _buildScrollableDialTabs(
    FilmicStudioState studioState,
    List<ManualDialParameter> availableDials,
    ManualDialParameter activeDial,
  ) {
    final wbToggle =
        widget.onToggleSmartAwbMode ?? widget.onSelectAutoWhiteBalance;
    final scrollChild = Listener(
      onPointerSignal: (event) =>
          _scrollHorizontallyFromWheel(_tabScrollController, event),
      child: SingleChildScrollView(
        controller: _tabScrollController,
        scrollDirection: Axis.horizontal,
        physics: const BouncingScrollPhysics(),
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space4,
        ),
        child: Row(
          children: <Widget>[
            for (final dial in availableDials) ...<Widget>[
              KeyedSubtree(
                key: _tabKeys[dial],
                child: _buildScopedDialSelectorCell(
                  context: context,
                  studioState: studioState,
                  dial: dial,
                  activeDial: activeDial,
                  wbToggle: wbToggle,
                ),
              ),
            ],
          ],
        ),
      ),
    );
    return NotificationListener<ScrollMetricsNotification>(
      onNotification: (notification) {
        if (notification.metrics.axis == Axis.horizontal && mounted) {
          setState(() {});
        }
        return false;
      },
      child: ListenableBuilder(
        listenable: _tabScrollController,
        child: scrollChild,
        builder: (context, child) {
          final hasClients = _tabScrollController.hasClients &&
              _tabScrollController.position.hasContentDimensions;
          final fadeLeft = hasClients &&
              _tabScrollController.offset >
                  LayoutConstants.floatComparisonEpsilon;
          final fadeRight = hasClients &&
              (_tabScrollController.position.maxScrollExtent -
                      _tabScrollController.offset) >
                  LayoutConstants.floatComparisonEpsilon;
          return HorizontalEdgeFadeMask(
            stops: <double>[
              0.0,
              fadeLeft ? _dialTabLeftFadeStop : 0.0,
              fadeRight ? _dialTabRightFadeStop : 1.0,
              1.0,
            ],
            child: child!,
          );
        },
      ),
    );
  }

  Widget _buildDialSelectorRow({
    required FilmicStudioState studioState,
    required List<ManualDialParameter> availableDials,
    required ManualDialParameter activeDial,
    required bool hasShutter,
    required bool hasIso,
  }) {
    return ConstrainedBox(
      constraints: const BoxConstraints(
        minHeight: LayoutConstants.minTouchTargetSize,
      ),
      child: Padding(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space4,
        ),
        child: Row(
          children: <Widget>[
            if (widget.onToggleAutoExposure != null &&
                (hasShutter || hasIso)) ...<Widget>[
              DialAutoModeToggle(
                buttonKey: FilmicViewfinderKeys.toggleAutoExposureButton,
                isAuto: studioState.isAutoExposure,
                exposureControlMode: studioState.exposureControlMode,
                semanticsLabel: studioState.isAutoExposure
                    ? StringConstants.aeModeAutoSemantics
                    : StringConstants.aeModeManualSemantics,
                onTap: widget.onToggleAutoExposure!,
                onLongPress: widget.onOpenAutoExposureLimits,
              ),
              const SizedBox(width: LayoutConstants.space2),
            ],
            Expanded(
              child: _buildScrollableDialTabs(
                studioState,
                availableDials,
                activeDial,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
