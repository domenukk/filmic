import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'pro_tools_hud.dart';
import 'rangefinder_aspect_selector.dart';
import 'top_thermal_pressure_indicator.dart';
import 'viewfinder_chrome_placement.dart';

export 'capture_format_menu.dart'
    show CaptureFormatMenuButton, CaptureFormatSheet;
export 'pro_tools_hud.dart' show ProToolsHudBar, TelemetryHeaderButton;
export 'rangefinder_aspect_selector.dart'
    show
        RangefinderAspectGateVectorIcon,
        RangefinderAspectPickerStrip,
        RangefinderAspectSelectorButton,
        kRangefinderAspectPresets;
export 'top_thermal_pressure_indicator.dart' show TopThermalPressureIndicator;

/// Minimal top camera bar displaying essential exposure settings (`AE · 1/125 · ƒ/1.4 · ISO 400`),
/// unified Rangefinder Aspect Selector (`Full`, `3:2`, `1:1`, `4:5`, `16:9`, `65:24`),
/// and an expandable camera tools & drive assist bar (`ProToolsHudBar`).
class TopTelemetryPlate extends StatefulWidget {
  const TopTelemetryPlate({
    super.key,
    required this.studioState,
    required this.showManualDials,
    required this.showToolsBar,
    this.showFormatSheet = false,
    required this.showLiveScopes,
    required this.onToggleManualDials,
    required this.onToggleToolsBar,
    required this.onToggleLiveScopes,
    required this.onToggleZebra,
    required this.onToggleFocusPeaking,
    required this.onCycleCaptureMode,
    this.onOpenFormatSheet,
    this.onReturnToSinglePhoto,
    this.onCycleSelfTimer,
    this.onOpenSettings,
    this.onSelectFramingAspectRatio,
    this.onToggleSquareMode,
    this.onCycleFlashMode,
    this.onDisableFlashMode,
    this.onSelectPhotoFramePreset,
    this.onResetExposureBias,
    this.renderInlineToolsBar = true,
    this.renderInlineAspectPicker = true,
    this.transparentSurface = false,
    this.plateHeight = LayoutConstants.topTelemetryPlateHeight,
    this.isAspectPickerOpen,
    this.onAspectPickerOpenChanged,
    this.thermalPressure,
  });

  final FilmicStudioState studioState;
  final bool showManualDials;
  final bool showToolsBar;
  final bool showFormatSheet;
  final bool renderInlineToolsBar;

  /// When false the parent renders the aspect picker in its own panel slot
  /// (the viewfinder deck), and the plate only shows the trigger button.
  final bool renderInlineAspectPicker;
  final bool transparentSurface;
  final double plateHeight;
  final bool showLiveScopes;
  final VoidCallback onToggleManualDials;
  final VoidCallback onToggleToolsBar;
  final VoidCallback onToggleLiveScopes;
  final VoidCallback onToggleZebra;
  final VoidCallback onToggleFocusPeaking;
  final VoidCallback onCycleCaptureMode;
  final VoidCallback? onOpenFormatSheet;
  final VoidCallback? onReturnToSinglePhoto;
  final VoidCallback? onCycleSelfTimer;
  final VoidCallback? onOpenSettings;
  final ValueChanged<FramingAspectRatio>? onSelectFramingAspectRatio;
  final VoidCallback? onToggleSquareMode;
  final VoidCallback? onCycleFlashMode;
  final VoidCallback? onDisableFlashMode;
  final ValueChanged<PhotoFramePreset>? onSelectPhotoFramePreset;
  final VoidCallback? onResetExposureBias;

  /// Optional controlled aspect-picker state. When [onAspectPickerOpenChanged]
  /// is provided the parent owns the open flag (so it can keep a single
  /// viewfinder pop-out open at a time); otherwise the plate manages it locally.
  final bool? isAspectPickerOpen;
  final ValueChanged<bool>? onAspectPickerOpenChanged;

  /// Optional explicit thermal pressure override (used by standalone widget tests;
  /// when omitted inside a [ProviderScope], watches [cameraThermalPressureProvider]).
  final CameraThermalPressure? thermalPressure;

  /// True when hardware exposes interactive variable-aperture blades (`supportsVariableAperture`).
  bool get hasInteractiveVariableAperture =>
      studioState.hardwareCapabilities.supportsVariableAperture;

  @override
  State<TopTelemetryPlate> createState() => _TopTelemetryPlateState();
}

class _TopTelemetryPlateState extends State<TopTelemetryPlate> {
  static const double _compactTopPlateWidthThreshold = 400.0;
  static const double _isoPriorityModeSlotWidth = 24.0;

  bool _localAspectPickerOpen = false;

  FilmicStudioState get _studioState => widget.studioState;

  double get _effectiveTouchHeight =>
      math.min(LayoutConstants.minTouchTargetSize, widget.plateHeight);

  bool get _isAspectPickerOpen => widget.onAspectPickerOpenChanged != null
      ? (widget.isAspectPickerOpen ?? false)
      : _localAspectPickerOpen;

  void _setAspectPickerOpen(bool open) {
    final controlledCallback = widget.onAspectPickerOpenChanged;
    if (controlledCallback != null) {
      if (open != _isAspectPickerOpen) {
        controlledCallback(open);
      }
      return;
    }
    if (open != _localAspectPickerOpen) {
      setState(() => _localAspectPickerOpen = open);
    }
  }

  @override
  void didUpdateWidget(covariant TopTelemetryPlate oldWidget) {
    super.didUpdateWidget(oldWidget);
    final panelOpened =
        (widget.showToolsBar && !oldWidget.showToolsBar) ||
        (widget.showManualDials && !oldWidget.showManualDials);
    if (panelOpened && _localAspectPickerOpen) {
      _localAspectPickerOpen = false;
    }
  }

  double get _uiCounterRotationTurns =>
      resolveViewfinderUiCounterRotationTurnsForContext(context, _studioState);

  Widget _withCounterRotation(Widget child, {Key? rotationKey}) {
    return AnimatedRotation(
      key: rotationKey,
      turns: _uiCounterRotationTurns,
      duration: const Duration(
        milliseconds: LayoutConstants.counterRotationDurationMs,
      ),
      child: child,
    );
  }

  void _selectFramingAspect(BuildContext context, FramingAspectRatio ratio) {
    _setAspectPickerOpen(false);
    final selectCallback = widget.onSelectFramingAspectRatio;
    if (selectCallback != null) {
      selectCallback(ratio);
      return;
    }
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
        null) {
      ProviderScope.containerOf(context, listen: false)
          .read(filmicStudioControllerProvider.notifier)
          .setFramingAspectRatio(ratio);
      return;
    }
    final current = _studioState.activeRecipe.typedFramingMask;
    if (ratio == FramingAspectRatio.ratio1x1 ||
        current == FramingAspectRatio.ratio1x1) {
      widget.onToggleSquareMode?.call();
    }
  }

  Widget _buildActiveDriveIndicatorButton() {
    final isVideo = _studioState.captureMode == CaptureMode.video;
    return Tooltip(
      message: StringConstants.formatBadgeReturnTooltip,
      waitDuration: const Duration(
        milliseconds: LayoutConstants.tooltipWaitDurationMs,
      ),
      child: InkWell(
        key: FilmicViewfinderKeys.topActiveDriveModeIndicator,
        customBorder: const CircleBorder(),
        onTap: widget.onReturnToSinglePhoto ?? widget.onCycleCaptureMode,
        onLongPress: widget.onOpenFormatSheet,
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: _effectiveTouchHeight,
          ),
          child: Center(
            widthFactor: LayoutConstants.unscaledCropFactor,
            heightFactor: LayoutConstants.unscaledCropFactor,
            child: Container(
              width: LayoutConstants.toolsButtonSize,
              height: LayoutConstants.toolsButtonSize,
              alignment: Alignment.center,
              child: _withCounterRotation(
                isVideo
                    ? CinemaVideoModeVectorIcon(
                        isLog: _studioState.logRecordingEnabled,
                        size: LayoutConstants.settingsIconSize,
                        color: FilmicColors.brassDialAccent,
                      )
                    : const ProToolChipVectorIcon(
                        kind: ProToolVectorKind.captureDrive,
                        size: LayoutConstants.settingsIconSize,
                        isActive: true,
                        color: FilmicColors.brassDialAccent,
                      ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  bool get _isShowingNoCameraPlate =>
      _studioState.feedSourceMode != CameraFeedSourceMode.calibrationBench &&
      _studioState.liveFrame == null &&
      _studioState.missingFramePlate == ViewfinderPlateKind.noCamera;

  bool _canShowActiveFlashBadge(FlashMode effectiveFlash) {
    if (!effectiveFlash.isActive) {
      return false;
    }
    if (_studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      return true;
    }
    final caps = _studioState.hardwareCapabilities;
    return effectiveFlash.isContinuousTorch
        ? caps.supportsTorch
        : caps.supportsFlash;
  }

  void _cycleSelfTimerFallback(BuildContext context) {
    final callback = widget.onCycleSelfTimer;
    if (callback != null) {
      callback();
      return;
    }
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
        null) {
      ProviderScope.containerOf(
        context,
        listen: false,
      ).read(filmicStudioControllerProvider.notifier).cycleSelfTimer();
    }
  }

  void _cycleFlashModeFallback(BuildContext context) {
    final callback = widget.onCycleFlashMode;
    if (callback != null) {
      callback();
      return;
    }
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
        null) {
      ProviderScope.containerOf(
        context,
        listen: false,
      ).read(filmicStudioControllerProvider.notifier).cycleFlashMode();
    }
  }

  void _disableFlashModeFallback(BuildContext context) {
    final callback = widget.onDisableFlashMode;
    if (callback != null) {
      callback();
      return;
    }
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
        null) {
      ProviderScope.containerOf(context, listen: false)
          .read(filmicStudioControllerProvider.notifier)
          .setFlashMode(FlashMode.off);
    }
  }

  void _selectPhotoFramePreset(BuildContext context, PhotoFramePreset preset) {
    final callback = widget.onSelectPhotoFramePreset;
    if (callback != null) {
      callback(preset);
      return;
    }
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
        null) {
      ProviderScope.containerOf(context, listen: false)
          .read(filmicStudioControllerProvider.notifier)
          .setPhotoFramePreset(preset);
    }
  }

  /// Active print border badge (only while a border is on): tap cycles the
  /// preset, long-press turns the border off. Selecting borders lives in
  /// Camera Settings.
  Widget _buildInlineActiveModifiersCluster(BuildContext context) {
    FilmicStudioController? resolveCtrl() =>
        context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
            null
        ? ProviderScope.containerOf(
            context,
            listen: false,
          ).read(filmicStudioControllerProvider.notifier)
        : null;
    return InlineActiveModifiersCluster(
      bypassed: _studioState.modifiersBypassed,
      items: _studioState.activeModifiers
          .map(
            (m) => (
              kind: m.kind,
              isStripped: m.blendMode == ModifierBlendMode.stripToZero,
              enabled: m.enabled,
            ),
          )
          .toList(growable: false),
      onTap: () => resolveCtrl()?.toggleBypassAllModifiers(),
      onLongPress: () {
        final ctrl = resolveCtrl();
        if (ctrl != null) {
          ctrl.selectFilmLabSection(FilmLabSection.splitToning);
          ctrl.selectWorkspace(WorkspaceTab.filmLab);
        }
      },
    );
  }

  Widget _buildActivePhotoFrameBadge(BuildContext context) {
    final preset = _studioState.photoFrameConfig.preset;
    return TelemetryHeaderButton(
      pillKey: FilmicViewfinderKeys.proHudFrameBadge,
      iconWidget: PhotoFramePresetVectorIcon(
        preset: preset,
        size: LayoutConstants.space14,
        isActive: true,
        color: FilmicColors.brassDialAccent,
      ),
      label: '',
      semanticsLabel:
          '${StringConstants.proToolPhotoFramePrefix}${preset.label}',
      tooltipMessage: StringConstants.photoFrameBadgeTooltip,
      isActive: true,
      activeColor: FilmicColors.brassDialAccent,
      counterRotationTurns: _uiCounterRotationTurns,
      onTap: () => _selectPhotoFramePreset(context, preset.nextPreset),
      onLongPress: () => _selectPhotoFramePreset(context, PhotoFramePreset.off),
    );
  }

  bool _canShowAspectSelector(BuildContext context) =>
      widget.onSelectFramingAspectRatio != null ||
      widget.onToggleSquareMode != null ||
      context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
          null;

  @override
  Widget build(BuildContext context) {
    final recipe = _studioState.activeRecipe;
    final peakingActive =
        recipe.peakingSensitivity > LayoutConstants.peakingSensitivityThreshold;
    final effectiveFlash = _studioState.effectiveFlashMode;
    final showFlashBadge = _canShowActiveFlashBadge(effectiveFlash);
    final activeAspect = recipe.typedFramingMask;
    final isMenuExpanded = widget.showToolsBar || widget.showFormatSheet;
    final showAspectSelector =
        _canShowAspectSelector(context) &&
        !isMenuExpanded &&
        !_studioState.captureMode.isVideo &&
        !_studioState.isRecordingVideo;

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (_isAspectPickerOpen &&
            showAspectSelector &&
            widget.renderInlineAspectPicker)
          RangefinderAspectPickerStrip(
            activeAspect: activeAspect,
            onSelectAspect: (ratio) => _selectFramingAspect(context, ratio),
          ),
        Container(
          height: widget.plateHeight,
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space10,
          ),
          color: widget.transparentSurface
              ? Colors.transparent
              : FilmicColors.obsidianChassis,
          child: LayoutBuilder(
            builder: (context, plateConstraints) {
              final isCompact =
                  plateConstraints.maxWidth < _compactTopPlateWidthThreshold;
              final gapWidth = isCompact
                  ? LayoutConstants.space2
                  : LayoutConstants.space6;
              final itemGap = SizedBox(width: gapWidth);
              final statusBadges = <Widget>[
                _buildThermalPressureSlot(context, itemGap),
                if (_studioState.selfTimer !=
                    SelfTimerDuration.off) ...<Widget>[
                  TelemetryHeaderButton(
                    pillKey: FilmicViewfinderKeys.topSelfTimerBadge,
                    svgKind: ProToolVectorKind.selfTimer,
                    label: _studioState.selfTimer.code,
                    semanticsLabel:
                        '${StringConstants.proToolSelfTimerPrefix}${_studioState.selfTimer.label}',
                    isActive: true,
                    activeColor: FilmicColors.brassDialAccent,
                    counterRotationTurns: _uiCounterRotationTurns,
                    onTap:
                        widget.onCycleSelfTimer ??
                        () => _cycleSelfTimerFallback(context),
                    flat: true,
                  ),
                  itemGap,
                ],
                if (showFlashBadge) ...<Widget>[
                  TelemetryHeaderButton(
                    pillKey: FilmicViewfinderKeys.topFlashModeBadge,
                    iconWidget: FlashModeVectorIcon(
                      mode: effectiveFlash,
                      size: LayoutConstants.space14,
                      color: FilmicColors.brassDialAccent,
                    ),
                    label: '',
                    semanticsLabel:
                        '${StringConstants.proToolFlashPrefix}${effectiveFlash.label}',
                    tooltipMessage: StringConstants.flashTopBadgeTooltip,
                    isActive: true,
                    activeColor: FilmicColors.brassDialAccent,
                    counterRotationTurns: _uiCounterRotationTurns,
                    onTap: () => _cycleFlashModeFallback(context),
                    onLongPress: () => _disableFlashModeFallback(context),
                    flat: true,
                  ),
                  itemGap,
                ],
                if (_studioState.activeModifiers.isNotEmpty) ...<Widget>[
                  _buildInlineActiveModifiersCluster(context),
                  itemGap,
                ],
                if (_studioState.photoFrameConfig.isEnabled) ...<Widget>[
                  _buildActivePhotoFrameBadge(context),
                  itemGap,
                ],
                if (_studioState.captureMode.isSpecialDriveOrVideoMode &&
                    !widget.showToolsBar &&
                    !widget.showFormatSheet) ...<Widget>[
                  _buildActiveDriveIndicatorButton(),
                  itemGap,
                ],
                if (showAspectSelector) ...<Widget>[
                  RangefinderAspectSelectorButton(
                    activeAspect: activeAspect,
                    isPickerOpen: _isAspectPickerOpen,
                    counterRotationTurns: _uiCounterRotationTurns,
                    onTap: () => _setAspectPickerOpen(!_isAspectPickerOpen),
                    onLongPressReset: () => _selectFramingAspect(
                      context,
                      FramingAspectRatio.openGate,
                    ),
                  ),
                  itemGap,
                ],
              ];
              final reservedExposureWidth = _isShowingNoCameraPlate
                  ? 0.0
                  : LayoutConstants.topPlateMinExposureSlotWidth + gapWidth;
              final maxStatusStripWidth = plateConstraints.maxWidth.isFinite
                  ? math.max(
                      0.0,
                      plateConstraints.maxWidth -
                          LayoutConstants.minTouchTargetSize -
                          reservedExposureWidth,
                    )
                  : double.infinity;
              return Row(
                mainAxisAlignment: _isShowingNoCameraPlate
                    ? MainAxisAlignment.center
                    : MainAxisAlignment.start,
                children: <Widget>[
                  if (!_isShowingNoCameraPlate) ...<Widget>[
                    Expanded(
                      child: Align(
                        alignment: Alignment.centerLeft,
                        child: _buildExposureReadoutPill(),
                      ),
                    ),
                    itemGap,
                  ],
                  ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: maxStatusStripWidth),
                    child: HorizontalEdgeFadeMask(
                      stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                      child: SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        primary: false,
                        physics: const BouncingScrollPhysics(),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: statusBadges,
                        ),
                      ),
                    ),
                  ),
                  _buildToolsToggleButton(),
                ],
              );
            },
          ),
        ),
        if (widget.showToolsBar && widget.renderInlineToolsBar)
          ProToolsHudBar(
            studioState: _studioState,
            peakingActive: peakingActive,
            showLiveScopes: widget.showLiveScopes,
            transparentSurface: widget.transparentSurface,
            onToggleZebra: widget.onToggleZebra,
            onToggleFocusPeaking: widget.onToggleFocusPeaking,
            onToggleLiveScopes: widget.onToggleLiveScopes,
            onCycleCaptureMode: widget.onCycleCaptureMode,
            onOpenFormatSheet: widget.onOpenFormatSheet,
            onReturnToSinglePhoto: widget.onReturnToSinglePhoto,
            onCycleSelfTimer: widget.onCycleSelfTimer,
            onOpenSettings: widget.onOpenSettings,
            onCycleFlashMode: widget.onCycleFlashMode,
            onDisableFlashMode: widget.onDisableFlashMode,
          ),
      ],
    );
  }

  String _formatExposureReadoutText({
    required double displayedShutterSpeedS,
    required int displayedExposureIso,
    ExposureControlMode? exposureModeOverride,
  }) {
    final apertureText = FmcExposureFormat.tryFormatAperture(
      _studioState.activeLensApertureF,
    );
    final apertureSegment = apertureText != null
        ? '${StringConstants.readoutSeparator}$apertureText'
        : '';
    final effectiveMode =
        exposureModeOverride ??
        (_studioState.isAutoExposure
            ? _studioState.exposureControlMode
            : ExposureControlMode.manual);
    final exposureModePrefix = switch (effectiveMode) {
      ExposureControlMode.auto => StringConstants.modeAutoExposureShort,
      ExposureControlMode.shutterPriority =>
        FilmicQrAndExposureStrings.exposureModeShutterPriorityCode,
      ExposureControlMode.isoPriority =>
        FilmicQrAndExposureStrings.exposureModeIsoPriorityCode,
      ExposureControlMode.manual => StringConstants.modeManualExposureShort,
    };
    if (widget.showManualDials) {
      // The open sheet only offers what the phone can change: the fixed lens
      // aperture is not repeated here unless the hardware can drive it.
      return widget.hasInteractiveVariableAperture
          ? '$exposureModePrefix$apertureSegment'
          : exposureModePrefix;
    }
    final recipe = _studioState.activeRecipe;
    final hasShutter = _studioState.canControlShutterSpeed;
    final hasIso = _studioState.canControlIso;
    final exposureComp = recipe.exposureCompensation;
    final showEvInReadout =
        _studioState.hasManualEvOverride && exposureComp.isFinite;
    final parts = <String>[
      exposureModePrefix,
      if (hasShutter) AppConstants.formatShutterSpeed(displayedShutterSpeedS),
      ?apertureText,
      if (hasIso) '${StringConstants.isoPrefix}$displayedExposureIso',
      if (showEvInReadout) AppConstants.formatSignedEv(exposureComp),
    ];
    return parts.join(StringConstants.readoutSeparator);
  }

  Widget _buildScopedExposureReadoutText(
    BuildContext context,
    Color readoutColor,
  ) {
    Widget buildText(double shutterS, int iso, [ExposureControlMode? mode]) =>
        Text(
          _formatExposureReadoutText(
            displayedShutterSpeedS: shutterS,
            displayedExposureIso: iso,
            exposureModeOverride: mode,
          ),
          key: FilmicViewfinderKeys.topExposureReadoutText,
          maxLines: 1,
          softWrap: false,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: readoutColor,
            fontSize: LayoutConstants.telemetryReadoutFontSize,
            fontWeight: FontWeight.w500,
            fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
            letterSpacing: LayoutConstants.telemetryReadoutLetterSpacing,
          ),
        );

    final needsLiveExposure =
        !widget.showManualDials &&
        (_studioState.canControlShutterSpeed || _studioState.canControlIso) &&
        context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
            null;
    if (!needsLiveExposure) {
      return buildText(
        _studioState.displayedShutterSpeedS,
        _studioState.displayedExposureIso,
      );
    }
    return Consumer(
      builder: (context, ref, _) {
        final (shutterS, iso, mode) = ref.watch(
          filmicStudioControllerProvider.select(
            (s) => (
              s.displayedShutterSpeedS,
              s.displayedExposureIso,
              s.isAutoExposure
                  ? s.exposureControlMode
                  : ExposureControlMode.manual,
            ),
          ),
        );
        return buildText(shutterS, iso, mode);
      },
    );
  }

  Widget _buildInlineEvResetButton() {
    final resetTooltip = StringConstants.formatFocusHudEvResetTooltip(
      AppConstants.formatSignedEv(_studioState.activeRecipe.defaultExposureEv),
    );
    return Semantics(
      button: true,
      label: resetTooltip,
      child: Tooltip(
        message: resetTooltip,
        excludeFromSemantics: true,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: InkWell(
          key: FilmicViewfinderKeys.resetExposureBiasBadgeButton,
          customBorder: const CircleBorder(),
          onTap: widget.onResetExposureBias,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: _effectiveTouchHeight,
            ),
            child: Center(
              child: _withCounterRotation(
                const ResetRecipeVectorIcon(
                  size: LayoutConstants.topEvResetButtonIconSize,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  double _reservedExposureReadoutWidth({
    required bool hasShutter,
    required bool hasAperture,
    required bool hasIso,
    required bool showEvInReadout,
    required bool isAutoExposure,
    required ExposureControlMode exposureControlMode,
  }) {
    final modeWidth = !isAutoExposure
        ? LayoutConstants.telemetryExposureModeManualSlotWidth
        : (exposureControlMode == ExposureControlMode.isoPriority
              ? _isoPriorityModeSlotWidth
              : LayoutConstants.telemetryExposureModeAutoSlotWidth);
    final total =
        modeWidth +
        (hasShutter ? LayoutConstants.telemetryExposureShutterSlotWidth : 0.0) +
        (hasAperture
            ? LayoutConstants.telemetryExposureApertureSlotWidth
            : 0.0) +
        (hasIso ? LayoutConstants.telemetryExposureIsoSlotWidth : 0.0) +
        (showEvInReadout ? LayoutConstants.telemetryExposureEvSlotWidth : 0.0);
    return math.min(total, LayoutConstants.telemetryExposureReservedMaxWidth);
  }

  Widget _buildExposureReadoutPill() {
    final activeAperture = _studioState.activeLensApertureF;
    final showAperture =
        activeAperture != null && activeAperture.isFinite && activeAperture > 0;
    final hasAperture =
        FmcExposureFormat.tryFormatAperture(activeAperture) != null;
    final hasEvOverride =
        !widget.showManualDials && _studioState.hasManualEvOverride;
    final showEvInReadout =
        hasEvOverride &&
        _studioState.activeRecipe.exposureCompensation.isFinite;
    final readoutColor = widget.showManualDials
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    final reservedReadoutWidth = _reservedExposureReadoutWidth(
      hasShutter: _studioState.canControlShutterSpeed,
      hasAperture: hasAperture,
      hasIso: _studioState.canControlIso,
      showEvInReadout: showEvInReadout,
      isAutoExposure: _studioState.isAutoExposure,
      exposureControlMode: _studioState.exposureControlMode,
    );
    final dialsTooltip = widget.showManualDials
        ? StringConstants.topTelemetryCloseDialsTooltip
        : StringConstants.topTelemetryOpenDialsTooltip;

    final dialsToggleButton = Semantics(
      button: true,
      label: dialsTooltip,
      child: Tooltip(
        message: dialsTooltip,
        excludeFromSemantics: true,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: InkWell(
          key: FilmicViewfinderKeys.toggleManualDialsButton,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: widget.onToggleManualDials,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Align(
              alignment: Alignment.centerLeft,
              widthFactor: LayoutConstants.unscaledCropFactor,
              child: Container(
                height: LayoutConstants.telemetryHeaderPillHeight,
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space8,
                ),
                // Calm monochrome gray readout at rest (silver when the dials sheet
                // is open); the chevron shows the sheet open / closed state.
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    _withCounterRotation(
                      ApertureIrisIcon(
                        key: showAperture
                            ? FilmicViewfinderKeys.apertureIrisIcon
                            : null,
                        size: LayoutConstants.telemetryHeaderPillIconSize,
                        fNumber:
                            _studioState.activeLensApertureF ??
                            defaultApertureFNumber,
                        color: readoutColor,
                      ),
                    ),
                    const SizedBox(width: LayoutConstants.space4),
                    Flexible(
                      child: widget.showManualDials
                          ? FittedBox(
                              fit: BoxFit.scaleDown,
                              alignment: Alignment.centerLeft,
                              child: _buildScopedExposureReadoutText(
                                context,
                                readoutColor,
                              ),
                            )
                          : SizedBox(
                              width: reservedReadoutWidth,
                              child: FittedBox(
                                fit: BoxFit.scaleDown,
                                alignment: Alignment.centerLeft,
                                child: _buildScopedExposureReadoutText(
                                  context,
                                  readoutColor,
                                ),
                              ),
                            ),
                    ),
                    const SizedBox(width: LayoutConstants.space4),
                    // Open/close affordance: `^` expands the dials sheet upward,
                    // `v` collapses it (matching the swipe-down dismissal).
                    RotatedBox(
                      key: widget.showManualDials
                          ? FilmicViewfinderKeys.exposurePillChevronClose
                          : FilmicViewfinderKeys.exposurePillChevronOpen,
                      quarterTurns: widget.showManualDials ? 3 : 1,
                      child: const BackChevronVectorIcon(
                        size: LayoutConstants.telemetryPillChevronSize,
                        color: FilmicColors.seleniumSecondary,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );

    return LayoutBuilder(
      builder: (context, readoutConstraints) {
        final maxW = readoutConstraints.maxWidth.isFinite
            ? readoutConstraints.maxWidth
            : double.infinity;
        final showInlineReset =
            hasEvOverride &&
            widget.onResetExposureBias != null &&
            maxW >= LayoutConstants.minTouchTargetSize * 2;
        if (!showInlineReset) {
          return Align(
            alignment: Alignment.centerLeft,
            child: dialsToggleButton,
          );
        }
        return Align(
          alignment: Alignment.centerLeft,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Flexible(child: dialsToggleButton),
              _buildInlineEvResetButton(),
            ],
          ),
        );
      },
    );
  }

  Widget _buildThermalPressureSlot(BuildContext context, Widget itemGap) {
    Widget buildForPressure(CameraThermalPressure pressure) {
      if (!pressure.isElevated) {
        return const SizedBox.shrink();
      }
      return Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          TopThermalPressureIndicator(
            pressure: pressure,
            counterRotationTurns: _uiCounterRotationTurns,
          ),
          itemGap,
        ],
      );
    }

    final explicit = widget.thermalPressure;
    if (explicit != null) {
      return buildForPressure(explicit);
    }
    if (context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() ==
        null) {
      return const SizedBox.shrink();
    }
    return Consumer(
      builder: (context, ref, _) =>
          buildForPressure(ref.watch(cameraThermalPressureProvider)),
    );
  }

  Widget _buildToolsToggleButton() {
    final isExpanded = widget.showToolsBar || widget.showFormatSheet;
    final toggleLabel = isExpanded
        ? StringConstants.shortcutsDismissLabel
        : StringConstants.deckPanelTitleCameraTools;
    return ExcludeSemantics(
      excluding: !widget.renderInlineToolsBar,
      child: Semantics(
        button: true,
        toggled: isExpanded,
        label: toggleLabel,
        child: Tooltip(
          message: toggleLabel,
          excludeFromSemantics: true,
          preferBelow: false,
          waitDuration: const Duration(
            milliseconds: LayoutConstants.tooltipWaitDurationMs,
          ),
          child: InkWell(
            key: FilmicViewfinderKeys.toggleViewfinderToolsButton,
            customBorder: const CircleBorder(),
            onTap: () {
              if (widget.onAspectPickerOpenChanged == null &&
                  _isAspectPickerOpen) {
                _setAspectPickerOpen(false);
              }
              widget.onToggleToolsBar();
            },
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Align(
                alignment: isExpanded
                    ? Alignment.centerRight
                    : Alignment.center,
                widthFactor: LayoutConstants.unscaledCropFactor,
                heightFactor: LayoutConstants.unscaledCropFactor,
                child: Padding(
                  padding: EdgeInsets.only(
                    right: isExpanded ? LayoutConstants.space6 : 0.0,
                  ),
                  child: Container(
                    width: isExpanded
                        ? LayoutConstants.toolsCloseButtonDiameter
                        : LayoutConstants.toolsButtonSize,
                    height: isExpanded
                        ? LayoutConstants.toolsCloseButtonDiameter
                        : LayoutConstants.toolsButtonSize,
                    alignment: Alignment.center,
                    child: _withCounterRotation(
                      // While the tools or format sheet is open the `···` toggle
                      // becomes a subtle hairline close chip inside the header bar.
                      isExpanded
                          ? HudAuxiliaryVectorIcon(
                              key: FilmicViewfinderKeys.toolsMenuCloseIcon,
                              kind: HudAuxiliaryVectorKind.close,
                              size: LayoutConstants.toolsCloseIconSize,
                              color: FilmicColors.silverHalidePrimary
                                  .withValues(
                                    alpha: LayoutConstants.toolsCloseIconAlpha,
                                  ),
                            )
                          : const ProToolChipVectorIcon(
                              kind: ProToolVectorKind.toolsMenu,
                              size: LayoutConstants.settingsIconSize,
                              isActive: false,
                              color: FilmicColors.seleniumSecondary,
                            ),
                      rotationKey: FilmicViewfinderKeys
                          .viewfinderOrientationCounterRotation,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
