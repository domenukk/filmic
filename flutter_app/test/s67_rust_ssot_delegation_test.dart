import 'dart:io';

import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/utils/photo_metadata_stripper.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/rust/api/capture/metadata_edit.dart'
    show PhotoMetadataRestampRequest, inspectPhotoExif;
import 'package:filmic/src/rust/api/ssot_camera.dart';
import 'package:filmic/src/rust/capture/lens.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/video_recording_models.dart';
import 'package:filmic/src/services/web_camera/web_bounded_auto_exposure_tracker.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _smallDngWidth = 64;
const int _smallDngHeight = 48;
const int _loupeRoiEdgePx = 24;
const int _testIso200 = 200;
const double _testShutter125 = 1.0 / 125.0;
const double _testFocus12M = 1.2;
const double _zurichLat = 47.3769;
const double _zurichLon = 8.5417;
const double _zurichAltM = 408.0;

String _valid2x2CubeLut() => '''
TITLE "S67 Offload Test"
LUT_3D_SIZE 2
0.000000 0.000000 0.000000
1.000000 0.050000 0.000000
0.050000 0.950000 0.000000
1.000000 0.950000 0.000000
0.000000 0.050000 0.900000
1.000000 0.050000 0.900000
0.050000 0.950000 0.900000
1.000000 0.950000 0.900000
''';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  const bridge = FilmicBridgeService();

  group('S67.1 Rust SSOT FRB API delegations (Groups 1–11)', () {
    test(
      '1. Direct BMP AWB, scopes, and rangefinder patch work end-to-end',
      () async {
        final recipe = bridge.defaultRecipe();
        final frame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          recipe: recipe,
          stockId: FilmStockId.standard,
          iso: _testIso200,
          shutterSpeedS: _testShutter125,
          focusDistanceM: _testFocus12M,
          timeSec: 0.0,
          useBayerRawPipeline: false,
          width: _smallDngWidth,
          height: _smallDngHeight,
        );

        expect(FilmicBridgeSsotX.isBmpBuffer(frame.ungradedBmpBytes), isTrue);
        expect(FilmicBridgeSsotX.isBmpBuffer(frame.gradedBmpBytes), isTrue);

        final awb = bridge.calculateBmpAwb(
          bmpBytes: frame.ungradedBmpBytes,
          algorithm: AwbAlgorithm.weightedGrayWorld,
        );
        expect(awb.estimatedTemperatureK, inInclusiveRange(2000.0, 12000.0));
        expect(awb.rGain, greaterThan(0.0));

        final scopes = bridge.computeBmpScopes(
          bmpBytes: frame.ungradedBmpBytes,
          algorithm: AwbAlgorithm.whitePatch,
        );
        expect(scopes.lumaHistogram.length, 256);
        expect(scopes.waveformColumns, isNotEmpty);

        final patch = bridge.computeBmpRangefinderPatch(
          bmpBytes: frame.gradedBmpBytes,
          prevPeakSharpness: 0.001,
          prevSharpness: 0.0,
          dialDeltaM: 0.0,
        );
        expect(patch.currentSharpness, greaterThanOrEqualTo(0.0));

        // Controller one-shot AWB calibration & AWB algorithm switch use direct BMP path.
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.selectAwbAlgorithm(AwbAlgorithm.whitePatch);
        expect(
          container.read(filmicStudioControllerProvider).awbAlgorithm,
          AwbAlgorithm.whitePatch,
        );
        controller.triggerOneShotAwbCalibration();
        final calibratedRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(calibratedRecipe.smartAwb, isFalse);
        expect(
          calibratedRecipe.temperature,
          inInclusiveRange(
            AppConstants.minTemperatureK,
            AppConstants.maxTemperatureK,
          ),
        );
      },
    );

    test(
      '2. Cached DNG preview session opens, re-grades across recipes, closes cleanly, and wires into Film Lab',
      () async {
        final dng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _smallDngWidth,
          height: _smallDngHeight,
          iso: _testIso200,
          shutterSpeedS: _testShutter125,
          focusDistanceM: _testFocus12M,
        );
        final baseRecipe = bridge.defaultRecipe();
        final info = bridge.openDngPreviewSession(
          dngBytes: dng,
          recipe: baseRecipe,
          maxLongEdge: 512,
        );
        expect(info.sessionId, greaterThan(BigInt.zero));
        expect(info.width, _smallDngWidth);
        expect(info.height, _smallDngHeight);

        final neutral = bridge.gradeDngPreviewSession(
          sessionId: info.sessionId,
          recipe: baseRecipe,
          stockId: FilmStockId.standard,
          jpegQuality: AppConstants.livePreviewJpegQuality,
        );
        expect(FilmicBridgeSsotX.isBmpBuffer(neutral.previewBmpBytes), isTrue);
        expect(FilmicBridgeSsotX.isBmpBuffer(neutral.ungradedBmpBytes), isTrue);

        final monoBright = baseRecipe.copyWith(
          exposureCompensation: 1.25,
          saturation: 0.0,
        );
        final monoGrade = bridge.gradeDngPreviewSession(
          sessionId: info.sessionId,
          recipe: monoBright,
          stockId: FilmStockId.classicBw,
          jpegQuality: AppConstants.livePreviewGradedOnlyQuality,
        );
        expect(
          FilmicBridgeSsotX.isBmpBuffer(monoGrade.previewBmpBytes),
          isTrue,
        );
        expect(monoGrade.ungradedBmpBytes, isEmpty);
        expect(
          monoGrade.previewBmpBytes,
          isNot(equals(neutral.previewBmpBytes)),
        );

        expect(bridge.closeDngPreviewSession(info.sessionId), isTrue);
        expect(bridge.closeDngPreviewSession(info.sessionId), isFalse);
        expect(
          () => bridge.gradeDngPreviewSession(
            sessionId: info.sessionId,
            recipe: baseRecipe,
          ),
          throwsA(anything),
        );

        // End-to-end controller Film Lab DNG session reuse & close on finish.
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.setCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          isNotEmpty,
        );

        controller.openSelectedPhotoInFilmLab();
        controller.setExposureCompensation(0.6);
        await pumpEventQueue();
        final sessionAfterFirstDrag = controller.debugActiveDngPreviewSessionId;
        expect(sessionAfterFirstDrag, isNotNull);

        controller.setContrast(1.35);
        await pumpEventQueue();
        expect(
          controller.debugActiveDngPreviewSessionId,
          equals(sessionAfterFirstDrag),
        );

        controller.finishPhotoEdit(keepChanges: false);
        expect(controller.debugActiveDngPreviewSessionId, isNull);
      },
    );

    testWidgets(
      '3. True 1:1 full-res ROI loupe renders encoded JPEG/JXL & DNG crops and overlays cleanly',
      (tester) async {
        final dng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _smallDngWidth,
          height: _smallDngHeight,
          iso: _testIso200,
          shutterSpeedS: _testShutter125,
          focusDistanceM: _testFocus12M,
        );
        final baseRecipe = bridge.defaultRecipe();
        final jpegDeveloped = bridge.developDngFileBytes(
          dngBytes: dng,
          recipe: baseRecipe,
          stockId: FilmStockId.standard,
        );
        final jxlDeveloped = bridge.developDngFileBytes(
          dngBytes: dng,
          recipe: baseRecipe,
          stockId: FilmStockId.standard,
          format: PhotoDeliveryFormat.jxl,
        );

        final jpegRoi = bridge.renderEncodedPhotoRoiCropBmp(
          encodedBytes: jpegDeveloped.jpegBytes,
          normX: 0.5,
          normY: 0.5,
          outWidth: _loupeRoiEdgePx,
          outHeight: _loupeRoiEdgePx,
        );
        expect(jpegRoi.width, _loupeRoiEdgePx);
        expect(jpegRoi.height, _loupeRoiEdgePx);
        expect(jpegRoi.fullWidth, _smallDngWidth);
        expect(jpegRoi.fullHeight, _smallDngHeight);
        expect(FilmicBridgeSsotX.isBmpBuffer(jpegRoi.bmpBytes), isTrue);

        final jxlRoi = bridge.renderEncodedPhotoRoiCropBmp(
          encodedBytes: jxlDeveloped.jpegBytes,
          normX: 0.25,
          normY: 0.75,
          outWidth: _loupeRoiEdgePx,
          outHeight: _loupeRoiEdgePx,
        );
        expect(jxlRoi.width, _loupeRoiEdgePx);
        expect(jxlRoi.height, _loupeRoiEdgePx);
        expect(FilmicBridgeSsotX.isBmpBuffer(jxlRoi.bmpBytes), isTrue);

        final dngRoiCenter = bridge.renderDngFullResRoiCropBmp(
          dngBytes: dng,
          recipe: baseRecipe,
          stockId: FilmStockId.standard,
          normX: 0.5,
          normY: 0.5,
          outWidth: _loupeRoiEdgePx,
          outHeight: _loupeRoiEdgePx,
        );
        final dngRoiBrightMono = bridge.renderDngFullResRoiCropBmp(
          dngBytes: dng,
          recipe: baseRecipe.copyWith(
            exposureCompensation: 1.5,
            saturation: 0.0,
          ),
          stockId: FilmStockId.classicBw,
          normX: 0.5,
          normY: 0.5,
          outWidth: _loupeRoiEdgePx,
          outHeight: _loupeRoiEdgePx,
        );
        expect(dngRoiCenter.width, _loupeRoiEdgePx);
        expect(dngRoiCenter.height, _loupeRoiEdgePx);
        expect(FilmicBridgeSsotX.isBmpBuffer(dngRoiCenter.bmpBytes), isTrue);
        expect(dngRoiCenter.bmpBytes, isNot(equals(dngRoiBrightMono.bmpBytes)));

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 400,
                height: 600,
                child: DarkroomOneToOneLoupeOverlay(
                  normalizedPosition: const Offset(0.5, 0.5),
                  previewBmpBytes: jpegDeveloped.previewBmpBytes,
                  fullResRoiCrop: dngRoiCenter,
                  frameAspectRatio: _smallDngWidth / _smallDngHeight,
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.byType(DarkroomOneToOneLoupeOverlay), findsOneWidget);
      },
    );

    test(
      '4. PhotoMetadataStripper strips EXIF/GPS/XMP on JPEG and JXL in Rust',
      () {
        final dng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: 32,
          height: 24,
          iso: _testIso200,
          shutterSpeedS: _testShutter125,
          focusDistanceM: _testFocus12M,
        );
        final recipe = bridge.defaultRecipe();
        final developedJpeg = bridge.developDngFileBytes(
          dngBytes: dng,
          recipe: recipe,
          stockId: FilmStockId.chrome64,
        );
        final stampedJpeg = bridge.reStampEncodedPhotoMetadata(
          encodedBytes: developedJpeg.jpegBytes,
          request: PhotoMetadataRestampRequest(
            make: 'FilmicTestCam',
            model: 'M-SSOT',
            lensModel: '35mm f/1.8',
            shutterSpeedS: _testShutter125,
            iso: _testIso200,
            focalLengthMm: 35.0,
            focalLength35MmEquiv: 35,
            gps: const GpsCoordinates(
              latitudeDeg: _zurichLat,
              longitudeDeg: _zurichLon,
              altitudeM: _zurichAltM,
            ),
            userCaption: 'Private Caption',
            recipe: recipe,
            stockId: FilmStockId.chrome64,
          ),
        );
        expect(inspectPhotoExif(photoBytes: stampedJpeg).gps, isNotNull);
        expect(bridge.extractPhotoUserCaption(stampedJpeg), 'Private Caption');

        final strippedJpeg = PhotoMetadataStripper.stripForShare(stampedJpeg);
        expect(inspectPhotoExif(photoBytes: strippedJpeg).gps, isNull);
        expect(bridge.extractPhotoUserCaption(strippedJpeg), isNull);
        expect(
          bridge
              .renderEncodedPhotoRoiCropBmp(
                encodedBytes: strippedJpeg,
                normX: 0.5,
                normY: 0.5,
                outWidth: 8,
                outHeight: 8,
              )
              .width,
          8,
        );

        // JXL ISOBMFF stripping preserves decodable image while dropping Exif/XMP boxes.
        final developedJxl = bridge.developDngFileBytes(
          dngBytes: dng,
          recipe: recipe,
          stockId: FilmStockId.chrome64,
          format: PhotoDeliveryFormat.jxl,
        );
        final strippedJxl = PhotoMetadataStripper.stripForShare(
          developedJxl.jpegBytes,
        );
        expect(
          strippedJxl.length,
          lessThanOrEqualTo(developedJxl.jpegBytes.length),
        );
        expect(inspectPhotoExif(photoBytes: strippedJxl).gps, isNull);
        expect(
          bridge
              .renderEncodedPhotoRoiCropBmp(
                encodedBytes: strippedJxl,
                normX: 0.5,
                normY: 0.5,
                outWidth: 8,
                outHeight: 8,
              )
              .width,
          8,
        );
      },
    );

    test(
      '5. WebBoundedAutoExposureTracker delegates cleanly to Rust solver',
      () async {
        final tracker = WebBoundedAutoExposureTracker();
        tracker.configureLimits(
          minExposureTimeNs: 0,
          maxExposureTimeNs: 0,
          minIso: 100,
          maxIso: 800,
          slowestShutterSeconds: 1.0 / 60.0,
          fastestShutterSeconds: 1.0 / 4000.0,
        );
        const expRange = ExposureTimeRange(minNs: 100000, maxNs: 500000000);
        const isoRange = IsoRange(minIso: 50, maxIso: 6400);
        var appliedManual = 0;
        var releasedContinuous = 0;

        final clamped = await tracker.reconcileTrackLimits(
          expRange: expRange,
          isoRange: isoRange,
          readMeteredTrackExposure: () => (33333333, 3200),
          applyManualExposure: (_, _) async {
            appliedManual += 1;
            return true;
          },
          restoreContinuousExposure: () async {
            releasedContinuous += 1;
            return true;
          },
        );
        expect(clamped, isTrue);
        expect(tracker.isBoundedActive, isTrue);
        expect(appliedManual, 1);
        expect(tracker.appliedClampedIso, 800);

        // Bright daylight luma sample releases back to continuous exposure mode.
        final recovered = await tracker.onPreviewLumaSampled(
          meanLumaY: 224.0,
          expRange: expRange,
          isoRange: isoRange,
          readMeteredTrackExposure: () => (16666667, 800),
          applyManualExposure: (_, _) async => true,
          restoreContinuousExposure: () async {
            releasedContinuous += 1;
            return true;
          },
        );
        expect(recovered, isTrue);
        expect(tracker.isBoundedActive, isFalse);
        expect(releasedContinuous, 1);
      },
    );

    test(
      '6. Multi-lens close-focus handoff & thin-lens DoF delegate to Rust SSOT',
      () {
        final rearCaps = HardwareCameraCapabilities(
          hasCameraHardware: true,
          supportsRawSensor: true,
          cameraId: 'main',
          activePhysicalCameraId: 'main',
          deviceMake: 'Test',
          deviceModel: 'TriLens',
          cfaPattern: 'RGGB',
          sensorWidth: 4000,
          sensorHeight: 3000,
          lensFacing: CameraLensFacing.back,
          sensorOrientation: SensorMountOrientation.deg90,
          rawResolutionMode: RawResolutionMode.standard,
          physicalCameras: const <PhysicalCameraSpec>[
            PhysicalCameraSpec(
              cameraId: 'uw',
              lensFacing: CameraLensFacing.back,
              focalLengthMm: 2.2,
              sensorWidthMm: 6.17,
              sensorHeightMm: 4.55,
              pixelWidth: 4000,
              pixelHeight: 3000,
              equivalentFocalMm: 13.0,
              minFocusDistanceDiopters: 10.0,
            ),
            PhysicalCameraSpec(
              cameraId: 'main',
              lensFacing: CameraLensFacing.back,
              focalLengthMm: 6.8,
              sensorWidthMm: 9.8,
              sensorHeightMm: 7.35,
              pixelWidth: 8160,
              pixelHeight: 6144,
              equivalentFocalMm: 24.0,
              minFocusDistanceDiopters: 6.5,
            ),
            PhysicalCameraSpec(
              cameraId: 'tele',
              lensFacing: CameraLensFacing.back,
              focalLengthMm: 18.0,
              sensorWidthMm: 5.4,
              sensorHeightMm: 4.05,
              pixelWidth: 8000,
              pixelHeight: 6000,
              equivalentFocalMm: 120.0,
              minFocusDistanceDiopters: 1.25,
            ),
          ],
        );
        final container = createTestContainer();
        addTearDown(container.dispose);
        final state = container
            .read(filmicStudioControllerProvider)
            .copyWith(
              hardwareCapabilities: rearCaps,
              availablePhysicalCameras: const <PhysicalCamera>[
                PhysicalCamera(
                  cameraId: 'uw',
                  focalLengthMm: 2.2,
                  sensorWidthMm: 6.17,
                  sensorHeightMm: 4.55,
                  pixelWidth: 4000,
                  pixelHeight: 3000,
                ),
                PhysicalCamera(
                  cameraId: 'main',
                  focalLengthMm: 6.8,
                  sensorWidthMm: 9.8,
                  sensorHeightMm: 7.35,
                  pixelWidth: 8160,
                  pixelHeight: 6144,
                ),
                PhysicalCamera(
                  cameraId: 'tele',
                  focalLengthMm: 18.0,
                  sensorWidthMm: 5.4,
                  sensorHeightMm: 4.05,
                  pixelWidth: 8000,
                  pixelHeight: 6000,
                ),
              ],
            );

        final mainPlan = state.resolveCloseFocusHandoffPlan(
          'main',
          focusDistanceM: 0.12,
          sensorDiopters: 8.3,
        );
        expect(mainPlan, isNotNull);
        expect(mainPlan!.targetStop.physicalCameraId, 'uw');
        expect(mainPlan.isTeleCloseFocus, isFalse);
        expect(mainPlan.shouldEnter, isTrue);

        final telePlan = state.resolveCloseFocusHandoffPlan(
          'tele',
          focusDistanceM: 0.80,
          sensorDiopters: 1.20,
        );
        expect(telePlan, isNotNull);
        expect(telePlan!.targetStop.physicalCameraId, 'main');
        expect(telePlan.isTeleCloseFocus, isTrue);
        expect(telePlan.shouldEnter, isTrue);

        // Thin-lens DoF delegates directly to Rust `computeThinLensDof`.
        final dofFinite = DepthOfFieldZone.computeForSensor(
          focusDistanceM: 2.0,
          apertureFNumber: 2.0,
          focalLengthMm: 35.0,
          sensorWidthMm: 36.0,
          sensorHeightMm: 24.0,
        );
        final rustDof = bridge.computeThinLensDof(
          focalLengthMm: 35.0,
          apertureFNumber: 2.0,
          focusDistanceM: 2.0,
          sensorWidthMm: 36.0,
          sensorHeightMm: 24.0,
        );
        expect(dofFinite.nearLimitM, closeTo(rustDof.nearLimitM, 1e-6));
        expect(dofFinite.farLimitM, closeTo(rustDof.farLimitM, 1e-6));
        expect(
          dofFinite.hyperfocalDistanceM,
          closeTo(rustDof.hyperfocalDistanceM, 1e-6),
        );

        final dofInf = DepthOfFieldZone.computeForSensor(
          focusDistanceM: double.infinity,
          apertureFNumber: 2.0,
          focalLengthMm: 35.0,
          sensorWidthMm: 36.0,
          sensorHeightMm: 24.0,
        );
        expect(dofInf.farLimitM.isInfinite, isTrue);
      },
    );

    test('7. 3D IMU complementary orientation filter steps cleanly in Rust', () {
      const initial = ImuOrientationState(
        initialized: false,
        rollDeg: 0.0,
        pitchDeg: 0.0,
        gyroMotionMagnitudeRadS: 0.0,
        filteredGravityX: 0.0,
        filteredGravityY: -1.0,
        filteredGravityZ: 0.0,
      );
      final seeded = bridge.stepImuOrientationFilter(
        prev: initial,
        sample: const ImuSampleInput(
          accelX: 0.0,
          accelY: -1.0,
          accelZ: 0.0,
          gyroXRadS: 0.0,
          gyroYRadS: 0.0,
          gyroZRadS: 0.0,
          dtSeconds: 0.016,
          complementaryAlpha: AppConstants.defaultImuComplementaryAlpha,
        ),
      );
      expect(seeded.initialized, isTrue);
      expect(seeded.rollDeg, closeTo(0.0, 1e-4));
      expect(seeded.pitchDeg, closeTo(0.0, 1e-4));

      // Small micro-tremor tilt with gyro rotation updates roll & motion norm.
      final stepped = bridge.stepImuOrientationFilter(
        prev: seeded,
        sample: const ImuSampleInput(
          accelX: 0.05,
          accelY: -0.9987,
          accelZ: 0.0,
          gyroXRadS: 0.1,
          gyroYRadS: 0.2,
          gyroZRadS: 0.5,
          dtSeconds: 0.05,
          complementaryAlpha: AppConstants.defaultImuComplementaryAlpha,
        ),
      );
      expect(stepped.rollDeg, greaterThan(0.5));
      expect(stepped.gyroMotionMagnitudeRadS, closeTo(0.5477, 1e-3));
      expect(stepped.filteredGravityX, greaterThan(0.0));
      expect(stepped.filteredGravityX, lessThan(0.05));
    });

    test('8. describeRecipeEditDelta delegates exhaustively to Rust', () {
      final base = bridge.defaultRecipe();
      expect(
        describeRecipeEditDelta(base, base.copyWith(exposureCompensation: 1.0)),
        equals('Exposure +1.0 EV'),
      );
      expect(
        describeRecipeEditDelta(base, base.copyWith(temperature: 6800.0)),
        equals('Temp 6800K'),
      );
      expect(
        describeRecipeEditDelta(base, base.copyWith(grainAmount: 0.45)),
        equals('Grain Strength 45%'),
      );
      expect(
        describeRecipeEditDelta(
          base,
          base.copyWith(exposureCompensation: 1.0),
          explicitLabel: 'Custom Override',
        ),
        equals('Custom Override'),
      );
    });

    test(
      '9. Film Sim extract/apply, push/pull stops, and mono Wratten filter delegate to Rust',
      () async {
        final rawShot = bridge.defaultRecipe().copyWith(
          name: 'Shot RAW',
          exposureCompensation: 1.3,
          defaultExposureEv: 0.0,
          temperature: 4300.0,
          tint: 12.0,
          shadowLift: 0.25,
          highlightRolloff: 0.35,
          grainAmount: 0.42,
          contrast: 1.18,
          falseColorEnabled: true,
        );
        final extracted = rawShot.extractFilmSim();
        expect(extracted.grainAmount, closeTo(0.42, 1e-5));
        expect(extracted.shadowLift, closeTo(0.0, 1e-5));
        expect(extracted.highlightRolloff, closeTo(0.0, 1e-5));
        expect(extracted.falseColorEnabled, isFalse);

        final chrome = bridge.presetForStock(FilmStockId.chrome64).recipe;
        final applied = chrome.applyFilmSimPreservingRawDevelop(rawShot);
        expect(applied.exposureCompensation, closeTo(1.3, 1e-5));
        expect(applied.temperature, closeTo(4300.0, 1e-5));
        expect(applied.shadowLift, closeTo(0.25, 1e-5));
        expect(applied.contrast, closeTo(chrome.contrast, 1e-5));

        final pushed1 = FilmPushPullStop.push1.applyToBaseRecipe(chrome);
        final pushedHalf = bridge.applyFilmPushPullStops(
          recipe: chrome,
          deltaStops: 0.5,
        );
        expect(
          pushed1.exposureCompensation,
          closeTo(chrome.exposureCompensation + 0.60, 1e-4),
        );
        expect(
          pushedHalf.exposureCompensation,
          closeTo(chrome.exposureCompensation + 0.30, 1e-4),
        );

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectFilmStock(FilmStockId.classicBw);
        final monoBaseline = List<double>.from(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .colorMatrix,
        );
        controller.setMonoContrastFilter(MonoContrastGlassFilter.red);
        final withRed = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(withRed.monoContrastFilter, MonoContrastFilter.red);
        expect(withRed.colorMatrix, equals(monoBaseline));

        controller.setMonoContrastFilter(MonoContrastGlassFilter.none);
        final cleared = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(cleared.monoContrastFilter, MonoContrastFilter.none);
        expect(cleared.colorMatrix, equals(monoBaseline));
      },
    );

    test('10. Video colr box & Rust XMP sidecar builder work end-to-end', () {
      const expectedNclxBySource =
          <
            HardwareLogSource,
            ({int primaries, int transfer, int matrix, int rangeFlag})
          >{
            HardwareLogSource.hlg10: (
              primaries: 9,
              transfer: 18,
              matrix: 9,
              rangeFlag: 0x00,
            ),
            HardwareLogSource.filmicLogFromRaw: (
              primaries: 2,
              transfer: 2,
              matrix: 2,
              rangeFlag: 0x80,
            ),
            HardwareLogSource.appleLog: (
              primaries: 9,
              transfer: 2,
              matrix: 9,
              rangeFlag: 0x80,
            ),
          };
      for (final entry in expectedNclxBySource.entries) {
        final colr = buildMp4ColrBox10Bit(entry.key);
        final bridgeColr = bridge.build10BitMp4ColrBox(source: entry.key);
        expect(colr, equals(bridgeColr));
        expect(colr.length, 19);
        expect(String.fromCharCodes(colr.sublist(4, 8)), 'colr');
        expect(String.fromCharCodes(colr.sublist(8, 12)), 'nclx');
        expect((colr[12] << 8) | colr[13], entry.value.primaries);
        expect((colr[14] << 8) | colr[15], entry.value.transfer);
        expect((colr[16] << 8) | colr[17], entry.value.matrix);
        expect(colr[18], entry.value.rangeFlag);
      }
      expect(
        () => buildMp4ColrBox10Bit(HardwareLogSource.none),
        throwsStateError,
      );
      expect(
        () => buildMp4ColrBox10Bit(HardwareLogSource.hlg10, bitDepth: 8),
        throwsStateError,
      );

      final xmp = buildVideoRecipeXmpSidecar(
        recipeJson: '{"name":"A & <B> \\"C\\""}',
        logSource: HardwareLogSource.filmicLogFromRaw,
        width: 3840,
        height: 2160,
        fps: 24,
        bitDepth: 10,
        gps: const GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
          altitudeM: _zurichAltM,
        ),
      );
      expect(xmp, contains('filmic:LogSource="filmicLogFromRaw"'));
      expect(xmp, contains('filmic:BitDepth="10"'));
      expect(xmp, contains('&amp; &lt;B&gt;'));
      expect(xmp, contains('filmic:GpsIso6709="+47.376900+008.541700+408.0/"'));

      expect(
        () => buildVideoRecipeXmpSidecar(
          recipeJson: '{}',
          logSource: HardwareLogSource.hlg10,
          width: 1920,
          height: 1080,
          fps: 24,
          bitDepth: 8,
        ),
        throwsStateError,
      );
    });

    test('11. GPS DMS, DMS with altitude, and ISO-6709 delegate to Rust', () {
      const zurich = GpsCoordinates(
        latitudeDeg: _zurichLat,
        longitudeDeg: _zurichLon,
        altitudeM: _zurichAltM,
      );
      expect(formatGpsDms(zurich), equals('47°22\'37"N 8°32\'30"E 408m'));
      expect(
        formatGpsDmsWithAltitude(latitude: 12.999999, longitude: 0.0),
        equals('13°0\'0"N 0°0\'0"E'),
      );
      expect(formatGpsIso6709(zurich), equals('+47.376900+008.541700+408.0/'));
      expect(
        bridge.formatGpsDms(latitude: 47.376389, longitude: 8.548056),
        equals('47°22\'35"N 8°32\'53"E'),
      );
    });

    test(
      'Step 3. Custom .cube LUT file import offloads parsing off UI thread',
      () async {
        final tempDir = await Directory.systemTemp.createTemp('s67_cube_lut_');
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final cubeFile = File('${tempDir.path}/offload_test.cube')
          ..writeAsStringSync(_valid2x2CubeLut());

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        final summary = await controller.saveAndApplyCustomCubeLutFromFile(
          cubeFile.path,
        );
        expect(summary, isNotNull);
        expect(summary!.title, 'S67 Offload Test');
        expect(summary.dimension, 2);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .customLutSummary
              ?.title,
          'S67 Offload Test',
        );

        final cleared = await controller.importCustomCubeLutAsync('');
        expect(cleared, isNotNull);
        expect(cleared!.latticePoints, 0);
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNull,
        );
      },
    );
  });
}
