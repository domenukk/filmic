import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/fmc_media_naming.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../core/widgets/gapless_bmp_image.dart';
import '../../services/display_posture_service.dart';
import '../../services/haptic_service.dart';
import '../../state/filmic_controller.dart';
import 'diagnostics_exposure_and_frame_rows.dart';

part 'photo_frame_preview_artwork.dart';

const double _carouselHeight = 124.0;
const double _carouselCacheExtent = 600.0;
const double _miniCardWidth = 92.0;
const double _miniArtworkWidth = 84.0;
const double _miniArtworkHeight = 82.0;
const double _selectedCardSurfaceAlpha = 0.22;
const double _idleCardSurfaceAlpha = 0.0;
const double _swipeViewportFraction = 0.78;
const double _swipeSheetMaxWidth = 520.0;
const double _swipePageViewHeight = 276.0;
const double _swipePageViewMinHeight = 96.0;
const double _swipeSheetBaseChromeReserve = 156.0;
const double _swipeSheetFieldRowReserve = 48.0;
const double _swipeCardMinScale = 0.90;
const double _swipeCardScaleSpan = 0.10;
const double _swipeCardMinOpacity = 0.66;
const double _swipeCardOpacitySpan = 0.34;
const int _pageAnimateDurationMs = 220;
const double _dotActiveWidth = 18.0;
const double _dotInactiveWidth = 6.0;
const double _dotHeight = 4.0;
const double _dotInactiveAlpha = 0.36;
const double _frameCornerRadiusMini = 4.0;
const double _frameCornerRadiusLarge = 6.0;

// Realistic archival paper, matte board, and 35mm rebate tones.
const Color _galleryPaperColor = Color(0xFFF3F0E8);
const Color _galleryInkPrimary = Color(0xFF232220);
const Color _galleryInkSecondary = Color(0xFF6B6760);
const Color _instantPaperColor = Color(0xFFF6F4EE);
const Color _obsidianBoardColor = Color(0xFF17171C);
const Color _obsidianBevelColor = Color(0x38E8E6DF);
const Color _rebateBaseColor = Color(0xFF0A0A0D);
const Color _rebateSprocketColor = Color(0xFF23242A);
const Color _rebateEdgeAmber = Color(0xFFD99A3B);

// Monochrome architectural/horizon darkroom fallback tones.
const Color _sampleSkyTop = Color(0xFF26282E);
const Color _sampleSkyMid = Color(0xFF55575E);
const Color _sampleSkyHorizon = Color(0xFF8C8980);
const Color _sampleFarRidge = Color(0xFF33353B);
const Color _sampleNearRidge = Color(0xFF1A1B20);
const Color _sampleWaterBase = Color(0xFF111216);
const Color _sampleSunHighlight = Color(0x66EAE6DA);

const String _photoFrameRollPrefix = 'ROLL #';
const String _photoFrameRebate35mmPrefix = '35MM';

/// Immutable sample photo & metadata bundle displayed inside
/// [PhotoFramePreviewArtwork] and [PhotoFrameSwipePickerSheet].
@immutable
final class PhotoFrameSampleMetadata {
  const PhotoFrameSampleMetadata({
    required this.stockName,
    required this.exifLine,
    required this.captionLine,
    required this.rebateEdgeLabel,
    this.previewBytes,
  });

  static const PhotoFrameSampleMetadata fallback = PhotoFrameSampleMetadata(
    stockName: StringConstants.photoFrameSampleStockName,
    exifLine: StringConstants.photoFrameSampleExif,
    captionLine: StringConstants.photoFrameSampleCaption,
    rebateEdgeLabel: StringConstants.photoFrameSampleRebateEdge,
  );

  final String stockName;
  final String exifLine;
  final String captionLine;
  final String rebateEdgeLabel;
  final Uint8List? previewBytes;

  PhotoFrameSampleMetadata withPreviewBytes(Uint8List? bytes) =>
      PhotoFrameSampleMetadata(
        stockName: stockName,
        exifLine: exifLine,
        captionLine: captionLine,
        rebateEdgeLabel: rebateEdgeLabel,
        previewBytes: bytes,
      );
}

/// Resolves live photo bitmap and authentic stock/EXIF/caption metadata from
/// the latest resident capture in the roll while respecting active `No Peeking`
/// film roll sessions.
PhotoFrameSampleMetadata resolvePhotoFrameSampleMetadata(
  FilmicStudioState studioState,
) {
  final session = studioState.filmRollSession;
  if (session.isLoaded && session.noPeeking) {
    return PhotoFrameSampleMetadata.fallback;
  }
  for (final record in studioState.capturedRoll) {
    if (record.isTrashed) {
      continue;
    }
    final bytes = record.developed.previewBmpBytes;
    if (bytes.isEmpty) {
      continue;
    }
    final recipeName = record.recipeSnapshot.name.trim();
    final presetName = record.stockPreset.name.trim();
    final stockName = recipeName.isNotEmpty
        ? recipeName
        : (presetName.isNotEmpty
              ? presetName
              : StringConstants.photoFrameSampleStockName);

    final exifParts = <String>[
      if (record.hasKnownLensFocalMm) record.lensLabel,
      if (FmcExposureFormat.tryFormatAperture(record.lensApertureF)
          case final String apertureText)
        apertureText,
      if (record.shutterSpeedS.isFinite && record.shutterSpeedS > 0.0)
        AppConstants.formatShutterSpeed(record.shutterSpeedS),
      if (record.recipeSnapshot.iso > 0)
        '${StringConstants.isoPrefix}${record.recipeSnapshot.iso}',
    ];
    final exifLine = exifParts.isNotEmpty
        ? exifParts.join(StringConstants.readoutSeparator)
        : StringConstants.photoFrameSampleExif;

    final customCaption = record.userCaption?.trim();
    final displayId = FmcMediaNaming.formatDisplayId(record.id).trim();
    final rollNum = record.rollNumber;
    final String captionLine;
    final String rebateEdgeLabel;
    if (customCaption != null && customCaption.isNotEmpty) {
      captionLine = customCaption;
      rebateEdgeLabel = customCaption.toUpperCase();
    } else if (rollNum != null && rollNum > 0) {
      captionLine =
          '$_photoFrameRollPrefix$rollNum${StringConstants.readoutSeparator}${record.dxFrameLabel}';
      rebateEdgeLabel =
          '$_photoFrameRebate35mmPrefix${StringConstants.readoutSeparator}${record.dxFrameLabel}';
    } else if (displayId.isNotEmpty) {
      captionLine = displayId;
      rebateEdgeLabel = displayId.toUpperCase();
    } else {
      captionLine = StringConstants.photoFrameSampleCaption;
      rebateEdgeLabel = StringConstants.photoFrameSampleRebateEdge;
    }

    return PhotoFrameSampleMetadata(
      stockName: stockName,
      exifLine: exifLine,
      captionLine: captionLine,
      rebateEdgeLabel: rebateEdgeLabel,
      previewBytes: bytes,
    );
  }
  return PhotoFrameSampleMetadata.fallback;
}

/// Resolves an optional in-memory preview bitmap from the roll while respecting
/// active `No Peeking` film roll sessions.
Uint8List? resolvePhotoFrameSamplePreviewBytes(FilmicStudioState studioState) =>
    resolvePhotoFrameSampleMetadata(studioState).previewBytes;

/// Interactive horizontal swipeable miniature preview strip + header row with
/// `Preview` trigger for choosing [PhotoFramePreset] visually in Settings.
class PhotoFramePreviewCarousel extends StatelessWidget {
  const PhotoFramePreviewCarousel({
    super.key,
    required this.studioState,
    required this.controller,
    required this.frameConfig,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final PhotoFrameConfig frameConfig;

  @override
  Widget build(BuildContext context) {
    final sampleMetadata = resolvePhotoFrameSampleMetadata(studioState);
    final activePreset = frameConfig.preset;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space12,
          ),
          child: Row(
            children: <Widget>[
              Text(
                StringConstants.settingsPhotoFrameLabel,
                style: FilmicTheme.captionMonoStyle,
              ),
              const SizedBox(width: LayoutConstants.space6),
              Text(
                StringConstants.readoutSeparator.trim(),
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.engravingMuted,
                ),
              ),
              const SizedBox(width: LayoutConstants.space6),
              Expanded(
                child: Text(
                  activePreset.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: frameConfig.isEnabled
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                    fontWeight: frameConfig.isEnabled
                        ? FontWeight.w600
                        : FontWeight.w500,
                  ),
                ),
              ),
              Semantics(
                button: true,
                label: StringConstants.settingsPhotoFramePreviewTooltip,
                child: Tooltip(
                  message: StringConstants.settingsPhotoFramePreviewTooltip,
                  excludeFromSemantics: true,
                  child: InkWell(
                    key: FilmicSettingsKeys.photoFramePreviewButton,
                    canRequestFocus: false,
                    borderRadius: BorderRadius.circular(
                      LayoutConstants.radiusPill,
                    ),
                    onTap: () {
                      unawaited(FilmicHapticService.instance.triggerDetent());
                      unawaited(
                        showPhotoFrameSwipePickerSheet(
                          context: context,
                          initialConfig: frameConfig,
                          controller: controller,
                          sampleMetadata: sampleMetadata,
                        ),
                      );
                    },
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minWidth: LayoutConstants.minTouchTargetSize,
                        minHeight: LayoutConstants.minTouchTargetSize,
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space8,
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            PhotoFramePresetVectorIcon(
                              preset: frameConfig.isEnabled
                                  ? activePreset
                                  : PhotoFramePreset.galleryWhite,
                              size: LayoutConstants.inlineIconSize,
                              isActive: frameConfig.isEnabled,
                              color: frameConfig.isEnabled
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.seleniumSecondary,
                            ),
                            const SizedBox(width: LayoutConstants.space6),
                            Text(
                              StringConstants.settingsPhotoFramePreviewLabel,
                              style: FilmicTheme.captionMonoStyle.copyWith(
                                color: FilmicColors.seleniumSecondary,
                                fontWeight: FontWeight.w500,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
        const SizedBox(height: LayoutConstants.space4),
        SizedBox(
          height: _carouselHeight,
          child: HorizontalEdgeFadeMask(
            stops: LayoutConstants.horizontalEdgeFadeShaderStops,
            child: ListView.separated(
              key: FilmicSettingsKeys.photoFramePreviewCarousel,
              scrollDirection: Axis.horizontal,
              primary: false,
              cacheExtent: _carouselCacheExtent,
              physics: const BouncingScrollPhysics(),
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space12,
              ),
              itemCount: PhotoFramePreset.values.length,
              separatorBuilder: (_, _) =>
                  const SizedBox(width: LayoutConstants.space8),
              itemBuilder: (context, index) {
                final preset = PhotoFramePreset.values[index];
                final isSelected = activePreset == preset;
                return _MiniPhotoFramePresetCard(
                  preset: preset,
                  frameConfig: frameConfig,
                  sampleMetadata: sampleMetadata,
                  isSelected: isSelected,
                  onTap: () {
                    unawaited(FilmicHapticService.instance.triggerDetent());
                    controller.setPhotoFramePreset(preset);
                  },
                );
              },
            ),
          ),
        ),
      ],
    );
  }
}

class _MiniPhotoFramePresetCard extends StatelessWidget {
  const _MiniPhotoFramePresetCard({
    required this.preset,
    required this.frameConfig,
    required this.sampleMetadata,
    required this.isSelected,
    required this.onTap,
  });

  final PhotoFramePreset preset;
  final PhotoFrameConfig frameConfig;
  final PhotoFrameSampleMetadata sampleMetadata;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final showActiveTally = isSelected && preset != PhotoFramePreset.off;
    return Semantics(
      button: true,
      selected: isSelected,
      label: '${StringConstants.proToolPhotoFramePrefix}${preset.label}',
      child: InkWell(
        key: FilmicSettingsKeys.photoFramePreset(preset.name),
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        onTap: onTap,
        child: Container(
          width: _miniCardWidth,
          padding: const EdgeInsets.fromLTRB(
            LayoutConstants.space4,
            LayoutConstants.space6,
            LayoutConstants.space4,
            LayoutConstants.space6,
          ),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
            color: FilmicColors.vulcaniteSurface.withValues(
              alpha: isSelected
                  ? _selectedCardSurfaceAlpha
                  : _idleCardSurfaceAlpha,
            ),
          ),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: <Widget>[
              SizedBox(
                width: _miniArtworkWidth,
                height: _miniArtworkHeight,
                child: PhotoFramePreviewArtwork(
                  preset: preset,
                  frameConfig: frameConfig,
                  sampleMetadata: sampleMetadata,
                  isLargePreview: false,
                ),
              ),
              const SizedBox(height: LayoutConstants.space6),
              Text(
                preset.label,
                maxLines: 1,
                softWrap: false,
                overflow: TextOverflow.ellipsis,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: isSelected
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                  fontWeight: showActiveTally
                      ? FontWeight.w700
                      : (isSelected ? FontWeight.w600 : FontWeight.w500),
                ),
              ),
              const SizedBox(height: LayoutConstants.proToolsTallyGap),
              FilmicBrassTally(isActive: showActiveTally),
            ],
          ),
        ),
      ),
    );
  }
}

/// Presents a large borderless frosted obsidian bottom sheet with a swipeable
/// `PageView` carousel (`viewportFraction: 0.78`) and live frame metadata
/// toggles (`Film Sim`, `EXIF`, `Roll / Date`).
Future<void> showPhotoFrameSwipePickerSheet({
  required BuildContext context,
  required PhotoFrameConfig initialConfig,
  required FilmicStudioController controller,
  Uint8List? samplePreviewBytes,
  PhotoFrameSampleMetadata? sampleMetadata,
}) {
  final callerHasHorizontalHinge = hasHorizontalFoldHinge(context);
  final resolvedMetadata =
      sampleMetadata ??
      (samplePreviewBytes != null
          ? PhotoFrameSampleMetadata.fallback.withPreviewBytes(
              samplePreviewBytes,
            )
          : PhotoFrameSampleMetadata.fallback);
  return showModalBottomSheet<void>(
    context: context,
    backgroundColor: Colors.transparent,
    isScrollControlled: true,
    useSafeArea: true,
    builder: (sheetCtx) => _PhotoFrameSwipePickerSheet(
      initialConfig: initialConfig,
      controller: controller,
      sampleMetadata: resolvedMetadata,
      callerHasHorizontalHinge: callerHasHorizontalHinge,
    ),
  );
}

class _PhotoFrameSwipePickerSheet extends StatefulWidget {
  const _PhotoFrameSwipePickerSheet({
    required this.initialConfig,
    required this.controller,
    required this.sampleMetadata,
    required this.callerHasHorizontalHinge,
  });

  final PhotoFrameConfig initialConfig;
  final FilmicStudioController controller;
  final PhotoFrameSampleMetadata sampleMetadata;
  final bool callerHasHorizontalHinge;

  @override
  State<_PhotoFrameSwipePickerSheet> createState() =>
      _PhotoFrameSwipePickerSheetState();
}

class _PhotoFrameSwipePickerSheetState
    extends State<_PhotoFrameSwipePickerSheet> {
  late PhotoFrameConfig _config = widget.initialConfig;
  late final PageController _pageController = PageController(
    initialPage: widget.initialConfig.preset.index,
    viewportFraction: _swipeViewportFraction,
  );

  @override
  void dispose() {
    _pageController.dispose();
    super.dispose();
  }

  void _onPageChanged(int index) {
    final preset = PhotoFramePreset.values[index];
    if (preset == _config.preset) {
      return;
    }
    unawaited(FilmicHapticService.instance.triggerDetent());
    widget.controller.setPhotoFramePreset(preset);
    setState(() => _config = _config.copyWith(preset: preset));
  }

  void _jumpToPreset(PhotoFramePreset preset) {
    unawaited(
      _pageController.animateToPage(
        preset.index,
        duration: const Duration(milliseconds: _pageAnimateDurationMs),
        curve: Curves.easeOutCubic,
      ),
    );
  }

  void _toggleFilmSim() {
    final next = !_config.showFilmSimulation;
    widget.controller.setPhotoFrameShowFilmSimulation(next);
    setState(() => _config = _config.copyWith(showFilmSimulation: next));
  }

  void _toggleExposureMetadata() {
    final next = !_config.showExposureMetadata;
    widget.controller.setPhotoFrameShowExposureMetadata(next);
    setState(() => _config = _config.copyWith(showExposureMetadata: next));
  }

  void _toggleCaptionLabel() {
    final next = !_config.showCaptionLabel;
    widget.controller.setPhotoFrameShowCaptionLabel(next);
    setState(() => _config = _config.copyWith(showCaptionLabel: next));
  }

  @override
  Widget build(BuildContext context) {
    final activePreset = _config.preset;
    final hasHorizontalHinge =
        widget.callerHasHorizontalHinge || hasHorizontalFoldHinge(context);
    final topClearance = hasHorizontalHinge
        ? LayoutConstants.topTelemetryPlateHeight + LayoutConstants.space8
        : 0.0;
    return LayoutBuilder(
      builder: (context, sheetConstraints) {
        final availableHeight = sheetConstraints.maxHeight.isFinite
            ? sheetConstraints.maxHeight
            : MediaQuery.sizeOf(context).height;
        final chromeReserve =
            _swipeSheetBaseChromeReserve +
            (_config.isEnabled ? _swipeSheetFieldRowReserve : 0.0);
        final pageViewHeight = (availableHeight - topClearance - chromeReserve)
            .clamp(_swipePageViewMinHeight, _swipePageViewHeight)
            .toDouble();
        return Padding(
          padding: EdgeInsets.only(top: topClearance),
          child: Center(
            heightFactor: LayoutConstants.unscaledCropFactor,
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: _swipeSheetMaxWidth),
              child: FilmicFrostedOverlaySurface(
                borderRadius: hasHorizontalHinge
                    ? BorderRadius.circular(
                        LayoutConstants.frostedOverlayCardRadius,
                      )
                    : const BorderRadius.vertical(
                        top: Radius.circular(
                          LayoutConstants.frostedOverlayCardRadius,
                        ),
                      ),
                padding: const EdgeInsets.fromLTRB(
                  0.0,
                  LayoutConstants.space10,
                  0.0,
                  LayoutConstants.space16,
                ),
                child: SingleChildScrollView(
                  key: FilmicSettingsKeys.photoFrameSwipeSheet,
                  primary: false,
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      Center(
                        child: Container(
                          width: LayoutConstants.darkroomSheetDragHandleWidth,
                          height: LayoutConstants.darkroomSheetDragHandleHeight,
                          decoration: BoxDecoration(
                            color: FilmicColors.silverHalidePrimary.withValues(
                              alpha:
                                  LayoutConstants.darkroomSheetDragHandleAlpha,
                            ),
                            borderRadius: BorderRadius.circular(
                              LayoutConstants.radiusPill,
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(height: LayoutConstants.space8),
                      Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space16,
                        ),
                        child: Row(
                          children: <Widget>[
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                mainAxisSize: MainAxisSize.min,
                                children: <Widget>[
                                  Text(
                                    '${StringConstants.settingsPhotoFrameLabel}'
                                    '${StringConstants.readoutSeparator}'
                                    '${activePreset.label}',
                                    style: FilmicTheme.sectionHeaderStyle
                                        .copyWith(
                                          color:
                                              FilmicColors.silverHalidePrimary,
                                        ),
                                  ),
                                  const SizedBox(
                                    height: LayoutConstants.space2,
                                  ),
                                  Text(
                                    StringConstants.settingsPhotoFrameSwipeHint,
                                    style: FilmicTheme.microEngravedStyle
                                        .copyWith(
                                          color: FilmicColors.seleniumSecondary,
                                        ),
                                  ),
                                ],
                              ),
                            ),
                            InkWell(
                              key: FilmicSettingsKeys.photoFrameSheetDoneButton,
                              canRequestFocus: false,
                              borderRadius: BorderRadius.circular(
                                LayoutConstants.radiusPill,
                              ),
                              onTap: () => Navigator.of(context).pop(),
                              child: ConstrainedBox(
                                constraints: const BoxConstraints(
                                  minWidth: LayoutConstants.minTouchTargetSize,
                                  minHeight: LayoutConstants.minTouchTargetSize,
                                ),
                                child: Center(
                                  widthFactor:
                                      LayoutConstants.unscaledCropFactor,
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: LayoutConstants.space8,
                                    ),
                                    child: Text(
                                      StringConstants.settingsInfoCloseLabel,
                                      style: FilmicTheme.captionMonoStyle
                                          .copyWith(
                                            color: FilmicColors.brassDialAccent,
                                            fontWeight: FontWeight.w600,
                                          ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: LayoutConstants.space12),
                      SizedBox(
                        height: pageViewHeight,
                        child: PageView.builder(
                          key: FilmicSettingsKeys.photoFrameSwipePageView,
                          controller: _pageController,
                          physics: const BouncingScrollPhysics(),
                          itemCount: PhotoFramePreset.values.length,
                          onPageChanged: _onPageChanged,
                          itemBuilder: (context, index) {
                            final preset = PhotoFramePreset.values[index];
                            return AnimatedBuilder(
                              animation: _pageController,
                              builder: (context, child) {
                                final currentPage =
                                    _pageController.hasClients &&
                                        _pageController.position.haveDimensions
                                    ? (_pageController.page ??
                                          activePreset.index.toDouble())
                                    : activePreset.index.toDouble();
                                final distance = (currentPage - index)
                                    .abs()
                                    .clamp(0.0, 1.0);
                                final focus = 1.0 - distance;
                                final scale =
                                    _swipeCardMinScale +
                                    _swipeCardScaleSpan * focus;
                                final opacity =
                                    _swipeCardMinOpacity +
                                    _swipeCardOpacitySpan * focus;
                                return Opacity(
                                  opacity: opacity,
                                  child: Transform.scale(
                                    scale: scale,
                                    child: child,
                                  ),
                                );
                              },
                              child: Padding(
                                key: FilmicSettingsKeys.photoFrameSheetCard(
                                  preset.name,
                                ),
                                padding: const EdgeInsets.symmetric(
                                  horizontal: LayoutConstants.space6,
                                  vertical: LayoutConstants.space4,
                                ),
                                child: PhotoFramePreviewArtwork(
                                  preset: preset,
                                  frameConfig: _config,
                                  sampleMetadata: widget.sampleMetadata,
                                  isLargePreview: true,
                                ),
                              ),
                            );
                          },
                        ),
                      ),
                      const SizedBox(height: LayoutConstants.space8),
                      Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: <Widget>[
                          for (final preset in PhotoFramePreset.values)
                            Semantics(
                              button: true,
                              selected: preset == activePreset,
                              label: preset.label,
                              child: InkWell(
                                key: FilmicSettingsKeys.photoFrameSheetDot(
                                  preset.name,
                                ),
                                canRequestFocus: false,
                                borderRadius: BorderRadius.circular(
                                  LayoutConstants.radiusPill,
                                ),
                                onTap: () => _jumpToPreset(preset),
                                child: SizedBox.square(
                                  dimension: LayoutConstants.minTouchTargetSize,
                                  child: Center(
                                    child: AnimatedContainer(
                                      duration: const Duration(
                                        milliseconds: _pageAnimateDurationMs,
                                      ),
                                      curve: Curves.easeOutCubic,
                                      width: preset == activePreset
                                          ? _dotActiveWidth
                                          : _dotInactiveWidth,
                                      height: _dotHeight,
                                      decoration: BoxDecoration(
                                        borderRadius: BorderRadius.circular(
                                          LayoutConstants.radiusPill,
                                        ),
                                        color: preset == activePreset
                                            ? (preset == PhotoFramePreset.off
                                                  ? FilmicColors
                                                        .silverHalidePrimary
                                                  : FilmicColors
                                                        .brassDialAccent)
                                            : FilmicColors.seleniumSecondary
                                                  .withValues(
                                                    alpha: _dotInactiveAlpha,
                                                  ),
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                        ],
                      ),
                      if (_config.isEnabled) ...<Widget>[
                        const SizedBox(height: LayoutConstants.space4),
                        Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: LayoutConstants.space16,
                          ),
                          child: Wrap(
                            alignment: WrapAlignment.center,
                            spacing: LayoutConstants.space4,
                            children: <Widget>[
                              SettingsChoiceButton(
                                pillKey: FilmicSettingsKeys
                                    .photoFrameSheetFieldFilmSim,
                                label: StringConstants.frameFieldFilmSimLabel,
                                isSelected: _config.showFilmSimulation,
                                leadingIcon: FilmSimExtractVectorIcon(
                                  size: LayoutConstants.space12,
                                  isActive: _config.showFilmSimulation,
                                  color: _config.showFilmSimulation
                                      ? FilmicColors.silverHalidePrimary
                                      : FilmicColors.seleniumSecondary,
                                ),
                                onTap: _toggleFilmSim,
                              ),
                              SettingsChoiceButton(
                                pillKey:
                                    FilmicSettingsKeys.photoFrameSheetFieldExif,
                                label: StringConstants.frameFieldExposureLabel,
                                isSelected: _config.showExposureMetadata,
                                leadingIcon: ApertureIrisIcon(
                                  size: LayoutConstants.space12,
                                  color: _config.showExposureMetadata
                                      ? FilmicColors.silverHalidePrimary
                                      : FilmicColors.seleniumSecondary,
                                ),
                                onTap: _toggleExposureMetadata,
                              ),
                              SettingsChoiceButton(
                                pillKey: FilmicSettingsKeys
                                    .photoFrameSheetFieldCaption,
                                label: StringConstants.frameFieldCaptionLabel,
                                isSelected: _config.showCaptionLabel,
                                leadingIcon: CalendarRollHashVectorIcon(
                                  size: LayoutConstants.space12,
                                  color: _config.showCaptionLabel
                                      ? FilmicColors.silverHalidePrimary
                                      : FilmicColors.seleniumSecondary,
                                ),
                                onTap: _toggleCaptionLabel,
                              ),
                            ],
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}
