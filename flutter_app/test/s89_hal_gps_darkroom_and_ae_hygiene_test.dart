import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/features/darkroom/darkroom_film_sim_quick_editor.dart';
import 'package:filmic/src/features/darkroom/darkroom_zoom_hud_pill.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/film_lab/film_lab_history_icons.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/rust/api/capture/metadata_edit.dart'
    show PhotoMetadataRestampRequest;
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:filmic/src/services/capture_roll_payload_io.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/filmic_web_worker_session_state.dart';
import 'package:filmic/src/services/native_rust_offload.dart';
import 'package:filmic/src/services/native_share_service.dart';
import 'package:filmic/src/services/photo_import_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _preservedZeroShutterS = 0.0;
const int _preservedZeroIso = 0;
const double _previewShutterS = 1.0 / 60.0;
const int _previewIso = 800;
const int _liveAeInitialIso = 200;
const int _liveAeUpdatedIso = 1600;
const double _liveAeInitialShutterS = 1.0 / 250.0;
const double _liveAeUpdatedShutterS = 1.0 / 30.0;
const double _zoomScaleLow = 1.5;
const double _zoomScaleSubTen = 9.9;
const double _zoomScaleTen = 10.0;
const Key _zoomHudTestKey = Key('zoom_hud_pill_test');
const Duration _workerTestTimeout = Duration(seconds: 45);
const String _savedStackName = 'Darkroom Warm Mist';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  test(
    'restamp requests pass shutterSpeedS 0.0 and iso 0 when existing encoded bytes are present',
    () async {
      final locations = createTestStorageLocations();
      final container = createTestContainer(locations: locations);
      addTearDown(container.dispose);
      await selectCalibrationBench(container);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      ctrl
        ..setShutterSpeed(_previewShutterS)
        ..setIso(_previewIso);
      await ctrl.triggerShutterCapture();
      await ctrl.waitForPendingCaptureFlushes();

      final record = container
          .read(filmicStudioControllerProvider)
          .selectedCapture!
          .copyWith(shutterSpeedS: _previewShutterS);
      final indexFile = File(
        '${locations.rollDir}/${StorageConstants.rollIndexFileName}',
      );
      final rawIndex = jsonDecode(indexFile.readAsStringSync());
      final rawEntries = rollIndexFrames(rawIndex);
      final entry = RollIndexEntry.fromJson(rawEntries.first);
      final sampleBytes = Uint8List.fromList(const <int>[
        0xFF,
        0xD8,
        0xFF,
        0xD9,
      ]);

      final withExisting = CaptureRollMetadataIoX.buildRestampRequest(
        record,
        entry,
        existingEncodedBytes: sampleBytes,
      );
      expect(withExisting.shutterSpeedS, equals(_preservedZeroShutterS));
      expect(withExisting.iso, equals(_preservedZeroIso));

      final withoutExisting = CaptureRollMetadataIoX.buildRestampRequest(
        record,
        entry,
      );
      expect(withoutExisting.shutterSpeedS, equals(_previewShutterS));
      expect(withoutExisting.iso, equals(record.recipeSnapshot.iso));

      final archiveWithExisting =
          FilmicStudioControllerArchiveRedevelopAndShutterX.buildRestampRequestForRecord(
            record: record,
            targetRecipe: record.recipeSnapshot,
            encodedBytes: sampleBytes,
            existingEncodedBytes: sampleBytes,
          );
      expect(archiveWithExisting.shutterSpeedS, equals(_preservedZeroShutterS));
      expect(archiveWithExisting.iso, equals(_preservedZeroIso));

      final archiveWithoutExisting =
          FilmicStudioControllerArchiveRedevelopAndShutterX.buildRestampRequestForRecord(
            record: record,
            targetRecipe: record.recipeSnapshot,
            encodedBytes: sampleBytes,
          );
      expect(archiveWithoutExisting.shutterSpeedS, equals(_previewShutterS));
      expect(archiveWithoutExisting.iso, equals(record.recipeSnapshot.iso));

      // Verify end-to-end Darkroom caption edit preserves pre-existing shot EXIF
      // ExposureTime (1/500s) and ISOSpeedRatings (100) rather than overwriting
      // with record.shutterSpeedS (1/60s) and recipe.iso (800).
      const trueShotShutterS = 1.0 / 500.0;
      const trueShotIso = 100;
      final developedPath =
          '${locations.rollDir}/${record.id}/${StorageConstants.rollDevelopedFileName}';
      final developedFile = File(developedPath);
      final seededBytes = const FilmicBridgeService()
          .reStampEncodedPhotoMetadata(
            encodedBytes: developedFile.readAsBytesSync(),
            request: PhotoMetadataRestampRequest(
              make: 'Google',
              model: 'Pixel Fold',
              lensModel: '24mm',
              shutterSpeedS: trueShotShutterS,
              iso: trueShotIso,
              focalLengthMm: 6.8,
              focalLength35MmEquiv: 24,
              apertureFNumber: 1.7,
              recipe: record.recipeSnapshot,
              stockId: record.stockPreset.id,
            ),
          );
      developedFile.writeAsBytesSync(seededBytes);
      expect(
        await ctrl.updateSelectedRollItemCaption('Shot EXIF Preserved'),
        isTrue,
      );
      final afterCaptionExif = FmcExifParser.parse(
        developedFile.readAsBytesSync(),
      );
      expect(afterCaptionExif.iso, equals(trueShotIso));
      expect(afterCaptionExif.shutterSpeedS, closeTo(trueShotShutterS, 1e-4));
    },
  );

  test(
    'async resolveDarkroomDisplayPreviewBytes bumps framedPreviewRevision and invalidates selectDarkroomSlice',
    () async {
      debugForceNativeRustOffloadIsolateForTesting = true;
      addTearDown(() {
        debugForceNativeRustOffloadIsolateForTesting = null;
      });
      const bridge = FilmicBridgeService();
      final worker = FilmicCaptureWorker(
        bridge: bridge,
        forceBackgroundIsolate: true,
      );
      await worker.warmUp();
      final locations = createTestStorageLocations();
      final container = ProviderContainer(
        overrides: <Override>[
          storageOverride(locations),
          filmicCaptureWorkerProvider.overrideWithValue(worker),
        ],
      );
      addTearDown(container.dispose);

      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      await ctrl.triggerShutterCapture();
      ctrl.selectWorkspace(WorkspaceTab.darkroom);
      ctrl.setPhotoFramePreset(PhotoFramePreset.galleryWhite);

      final beforeState = container.read(filmicStudioControllerProvider);
      final beforeSlice = FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(
        beforeState,
      );
      final captured = beforeState.selectedCapture!;
      final initialRev = beforeState.framedPreviewRevision;

      final immediate = ctrl.resolveDarkroomDisplayPreviewBytes(captured);
      expect(immediate, same(captured.summary.previewBmpBytes));

      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (container
                  .read(filmicStudioControllerProvider)
                  .framedPreviewRevision ==
              initialRev &&
          DateTime.now().isBefore(deadline)) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }

      final afterState = container.read(filmicStudioControllerProvider);
      expect(afterState.framedPreviewRevision, equals(initialRev + 1));
      final afterSlice = FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(
        afterState,
      );
      expect(afterSlice, isNot(equals(beforeSlice)));
      final cachedFramed = ctrl.resolveDarkroomDisplayPreviewBytes(
        afterState.selectedCapture!,
      );
      expect(
        identical(cachedFramed, captured.summary.previewBmpBytes),
        isFalse,
      );

      // Switching frame preset clears old cache and bumps revision again.
      ctrl.setPhotoFramePreset(PhotoFramePreset.filmRebate35mm);
      final revBeforeSecond = container
          .read(filmicStudioControllerProvider)
          .framedPreviewRevision;
      final updatedCapture = container
          .read(filmicStudioControllerProvider)
          .selectedCapture!;
      ctrl.resolveDarkroomDisplayPreviewBytes(updatedCapture);
      final secondDeadline = DateTime.now().add(const Duration(seconds: 10));
      while (container
                  .read(filmicStudioControllerProvider)
                  .framedPreviewRevision ==
              revBeforeSecond &&
          DateTime.now().isBefore(secondDeadline)) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
      expect(
        container.read(filmicStudioControllerProvider).framedPreviewRevision,
        equals(revBeforeSecond + 1),
      );
    },
  );

  testWidgets(
    'Darkroom quick filter strip & saved stacks mutate selected item with Quick Undo and bridge ModifierKind.printFrame',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      await tester.runAsync(() => selectCalibrationBench(container));

      // Save a reusable filter stack from live camera, then restore live camera clean.
      expect(ctrl.applyInlineModifierSpec('mist:0.35'), isTrue);
      expect(ctrl.applyInlineModifierSpec('border:35mm'), isTrue);
      // Verify live camera ModifierKind.printFrame bridges to photoFrameConfig!
      expect(
        container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
        equals(PhotoFramePreset.filmRebate35mm),
      );
      final beforeStacksSlice =
          FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(
            container.read(filmicStudioControllerProvider),
          );
      final savedStack = ctrl.saveCurrentFilterStack(name: _savedStackName);
      final afterStacksSlice =
          FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(
            container.read(filmicStudioControllerProvider),
          );
      expect(afterStacksSlice, isNot(equals(beforeStacksSlice)));
      expect(savedStack.stack.name, equals(_savedStackName));

      // Clearing unlocked modifiers disables live camera printFrame cleanly.
      ctrl.clearAllUnlockedModifiers();
      expect(
        container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
        equals(PhotoFramePreset.off),
      );

      // Capture a clean Golden200 photo and switch to Darkroom.
      ctrl.selectFilmStock(FilmStockId.golden200);
      final liveCameraRecipeBefore = container
          .read(filmicStudioControllerProvider)
          .activeRecipe;
      expect(liveCameraRecipeBefore.grainAmount, greaterThan(0.0));
      await tester.runAsync(() async {
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
      });
      ctrl.selectWorkspace(WorkspaceTab.darkroom);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Consumer(
                builder: (context, ref, _) {
                  final slice = ref.watch(
                    filmicStudioControllerProvider.select(
                      FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice,
                    ),
                  );
                  return DarkroomFilmSimQuickEditor(
                    studioState: slice.state,
                    controller: ctrl,
                    selection: slice.state.selectedRollItem!,
                  );
                },
              ),
            ),
          ),
        ),
      );
      await tester.pump();

      // Tap "No Grain" in Darkroom -> updates selected photo ONLY, not live camera!
      await tester.tap(
        find.byKey(
          GradingToolsKeys.darkroomQuickFilter(
            GradingToolsStrings.darkroomQuickFilterNoGrainSpec,
          ),
        ),
      );
      await tester.pump();
      await tester.runAsync(ctrl.waitForPendingCaptureFlushes);

      var state = container.read(filmicStudioControllerProvider);
      expect(
        state.selectedCapture!.recipeSnapshot.grainAmount,
        closeTo(0.0, 1e-5),
      );
      expect(
        state.activeRecipe.grainAmount,
        equals(liveCameraRecipeBefore.grainAmount),
      );
      expect(state.quickUndoBanner, isNotNull);

      // Tap "35mm" in Darkroom -> sets selected photo frameConfigOverride, keeps live camera frame off!
      await tester.tap(
        find.byKey(
          GradingToolsKeys.darkroomQuickFilter(
            GradingToolsStrings.darkroomQuickFilterBorder35mmSpec,
          ),
        ),
      );
      await tester.pump();

      state = container.read(filmicStudioControllerProvider);
      expect(
        state.selectedCapture!.frameConfigOverride?.preset,
        equals(PhotoFramePreset.filmRebate35mm),
      );
      expect(state.photoFrameConfig.preset, equals(PhotoFramePreset.off));

      // Quick Undo reverts 35mm frame on selected photo!
      await tester.runAsync(ctrl.undoLastQuickAction);
      await tester.pump();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .frameConfigOverride,
        isNull,
      );

      // Tap saved filter stack chip -> applies both mist & 35mm frame to selected photo only!
      await tester.tap(find.text(_savedStackName));
      await tester.pump();
      await tester.runAsync(ctrl.waitForPendingCaptureFlushes);
      state = container.read(filmicStudioControllerProvider);
      expect(
        state.selectedCapture!.recipeSnapshot.opticalMistStrength,
        closeTo(0.35, 1e-4),
      );
      expect(
        state.selectedCapture!.frameConfigOverride?.preset,
        equals(PhotoFramePreset.filmRebate35mm),
      );
      expect(state.activeRecipe.opticalMistStrength, closeTo(0.0, 1e-5));
      expect(state.photoFrameConfig.preset, equals(PhotoFramePreset.off));
    },
  );

  testWidgets(
    'shareActiveRecipe and clipboard exporters extractFilmSim stripping per-shot heals, masks, and overlays, and photoXmpRecipeExtensions includes png',
    (tester) async {
      expect(PhotoImportService.photoXmpRecipeExtensions, contains('png'));
      expect(PhotoImportService.photoXmpRecipeExtensions, contains('jpg'));
      expect(PhotoImportService.photoXmpRecipeExtensions, contains('dng'));

      final recordedShareCalls = <MethodCall>[];
      const shareChannel = MethodChannel(AppConstants.cameraMethodChannel);
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(shareChannel, (call) async {
            recordedShareCalls.add(call);
            return true;
          });
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(SystemChannels.platform, (call) async {
            if (call.method == 'Clipboard.setData') {
              return null;
            }
            return null;
          });
      NativeShareService.debugForceEnableChannel = true;
      addTearDown(() {
        NativeShareService.debugForceEnableChannel = false;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(shareChannel, null);
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, null);
      });

      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      const bridge = FilmicBridgeService();

      final base = container.read(filmicStudioControllerProvider).activeRecipe;
      final dirtyPerShot = base.copyWith(
        name: 'Clean Shared Sim',
        contrast: 1.28,
        peakingSensitivity: 0.75,
        zebraStripesEnabled: true,
        horizonRollDeg: 4.5,
        spotHeals: const <SpotHealStroke>[
          SpotHealStroke(
            startX: 0.4,
            startY: 0.4,
            endX: 0.4,
            endY: 0.4,
            radius: 0.03,
            feather: 0.35,
            sourceDx: 0.1,
            sourceDy: 0.1,
            opacity: 1.0,
            mode: SpotHealMode.heal,
          ),
        ],
      );
      ctrl.updateRecipe(dirtyPerShot);

      final exportedJson = await tester.runAsync(
        ctrl.copyActiveRecipeFilmicJsonToClipboard,
      );
      final fromCopiedJson = bridge.fromJson(exportedJson!);
      expect(fromCopiedJson.name, equals('Clean Shared Sim'));
      expect(fromCopiedJson.contrast, closeTo(1.28, 1e-3));
      expect(fromCopiedJson.spotHeals, isEmpty);
      expect(fromCopiedJson.peakingSensitivity, closeTo(0.0, 1e-5));
      expect(fromCopiedJson.zebraStripesEnabled, isFalse);
      expect(fromCopiedJson.horizonRollDeg, closeTo(0.0, 1e-5));

      final exportedLink = await tester.runAsync(
        ctrl.copyActiveRecipeDeepLinkToClipboard,
      );
      final fromLink = bridge.decodeDeepLink(exportedLink!);
      expect(fromLink.spotHeals, isEmpty);
      expect(fromLink.zebraStripesEnabled, isFalse);

      await tester.runAsync(ctrl.shareActiveRecipe);
      expect(recordedShareCalls, hasLength(1));
      final sharedLink = container
          .read(filmicStudioControllerProvider)
          .lastExportedDeepLink!;
      final fromShared = bridge.decodeDeepLink(sharedLink);
      expect(fromShared.spotHeals, isEmpty);
      expect(fromShared.peakingSensitivity, closeTo(0.0, 1e-5));
      // Ensure decoding JSON doesn't contain raw spot heal coordinates.
      expect(jsonDecode(exportedJson), isA<Map<String, Object?>>());
    },
  );

  testWidgets(
    'selectViewfinderControlsSlice ignores live AE readout ticks while scoped Consumers update TopTelemetryPlate and ManualDialsStrip',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      await tester.runAsync(() => selectCalibrationBench(container));

      final initial = container
          .read(filmicStudioControllerProvider)
          .copyWith(
            isAutoExposure: true,
            displayedAutoIso: _liveAeInitialIso,
            displayedAutoShutterSpeedS: _liveAeInitialShutterS,
          );
      final aeTicked = initial.copyWith(
        displayedAutoIso: _liveAeUpdatedIso,
        displayedAutoShutterSpeedS: _liveAeUpdatedShutterS,
      );
      expect(
        FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(initial),
        equals(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
            aeTicked,
          ),
        ),
      );

      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      ctrl
        ..setShutterSpeed(_liveAeInitialShutterS)
        ..setIso(_liveAeInitialIso);
      final frozenSliceState = container.read(filmicStudioControllerProvider);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  TopTelemetryPlate(
                    studioState: frozenSliceState,
                    showManualDials: false,
                    showToolsBar: false,
                    showLiveScopes: false,
                    onToggleManualDials: () {},
                    onToggleToolsBar: () {},
                    onToggleLiveScopes: () {},
                    onToggleZebra: () {},
                    onToggleFocusPeaking: () {},
                    onCycleCaptureMode: () {},
                  ),
                  ManualDialsStrip(
                    studioState: frozenSliceState,
                    onSelectDial: (_) {},
                    onStepDial: (_) {},
                    onResetActiveDial: () {},
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pump();

      expect(
        tester
            .widget<Text>(
              find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
            )
            .data,
        contains('ISO $_liveAeInitialIso'),
      );

      // Update live exposure in controller while passing the unchanged frozenSliceState
      // to TopTelemetryPlate & ManualDialsStrip: scoped Consumers still update!
      ctrl
        ..setShutterSpeed(_liveAeUpdatedShutterS)
        ..setIso(_liveAeUpdatedIso);
      await tester.pump();

      final updatedTopText = tester
          .widget<Text>(find.byKey(FilmicViewfinderKeys.topExposureReadoutText))
          .data!;
      expect(updatedTopText, contains('ISO $_liveAeUpdatedIso'));
      expect(
        updatedTopText,
        contains(AppConstants.formatShutterSpeed(_liveAeUpdatedShutterS)),
      );
      final updatedIsoTab = tester
          .widget<Text>(
            find.descendant(
              of: find.byKey(
                Key('dial_tab_${ManualDialParameter.isoSensitivity.name}'),
              ),
              matching: find.byType(Text),
            ),
          )
          .data!;
      expect(updatedIsoTab, equals('ISO $_liveAeUpdatedIso'));
    },
  );

  test(
    'runWebWorkerWithSafeFallback surfaces slow-client timeout and domain errors without freezing main thread',
    () async {
      expect(
        FilmicWebWorkerErrorKind.transport.allowsMainThreadFallback,
        isTrue,
      );
      expect(
        FilmicWebWorkerErrorKind.timeout.allowsMainThreadFallback,
        isFalse,
      );
      expect(FilmicWebWorkerErrorKind.domain.allowsMainThreadFallback, isFalse);
      expect(
        FilmicWebWorkerErrorKind.fromWire('timeout'),
        equals(FilmicWebWorkerErrorKind.timeout),
      );

      var mainThreadCalls = 0;
      await expectLater(
        runWebWorkerWithSafeFallback<int>(
          runWorker: () async => throw const FilmicWebWorkerTimeoutException(
            operationName: 'developDng',
            timeout: _workerTestTimeout,
          ),
          runMainThreadFallback: () async => ++mainThreadCalls,
        ),
        throwsA(isA<FilmicWebWorkerTimeoutException>()),
      );
      expect(mainThreadCalls, equals(0));

      await expectLater(
        runWebWorkerWithSafeFallback<int>(
          runWorker: () async =>
              throw const FilmicWebWorkerDomainException('corrupt dng'),
          runMainThreadFallback: () async => ++mainThreadCalls,
        ),
        throwsA(isA<FilmicWebWorkerDomainException>()),
      );
      expect(mainThreadCalls, equals(0));

      // Unavailable worker (`null`) still falls back cleanly to main thread.
      final fallbackVal = await runWebWorkerWithSafeFallback<int>(
        runWorker: () async => null,
        runMainThreadFallback: () async => ++mainThreadCalls,
      );
      expect(fallbackVal, equals(1));
      expect(mainThreadCalls, equals(1));
    },
  );

  testWidgets(
    'DarkroomZoomHudPill locks constant pill width between 9.9x and 10.0x and history SVG icons paint cleanly',
    (tester) async {
      Future<double> measurePillWidth(double scale) async {
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    DarkroomZoomHudPill(
                      pillKey: _zoomHudTestKey,
                      scale: scale,
                      viewportRect: const Rect.fromLTWH(0.2, 0.2, 0.5, 0.5),
                      leftContact: false,
                      rightContact: false,
                      topContact: false,
                      bottomContact: false,
                      onTapReset: () {},
                    ),
                    const Row(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        UndoVectorIcon(),
                        RedoVectorIcon(),
                        HistoryStackVectorIcon(),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        return tester.getSize(find.byKey(_zoomHudTestKey)).width;
      }

      final widthLow = await measurePillWidth(_zoomScaleLow);
      final widthSubTen = await measurePillWidth(_zoomScaleSubTen);
      final widthTen = await measurePillWidth(_zoomScaleTen);
      expect(widthSubTen, equals(widthLow));
      expect(widthTen, equals(widthSubTen));
      expect(tester.takeException(), isNull);
    },
  );
}
