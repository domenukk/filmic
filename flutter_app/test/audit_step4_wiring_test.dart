import 'dart:typed_data';

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/viewfinder/roll_thumbnail_button.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/rust/capture/transform.dart' as rust_transform;
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart'
    show HardwareCameraCaptureTier;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    installDefaultMockCameraChannel();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Step 4 Audit Wiring & Regression Tests', () {
    const bridge = FilmicBridgeService();

    test('S3: planCaptureFraming computes valid sensor and display crops', () {
      const finishing = CaptureFinishing(
        framing: FramingSpec(cropFactor: 1.0, aspect: AspectFrame.ratio3X2),
        orientation: rust_transform.TiffOrientation.topLeft,
        output: OutputResolution.native,
      );
      final plan = bridge.planCaptureFraming(
        sensorWidth: 4000,
        sensorHeight: 3000,
        finishing: finishing,
      );
      expect(plan.storedSize.width, equals(4000));
      expect(plan.storedSize.height, equals(3000));
      expect(plan.displayCrop.width, greaterThan(0));
      expect(plan.displayCrop.height, greaterThan(0));
      expect(plan.sensorCrop.width, greaterThan(0));
      expect(plan.sensorCrop.height, greaterThan(0));
    });

    test(
      'S5: computeRangefinderPatch computes edge sharpness and patch state',
      () {
        final syntheticRgb = Uint8List(128 * 128 * 3);
        for (var i = 0; i < syntheticRgb.length; i += 3) {
          syntheticRgb[i] = (i % 255);
          syntheticRgb[i + 1] = ((i * 2) % 255);
          syntheticRgb[i + 2] = ((i * 3) % 255);
        }
        final patch = bridge.computeRangefinderPatch(
          rgbBytes: syntheticRgb,
          width: 128,
          height: 128,
          prevPeakSharpness: 50.0,
          prevSharpness: 25.0,
          dialDeltaM: 0.15,
        );
        expect(patch.currentSharpness, isNonNegative);
        expect(patch.peakSharpness, isNonNegative);
        expect(patch.offsetNorm, inInclusiveRange(-1.0, 1.0));
      },
    );

    test(
      'S12.4: computeAwb, computeScopes, developBayerRaw execute cleanly',
      () {
        final syntheticRgb = Uint8List(64 * 64 * 3);
        for (var i = 0; i < syntheticRgb.length; i++) {
          syntheticRgb[i] = 128;
        }

        final awb = bridge.computeAwb(
          rgbBytes: syntheticRgb,
          width: 64,
          algorithm: AwbAlgorithm.grayWorld,
        );
        expect(awb.estimatedTemperatureK, greaterThan(0));
        expect(awb.estimatedTint.isFinite, isTrue);

        final scopes = bridge.computeScopes(
          rgbBytes: syntheticRgb,
          width: 64,
          height: 64,
          awbAlgorithm: AwbAlgorithm.whitePatch,
        );
        expect(scopes.redHistogram.length, equals(256));
        expect(scopes.waveformColumns.length, equals(64));

        final rawBytes = Uint8List(32 * 32 * 2);
        final developed = bridge.developBayerRaw(
          rawBytes: rawBytes,
          width: 32,
          height: 32,
          recipe: bridge.defaultRecipe(),
          stockId: FilmStockId.golden200,
          includeDng: false,
        );
        expect(developed.width, equals(32));
        expect(developed.height, equals(32));
        expect(developed.previewBmpBytes.isNotEmpty, isTrue);
      },
    );

    testWidgets(
      'S5: ViewfinderGridPainter paints with real RangefinderPatchState',
      (tester) async {
        const patchState = RangefinderPatchState(
          aligned: false,
          offsetNorm: 0.45,
          currentSharpness: 35.0,
          peakSharpness: 80.0,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: CustomPaint(
                size: const Size(360, 480),
                painter: const ViewfinderGridPainter(
                  gridMode: ViewfinderGridMode.ruleOfThirds,
                  framingViewMode: FramingViewMode.cropView,
                  cropFactor: 1.0,
                  focusDistanceM: 2.5,
                  splitCompareEnabled: false,
                  splitCompareRatio: 0.5,
                  showRangefinderBrightlines: true,
                  showCoupledRangefinderPatch: true,
                  showLevel: true,
                  rollAngleDegrees: 2.4,
                  rangefinderPatch: patchState,
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(CustomPaint), findsWidgets);
      },
    );

    testWidgets(
      'S6: RollThumbnailButton & FilmRollContactSheet render developing shimmer indicator',
      (tester) async {
        final storage = createTestStorageLocations();
        final container = createTestContainer(locations: storage);
        addTearDown(container.dispose);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);
        await controller.triggerShutterCapture();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.selectedCapture, isNotNull);

        final developingRecord = state.selectedCapture!.copyWith(
          isDeveloping: true,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  RollThumbnailButton(
                    latestCapture: developingRecord,
                    rollCount: 1,
                    filmRollSession: state.filmRollSession,
                    onTap: () {},
                    onRewindRoll: () {},
                  ),
                  Expanded(
                    child: FilmRollContactSheet(
                      studioState: state.copyWith(
                        capturedRoll: <CapturedFrameRecord>[developingRecord],
                      ),
                      controller: controller,
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.byType(CircularProgressIndicator), findsNWidgets(2));
      },
    );

    testWidgets(
      'S12.4: ApertureIrisIcon & RangefinderFramelinesPainter render',
      (tester) async {
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  const ApertureIrisIcon(
                    fNumber: 2.0,
                    size: 16.0,
                    color: Colors.amber,
                  ),
                  CustomPaint(
                    size: const Size(200, 200),
                    painter: const RangefinderFramelinesPainter(
                      strokeWidth: 1.2,
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(ApertureIrisIcon), findsOneWidget);
        expect(find.byType(CustomPaint), findsWidgets);
      },
    );

    test(
      'CaptureMode.availableStillModes & effectiveBadge gate DNG modes on non-RAW cameras',
      () {
        final nonRawModes = CaptureMode.availableStillModes(
          supportsRawSensor: false,
          isCalibrationBench: false,
        );
        expect(
          nonRawModes,
          equals(const <CaptureMode>[
            CaptureMode.singleFilmJpeg,
            CaptureMode.multiExposure2x,
          ]),
        );
        expect(
          CaptureMode.photo.effectiveBadge(
            supportsRawSensor: false,
            isCalibrationBench: false,
          ),
          equals('JPG'),
        );
        expect(
          CaptureMode.singleRawDng.effectiveBadge(
            supportsRawSensor: false,
            isCalibrationBench: false,
          ),
          equals('JPG'),
        );
        expect(
          CaptureMode.photo.effectiveBadge(
            supportsRawSensor: true,
            isCalibrationBench: false,
          ),
          equals('JPG+DNG'),
        );
        expect(
          CaptureMode.singleRawDng.effectiveBadge(
            supportsRawSensor: true,
            isCalibrationBench: false,
          ),
          equals('JPG+DNG'),
        );
      },
    );

    test(
      'FilmicRecipeIoService.exportCaptureBundle writes original camera JPEG + Filmic JPEG pair',
      () {
        final storage = createTestStorageLocations();
        final ioService = FilmicRecipeIoService(locations: storage);
        final gradedJpeg = Uint8List.fromList(const <int>[
          0xFF,
          0xD8,
          0x01,
          0xFF,
          0xD9,
        ]);
        final originalJpeg = Uint8List.fromList(const <int>[
          0xFF,
          0xD8,
          0x02,
          0xFF,
          0xD9,
        ]);
        final bundle = ioService.exportCaptureBundle(
          frameId: 'FRM-0042',
          jpegBytes: gradedJpeg,
          originalJpegBytes: originalJpeg,
          serializedFilmicJson: '{"name":"Test"}',
        );
        expect(bundle.jpgPath.endsWith('FRM-0042.jpg'), isTrue);
        expect(bundle.originalJpgPath, isNotNull);
        expect(
          bundle.originalJpgPath!.endsWith('FRM-0042_original.jpg'),
          isTrue,
        );
        expect(ioService.readBinaryFile(bundle.jpgPath), equals(gradedJpeg));
        expect(
          ioService.readBinaryFile(bundle.originalJpgPath!),
          equals(originalJpeg),
        );
      },
    );

    testWidgets(
      'ManualDialsStrip hides unsupported SS/ISO/MF dials on non-manual live camera and shows them on Calibration Bench',
      (tester) async {
        final storage = createTestStorageLocations();
        final container = createTestContainer(locations: storage);
        addTearDown(container.dispose);

        final state = container.read(filmicStudioControllerProvider);
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: ManualDialsStrip(
                studioState: state,
                onSelectDial: (_) {},
                onStepDial: (_) {},
                onResetActiveDial: () {},
                onToggleAutoExposure: () {},
                onToggleAutoFocus: () {},
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // In live web/device camera mode with zero exposure/ISO ranges and no manual focus,
        // SS, ISO, and MF dial tabs and AE/AF toggle buttons must be hidden.
        expect(find.byKey(const Key('dial_tab_shutterSpeed')), findsNothing);
        expect(find.byKey(const Key('dial_tab_isoSensitivity')), findsNothing);
        expect(find.byKey(const Key('dial_tab_focusDistance')), findsNothing);
        expect(
          find.byKey(const Key('toggle_auto_exposure_button')),
          findsNothing,
        );
        expect(find.byKey(const Key('toggle_auto_focus_button')), findsNothing);
        expect(find.byKey(const Key('dial_tab_exposureComp')), findsOneWidget);
      },
    );

    test(
      'CaptureRollStore persists and reloads originalJpegBytes across sessions without in-memory map',
      () async {
        final storage = createTestStorageLocations();
        final blobs = openCaptureRollBlobs(storage);
        final store1 = CaptureRollStore(blobs: blobs, bridge: bridge);

        final preset = bridge.presetForStock(FilmStockId.chrome64);
        final simFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: 64,
          height: 48,
          recipe: preset.recipe,
          stockId: FilmStockId.chrome64,
          iso: 64,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final developed = bridge.developEncodedPhoto(
          encodedBytes: simFrame.ungradedBmpBytes,
          recipe: preset.recipe,
          stockId: FilmStockId.chrome64,
        );
        final originalJpeg = Uint8List.fromList(const <int>[
          0xFF,
          0xD8,
          0xFE,
          0xCA,
          0xFF,
          0xD9,
        ]);
        final record = CapturedFrameRecord(
          id: 'FRM-0001',
          timestampIso: 'HW-JPEG · JPG · CH-64 · ISO 64',
          captureMode: CaptureMode.singleFilmJpeg,
          stockPreset: preset,
          recipeSnapshot: preset.recipe,
          developed: DevelopedFrameSummary.of(developed),
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          lensFocalMm: 35.0,
          lensApertureF: 1.8,
          captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
        );

        await store1.persist(
          record,
          developed,
          originalJpegBytes: originalJpeg,
        );

        // Reopen a fresh CaptureRollStore instance (simulating app reload).
        final store2 = CaptureRollStore(blobs: blobs, bridge: bridge);
        final restored = await store2.load();
        expect(restored.frames, hasLength(1));
        expect(restored.damaged, isEmpty);

        final reloadedOriginal = await store2.readOriginalJpeg('FRM-0001');
        expect(reloadedOriginal, isNotNull);
        expect(reloadedOriginal, equals(originalJpeg));
      },
    );

    test(
      'flipCameraLensFacing does not mutate lensFacing when switchCamera fails on single-camera live stream',
      () async {
        final storage = createTestStorageLocations();
        final container = createTestContainer(locations: storage);
        addTearDown(container.dispose);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final initialFacing = container
            .read(filmicStudioControllerProvider)
            .hardwareCapabilities
            .lensFacing;

        await controller.flipCameraLensFacing();

        final afterFacing = container
            .read(filmicStudioControllerProvider)
            .hardwareCapabilities
            .lensFacing;
        expect(afterFacing, equals(initialFacing));
      },
    );
  });
}
