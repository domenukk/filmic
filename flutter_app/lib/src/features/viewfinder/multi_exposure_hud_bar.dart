import 'package:flutter/material.dart';

import '../../core/constants/filmic_colors.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'ghost_exposure_overlay.dart';

/// Combined ghost frame overlay and interactive HUD bar displayed over the
/// Viewfinder during an active multi-exposure sequence.
class MultiExposureViewfinderOverlays extends StatelessWidget {
  const MultiExposureViewfinderOverlays({
    required this.studioState,
    required this.controller,
    this.overlaySafeInsets = EdgeInsets.zero,
    super.key,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final EdgeInsets overlaySafeInsets;

  @override
  Widget build(BuildContext context) {
    if (!studioState.isMultiExposureMode ||
        !studioState.multiExposureSession.hasLatentFrames) {
      return const SizedBox.shrink();
    }
    final activeRoute = studioState.activeLensRoute;
    final cropScale = studioState.framingViewMode == FramingViewMode.cropView
        ? (activeRoute?.cropFactor ?? LayoutConstants.unscaledCropFactor)
        : LayoutConstants.unscaledCropFactor;
    return Stack(
      children: <Widget>[
        GhostExposureOverlay(
          ghostBytes:
              studioState.multiExposureSession.latestFrame?.previewJpegBytes,
          opacity: studioState.multiExposureSession.ghostOpacity,
          blendMode: studioState.multiExposureSession.blendMode,
          frameIndex: studioState.multiExposureSession.currentFrameCount,
          targetFrames: studioState.multiExposureSession.targetFrames,
          isVisible: studioState.multiExposureSession.showGhostOverlay,
          lensFacing: studioState.hardwareCapabilities.lensFacing,
          cropScale: cropScale,
        ),
        Positioned(
          left: LayoutConstants.space24 + overlaySafeInsets.left,
          right: LayoutConstants.space24 + overlaySafeInsets.right,
          top: LayoutConstants.space28 + overlaySafeInsets.top,
          child: MultiExposureHudBar(
            session: studioState.multiExposureSession,
            onCycleBlendMode: controller.cycleMultiExposureBlendMode,
            onToggleGhost: controller.toggleMultiExposureGhostOverlay,
            onToggleAutoEv: controller.toggleMultiExposureAutoEv,
            onCancelSession: controller.cancelMultiExposureSession,
          ),
        ),
      ],
    );
  }
}

/// Interactive minimalist HUD plate displayed in the Viewfinder during a
/// multi-exposure sequence.
class MultiExposureHudBar extends StatelessWidget {
  const MultiExposureHudBar({
    required this.session,
    required this.onCycleBlendMode,
    required this.onToggleGhost,
    required this.onToggleAutoEv,
    required this.onCancelSession,
    super.key,
  });

  final MultiExposureSession session;
  final VoidCallback onCycleBlendMode;
  final VoidCallback onToggleGhost;
  final VoidCallback onToggleAutoEv;
  final VoidCallback onCancelSession;

  static const double _latentPassBgAlpha =
      LayoutConstants.borderlessChipSelectedAccentAlpha;
  static const double _autoEvBgAlpha =
      LayoutConstants.borderlessChipSelectedAccentAlpha;
  static const double _barBgAlpha = LayoutConstants.frostedOverlaySurfaceAlpha;

  Widget _buildPassCounterPill(bool hasLatent, String frameProgress) {
    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space8,
        vertical: LayoutConstants.space2,
      ),
      decoration: BoxDecoration(
        color: hasLatent
            ? FilmicColors.brassDialAccent.withValues(
                alpha: _latentPassBgAlpha,
              )
            : FilmicColors.vulcaniteSurface,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          CompositeStackVectorIcon(
            size: LayoutConstants.space12,
            isActive: hasLatent,
            color: hasLatent
                ? FilmicColors.brassDialAccent
                : FilmicColors.seleniumSecondary,
          ),
          const SizedBox(width: LayoutConstants.space4),
          Text(
            frameProgress,
            style: FilmicTheme.captionMonoStyle.copyWith(
              color: hasLatent
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.seleniumSecondary,
              fontSize: LayoutConstants.fontMicro,
              fontWeight: FontWeight.w700,
              fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildIconCircleChip({
    required Key buttonKey,
    required String semanticsLabel,
    String? tooltipMessage,
    required VoidCallback onTap,
    required Color bgColor,
    required Widget icon,
  }) {
    return Semantics(
      button: true,
      label: semanticsLabel,
      child: Tooltip(
        message: tooltipMessage ?? semanticsLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          onTap: onTap,
          customBorder: const CircleBorder(),
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              heightFactor: LayoutConstants.unscaledCropFactor,
              child: Container(
                width: LayoutConstants.toolsButtonSize,
                height: LayoutConstants.toolsButtonSize,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: bgColor,
                ),
                child: icon,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildBlendModeChip() {
    return _buildIconCircleChip(
      buttonKey: FilmicViewfinderKeys.multiExposureBlendModeButton,
      semanticsLabel: session.blendMode.label,
      tooltipMessage:
          '${FilmicDarkroomStrings.darkroomCompositeSelectBlendTooltip}: ${session.blendMode.label}',
      onTap: onCycleBlendMode,
      bgColor: FilmicColors.silverHalidePrimary.withValues(
        alpha: LayoutConstants.borderlessActionChipRestingAlpha,
      ),
      icon: CompositeBlendModeVectorIcon(
        mode: session.blendMode,
        size: LayoutConstants.inlineIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
    );
  }

  Widget _buildAutoEvChip() {
    final autoEv = session.autoEvCompensation;
    return _buildIconCircleChip(
      buttonKey: FilmicViewfinderKeys.multiExposureAutoEvButton,
      semanticsLabel: StringConstants.multiExposureAutoEvSemantics,
      onTap: onToggleAutoEv,
      bgColor: autoEv
          ? FilmicColors.brassDialAccent.withValues(alpha: _autoEvBgAlpha)
          : FilmicColors.silverHalidePrimary.withValues(
              alpha: LayoutConstants.borderlessActionChipRestingAlpha,
            ),
      icon: DialParameterVectorIcon(
        kind: DialParameterIconKind.exposure,
        size: LayoutConstants.inlineIconSize,
        color: autoEv
            ? FilmicColors.brassDialAccent
            : FilmicColors.seleniumSecondary,
      ),
    );
  }

  Widget _buildActionIconButton({
    required Key buttonKey,
    required HudAuxiliaryVectorKind kind,
    required Color color,
    required String tooltip,
    required VoidCallback onPressed,
  }) {
    return Semantics(
      button: true,
      label: tooltip,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: IconButton(
          key: buttonKey,
          icon: HudAuxiliaryVectorIcon(
            kind: kind,
            size: LayoutConstants.space16,
            color: color,
          ),
          padding: EdgeInsets.zero,
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          onPressed: onPressed,
        ),
      ),
    );
  }

  List<Widget> _buildGhostAndCancelActions() {
    return <Widget>[
      _buildActionIconButton(
        buttonKey: FilmicViewfinderKeys.multiExposureGhostToggleButton,
        kind: session.showGhostOverlay
            ? HudAuxiliaryVectorKind.ghostEyeOn
            : HudAuxiliaryVectorKind.ghostEyeOff,
        color: session.showGhostOverlay
            ? FilmicColors.brassDialAccent
            : FilmicColors.seleniumSecondary,
        tooltip: session.showGhostOverlay
            ? StringConstants.multiExposureHideGhostTooltip
            : StringConstants.multiExposureShowGhostTooltip,
        onPressed: onToggleGhost,
      ),
      _buildActionIconButton(
        buttonKey: FilmicViewfinderKeys.multiExposureCancelButton,
        kind: HudAuxiliaryVectorKind.close,
        color: FilmicColors.safelightRedAccent,
        tooltip: StringConstants.multiExposureCancelTooltip,
        onPressed: onCancelSession,
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final frameProgress =
        '${session.currentFrameCount + 1}/${session.targetFrames}';
    final hasLatent = session.hasLatentFrames;

    final pillRadius = BorderRadius.circular(LayoutConstants.radiusPill);
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space4,
      ),
      child: Center(
        child: ClipRRect(
          borderRadius: pillRadius,
          child: Container(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(
                alpha: _barBgAlpha,
              ),
              borderRadius: pillRadius,
            ),
            child: HorizontalEdgeFadeMask(
              stops: LayoutConstants.horizontalEdgeFadeShaderStops,
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const BouncingScrollPhysics(),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    _buildPassCounterPill(hasLatent, frameProgress),
                    const SizedBox(width: LayoutConstants.space4),
                    _buildBlendModeChip(),
                    _buildAutoEvChip(),
                    if (hasLatent) ..._buildGhostAndCancelActions(),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
