import 'dart:io';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/utils/fmc_media_naming.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewportSize = Size(430.0, 932.0);
const double _unitPixelRatio = 1.0;
const double _customGrainAmount = 0.50;
const double _dialTolerance = 0.005;
const String _testVideoClipId = 'VID-0001';
const int _testPosterWidth = 64;
const int _testPosterHeight = 48;
const int _testPosterIso = 100;
const double _testPosterShutterSpeedS = 0.008;
const double _testPosterFocusDistanceM = 2.0;
const int _testVideoWidth = 1920;
const int _testVideoHeight = 1080;
const int _testVideoFps = 30;
const int _testVideoDurationSeconds = 4;
const int _testUtcYear = 2026;
const int _testUtcMonth = 11;
const int _testUtcDay = 11;
const int _testUtcHour = 6;

Future<ProviderContainer> _pumpDarkroomWithCaptures(
  WidgetTester tester, {
  required int captureCount,
}) async {
  tester.view.physicalSize = _phoneViewportSize;
  tester.view.devicePixelRatio = _unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final container = createTestContainer();
  await selectCalibrationBench(container);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  for (var i = 0; i < captureCount; i++) {
    await controller.triggerShutterCapture();
  }
  controller.selectWorkspace(WorkspaceTab.darkroom);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pumpAndSettle();
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S36.2 Darkroom Trash Bin, Quick Undo Banner & Shortcuts', () {
    testWidgets(
      '1. Tapping darkroom_trash_selected_button moves photo to Trash, shows Quick Undo banner, and advances selection',
      (tester) async {
        final container = await _pumpDarkroomWithCaptures(
          tester,
          captureCount: 2,
        );

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.length, equals(2));
        final firstSelectedId = state.selectedCapture!.id;
        final remainingId = state.capturedRoll
            .firstWhere((r) => r.id != firstSelectedId)
            .id;

        expect(
          find.byKey(const Key('darkroom_quick_undo_banner')),
          findsNothing,
        );
        final trashBtn = find.byKey(
          const Key('darkroom_trash_selected_button'),
        );
        expect(trashBtn, findsOneWidget);

        await tester.ensureVisible(trashBtn);
        await tester.tap(trashBtn);
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.length, equals(1));
        expect(state.trashedRoll.length, equals(1));
        expect(state.trashedRoll.single.id, equals(firstSelectedId));
        expect(state.selectedCapture?.id, equals(remainingId));

        // Viewer selection title advances to remaining photo (clean display ID) and banner shows.
        expect(
          tester
              .widget<Text>(find.byKey(const Key('darkroom_selection_title')))
              .data,
          equals(FmcMediaNaming.formatDisplayId(remainingId)),
        );
        expect(
          find.byKey(const Key('darkroom_quick_undo_banner')),
          findsOneWidget,
        );
        expect(
          find.textContaining('Moved $firstSelectedId to Trash'),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '2. Quick Undo restores trashed photo via banner UNDO, top-bar Undo button after banner dismiss, and Ctrl+Z',
      (tester) async {
        final container = await _pumpDarkroomWithCaptures(
          tester,
          captureCount: 2,
        );

        final trashedId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;

        // Soft-delete via 1-tap Trash pill -> undo via floating banner UNDO button.
        final trashBtn = find.byKey(
          const Key('darkroom_trash_selected_button'),
        );
        await tester.ensureVisible(trashBtn);
        await tester.tap(trashBtn);
        await tester.pumpAndSettle();

        expect(
          find.byKey(const Key('darkroom_quick_undo_button')),
          findsOneWidget,
        );
        await tester.tap(find.byKey(const Key('darkroom_quick_undo_button')));
        await tester.pumpAndSettle();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.length, equals(2));
        expect(state.trashedRoll, isEmpty);
        expect(state.selectedCapture?.id, equals(trashedId));
        expect(
          find.byKey(const Key('darkroom_quick_undo_banner')),
          findsNothing,
        );

        // Soft-delete again -> dismiss floating banner -> undo via top-bar darkroom_undo_action_button.
        await tester.ensureVisible(trashBtn);
        await tester.tap(trashBtn);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('darkroom_quick_undo_dismiss_button')),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(const Key('darkroom_quick_undo_dismiss_button')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('darkroom_quick_undo_banner')),
          findsNothing,
        );

        final barUndoBtn = find.byKey(const Key('darkroom_undo_action_button'));
        expect(barUndoBtn, findsOneWidget);
        await tester.ensureVisible(barUndoBtn);
        await tester.tap(barUndoBtn);
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.length, equals(2));
        expect(state.trashedRoll, isEmpty);
        expect(state.selectedCapture?.id, equals(trashedId));

        // Soft-delete again -> undo via Ctrl+Z keyboard shortcut.
        await tester.ensureVisible(trashBtn);
        await tester.tap(trashBtn);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).trashedRoll.length,
          equals(1),
        );

        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.length, equals(2));
        expect(state.trashedRoll, isEmpty);
        expect(state.selectedCapture?.id, equals(trashedId));
      },
    );

    testWidgets(
      '3. Trashing the only photo shows DarkroomEmptyRollState with Open Trash button, Quick Undo banner, and Trash Bin drawer controls',
      (tester) async {
        final container = await _pumpDarkroomWithCaptures(
          tester,
          captureCount: 1,
        );

        final onlyId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;

        final trashBtn = find.byKey(
          const Key('darkroom_trash_selected_button'),
        );
        await tester.ensureVisible(trashBtn);
        await tester.tap(trashBtn);
        await tester.pumpAndSettle();

        expect(find.byType(DarkroomEmptyRollState), findsOneWidget);
        expect(
          find.byKey(const Key('darkroom_open_trash_button')),
          findsOneWidget,
        );
        expect(find.text('Recently Deleted (1)'), findsOneWidget);
        expect(
          find.byKey(const Key('darkroom_quick_undo_banner')),
          findsOneWidget,
        );

        // Open Recently Deleted via empty-roll button.
        await tester.tap(find.byKey(const Key('darkroom_open_trash_button')));
        await tester.pumpAndSettle();

        expect(find.byKey(const Key('darkroom_trash_sheet')), findsOneWidget);
        expect(find.text('Recently Deleted (1)'), findsWidgets);
        expect(find.byKey(Key('trash_item_card_$onlyId')), findsOneWidget);
        expect(find.byKey(Key('trash_restore_item_$onlyId')), findsOneWidget);
        expect(
          find.byKey(Key('trash_delete_permanently_item_$onlyId')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('trash_restore_all_button')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('trash_empty_all_button')), findsOneWidget);

        // Close and reopen via DarkroomMoreMenu -> darkroom_toggle_trash_button.
        await tester.tap(find.byKey(const Key('trash_close_sheet_button')));
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('darkroom_trash_sheet')), findsNothing);

        final moreBtn = find.byKey(const Key('darkroom_more_button'));
        await tester.ensureVisible(moreBtn);
        await tester.tap(moreBtn);
        await tester.pumpAndSettle();
        expect(find.text('Recently Deleted (1)'), findsWidgets);
        await tester.tap(find.byKey(const Key('darkroom_toggle_trash_button')));
        await tester.pumpAndSettle();

        expect(find.byKey(const Key('darkroom_trash_sheet')), findsOneWidget);
      },
    );

    testWidgets(
      '4. Restoring, Restore All, Delete Forever, and Empty Trash update active contact sheet and trashedRoll',
      (tester) async {
        final container = await _pumpDarkroomWithCaptures(
          tester,
          captureCount: 2,
        );

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final ids = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .map((r) => r.id)
            .toList(growable: false);
        final idA = ids[0];
        final idB = ids[1];

        await controller.trashPhotoById(idA);
        await controller.trashPhotoById(idB);
        await tester.pumpAndSettle();

        // Open Trash Bin drawer.
        await tester.tap(find.byKey(const Key('darkroom_open_trash_button')));
        await tester.pumpAndSettle();
        expect(find.text('Recently Deleted (2)'), findsWidgets);

        // Restore single item (idA) -> returns to active contact sheet.
        await tester.tap(find.byKey(Key('trash_restore_item_$idA')));
        await tester.pumpAndSettle();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.map((r) => r.id), contains(idA));
        expect(state.trashedRoll.map((r) => r.id), equals(<String>[idB]));
        expect(find.byKey(Key('contact_sheet_item_$idA')), findsOneWidget);

        // Permanently delete idB -> removed from trashedRoll, Trash is empty.
        await tester.tap(find.byKey(Key('trash_delete_permanently_item_$idB')));
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.trashedRoll, isEmpty);
        expect(
          find.text(StringConstants.darkroomTrashEmptyStateMessage),
          findsOneWidget,
        );

        // Move idA to Trash, test Restore All, then move again and test Empty Trash.
        await controller.trashPhotoById(idA);
        await tester.pumpAndSettle();
        expect(find.text('Recently Deleted (1)'), findsWidgets);

        await tester.tap(find.byKey(const Key('trash_restore_all_button')));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(1),
        );
        expect(
          container.read(filmicStudioControllerProvider).trashedRoll,
          isEmpty,
        );

        await controller.trashPhotoById(idA);
        await tester.pumpAndSettle();

        // Empty Trash confirmation guard: canceling keeps trashed items safe.
        await tester.tap(find.byKey(const Key('trash_empty_all_button')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicDarkroomKeys.trashEmptyConfirmButton),
          findsOneWidget,
        );
        await tester.tap(find.byKey(FilmicDarkroomKeys.trashEmptyCancelButton));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).trashedRoll,
          hasLength(1),
        );

        // Confirming Empty Trash permanently clears the Trash Bin.
        await tester.tap(find.byKey(const Key('trash_empty_all_button')));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.trashEmptyConfirmButton),
        );
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.trashedRoll, isEmpty);
        expect(state.capturedRoll, isEmpty);
        expect(
          find.text(StringConstants.darkroomTrashEmptyStateMessage),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '5. Keyboard Delete / Backspace moves selected item to Trash in Darkroom while resetting active manual dial in Viewfinder',
      (tester) async {
        final container = await _pumpDarkroomWithCaptures(
          tester,
          captureCount: 2,
        );

        final firstId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;

        // Pressing Delete in Darkroom soft-deletes firstId.
        await tester.sendKeyEvent(LogicalKeyboardKey.delete);
        await tester.pumpAndSettle();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll.length, equals(1));
        expect(state.trashedRoll.map((r) => r.id), contains(firstId));

        // Pressing Backspace in Darkroom soft-deletes the remaining photo.
        final secondId = state.selectedCapture!.id;
        await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, isEmpty);
        expect(state.trashedRoll.map((r) => r.id), contains(secondId));

        // Switch to Viewfinder: Delete resets the active manual dial instead of trashing.
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.restoreAllTrashedItems();
        controller
          ..selectWorkspace(WorkspaceTab.viewfinder)
          ..selectManualDial(ManualDialParameter.grainAmount)
          ..setGrainAmount(_customGrainAmount);
        await tester.pumpAndSettle();

        final stockDefaultGrain = container
            .read(filmicStudioControllerProvider)
            .activeStockPreset
            .recipe
            .grainAmount;
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .grainAmount,
          closeTo(_customGrainAmount, _dialTolerance),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.delete);
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(
          state.activeRecipe.grainAmount,
          closeTo(stockDefaultGrain, _dialTolerance),
        );
        expect(state.capturedRoll.length, equals(2));

        // Verify F1 shortcuts overlay documents Quick Undo & Darkroom Trash shortcuts.
        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        expect(
          find.text(StringConstants.shortcutsQuickUndoLabel),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.shortcutsDarkroomTrashLabel),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '6. Video clip in Darkroom supports 1-tap Trash, Quick Undo, Trash Bin video badge inspection, Restore, and Delete Forever',
      (tester) async {
        tester.view.physicalSize = _phoneViewportSize;
        tester.view.devicePixelRatio = _unitPixelRatio;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final locations = createTestStorageLocations();
        Directory(locations.rollDir).createSync(recursive: true);
        final videoFile = File('${locations.rollDir}/clip_1080p.mp4')
          ..writeAsBytesSync(<int>[0x00, 0x00, 0x00, 0x14, 0x66, 0x74, 0x79]);
        const bridge = FilmicBridgeService();
        final stockRecipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
        final posterFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: _testPosterWidth,
          height: _testPosterHeight,
          recipe: stockRecipe,
          stockId: FilmStockId.chrome64,
          iso: _testPosterIso,
          shutterSpeedS: _testPosterShutterSpeedS,
          focusDistanceM: _testPosterFocusDistanceM,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final store = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final seededClip = VideoRollItem(
          id: _testVideoClipId,
          capturedAt: DateTime.utc(
            _testUtcYear,
            _testUtcMonth,
            _testUtcDay,
            _testUtcHour,
          ),
          videoFilePath: videoFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: posterFrame.ungradedBmpBytes,
          width: _testVideoWidth,
          height: _testVideoHeight,
          fps: _testVideoFps,
          duration: const Duration(seconds: _testVideoDurationSeconds),
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: StringConstants.settingsLogVideoOffLabel,
          stockId: FilmStockId.chrome64,
          recipeSnapshot: stockRecipe,
        );
        await store.persistVideoRoll(<VideoRollItem>[seededClip]);

        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectVideoClip(_testVideoClipId);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).selectedVideoClipId,
          equals(_testVideoClipId),
        );
        final trashBtn = find.byKey(
          const Key('darkroom_trash_selected_button'),
        );
        expect(trashBtn, findsOneWidget);

        // 1-tap Trash moves video clip to trashedVideoClips and shows Quick Undo banner.
        await tester.ensureVisible(trashBtn);
        await tester.tap(trashBtn);
        await tester.pumpAndSettle();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedVideoClips, isEmpty);
        expect(
          state.trashedVideoClips.map((c) => c.id),
          equals(<String>[_testVideoClipId]),
        );
        expect(
          find.textContaining('Moved $_testVideoClipId to Trash'),
          findsOneWidget,
        );

        // Quick Undo restores video clip as active selection.
        await tester.tap(find.byKey(const Key('darkroom_quick_undo_button')));
        await tester.pumpAndSettle();
        state = container.read(filmicStudioControllerProvider);
        expect(state.trashedVideoClips, isEmpty);
        expect(state.selectedVideoClipId, equals(_testVideoClipId));

        // Trash via Delete shortcut, open Trash Bin, inspect video badge, Restore, then Delete Forever.
        await tester.sendKeyEvent(LogicalKeyboardKey.delete);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('darkroom_open_trash_button')));
        await tester.pumpAndSettle();

        final videoTrashCard = find.byKey(
          const Key('trash_item_card_$_testVideoClipId'),
        );
        expect(videoTrashCard, findsOneWidget);
        expect(
          find.descendant(
            of: videoTrashCard,
            matching: find.byType(VideoTransportVectorIcon),
          ),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(const Key('trash_restore_item_$_testVideoClipId')),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).capturedVideoClips,
          hasLength(1),
        );

        await controller.trashVideoClipById(_testVideoClipId);
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(
            const Key('trash_delete_permanently_item_$_testVideoClipId'),
          ),
        );
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.trashedVideoClips, isEmpty);
        expect(state.capturedVideoClips, isEmpty);
        expect(videoFile.existsSync(), isFalse);
      },
    );
  });
}
