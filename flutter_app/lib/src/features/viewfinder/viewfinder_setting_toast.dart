import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';

/// Brief letter-spaced confirmation (`ZEBRA · ON`, `GRID · THIRDS`) floated over
/// the viewfinder after a camera-tools toggle, so icon-only controls whose effect
/// is subtle (AF light, tracking, timer, peaking on a flat scene…) still give
/// perceptible feedback. Styled like the film stock callout: no plate, soft
/// shadow, ignores pointers.
class ViewfinderSettingToast extends StatelessWidget {
  const ViewfinderSettingToast({
    super.key,
    required this.label,
    required this.alignment,
    this.counterRotationTurns = 0.0,
  });

  static const Key toastKey = FilmicViewfinderKeys.viewfinderSettingToast;
  static const double _pixelsPerMegapixel = 1000000.0;

  final String? label;
  final AlignmentGeometry alignment;
  final double counterRotationTurns;

  @override
  Widget build(BuildContext context) {
    final text = label;
    return IgnorePointer(
      child: Align(
        alignment: alignment,
        child: AnimatedRotation(
          turns: counterRotationTurns,
          duration: const Duration(
            milliseconds: LayoutConstants.counterRotationDurationMs,
          ),
          child: AnimatedOpacity(
            opacity: text == null ? 0.0 : 1.0,
            duration: const Duration(
              milliseconds: LayoutConstants.stockBannerAnimationDurationMs,
            ),
            curve: Curves.easeOutCubic,
            child: text == null
                ? const SizedBox.shrink()
                : Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                    ),
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Text(
                        text.toUpperCase(),
                        key: toastKey,
                        maxLines: 1,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                          fontSize:
                              LayoutConstants.viewfinderSettingToastFontSize,
                          fontWeight: FontWeight.w500,
                          letterSpacing: LayoutConstants
                              .viewfinderSettingToastLetterSpacing,
                          shadows: const <Shadow>[
                            Shadow(
                              color: FilmicColors.textShadowOverlay,
                              blurRadius: LayoutConstants
                                  .viewfinderSettingToastShadowBlur,
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
          ),
        ),
      ),
    );
  }

  static String _onOff(bool enabled) => enabled
      ? StringConstants.settingToastOn
      : StringConstants.settingToastOff;

  static String _join(String name, String value) =>
      '$name${StringConstants.settingToastSeparator}$value';

  static bool _peakingOn(FilmicStudioState s) =>
      s.activeRecipe.peakingSensitivity >
      LayoutConstants.peakingSensitivityThreshold;

  static String? _describeBorderChange(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) =>
      previous.photoFrameConfig.preset == next.photoFrameConfig.preset
          ? null
          : _join(
              StringConstants.settingToastBorder,
              next.photoFrameConfig.preset.label,
            );

  static String? _describeTimerChange(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) =>
      previous.selfTimer == next.selfTimer
          ? null
          : _join(
              StringConstants.settingToastTimer,
              next.selfTimer == SelfTimerDuration.off
                  ? _onOff(false)
                  : next.selfTimer.code,
            );

  static String? _describeFlashChange(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) =>
      previous.effectiveFlashMode == next.effectiveFlashMode
          ? null
          : _join(
              StringConstants.settingToastFlash,
              next.effectiveFlashMode.label,
            );

  static String? _describeCaptureModeChange(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) =>
      previous.captureMode == next.captureMode ? null : next.captureMode.code;

  static String? _describeRecordingAudioNotice(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) {
    if (previous.recordingState is RecordingActive) {
      return null;
    }
    if (next.recordingState case final RecordingActive active
        when active.audioMutedByPermission) {
      return StringConstants.settingToastMicOffRecordingSilent;
    }
    return null;
  }

  /// Describes a change made from one of the top telemetry plate's status
  /// badges (print border, self-timer, flash, drive mode) or a silent-recording
  /// microphone permission notice, or `null` when none occurred.
  static String? describeBadgeChange(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) =>
      _describeRecordingAudioNotice(previous, next) ??
      _describeBorderChange(previous, next) ??
      _describeTimerChange(previous, next) ??
      _describeFlashChange(previous, next) ??
      _describeCaptureModeChange(previous, next);

  /// Describes the first user-visible camera-tools change between [previous]
  /// and [next], or `null` when none of the toasted settings changed.
  static String? describeChange(
    FilmicStudioState previous,
    FilmicStudioState next,
  ) {
    final audioNotice = _describeRecordingAudioNotice(previous, next);
    if (audioNotice != null) {
      return audioNotice;
    }
    final prevRecipe = previous.activeRecipe;
    final nextRecipe = next.activeRecipe;
    if (previous.gridMode != next.gridMode) {
      return _join(StringConstants.settingToastGrid, next.gridMode.label);
    }
    if (previous.showLevelIndicator != next.showLevelIndicator) {
      return _join(
        StringConstants.settingToastLevel,
        _onOff(next.showLevelIndicator),
      );
    }
    if (prevRecipe.zebraStripesEnabled != nextRecipe.zebraStripesEnabled) {
      return _join(
        StringConstants.settingToastZebra,
        _onOff(nextRecipe.zebraStripesEnabled),
      );
    }
    if (prevRecipe.falseColorEnabled != nextRecipe.falseColorEnabled) {
      return _join(
        StringConstants.settingToastFalseColor,
        _onOff(nextRecipe.falseColorEnabled),
      );
    }
    if (_peakingOn(previous) != _peakingOn(next)) {
      return _join(
          StringConstants.settingToastPeaking, _onOff(_peakingOn(next)));
    }
    if (previous.splitCompareEnabled != next.splitCompareEnabled) {
      return _join(
        StringConstants.settingToastSplit,
        _onOff(next.splitCompareEnabled),
      );
    }
    if (previous.framingViewMode != next.framingViewMode) {
      return next.framingViewMode == FramingViewMode.frameLines
          ? StringConstants.framingModeLinesLabel
          : StringConstants.framingModeCropLabel;
    }
    final lightAndFrameLabel = _describeBorderChange(previous, next) ??
        _describeTimerChange(previous, next) ??
        _describeFlashChange(previous, next);
    if (lightAndFrameLabel != null) {
      return lightAndFrameLabel;
    }
    if (previous.effectiveAfAssistLightMode.isEnabled !=
        next.effectiveAfAssistLightMode.isEnabled) {
      return _join(
        StringConstants.settingToastAfAssist,
        _onOff(next.effectiveAfAssistLightMode.isEnabled),
      );
    }
    final prevTracking = previous.focusExposureHud.afTrackingMode;
    final nextTracking = next.focusExposureHud.afTrackingMode;
    if (prevTracking != nextTracking) {
      return _join(
        StringConstants.settingToastAfTracking,
        nextTracking.settingsPillLabel,
      );
    }
    if (previous.useBayerRawPipeline != next.useBayerRawPipeline) {
      return _join(
        StringConstants.settingToastRawPipeline,
        next.useBayerRawPipeline
            ? StringConstants.proToolRawLabel
            : StringConstants.proToolSrgbLabel,
      );
    }
    final captureModeLabel = _describeCaptureModeChange(previous, next);
    if (captureModeLabel != null) {
      return captureModeLabel;
    }
    if (previous.logRecordingEnabled != next.logRecordingEnabled) {
      return _join(
        StringConstants.settingToastLogVideo,
        _onOff(next.logRecordingEnabled),
      );
    }
    if (previous.autoMacroEnabled != next.autoMacroEnabled) {
      return _join(
        StringConstants.settingToastAutoMacro,
        _onOff(next.autoMacroEnabled),
      );
    }
    if (previous.maxResolutionCaptureEnabled !=
        next.maxResolutionCaptureEnabled) {
      final caps = next.hardwareCapabilities;
      final mp =
          (caps.maxSensorWidth * caps.maxSensorHeight) / _pixelsPerMegapixel;
      final prefix = mp >= 1.0
          ? '${mp.round()}${StringConstants.settingToastMaxResSuffix}'
          : StringConstants.formatMenuMaxResolutionLabel;
      return _join(prefix, _onOff(next.maxResolutionCaptureEnabled));
    }
    if (previous.isAutoExposure != next.isAutoExposure) {
      return _join(
        StringConstants.settingToastExposure,
        next.isAutoExposure
            ? StringConstants.settingToastAuto
            : StringConstants.settingToastManual,
      );
    }
    if (prevRecipe.smartAwb != nextRecipe.smartAwb) {
      return _join(
        StringConstants.settingToastWhiteBalance,
        nextRecipe.smartAwb
            ? StringConstants.settingToastAuto
            : '${nextRecipe.temperature.round()}K',
      );
    }
    return null;
  }
}
