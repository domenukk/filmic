import 'dart:async';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/rust/api/capture.dart' as rust_capture;
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'darkroom_sideways_and_capture_errors_test.dart' hide main;

const Duration _originalHoldProbeDelay = Duration(milliseconds: 210);
const Duration _loupeHoldRemainingDelay = Duration(milliseconds: 200);
const Duration _videoRecordDuration = Duration(seconds: 4);
const Duration _errorAutoDismissDelay = Duration(seconds: 5);
const int _altPreviewW = 64;
const int _altPreviewH = 96;
const int _benchIso = 200;
const double _benchShutterDenominator = 125.0;
const double _benchFocusDistanceM = 1.2;
const double _zoomedTestScale = 2.5;
const double _zoomedTestTranslateX = -300.0;
const double _zoomedTestTranslateY = -450.0;
const double _zoomedViewportW = 400.0;
const double _zoomedViewportH = 600.0;
const double _zoomedTouchX = 100.0;
const double _zoomedTouchY = 150.0;
const double _expectedZoomedNorm = 0.4;
const double _normTolerance = 1e-4;
const double _blurSigma = 8.0;
const String _timeoutErrorCode = 'TIMEOUT';
const String _timeoutErrorDetail = 'RAW_SENSOR: 0/1 images, 1/1 results';
const String _queuedFailureDetail = 'DNG decode failed: invalid CFA layout';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Capture failure surfacing & persistent diagnostics', () {
    testWidgets(
      'viewfinder error banner shows exact failure reason and persists in Settings after auto-dismiss',
      (tester) async {
        final driver = GravityAndErrorCameraDriver(
          captureFailure: const HardwareCaptureFailedException(
            code: _timeoutErrorCode,
            message: _timeoutErrorDetail,
          ),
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
        await tester.pump();

        final bannerFinder = find.byKey(
          const Key('viewfinder_capture_error_banner'),
        );
        expect(bannerFinder, findsOneWidget);
        final bannerText = tester
            .widget<Text>(
              find.descendant(of: bannerFinder, matching: find.byType(Text)),
            )
            .data;
        expect(bannerText, isNotNull);
        expect(bannerText, contains(_timeoutErrorCode));
        expect(bannerText, contains(_timeoutErrorDetail));
        expect(bannerText, isNot(equals('Capture failed.')));

        // Wait past the 4-second HUD auto-dismiss timer.
        await tester.pump(_errorAutoDismissDelay);
        await tester.pumpAndSettle();
        expect(bannerFinder, findsNothing);

        // Open Camera Settings -> Last Capture Error must still be visible and dismissible.
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();

        final rowFinder = find.byKey(
          const Key('diagnostics_last_capture_error_row'),
        );
        expect(rowFinder, findsOneWidget);
        expect(find.textContaining(_timeoutErrorDetail), findsOneWidget);

        final dismissFinder = find.byKey(
          const Key('diagnostics_dismiss_last_capture_error'),
        );
        await tester.ensureVisible(dismissFinder);
        await tester.tap(dismissFinder);
        await tester.pumpAndSettle();

        expect(rowFinder, findsNothing);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .lastCaptureFailureMessage,
          isNull,
        );
      },
    );

    testWidgets(
      'queued background development failure preserves underlying error message',
      (tester) async {
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_queued_failure_test_',
        );
        addTearDown(() {
          if (tempDir.existsSync()) {
            tempDir.deleteSync(recursive: true);
          }
        });
        const bridge = FilmicBridgeService();
        final frame = bridge.renderSimulatedViewfinderFrame(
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
        final jpegFile = File('${tempDir.path}/input.jpg')
          ..writeAsBytesSync(frame.ungradedBmpBytes);

        final failingQueue = _FailingCaptureQueueService(
          error: StateError(_queuedFailureDetail),
        );
        addTearDown(failingQueue.dispose);

        final driver = _FileBackedSuccessDriver(jpegFile: jpegFile);
        addTearDown(driver.dispose);

        final container = await pumpPortraitStudioForSidewaysTest(
          tester,
          driver: driver,
          captureQueue: failingQueue,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.lastCaptureFailureMessage, isNotNull);
        expect(state.lastCaptureFailureMessage, contains(_queuedFailureDetail));
        expect(state.lastCaptureFailureMessage, contains('DEVELOP_FAILED'));

        // Drain the 4-second HUD auto-dismiss timer and verify the error stays persisted.
        await tester.pump(_errorAutoDismissDelay);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .lastCaptureFailureMessage,
          contains(_queuedFailureDetail),
        );
      },
    );
  });

  group('Track 2 Darkroom Loupe, Sideways Video Flip-Book & GaplessBmpImage', () {
    test(
      'normalizeTransformedViewportPosition & resolveRenderedImageHorizontalBounds handle zoom and wrappers',
      () {
        const constraints = BoxConstraints.tightFor(
          width: _zoomedViewportW,
          height: _zoomedViewportH,
        );
        final zoomedMatrix = Matrix4.identity()
          ..translate(_zoomedTestTranslateX, _zoomedTestTranslateY)
          ..scale(_zoomedTestScale);
        final norm =
            DarkroomOneToOneLoupeGestureSpec.normalizeTransformedViewportPosition(
              const Offset(_zoomedTouchX, _zoomedTouchY),
              constraints,
              zoomedMatrix,
            );
        expect(norm.dx, closeTo(_expectedZoomedNorm, _normTolerance));
        expect(norm.dy, closeTo(_expectedZoomedNorm, _normTolerance));

        final baseCanvas = ViewfinderCanvas(
          gradedBmpBytes: Uint8List(0),
          ungradedBmpBytes: Uint8List(0),
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: LayoutConstants.unscaledCropFactor,
          frameWidth: _altPreviewW,
          frameHeight: _altPreviewH,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          holdingOriginalCompare: false,
          falseColorEnabled: false,
          focusDistanceM: _benchFocusDistanceM,
          focusSharpnessScore: 0.0,
          stockCode: 'K64',
          stockName: 'Chrome 64',
          framingAspectRatio: FramingAspectRatio.openGate,
          desqueezeFactor: AnamorphicDesqueezeFactor.spherical1_0x,
          onUpdateSplitRatio: (_) {},
        );
        final wrapped = ClipRect(
          child: ImageFiltered(
            imageFilter: ui.ImageFilter.blur(
              sigmaX: _blurSigma,
              sigmaY: _blurSigma,
            ),
            child: Stack(
              fit: StackFit.expand,
              children: <Widget>[baseCanvas, const SizedBox.shrink()],
            ),
          ),
        );
        const wideConstraints = BoxConstraints.tightFor(
          width: _zoomedViewportH,
          height: _zoomedViewportW,
        );
        final (
          directLeft,
          directWidth,
        ) = DarkroomOneToOneLoupeGestureSpec.resolveRenderedImageHorizontalBounds(
          wideConstraints,
          baseCanvas,
        );
        final (
          wrappedLeft,
          wrappedWidth,
        ) = DarkroomOneToOneLoupeGestureSpec.resolveRenderedImageHorizontalBounds(
          wideConstraints,
          wrapped,
        );
        expect(wrappedWidth, lessThan(_zoomedViewportH));
        expect(wrappedLeft, closeTo(directLeft, _normTolerance));
        expect(wrappedWidth, closeTo(directWidth, _normTolerance));
      },
    );

    testWidgets(
      '1:1 Loupe clears holdingOriginalCompare at 350ms and inspects the graded image',
      (tester) async {
        const bridge = FilmicBridgeService();
        final benchFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: sidewaysPreviewW,
          height: sidewaysPreviewH,
          recipe: bridge.presetForStock(FilmStockId.tungsten800T).recipe,
          stockId: FilmStockId.tungsten800T,
          iso: _benchIso,
          shutterSpeedS: 1.0 / _benchShutterDenominator,
          focusDistanceM: _benchFocusDistanceM,
          timeSec: 0,
          useBayerRawPipeline: false,
        );
        final driver = GravityAndErrorCameraDriver(
          landscapeBmpBytes: benchFrame.ungradedBmpBytes,
        );
        addTearDown(driver.dispose);

        final container = await pumpPortraitStudioForSidewaysTest(
          tester,
          driver: driver,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectFilmStock(FilmStockId.tungsten800T);

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        final selected = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(selected.summary.ungradedBmpBytes, isNotEmpty);
        expect(
          selected.summary.previewBmpBytes,
          isNot(equals(selected.summary.ungradedBmpBytes)),
        );

        final detector = find.byKey(
          const Key('darkroom_loupe_gesture_detector'),
        );
        final gesture = await tester.startGesture(tester.getCenter(detector));

        // At 210ms (> 180ms, < 350ms): Before hold is active, 1:1 loupe is not yet active.
        await tester.pump(_originalHoldProbeDelay);
        expect(
          container.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isTrue,
        );
        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );

        // At 410ms (> 350ms): 1:1 Loupe activates, clears holdingOriginalCompare, and shows graded bytes.
        await tester.pump(_loupeHoldRemainingDelay);
        final stateAtLoupe = container.read(filmicStudioControllerProvider);
        expect(stateAtLoupe.holdingOriginalCompare, isFalse);
        expect(
          stateAtLoupe.focusExposureHud.darkroomOneToOneLoupeActive,
          isTrue,
        );

        final loupeFinder = find.byKey(
          const Key('darkroom_one_to_one_loupe_overlay'),
        );
        expect(loupeFinder, findsOneWidget);
        final loupeWidget = tester.widget<DarkroomOneToOneLoupeOverlay>(
          loupeFinder,
        );
        expect(
          loupeWidget.previewBmpBytes,
          equals(selected.summary.previewBmpBytes),
        );

        await gesture.up();
        await tester.pumpAndSettle();
        expect(loupeFinder, findsNothing);
      },
    );

    testWidgets(
      'sideways flip-book video preview toggles play/pause on tap when isSidewaysLandscape == true',
      (tester) async {
        const bridge = FilmicBridgeService();
        final landscapeFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: sidewaysPreviewW,
          height: sidewaysPreviewH,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: _benchIso,
          shutterSpeedS: 1.0 / _benchShutterDenominator,
          focusDistanceM: _benchFocusDistanceM,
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
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(
            _videoRecordDuration,
            droppedFrames: 0,
          );
          await controller.stopVideoCapture();
        });
        await tester.pumpAndSettle();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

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
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isFalse,
        );

        // Tap center play badge -> starts inline playback.
        await tester.tap(find.byKey(DarkroomVideoPreview.centerPlayKey));
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isTrue,
        );
        expect(
          find.byKey(DarkroomVideoPreview.inlineViewportKey),
          findsOneWidget,
        );

        // Tap floating transport play/pause button -> pauses inline playback,
        // while single-tapping the video viewport toggles full-screen chrome.
        await tester.tap(find.byKey(DarkroomVideoPreview.transportPlayKey));
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isFalse,
        );
      },
    );

    testWidgets(
      'GaplessBmpImage hits cache synchronously on didUpdateWidget when checkImageCache == false',
      (tester) async {
        const bridge = FilmicBridgeService();
        final frameA = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: sidewaysPreviewW,
          height: sidewaysPreviewH,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: _benchIso,
          shutterSpeedS: 1.0 / _benchShutterDenominator,
          focusDistanceM: _benchFocusDistanceM,
          timeSec: 0,
          useBayerRawPipeline: false,
        );
        final frameB = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _altPreviewW,
          height: _altPreviewH,
          recipe: bridge.presetForStock(FilmStockId.tungsten800T).recipe,
          stockId: FilmStockId.tungsten800T,
          iso: _benchIso,
          shutterSpeedS: 1.0 / _benchShutterDenominator,
          focusDistanceM: _benchFocusDistanceM,
          timeSec: 0,
          useBayerRawPipeline: false,
        );

        await tester.runAsync(() async {
          await GaplessBmpImage.prewarmCache(frameA.gradedBmpBytes);
          await GaplessBmpImage.prewarmCache(frameB.gradedBmpBytes);
        });

        await tester.pumpWidget(
          MaterialApp(
            home: SizedBox(
              width: sidewaysPreviewW.toDouble(),
              height: sidewaysPreviewH.toDouble(),
              child: GaplessBmpImage(
                bmpBytes: frameA.gradedBmpBytes,
                checkImageCache: false,
              ),
            ),
          ),
        );
        final initialRaw = tester.widget<RawImage>(find.byType(RawImage));
        expect(initialRaw.image, isNotNull);
        expect(initialRaw.image!.width, equals(sidewaysPreviewW));

        // Update bytes on the already-mounted widget WITHOUT runAsync:
        // must hit _lruCache synchronously during didUpdateWidget on this very frame.
        await tester.pumpWidget(
          MaterialApp(
            home: SizedBox(
              width: sidewaysPreviewW.toDouble(),
              height: sidewaysPreviewH.toDouble(),
              child: GaplessBmpImage(
                bmpBytes: frameB.gradedBmpBytes,
                checkImageCache: false,
              ),
            ),
          ),
        );
        final updatedRaw = tester.widget<RawImage>(find.byType(RawImage));
        expect(updatedRaw.image, isNotNull);
        expect(updatedRaw.image!.width, equals(_altPreviewW));
        expect(updatedRaw.image!.height, equals(_altPreviewH));
      },
    );
  });
}

class _FailingCaptureQueueService extends CaptureQueueService {
  _FailingCaptureQueueService({required this.error});

  final Object error;

  @override
  QueuedCaptureTicket enqueueCaptureDevelopment({
    required CaptureDevelopmentJob job,
    Future<rust_capture.DevelopedCaptureFile?> Function()? developTask,
  }) {
    final completer = Completer<QueuedCaptureTicket>();
    final failedTicket = QueuedCaptureTicket(
      ticketId: 'failed_${job.frameId}',
      frameId: job.frameId,
      queuedAt: DateTime.now().toUtc(),
      state: QueuedFailed(error: error),
      previewShimmerActive: false,
      whenCompleted: completer.future,
    );
    completer.complete(failedTicket);
    return failedTicket;
  }
}

class _FileBackedSuccessDriver extends GravityAndErrorCameraDriver {
  _FileBackedSuccessDriver({required this.jpegFile});

  final File jpegFile;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async => HardwareCameraPhotoPayload(
    tier: HardwareCameraCaptureTier.hardwareJpegFallback,
    width: sidewaysPreviewW,
    height: sidewaysPreviewH,
    deviceMake: 'Google',
    deviceModel: 'Pixel Test',
    negatives: <CapturedNegative>[
      FileNegative(path: jpegFile.path, kind: NegativeKind.jpeg),
    ],
    sensorOrientation: SensorMountOrientation.deg90,
    lensFacing: CameraLensFacing.back,
  );
}
