import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import 'rotary_dial_wheel.dart';

/// Compact manual exposure, emulsion, optics & focus strip
/// (`SS`, `ISO`, `EV`, `Grain`, `Size`, `Halat`, `Cont`, `Sat`, `Vign`, `WB`, `Tint`, `MF`)
/// paired with the tactile [RotaryDialWheel]. Automatically scrolls the active
/// dial tab into centered view when selected or cycled.
class ManualDialsStrip extends StatefulWidget {
  const ManualDialsStrip({
    super.key,
    required this.studioState,
    required this.onSelectDial,
    required this.onStepDial,
    required this.onResetActiveDial,
    this.onChangedNormalized,
  });

  final FilmicStudioState studioState;
  final ValueChanged<ManualDialParameter> onSelectDial;
  final ValueChanged<int> onStepDial;
  final VoidCallback onResetActiveDial;
  final ValueChanged<double>? onChangedNormalized;

  @override
  State<ManualDialsStrip> createState() => _ManualDialsStripState();
}

class _ManualDialsStripState extends State<ManualDialsStrip> {
  final Map<ManualDialParameter, GlobalKey> _tabKeys = <ManualDialParameter, GlobalKey>{
    for (final dial in ManualDialParameter.values) dial: GlobalKey(),
  };

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _scrollToActiveDial(animate: false);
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

  void _scrollToActiveDial({required bool animate}) {
    if (!mounted) {
      return;
    }
    final ctx = _tabKeys[widget.studioState.activeDial]?.currentContext;
    if (ctx == null) {
      return;
    }
    Scrollable.ensureVisible(
      ctx,
      alignment: 0.5,
      duration: animate ? const Duration(milliseconds: 180) : Duration.zero,
      curve: Curves.easeOutCubic,
    );
  }

  String _formatDialValue(ManualDialParameter dial) {
    final studioState = widget.studioState;
    return switch (dial) {
      ManualDialParameter.shutterSpeed =>
        AppConstants.formatShutterSpeed(studioState.shutterSpeedS),
      ManualDialParameter.isoSensitivity => '${studioState.activeRecipe.iso}',
      ManualDialParameter.exposureComp => AppConstants.formatSignedEv(
          studioState.activeRecipe.exposureCompensation,
        ),
      ManualDialParameter.grainAmount =>
        '${(studioState.activeRecipe.grainAmount * 100).round()}%',
      ManualDialParameter.grainRoughness =>
        '${studioState.activeRecipe.grainRoughness.toStringAsFixed(2)}×',
      ManualDialParameter.halationAmount =>
        '${(studioState.activeRecipe.halationAmount * 100).round()}%',
      ManualDialParameter.contrast =>
        '${studioState.activeRecipe.contrast.toStringAsFixed(2)}×',
      ManualDialParameter.saturation =>
        '${studioState.activeRecipe.saturation.toStringAsFixed(2)}×',
      ManualDialParameter.vignetteAmount =>
        '${(studioState.activeRecipe.vignetteAmount * 100).round()}%',
      ManualDialParameter.whiteBalanceK =>
        '${studioState.activeRecipe.temperature.round()}K',
      ManualDialParameter.whiteBalanceTint =>
        studioState.activeRecipe.tint >= 0
            ? '+${studioState.activeRecipe.tint.toStringAsFixed(0)}'
            : studioState.activeRecipe.tint.toStringAsFixed(0),
      ManualDialParameter.focusDistance => studioState.isAutoFocus
          ? 'AF'
          : AppConstants.formatFocusDistance(studioState.focusDistanceM),
    };
  }

  double _normalizedDialPosition(ManualDialParameter dial) {
    final studioState = widget.studioState;
    return switch (dial) {
      ManualDialParameter.shutterSpeed => _shutterNormalized(
          studioState.shutterSpeedS,
        ),
      ManualDialParameter.isoSensitivity => _isoNormalized(
          studioState.activeRecipe.iso,
        ),
      ManualDialParameter.exposureComp =>
        ((studioState.activeRecipe.exposureCompensation -
                    AppConstants.minExposureCompEv) /
                (AppConstants.maxExposureCompEv -
                    AppConstants.minExposureCompEv))
            .clamp(0.0, 1.0),
      ManualDialParameter.grainAmount =>
        studioState.activeRecipe.grainAmount.clamp(0.0, 1.0),
      ManualDialParameter.grainRoughness =>
        (studioState.activeRecipe.grainRoughness / 2.0).clamp(0.0, 1.0),
      ManualDialParameter.halationAmount =>
        studioState.activeRecipe.halationAmount.clamp(0.0, 1.0),
      ManualDialParameter.contrast =>
        ((studioState.activeRecipe.contrast - AppConstants.minContrast) /
                (AppConstants.maxContrast - AppConstants.minContrast))
            .clamp(0.0, 1.0),
      ManualDialParameter.saturation =>
        ((studioState.activeRecipe.saturation - AppConstants.minSaturation) /
                (AppConstants.maxSaturation - AppConstants.minSaturation))
            .clamp(0.0, 1.0),
      ManualDialParameter.vignetteAmount =>
        studioState.activeRecipe.vignetteAmount.clamp(0.0, 1.0),
      ManualDialParameter.whiteBalanceK =>
        ((studioState.activeRecipe.temperature -
                    AppConstants.minTemperatureK) /
                (AppConstants.maxTemperatureK - AppConstants.minTemperatureK))
            .clamp(0.0, 1.0),
      ManualDialParameter.whiteBalanceTint =>
        ((studioState.activeRecipe.tint - AppConstants.minTint) /
                (AppConstants.maxTint - AppConstants.minTint))
            .clamp(0.0, 1.0),
      ManualDialParameter.focusDistance =>
        ((studioState.focusDistanceM - AppConstants.minFocusDistanceM) /
                (AppConstants.maxFocusDistanceM -
                    AppConstants.minFocusDistanceM))
            .clamp(0.0, 1.0),
    };
  }

  double _shutterNormalized(double seconds) {
    const stops = AppConstants.standardShutterSeconds;
    for (var i = 0; i < stops.length; i++) {
      if ((stops[i] - seconds).abs() < 1e-5 || seconds <= stops[i]) {
        return i / (stops.length - 1);
      }
    }
    return 1.0;
  }

  double _isoNormalized(int iso) {
    const stops = AppConstants.standardIsoStops;
    for (var i = 0; i < stops.length; i++) {
      if (iso <= stops[i]) {
        return i / (stops.length - 1);
      }
    }
    return 1.0;
  }

  @override
  Widget build(BuildContext context) {
    final activeDial = widget.studioState.activeDial;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        SizedBox(
          height: 36.0,
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space8,
            ),
            child: Row(
              children: <Widget>[
                for (final dial in ManualDialParameter.values)
                  KeyedSubtree(
                    key: _tabKeys[dial],
                    child: _DialSelectorCell(
                      dial: dial,
                      valueText: _formatDialValue(dial),
                      isSelected: dial == activeDial,
                      onTap: () => widget.onSelectDial(dial),
                    ),
                  ),
              ],
            ),
          ),
        ),
        RotaryDialWheel(
          parameterCode: activeDial.code,
          parameterLabel: activeDial.label,
          formattedValue: _formatDialValue(activeDial),
          normalizedPosition: _normalizedDialPosition(activeDial),
          onStepDelta: widget.onStepDial,
          onChangedNormalized: widget.onChangedNormalized,
          onResetDefault: widget.onResetActiveDial,
        ),
      ],
    );
  }
}

class _DialSelectorCell extends StatelessWidget {
  const _DialSelectorCell({
    required this.dial,
    required this.valueText,
    required this.isSelected,
    required this.onTap,
  });

  final ManualDialParameter dial;
  final String valueText;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      key: Key('dial_tab_${dial.name}'),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
        ),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          border: Border(
            bottom: BorderSide(
              color: isSelected
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.hairlineDivider,
              width: isSelected
                  ? LayoutConstants.activeIndicatorThickness
                  : LayoutConstants.hairlineThickness,
            ),
          ),
        ),
        child: Text(
          '${dial.code} $valueText',
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: isSelected
                ? FilmicColors.brassDialAccent
                : FilmicColors.seleniumSecondary,
            fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500,
          ),
        ),
      ),
    );
  }
}
