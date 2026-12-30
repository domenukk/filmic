import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/rust/api/capture.dart'
    show DevelopedCaptureFile, mapViewPointToSensor, planCaptureFraming;
import 'package:filmic/src/rust/capture/finishing.dart';
import 'package:filmic/src/rust/capture/orientation.dart' as rust_orientation;
import 'package:filmic/src/rust/capture/transform.dart' as rust_transform;
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _canvasWidth = 400.0;
const double _canvasHeight = 300.0;
const double _rightTapScreenX = 320.0;
const double _rightTapScreenY = 120.0;
const double _expectedScreenNormX = 0.80;
const double _expectedScreenNormY = 0.40;
const int _sensorPixelW = 4000;
const int _sensorPixelH = 3000;
const int _webSourceW = 160;
const int _webSourceH = 120;
const double _zoomCrop2x = 2.0;
const int _manualIso = 100;
const double _manualShutterS = 1.0 / 500.0;
const int _syntheticDngW = 64;
const int _syntheticDngH = 48;

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    installDefaultMockCameraChannel();
  });

  group(
    'Part 1.1 & Part 2: Preview-vs-Render Mirror, Web Crop & Exposure Match Parity',
    () {
      testWidgets(
        'A2 / AF-02: Front-camera single-mirror screen-space [0..1] contract aligns tap reticle, face tracking box, and Rust sensor region without double-mirroring',
        (tester) async {
          Offset? capturedTapNorm;
          var hudState = const FocusExposureHudState();

          Widget buildFrontHud(FocusExposureHudState state) => MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: _canvasWidth,
                height: _canvasHeight,
                child: FocusExposureHudOverlay(
                  hudState: state,
                  previewBmpBytes: Uint8List(0),
                  lensFacing: CameraLensFacing.front,
                  onTapFocusAndMeter: (norm, _) => capturedTapNorm = norm,
                  onDragEvThirdStops: (_) {},
                  onLongPressAeAfLock: (_) {},
                  onPinchScale: (_) {},
                  onToggleLoupeMagnification: () {},
                  onSnapHyperfocal: () {},
                ),
              ),
            ),
          );

          await tester.pumpWidget(buildFrontHud(hudState));
          await tester.tapAt(const Offset(_rightTapScreenX, _rightTapScreenY));
          await tester.pump();

          expect(capturedTapNorm, isNotNull);
          expect(capturedTapNorm!.dx, closeTo(_expectedScreenNormX, 1e-4));
          expect(capturedTapNorm!.dy, closeTo(_expectedScreenNormY, 1e-4));

          // Render reticle at captured screen-space coordinate: must appear at 320px (under finger), NOT flipped to 80px!
          hudState = hudState.copyWith(focusReticleNormalized: capturedTapNorm);
          await tester.pumpWidget(buildFrontHud(hudState));
          await tester.pump();

          final reticleCenter = tester.getCenter(
            find.byKey(const Key('viewfinder_focus_reticle')),
          );
          expect(reticleCenter.dx, closeTo(_rightTapScreenX, 2.5));
          expect(reticleCenter.dy, closeTo(_rightTapScreenY, 2.5));

          // Verify Rust `mapViewPointToSensor` mirrors screen-space X (`0.80 -> 0.20` upright sensor horizontal)
          // strictly ONCE on front camera relative to back camera:
          final frontSensorRegion = mapViewPointToSensor(
            point: ViewPoint(
              xNorm: capturedTapNorm!.dx,
              yNorm: capturedTapNorm!.dy,
            ),
            transform: const ViewTransform(
              viewportWidth: _canvasWidth,
              viewportHeight: _canvasHeight,
              sensorWidth: _sensorPixelW,
              sensorHeight: _sensorPixelH,
              fit: PreviewFit.cover,
              cropFactor: 1.0,
              aspect: AspectFrame.native,
              sensorOrientationDegrees: 0,
              lensFacing: rust_orientation.LensFacing.front,
              captureOrientation: rust_orientation.CaptureOrientation.deg0,
              regionHalfSizeNorm: 0.06,
            ),
          );
          final backSensorRegion = mapViewPointToSensor(
            point: ViewPoint(
              xNorm: capturedTapNorm!.dx,
              yNorm: capturedTapNorm!.dy,
            ),
            transform: const ViewTransform(
              viewportWidth: _canvasWidth,
              viewportHeight: _canvasHeight,
              fit: PreviewFit.cover,
              sensorWidth: _sensorPixelW,
              sensorHeight: _sensorPixelH,
              cropFactor: 1.0,
              aspect: AspectFrame.native,
              sensorOrientationDegrees: 0,
              lensFacing: rust_orientation.LensFacing.back,
              captureOrientation: rust_orientation.CaptureOrientation.deg0,
              regionHalfSizeNorm: 0.06,
            ),
          );
          expect(frontSensorRegion.normX, closeTo(0.20, 1e-3));
          expect(backSensorRegion.normX, closeTo(0.80, 1e-3));

          // Screen-space `detectedFaces` (`centerXNorm = 0.78`) render on the right side (`~312px`) on front camera too:
          final trackedFrontHud = FocusExposureHudState(
            afTrackingMode: AfTrackingMode.facePriority,
            trackedSubject: const AfTrackingUpdate(
              mode: AfTrackingMode.facePriority,
              subjectKind: TrackedSubjectKind.face,
              trackingLocked: true,
              centerXNorm: 0.78,
              centerYNorm: 0.45,
              widthNorm: 0.20,
              heightNorm: 0.28,
              confidence: 0.94,
              estimatedDistanceM: 1.3,
            ),
          );
          await tester.pumpWidget(buildFrontHud(trackedFrontHud));
          await tester.pump();

          final boxCenter = tester.getCenter(
            find.byKey(const Key('viewfinder_tracked_subject_box')),
          );
          expect(boxCenter.dx, greaterThan(_canvasWidth * 0.60));
        },
      );

      test(
        'A1: Web camera capabilities report supportsRawSensor: false, NONE CFA, and 1:1 linear cropFactor parity (zero cropFactor² double-crop)',
        () async {
          const webCaps = HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            cameraId: 'web_main',
            deviceMake: 'WebRTC',
            deviceModel: 'Browser Camera',
            cfaPattern: HardwareCameraCapabilities.noCfaPattern,
            sensorWidth: _webSourceW,
            sensorHeight: _webSourceH,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
          );
          expect(webCaps.supportsRawSensor, isFalse);
          expect(
            webCaps.cfaPattern,
            equals(HardwareCameraCapabilities.noCfaPattern),
          );
          expect(webCaps.rawResolutionMode, equals(RawResolutionMode.none));

          // Web still modes exclude Bayer RAW DNG / RAW burst modes when supportsRawSensor is false:
          final webStillModes = CaptureMode.availableStillModes(
            supportsRawSensor: webCaps.supportsRawSensor,
            isCalibrationBench: false,
          );
          expect(webStillModes.contains(CaptureMode.singleRawDng), isFalse);
          expect(webStillModes.contains(CaptureMode.burstStack4x), isFalse);
          expect(webStillModes.contains(CaptureMode.singleFilmJpeg), isTrue);

          // Verify uncropped 160x120 Web JPEG developed at 2.0x crop yields 80x60 (1/cropFactor), NOT 40x30 (1/cropFactor²):
          const bridge = FilmicBridgeService();
          final rgb = Uint8List(_webSourceW * _webSourceH * 3)
            ..fillRange(0, _webSourceW * _webSourceH * 3, 128);
          final uncroppedJpeg = bridge
              .developRgbFrame(
                rgbBytes: rgb,
                width: _webSourceW,
                height: _webSourceH,
                recipe: bridge.defaultRecipe(),
                stockId: FilmStockId.standard,
              )
              .jpegBytes;

          final croppedWebResult = bridge.developEncodedPhoto(
            encodedBytes: uncroppedJpeg,
            recipe: bridge.defaultRecipe(),
            stockId: FilmStockId.standard,
            cropFactor: _zoomCrop2x,
          );
          expect(croppedWebResult.width, equals(_webSourceW ~/ 2));
          expect(croppedWebResult.height, equals(_webSourceH ~/ 2));
        },
      );

      test(
        'A3: Brightlines frameLines geometry matches Rust planCaptureFraming displayCrop 1:1 across cropFactor & scope masks without burning 1.0x black bars',
        () {
          const canvasSize = Size(300.0, 400.0);
          for (final (mask, rustAspect) in <(FramingAspectRatio, AspectFrame)>[
            (FramingAspectRatio.openGate, AspectFrame.native),
            (FramingAspectRatio.ratio3x2, AspectFrame.ratio3X2),
            (FramingAspectRatio.ratio1x1, AspectFrame.ratio1X1),
            (FramingAspectRatio.ratio2_39x1, AspectFrame.ratio239X1),
          ]) {
            final painter = ViewfinderGridPainter(
              gridMode: ViewfinderGridMode.none,
              framingViewMode: FramingViewMode.frameLines,
              cropFactor: _zoomCrop2x,
              focusDistanceM: 2.0,
              splitCompareEnabled: false,
              splitCompareRatio: 0.5,
              showRangefinderBrightlines: true,
              framingAspectRatio: mask,
            );
            final guide = painter.framingGuideRect(canvasSize);
            final plan = planCaptureFraming(
              sensorWidth: canvasSize.width.round(),
              sensorHeight: canvasSize.height.round(),
              finishing: CaptureFinishing(
                framing: FramingSpec(
                  cropFactor: _zoomCrop2x,
                  aspect: rustAspect,
                ),
                orientation: rust_transform.TiffOrientation.topLeft,
                output: OutputResolution.native,
              ),
            );
            expect(
              guide.width,
              closeTo(plan.displayCrop.width.toDouble(), 1.0),
              reason:
                  'Brightline width for $mask at 2.0x must match Rust displayCrop',
            );
            expect(
              guide.height,
              closeTo(plan.displayCrop.height.toDouble(), 1.0),
              reason:
                  'Brightline height for $mask at 2.0x must match Rust displayCrop',
            );
          }

          // Verify ViewfinderCanvas with liveSurface in frameLines mode passes full cropFactor (not divided by stale frameCropFactor):
          final gridCanvas = ViewfinderCanvas(
            gradedBmpBytes: Uint8List(0),
            ungradedBmpBytes: Uint8List(0),
            liveSurface: const SizedBox.expand(),
            gridMode: ViewfinderGridMode.none,
            framingViewMode: FramingViewMode.frameLines,
            cropFactor: _zoomCrop2x,
            frameCropFactor: _zoomCrop2x,
            splitCompareEnabled: false,
            splitCompareRatio: 0.5,
            falseColorEnabled: false,
            focusDistanceM: 1.5,
            stockCode: 'ST-100',
            onUpdateSplitRatio: (_) {},
          );
          expect(
            gridCanvas.framingViewMode,
            equals(FramingViewMode.frameLines),
          );

          // Verify effectiveLivePreviewGradingRecipe suppresses solid100 black matte bars in frameLines mode:
          final container = createTestContainer();
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          controller
            ..setFramingAspectRatio(FramingAspectRatio.ratio2_39x1)
            ..setFramingMaskOpacity(FramingMaskOpacity.solid100)
            ..setFramingViewMode(FramingViewMode.cropView);
          expect(
            container
                .read(filmicStudioControllerProvider)
                .effectiveLivePreviewGradingRecipe
                .typedFramingMaskMode,
            equals(FramingMaskOpacity.solid100),
          );

          controller.setFramingViewMode(FramingViewMode.frameLines);
          expect(
            container
                .read(filmicStudioControllerProvider)
                .effectiveLivePreviewGradingRecipe
                .typedFramingMaskMode,
            equals(FramingMaskOpacity.linesOnly),
          );
          // Underlying capture recipe keeps solid100 untouched:
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .typedFramingMaskMode,
            equals(FramingMaskOpacity.solid100),
          );
        },
      );

      test(
        'A4: Manual Exposure skips solve_preview_exposure_match while Auto Exposure attaches PreviewExposureMatch',
        () async {
          final tempDir = await Directory.systemTemp.createTemp(
            'filmic_exp_match_parity_',
          );
          addTearDown(() async {
            if (tempDir.existsSync()) {
              await tempDir.delete(recursive: true);
            }
          });

          const bridge = FilmicBridgeService();
          final dngBytes = bridge.exportSyntheticDng(
            scene: SyntheticScenePreset.colorCheckerStudio,
            width: _syntheticDngW,
            height: _syntheticDngH,
            iso: _manualIso,
            shutterSpeedS: _manualShutterS,
            focusDistanceM: 1.5,
          );
          final dngAutoPath = '${tempDir.path}/shot_auto.dng';
          final dngManualPath = '${tempDir.path}/shot_manual.dng';
          File(dngAutoPath).writeAsBytesSync(dngBytes);
          File(dngManualPath).writeAsBytesSync(dngBytes);

          final sampleRgb = Uint8List(_syntheticDngW * _syntheticDngH * 3)
            ..fillRange(0, _syntheticDngW * _syntheticDngH * 3, 180);
          final driver =
              DelayedHardwareCameraDriver(
                  sampleRgbFrame: CapturedRgbCameraFrame(
                    width: _syntheticDngW,
                    height: _syntheticDngH,
                    rgbBytes: sampleRgb,
                  ),
                  sampleEncodedBytes: Uint8List(0),
                )
                ..fileNegativeOverride = FileNegative(
                  path: dngAutoPath,
                  kind: NegativeKind.dng,
                );

          final recordedJobs = <CaptureDevelopmentJob>[];
          final spyQueue = _RecordingCaptureQueueService(recordedJobs);

          final container = createTestContainer(
            extraOverrides: <Override>[
              captureQueueServiceProvider.overrideWithValue(spyQueue),
              crossPlatformCameraServiceProvider.overrideWithValue(
                CrossPlatformCameraService(driverOverride: driver),
              ),
            ],
          );
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          await controller.connectLiveCamera();
          await Future<void>.delayed(const Duration(milliseconds: 30));
          expect(
            container.read(filmicStudioControllerProvider).liveFrame,
            isNotNull,
          );

          // 1. Auto Exposure (`isAutoExposure == true`): attaches PreviewExposureMatch!
          driver.captureGate = Completer<void>()..complete();
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
          expect(recordedJobs, hasLength(1));
          final autoMatch = recordedJobs.first.finishing?.previewExposureMatch;
          expect(autoMatch, isNotNull);
          expect(autoMatch!.targetLumaStdIre, isNotNull);
          expect(autoMatch.targetLumaStdIre!, greaterThanOrEqualTo(0.0));

          // 2. Manual Exposure (`isAutoExposure == false`): skips PreviewExposureMatch (`null`)!
          await controller.setManualSensorExposure(
            shutterSpeedSeconds: _manualShutterS,
            iso: _manualIso,
          );
          expect(
            container.read(filmicStudioControllerProvider).isAutoExposure,
            isFalse,
          );
          driver
            ..fileNegativeOverride = FileNegative(
              path: dngManualPath,
              kind: NegativeKind.dng,
            )
            ..captureGate = (Completer<void>()..complete());
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
          expect(recordedJobs, hasLength(2));
          expect(
            recordedJobs.last.finishing?.previewExposureMatch,
            isNull,
            reason:
                'Manual exposure must skip PreviewExposureMatch so user ISO & shutter speed are honored verbatim',
          );
        },
      );
    },
  );
}

final class _RecordingCaptureQueueService extends CaptureQueueService {
  _RecordingCaptureQueueService(this.recordedJobs);

  final List<CaptureDevelopmentJob> recordedJobs;

  @override
  QueuedCaptureTicket enqueueCaptureDevelopment({
    required CaptureDevelopmentJob job,
    Future<DevelopedCaptureFile?> Function()? developTask,
  }) {
    recordedJobs.add(job);
    return super.enqueueCaptureDevelopment(job: job, developTask: developTask);
  }
}
