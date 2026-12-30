import 'package:filmic/main.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

Future<void> _waitForRollRestored(ProviderContainer container) async {
  for (var i = 0; i < 50; i++) {
    final status = container.read(filmicStudioControllerProvider).rollRestore;
    if (status is RollRestored || status is RollRestoreFailed) {
      return;
    }
    await Future<void>.delayed(const Duration(milliseconds: 10));
  }
}

Future<void> _waitForCaptureSettled(ProviderContainer container) async {
  for (var i = 0; i < 80; i++) {
    final state = container.read(filmicStudioControllerProvider);
    if (state.inFlightCaptureFrameId == null &&
        state.captureStatus is! CaptureStatusInProgress) {
      return;
    }
    await Future<void>.delayed(const Duration(milliseconds: 15));
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Viewfinder <-> JPEG crop parity & full-sensor RAW preservation', () {
    test(
      '2.0x zoomed 1:1 RAW capture delivers cropped JPEG while preserving full-sensor DNG negative, and supports non-destructive uncrop + undo/redo in Film Lab',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await _waitForRollRestored(container);
        await selectCalibrationBench(container);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final bridge = container.read(filmicBridgeServiceProvider);
        final baseFocalMm = container
            .read(filmicStudioControllerProvider)
            .effectiveLensFocalMm;

        // Configure 2.0x zoom and 1:1 square framing.
        await controller.updateCameraControlZoom(2.0);
        controller.setFramingAspectRatio(FramingAspectRatio.ratio1x1);
        controller.selectCaptureMode(CaptureMode.singleRawDng);

        final preCaptureState = container.read(filmicStudioControllerProvider);
        expect(
          preCaptureState.effectiveViewfinderCropFactor,
          closeTo(2.0, 1e-3),
        );
        expect(
          preCaptureState.effectiveLensFocalMm,
          closeTo(baseFocalMm * 2.0, 1e-2),
        );
        expect(
          preCaptureState.activeRecipe.typedFramingMask,
          FramingAspectRatio.ratio1x1,
        );

        await controller.triggerShutterCapture();
        await _waitForCaptureSettled(container);

        final afterCapture = container.read(filmicStudioControllerProvider);
        expect(afterCapture.capturedRoll, hasLength(1));
        final captured = afterCapture.capturedRoll.first;
        expect(captured.cropFactor, closeTo(2.0, 1e-3));
        expect(captured.lensFocalMm, closeTo(baseFocalMm * 2.0, 1e-2));

        // Calibration bench portrait sensor is 480x640 (or 640x480 landscape):
        // 1:1 inside 2.0x crop (240x320) yields a 240x240 JPEG!
        expect(captured.developed.width, equals(240));
        expect(captured.developed.height, equals(240));

        // Stored 16-bit DNG negative MUST preserve 100% of the full sensor (480x640 / 640x480).
        final dngBytes = await controller.loadNegative(captured.id);
        expect(dngBytes, isNotNull);
        final dngMeta = bridge.inspectDngMetadata(dngBytes!);
        expect(
          dngMeta.width * dngMeta.height,
          equals(
            AppConstants.darkroomRenderWidth *
                AppConstants.darkroomRenderHeight,
          ),
        );

        // Cold-restart persistence check: cropFactor round-trips through roll index JSON.
        final restartedContainer = createTestContainer(locations: locations);
        await _waitForRollRestored(restartedContainer);
        final restoredRecord = restartedContainer
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(restoredRecord.cropFactor, closeTo(2.0, 1e-3));
        expect(restoredRecord.developed.width, equals(240));
        expect(restoredRecord.developed.height, equals(240));

        // Open captured photo in Film Lab and non-destructively edit crop.
        controller.openSelectedPhotoInFilmLab();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );

        // Change crop zoom from 2.0x -> 1.5x (=> 320x320 square).
        controller.setFramingCropFactor(1.5);
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final at15x = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(at15x.cropFactor, closeTo(1.5, 1e-3));
        expect(at15x.lensFocalMm, closeTo(baseFocalMm * 1.5, 1e-2));
        expect(at15x.developed.width, equals(320));
        expect(at15x.developed.height, equals(320));

        // Reset framing to 1x Full Sensor (OpenGate + 1.0x => full 480x640 / 640x480).
        controller.resetFramingToFullSensor();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final atFull = container.read(filmicStudioControllerProvider);
        expect(atFull.selectedCapture!.cropFactor, closeTo(1.0, 1e-3));
        expect(atFull.selectedCapture!.lensFocalMm, closeTo(baseFocalMm, 1e-2));
        expect(
          atFull.activeRecipe.typedFramingMask,
          FramingAspectRatio.openGate,
        );
        expect(
          atFull.selectedCapture!.developed.width *
              atFull.selectedCapture!.developed.height,
          equals(
            AppConstants.darkroomRenderWidth *
                AppConstants.darkroomRenderHeight,
          ),
        );

        // Undo 1: back to 1.5x 1:1.
        expect(controller.undoEdit(), isTrue);
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final afterUndo1 = container.read(filmicStudioControllerProvider);
        expect(afterUndo1.selectedCapture!.cropFactor, closeTo(1.5, 1e-3));
        expect(
          afterUndo1.activeRecipe.typedFramingMask,
          FramingAspectRatio.ratio1x1,
        );

        // Undo 2: back to original 2.0x 1:1.
        expect(controller.undoEdit(), isTrue);
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final afterUndo2 = container.read(filmicStudioControllerProvider);
        expect(afterUndo2.selectedCapture!.cropFactor, closeTo(2.0, 1e-3));
        expect(
          afterUndo2.selectedCapture!.lensFocalMm,
          closeTo(baseFocalMm * 2.0, 1e-2),
        );

        // Redo twice back to 1.0x OpenGate and commit full-res redevelopment.
        expect(controller.redoEdit(), isTrue);
        expect(controller.redoEdit(), isTrue);
        await Future<void>.delayed(const Duration(milliseconds: 20));
        controller.finishPhotoEdit(keepChanges: true);
        await Future<void>.delayed(const Duration(milliseconds: 60));

        final committed = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(committed.cropFactor, closeTo(1.0, 1e-3));
        expect(committed.lensFocalMm, closeTo(baseFocalMm, 1e-2));
        expect(
          committed.recipeSnapshot.typedFramingMask,
          FramingAspectRatio.openGate,
        );
        expect(
          committed.developed.width * committed.developed.height,
          equals(
            AppConstants.darkroomRenderWidth *
                AppConstants.darkroomRenderHeight,
          ),
        );
      },
    );

    test(
      'Darkroom toggleSelectedCaptureFullNegative inspects full negative even when only cropFactor > 1.0 (OpenGate)',
      () async {
        final container = createTestContainer();
        await _waitForRollRestored(container);
        await selectCalibrationBench(container);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.updateCameraControlZoom(2.0);
        controller.setFramingAspectRatio(FramingAspectRatio.openGate);
        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();
        await _waitForCaptureSettled(container);

        final croppedRecord = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(croppedRecord.cropFactor, closeTo(2.0, 1e-3));
        expect(
          croppedRecord.developed.width * croppedRecord.developed.height,
          equals(320 * 240),
        );

        await controller.toggleSelectedCaptureFullNegative();
        final fullNegRecord = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(fullNegRecord.showFullNegative, isTrue);
        expect(
          fullNegRecord.developed.width * fullNegRecord.developed.height,
          equals(
            AppConstants.darkroomRenderWidth *
                AppConstants.darkroomRenderHeight,
          ),
        );

        await controller.toggleSelectedCaptureFullNegative();
        final restoredCropRecord = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(restoredCropRecord.showFullNegative, isFalse);
        expect(
          restoredCropRecord.developed.width *
              restoredCropRecord.developed.height,
          equals(320 * 240),
        );
      },
    );
  });

  group(
    'RollIndexEntry backwards-compatible crop & orientation serialization',
    () {
      test(
        'omits default 1.0 cropFactor and null orientation, round-trips custom values',
        () {
          final defaultEntry = RollIndexEntry(
            id: 'FRM-0001',
            label: 'RAW · PORTRA · ISO 400',
            captureMode: CaptureMode.singleRawDng.name,
            stockId: FilmStockId.golden200.name,
            shutterSpeedS: 1 / 125,
            focusDistanceM: 2.0,
            lensFocalMm: 24.0,
            lensApertureF: 1.78,
            captureTier: null,
            fallbackReason: null,
            files: RollFrameFiles.forFrame('FRM-0001', hasNegative: true),
            developedSizeBytes: 1024,
            negativeSizeBytes: 2048,
          );
          final defaultJson = defaultEntry.toJson();
          expect(defaultJson.containsKey('cropFactor'), isFalse);
          expect(defaultJson.containsKey('captureOrientation'), isFalse);
          final parsedDefault = RollIndexEntry.fromJson(defaultJson);
          expect(parsedDefault.cropFactor, equals(1.0));
          expect(parsedDefault.captureOrientation, isNull);

          final zoomedEntry = RollIndexEntry(
            id: 'FRM-0002',
            label: 'RAW · PORTRA · ISO 400',
            captureMode: CaptureMode.singleRawDng.name,
            stockId: FilmStockId.golden200.name,
            shutterSpeedS: 1 / 125,
            focusDistanceM: 2.0,
            lensFocalMm: 60.0,
            lensApertureF: 1.78,
            cropFactor: 2.5,
            captureOrientation: CaptureOrientation.deg90.name,
            captureTier: null,
            fallbackReason: null,
            files: RollFrameFiles.forFrame('FRM-0002', hasNegative: true),
            developedSizeBytes: 1024,
            negativeSizeBytes: 2048,
          );
          final zoomedJson = zoomedEntry.toJson();
          expect(zoomedJson['cropFactor'], closeTo(2.5, 1e-6));
          expect(zoomedJson['captureOrientation'], equals('deg90'));
          final parsedZoomed = RollIndexEntry.fromJson(zoomedJson);
          expect(parsedZoomed.cropFactor, closeTo(2.5, 1e-6));
          expect(
            parsedZoomed.captureOrientation,
            equals(CaptureOrientation.deg90.name),
          );
        },
      );
    },
  );

  group('Viewfinder & Film Lab aspect-ratio framing parity', () {
    test(
      'ViewfinderCanvas preserves landscape photo framing (3:2 = 1.5) on a portrait viewport and portrait framing (2:3) for portrait frames',
      () {
        const portraitPhoneViewport = BoxConstraints(
          maxWidth: 390.0,
          maxHeight: 844.0,
        );
        final landscapePhotoAspect =
            ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
              constraints: portraitPhoneViewport,
              framingViewMode: FramingViewMode.cropView,
              framingAspectRatio: FramingAspectRatio.ratio3x2,
              frameWidth: 4032,
              frameHeight: 3024,
            );
        expect(landscapePhotoAspect, closeTo(1.5, 1e-4));

        final portraitPhotoAspect =
            ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
              constraints: portraitPhoneViewport,
              framingViewMode: FramingViewMode.cropView,
              framingAspectRatio: FramingAspectRatio.ratio3x2,
              frameWidth: 3024,
              frameHeight: 4032,
            );
        expect(portraitPhotoAspect, closeTo(2.0 / 3.0, 1e-4));

        // Scope ratios (>= 2.0:1) stay horizontal cinema letterboxes even on portrait frames.
        final portraitScopeAspect =
            ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
              constraints: portraitPhoneViewport,
              framingViewMode: FramingViewMode.cropView,
              framingAspectRatio: FramingAspectRatio.ratio2_39x1,
              frameWidth: 3024,
              frameHeight: 4032,
            );
        expect(portraitScopeAspect, closeTo(2.39, 1e-3));
      },
    );

    test(
      'ViewfinderGridPainter.framingGuideRect matches portrait vs scope orientation and crop scale in frameLines mode',
      () {
        const portraitCanvas = Size(300.0, 400.0);
        final guide3x2 = const ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.frameLines,
          cropFactor: 1.0,
          focusDistanceM: 2.0,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          framingAspectRatio: FramingAspectRatio.ratio3x2,
        ).framingGuideRect(portraitCanvas);
        expect(guide3x2.width / guide3x2.height, closeTo(2.0 / 3.0, 1e-4));

        final guide3x2Zoomed2x = const ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.frameLines,
          cropFactor: 2.0,
          focusDistanceM: 2.0,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          framingAspectRatio: FramingAspectRatio.ratio3x2,
        ).framingGuideRect(portraitCanvas);
        expect(guide3x2Zoomed2x.width, closeTo(guide3x2.width * 0.5, 1e-4));
        expect(guide3x2Zoomed2x.height, closeTo(guide3x2.height * 0.5, 1e-4));

        final guideScope = const ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.frameLines,
          cropFactor: 1.0,
          focusDistanceM: 2.0,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          framingAspectRatio: FramingAspectRatio.ratio2_39x1,
        ).framingGuideRect(portraitCanvas);
        expect(guideScope.width / guideScope.height, closeTo(2.39, 1e-3));
      },
    );
  });

  testWidgets(
    'GrainAndOpticsPanel hides Crop Zoom on live feed and exposes single Crop Zoom tactile dial with double-tap reset when editing a photo',
    (tester) async {
      const bridge = FilmicBridgeService();
      final recipe = bridge.defaultRecipe();
      double latestCrop = 2.0;

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: GrainAndOpticsPanel(
                recipe: recipe,
                isEditingPhoto: false,
                onUpdateRecipe: (_) {},
                cropFactor: latestCrop,
                onChangedCropFactor: (next) => latestCrop = next,
              ),
            ),
          ),
        ),
      );
      expect(find.byKey(FilmicFilmLabKeys.opticDialCropZoom), findsNothing);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: StatefulBuilder(
                builder: (context, setState) => GrainAndOpticsPanel(
                  recipe: recipe,
                  isEditingPhoto: true,
                  onUpdateRecipe: (_) {},
                  cropFactor: latestCrop,
                  onChangedCropFactor: (next) {
                    setState(() => latestCrop = next);
                  },
                ),
              ),
            ),
          ),
        ),
      );

      // Single Crop Zoom slider drives crop & reset.
      final cropDial = find.byKey(FilmicFilmLabKeys.opticDialCropZoom);
      expect(cropDial, findsOneWidget);
      expect(
        find.text(FilmicFilmLabStrings.opticsCropZoomLabel),
        findsOneWidget,
      );

      await tester.ensureVisible(cropDial);
      await tester.pumpAndSettle();
      await tester.drag(cropDial, const Offset(80.0, 0.0));
      await tester.pumpAndSettle();
      expect(latestCrop, greaterThan(2.0));

      // Double-tap resets Crop Zoom to unscaled 1.0x full sensor.
      final center = tester.getCenter(cropDial);
      await tester.tapAt(center);
      await tester.pump(const Duration(milliseconds: 50));
      await tester.tapAt(center);
      await tester.pumpAndSettle();
      expect(latestCrop, closeTo(LayoutConstants.unscaledCropFactor, 1e-4));
    },
  );
}
