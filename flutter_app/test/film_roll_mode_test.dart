import 'dart:convert';
import 'dart:io';

import 'package:filmic_flutter/src/app.dart';
import 'package:filmic_flutter/src/core/models/camera_enums.dart';
import 'package:filmic_flutter/src/core/models/camera_state.dart';
import 'package:filmic_flutter/src/rust/presets.dart';
import 'package:filmic_flutter/src/services/filmic_bridge_service.dart';
import 'package:filmic_flutter/src/services/storage_locations.dart';
import 'package:filmic_flutter/src/services/storage_locations_io.dart';
import 'package:filmic_flutter/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory tempRoot;
  late StorageLocations testLocations;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    tempRoot = Directory.systemTemp.createTempSync('filmic_roll_mode_test_');
    testLocations = createStorageLocationsUnder(
      supportDir: '${tempRoot.path}/support',
      documentsDir: '${tempRoot.path}/documents',
    );
  });

  tearDown(() {
    if (tempRoot.existsSync()) {
      tempRoot.deleteSync(recursive: true);
    }
  });

  testWidgets(
    'S10: loading a 24-exposure roll locks stock, counts down remainingExposures on capture, and survives restart via CaptureRollStore',
    (WidgetTester tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final container = ProviderContainer(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(testLocations),
        ],
      );
      addTearDown(container.dispose);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      controller.selectFilmStock(FilmStockId.cinestill800T);
      await tester.pump();

      await controller.loadFilmRoll(
        capacity: FilmRollCapacity.exp24,
        expiry: FilmExpiryLevel.expired5y,
        authenticLeader: true,
        batchSeed: 42,
      );
      await tester.pump();

      var state = container.read(filmicStudioControllerProvider);
      expect(state.filmRollSession.phase, FilmRollPhase.active);
      expect(state.filmRollSession.rollNumber, 1);
      expect(state.filmRollSession.lockedStockId, FilmStockId.cinestill800T);
      expect(state.filmRollSession.remainingExposures, 24);
      expect(state.filmRollSession.isStockLocked, isTrue);

      // Stock is locked while roll is active: selectFilmStock is a no-op.
      controller.selectFilmStock(FilmStockId.kodachrome64);
      state = container.read(filmicStudioControllerProvider);
      expect(state.activeStockId, FilmStockId.cinestill800T);

      // Viewfinder exposure drum displays REM 24.
      expect(find.byKey(const Key('roll_remaining_counter_drum')), findsOneWidget);
      expect(find.text('REM 24'), findsOneWidget);

      // Take 2 exposures and verify countdown to REM 22.
      controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
      await controller.triggerShutterCapture();
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).filmRollSession.remainingExposures,
        23,
      );
      expect(find.text('REM 23'), findsOneWidget);

      await controller.triggerShutterCapture();
      await tester.pump();
      state = container.read(filmicStudioControllerProvider);
      expect(state.filmRollSession.remainingExposures, 22);
      expect(state.filmRollSession.exposuresTaken, 2);

      // Simulate app restart with a fresh ProviderContainer reading from the same storage.
      final restartContainer = ProviderContainer(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(testLocations),
        ],
      );
      addTearDown(restartContainer.dispose);

      // Trigger build and wait for async disk restore to complete.
      restartContainer.read(filmicStudioControllerProvider);
      await tester.pump(const Duration(milliseconds: 100));

      final restoredState = restartContainer.read(filmicStudioControllerProvider);
      expect(restoredState.filmRollSession.phase, FilmRollPhase.active);
      expect(restoredState.filmRollSession.rollNumber, 1);
      expect(restoredState.filmRollSession.lockedStockId, FilmStockId.cinestill800T);
      expect(restoredState.filmRollSession.exposuresTaken, 2);
      expect(restoredState.filmRollSession.remainingExposures, 22);
      expect(restoredState.activeStockId, FilmStockId.cinestill800T);
      expect(restoredState.capturedRoll.length, 2);
      expect(restoredState.capturedRoll.first.dxFrameLabel, '▷ 2A');
      expect(restoredState.capturedRoll.last.dxFrameLabel, '▷ 1A');
    },
  );

  testWidgets(
    'S10: No peeking hides previews while saving files, rewinding after 24 frames transitions to rewoundUndeveloped, and developRewoundRoll reveals previews with Push +1',
    (WidgetTester tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final container = ProviderContainer(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(testLocations),
        ],
      );
      addTearDown(container.dispose);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
      await controller.loadFilmRoll(
        capacity: FilmRollCapacity.exp24,
        expiry: FilmExpiryLevel.expired15y,
        noPeeking: true,
        batchSeed: 777,
      );
      await tester.pump();

      // Shoot all 24 frames on the roll.
      for (var i = 0; i < 24; i++) {
        await controller.triggerShutterCapture();
      }
      await tester.pump();

      var state = container.read(filmicStudioControllerProvider);
      expect(state.filmRollSession.remainingExposures, 0);
      expect(state.filmRollSession.phase, FilmRollPhase.readyToRewind);
      expect(state.canReleaseShutter, isFalse);
      expect(state.filmRollSession.arePreviewsHidden, isTrue);

      // Files are saved immediately on disk despite No Peeking hiding previews.
      final firstFrame = state.capturedRoll.last;
      final savedJpegBeforeDevelop = await controller.loadDevelopedJpeg(firstFrame.id);
      expect(savedJpegBeforeDevelop, isNotEmpty);

      // Rewind button is rendered on the viewfinder deck when readyToRewind.
      expect(find.byKey(const Key('rewind_film_roll_button')), findsOneWidget);

      // Switch to Darkroom: preview is hidden behind no_peeking_hidden_preview_card.
      controller.selectWorkspace(WorkspaceTab.darkroom);
      await tester.pump();
      expect(
        find.byKey(const Key('no_peeking_hidden_preview_card')),
        findsOneWidget,
      );
      expect(
        find.text('NO PEEKING — REWIND & DEVELOP ROLL'),
        findsOneWidget,
      );

      // Rewind the roll -> transitions to rewoundUndeveloped (previews stay hidden until developed).
      await controller.rewindFilmRoll();
      await tester.pump();
      state = container.read(filmicStudioControllerProvider);
      expect(state.filmRollSession.phase, FilmRollPhase.rewoundUndeveloped);
      expect(state.filmRollSession.arePreviewsHidden, isTrue);
      expect(
        find.byKey(const Key('no_peeking_hidden_preview_card')),
        findsOneWidget,
      );

      // Develop the rewound roll with Push +1 -> reveals previews and applies Push +1 recipe shift.
      final boxExposureComp = firstFrame.recipeSnapshot.exposureCompensation;
      await controller.developRewoundRoll(pushPull: FilmPushPullStop.push1);
      await tester.pump();

      state = container.read(filmicStudioControllerProvider);
      expect(state.filmRollSession.phase, FilmRollPhase.developed);
      expect(state.filmRollSession.character.pushPull, FilmPushPullStop.push1);
      expect(state.filmRollSession.arePreviewsHidden, isFalse);
      expect(
        find.byKey(const Key('no_peeking_hidden_preview_card')),
        findsNothing,
      );

      final redevelopedFirst = state.capturedRoll.last;
      expect(
        redevelopedFirst.recipeSnapshot.exposureCompensation,
        greaterThan(boxExposureComp),
      );
    },
  );

  testWidgets(
    'S10: contact sheet renders DX edge print, exported JPEGs are clean unless printWithBorders is enabled, and toggleCaptureRollCharacterFresh preserves RAW negative',
    (WidgetTester tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final container = ProviderContainer(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(testLocations),
        ],
      );
      addTearDown(container.dispose);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      controller.selectFilmStock(FilmStockId.kodachrome64);
      controller.selectCaptureMode(CaptureMode.singleRawDng);

      await controller.loadFilmRoll(
        capacity: FilmRollCapacity.exp24,
        expiry: FilmExpiryLevel.expired30y,
        authenticLeader: true,
        batchSeed: 999,
      );
      await controller.triggerShutterCapture();
      await tester.pump();

      controller.selectWorkspace(WorkspaceTab.darkroom);
      await tester.pump();

      final state = container.read(filmicStudioControllerProvider);
      final frame = state.capturedRoll.first;
      expect(frame.dxFrameLabel, '▷ 1A');
      expect(frame.rollNumber, 1);

      // Contact sheet renders DX frame number, stock name, and roll number.
      expect(find.byKey(const Key('film_roll_contact_sheet')), findsOneWidget);
      expect(
        find.textContaining('▷ 1A · ${frame.stockPreset.name} · ROLL #1'),
        findsOneWidget,
      );

      // Exported JPEG is clean by default (printWithBorders == false).
      final cleanJpegFromRoll = await controller.loadDevelopedJpeg(frame.id);
      final cleanBundle = await controller.exportSelectedCaptureBundle();
      expect(cleanBundle, isNotNull);
      final exportedCleanBytes = File(cleanBundle!.jpgPath).readAsBytesSync();
      expect(exportedCleanBytes, equals(cleanJpegFromRoll));
      expect(
        utf8.decode(exportedCleanBytes, allowMalformed: true),
        isNot(contains('FILMIC-BORDER:')),
      );

      // Enable printWithBorders and re-export: exported JPEG includes border metadata.
      await controller.setPrintWithBorders(true);
      final borderedBundle = await tester.runAsync(
        () => controller.exportSelectedCaptureBundle(),
      );
      expect(borderedBundle, isNotNull);
      final exportedBorderedBytes =
          File(borderedBundle!.jpgPath).readAsBytesSync();
      expect(exportedBorderedBytes.isNotEmpty, isTrue);
      expect(exportedBorderedBytes, isNot(equals(exportedCleanBytes)));
      expect(
        utf8.decode(exportedBorderedBytes, allowMalformed: true),
        contains('FILMIC-BORDER:${frame.stockPreset.name}|ROLL #1|▷ 1A'),
      );

      // Toggle "Develop Fresh" on the frame: re-develops without roll character
      // while keeping the archived 16-bit DNG negative bit-identical.
      final originalNegativeBytes = await controller.loadNegative(frame.id);
      expect(originalNegativeBytes, isNotNull);
      expect(originalNegativeBytes, isNotEmpty);
      final agedGrain = frame.recipeSnapshot.grainAmount;
      final agedLeak = frame.recipeSnapshot.lightLeakIntensity;

      await controller.toggleCaptureRollCharacterFresh(frame.id);
      await tester.pump();

      final freshFrame =
          container.read(filmicStudioControllerProvider).capturedRoll.first;
      expect(freshFrame.rollCharacterBypassed, isTrue);
      expect(freshFrame.recipeSnapshot.grainAmount, lessThan(agedGrain));
      expect(freshFrame.recipeSnapshot.lightLeakIntensity, lessThan(agedLeak));

      final negativeAfterFresh = await controller.loadNegative(frame.id);
      expect(negativeAfterFresh, equals(originalNegativeBytes));
    },
  );
}
