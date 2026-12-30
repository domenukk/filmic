import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../core/widgets/mount_count_notifier.dart';
import '../../state/filmic_controller.dart';
import 'pro_av_hud_controls.dart';
import 'pro_tool_tile.dart';

/// Camera-tools tile for photo format & capture drive (`capture_mode_toggle_button`).
///
/// Tap in single-photo mode opens the inline [CaptureFormatSheet] inside the
/// viewfinder deck panel slot (never a popup menu over the image). Tap while a
/// special drive or video mode is active returns directly to the preferred
/// single-photo format; long-press always opens [CaptureFormatSheet].
class CaptureFormatMenuButton extends StatelessWidget {
  const CaptureFormatMenuButton({
    super.key,
    required this.studioState,
    required this.badgeText,
    required this.counterRotationTurns,
    required this.onCycleCaptureMode,
    this.onOpenFormatSheet,
    this.onReturnToSinglePhoto,
    this.caption,
  });

  final FilmicStudioState studioState;
  final String badgeText;
  final double counterRotationTurns;
  final VoidCallback onCycleCaptureMode;
  final VoidCallback? onOpenFormatSheet;
  final VoidCallback? onReturnToSinglePhoto;

  /// Short caption under the icon (`Format` at rest, or the active mode badge
  /// when a special drive / video mode is engaged).
  final String? caption;

  static const double _pixelsPerMegapixel = 1000000.0;

  /// Formats the active capture format / drive badge for [studioState].
  static String formatBadgeFor(FilmicStudioState studioState) {
    final supportsRaw =
        studioState.hardwareCapabilities.supportsRawSensor ||
        studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench;
    final photoCode = studioState.photoFileFormat.code;
    final mode = studioState.captureMode;
    final base = switch (mode) {
      CaptureMode.photo ||
      CaptureMode.singleRawDng => supportsRaw ? '$photoCode+DNG' : photoCode,
      CaptureMode.singleFilmJpeg => photoCode,
      CaptureMode.burstStack4x ||
      CaptureMode.bracketHdr3x ||
      CaptureMode.multiExposure2x ||
      CaptureMode.video => mode.effectiveBadge(
        supportsRawSensor: studioState.hardwareCapabilities.supportsRawSensor,
        isCalibrationBench:
            studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench,
      ),
    };
    if (studioState.effectiveMaxResolutionCapture) {
      final caps = studioState.hardwareCapabilities;
      final mp =
          (caps.maxSensorWidth * caps.maxSensorHeight) / _pixelsPerMegapixel;
      if (mp >= 1.0) {
        return '$base ${mp.round()}${StringConstants.settingToastMaxResSuffix}';
      }
    }
    return base;
  }

  @override
  Widget build(BuildContext context) {
    final mode = studioState.captureMode;
    final isVideo = mode == CaptureMode.video;
    final isSpecialMode = mode.isSpecialDriveOrVideoMode;
    final hasSheet = onOpenFormatSheet != null;
    final tileIconColor = isSpecialMode
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;

    final opensSheetOnTap = hasSheet && (!isSpecialMode || isVideo);
    final showsQuickReturnToSingle =
        isSpecialMode && !isVideo && onReturnToSinglePhoto != null;

    void handleTap() {
      if (opensSheetOnTap) {
        onOpenFormatSheet!();
        return;
      }
      if (showsQuickReturnToSingle) {
        onReturnToSinglePhoto!();
        return;
      }
      if (hasSheet) {
        onOpenFormatSheet!();
        return;
      }
      onCycleCaptureMode();
    }

    final resolvedCaption = badgeText.isNotEmpty
        ? badgeText
        : (caption ?? StringConstants.proToolFormatCaption);
    final tooltipMessage = isVideo && hasSheet
        ? StringConstants.formatBadgeVideoMenuTooltip
        : (showsQuickReturnToSingle
              ? StringConstants.formatBadgeReturnTooltip
              : StringConstants.formatBadgeMenuTooltip);

    return Semantics(
      label: badgeText,
      button: true,
      child: Tooltip(
        message: tooltipMessage,
        excludeFromSemantics: true,
        preferBelow: false,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: InkWell(
          key: FilmicViewfinderKeys.captureModeToggleButton,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: handleTap,
          onLongPress: hasSheet ? onOpenFormatSheet : null,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              heightFactor: LayoutConstants.unscaledCropFactor,
              child: ProToolTileBody(
                icon: AnimatedRotation(
                  turns: counterRotationTurns,
                  duration: const Duration(
                    milliseconds: LayoutConstants.counterRotationDurationMs,
                  ),
                  child: isVideo
                      ? CinemaVideoModeVectorIcon(
                          isLog: studioState.logRecordingEnabled,
                          size: LayoutConstants.proToolsIconSize,
                          color: tileIconColor,
                        )
                      : ProToolChipVectorIcon(
                          kind: ProToolVectorKind.captureDrive,
                          size: LayoutConstants.proToolsIconSize,
                          isActive: isSpecialMode,
                          color: tileIconColor,
                        ),
                ),
                caption: resolvedCaption,
                isActive: isSpecialMode,
                captionTrailing: hasSheet && showsQuickReturnToSingle
                    ? HudAuxiliaryVectorIcon(
                        key: FilmicViewfinderKeys.captureFormatBadgeReturnIcon,
                        kind: HudAuxiliaryVectorKind.close,
                        size: LayoutConstants.proToolsCaptionReturnIconSize,
                        color: tileIconColor,
                      )
                    : null,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Inline rangefinder-style photo format & capture-mode sheet rendered inside the
/// single viewfinder deck panel slot (replaces the old floating popup menu).
///
/// Top row: photo file format (`DNG + JPEG` / `JPEG Only` / optional `48 MP`).
/// Bottom row: capture mode (`Single`, `2× Exp`, `HDR`, `Stack`, `Video`,
/// `10-Bit Log`) rendered with the same borderless icon-over-caption + brass
/// tally tile grammar as [ProToolsHudBar].
class CaptureFormatSheet extends StatefulWidget {
  const CaptureFormatSheet({
    super.key = FilmicViewfinderKeys.captureFormatSheet,
    required this.studioState,
    required this.onSelectCaptureMode,
    required this.onReturnToSinglePhoto,
    this.onToggleMaxResolution,
    this.onToggleLogRecording,
    this.proVideoController,
    this.onSelectProVideoFrameRate,
    this.onSelectProVideoShutterAngle,
    this.onSelectVideoStabilizationMode,
    this.onSelectProAudioInputMode,
    this.onClose,
    this.counterRotationTurns = 0.0,
    this.transparentSurface = false,
  });

  /// Count of currently mounted [CaptureFormatSheet] instances so
  /// `VideoRecordingHudBar` suppresses duplicate `ProVideoHudControlRow`
  /// controls and avoids duplicate widget keys while the sheet is open.
  static final MountCountNotifier openSheetCount = MountCountNotifier();

  final FilmicStudioState studioState;
  final ValueChanged<CaptureMode> onSelectCaptureMode;
  final VoidCallback onReturnToSinglePhoto;
  final VoidCallback? onToggleMaxResolution;
  final VoidCallback? onToggleLogRecording;
  final FilmicStudioController? proVideoController;
  final ValueChanged<ProVideoFrameRate>? onSelectProVideoFrameRate;
  final ValueChanged<ProVideoShutterAngle>? onSelectProVideoShutterAngle;
  final ValueChanged<VideoStabilizationMode>? onSelectVideoStabilizationMode;
  final ValueChanged<ProAudioInputMode>? onSelectProAudioInputMode;

  /// Optional dismiss hook called after selecting a capture mode so the camera
  /// returns smoothly to shooting view. Format/resolution toggles keep the
  /// sheet open so the photographer can adjust both in one trip.
  final VoidCallback? onClose;
  final double counterRotationTurns;
  final bool transparentSurface;

  static const double _pixelsPerMegapixel = 1000000.0;
  static const double _sectionLabelFontSize = 9.0;
  static const double _sectionLabelLetterSpacing = 1.2;

  static bool hasRawSupportFor(FilmicStudioState studioState) =>
      studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench ||
      studioState.hardwareCapabilities.supportsRawSensor;

  static bool hasMaxResToggleFor(
    FilmicStudioState studioState, {
    bool hasToggleCallback = true,
  }) {
    if (!hasToggleCallback) {
      return false;
    }
    final caps = studioState.hardwareCapabilities;
    final maxMp =
        (caps.maxSensorWidth * caps.maxSensorHeight) /
        CaptureFormatSheet._pixelsPerMegapixel;
    return caps.supportsMaxResolutionCapture && maxMp >= 1.0;
  }

  /// Estimated total height (excluding the outer `DeckPanelSheet` grab bar).
  static double estimateHeightFor(FilmicStudioState studioState) {
    final showFormatRow =
        studioState.captureMode != CaptureMode.video &&
        (hasRawSupportFor(studioState) || hasMaxResToggleFor(studioState));
    final baseHeight = showFormatRow
        ? LayoutConstants.formatSheetFormatRowHeight +
              LayoutConstants.fineHairlineThickness +
              LayoutConstants.proToolsLabeledRowHeight
        : LayoutConstants.proToolsLabeledRowHeight;
    final hasProVideoRow =
        studioState.captureMode == CaptureMode.video &&
        ProVideoHudControlRow.hasVisibleControlsFor(studioState);
    return baseHeight +
        (hasProVideoRow
            ? LayoutConstants.fineHairlineThickness +
                  LayoutConstants.formatSheetFormatRowHeight
            : 0.0);
  }

  /// Estimated total height for [studioState], accounting for the Pro Video
  /// control strip when [CaptureMode.video] is active.
  static double estimateHeight({required FilmicStudioState studioState}) =>
      estimateHeightFor(studioState);

  @override
  State<CaptureFormatSheet> createState() => _CaptureFormatSheetState();
}

class _CaptureFormatSheetState extends State<CaptureFormatSheet> {
  FilmicStudioState get studioState => widget.studioState;
  ValueChanged<CaptureMode> get onSelectCaptureMode =>
      widget.onSelectCaptureMode;
  VoidCallback get onReturnToSinglePhoto => widget.onReturnToSinglePhoto;
  VoidCallback? get onToggleMaxResolution => widget.onToggleMaxResolution;
  VoidCallback? get onToggleLogRecording => widget.onToggleLogRecording;
  FilmicStudioController? get proVideoController => widget.proVideoController;
  ValueChanged<ProVideoFrameRate>? get onSelectProVideoFrameRate =>
      widget.onSelectProVideoFrameRate;
  ValueChanged<ProVideoShutterAngle>? get onSelectProVideoShutterAngle =>
      widget.onSelectProVideoShutterAngle;
  ValueChanged<VideoStabilizationMode>? get onSelectVideoStabilizationMode =>
      widget.onSelectVideoStabilizationMode;
  ValueChanged<ProAudioInputMode>? get onSelectProAudioInputMode =>
      widget.onSelectProAudioInputMode;
  VoidCallback? get onClose => widget.onClose;
  double get counterRotationTurns => widget.counterRotationTurns;
  bool get transparentSurface => widget.transparentSurface;

  bool get _hasRawSupport => CaptureFormatSheet.hasRawSupportFor(studioState);

  bool get _canToggleMaxResolution => CaptureFormatSheet.hasMaxResToggleFor(
    studioState,
    hasToggleCallback: onToggleMaxResolution != null,
  );

  bool get _showPhotoFormatRow =>
      studioState.captureMode != CaptureMode.video &&
      (_hasRawSupport || _canToggleMaxResolution);

  bool get _hasProVideoControlsHandler =>
      proVideoController != null ||
      onSelectProVideoFrameRate != null ||
      onSelectProVideoShutterAngle != null ||
      onSelectVideoStabilizationMode != null ||
      onSelectProAudioInputMode != null;

  bool get _showProVideoRow =>
      studioState.captureMode == CaptureMode.video &&
      _hasProVideoControlsHandler &&
      ProVideoHudControlRow.hasVisibleControlsFor(studioState);

  @override
  void initState() {
    super.initState();
    CaptureFormatSheet.openSheetCount.increment();
  }

  @override
  void dispose() {
    CaptureFormatSheet.openSheetCount.decrement();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final dividerColor = transparentSurface
        ? FilmicColors.silverHalidePrimary.withValues(
            alpha: LayoutConstants.frostedOverlayBorderAlpha,
          )
        : FilmicColors.hairlineDivider;
    final bgColor = transparentSurface
        ? Colors.transparent
        : FilmicColors.dialDeckSurface;
    final showFormatRow = _showPhotoFormatRow;

    return Semantics(
      container: true,
      label: StringConstants.formatSheetSemanticsLabel,
      child: Container(
        color: bgColor,
        foregroundDecoration: BoxDecoration(
          border: Border(
            bottom: BorderSide(
              color: dividerColor,
              width: LayoutConstants.fineHairlineThickness,
            ),
          ),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            if (showFormatRow) ...<Widget>[
              _buildPhotoFormatRow(),
              Divider(
                height: LayoutConstants.fineHairlineThickness,
                thickness: LayoutConstants.fineHairlineThickness,
                color: dividerColor,
              ),
            ],
            _buildCaptureModeRow(),
            if (_showProVideoRow) ...<Widget>[
              Divider(
                height: LayoutConstants.fineHairlineThickness,
                thickness: LayoutConstants.fineHairlineThickness,
                color: dividerColor,
              ),
              _buildProVideoControlsRow(),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildProVideoControlsRow() {
    return SizedBox(
      height: LayoutConstants.formatSheetFormatRowHeight,
      child: Padding(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
        ),
        child: Row(
          children: <Widget>[
            Padding(
              padding: const EdgeInsets.only(
                bottom:
                    LayoutConstants.proToolsTallyGap +
                    LayoutConstants.proToolsTallyThickness,
              ),
              child: Text(
                StringConstants.formatTileVideoCaption.toUpperCase(),
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  fontSize: CaptureFormatSheet._sectionLabelFontSize,
                  fontWeight: FontWeight.w700,
                  letterSpacing: CaptureFormatSheet._sectionLabelLetterSpacing,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
            const SizedBox(width: LayoutConstants.space12),
            Expanded(
              child: HorizontalEdgeFadeMask(
                stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  physics: const BouncingScrollPhysics(),
                  child: ProVideoHudControlRow(
                    studioState: studioState,
                    controller: proVideoController,
                    onSelectFrameRate: onSelectProVideoFrameRate,
                    onSelectShutterAngle: onSelectProVideoShutterAngle,
                    onSelectStabilizationMode: onSelectVideoStabilizationMode,
                    onSelectAudioInputMode: onSelectProAudioInputMode,
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildPhotoFormatRow() {
    final hasRaw = _hasRawSupport;
    final mode = studioState.captureMode;
    final isSingle = mode.isSingleShotPhoto;
    final preferred = studioState.preferredSinglePhotoMode;
    final isPhotoOnlySelected =
        !hasRaw ||
        (isSingle
            ? mode == CaptureMode.singleFilmJpeg
            : preferred == CaptureMode.singleFilmJpeg);
    final isDngPlusPhotoSelected = hasRaw && !isPhotoOnlySelected;
    final photoLabel = studioState.photoFileFormat.label;
    final caps = studioState.hardwareCapabilities;
    final maxMp =
        (caps.maxSensorWidth * caps.maxSensorHeight) /
        CaptureFormatSheet._pixelsPerMegapixel;
    final canToggleMaxRes =
        onToggleMaxResolution != null &&
        caps.supportsMaxResolutionCapture &&
        maxMp >= 1.0;

    return SizedBox(
      height: LayoutConstants.formatSheetFormatRowHeight,
      child: Padding(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
        ),
        child: Row(
          children: <Widget>[
            Padding(
              // Match the reserved FilmicBrassTally slot beneath the choice text
              // so the `FORMAT` row label aligns on the same vertical centerline.
              padding: const EdgeInsets.only(
                bottom:
                    LayoutConstants.proToolsTallyGap +
                    LayoutConstants.proToolsTallyThickness,
              ),
              child: Text(
                StringConstants.proToolFormatCaption.toUpperCase(),
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  fontSize: CaptureFormatSheet._sectionLabelFontSize,
                  fontWeight: FontWeight.w700,
                  letterSpacing: CaptureFormatSheet._sectionLabelLetterSpacing,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            ),
            const SizedBox(width: LayoutConstants.space12),
            Expanded(
              child: HorizontalEdgeFadeMask(
                stops: LayoutConstants.horizontalEdgeFadeShaderStops,
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  physics: const BouncingScrollPhysics(),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      if (hasRaw)
                        _buildFormatOption(
                          optionKey: FilmicViewfinderKeys.formatMenuJpegDng,
                          label:
                              '${StringConstants.formatDngPlusPrefix}$photoLabel',
                          isSelected: isDngPlusPhotoSelected,
                          onTap: () => onSelectCaptureMode(CaptureMode.photo),
                        ),
                      _buildFormatOption(
                        optionKey: FilmicViewfinderKeys.formatMenuJpegOnly,
                        label:
                            '$photoLabel${StringConstants.formatPhotoOnlySuffix}',
                        isSelected: isPhotoOnlySelected,
                        onTap: () =>
                            onSelectCaptureMode(CaptureMode.singleFilmJpeg),
                      ),
                      if (canToggleMaxRes)
                        _buildFormatOption(
                          optionKey:
                              FilmicViewfinderKeys.formatMenuMaxResolution,
                          label:
                              '${maxMp.round()}${StringConstants.settingToastMaxResSuffix}',
                          semanticsLabel:
                              '${StringConstants.formatMenuMaxResolutionLabel} (${maxMp.round()} MP)',
                          isSelected: studioState.maxResolutionCaptureEnabled,
                          onTap: onToggleMaxResolution!,
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildFormatOption({
    required Key optionKey,
    required String label,
    required bool isSelected,
    required VoidCallback onTap,
    String? semanticsLabel,
  }) {
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel ?? label,
      excludeSemantics: true,
      child: InkWell(
        key: optionKey,
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: LayoutConstants.minTouchTargetSize,
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space10,
            ),
            child: Center(
              child: FilmicTallyChoice(
                isSelected: isSelected,
                child: FilmicTallyChoice.text(label, isSelected: isSelected),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildCaptureModeRow() {
    final mode = studioState.captureMode;
    final hasRaw = _hasRawSupport;
    final isSingle = mode.isSingleShotPhoto;
    final isVideo = mode == CaptureMode.video;
    final hasLogTile =
        onToggleLogRecording != null && studioState.canEnableLogRecording;
    final isLogOn = studioState.logRecordingEnabled;
    final isStandardVideoSelected = isVideo && (!hasLogTile || !isLogOn);
    final isLogVideoSelected = hasLogTile && isVideo && isLogOn;

    Color modeIconColor(bool selected) => selected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;

    final tiles = <Widget>[
      _buildModeTile(
        tileKey: FilmicViewfinderKeys.formatMenuModeSingle,
        caption: StringConstants.formatTileSingleCaption,
        semanticsLabel: StringConstants.formatMenuSinglePhotoLabel,
        isSelected: isSingle,
        icon: ApertureIrisIcon(
          size: LayoutConstants.proToolsIconSize,
          color: modeIconColor(isSingle),
        ),
        onTap: () {
          onReturnToSinglePhoto();
          onClose?.call();
        },
      ),
      _buildModeTile(
        tileKey: FilmicViewfinderKeys.formatMenuModeMulti2x,
        caption: StringConstants.formatTileDoubleCaption,
        semanticsLabel: StringConstants.formatMenuDoubleExposureLabel,
        isSelected: mode == CaptureMode.multiExposure2x,
        icon: CompositeStackVectorIcon(
          size: LayoutConstants.proToolsIconSize,
          color: modeIconColor(mode == CaptureMode.multiExposure2x),
        ),
        onTap: () {
          onSelectCaptureMode(CaptureMode.multiExposure2x);
          onClose?.call();
        },
      ),
      if (hasRaw)
        _buildModeTile(
          tileKey: FilmicViewfinderKeys.formatMenuModeHdr3x,
          caption: StringConstants.formatTileHdrCaption,
          semanticsLabel: StringConstants.formatMenuHdrBracketLabel,
          isSelected: mode == CaptureMode.bracketHdr3x,
          icon: DialParameterVectorIcon(
            kind: DialParameterIconKind.exposure,
            size: LayoutConstants.proToolsIconSize,
            color: modeIconColor(mode == CaptureMode.bracketHdr3x),
          ),
          onTap: () {
            onSelectCaptureMode(CaptureMode.bracketHdr3x);
            onClose?.call();
          },
        ),
      if (hasRaw)
        _buildModeTile(
          tileKey: FilmicViewfinderKeys.formatMenuModeStack4x,
          caption: StringConstants.formatTileStackCaption,
          semanticsLabel: StringConstants.formatMenuLowLightStackLabel,
          isSelected: mode == CaptureMode.burstStack4x,
          icon: ProToolChipVectorIcon(
            kind: ProToolVectorKind.captureDrive,
            size: LayoutConstants.proToolsIconSize,
            isActive: mode == CaptureMode.burstStack4x,
            color: modeIconColor(mode == CaptureMode.burstStack4x),
          ),
          onTap: () {
            onSelectCaptureMode(CaptureMode.burstStack4x);
            onClose?.call();
          },
        ),
      _buildModeTile(
        tileKey: FilmicViewfinderKeys.formatMenuModeVideo,
        caption: StringConstants.formatTileVideoCaption,
        semanticsLabel: StringConstants.formatMenuCinemaVideoLabel,
        isSelected: isStandardVideoSelected,
        icon: CinemaVideoModeVectorIcon(
          size: LayoutConstants.proToolsIconSize,
          color: modeIconColor(isStandardVideoSelected),
        ),
        onTap: () {
          if (hasLogTile && isLogOn) {
            onToggleLogRecording!();
          }
          onSelectCaptureMode(CaptureMode.video);
          onClose?.call();
        },
      ),
      if (hasLogTile)
        _buildModeTile(
          tileKey: FilmicViewfinderKeys.formatMenuLogVideo,
          caption: StringConstants.formatTileLogCaption,
          semanticsLabel:
              '${StringConstants.formatMenuLogVideoLabel} (${studioState.logSourceLabel})',
          isSelected: isLogVideoSelected,
          icon: CinemaVideoModeVectorIcon(
            isLog: true,
            size: LayoutConstants.proToolsIconSize,
            color: modeIconColor(isLogVideoSelected),
          ),
          onTap: () {
            if (!isLogOn) {
              onToggleLogRecording!();
            }
            if (!isVideo) {
              onSelectCaptureMode(CaptureMode.video);
            }
            onClose?.call();
          },
        ),
    ];

    return SizedBox(
      height: LayoutConstants.proToolsLabeledRowHeight,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space6),
        child: Row(
          children: <Widget>[
            for (final tile in tiles)
              Expanded(
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space2,
                  ),
                  child: Center(child: tile),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildModeTile({
    required Key tileKey,
    required String caption,
    required String semanticsLabel,
    required bool isSelected,
    required Widget icon,
    required VoidCallback onTap,
  }) {
    return Semantics(
      button: true,
      selected: isSelected,
      label: semanticsLabel,
      excludeSemantics: true,
      child: Tooltip(
        message: semanticsLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: InkWell(
          key: tileKey,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              heightFactor: LayoutConstants.unscaledCropFactor,
              child: ProToolTileBody(
                icon: AnimatedRotation(
                  turns: counterRotationTurns,
                  duration: const Duration(
                    milliseconds: LayoutConstants.counterRotationDurationMs,
                  ),
                  child: icon,
                ),
                caption: caption,
                isActive: isSelected,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
