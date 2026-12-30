import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/scopes.dart';
import '../../state/filmic_controller.dart';
import 'diagnostics_workspace_widgets.dart';
import 'photo_frame_swipe_picker.dart';

export 'photo_frame_swipe_picker.dart'
    show
        PhotoFramePreviewArtwork,
        PhotoFramePreviewCarousel,
        PhotoFrameSampleMetadata,
        resolvePhotoFrameSampleMetadata,
        resolvePhotoFrameSamplePreviewBytes,
        showPhotoFrameSwipePickerSheet;

/// Borderless `>= 44dp`-tall settings option button that reserves a brass
/// tally exclusively for active non-`Off` selections; selected `Off` choices
/// render in calm `silverHalidePrimary` weight without an active amber bar.
class SettingsChoiceButton extends StatelessWidget {
  const SettingsChoiceButton({
    super.key,
    required this.label,
    required this.isSelected,
    required this.onTap,
    this.pillKey,
    this.leadingIcon,
    this.isOffOption = false,
  });

  static const double _pillTouchMinWidth = LayoutConstants.minTouchTargetSize;
  static const double _maxMonospaceGlyphAdvance = 6.75;
  static const double _iconSlotExtraWidth = 18.0;
  static const double _symmetricEdgePairCount = 2.0;
  static const double _pillHorizontalChrome =
      _symmetricEdgePairCount *
      (LayoutConstants.space6 + LayoutConstants.fineHairlineThickness);

  final Key? pillKey;
  final String label;
  final bool isSelected;
  final VoidCallback onTap;
  final Widget? leadingIcon;
  final bool isOffOption;

  static double _maxPillVisualWidth(int glyphCount, {required bool hasIcon}) {
    return math.max(
      _pillTouchMinWidth,
      glyphCount * _maxMonospaceGlyphAdvance +
          _pillHorizontalChrome +
          (hasIcon ? _iconSlotExtraWidth : 0.0),
    );
  }

  @override
  Widget build(BuildContext context) {
    final showActiveTally = isSelected && !isOffOption;
    final textColor = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    final textStyle = FilmicTheme.captionMonoStyle.copyWith(
      fontSize: LayoutConstants.chemistryOptionChipFontSize,
      color: textColor,
      fontWeight: showActiveTally
          ? FontWeight.w700
          : (isSelected ? FontWeight.w600 : FontWeight.w500),
      fontFeatures: const <ui.FontFeature>[ui.FontFeature.tabularFigures()],
    );
    return InkWell(
      key: pillKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
          minWidth: _pillTouchMinWidth,
        ),
        child: Center(
          widthFactor: LayoutConstants.unscaledCropFactor,
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: Container(
            constraints: BoxConstraints(
              minHeight: LayoutConstants.actionPillMinHeight,
              maxWidth: _maxPillVisualWidth(
                label.runes.length,
                hasIcon: leadingIcon != null,
              ),
            ),
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
              vertical: LayoutConstants.space4,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                FittedBox(
                  fit: BoxFit.scaleDown,
                  child: leadingIcon == null
                      ? Text(
                          label,
                          maxLines: 1,
                          softWrap: false,
                          style: textStyle,
                        )
                      : Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            leadingIcon!,
                            if (label.isNotEmpty) ...<Widget>[
                              const SizedBox(width: LayoutConstants.space4),
                              Text(
                                label,
                                maxLines: 1,
                                softWrap: false,
                                style: textStyle,
                              ),
                            ],
                          ],
                        ),
                ),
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

/// Custom vector icon button for Focus Peaking (`Off` monochrome slash-circle
/// and `Red` / `Green` / `Blue` / `Amber` colored swatch dots) with `44×44dp`
/// hit target, upward `Tooltip`, and full screen-reader `Semantics`.
class PeakingColorSwatchButton extends StatelessWidget {
  const PeakingColorSwatchButton({
    super.key,
    required this.buttonKey,
    required this.peakingColor,
    required this.isSelected,
    required this.onTap,
  });

  static const double _glyphSize = 16.0;
  static const double _swatchTallyWidth = 10.0;

  final Key buttonKey;

  /// `null` renders the monochrome slash-circle `Off` glyph; non-null renders
  /// the colored swatch dot for that [FocusPeakingColor].
  final FocusPeakingColor? peakingColor;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final optionLabel = peakingColor?.label ?? StringConstants.settingToastOff;
    final semanticsLabel =
        '${StringConstants.settingsPeakingColorSemanticsPrefix}$optionLabel';
    final showActiveTally = isSelected && peakingColor != null;
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel,
      excludeSemantics: true,
      child: Tooltip(
        message: optionLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          customBorder: const CircleBorder(),
          onTap: onTap,
          child: SizedBox.square(
            dimension: LayoutConstants.minTouchTargetSize,
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  CustomPaint(
                    size: const Size.square(_glyphSize),
                    painter: _PeakingSwatchPainter(
                      swatchColor: peakingColor?.color,
                      isSelected: isSelected,
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(
                    isActive: showActiveTally,
                    width: _swatchTallyWidth,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _PeakingSwatchPainter extends CustomPainter {
  const _PeakingSwatchPainter({
    required this.swatchColor,
    required this.isSelected,
  });

  static const double _offCircleRadiusFraction = 0.35;
  static const double _offSlashRadiusFraction = 0.25;
  static const double _dotRadiusFraction = 0.28;
  static const double _selectedDotRadiusFraction = 0.30;
  static const double _selectedHaloRadiusFraction = 0.43;
  static const double _selectedHaloStrokeWidth = 1.25;
  static const double _unselectedSwatchAlpha = 0.82;

  final Color? swatchColor;
  final bool isSelected;

  @override
  void paint(Canvas canvas, Size size) {
    final dim = math.min(size.width, size.height);
    if (dim <= 0.0) {
      return;
    }
    final center = Offset(
      size.width * LayoutConstants.verticalCenterRatio,
      size.height * LayoutConstants.verticalCenterRatio,
    );
    final color = swatchColor;
    if (color == null) {
      final stroke = Paint()
        ..color = isSelected
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
        ..strokeCap = StrokeCap.round;
      canvas.drawCircle(center, dim * _offCircleRadiusFraction, stroke);
      final slashDelta = dim * _offSlashRadiusFraction;
      canvas.drawLine(
        Offset(center.dx - slashDelta, center.dy + slashDelta),
        Offset(center.dx + slashDelta, center.dy - slashDelta),
        stroke,
      );
      return;
    }
    final fill = Paint()
      ..color = isSelected
          ? color
          : color.withValues(alpha: _unselectedSwatchAlpha)
      ..style = PaintingStyle.fill;
    final dotRadius =
        dim * (isSelected ? _selectedDotRadiusFraction : _dotRadiusFraction);
    canvas.drawCircle(center, dotRadius, fill);
    if (isSelected) {
      final ring = Paint()
        ..color = FilmicColors.silverHalidePrimary
        ..style = PaintingStyle.stroke
        ..strokeWidth = _selectedHaloStrokeWidth;
      canvas.drawCircle(center, dim * _selectedHaloRadiusFraction, ring);
    }
  }

  @override
  bool shouldRepaint(covariant _PeakingSwatchPainter oldDelegate) =>
      oldDelegate.swatchColor != swatchColor ||
      oldDelegate.isSelected != isSelected;
}

/// Auto-Exposure guardrails section (`Max ISO`, `Min Shutter`, `Min ISO`, `Max Shutter`)
/// and `AWB Metering` inside `DiagnosticsWorkspace`.
class DiagnosticsAutoExposureSection extends StatelessWidget {
  const DiagnosticsAutoExposureSection({
    super.key,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final guardrails = studioState.autoExposureGuardrails;
    final canIso = studioState.canControlIso;
    final canShutter = studioState.canControlShutterSpeed;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const DiagnosticsSectionLabel(
          title: StringConstants.settingsAutoExposureSection,
        ),
        if (canIso && canShutter)
          DiagnosticsSettingsPillRow(
            label: FilmicQrAndExposureStrings.settingsExposureModeLabel,
            children: <Widget>[
              for (final mode in ExposureControlMode.values)
                SettingsChoiceButton(
                  pillKey: FilmicQrAndExposureKeys.settingsExposureModeChip(
                    mode.name,
                  ),
                  label: switch (mode) {
                    ExposureControlMode.auto =>
                      FilmicQrAndExposureStrings.exposureModeAutoCode,
                    ExposureControlMode.shutterPriority =>
                      FilmicQrAndExposureStrings
                          .exposureModeShutterPriorityCode,
                    ExposureControlMode.isoPriority =>
                      FilmicQrAndExposureStrings.exposureModeIsoPriorityCode,
                    ExposureControlMode.manual =>
                      FilmicQrAndExposureStrings.exposureModeManualCode,
                  },
                  isSelected:
                      (studioState.isAutoExposure
                          ? studioState.exposureControlMode
                          : ExposureControlMode.manual) ==
                      mode,
                  onTap: () =>
                      unawaited(controller.setExposureControlMode(mode)),
                ),
            ],
          ),
        if (canIso)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsMaxIsoLabel,
            children: <Widget>[
              for (final preset in MaxIsoPreset.values)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.aeMaxIso(preset.name),
                  label: preset.label,
                  isSelected: guardrails.maxIso == preset,
                  isOffOption: preset == MaxIsoPreset.off,
                  onTap: () => controller.setMaxIsoPreset(preset),
                ),
            ],
          ),
        if (canShutter)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsMinShutterLabel,
            children: <Widget>[
              for (final preset in MinShutterPreset.values)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.aeMinShutter(preset.name),
                  label: preset.label,
                  isSelected: guardrails.minShutter == preset,
                  isOffOption: preset == MinShutterPreset.off,
                  onTap: () => controller.setMinShutterPreset(preset),
                ),
            ],
          ),
        if (canIso)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsMinIsoLabel,
            children: <Widget>[
              for (final preset in MinIsoPreset.values)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.aeMinIso(preset.name),
                  label: preset.label,
                  isSelected: guardrails.minIso == preset,
                  isOffOption: preset == MinIsoPreset.off,
                  onTap: () => controller.setMinIsoPreset(preset),
                ),
            ],
          ),
        if (canShutter)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsMaxShutterLabel,
            children: <Widget>[
              for (final preset in MaxShutterPreset.values)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.aeMaxShutter(preset.name),
                  label: preset.label,
                  isSelected: guardrails.maxShutter == preset,
                  isOffOption: preset == MaxShutterPreset.off,
                  onTap: () => controller.setMaxShutterPreset(preset),
                ),
            ],
          ),
        DiagnosticsSettingsPillRow(
          key: FilmicSettingsKeys.settingsAwbMeteringRow,
          label: StringConstants.settingsAwbMeteringLabel,
          children: <Widget>[
            for (final algo in AwbAlgorithm.values)
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.settingsAwbAlgo(algo.name),
                label: algo.code,
                isSelected: studioState.awbAlgorithm == algo,
                onTap: () => controller.selectAwbAlgorithm(algo),
              ),
          ],
        ),
      ],
    );
  }
}

/// Frame style & metadata field rows inside `CAPTURE & FRAMING` in `DiagnosticsWorkspace`.
class DiagnosticsPhotoFrameRows extends StatelessWidget {
  const DiagnosticsPhotoFrameRows({
    super.key,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final frameConfig = controller.effectivePhotoFrameConfig;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        PhotoFramePreviewCarousel(
          studioState: studioState,
          controller: controller,
          frameConfig: frameConfig,
        ),
        if (frameConfig.isEnabled)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsFrameFieldsLabel,
            children: <Widget>[
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.photoFrameFieldFilmSim,
                label: StringConstants.frameFieldFilmSimLabel,
                isSelected: frameConfig.showFilmSimulation,
                leadingIcon: FilmSimExtractVectorIcon(
                  size: LayoutConstants.space12,
                  isActive: frameConfig.showFilmSimulation,
                  color: frameConfig.showFilmSimulation
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                ),
                onTap: () => controller.setPhotoFrameShowFilmSimulation(
                  !frameConfig.showFilmSimulation,
                ),
              ),
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.photoFrameFieldExif,
                label: StringConstants.frameFieldExposureLabel,
                isSelected: frameConfig.showExposureMetadata,
                leadingIcon: ApertureIrisIcon(
                  size: LayoutConstants.space12,
                  color: frameConfig.showExposureMetadata
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                ),
                onTap: () => controller.setPhotoFrameShowExposureMetadata(
                  !frameConfig.showExposureMetadata,
                ),
              ),
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.photoFrameFieldCaption,
                label: StringConstants.frameFieldCaptionLabel,
                isSelected: frameConfig.showCaptionLabel,
                leadingIcon: CalendarRollHashVectorIcon(
                  size: LayoutConstants.space12,
                  color: frameConfig.showCaptionLabel
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                ),
                onTap: () => controller.setPhotoFrameShowCaptionLabel(
                  !frameConfig.showCaptionLabel,
                ),
              ),
            ],
          ),
      ],
    );
  }
}

/// Analog Film Roll Mode (`Off` / `24 Exp` / `36 Exp` + conditional `No Peeking`)
/// section inside `DiagnosticsWorkspace`.
class DiagnosticsFilmRollSection extends StatelessWidget {
  const DiagnosticsFilmRollSection({
    super.key,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final session = studioState.filmRollSession;
    final canRewind =
        session.phase == FilmRollPhase.active ||
        session.phase == FilmRollPhase.readyToRewind;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const DiagnosticsSectionLabel(
          title: StringConstants.settingsFilmRollSection,
        ),
        DiagnosticsSettingsPillRow(
          label: StringConstants.settingsFilmRollLabel,
          children: <Widget>[
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsFilmRollOff,
              label: StringConstants.settingsFilmRollOffLabel,
              isSelected: !session.isLoaded,
              isOffOption: true,
              onTap: () => unawaited(controller.unloadFilmRoll()),
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsFilmRoll24,
              label: StringConstants.filmRoll24ExpLabel,
              isSelected:
                  session.isLoaded &&
                  session.capacity == FilmRollCapacity.exp24,
              onTap: () => unawaited(
                controller.loadFilmRoll(capacity: FilmRollCapacity.exp24),
              ),
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsFilmRoll36,
              label: StringConstants.filmRoll36ExpLabel,
              isSelected:
                  session.isLoaded &&
                  session.capacity == FilmRollCapacity.exp36,
              onTap: () => unawaited(
                controller.loadFilmRoll(capacity: FilmRollCapacity.exp36),
              ),
            ),
            if (session.isLoaded && canRewind)
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.settingsRewindRollButton,
                label: StringConstants.filmRollRewindLabel,
                isSelected: session.phase == FilmRollPhase.readyToRewind,
                onTap: () => unawaited(controller.rewindFilmRoll()),
              ),
          ],
        ),
        if (session.isLoaded) ...<Widget>[
          DiagnosticsSettingsPillRow(
            label: StringConstants.filmRollNoPeekingLabel,
            children: <Widget>[
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.settingsRollNoPeekingOff,
                label: StringConstants.settingsGpsOffLabel,
                isSelected: !session.noPeeking,
                isOffOption: true,
                onTap: () => unawaited(controller.setRollNoPeeking(false)),
              ),
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.settingsRollNoPeekingOn,
                label: StringConstants.settingsGpsOnLabel,
                isSelected: session.noPeeking,
                onTap: () => unawaited(controller.setRollNoPeeking(true)),
              ),
            ],
          ),
          DiagnosticsSummaryRow(
            label: StringConstants.settingsFilmRollStatusLabel,
            value:
                'Roll #${session.rollNumber} · ${session.lockedStockName} · '
                '${session.exposuresTaken}/${session.capacity.exposures}',
            valueColor: FilmicColors.silverHalidePrimary,
          ),
        ],
      ],
    );
  }
}

/// Low-intensity AF-Assist Light (`Off` / `Low`) row inside `CAPTURE & FRAMING`.
///
/// Flash itself lives 1 tap away in Camera Tools and is intentionally not
/// duplicated here.
class DiagnosticsFlashAndAfAssistRows extends StatelessWidget {
  const DiagnosticsFlashAndAfAssistRows({
    super.key,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final caps = studioState.hardwareCapabilities;
    final supportsTorch =
        studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench ||
        !caps.hasCameraHardware ||
        caps.supportsTorch;
    if (!supportsTorch) {
      return const SizedBox.shrink();
    }
    return DiagnosticsSettingsPillRow(
      label: StringConstants.settingsAfAssistLabel,
      children: <Widget>[
        for (final mode in AfAssistLightMode.values)
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.settingsAfAssist(mode.name),
            label: mode.label,
            isSelected: studioState.afAssistLightMode == mode,
            isOffOption: mode == AfAssistLightMode.off,
            onTap: () => controller.setAfAssistLightMode(mode),
          ),
      ],
    );
  }
}

/// Set-and-forget viewfinder assists: horizon level (`Off` / `On`) and
/// framing view (`Frame Lines` / `Crop View`, shown only when an active crop or
/// aspect mask gives it a visible effect).
class DiagnosticsViewfinderAssistRows extends StatelessWidget {
  const DiagnosticsViewfinderAssistRows({
    super.key,
    required this.studioState,
    required this.controller,
  });

  static const String _horizonLevelKeyPrefix = 'settings_horizon_level';
  static const String _qrScannerKeyPrefix = 'settings_qr_scanner';

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final framingMode = studioState.framingViewMode;
    final levelOn = studioState.showLevelIndicator;
    final qrOn = studioState.qrScannerEnabled;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        DiagnosticsSettingsPillRow(
          label: StringConstants.proToolHorizonLevelSemantics,
          children: <Widget>[
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsOnOff(
                _horizonLevelKeyPrefix,
                isOn: false,
              ),
              label: StringConstants.settingToastOff,
              isSelected: !levelOn,
              isOffOption: true,
              onTap: () {
                if (levelOn) {
                  controller.toggleHorizonLevelIndicator();
                }
              },
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsOnOff(
                _horizonLevelKeyPrefix,
                isOn: true,
              ),
              label: StringConstants.settingToastOn,
              isSelected: levelOn,
              onTap: () {
                if (!levelOn) {
                  controller.toggleHorizonLevelIndicator();
                }
              },
            ),
          ],
        ),
        DiagnosticsSettingsPillRow(
          label: FilmicQrAndExposureStrings.settingsQrScannerLabel,
          children: <Widget>[
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsOnOff(
                _qrScannerKeyPrefix,
                isOn: false,
              ),
              label: StringConstants.settingToastOff,
              isSelected: !qrOn,
              isOffOption: true,
              onTap: () => controller.setQrScannerEnabled(false),
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsOnOff(
                _qrScannerKeyPrefix,
                isOn: true,
              ),
              label: StringConstants.settingToastOn,
              isSelected: qrOn,
              onTap: () => controller.setQrScannerEnabled(true),
            ),
          ],
        ),
        if (studioState.framingViewModeHasVisibleEffect)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsFramingViewLabel,
            children: <Widget>[
              for (final mode in FramingViewMode.values)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.settingsFramingView(mode.name),
                  label: mode == FramingViewMode.frameLines
                      ? StringConstants.framingModeLinesLabel
                      : StringConstants.framingModeCropLabel,
                  isSelected: framingMode == mode,
                  leadingIcon: FramingViewModeVectorIcon(
                    isFrameLines: mode == FramingViewMode.frameLines,
                    size: LayoutConstants.space12,
                  ),
                  onTap: () {
                    if (framingMode != mode) {
                      controller.toggleFramingViewMode();
                    }
                  },
                ),
            ],
          ),
      ],
    );
  }
}
