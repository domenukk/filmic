import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/viewfinder/pro_tools_hud.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _sampleWidth = 32;
const int _sampleHeight = 24;
const int _rgbChannels = 3;
const int _byteMask = 0xFF;
const int _stride = 19;
const Duration _drainTimeout = Duration(seconds: 3);
const Duration _settlePump = Duration(milliseconds: 350);
const String _simulatedHardwareFailure = 'Simulated Camera2 capture failure';
const int _teleTextureW = 1440;
const int _teleTextureH = 990;
const int _scopeThumbW = 160;
const int _scopeThumbH = 120;
const int _foldableSensorW = 4000;
const int _foldableSensorH = 3000;
const int _testTextureId = 88;
const double _aspectTolerance = 0.002;
const double _scaleTolerance = 0.01;
const double _layoutEpsilon = 0.5;
const double _statusBarHeight = 44.0;
const Size _phoneViewport = Size(402.0, 874.0);
const Size _foldPortraitViewport = Size(613.0, 736.0);
const String _developingStageText = 'Developing RAW negative…';

/// Controllable hardware camera driver where each [captureStillPhoto] call
/// resolves from an explicit scripted sequence (payload or thrown error).
final class _ScriptedCaptureHardwareDriver extends HardwareCameraDriver {
  _ScriptedCaptureHardwareDriver({
    required this.sampleRgbFrame,
    required this.sampleEncodedBytes,
  });

  final CapturedRgbCameraFrame sampleRgbFrame;
  final Uint8List sampleEncodedBytes;
  final List<Completer<HardwareCameraPhotoPayload?>> _pendingCalls =
      <Completer<HardwareCameraPhotoPayload?>>[];
  final List<bool> scriptThrowError = <bool>[];
  int captureCallCount = 0;

  final StreamController<CapturedRgbCameraFrame> _previewController =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  final StreamController<GravityVector> _gravityController =
      StreamController<GravityVector>.broadcast();

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: false,
        deviceMake: 'FilmicTest',
        deviceModel: 'ScriptedHal',
        cfaPattern: 'RGGB',
        sensorWidth: sampleRgbFrame.width,
        sensorHeight: sampleRgbFrame.height,
        lensFacing: lensFacing,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.none,
        cameraId: '0',
      );

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => sampleRgbFrame;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi((controller) {
        controller.add(sampleRgbFrame);
        final sub = _previewController.stream.listen(
          controller.add,
          onError: controller.addError,
          onDone: controller.close,
        );
        controller.onCancel = sub.cancel;
      });

  @override
  Stream<GravityVector> gravityVectors() =>
      Stream<GravityVector>.multi((controller) {
        controller.add(GravityVector.fixedUpright);
        final sub = _gravityController.stream.listen(
          controller.add,
          onError: controller.addError,
          onDone: controller.close,
        );
        controller.onCancel = sub.cancel;
      });

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final callIndex = captureCallCount++;
    final shouldThrow =
        callIndex < scriptThrowError.length && scriptThrowError[callIndex];
    if (shouldThrow) {
      throw StateError(_simulatedHardwareFailure);
    }
    final completer = Completer<HardwareCameraPhotoPayload?>();
    _pendingCalls.add(completer);
    return completer.future;
  }

  void completeNextSuccess() {
    final completer = _pendingCalls.removeAt(0);
    completer.complete(
      HardwareCameraPhotoPayload(
        tier: HardwareCameraCaptureTier.hardwareJpegFallback,
        width: sampleRgbFrame.width,
        height: sampleRgbFrame.height,
        deviceMake: 'FilmicTest',
        deviceModel: 'ScriptedHal',
        negatives: <CapturedNegative>[
          InMemoryNegative(
            bytes: sampleEncodedBytes,
            kind: NegativeKind.jpeg,
          ),
        ],
        sensorOrientation: SensorMountOrientation.deg90,
        lensFacing: CameraLensFacing.back,
      ),
    );
  }

  @override
  void stopLiveStream() {}
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('S92.2c Gate R: releaseShutter queue unpause reliability', () {
    test(
      'hardware capture queue unpauses immediately after sensor grab and after failed capture (never hangs at isDeveloping: true)',
      () async {
        const bridge = FilmicBridgeService();
        final sim = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: _sampleWidth,
          height: _sampleHeight,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: 100,
          shutterSpeedS: 1 / 125,
          focusDistanceM: 2.0,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final rgb = Uint8List.fromList(
          List<int>.generate(
            _sampleWidth * _sampleHeight * _rgbChannels,
            (i) => (i * _stride) & _byteMask,
          ),
        );
        final driver = _ScriptedCaptureHardwareDriver(
          sampleRgbFrame: CapturedRgbCameraFrame(
            width: _sampleWidth,
            height: _sampleHeight,
            rgbBytes: rgb,
          ),
          sampleEncodedBytes: sim.ungradedBmpBytes,
        )..scriptThrowError.addAll(<bool>[false, true]);

        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(driverOverride: driver),
            ),
          ],
        );
        addTearDown(container.dispose);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await controller
            .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);

        // 1. First shot completes hardware sensor grab; its queued background
        // development must unpause and finish (never stall on paused queue).
        final firstShotFuture = controller.triggerShutterCapture();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        driver.completeNextSuccess();
        await firstShotFuture.timeout(_drainTimeout);
        await controller.waitForPendingCaptureFlushes().timeout(_drainTimeout);

        final afterFirst = container.read(filmicStudioControllerProvider);
        expect(afterFirst.capturedRoll, hasLength(1));
        expect(
          afterFirst.capturedRoll.first.isDeveloping,
          isFalse,
          reason:
              'First hardware capture must unpause CaptureQueueService immediately after sensor grab completes',
        );

        // 2. Second shot throws inside captureStillPhoto; releaseShutter() in
        // finally MUST clear _activeHardwareGrabCompleter BEFORE calling
        // _releaseStillShutterLock() -> _syncBackgroundProcessingPauseState().
        await controller.triggerShutterCapture().timeout(_drainTimeout);
        final afterFailed = container.read(filmicStudioControllerProvider);
        expect(afterFailed.captureStatus, isA<CaptureStatusFailed>());
        expect(
          controller.captureQueue.isPaused,
          isFalse,
          reason:
              'releaseShutter() must clear _activeHardwareGrabCompleter before _releaseStillShutterLock() so CaptureQueueService unpauses immediately on failure',
        );
        const postFailureProbeFrameId = 's92_post_failure_queue_probe';
        final probeCompleted = await controller.captureQueue
            .enqueueCustomTask<bool>(
              frameId: postFailureProbeFrameId,
              task: () async => true,
            )
            .timeout(_drainTimeout);
        expect(
          probeCompleted,
          isTrue,
          reason:
              'Queued background work submitted right after a failed hardware grab must drain immediately without waiting for another shutter press',
        );

        // 3. Any queued CaptureQueueService work after the failed hardware grab
        // must NOT hang at isDeveloping: true forever.
        await controller
            .selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        await controller.triggerShutterCapture().timeout(_drainTimeout);
        await controller.waitForPendingCaptureFlushes().timeout(_drainTimeout);

        final afterBench = container.read(filmicStudioControllerProvider);
        expect(afterBench.capturedRoll, hasLength(2));
        expect(
          afterBench.capturedRoll.every((r) => !r.isDeveloping),
          isTrue,
          reason:
              'CaptureQueueService must not stay permanently system-paused after a failed hardware shutter grab',
        );
      },
    );
  });

  group('S92.2a/b Preview texture aspect SSoT, double-zoom, and 60Hz isolation',
      () {
    test(
      'resolvedLiveViewfinderDimensions uses exact Vulkan texture size over 160px scope thumb and effectiveLiveViewfinderFrame respects displayRotationDegrees',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final base = container.read(filmicStudioControllerProvider);
        final thumbFrame = LiveViewfinderFrame(
          width: _scopeThumbW,
          height: _scopeThumbH,
          gradedBmpBytes: Uint8List(0),
          ungradedBmpBytes: Uint8List(0),
          scopes: base.liveFrame?.scopes ??
              const FilmicBridgeService().computeScopes(
                rgbBytes: Uint8List(3),
                width: 1,
                height: 1,
                awbAlgorithm: AwbAlgorithm.grayWorld,
              ),
          executionBackend: 'vulkan',
          processingTimeMs: 1.0,
        );

        // 104mm tele Vulkan texture (1440x990) must win over 160x120 scope thumb!
        final teleState = base.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          liveCameraStatus: const LiveCameraStreaming(),
          livePreviewSurface: LivePreviewSurface.flutterTexture,
          previewTextureId: _testTextureId,
          previewTextureWidth: _teleTextureW,
          previewTextureHeight: _teleTextureH,
          liveFrame: thumbFrame,
        );
        expect(
          teleState.resolvedLiveViewfinderDimensions(thumbFrame),
          (_teleTextureW, _teleTextureH),
        );
        final resolvedAspect =
            ViewfinderWorkspaceBuilders.effectiveViewfinderAspect(
          teleState,
          thumbFrame,
          const BoxConstraints.tightFor(width: 400.0, height: 600.0),
        );
        expect(
          resolvedAspect,
          closeTo(_teleTextureW / _teleTextureH, _aspectTolerance),
        );

        // First-frame bootstrap before texture dims arrive respects displayRotationDegrees:
        // Rear sensorOrientation=90 at ROT_90 -> (90 - 90) % 360 = 0 -> landscape 4000x3000.
        final rearRot90 = base.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          liveCameraStatus: const LiveCameraStreaming(),
          livePreviewSurface: LivePreviewSurface.flutterTexture,
          previewTextureId: _testTextureId,
          clearPreviewTextureDimensions: true,
          clearLiveFrame: true,
          displayRotationDegrees: 90,
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            deviceMake: 'FilmicTest',
            deviceModel: 'Fold',
            cfaPattern: 'RGGB',
            sensorWidth: _foldableSensorW,
            sensorHeight: _foldableSensorH,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode: RawResolutionMode.standard,
          ),
        );
        final rearBootstrap = rearRot90.effectiveLiveViewfinderFrame;
        expect(rearBootstrap, isNotNull);
        expect(rearBootstrap!.width, _foldableSensorW);
        expect(rearBootstrap.height, _foldableSensorH);

        // Inner front sensorOrientation=0 at ROT_90 -> (0 + 90) % 360 = 90 -> portrait 3000x4000.
        final frontRot90 = rearRot90.copyWith(
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            deviceMake: 'FilmicTest',
            deviceModel: 'Fold',
            cfaPattern: 'RGGB',
            sensorWidth: _foldableSensorW,
            sensorHeight: _foldableSensorH,
            lensFacing: CameraLensFacing.front,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
          ),
        );
        final frontBootstrap = frontRot90.effectiveLiveViewfinderFrame;
        expect(frontBootstrap, isNotNull);
        expect(frontBootstrap!.width, _foldableSensorH);
        expect(frontBootstrap.height, _foldableSensorW);
      },
    );

    test(
      'selectViewfinderSlice ignores 60Hz horizon roll jitter while selectViewfinderHorizonSlice updates',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final base = container
            .read(filmicStudioControllerProvider)
            .copyWith(showLevelIndicator: true);
        final tilted = base.copyWith(
          horizonRollDegrees: 3.2,
          horizonLevel: const HorizonLevelState(
            mode: HorizonLevelMode.horizon,
            rollDegrees: 3.2,
            isLevel: false,
            plumbXNorm: 0.0,
            plumbYNorm: 0.0,
            orientation: CaptureOrientation.deg0,
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(base),
          equals(FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(tilted)),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderHorizonSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderHorizonSlice(
                tilted,
              ),
            ),
          ),
        );
      },
    );

    testWidgets(
      'live Vulkan FlutterTexture applies zero double-zoom when target crop jumps 2x ahead of stale liveFrameCropFactor',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final base = container.read(filmicStudioControllerProvider);
        final dummyFrame = LiveViewfinderFrame(
          width: _scopeThumbW,
          height: _scopeThumbH,
          gradedBmpBytes: Uint8List(0),
          ungradedBmpBytes: Uint8List(0),
          scopes: const FilmicBridgeService().computeScopes(
            rgbBytes: Uint8List(3),
            width: 1,
            height: 1,
            awbAlgorithm: AwbAlgorithm.grayWorld,
          ),
          executionBackend: 'vulkan',
          processingTimeMs: 1.0,
        );
        final zoomedState = base.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          liveCameraStatus: const LiveCameraStreaming(),
          livePreviewSurface: LivePreviewSurface.flutterTexture,
          previewTextureId: _testTextureId,
          previewTextureWidth: _teleTextureW,
          previewTextureHeight: _teleTextureH,
          previewRenderMode: PreviewRenderMode.flutterTexture,
          liveFrame: dummyFrame,
          // Stale 1.0x CPU readback while user tapped 48mm (2.0x on 24mm main)!
          liveFrameCropFactor: LayoutConstants.unscaledCropFactor,
          lensFocalMm: 48.0,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SizedBox(
                  width: 400.0,
                  height: 600.0,
                  child: ViewfinderWorkspaceBuilders.buildLiveCanvas(
                    studioState: zoomedState,
                    controller: controller,
                    frame: dummyFrame,
                    viewfinderBoxKey: GlobalKey(),
                    showMiniHistogram: false,
                    showLiveScopes: false,
                    dofBadge: null,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        final transform = tester.widget<Transform>(
          find.descendant(
            of: find.byKey(FilmicViewfinderKeys.viewfinderTextureCropTween),
            matching: find.byType(Transform),
          ),
        );
        expect(
          transform.transform.getMaxScaleOnAxis(),
          closeTo(LayoutConstants.unscaledCropFactor, _scaleTolerance),
          reason:
              'Zero-copy Vulkan Texture already crops in shader; SmoothLensCropTransform must not apply a second 2x scale spike',
        );
      },
    );
  });

  group('S92.3 Viewfinder & Darkroom UI polish invariants', () {
    testWidgets(
      'QuickFilmStockStrip auto-scrolls persisted FadedNewsprint into viewport on initial mount',
      (tester) async {
        const bridge = FilmicBridgeService();
        final catalog = FilmStockId.values
            .map(bridge.presetForStock)
            .toList(growable: false);
        final fadedPreset = bridge.presetForStock(FilmStockId.fadedNewsprint);
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: _phoneViewport.width,
                child: QuickFilmStockStrip(
                  catalog: catalog,
                  activeStockId: FilmStockId.fadedNewsprint,
                  onSelectStock: (_) {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        await tester.pump();

        final stripRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.quickFilmStockStrip),
        );
        final activePillRect = tester.getRect(
          find.byKey(
            FilmicViewfinderKeys.quickStock(fadedPreset.slug),
          ),
        );
        expect(
          activePillRect.left,
          greaterThanOrEqualTo(stripRect.left - _layoutEpsilon),
          reason: 'Faded Newsprint must be scrolled inside viewport left edge',
        );
        expect(
          activePillRect.right,
          lessThanOrEqualTo(stripRect.right + _layoutEpsilon),
          reason: 'Faded Newsprint must be scrolled inside viewport right edge',
        );
      },
    );

    testWidgets(
      'Format tile shows active format, Video mode hides photo aspect badge, Manual Dials allow live tap-to-focus, and focal pills are >= 44dp',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settlePump);
        await tester.runAsync(() => selectCalibrationBench(container));
        await tester.pump(_settlePump);

        // 1. Horizontal focal pills are >= 44 dp touch height.
        expect(
          LayoutConstants.deckLensChromeRestingRowHeight,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        final lens24 = find.byKey(FilmicViewfinderKeys.lensPill('24'));
        if (lens24.evaluate().isNotEmpty) {
          expect(
            tester.getSize(lens24).height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
        }

        // 2. Manual Dials open without full-screen dismiss scrim so live
        // viewfinder remains directly tappable (tap-to-focus).
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pump(_settlePump);
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderDismissPanelsScrim),
          findsNothing,
        );
        final frameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        await tester.tapAt(frameRect.center);
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).showManualDials,
          isTrue,
          reason:
              'Tapping live viewfinder with Manual Dials open must focus instead of dismissing dials',
        );
        // Close dials cleanly via grabber.
        await tester.tap(find.byKey(FilmicViewfinderKeys.deckPanelGrabber));
        await tester.pump(_settlePump);

        // 3. Camera Tools Format tile displays active format badge (`JPG+DNG`), not generic "Format".
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
        );
        await tester.pump(_settlePump);
        expect(
          find.descendant(
            of: find.byType(ProToolsHudBar),
            matching: find.text('JPG+DNG'),
          ),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.viewfinderDismissPanelsScrim),
        );
        await tester.pump(_settlePump);

        // 4. Video mode hides photo-only framing aspect badge in TopTelemetryPlate.
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.setFramingAspectRatio(FramingAspectRatio.ratio1x1);
        await tester.pump(_settlePump);
        expect(
          find.byKey(FilmicViewfinderKeys.topAspectSelectorButton),
          findsOneWidget,
        );
        controller.setCaptureMode(CaptureMode.video);
        await tester.pump(_settlePump);
        expect(
          find.byKey(FilmicViewfinderKeys.topAspectSelectorButton),
          findsNothing,
          reason:
              'Photo-only framing aspect badge (1:1) must stay hidden in Video mode',
        );
      },
    );

    testWidgets(
      'DarkroomDevelopingStatusPill shows stage description, queue count, and working Cancel button',
      (tester) async {
        var cancelTapped = false;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: DarkroomDevelopingStatusPill(
                  developingCount: 2,
                  stageDescription: _developingStageText,
                  startedAt: DateTime.now()
                      .toUtc()
                      .subtract(const Duration(seconds: 2)),
                  onCancel: () => cancelTapped = true,
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        expect(find.textContaining(_developingStageText), findsOneWidget);
        expect(find.textContaining('(2 queued)'), findsOneWidget);
        expect(find.textContaining('2.'), findsOneWidget);
        final cancelBtn = find.byKey(
          FilmicDarkroomKeys.darkroomDevelopingCancelButton,
        );
        expect(cancelBtn, findsOneWidget);
        expect(
          tester.getSize(cancelBtn).height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        await tester.tap(cancelBtn);
        await tester.pump();
        expect(cancelTapped, isTrue);
      },
    );

    testWidgets(
      'Tabletop Viewfinder & Darkroom respect status-bar top safe inset and center Darkroom photo cleanly when no drawer is open',
      (tester) async {
        const crease = Rect.fromLTWH(0.0, 368.0, 613.0, 16.0);
        const media = MediaQueryData(
          size: _foldPortraitViewport,
          padding: EdgeInsets.only(top: _statusBarHeight, bottom: 16.0),
          displayFeatures: <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: crease,
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
        );

        tester.view.physicalSize = _foldPortraitViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        await tester.runAsync(
          () => container
              .read(filmicStudioControllerProvider.notifier)
              .triggerShutterCapture(),
        );
        await tester.runAsync(
          () => container
              .read(filmicStudioControllerProvider.notifier)
              .waitForPendingCaptureFlushes(),
        );

        // 1. Tabletop Viewfinder fills the upper pane edge-to-edge from y=0
        // (overlay safe insets keep HUD/brackets clear of the status bar).
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: MediaQuery(
                data: media,
                child: const Scaffold(body: ViewfinderWorkspace()),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);
        final vfRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        expect(
          vfRect.top,
          closeTo(0.0, _layoutEpsilon),
          reason:
              'Tabletop Viewfinder frame must fill upper pane edge-to-edge from y=0 (got top=${vfRect.top})',
        );
        expect(
          vfRect.height,
          closeTo(crease.top, _layoutEpsilon),
          reason:
              'Tabletop Viewfinder frame must fill upper pane height up to crease (got height=${vfRect.height})',
        );

        // 2. Tabletop Darkroom without open drawer clears top status bar AND
        // centers photo across full available space above bottom toolbar.
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: MediaQuery(
                data: media,
                child: const Scaffold(body: DarkroomWorkspace()),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);
        final drFrameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        expect(
          drFrameRect.top,
          greaterThanOrEqualTo(_statusBarHeight - _layoutEpsilon),
          reason:
              'Tabletop Darkroom photo must clear top status bar inset (got top=${drFrameRect.top})',
        );
        expect(
          drFrameRect.bottom,
          greaterThan(crease.top),
          reason:
              'Darkroom photo with no open drawer expands cleanly across available stage instead of leaving dead void below crease',
        );
      },
    );
  });
}
