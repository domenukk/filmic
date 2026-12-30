import 'dart:async';
import 'dart:typed_data';

import 'package:filmic/main.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/core/utils/error_sanitizer.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size sidewaysPortraitPhoneWindow = Size(430.0, 932.0);
const Duration sidewaysOrientationSettleDelay = Duration(milliseconds: 300);
const int sidewaysPreviewW = 96;
const int sidewaysPreviewH = 64;
const int _rgbChannels = 3;
const int _midGrayByte = 128;
const double sidewaysGravityEarth = 9.81;
const double _minSidewaysAreaRatio = 1.4;
const double _swipeFlingSpeedPxPerSec = 900.0;
const double _swipeFlingOffsetPx = 220.0;
const double _velocitySampleDx = 180.0;
const double _velocitySampleDy = -420.0;
const String _timeoutErrorCode = 'TIMEOUT';
const String _timeoutErrorDetail = 'RAW_SENSOR: 0/1 images, 1/1 results';

class GravityAndErrorCameraDriver implements HardwareCameraDriver {
  GravityAndErrorCameraDriver({this.captureFailure, this.landscapeBmpBytes});

  final HardwareCaptureFailedException? captureFailure;
  final Uint8List? landscapeBmpBytes;
  final StreamController<GravityVector> gravity =
      StreamController<GravityVector>.broadcast();

  static final CapturedRgbCameraFrame _preview = CapturedRgbCameraFrame(
    width: sidewaysPreviewW,
    height: sidewaysPreviewH,
    rgbBytes: Uint8List(sidewaysPreviewW * sidewaysPreviewH * _rgbChannels)
      ..fillRange(
        0,
        sidewaysPreviewW * sidewaysPreviewH * _rgbChannels,
        _midGrayByte,
      ),
  );

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: 'cam_main',
    deviceMake: 'Google',
    deviceModel: 'Pixel Test',
    cfaPattern: 'RGGB',
    sensorWidth: 4000,
    sensorHeight: 3000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.standard,
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _caps;

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => _preview;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi(
        (controller) => controller.add(_preview),
      );

  @override
  Stream<GravityVector> gravityVectors() => gravity.stream;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final failure = captureFailure;
    if (failure != null) {
      throw failure;
    }
    final bytes = landscapeBmpBytes;
    if (bytes != null) {
      return HardwareCameraPhotoPayload(
        tier: HardwareCameraCaptureTier.hardwareJpegFallback,
        width: sidewaysPreviewW,
        height: sidewaysPreviewH,
        deviceMake: 'Google',
        deviceModel: 'Pixel Test',
        negatives: <CapturedNegative>[
          InMemoryNegative(bytes: bytes, kind: NegativeKind.jpeg),
        ],
        sensorOrientation: SensorMountOrientation.deg90,
        lensFacing: CameraLensFacing.back,
      );
    }
    return null;
  }

  @override
  void stopLiveStream() {}

  Future<void> dispose() => gravity.close();
}

Future<ProviderContainer> pumpPortraitStudioForSidewaysTest(
  WidgetTester tester, {
  required GravityAndErrorCameraDriver driver,
  CaptureQueueService? captureQueue,
}) async {
  tester.view.physicalSize = sidewaysPortraitPhoneWindow;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final cameraService = CrossPlatformCameraService(driverOverride: driver);
  final container = ProviderContainer(
    overrides: <Override>[
      storageOverride(createTestStorageLocations()),
      crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
      if (captureQueue != null)
        captureQueueServiceProvider.overrideWithValue(captureQueue),
    ],
  );
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pumpAndSettle();
  return container;
}

Rect _findRenderedPhotoRect(WidgetTester tester) {
  final finder = find.descendant(
    of: find.byType(ViewfinderCanvas),
    matching: find.byType(AspectRatio),
  );
  expect(finder, findsWidgets);
  return tester.getRect(finder.first);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Sideways gallery math & orientation mapping', () {
    test('CaptureOrientationUiX maps sideways quarter turns consistently', () {
      expect(CaptureOrientation.deg0.sidewaysGalleryQuarterTurns, 0);
      expect(CaptureOrientation.deg90.sidewaysGalleryQuarterTurns, -1);
      expect(CaptureOrientation.deg180.sidewaysGalleryQuarterTurns, 0);
      expect(CaptureOrientation.deg270.sidewaysGalleryQuarterTurns, 1);
    });

    test(
      'rotateGlobalVectorToLocal maps global fling velocity into local frame',
      () {
        const global = Offset(_velocitySampleDx, _velocitySampleDy);
        expect(
          DarkroomOneToOneLoupeGestureSpec.rotateGlobalVectorToLocal(global, 0),
          global,
        );
        expect(
          DarkroomOneToOneLoupeGestureSpec.rotateGlobalVectorToLocal(global, 1),
          const Offset(_velocitySampleDy, -_velocitySampleDx),
        );
        expect(
          DarkroomOneToOneLoupeGestureSpec.rotateGlobalVectorToLocal(
            global,
            -1,
          ),
          const Offset(-_velocitySampleDy, _velocitySampleDx),
        );
        expect(
          DarkroomOneToOneLoupeGestureSpec.rotateGlobalVectorToLocal(global, 2),
          const Offset(-_velocitySampleDx, -_velocitySampleDy),
        );
      },
    );
  });

  group('FilmicErrorSanitizer cause preservation', () {
    test('is idempotent on HardwareCaptureFailedException messages', () {
      const exception = HardwareCaptureFailedException(
        code: _timeoutErrorCode,
        message: _timeoutErrorDetail,
      );
      final firstPass = FilmicErrorSanitizer.sanitize(exception);
      final secondPass = FilmicErrorSanitizer.sanitize(firstPass);
      expect(firstPass, contains(_timeoutErrorCode));
      expect(firstPass, contains(_timeoutErrorDetail));
      expect(secondPass, equals(firstPass));
    });

    test('collapses bare generic capture failures but keeps detailed ones', () {
      expect(
        FilmicErrorSanitizer.sanitize('CAPTURE_FAILED'),
        equals('Capture failed.'),
      );
      expect(
        FilmicErrorSanitizer.sanitize('Failed to capture photo'),
        equals('Capture failed.'),
      );
      expect(
        FilmicErrorSanitizer.sanitize(
          'RAW_SENSOR capture failed (HAL capture error): session closed',
        ),
        contains('HAL capture error'),
      );
    });

    test('formats storage-full and TimeoutException errors cleanly', () {
      expect(
        FilmicErrorSanitizer.sanitize(
          'FileSystemException: No space left on device (OS Error: ENOSPC)',
        ),
        equals(StringConstants.captureErrorStorageFullMessage),
      );
      expect(
        FilmicErrorSanitizer.sanitize(
          const HardwareCaptureFailedException(
            code: 'CACHE_WRITE_FAILED',
            message: 'write failed: ENOSPC',
          ),
        ),
        equals(StringConstants.captureErrorStorageFullMessage),
      );
      expect(
        FilmicErrorSanitizer.sanitize(
          'TimeoutException after 0:00:05.000000: RAW frame wait',
        ),
        contains(StringConstants.captureErrorTimedOutMessage),
      );
    });
  });

  group('Darkroom sideways rotation & enlargement on portrait phones', () {
    testWidgets(
      'rotates photo sideways, collapses bottom chrome, and grows rendered area on deg90/deg270',
      (tester) async {
        const bridge = FilmicBridgeService();
        final landscapeFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: sidewaysPreviewW,
          height: sidewaysPreviewH,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: 200,
          shutterSpeedS: 1 / 125,
          focusDistanceM: 1.2,
          timeSec: 0,
          useBayerRawPipeline: false,
        );
        final driver = GravityAndErrorCameraDriver(
          landscapeBmpBytes: landscapeFrame.ungradedBmpBytes,
        );
        addTearDown(driver.dispose);

        final container = await pumpPortraitStudioForSidewaysTest(
          tester,
          driver: driver,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        final rotBoxFinder = find.byKey(
          DarkroomSidewaysRotationStage.rotationBoxKey,
        );
        expect(rotBoxFinder, findsOneWidget);
        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, 0);
        expect(
          find.byKey(const Key('film_roll_contact_sheet')),
          findsOneWidget,
        );

        final portraitRect = _findRenderedPhotoRect(tester);
        final portraitArea = portraitRect.width * portraitRect.height;
        expect(portraitRect.width, greaterThan(portraitRect.height));

        // Tilt phone sideways (left edge up -> CaptureOrientation.deg90 -> -1).
        controller.updateGravity(
          const GravityVector(
            x: sidewaysGravityEarth,
            y: 0.0,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        await tester.pump(sidewaysOrientationSettleDelay);
        await tester.pumpAndSettle();

        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, -1);
        expect(
          find.byKey(const Key('film_roll_contact_sheet')),
          findsOneWidget,
        );

        final deg90Rect = _findRenderedPhotoRect(tester);
        final deg90Area = deg90Rect.width * deg90Rect.height;
        expect(
          deg90Rect.height,
          greaterThan(deg90Rect.width),
          reason:
              'Landscape photo rotated 90° on portrait screen is taller than wide',
        );
        expect(
          deg90Area,
          greaterThan(portraitArea * _minSidewaysAreaRatio),
          reason:
              'Sideways photo should enlarge significantly once chrome collapses',
        );

        // Tilt to the opposite landscape side (right edge up -> deg270 -> +1).
        controller.updateGravity(
          const GravityVector(
            x: -sidewaysGravityEarth,
            y: 0.0,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        await tester.pump(sidewaysOrientationSettleDelay);
        await tester.pumpAndSettle();

        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, 1);
        final deg270Rect = _findRenderedPhotoRect(tester);
        expect(deg270Rect.height, greaterThan(deg270Rect.width));
        expect(
          deg270Rect.width * deg270Rect.height,
          greaterThan(portraitArea * _minSidewaysAreaRatio),
        );

        // Return to portrait upright -> restores chrome & quarterTurns == 0.
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: sidewaysGravityEarth,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        await tester.pump(sidewaysOrientationSettleDelay);
        await tester.pumpAndSettle();

        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, 0);
        expect(
          find.byKey(const Key('film_roll_contact_sheet')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'preserves sideways rotation across side-docked drawers, rotated Overlay menus, and Film Lab Done round-trip',
      (tester) async {
        const bridge = FilmicBridgeService();
        final landscapeFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: sidewaysPreviewW,
          height: sidewaysPreviewH,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: 200,
          shutterSpeedS: 1 / 125,
          focusDistanceM: 1.2,
          timeSec: 0,
          useBayerRawPipeline: false,
        );
        final driver = GravityAndErrorCameraDriver(
          landscapeBmpBytes: landscapeFrame.ungradedBmpBytes,
        );
        addTearDown(driver.dispose);

        final container = await pumpPortraitStudioForSidewaysTest(
          tester,
          driver: driver,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        controller.updateGravity(
          const GravityVector(
            x: sidewaysGravityEarth,
            y: 0.0,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        await tester.pump(sidewaysOrientationSettleDelay);
        await tester.pumpAndSettle();

        final rotBoxFinder = find.byKey(
          DarkroomSidewaysRotationStage.rotationBoxKey,
        );
        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, -1);

        // Opening Info docks on the right inside darkroom_tablet_split_layout while keeping quarterTurns == -1.
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pumpAndSettle();
        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, -1);
        expect(
          find.byKey(const Key('darkroom_tablet_split_layout')),
          findsOneWidget,
        );
        expect(tester.takeException(), isNull);

        // Capture a 2nd frame so Double Exposure is offered, then verify More menu mounts inside rotated Overlay.wrap.
        await tester.runAsync(controller.triggerShutterCapture);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('darkroom_more_button')));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const Key('darkroom_toggle_composite_button')),
        );
        await tester.pumpAndSettle();
        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, -1);

        // Composite blend mode MenuAnchor opens inside rotated Overlay.wrap!
        await tester.tap(
          find.byKey(const Key('darkroom_composite_blend_mode_button')),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('composite_blend_item_screen')));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        // Tapping Edit transitions seamlessly into sideways-rotated FilmLabWorkspace!
        await tester.tap(
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, -1);
        expect(
          find.byKey(const Key('film_lab_tablet_split_layout')),
          findsOneWidget,
        );

        // Tapping Done commits edits and returns directly to sideways Darkroom!
        await tester.tap(find.byKey(const Key('film_lab_photo_done_button')));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );
        expect(tester.widget<RotatedBox>(rotBoxFinder).quarterTurns, -1);
      },
    );

    testWidgets('swiping sideways in rotated gallery switches frames cleanly', (
      tester,
    ) async {
      const bridge = FilmicBridgeService();
      final landscapeFrame = bridge.renderSimulatedViewfinderFrame(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: sidewaysPreviewW,
        height: sidewaysPreviewH,
        recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
        stockId: FilmStockId.chrome64,
        iso: 200,
        shutterSpeedS: 1 / 125,
        focusDistanceM: 1.2,
        timeSec: 0,
        useBayerRawPipeline: false,
      );
      final driver = GravityAndErrorCameraDriver(
        landscapeBmpBytes: landscapeFrame.ungradedBmpBytes,
      );
      addTearDown(driver.dispose);

      final container = await pumpPortraitStudioForSidewaysTest(
        tester,
        driver: driver,
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      await controller.triggerShutterCapture();
      await tester.pumpAndSettle();
      await controller.triggerShutterCapture();
      await tester.pumpAndSettle();

      controller.selectWorkspace(WorkspaceTab.darkroom);
      await tester.pumpAndSettle();
      final initialId = container
          .read(filmicStudioControllerProvider)
          .selectedCapture
          ?.id;
      expect(initialId, isNotNull);

      // Rotate phone to deg270 (quarterTurns == +1: local +x is screen +y).
      controller.updateGravity(
        const GravityVector(
          x: -sidewaysGravityEarth,
          y: 0.0,
          z: 0.0,
          source: GravitySource.accelerometer,
        ),
      );
      await tester.pump(sidewaysOrientationSettleDelay);
      await tester.pumpAndSettle();

      // Fling toward screen top (-y) -> local -x -> selects next/adjacent roll item
      // (or +y -> local +x -> selects previous item if on last index).
      final selectedIndex = container
          .read(filmicStudioControllerProvider)
          .selectedCaptureIndex;
      final dy = selectedIndex == 0
          ? -_swipeFlingOffsetPx
          : _swipeFlingOffsetPx;
      await tester.fling(
        find.byKey(const Key('darkroom_loupe_gesture_detector')),
        Offset(0.0, dy),
        _swipeFlingSpeedPxPerSec,
      );
      await tester.pumpAndSettle();

      final afterSwipeId = container
          .read(filmicStudioControllerProvider)
          .selectedCapture
          ?.id;
      expect(afterSwipeId, isNot(equals(initialId)));
    });

    testWidgets(
      'swiping sideways and dismissing in rotated video preview uses rotated local axes',
      (tester) async {
        const bridge = FilmicBridgeService();
        final landscapeFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: sidewaysPreviewW,
          height: sidewaysPreviewH,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: 200,
          shutterSpeedS: 1 / 125,
          focusDistanceM: 1.2,
          timeSec: 0,
          useBayerRawPipeline: false,
        );
        final driver = GravityAndErrorCameraDriver(
          landscapeBmpBytes: landscapeFrame.ungradedBmpBytes,
        );
        addTearDown(driver.dispose);

        final container = await pumpPortraitStudioForSidewaysTest(
          tester,
          driver: driver,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(
            const Duration(seconds: 4),
            droppedFrames: 0,
          );
          await controller.stopVideoCapture();
        });
        await tester.pumpAndSettle();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).selectedRollItem,
          isA<VideoRollItem>(),
        );
        expect(find.byKey(const Key('darkroom_video_clip_card')), findsNothing);
        expect(find.byKey(DarkroomVideoPreview.posterKey), findsOneWidget);

        // Rotate phone to deg270 (quarterTurns == +1):
        // local +x is screen +y, local +y is screen -x.
        controller.updateGravity(
          const GravityVector(
            x: -sidewaysGravityEarth,
            y: 0.0,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        await tester.pump(sidewaysOrientationSettleDelay);
        await tester.pumpAndSettle();

        expect(find.byKey(const Key('darkroom_video_clip_card')), findsNothing);
        expect(find.byKey(DarkroomVideoPreview.posterKey), findsOneWidget);

        // Local horizontal swipe left (screen -y) must switch from video to photo.
        await tester.fling(
          find.byKey(DarkroomVideoPreview.posterKey),
          const Offset(0.0, -_swipeFlingOffsetPx),
          _swipeFlingSpeedPxPerSec,
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).selectedRollItem,
          isA<PhotoRollItem>(),
        );

        // Return to the video clip and swipe locally down (screen -x) to dismiss.
        controller.selectPreviousRollItem();
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).selectedRollItem,
          isA<VideoRollItem>(),
        );

        await tester.fling(
          find.byKey(DarkroomVideoPreview.posterKey),
          const Offset(-_swipeFlingOffsetPx, 0.0),
          _swipeFlingSpeedPxPerSec,
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          WorkspaceTab.viewfinder,
        );
        // Drain viewfinder horizon settle timer before widget teardown.
        await tester.pump(const Duration(seconds: 1));
        await tester.pumpAndSettle();
      },
    );
  });
}
