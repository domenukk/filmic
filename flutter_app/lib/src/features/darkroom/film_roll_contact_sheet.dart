import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../state/filmic_controller.dart';
import 'damaged_roll_tile.dart';

/// Darkroom control bar for S10 Film Roll Mode:
/// - Load 24/36 exposure roll (locks stock for the roll)
/// - "No Peeking" toggle
/// - Rewind Roll trigger
/// - Develop Roll push/pull stop selector (`Pull −1`, `Box 0`, `Push +1`, `Push +2`) + confirm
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
      color: FilmicColors.dialDeckSurface,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space4,
      ),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            _RollActionPill(
              buttonKey: const Key('load_24_roll_button'),
              label: 'Load 24 Roll',
              isActive: session.isLoaded &&
                  session.capacity == FilmRollCapacity.exp24,
              accentColor: FilmicColors.brassDialAccent,
              onTap: () => unawaited(
                controller.loadFilmRoll(capacity: FilmRollCapacity.exp24),
              ),
            ),
            const SizedBox(width: LayoutConstants.space6),
            _RollActionPill(
              buttonKey: const Key('load_36_roll_button'),
              label: 'Load 36 Roll',
              isActive: session.isLoaded &&
                  session.capacity == FilmRollCapacity.exp36,
              accentColor: FilmicColors.brassDialAccent,
              onTap: () => unawaited(
                controller.loadFilmRoll(capacity: FilmRollCapacity.exp36),
              ),
            ),
            const SizedBox(width: LayoutConstants.space6),
            _RollActionPill(
              buttonKey: const Key('roll_no_peeking_toggle'),
              label: 'No Peeking',
              isActive: session.noPeeking,
              accentColor: FilmicColors.brassDialAccent,
              onTap: () => unawaited(
                controller.setRollNoPeeking(!session.noPeeking),
              ),
            ),
            const SizedBox(width: LayoutConstants.space6),
            _RollActionPill(
              buttonKey: const Key('darkroom_rewind_roll_button'),
              label: 'Rewind Roll',
              isActive: session.phase == FilmRollPhase.readyToRewind,
              accentColor: FilmicColors.brassDialAccent,
              onTap: () => unawaited(controller.rewindFilmRoll()),
            ),
            const SizedBox(width: LayoutConstants.space6),
            for (final stop in FilmPushPullStop.values) ...<Widget>[
              _RollActionPill(
                buttonKey: Key('develop_roll_push_${stop.name}'),
                label: stop.label,
                isActive: session.character.pushPull == stop,
                accentColor: FilmicColors.tungstenBlueInfo,
                onTap: () => unawaited(controller.selectRollPushPull(stop)),
              ),
              const SizedBox(width: LayoutConstants.space4),
            ],
            _RollActionPill(
              buttonKey: const Key('develop_roll_confirm_button'),
              label: 'Develop Roll',
              isActive: session.phase == FilmRollPhase.developed,
              accentColor: FilmicColors.rangefinderGreenOk,
              onTap: () => unawaited(
                controller.developRewoundRoll(
                  pushPull: session.character.pushPull,
                ),
              ),
            ),
            const SizedBox(width: LayoutConstants.space6),
            _RollActionPill(
              buttonKey: const Key('roll_print_with_borders_toggle'),
              label: 'Print with borders',
              isActive: session.printWithBorders,
              accentColor: FilmicColors.brassDialAccent,
              onTap: () => unawaited(
                controller.setPrintWithBorders(!session.printWithBorders),
              ),
            ),
            const SizedBox(width: LayoutConstants.space6),
            _RollActionPill(
              buttonKey: const Key('toggle_frame_roll_character_fresh_button'),
              label: 'Develop Fresh',
              isActive: isFreshBypassed,
              accentColor: FilmicColors.rangefinderGreenOk,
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
          ],
        ),
      ),
    );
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
      key: const Key('no_peeking_hidden_preview_card'),
      color: FilmicColors.obsidianChassis,
      alignment: Alignment.center,
      padding: const EdgeInsets.all(LayoutConstants.space20),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          const Icon(
            Icons.visibility_off_outlined,
            size: 32.0,
            color: FilmicColors.brassDialAccent,
          ),
          const SizedBox(height: LayoutConstants.space10),
          Text(
            'NO PEEKING — REWIND & DEVELOP ROLL',
            textAlign: TextAlign.center,
            style: FilmicTheme.bodyMonoStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w700,
            ),
          ),
          const SizedBox(height: LayoutConstants.space6),
          Text(
            'ROLL #${session.rollNumber} · ${session.lockedStockName} · '
            'REM ${session.remainingExposures}',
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

/// S10 Darkroom contact sheet with 35mm sprocketed film strip, stock name,
/// `ROLL #N` badge, and DX edge-print frame numbers (`▷ 1A`, `▷ 2A`, ...).
class FilmRollContactSheet extends StatelessWidget {
  const FilmRollContactSheet({
    super.key,
    required this.studioState,
    required this.controller,
  });

  final FilmicStudioState studioState;
  final FilmicStudioController controller;

  @override
  Widget build(BuildContext context) {
    final session = studioState.filmRollSession;
    final defaultRollNum = session.rollNumber > 0 ? session.rollNumber : 1;

    return Container(
      height: 66.0,
      color: FilmicColors.vulcaniteSurface,
      child: ListView.separated(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space12,
          vertical: LayoutConstants.space6,
        ),
        itemCount: studioState.capturedRoll.length +
            studioState.damagedRollEntries.length,
        separatorBuilder: (context, index) =>
            const SizedBox(width: LayoutConstants.space8),
        itemBuilder: (context, index) {
          final rollLength = studioState.capturedRoll.length;
          if (index >= rollLength) {
            final damaged = studioState.damagedRollEntries[index - rollLength];
            return DamagedRollTile(
              key: Key('damaged_roll_item_${damaged.id}'),
              entry: damaged,
            );
          }
          final item = studioState.capturedRoll[index];
          final isSelected = index == studioState.selectedCaptureIndex;
          final rollNum = item.rollNumber ?? defaultRollNum;
          return InkWell(
            key: Key('contact_sheet_item_${item.id}'),
            borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
            onTap: () => controller.selectCapturedFrame(index),
            child: Container(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space8,
                vertical: LayoutConstants.space4,
              ),
              decoration: BoxDecoration(
                color: isSelected
                    ? FilmicColors.elevatedRowSurface
                    : Colors.transparent,
                borderRadius:
                    BorderRadius.circular(LayoutConstants.radiusSmall),
                border: Border.all(
                  color: isSelected
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.hairlineDivider,
                ),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  ClipRRect(
                    borderRadius: BorderRadius.circular(3.0),
                    child: SizedBox(
                      width: 32.0,
                      height: 38.0,
                      child: Stack(
                        fit: StackFit.expand,
                        children: <Widget>[
                          if (session.arePreviewsHidden)
                            const ColoredBox(
                              color: FilmicColors.obsidianChassis,
                              child: Icon(
                                Icons.lock_outline,
                                size: 14.0,
                                color: FilmicColors.brassDialAccent,
                              ),
                            )
                          else
                            Image.memory(
                              item.summary.previewBmpBytes,
                              fit: BoxFit.cover,
                              gaplessPlayback: true,
                            ),
                          const IgnorePointer(
                            child: CustomPaint(
                              painter: _ContactStripSprocketPainter(),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space8),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: <Widget>[
                      Text(
                        '${item.dxFrameLabel} · ${item.stockPreset.name} · ROLL #$rollNum',
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: isSelected
                              ? FilmicColors.brassDialAccent
                              : FilmicColors.silverHalidePrimary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      Text(
                        '◁ ${item.id} · ${item.stockPreset.code} · ${item.captureMode.code} · ${(item.jpegSizeBytes / 1024).toStringAsFixed(0)} KB',
                        style: FilmicTheme.microEngravedStyle,
                      ),
                    ],
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

class _ContactStripSprocketPainter extends CustomPainter {
  const _ContactStripSprocketPainter();

  @override
  void paint(Canvas canvas, Size size) {
    const stripH = 3.6;
    final rebatePaint = Paint()
      ..color = FilmicColors.obsidianChassis.withValues(alpha: 0.76)
      ..style = PaintingStyle.fill;
    canvas.drawRect(Rect.fromLTWH(0.0, 0.0, size.width, stripH), rebatePaint);
    canvas.drawRect(
      Rect.fromLTWH(0.0, size.height - stripH, size.width, stripH),
      rebatePaint,
    );

    final holePaint = Paint()
      ..color = FilmicColors.silverHalidePrimary.withValues(alpha: 0.48)
      ..style = PaintingStyle.fill;
    const holeW = 2.8;
    const holeH = 1.6;
    const pitch = 6.2;
    for (double x = 3.0; x + holeW <= size.width - 2.0; x += pitch) {
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(x, (stripH - holeH) * 0.5, holeW, holeH),
          const Radius.circular(0.4),
        ),
        holePaint,
      );
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(
            x,
            size.height - stripH + ((stripH - holeH) * 0.5),
            holeW,
            holeH,
          ),
          const Radius.circular(0.4),
        ),
        holePaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _ContactStripSprocketPainter oldDelegate) =>
      false;
}

class _RollActionPill extends StatelessWidget {
  const _RollActionPill({
    required this.label,
    required this.isActive,
    required this.onTap,
    this.buttonKey,
    this.accentColor,
  });

  final Key? buttonKey;
  final String label;
  final bool isActive;
  final VoidCallback onTap;
  final Color? accentColor;

  @override
  Widget build(BuildContext context) {
    final activeColor = accentColor ?? FilmicColors.brassDialAccent;
    return InkWell(
      key: buttonKey,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: isActive ? FilmicColors.elevatedRowSurface : Colors.transparent,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          border: Border.all(
            color: isActive ? activeColor : FilmicColors.hairlineDivider,
          ),
        ),
        child: Text(
          label,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: isActive ? activeColor : FilmicColors.seleniumSecondary,
          ),
        ),
      ),
    );
  }
}
