import 'dart:io';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/services/native_share_service.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_export_menu.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';
import 'raw_prune_export_remove_and_explanations_test.dart' hide main;

const int _multiShotCount = 3;

const int _settingsPruneShotCount = 2;

const Duration _realIoSettleDelay = Duration(milliseconds: 60);

Future<void> _pumpAfterRealIo(
  WidgetTester tester,
  ProviderContainer container,
) async {
  final controller = container.read(filmicStudioControllerProvider.notifier);
  await tester.runAsync(() async {
    await controller.waitForPendingCaptureFlushes();
    await Future<void>.delayed(_realIoSettleDelay);
  });
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    NativeShareService.debugForceEnableChannel = false;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(pruneTestShareChannel, null);
  });

  group('S37.3 RAW Pruning & Export Removal End-to-End', () {
    testWidgets(
      '3. Darkroom prune RAW, remove single export, remove export bundle, prune all RAWs, and Settings save RAW toggle + prune roll RAWs work end-to-end',
      (tester) async {
        pruneTestConfigurePhoneViewport(tester);
        pruneTestInstallInMemoryClipboard();

        // Unit-verify DarkroomExportAction.secondaryPhotoActionsFor & secondaryVideoActionsFor directly.
        expect(
          DarkroomExportAction.secondaryPhotoActionsFor(
            hasRawNegative: true,
            hasSavedExport: true,
          ),
          equals(<DarkroomExportAction>[
            DarkroomExportAction.saveCopy,
            DarkroomExportAction.duplicateNewRender,
            DarkroomExportAction.exportRawDng,
            DarkroomExportAction.shareRawDng,
            DarkroomExportAction.removeRender,
            DarkroomExportAction.pruneRawNegative,
            DarkroomExportAction.removeExport,
          ]),
        );
        expect(
          DarkroomExportAction.secondaryPhotoActionsFor(
            hasRawNegative: false,
            hasSavedExport: false,
          ),
          equals(<DarkroomExportAction>[
            DarkroomExportAction.saveCopy,
            DarkroomExportAction.duplicateNewRender,
          ]),
        );
        expect(
          DarkroomExportAction.secondaryPhotoActionsFor(
            hasRawNegative: true,
            hasSavedExport: false,
          ),
          isNot(contains(DarkroomExportAction.removeExport)),
        );
        expect(
          DarkroomExportAction.secondaryVideoActionsFor(hasSavedExport: false),
          isEmpty,
        );
        expect(
          DarkroomExportAction.secondaryVideoActionsFor(hasSavedExport: true),
          equals(<DarkroomExportAction>[DarkroomExportAction.removeExport]),
        );

        final locations = createTestStorageLocations();
        Directory(locations.rollDir).createSync(recursive: true);
        final videoFile = File('${locations.rollDir}/clip_export_test.mp4')
          ..writeAsBytesSync(<int>[0x00, 0x00, 0x00, 0x14, 0x66, 0x74, 0x79]);
        const seedBridge = FilmicBridgeService();
        final seedStockRecipe = seedBridge
            .presetForStock(FilmStockId.chrome64)
            .recipe;
        final seedPosterFrame = seedBridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: 64,
          height: 48,
          recipe: seedStockRecipe,
          stockId: FilmStockId.chrome64,
          iso: 100,
          shutterSpeedS: 0.008,
          focusDistanceM: 2.0,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final seedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: seedBridge,
        );
        final seededVideo = VideoRollItem(
          id: 'VID-EXPORT-01',
          capturedAt: DateTime.utc(2020, 1, 1, 8),
          videoFilePath: videoFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: seedPosterFrame.ungradedBmpBytes,
          width: 1920,
          height: 1080,
          fps: 30,
          duration: const Duration(seconds: 3),
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: StringConstants.settingsLogVideoOffLabel,
          stockId: FilmStockId.chrome64,
          recipeSnapshot: seedStockRecipe,
        );
        await tester.runAsync(
          () => seedStore.persistVideoRoll(<VideoRollItem>[seededVideo]),
        );

        final container = createTestContainer(locations: locations);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Default saveRawDngToLibrary is true -> capturing RAW auto-saves JPEG + DNG to exportsDir.
        expect(
          container.read(filmicStudioControllerProvider).saveRawDngToLibrary,
          isTrue,
        );
        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await tester.runAsync(() async {
          for (var i = 0; i < _multiShotCount; i++) {
            await controller.triggerShutterCapture();
          }
          await controller.waitForPendingCaptureFlushes();
          await Future<void>.delayed(_realIoSettleDelay);
        });

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, hasLength(_multiShotCount));
        expect(state.prunableRawCount, equals(_multiShotCount));
        final firstCapture = state.selectedCapture!;
        expect(firstCapture.summary.hasNegative, isTrue);
        expect(firstCapture.savedDngLibraryUri, isNotNull);
        expect(File(firstCapture.savedDngLibraryUri!).existsSync(), isTrue);
        expect(state.canRemoveSelectedCaptureExport, isTrue);

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await _pumpAfterRealIo(tester, container);

        // Export bundle -> open Overview Info sheet (auto-shows Recipe Link panel when lastExportedBundle != null) -> tap remove_last_exported_bundle_button.
        final exportedBundle = await tester.runAsync(
          () => controller.exportSelectedCaptureBundle(),
        );
        expect(exportedBundle, isNotNull);
        expect(File(exportedBundle!.jpgPath).existsSync(), isTrue);
        await tester.pumpAndSettle();

        final infoSheetBtn = find.byKey(
          const Key('darkroom_toggle_info_button'),
        );
        await tester.ensureVisible(infoSheetBtn);
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();

        expect(
          find.byKey(const Key('last_exported_bundle_label')),
          findsOneWidget,
        );
        final removeBundleBtn = find.byKey(
          const Key('remove_last_exported_bundle_button'),
        );
        await tester.ensureVisible(removeBundleBtn);
        await tester.pumpAndSettle();
        expect(removeBundleBtn, findsOneWidget);
        await tester.tap(removeBundleBtn);
        await _pumpAfterRealIo(tester, container);

        state = container.read(filmicStudioControllerProvider);
        expect(state.lastExportedBundle, isNull);
        expect(File(exportedBundle.jpgPath).existsSync(), isFalse);
        expect(state.canRemoveSelectedCaptureExport, isFalse);

        // Close Overview Info sheet, re-export selected capture so hasSavedExport becomes true again,
        // then remove single export via Darkroom Export menu -> darkroom_export_remove_export_item.
        await tester.ensureVisible(infoSheetBtn);
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();

        final reExportedBundle = await tester.runAsync(
          () => controller.exportSelectedCaptureBundle(),
        );
        expect(reExportedBundle, isNotNull);
        expect(File(reExportedBundle!.jpgPath).existsSync(), isTrue);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .canRemoveSelectedCaptureExport,
          isTrue,
        );

        await tester.ensureVisible(infoSheetBtn);
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();

        final removeExportItem = find.byKey(
          const Key('darkroom_export_remove_export_item'),
        );
        final pruneRawItem = find.byKey(
          const Key('darkroom_export_prune_raw_item'),
        );
        await tester.ensureVisible(removeExportItem);
        await tester.pumpAndSettle();
        expect(pruneRawItem, findsOneWidget);
        expect(removeExportItem, findsOneWidget);

        await tester.tap(removeExportItem);
        await _pumpAfterRealIo(tester, container);

        state = container.read(filmicStudioControllerProvider);
        expect(state.canRemoveSelectedCaptureExport, isFalse);
        expect(File(reExportedBundle.jpgPath).existsSync(), isFalse);
        // Roll photo and its internal 16-bit RAW negative are still intact!
        expect(state.selectedCapture!.id, equals(firstCapture.id));
        expect(state.selectedCapture!.summary.hasNegative, isTrue);

        // Before pruning: EXIF summary stays clean exposure/aperture/lens without redundant RAW prefix.
        expect(
          tester
              .widget<Text>(find.byKey(const Key('darkroom_exif_summary')))
              .data,
          equals('1/125 · ƒ/1.8 · ISO 64 · 24mm'),
        );

        // In Details -> Original File, Remove from Photos is now gone; tap Delete DNG.
        expect(
          find.byKey(const Key('darkroom_export_remove_export_item')),
          findsNothing,
        );
        await tester.ensureVisible(pruneRawItem);
        await tester.pumpAndSettle();
        expect(pruneRawItem, findsOneWidget);

        final firstNegativeFile = File(
          joinStoragePath(
            joinStoragePath(locations.rollDir, firstCapture.id),
            'negative.dng',
          ),
        );
        final firstDevelopedJpgFile = File(
          joinStoragePath(
            joinStoragePath(locations.rollDir, firstCapture.id),
            'developed.jpg',
          ),
        );
        expect(firstNegativeFile.existsSync(), isTrue);
        expect(firstDevelopedJpgFile.existsSync(), isTrue);

        await tester.tap(pruneRawItem);
        await _pumpAfterRealIo(tester, container);
        // Close Details sheet so we verify non-RAW metadata reopen cleanly.
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.selectedCapture!.summary.hasNegative, isFalse);
        expect(state.prunableRawCount, equals(_multiShotCount - 1));
        expect(firstNegativeFile.existsSync(), isFalse);
        expect(firstDevelopedJpgFile.existsSync(), isTrue);

        // Undoable RAW prune banner appears with RawNegativePruneVectorIcon (and no duplicate bottom-bar Undo).
        expect(
          find.byKey(const Key('darkroom_quick_undo_banner')),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('darkroom_quick_undo_banner')),
            matching: find.byType(RawNegativePruneVectorIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('darkroom_undo_action_button')),
          findsNothing,
        );

        // EXIF summary remains clean exposure/aperture/lens, Info inspector shows non_raw_photo_metadata_table,
        // and More menu hides Full Negative after RAW prune.
        expect(
          tester
              .widget<Text>(find.byKey(const Key('darkroom_exif_summary')))
              .data,
          equals('1/125 · ƒ/1.8 · ISO 64 · 24mm'),
        );
        final infoBtn = find.byKey(const Key('darkroom_toggle_info_button'));
        await tester.ensureVisible(infoBtn);
        await tester.tap(infoBtn);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('non_raw_photo_metadata_table')),
          findsOneWidget,
        );
        await tester.tap(infoBtn);
        await tester.pumpAndSettle();

        // Undo RAW prune via banner UNDO -> restores RAW negative, then prune again.
        await tester.tap(find.byKey(const Key('darkroom_quick_undo_button')));
        await _pumpAfterRealIo(tester, container);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .summary
              .hasNegative,
          isTrue,
        );
        expect(firstNegativeFile.existsSync(), isTrue);
        await tester.ensureVisible(infoSheetBtn);
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();
        final rePruneItem = find.byKey(
          const Key('darkroom_export_prune_raw_item'),
        );
        await tester.ensureVisible(rePruneItem);
        await tester.pumpAndSettle();
        await tester.tap(rePruneItem);
        await _pumpAfterRealIo(tester, container);
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .summary
              .hasNegative,
          isFalse,
        );

        // Prune remaining roll RAW negatives via Camera Settings -> Storage (global storage cleanup).
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();
        final initialSettingsPruneBtn = find.byKey(
          const Key('settings_prune_all_raws_button'),
        );
        await tester.ensureVisible(initialSettingsPruneBtn);
        await tester.pumpAndSettle();
        await tester.tap(initialSettingsPruneBtn);
        await _pumpAfterRealIo(tester, container);

        state = container.read(filmicStudioControllerProvider);
        expect(state.prunableRawCount, equals(0));
        expect(state.capturedRoll, hasLength(_multiShotCount));
        for (final frame in state.capturedRoll) {
          expect(frame.summary.hasNegative, isFalse);
        }

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        // Video clip Remove from Photos via Darkroom Details -> Original File.
        controller.selectVideoClip('VID-EXPORT-01');
        await tester.pumpAndSettle();

        final savedVideoPath = await tester.runAsync(
          controller.exportSelectedVideoClip,
        );
        expect(savedVideoPath, isNotNull);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .canRemoveSelectedVideoExport,
          isTrue,
        );

        await tester.ensureVisible(infoSheetBtn);
        await tester.tap(infoSheetBtn);
        await tester.pumpAndSettle();
        final removeVideoExportItem = find.byKey(
          const Key('darkroom_export_remove_export_item'),
        );
        await tester.ensureVisible(removeVideoExportItem);
        await tester.pumpAndSettle();
        expect(removeVideoExportItem, findsOneWidget);
        await tester.tap(removeVideoExportItem);
        await _pumpAfterRealIo(tester, container);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .canRemoveSelectedVideoExport,
          isFalse,
        );
        expect(videoFile.existsSync(), isTrue);

        // Switch to Camera Settings (DiagnosticsWorkspace): toggle Save RAW to Library Off/On
        // and prune new RAW captures via settings_prune_all_raws_button.
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();
        expect(find.byType(DiagnosticsWorkspace), findsOneWidget);

        final saveRawOnPill = find.byKey(
          const Key('settings_save_raw_dng_to_library_on'),
        );
        final saveRawOffPill = find.byKey(
          const Key('settings_save_raw_dng_to_library_off'),
        );
        expect(saveRawOnPill, findsOneWidget);
        expect(saveRawOffPill, findsOneWidget);
        expect(
          find.byKey(const Key('settings_prune_all_raws_button')),
          findsNothing,
        );

        await tester.ensureVisible(saveRawOffPill);
        await tester.tap(saveRawOffPill);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).saveRawDngToLibrary,
          isFalse,
        );

        // Capture 2 RAW shots while saveRawDngToLibrary is false: internal roll keeps RAW negatives
        // (prunableRawCount == 2), while OS library auto-save omits .dng!
        await tester.runAsync(() async {
          for (var i = 0; i < _settingsPruneShotCount; i++) {
            await controller.triggerShutterCapture();
          }
          await controller.waitForPendingCaptureFlushes();
          await Future<void>.delayed(_realIoSettleDelay);
        });
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(state.prunableRawCount, equals(_settingsPruneShotCount));
        expect(state.capturedRoll.first.summary.hasNegative, isTrue);
        expect(state.capturedRoll.first.savedDngLibraryUri, isNull);
        expect(state.capturedRoll.first.savedJpegLibraryUri, isNotNull);

        expect(
          find.text(StringConstants.settingsStorageSection),
          findsOneWidget,
        );
        final settingsPruneBtn = find.byKey(
          const Key('settings_prune_all_raws_button'),
        );
        expect(settingsPruneBtn, findsOneWidget);
        expect(
          find.textContaining(
            '${StringConstants.settingsPruneRawsShortLabel} ($_settingsPruneShotCount · ',
          ),
          findsOneWidget,
        );

        await tester.ensureVisible(settingsPruneBtn);
        await tester.tap(settingsPruneBtn);
        await _pumpAfterRealIo(tester, container);

        state = container.read(filmicStudioControllerProvider);
        expect(state.prunableRawCount, equals(0));
        expect(
          find.byKey(const Key('settings_prune_all_raws_button')),
          findsNothing,
        );

        // Re-enable Save RAW to Library.
        await tester.ensureVisible(saveRawOnPill);
        await tester.tap(saveRawOnPill);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).saveRawDngToLibrary,
          isTrue,
        );
      },
    );
  });
}
