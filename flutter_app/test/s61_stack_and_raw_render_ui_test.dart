import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_stack_switcher.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(390.0, 844.0);
const Size _compactAndroidViewport = Size(360.0, 640.0);
const double _unitPixelRatio = 1.0;
const double _zeroJumpToleranceDp = 0.5;
const double _renderIconSize = 28.0;
const int _rasterCanvasPx = 48;
const int _minLitPixels = 20;
const int _litChannelThreshold = 16;
const int _rgbStrideBytes = 4;
const int _expectedForwardSwipeSign = -1;
const int _zeroCount = 0;
const int _oneCount = 1;
const int _twoCount = 2;
const int _threeCount = 3;
const int _fourCount = 4;
const double _slowVideoDragLeftDx = -110.0;
const double _slowVideoDragRightDx = 110.0;
const int _slowDragSteps = 12;
const Duration _slowDragStepDelay = Duration(milliseconds: 25);
const Duration _settlePump = Duration(milliseconds: 240);
const Duration _realIoSettleDelay = Duration(milliseconds: 60);
const Duration _recordingElapsed = Duration(seconds: 4);

const String _frame1Id = 'FRM-0001';
const String _frame1R2Id = 'FRM-0001_r2';
const String _frame1R3Id = 'FRM-0001_r3';
const String _frame1R4Id = 'FRM-0001_r4';
const String _frame2Id = 'FRM-0002';
const String _frame3Id = 'FRM-0003';

const Key _aspectFrameKey = Key('viewfinder_aspect_ratio_frame');
const Key _trashSelectedKey = Key('darkroom_trash_selected_button');
const Key _removeRenderItemKey = Key('darkroom_export_remove_render_item');
const Key _pruneRawItemKey = Key('darkroom_export_prune_raw_item');
const Key _moreMenuButtonKey = Key('darkroom_more_button');
const Key _trashStackMoreKey = Key('darkroom_more_trash_stack_button');
const Key _saveNewRenderKey = Key('film_lab_save_new_render_button');
const Key _photoDoneKey = Key('film_lab_photo_done_button');
const Key _quickUndoButtonKey = Key('darkroom_quick_undo_button');
const Key _clearTempCacheKey = Key('settings_clear_temp_cache_button');
const Key _tempCacheRowKey = Key('settings_storage_temp_cache_row');

final DateTime _baseClockUtc = DateTime.utc(2026, 11, 20, 15, 0, 0);

void _configurePhoneViewport(WidgetTester tester) {
  tester.view.physicalSize = _phoneViewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<void> _pumpAfterRealIo(
  WidgetTester tester,
  ProviderContainer container,
) async {
  final ctrl = container.read(filmicStudioControllerProvider.notifier);
  await tester.runAsync(() async {
    await ctrl.waitForPendingCaptureFlushes();
    await Future<void>.delayed(_realIoSettleDelay);
  });
  await tester.pump(_settlePump);
  await tester.pumpAndSettle();
}

File _rollFile(StorageLocations locations, String folderId, String fileName) =>
    File(<String>[folderId, fileName].fold(locations.rollDir, joinStoragePath));

Future<Uint8List> _rasterizeIconWidget(
  WidgetTester tester,
  Widget icon,
) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(
              width: _rasterCanvasPx.toDouble(),
              height: _rasterCanvasPx.toDouble(),
              child: Center(child: icon),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  final boundary =
      boundaryKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  late final Uint8List rgba;
  await tester.runAsync(() async {
    final img = await boundary.toImage(pixelRatio: _unitPixelRatio);
    final bd = await img.toByteData(format: ui.ImageByteFormat.rawRgba);
    img.dispose();
    rgba = bd!.buffer.asUint8List();
  });
  return rgba;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S61.3 Stack Switcher, Save as New Render & RAW/Render UI', () {
    testWidgets(
      '1. All 5 S61.3 Leica/Fujifilm custom vector SVGs render non-empty, pairwise-distinct geometric strokes',
      (tester) async {
        const specs = <(String, Widget)>[
          (
            'StackLayers',
            StackLayersVectorIcon(size: _renderIconSize, color: Colors.white),
          ),
          (
            'StackAddRender',
            StackAddRenderVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
          (
            'RemoveRenderKeepRaw',
            RemoveRenderKeepRawVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
          (
            'RawNegativeBadge',
            RawNegativeBadgeVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
          (
            'ReclaimStorageSpark',
            ReclaimStorageSparkVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
          (
            'RawNegativePrune',
            RawNegativePruneVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
          (
            'UnsaveExport',
            UnsaveExportVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
          (
            'PlusHairline',
            PlusHairlineVectorIcon(
              size: _renderIconSize,
              color: Colors.white,
            ),
          ),
        ];

        final rasters = <(String, Uint8List)>[];
        for (final (name, widget) in specs) {
          final pixels = await _rasterizeIconWidget(tester, widget);
          var lit = _zeroCount;
          for (var i = 0; i < pixels.length; i += _rgbStrideBytes) {
            if (pixels[i] > _litChannelThreshold ||
                pixels[i + 1] > _litChannelThreshold ||
                pixels[i + 2] > _litChannelThreshold) {
              lit += 1;
            }
          }
          expect(
            lit,
            greaterThan(_minLitPixels),
            reason: '$name must paint crisp visible vector strokes',
          );
          rasters.add((name, pixels));
        }

        for (var i = 0; i < rasters.length; i++) {
          for (var j = i + 1; j < rasters.length; j++) {
            expect(
              rasters[i].$2,
              isNot(equals(rasters[j].$2)),
              reason:
                  '${rasters[i].$1} and ${rasters[j].$1} must be pairwise distinct',
            );
          }
        }
      },
    );

    testWidgets(
      '2. Queued/developing multi-shot frames render in FilmRollContactSheet + DarkroomDevelopingStatusPill, and tapping Trash immediately cancels & advances forward (_lastSwipeDirection == -1)',
      (tester) async {
        _configurePhoneViewport(tester);
        final locations = createTestStorageLocations();
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer(locations: locations);
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        var tick = _zeroCount;
        ctrl.debugClockNow = () {
          tick += 1;
          return _baseClockUtc.add(Duration(seconds: tick));
        };

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settlePump);

        // Pause background queue and fire 3 rapid captures back-to-back.
        ctrl.captureQueue.pause();
        final shot1 = ctrl.triggerShutterCapture();
        final shot2 = ctrl.triggerShutterCapture();
        final shot3 = ctrl.triggerShutterCapture();

        ctrl.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 50));

        // All 3 developing tiles appear immediately in FilmRollContactSheet: [FRM-0003, FRM-0002, FRM-0001].
        expect(
          find.byKey(const Key('contact_sheet_item_$_frame3Id')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('contact_sheet_item_$_frame2Id')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('contact_sheet_item_$_frame1Id')),
          findsOneWidget,
        );

        // DarkroomDevelopingStatusPill shows stage description and queued count (`… (3 queued)`).
        final developingBadge =
            find.byKey(DarkroomDevelopingStatusPill.badgeKey);
        expect(developingBadge, findsOneWidget);
        expect(
          find.descendant(
            of: developingBadge,
            matching: find.textContaining(
              '($_threeCount${StringConstants.darkroomDevelopingQueueCountSuffix}',
            ),
          ),
          findsOneWidget,
        );

        // Tap Trash on in-flight FRM-0003 -> immediately removes FRM-0003, advances to FRM-0002 at index 0,
        // and sets DarkroomInteractiveViewer._lastSwipeDirection = -1 (forward-from-right!).
        await tester.tap(find.byKey(_trashSelectedKey));
        await tester.pump();

        final afterCancelState = container.read(filmicStudioControllerProvider);
        expect(afterCancelState.selectedRollItemId, equals(_frame2Id));
        expect(afterCancelState.selectedCapture?.id, equals(_frame2Id));
        expect(
          find.byKey(const Key('contact_sheet_item_$_frame3Id')),
          findsNothing,
        );
        expect(
          find.descendant(
            of: developingBadge,
            matching: find.textContaining(
              '($_twoCount${StringConstants.darkroomDevelopingQueueCountSuffix}',
            ),
          ),
          findsOneWidget,
        );

        final viewerState = tester.state<DarkroomInteractiveViewerState>(
          find.byType(DarkroomInteractiveViewer),
        );
        expect(
          viewerState.debugLastSwipeDirection,
          equals(_expectedForwardSwipeSign),
        );

        // Resume queue and settle remaining captures cleanly.
        ctrl.captureQueue.resume();
        await tester.runAsync(() async {
          await shot1;
          await shot2;
          await shot3;
          await ctrl.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        expect(
          find.byKey(DarkroomDevelopingStatusPill.badgeKey),
          findsNothing,
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(_twoCount),
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '3. Film Lab Save as New Render creates 2nd & 3rd stacked renders preserving Render 1 stock, Contact Sheet renders [⧉ 3], DarkroomStackSwitcherPill switches in-place with 0.0dp jump, + adds 4th variant, and Trash Entire Stack works',
      (tester) async {
        _configurePhoneViewport(tester);
        final semanticsHandle = tester.ensureSemantics();
        try {
          final locations = createTestStorageLocations();
          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer(locations: locations);
            await selectCalibrationBench(container);
          });
          addTearDown(container.dispose);

          final ctrl = container.read(filmicStudioControllerProvider.notifier)
            ..selectFilmStock(FilmStockId.chrome64)
            ..selectCaptureMode(CaptureMode.singleRawDng);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_settlePump);

          await tester.runAsync(() async {
            await ctrl.triggerShutterCapture();
            await ctrl.waitForPendingCaptureFlushes();
          });
          ctrl.selectWorkspace(WorkspaceTab.darkroom);
          await _pumpAfterRealIo(tester, container);

          // Single-render photo does NOT show DarkroomStackSwitcherPill yet.
          expect(find.byKey(DarkroomStackSwitcherPill.pillKey), findsNothing);
          final baselineStageRect = tester.getRect(find.byKey(_aspectFrameKey));

          // Open in Film Lab -> select Classic B&W -> tap film_lab_save_new_render_button (#2).
          ctrl.openSelectedPhotoInFilmLab();
          await tester.pumpAndSettle();
          expect(find.byKey(_saveNewRenderKey), findsOneWidget);
          expect(find.byKey(_photoDoneKey), findsOneWidget);

          ctrl.selectFilmStock(FilmStockId.classicBw);
          await tester.pump(_settlePump);
          await tester.tap(find.byKey(_saveNewRenderKey));
          await _pumpAfterRealIo(tester, container);

          // Re-open in Film Lab -> select Tungsten 800T -> tap film_lab_save_new_render_button (#3).
          ctrl.openSelectedPhotoInFilmLab();
          await tester.pumpAndSettle();
          ctrl.selectFilmStock(FilmStockId.tungsten800T);
          await tester.pump(_settlePump);
          await tester.tap(find.byKey(_saveNewRenderKey));
          await _pumpAfterRealIo(tester, container);

          // Verify Render 1 stayed Kodachrome64, Render 2 stayed Classic B&W, Render 3 is Cinestill 800T!
          var state = container.read(filmicStudioControllerProvider);
          expect(state.unifiedRollItems, hasLength(_oneCount));
          final stackItem = state.unifiedRollItems.single as PhotoRollItem;
          expect(stackItem.renderCount, equals(_threeCount));
          expect(
            stackItem.stackRenders.map((r) => r.stockPreset.id).toList(),
            equals(<FilmStockId>[
              FilmStockId.chrome64,
              FilmStockId.classicBw,
              FilmStockId.tungsten800T,
            ]),
          );

          // FilmRollContactSheet renders [⧉ 3] stack badge on the active stack tile!
          final stackBadgeFinder = find.byKey(
            Key('contact_sheet_stack_badge_${stackItem.id}'),
          );
          expect(stackBadgeFinder, findsOneWidget);
          expect(
            find.descendant(
              of: stackBadgeFinder,
              matching: find.text('$_threeCount'),
            ),
            findsOneWidget,
          );

          // DarkroomStackSwitcherPill shows icon-first StackLayersVectorIcon header (<= 3 tabs) and clean stock labels (never doubled!).
          final switcherPill = find.byKey(DarkroomStackSwitcherPill.pillKey);
          expect(switcherPill, findsOneWidget);
          expect(
            find.descendant(
              of: switcherPill,
              matching: find.byType(StackLayersVectorIcon),
            ),
            findsOneWidget,
          );
          expect(
            find.byTooltip(
              '${FilmicDarkroomStrings.darkroomStackVersionsLabel} '
              '$_threeCount${FilmicDarkroomStrings.darkroomStackCountSeparator}$_threeCount',
            ),
            findsOneWidget,
          );
          expect(
            tester
                .getSemantics(
                  find.byKey(const Key('darkroom_stack_render_chip_FRM-0001')),
                )
                .label,
            equals(stackItem.stackRenders[0].stockPreset.name),
          );
          for (var i = 0; i < stackItem.stackRenders.length; i++) {
            final render = stackItem.stackRenders[i];
            expect(
              tester
                  .getSemantics(
                    find.byKey(
                        DarkroomStackSwitcherPill.renderChipKey(render.id)),
                  )
                  .label,
              equals(render.stockPreset.name),
            );
          }

          // Switch Render 3 -> Render 1 -> Render 2 -> Render 3 in-place with 0.0dp stage rect jump even on frame 1!
          for (final renderId in const <String>[
            _frame1Id,
            _frame1R2Id,
            _frame1R3Id,
          ]) {
            final chipFinder =
                find.byKey(DarkroomStackSwitcherPill.renderChipKey(renderId));
            await tester.ensureVisible(chipFinder);
            await tester.tap(chipFinder);
            // Pump a single frame (WITHOUT pumpAndSettle) to verify 0.0dp immediate in-place swap!
            await tester.pump();
            expect(
              container
                  .read(filmicStudioControllerProvider)
                  .selectedCapture
                  ?.id,
              equals(renderId),
            );
            expect(
              find.descendant(
                of: switcherPill,
                matching: find.byType(StackLayersVectorIcon),
              ),
              findsOneWidget,
            );
            expect(
              find.descendant(
                of: chipFinder,
                matching: find.byKey(FilmicBrassTally.activeKey),
              ),
              findsOneWidget,
            );
            final immediateRect = tester.getRect(find.byKey(_aspectFrameKey));
            expect(
              (immediateRect.left - baselineStageRect.left).abs(),
              lessThanOrEqualTo(_zeroJumpToleranceDp),
            );
            expect(
              (immediateRect.top - baselineStageRect.top).abs(),
              lessThanOrEqualTo(_zeroJumpToleranceDp),
            );
            expect(
              (immediateRect.width - baselineStageRect.width).abs(),
              lessThanOrEqualTo(_zeroJumpToleranceDp),
            );
            expect(
              (immediateRect.height - baselineStageRect.height).abs(),
              lessThanOrEqualTo(_zeroJumpToleranceDp),
            );
          }

          // Tap trailing `+` ('New Version') button on DarkroomStackSwitcherPill -> creates 4th stacked variant!
          final addRenderFinder =
              find.byKey(DarkroomStackSwitcherPill.addRenderButtonKey);
          expect(
            tester.getSemantics(addRenderFinder).label,
            equals(FilmicDarkroomStrings.darkroomStackAddRenderTooltip),
          );
          await tester.tap(addRenderFinder);
          await _pumpAfterRealIo(tester, container);
          state = container.read(filmicStudioControllerProvider);
          expect(
            (state.unifiedRollItems.single as PhotoRollItem).renderCount,
            equals(_fourCount),
          );
          expect(state.selectedCapture?.id, equals(_frame1R4Id));
          expect(
            find.descendant(
              of: switcherPill,
              matching: find.text(
                '$_fourCount${FilmicDarkroomStrings.darkroomStackCountSeparator}$_fourCount',
              ),
            ),
            findsOneWidget,
          );
          expect(
            find.byTooltip(
              '${FilmicDarkroomStrings.darkroomStackVersionsLabel} '
              '$_fourCount${FilmicDarkroomStrings.darkroomStackCountSeparator}$_fourCount',
            ),
            findsOneWidget,
          );
          expect(
            tester
                .getSemantics(
                  find.byKey(
                    DarkroomStackSwitcherPill.renderChipKey(_frame1R4Id),
                  ),
                )
                .label,
            equals(
              '${stackItem.stackRenders[2].stockPreset.name}'
              '${StringConstants.readoutSeparator}'
              '${FilmicDarkroomStrings.darkroomStackCopySuffix}',
            ),
          );

          // Open More menu -> Trash Entire Stack (4) -> moves all 4 renders to Trash, then Undo restores!
          await tester.tap(find.byKey(_moreMenuButtonKey));
          await tester.pumpAndSettle();
          final trashStackBtn = find.byKey(_trashStackMoreKey);
          expect(trashStackBtn, findsOneWidget);
          expect(
            find.text(
              '${StringConstants.darkroomMoreTrashEntireStackLabel} ($_fourCount)',
            ),
            findsOneWidget,
          );
          await tester.tap(trashStackBtn);
          await _pumpAfterRealIo(tester, container);
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll,
            isEmpty,
          );
          expect(
            container.read(filmicStudioControllerProvider).trashedRoll,
            hasLength(_fourCount),
          );

          await tester.tap(find.byKey(_quickUndoButtonKey));
          await _pumpAfterRealIo(tester, container);
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll,
            hasLength(_fourCount),
          );
          expect(tester.takeException(), isNull);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    testWidgets(
      '4. Independent Remove Render (Keep RAW) transitions 1-render RAW to isRawOnly with [RAW] Contact Sheet badge & Develop CTA, and tapping CTA -> Film Lab ✓ restores full rendered photo',
      (tester) async {
        _configurePhoneViewport(tester);
        final semanticsHandle = tester.ensureSemantics();
        try {
          final locations = createTestStorageLocations();
          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer(locations: locations);
            await selectCalibrationBench(container);
          });
          addTearDown(container.dispose);

          final ctrl = container.read(filmicStudioControllerProvider.notifier)
            ..selectCaptureMode(CaptureMode.singleRawDng);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_settlePump);

          await tester.runAsync(() async {
            await ctrl.triggerShutterCapture();
            await ctrl.waitForPendingCaptureFlushes();
          });
          ctrl.selectWorkspace(WorkspaceTab.darkroom);
          await _pumpAfterRealIo(tester, container);

          // Open Details -> Original File -> tap Remove Render (Keep RAW).
          await tester
              .tap(find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton));
          await tester.pumpAndSettle();
          final removeRenderFinder = find.byKey(_removeRenderItemKey);
          await tester.ensureVisible(removeRenderFinder);
          await tester.pumpAndSettle();
          expect(removeRenderFinder, findsOneWidget);
          expect(
            find.text(StringConstants.darkroomExportRemoveRenderKeepRawLabel),
            findsOneWidget,
          );
          await tester.tap(removeRenderFinder);
          await _pumpAfterRealIo(tester, container);
          // Close Details sheet so RAW-only CTA is fully visible.
          await tester
              .tap(find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton));
          await tester.pumpAndSettle();

          var state = container.read(filmicStudioControllerProvider);
          expect(state.selectedCapture?.isRawOnly, isTrue);
          expect(state.selectedCapture?.summary.hasNegative, isTrue);
          expect(state.selectedCapture?.hasRenderedOutput, isFalse);
          expect(
            _rollFile(locations, _frame1Id, 'developed.jpg').existsSync(),
            isFalse,
          );
          expect(
            _rollFile(locations, _frame1Id, 'negative.dng').existsSync(),
            isTrue,
          );

          // Contact Sheet displays [RAW] badge and Darkroom displays darkroom_raw_only_develop_pill CTA!
          expect(
            find.byKey(const Key('contact_sheet_raw_only_badge_$_frame1Id')),
            findsOneWidget,
          );
          final developPill = find.byKey(DarkroomRawOnlyDevelopPill.pillKey);
          expect(developPill, findsOneWidget);
          expect(
            find.text(StringConstants.darkroomRawOnlyDevelopCtaLabel),
            findsOneWidget,
          );
          expect(
            tester.getSemantics(developPill).label,
            equals(StringConstants.darkroomRawOnlyDevelopCtaLabel),
          );

          // Tap darkroom_raw_only_develop_pill -> opens Film Lab (with Save as New Render hidden on isRawOnly) -> tap ✓ Done WITHOUT changing sliders!
          await tester.tap(developPill);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.filmLab),
          );
          expect(find.byKey(_saveNewRenderKey), findsNothing);
          expect(find.byKey(_photoDoneKey), findsOneWidget);

          await tester.tap(find.byKey(_photoDoneKey));
          await _pumpAfterRealIo(tester, container);

          // Photo returns to Darkroom with isRawOnly == false and developed.jpg written cleanly!
          state = container.read(filmicStudioControllerProvider);
          expect(state.activeWorkspace, equals(WorkspaceTab.darkroom));
          expect(state.selectedCapture?.isRawOnly, isFalse);
          expect(state.selectedCapture?.hasRenderedOutput, isTrue);
          expect(
            _rollFile(locations, _frame1Id, 'developed.jpg').existsSync(),
            isTrue,
          );
          expect(find.byKey(DarkroomRawOnlyDevelopPill.pillKey), findsNothing);
          expect(
            find.byKey(const Key('contact_sheet_raw_only_badge_$_frame1Id')),
            findsNothing,
          );
          expect(tester.takeException(), isNull);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    testWidgets(
      '5. Independent Prune RAW Negative clears hasNegative across all stack renders while keeping rendered variants, and Reclaim Space frees disk bytes in DarkroomMoreMenu & Settings -> Storage',
      (tester) async {
        _configurePhoneViewport(tester);
        final locations = createTestStorageLocations();
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer(locations: locations);
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..setSaveRawDngToLibrary(false)
          ..selectCaptureMode(CaptureMode.singleRawDng);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settlePump);

        // Capture Shot 1 (build 2-render stack) and Shot 2 (1-render RAW).
        await tester.runAsync(() async {
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
          await ctrl.duplicateCaptureAsNewRender(
            sourceRenderId: _frame1Id,
            stockOverride: FilmStockId.classicBw,
          );
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectRollItemById(_frame1Id);
        await _pumpAfterRealIo(tester, container);

        // Remove auto-saved JPEG exports from exportsDir so tempAndCacheBytes reflects .pruned.dng cleanly.
        await tester.runAsync(() async {
          await ctrl.clearTemporaryAndExportCaches();
        });
        await tester.pumpAndSettle();

        // Select stacked FRM-0001_r2 and tap Delete DNG in Details -> Original File.
        await tester
            .tap(find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton));
        await tester.pumpAndSettle();
        final pruneItemFinder = find.byKey(_pruneRawItemKey);
        await tester.ensureVisible(pruneItemFinder);
        await tester.pumpAndSettle();
        expect(pruneItemFinder, findsOneWidget);
        await tester.tap(pruneItemFinder);
        await _pumpAfterRealIo(tester, container);
        await tester
            .tap(find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton));
        await tester.pumpAndSettle();

        // Both FRM-0001 and FRM-0001_r2 have hasNegative == false AND hasRenderedOutput == true!
        var state = container.read(filmicStudioControllerProvider);
        final stackMembers = state.capturedRoll
            .where((r) => r.effectiveStackId == _frame1Id)
            .toList();
        expect(stackMembers, hasLength(_twoCount));
        expect(stackMembers.every((r) => !r.summary.hasNegative), isTrue);
        expect(stackMembers.every((r) => r.hasRenderedOutput), isTrue);
        expect(
            state.storageBreakdown.tempAndCacheBytes, greaterThan(_zeroCount));

        // Reclaim pruned space cleanly via controller (global Storage action lives in Settings)!
        await tester.runAsync(ctrl.reclaimPrunedRawSpaceNow);
        await _pumpAfterRealIo(tester, container);

        state = container.read(filmicStudioControllerProvider);
        expect(state.storageBreakdown.tempAndCacheBytes, equals(_zeroCount));

        // Now prune Shot 2 (FRM-0002) and verify Settings -> Storage Reclaim Space updates to 0 B and preserves CaptureStatusSucceeded!
        await tester.runAsync(() async {
          await ctrl.pruneCaptureRawNegativeById(_frame2Id);
          await ctrl.refreshStorageBreakdown();
        });
        ctrl.selectWorkspace(WorkspaceTab.diagnostics);
        await _pumpAfterRealIo(tester, container);
        expect(find.byType(DiagnosticsWorkspace), findsOneWidget);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .storageBreakdown
              .tempAndCacheBytes,
          greaterThan(_zeroCount),
        );

        // Verify on 360dp Android portrait that Cleanup uses 92dp label width (not 144dp) so Reclaim Space gets full 238dp pill space!
        tester.view.physicalSize = _compactAndroidViewport;
        await tester.pumpAndSettle();

        final clearBtn = find.byKey(_clearTempCacheKey);
        await tester.ensureVisible(clearBtn);
        expect(
          find.descendant(
            of: clearBtn,
            matching: find
                .textContaining(StringConstants.settingsClearTempCacheLabel),
          ),
          findsOneWidget,
        );
        final cleanupRowFinder =
            find.byKey(const Key('settings_raw_storage_row'));
        final cleanupLabelBox = find
            .descendant(
              of: cleanupRowFinder,
              matching: find.byType(SizedBox),
            )
            .first;
        expect(
          tester.getSize(cleanupLabelBox).width,
          closeTo(
            LayoutConstants.settingsPillRowLabelWidth,
            _zeroJumpToleranceDp,
          ),
        );
        await tester.tap(clearBtn);
        await _pumpAfterRealIo(tester, container);

        final postCleanupState = container.read(filmicStudioControllerProvider);
        expect(postCleanupState.storageBreakdown.tempAndCacheBytes,
            equals(_zeroCount));
        expect(postCleanupState.captureStatus, isA<CaptureStatusSucceeded>());
        final cleanupSummary =
            (postCleanupState.captureStatus as CaptureStatusSucceeded).summary;
        expect(
          cleanupSummary,
          startsWith(StorageConstants.clearedTempCachePrefix),
        );
        expect(
          cleanupSummary,
          isNot(contains('No pruned RAW files waiting to be reclaimed')),
        );
        expect(find.byKey(_tempCacheRowKey), findsNothing);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '6. D-6 Video Viewer Polish: slow low-velocity horizontal drag (>= swipeDistanceThreshold) turns pages between videos and photos',
      (tester) async {
        _configurePhoneViewport(tester);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await ctrl.triggerShutterCapture();
          await ctrl.startVideoCapture();
          ctrl.advanceRecordingElapsed(_recordingElapsed);
          await ctrl.stopVideoCapture();
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });

        final videoClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectRollItemById(videoClip.id);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(DarkroomVideoPreview), findsOneWidget);
        expect(
          container.read(filmicStudioControllerProvider).selectedRollItemId,
          equals(videoClip.id),
        );

        // Perform a deliberately slow drag left (-110dp over 300ms -> ~0 release velocity) on DarkroomVideoPreview.
        final center =
            tester.getCenter(find.byKey(DarkroomVideoPreview.posterKey));
        final gesture = await tester.startGesture(center);
        for (var i = 0; i < _slowDragSteps; i++) {
          await gesture.moveBy(
            const Offset(_slowVideoDragLeftDx / _slowDragSteps, 0.0),
          );
          await tester.pump(_slowDragStepDelay);
        }
        // Hold stationary before release so release velocity is ~0 px/s!
        await tester.pump(const Duration(milliseconds: 120));
        await gesture.up();
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).selectedRollItemId,
          equals(_frame1Id),
        );

        // Re-select video clip and slow-drag right (+110dp at ~0 release velocity) -> turns to previous item (FRM-0003)!
        ctrl.selectRollItemById(videoClip.id);
        await tester.pumpAndSettle();
        final gestureRight = await tester.startGesture(center);
        for (var i = 0; i < _slowDragSteps; i++) {
          await gestureRight.moveBy(
            const Offset(_slowVideoDragRightDx / _slowDragSteps, 0.0),
          );
          await tester.pump(_slowDragStepDelay);
        }
        await tester.pump(const Duration(milliseconds: 120));
        await gestureRight.up();
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).selectedRollItemId,
          equals(_frame3Id),
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}
