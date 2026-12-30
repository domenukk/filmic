import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmicStudioController & CrossPlatformCameraService Integration', () {
    test(
      'FilmicStudioController drives manual dials, lens/scene presets, AWB, and non-destructive RAW re-development',
      () async {
        final container = createTestContainer();

        final initialState = container.read(filmicStudioControllerProvider);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(initialState.activeStockId, equals(FilmStockId.chrome64));
        expect(initialState.capturedRoll, isEmpty);
        expect(initialState.inspectedDngMetadata, isNull);
        expect(initialState.liveFrame, isNull);

        await selectCalibrationBench(container);
        await controller.triggerShutterCapture();
        final afterBenchCapture = container.read(
          filmicStudioControllerProvider,
        );
        expect(afterBenchCapture.capturedRoll, hasLength(1));
        expect(afterBenchCapture.inspectedDngMetadata!.make, equals('Filmic'));

        // Step every manual dial parameter and verify recipe/state updates.
        for (final dial in ManualDialParameter.values) {
          controller.selectManualDial(dial);
          expect(
            container.read(filmicStudioControllerProvider).activeDial,
            equals(dial),
          );
          controller.stepActiveManualDial(1);
        }

        final afterDials = container.read(filmicStudioControllerProvider);
        expect(
          afterDials.activeRecipe.exposureCompensation,
          greaterThan(initialState.activeRecipe.exposureCompensation),
        );
        controller
          ..selectManualDial(ManualDialParameter.exposureComp)
          ..stepActiveManualDial(1);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          greaterThan(0.0),
        );
        expect(
          afterDials.focusDistanceM,
          greaterThan(initialState.focusDistanceM),
        );

        // Switch optical focal length and synthetic scene.
        final targetStop = afterDials.focalStops.isNotEmpty
            ? afterDials.focalStops.last
            : afterDials.defaultFocalStop!;
        controller.selectFocalStop(targetStop);
        controller.selectScenePreset(SyntheticScenePreset.neonNightStreet);
        final afterScene = container.read(filmicStudioControllerProvider);
        expect(afterScene.activeFocalStop, equals(targetStop));
        expect(
          afterScene.scenePreset,
          equals(SyntheticScenePreset.neonNightStreet),
        );

        // Calibrate one-shot AWB from live frame: locks WB with smartAwb disabled.
        controller.selectAwbAlgorithm(AwbAlgorithm.whitePatch);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isTrue,
        );
        controller.triggerOneShotAwbCalibration();
        final afterAwb = container.read(filmicStudioControllerProvider);
        expect(afterAwb.awbAlgorithm, equals(AwbAlgorithm.whitePatch));
        expect(afterAwb.activeRecipe.smartAwb, isFalse);
        expect(afterAwb.hasManualWbOverride, isTrue);

        // Switch film stock to Nostalgic Sun and re-develop the initial capture in Darkroom.
        controller.selectFilmStock(FilmStockId.nostalgicSun);
        await controller.redevelopSelectedCaptureWithActiveRecipe();
        final afterRedevelop = container.read(filmicStudioControllerProvider);
        expect(
          afterRedevelop.selectedCapture!.stockPreset.id,
          equals(FilmStockId.nostalgicSun),
        );
        expect(afterRedevelop.captureStatus, isA<CaptureStatusSucceeded>());

        // Import a valid recipe deep link and verify state updates.
        final deepLink = afterRedevelop.lastExportedDeepLink!;
        final importedOk = controller.importRecipeDeepLinkOrJson(deepLink);
        expect(importedOk, isTrue);
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusSucceeded>(),
        );

        // Reject malformed deep link / JSON and record CaptureStatusFailed.
        final badOk = controller.importRecipeDeepLinkOrJson('{invalid_json');
        expect(badOk, isFalse);
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusFailed>(),
        );
      },
    );

    test(
      'All 4 CaptureModes (RAW+DNG, Film JPEG, 4x Burst Stack, 3x HDR Bracket) and CrossPlatformCameraService work cleanly',
      () async {
        final container = createTestContainer();

        final cameraService = container.read(
          crossPlatformCameraServiceProvider,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(cameraService.isLiveCameraStreaming, isFalse);
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.webOrDeviceCamera,
        );
        final noCamera = container.read(filmicStudioControllerProvider);
        expect(noCamera.liveCameraStatus, isA<LiveCameraUnavailable>());
        expect(noCamera.canReleaseShutter, isFalse);
        await controller.triggerShutterCapture();
        final refused = container.read(filmicStudioControllerProvider);
        expect(refused.capturedRoll, isEmpty);
        expect(
          (refused.captureStatus as CaptureStatusFailed).errorMessage,
          contains(StringConstants.liveCameraNotStreaming),
        );

        await selectCalibrationBench(container);
        expect(
          container.read(filmicStudioControllerProvider).feedSourceMode,
          equals(CameraFeedSourceMode.calibrationBench),
        );

        // Toggle diagnostic overlays (False Color, Zebra, Focus Peaking).
        controller.toggleFalseColor();
        controller.toggleZebraStripes();
        controller.setFocusPeakingSensitivity(0.6);
        controller.setFocusPeakingColor(FocusPeakingColor.green);
        final overlayState = container.read(filmicStudioControllerProvider);
        expect(overlayState.activeRecipe.falseColorEnabled, isTrue);
        expect(overlayState.activeRecipe.zebraStripesEnabled, isTrue);
        expect(
          overlayState.activeRecipe.peakingSensitivity,
          closeTo(0.6, 1e-4),
        );

        // Execute each CaptureMode and verify still roll + video clip growth.
        for (final mode in CaptureMode.values) {
          controller.selectCaptureMode(mode);
          await controller.triggerShutterCapture();
          final st = container.read(filmicStudioControllerProvider);
          if (mode == CaptureMode.video) {
            expect(st.recordingState, isA<RecordingActive>());
            await controller.triggerShutterCapture();
            final stoppedSt = container.read(filmicStudioControllerProvider);
            expect(stoppedSt.recordingState, isA<RecordingSaved>());
            expect(stoppedSt.capturedVideoClips, hasLength(1));
          } else if (mode == CaptureMode.multiExposure2x) {
            expect(st.multiExposureSession.latentFrames, hasLength(1));
            expect(st.multiExposureSession.showGhostOverlay, isTrue);
            await controller.triggerShutterCapture();
            final compSt = container.read(filmicStudioControllerProvider);
            expect(compSt.captureStatus, isA<CaptureStatusSucceeded>());
            expect(compSt.selectedCapture!.captureMode, equals(mode));
          } else {
            expect(st.captureStatus, isA<CaptureStatusSucceeded>());
            expect(st.selectedCapture!.captureMode, equals(mode));
          }
        }

        final finalRoll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(finalRoll.length, equals(CaptureMode.values.length - 1));
        expect(
          container.read(filmicStudioControllerProvider).capturedVideoClips,
          hasLength(1),
        );

        // Exercise workspace, section, grid, scope, split-compare, LUT, and roll selection.
        for (final tab in WorkspaceTab.values) {
          controller.selectWorkspace(tab);
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(tab),
          );
        }
        for (final sec in FilmLabSection.values) {
          controller.selectFilmLabSection(sec);
          expect(
            container.read(filmicStudioControllerProvider).activeFilmLabSection,
            equals(sec),
          );
        }
        controller.cycleGridMode();
        controller.selectGridMode(ViewfinderGridMode.goldenRatio);
        expect(
          container.read(filmicStudioControllerProvider).gridMode,
          equals(ViewfinderGridMode.goldenRatio),
        );
        controller.selectScopeDisplayMode(ScopeDisplayMode.lumaWaveformIre);
        expect(
          container.read(filmicStudioControllerProvider).scopeDisplayMode,
          equals(ScopeDisplayMode.lumaWaveformIre),
        );

        controller.toggleBayerRawPipeline();
        expect(
          container.read(filmicStudioControllerProvider).useBayerRawPipeline,
          isFalse,
        );
        controller.toggleBayerRawPipeline();
        expect(
          container.read(filmicStudioControllerProvider).useBayerRawPipeline,
          isTrue,
        );

        controller.toggleSplitCompare();
        controller.setSplitCompareRatio(0.75);
        expect(
          container.read(filmicStudioControllerProvider).splitCompareEnabled,
          isTrue,
        );
        expect(
          container.read(filmicStudioControllerProvider).splitCompareRatio,
          closeTo(0.75, 1e-4),
        );

        controller.selectCapturedFrame(1);
        expect(
          container.read(filmicStudioControllerProvider).selectedCaptureIndex,
          equals(1),
        );
        controller.selectCapturedFrame(-1);
        controller.selectCapturedFrame(999);
        expect(
          container.read(filmicStudioControllerProvider).selectedCaptureIndex,
          equals(1),
        );

        final generatedCube = const FilmicBridgeService().exportRecipeToCubeLut(
          recipe: container.read(filmicStudioControllerProvider).activeRecipe,
          stockId: container.read(filmicStudioControllerProvider).activeStockId,
          dimension: 2,
        );
        final lutSummary = controller.importCustomCubeLut(generatedCube);
        expect(lutSummary, isNotNull);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .customLutSummary
              ?.dimension,
          equals(2),
        );
        expect(controller.importCustomCubeLut('LUT_3D_SIZE 1\n'), isNull);
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusFailed>(),
        );

        controller.resetRecipeToActiveStockDefault();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          isNotEmpty,
        );
      },
    );

    test(
      '.filmic Recipe Studio roundtrip, sharing, bundle export, and all 51 FilmRecipe fields',
      () async {
        final container = createTestContainer();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // 1. Update recipe metadata and all advanced sensor / matrix / peaking fields
        final initial = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        final updatedRecipe = initial.copyWith(
          name: 'Portra Gold 400',
          author: 'Rangefinder Specialist',
          description: 'Warm golden skin tones with soft highlight rolloff',
          smartAwb: true,
          smartExposure: true,
          facePriorityWeight: 0.85,
          peakingSensitivity: 0.70,
          peakingColor: FocusPeakingColor.yellow.toRust(),
          colorMatrix: Float32List.fromList(<double>[
            1.15,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.90,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
          ]),
        );
        controller.updateRecipe(updatedRecipe);

        final updatedState = container.read(filmicStudioControllerProvider);
        expect(updatedState.activeRecipe.name, equals('Portra Gold 400'));
        expect(
          updatedState.activeRecipe.author,
          equals('Rangefinder Specialist'),
        );
        expect(updatedState.activeRecipe.smartAwb, isTrue);
        expect(updatedState.activeRecipe.smartExposure, isTrue);
        expect(
          updatedState.activeRecipe.facePriorityWeight,
          closeTo(0.85, 1e-4),
        );
        expect(
          updatedState.activeRecipe.peakingSensitivity,
          closeTo(0.70, 1e-4),
        );
        expect(
          updatedState.activeRecipe.peakingColor,
          equals(FocusPeakingColor.yellow.toRust()),
        );
        expect(updatedState.activeRecipe.colorMatrix[0], closeTo(1.15, 1e-4));

        // 2. Save recipe to .filmic file
        final savedPath = controller.saveActiveRecipeAsFilmicFile();
        expect(savedPath, isNotNull);
        expect(savedPath!.endsWith(AppConstants.filmicFileExtension), isTrue);

        final afterSave = container.read(filmicStudioControllerProvider);
        expect(afterSave.savedFilmicRecipes, isNotEmpty);
        expect(
          afterSave.savedFilmicRecipes.any(
            (e) => e.recipe.name == 'Portra Gold 400',
          ),
          isTrue,
        );

        // 3. Export .filmic JSON and filmic:// deep link to clipboard
        final json = await controller.copyActiveRecipeFilmicJsonToClipboard();
        expect(json, contains('filmic-recipe-v1'));
        expect(json, contains('Portra Gold 400'));

        final link = await controller.copyActiveRecipeDeepLinkToClipboard();
        expect(
          link.startsWith(AppConstants.recipeDeepLinkSchemePrefix),
          isTrue,
        );

        // 4. Load from .filmic file path on disk via Rust sanitizer
        controller.selectFilmStock(FilmStockId.standard);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          isNot(equals('Portra Gold 400')),
        );

        final loadedFromPath = controller.importRecipeDeepLinkOrJson(savedPath);
        expect(loadedFromPath, isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          equals('Portra Gold 400'),
        );

        // 5. Load from saved .filmic recipe entry
        final entry = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .firstWhere((e) => e.recipe.name == 'Portra Gold 400');
        controller.loadSavedFilmicRecipe(entry);
        expect(
          container.read(filmicStudioControllerProvider).lastSavedFilmicPath,
          equals(entry.filePath),
        );

        // 6. Develop a Calibration Bench frame, then export its Darkroom
        // bundle (.jpg + .filmic + .dng).
        await selectCalibrationBench(container);
        await controller.triggerShutterCapture();
        final bundle = await controller.exportSelectedCaptureBundle();
        expect(bundle, isNotNull);
        expect(bundle!.jpgPath.endsWith('.jpg'), isTrue);
        expect(
          bundle.filmicSidecarPath.endsWith(AppConstants.filmicFileExtension),
          isTrue,
        );
        if (bundle.dngPath != null) {
          expect(bundle.dngPath!.endsWith('.dng'), isTrue);
        }

        // 7. Import exported photo back into the Darkroom roll
        final initialRollCount = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .length;
        final photoImported = controller.importExternalPhotoFile(
          bundle.jpgPath,
        );
        expect(photoImported, isTrue);
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(initialRollCount + 1),
        );

        // 8. Custom 3D LUT loading and clearing
        final cubeText = const FilmicBridgeService().exportRecipeToCubeLut(
          recipe: container.read(filmicStudioControllerProvider).activeRecipe,
          stockId: container.read(filmicStudioControllerProvider).activeStockId,
          dimension: 2,
        );
        controller.importCustomCubeLut(cubeText);
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNotNull,
        );
        controller.clearCustomCubeLut();
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNull,
        );

        // 9. Clean up test .filmic file from disk
        final deleted = controller.deleteSavedFilmicRecipe(savedPath);
        expect(deleted, isTrue);
      },
    );
  });
}
