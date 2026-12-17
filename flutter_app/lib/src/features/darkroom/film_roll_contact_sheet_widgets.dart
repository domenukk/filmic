import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../state/filmic_controller.dart';
import 'darkroom_action_pill.dart';

/// Darkroom control bar for S10 Film Roll Mode:
/// - Load 24/36 exposure roll (locks stock for the roll)
/// - "No Peeking" toggle
/// - Rewind Roll trigger
/// - Develop Roll push/pull stop selector (`Pull −1`, `Normal`, `Push +1`, `Push +2`) + confirm
/// - "Print with borders" toggle
/// - Per-frame "Develop Fresh" toggle (bypasses roll character without modifying RAW negative)
class FilmRollModeControls extends StatelessWidget {
  const FilmRollModeControls({
    super.key,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final session = studioState.filmRollSession;
    final selectedCapture = studioState.selectedCapture;
    final isFreshBypassed = selectedCapture?.rollCharacterBypassed ?? false;

    return Container(
      color: Colors.transparent,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space6,
      ),
      child: IntrinsicWidth(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.center,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.center,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: _withHorizontalSpacing(
                  _buildRollLoadButtons(session),
                ),
              ),
            ),
            const SizedBox(height: LayoutConstants.space6),
            FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.center,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: _withHorizontalSpacing(<Widget>[
                  ..._buildPushPullButtons(session),
                  ..._buildFrameCharacterButton(
                    selectedCapture,
                    isFreshBypassed,
                  ),
                ]),
              ),
            ),
          ],
        ),
      ),
    );
  }

  List<Widget> _withHorizontalSpacing(List<Widget> items) {
    return <Widget>[
      for (var i = 0; i < items.length; i++) ...<Widget>[
        if (i > 0) const SizedBox(width: LayoutConstants.space6),
        items[i],
      ],
    ];
  }

  static String _shortPushPullLabel(FilmPushPullStop stop) => switch (stop) {
        FilmPushPullStop.pull1 => StringConstants.pushPullPull1Short,
        FilmPushPullStop.boxSpeed => StringConstants.pushPullNormalShort,
        FilmPushPullStop.push1 => StringConstants.pushPullPush1Short,
        FilmPushPullStop.push2 => StringConstants.pushPullPush2Short,
      };

  List<Widget> _buildRollLoadButtons(FilmRollSession session) {
    return <Widget>[
      if (session.isLoaded)
        DarkroomActionPill(
          buttonKey: FilmicDarkroomKeys.unloadFilmRollButton,
          label: FilmicDarkroomStrings.filmRollUnloadShortLabel,
          tooltip: FilmicDarkroomStrings.filmRollUnloadTooltip,
          isActive: false,
          iconWidget: const FilmRollUnloadVectorIcon(
            size: LayoutConstants.space14,
            color: FilmicColors.seleniumSecondary,
          ),
          onTap: () => unawaited(controller.unloadFilmRoll()),
        ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.load24RollButton,
        label: FilmicDarkroomStrings.filmRoll24ShortLabel,
        tooltip: StringConstants.filmRoll24ExpLabel,
        isActive:
            session.isLoaded && session.capacity == FilmRollCapacity.exp24,
        onTap: () => unawaited(
          controller.loadFilmRoll(capacity: FilmRollCapacity.exp24),
        ),
      ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.load36RollButton,
        label: FilmicDarkroomStrings.filmRoll36ShortLabel,
        tooltip: StringConstants.filmRoll36ExpLabel,
        isActive:
            session.isLoaded && session.capacity == FilmRollCapacity.exp36,
        onTap: () => unawaited(
          controller.loadFilmRoll(capacity: FilmRollCapacity.exp36),
        ),
      ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.rollNoPeekingToggle,
        label: FilmicDarkroomStrings.filmRollBlindShortLabel,
        tooltip: StringConstants.filmRollNoPeekingLabel,
        isActive: session.noPeeking,
        iconWidget: HudAuxiliaryVectorIcon(
          kind: session.noPeeking
              ? HudAuxiliaryVectorKind.ghostEyeOff
              : HudAuxiliaryVectorKind.ghostEyeOn,
          size: LayoutConstants.space14,
          color: session.noPeeking
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
        ),
        onTap: () => unawaited(
          controller.setRollNoPeeking(!session.noPeeking),
        ),
      ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.darkroomRewindRollButton,
        label: FilmicDarkroomStrings.filmRollRewindShortLabel,
        tooltip: StringConstants.filmRollRewindLabel,
        isActive: session.phase == FilmRollPhase.readyToRewind,
        iconWidget: VideoTransportVectorIcon(
          kind: VideoTransportIconKind.replay,
          size: LayoutConstants.space14,
          color: session.phase == FilmRollPhase.readyToRewind
              ? FilmicColors.brassDialAccent
              : FilmicColors.seleniumSecondary,
        ),
        onTap: () => unawaited(controller.rewindFilmRoll()),
      ),
    ];
  }

  List<Widget> _buildPushPullButtons(FilmRollSession session) {
    return <Widget>[
      for (final stop in FilmPushPullStop.values)
        DarkroomActionPill(
          buttonKey: FilmicDarkroomKeys.developRollPush(stop.name),
          label: _shortPushPullLabel(stop),
          tooltip: stop.label,
          isActive: session.character.pushPull == stop,
          onTap: () => unawaited(controller.selectRollPushPull(stop)),
        ),
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.developRollConfirmButton,
        label: FilmicDarkroomStrings.filmRollDevelopLabel,
        tooltip: FilmicDarkroomStrings.filmRollDevelopLabel,
        isActive: session.phase == FilmRollPhase.developed,
        iconWidget: RedevelopSparkVectorIcon(
          size: LayoutConstants.space14,
          isActive: session.phase == FilmRollPhase.developed,
          color: session.phase == FilmRollPhase.developed
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
        ),
        onTap: () => unawaited(
          controller.developRewoundRoll(
            pushPull: session.character.pushPull,
          ),
        ),
      ),
    ];
  }

  List<Widget> _buildFrameCharacterButton(
    CapturedFrameRecord? selectedCapture,
    bool isFreshBypassed,
  ) {
    return <Widget>[
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.toggleFrameRollCharacterFreshButton,
        label: FilmicDarkroomStrings.filmRollFreshShortLabel,
        tooltip: FilmicDarkroomStrings.filmRollDevelopFreshLabel,
        isActive: isFreshBypassed,
        iconWidget: FilmSimExtractVectorIcon(
          size: LayoutConstants.space14,
          isActive: isFreshBypassed,
          color: isFreshBypassed
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
        ),
        onTap: () {
          if (selectedCapture != null) {
            unawaited(
              controller.toggleCaptureRollCharacterFresh(
                selectedCapture.id,
              ),
            );
          }
        },
      ),
    ];
  }
}

/// Hidden preview placeholder card shown in Darkroom when S10 "No peeking" mode
/// is active and the roll has not yet been rewound and developed.
class NoPeekingHiddenPreviewCard extends StatelessWidget {
  const NoPeekingHiddenPreviewCard({
    super.key,
    required this.session,
  });

  final FilmRollSession session;

  @override
  Widget build(BuildContext context) {
    return Container(
      key: FilmicDarkroomKeys.noPeekingHiddenPreviewCard,
      color: FilmicColors.obsidianChassis,
      alignment: Alignment.center,
      padding: const EdgeInsets.all(LayoutConstants.space20),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          const HudAuxiliaryVectorIcon(
            kind: HudAuxiliaryVectorKind.ghostEyeOff,
            size: LayoutConstants.noPeekingPlaceholderIconSize,
            color: FilmicColors.seleniumSecondary,
          ),
          const SizedBox(height: LayoutConstants.space10),
          Text(
            FilmicDarkroomStrings.filmRollNoPeekingCardTitle,
            textAlign: TextAlign.center,
            style: FilmicTheme.bodyMonoStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w700,
            ),
          ),
          const SizedBox(height: LayoutConstants.space6),
          Text(
            '${FilmicDarkroomStrings.filmRollNumberPrefix}${session.rollNumber}'
            '${StringConstants.readoutSeparator}${session.lockedStockName}'
            '${StringConstants.readoutSeparator}'
            '${FilmicDarkroomStrings.filmRollRemainingPrefix}${session.remainingExposures}',
            textAlign: TextAlign.center,
            style: FilmicTheme.captionMonoStyle.copyWith(
              color: FilmicColors.seleniumSecondary,
            ),
          ),
        ],
      ),
    );
  }
}

/// Single filmstrip frame card in [FilmRollContactSheet]:
/// 35mm sprocketed card for still photos, or clean sprocket-free cinema tile
/// with a play indicator for [VideoRollItem]s.
class ContactSheetRollCard extends StatelessWidget {
  const ContactSheetRollCard({
    super.key,
    required this.cardKey,
    required this.frameId,
    required this.caption,
    required this.isSelected,
    required this.isCompositeSelected,
    required this.onTap,
    required this.session,
    required this.previewBytes,
    required this.isDeveloping,
    this.isVideoClip = false,
    this.stackRenderCount = 1,
    this.isRawOnly = false,
  });

  static const double cardWidth = 88.0;
  static const double _defaultCardHeight =
      LayoutConstants.contactSheetHeight - 2 * LayoutConstants.space6;
  static const double _captionBannerVerticalPadding = 1.5;
  static const double _captionBannerBgAlpha = 0.72;
  static const double _captionFontSize = 8.5;
  static const double _developingBlurSigma = 1.8;
  static const double _videoPlayBadgeDiameter = 22.0;
  static const double _videoPlayIconSize = LayoutConstants.space12;
  static const double _videoPlayBadgeBgAlpha = 0.74;
  static const double _compositeCheckBadgeDiameter = 16.0;
  static const double _compositeCheckIconSize = 10.0;
  static const double _selectedTallyHeight = 2.0;

  final Key cardKey;
  final String frameId;
  final String caption;
  final bool isSelected;
  final bool isCompositeSelected;
  final VoidCallback? onTap;
  final FilmRollSession session;
  final Uint8List previewBytes;
  final bool isDeveloping;
  final bool isVideoClip;
  final int stackRenderCount;
  final bool isRawOnly;

  BoxDecoration _buildDecoration() {
    return BoxDecoration(
      color: isCompositeSelected
          ? FilmicColors.brassDialAccent
              .withValues(alpha: LayoutConstants.badgeBgAlpha)
          : (isSelected
              ? FilmicColors.brassDialAccent.withValues(
                  alpha: LayoutConstants.borderlessActionChipRestingAlpha,
                )
              : Colors.transparent),
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      border: isCompositeSelected
          ? Border.all(
              color: FilmicColors.brassDialAccent,
              width: LayoutConstants.activeChipBorderWidth,
            )
          : null,
    );
  }

  Widget _buildDevelopingLayer() {
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        if (previewBytes.isNotEmpty)
          ImageFiltered(
            imageFilter: ui.ImageFilter.blur(
              sigmaX: _developingBlurSigma,
              sigmaY: _developingBlurSigma,
            ),
            child: Image.memory(
              previewBytes,
              fit: BoxFit.cover,
              gaplessPlayback: true,
              cacheWidth: LayoutConstants.contactSheetThumbCacheWidth,
              filterQuality: FilterQuality.medium,
              errorBuilder: (context, error, stackTrace) {
                debugPrint(
                  '[FilmRollContactSheet] In-flight developing preview decode failed for frame $frameId: $error\n$stackTrace',
                );
                return const ColoredBox(color: FilmicColors.obsidianChassis);
              },
            ),
          )
        else
          const ColoredBox(color: FilmicColors.obsidianChassis),
        ColoredBox(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: LayoutConstants.contactDevelopingDimAlpha,
          ),
          child: const Center(
            child: SizedBox(
              width: LayoutConstants.contactDevelopingIndicatorSize,
              height: LayoutConstants.contactDevelopingIndicatorSize,
              child: CircularProgressIndicator(
                strokeWidth: LayoutConstants.fineProgressStroke,
                color: FilmicColors.brassDialAccent,
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildDevelopedImage() {
    if (previewBytes.isEmpty) {
      return const ColoredBox(color: FilmicColors.obsidianChassis);
    }
    return Image.memory(
      previewBytes,
      fit: BoxFit.cover,
      gaplessPlayback: true,
      cacheWidth: LayoutConstants.contactSheetThumbCacheWidth,
      filterQuality: FilterQuality.medium,
      errorBuilder: (context, error, stackTrace) {
        debugPrint(
          '[FilmRollContactSheet] Preview decode failed for frame $frameId: $error\n$stackTrace',
        );
        return const ColoredBox(
          color: FilmicColors.obsidianChassis,
          child: Center(
            child: HudAuxiliaryVectorIcon(
              kind: HudAuxiliaryVectorKind.damagedFrame,
              size: LayoutConstants.contactDevelopingIndicatorSize,
              color: FilmicColors.engravingMuted,
            ),
          ),
        );
      },
    );
  }

  Widget _buildVideoPlayBadge() {
    return IgnorePointer(
      child: Center(
        child: Container(
          width: _videoPlayBadgeDiameter,
          height: _videoPlayBadgeDiameter,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: FilmicColors.obsidianChassis
                .withValues(alpha: _videoPlayBadgeBgAlpha),
          ),
          alignment: Alignment.center,
          child: const VideoTransportVectorIcon(
            kind: VideoTransportIconKind.play,
            size: _videoPlayIconSize,
            color: FilmicColors.silverHalidePrimary,
          ),
        ),
      ),
    );
  }

  Widget _buildThumbnail() {
    return SizedBox.expand(
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          if (isDeveloping)
            _buildDevelopingLayer()
          else if (!isVideoClip && session.arePreviewsHidden)
            const ColoredBox(
              color: FilmicColors.obsidianChassis,
              child: Center(
                child: ProToolChipVectorIcon(
                  kind: ProToolVectorKind.wbLock,
                  size: LayoutConstants.contactDevelopingIndicatorSize,
                  color: FilmicColors.seleniumSecondary,
                ),
              ),
            )
          else
            _buildDevelopedImage(),
          if (isVideoClip)
            _buildVideoPlayBadge()
          else
            const IgnorePointer(
              child: RepaintBoundary(
                child: CustomPaint(
                  painter: _ContactStripSprocketPainter(),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildTopCornerBadge() {
    if (isDeveloping) {
      return const SizedBox.shrink();
    }
    final topOffset = isVideoClip
        ? LayoutConstants.space4
        : LayoutConstants.contactStripSprocketHeight + LayoutConstants.space2;
    if (stackRenderCount > 1) {
      return Positioned(
        top: topOffset,
        right: LayoutConstants.space4,
        child: IgnorePointer(
          child: Container(
            key: FilmicDarkroomKeys.contactSheetStackBadge(frameId),
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
              vertical: LayoutConstants.contactSheetBadgeVerticalPadding,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(
                alpha: LayoutConstants.frostedOverlaySurfaceAlpha,
              ),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const StackLayersVectorIcon(
                  size: LayoutConstants.contactSheetBadgeIconSize,
                  color: FilmicColors.silverHalidePrimary,
                ),
                const SizedBox(width: LayoutConstants.space2),
                Text(
                  '$stackRenderCount',
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    fontSize: LayoutConstants.contactSheetBadgeFontSize,
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w700,
                    fontFeatures: const <ui.FontFeature>[
                      ui.FontFeature.tabularFigures(),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }
    if (!isVideoClip && isRawOnly) {
      return Positioned(
        top: topOffset,
        right: LayoutConstants.space4,
        child: IgnorePointer(
          child: Container(
            key: FilmicDarkroomKeys.contactSheetRawOnlyBadge(frameId),
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
              vertical: LayoutConstants.contactSheetBadgeVerticalPadding,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.obsidianChassis.withValues(
                alpha: LayoutConstants.frostedOverlaySurfaceAlpha,
              ),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const RawNegativeBadgeVectorIcon(
                  size: LayoutConstants.contactSheetBadgeIconSize,
                  color: FilmicColors.brassDialAccent,
                ),
                const SizedBox(width: LayoutConstants.space2),
                Text(
                  StringConstants.proToolRawLabel,
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    fontSize: LayoutConstants.contactSheetBadgeFontSize,
                    color: FilmicColors.brassDialAccent,
                    fontWeight: FontWeight.w700,
                    letterSpacing: LayoutConstants.badgeLetterSpacing,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }
    return const SizedBox.shrink();
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) => Semantics(
        label: frameId,
        selected: isSelected,
        child: Tooltip(
          message: frameId,
          child: InkWell(
            key: cardKey,
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
            onTap: onTap,
            child: Container(
              width: cardWidth,
              height: constraints.hasBoundedHeight ? null : _defaultCardHeight,
              decoration: _buildDecoration(),
              child: ClipRRect(
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSmall),
                child: Stack(
                  fit: StackFit.expand,
                  children: <Widget>[
                    _buildThumbnail(),
                    _buildTopCornerBadge(),
                    if (isCompositeSelected)
                      Positioned(
                        top: isVideoClip
                            ? LayoutConstants.space4
                            : LayoutConstants.contactStripSprocketHeight +
                                LayoutConstants.space2,
                        left: LayoutConstants.space4,
                        child: IgnorePointer(
                          child: Container(
                            width: _compositeCheckBadgeDiameter,
                            height: _compositeCheckBadgeDiameter,
                            decoration: const BoxDecoration(
                              shape: BoxShape.circle,
                              color: FilmicColors.brassDialAccent,
                            ),
                            alignment: Alignment.center,
                            child: const HudAuxiliaryVectorIcon(
                              kind: HudAuxiliaryVectorKind.check,
                              size: _compositeCheckIconSize,
                              color: FilmicColors.obsidianChassis,
                            ),
                          ),
                        ),
                      ),
                    if (isSelected && !isCompositeSelected)
                      const Positioned(
                        left: LayoutConstants.space10,
                        right: LayoutConstants.space10,
                        bottom: 0.0,
                        child: IgnorePointer(
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              color: FilmicColors.brassDialAccent,
                              borderRadius: BorderRadius.vertical(
                                top: Radius.circular(
                                  LayoutConstants.radiusSharp,
                                ),
                              ),
                            ),
                            child: SizedBox(height: _selectedTallyHeight),
                          ),
                        ),
                      ),
                    Positioned(
                      left: 0.0,
                      right: 0.0,
                      bottom: isVideoClip
                          ? 0.0
                          : LayoutConstants.contactStripSprocketHeight,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: LayoutConstants.space4,
                          vertical: _captionBannerVerticalPadding,
                        ),
                        color: FilmicColors.obsidianChassis.withValues(
                          alpha: _captionBannerBgAlpha,
                        ),
                        alignment: Alignment.centerLeft,
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          alignment: Alignment.centerLeft,
                          child: Text(
                            caption,
                            maxLines: 1,
                            softWrap: false,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              fontSize: _captionFontSize,
                              color: FilmicColors.silverHalidePrimary,
                              fontWeight: isSelected || isCompositeSelected
                                  ? FontWeight.w700
                                  : FontWeight.w500,
                              fontFeatures: const <ui.FontFeature>[
                                ui.FontFeature.tabularFigures(),
                              ],
                            ),
                          ),
                        ),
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
  }
}

class _ContactStripSprocketPainter extends CustomPainter {
  const _ContactStripSprocketPainter();

  static final Paint rebatePaint = Paint()
    ..color = FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.sprocketRebateAlpha,
    )
    ..style = PaintingStyle.fill;

  static final Paint holePaint = Paint()
    ..color = FilmicColors.silverHalidePrimary.withValues(
      alpha: LayoutConstants.sprocketHoleAlpha,
    )
    ..style = PaintingStyle.fill;

  @override
  void paint(Canvas canvas, Size size) {
    const stripH = LayoutConstants.contactStripSprocketHeight;
    canvas.drawRect(Rect.fromLTWH(0.0, 0.0, size.width, stripH), rebatePaint);
    canvas.drawRect(
      Rect.fromLTWH(0.0, size.height - stripH, size.width, stripH),
      rebatePaint,
    );

    const holeW = LayoutConstants.contactStripSprocketHoleWidth;
    const holeH = LayoutConstants.contactStripSprocketHoleHeight;
    const pitch = LayoutConstants.contactStripSprocketPitch;
    const cornerRadius = Radius.circular(
      LayoutConstants.sprocketHoleCornerRadius,
    );
    const topHoleY = (stripH - holeH) * LayoutConstants.verticalCenterRatio;
    final bottomHoleY = size.height - stripH + topHoleY;
    for (double x = LayoutConstants.sprocketHoleStartMargin;
        x + holeW <= size.width - LayoutConstants.sprocketHoleEndMargin;
        x += pitch) {
      canvas
        ..drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(x, topHoleY, holeW, holeH),
            cornerRadius,
          ),
          holePaint,
        )
        ..drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(x, bottomHoleY, holeW, holeH),
            cornerRadius,
          ),
          holePaint,
        );
    }
  }

  @override
  bool shouldRepaint(covariant _ContactStripSprocketPainter oldDelegate) =>
      false;
}
