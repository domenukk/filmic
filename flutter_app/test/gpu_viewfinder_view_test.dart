import 'dart:async';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravityVector;
import 'package:filmic/src/features/viewfinder/live_preview_surface.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Workspaces whose layout shows the live viewfinder canvas.
const Set<WorkspaceTab> _liveCanvasTabs = <WorkspaceTab>{
  WorkspaceTab.viewfinder,
  WorkspaceTab.filmLab,
};
const double _splitRatio = 0.4;
const int _frameWidth = 640;
const int _frameHeight = 480;
const int _bmpSigB = 0x42;
const int _bmpSigM = 0x4D;
const double _canvasWidth = 400.0;
const double _canvasHeight = 600.0;
const double _focusDistanceM = 1.5;
const double _focusSharpnessScore = 0.0;
const double _aspectTolerance = 1e-4;
const String _stockCode = 'P400';
const Key _liveSurfaceKey = Key('test_live_gpu_surface');
const Key _mirrorFlipKey = Key('viewfinder_selfie_mirror_flip');
const Key _aspectFrameKey = Key('viewfinder_aspect_ratio_frame');
const GpuViewfinderView _onScreenView = GpuViewfinderView(
  mirror: false,
  splitRatio: null,
  cropScale: LayoutConstants.unscaledCropFactor,
  onScreen: true,
);
const GpuViewfinderView _offScreenView = GpuViewfinderView(
  mirror: false,
  splitRatio: null,
  cropScale: LayoutConstants.unscaledCropFactor,
  onScreen: false,
);
const HardwareCameraCapabilities _selfieCamera = HardwareCameraCapabilities(
  hasCameraHardware: true,
  supportsRawSensor: false,
  deviceMake: 'Test',
  deviceModel: 'Selfie webcam',
  cfaPattern: HardwareCameraCapabilities.noCfaPattern,
  sensorWidth: _frameWidth,
  sensorHeight: _frameHeight,
  lensFacing: CameraLensFacing.front,
  sensorOrientation: SensorMountOrientation.deg0,
  rawResolutionMode: RawResolutionMode.none,
);

FilmicStudioState _initialState() =>
    createTestContainer().read(filmicStudioControllerProvider);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Web GPU viewfinder view', () {
    test('mirrors only the front (selfie) camera', () {
      final state = _initialState();
      expect(state.gpuViewfinderView.mirror, isFalse);
      expect(
        state
            .copyWith(hardwareCapabilities: _selfieCamera)
            .gpuViewfinderView
            .mirror,
        isTrue,
      );
    });

    test('passes the A/B split ratio only while the split is enabled', () {
      final state = _initialState().copyWith(splitCompareRatio: _splitRatio);
      expect(
        state.copyWith(splitCompareEnabled: false).gpuViewfinderView.splitRatio,
        isNull,
      );
      expect(
        state.copyWith(splitCompareEnabled: true).gpuViewfinderView.splitRatio,
        _splitRatio,
      );
    });

    test('shows the whole frame ungraded in the Log flat view', () {
      final state = _initialState().copyWith(
        logFlatViewEnabled: true,
        splitCompareEnabled: true,
        splitCompareRatio: _splitRatio,
      );
      expect(
        state.gpuViewfinderView.splitRatio,
        LayoutConstants.splitCompareFullyUngraded,
      );
    });

    test('zooms to the routed lens crop in crop view only, within limits', () {
      final state = _initialState();
      expect(state.focalStops, isNotEmpty);
      final cropStop = state.focalStops.firstWhere(
        (s) => s.cropFactor > 1.0,
        orElse: () => state.focalStops.last,
      );
      expect(
        state
            .copyWith(lensFocalMm: cropStop.framedFocalMm)
            .gpuViewfinderView
            .cropScale,
        greaterThanOrEqualTo(LayoutConstants.unscaledCropFactor),
      );
      for (final stop in state.focalStops) {
        final cropView = state
            .copyWith(
              lensFocalMm: stop.framedFocalMm,
              framingViewMode: FramingViewMode.cropView,
            )
            .gpuViewfinderView;
        final frameLines = state
            .copyWith(
              lensFocalMm: stop.framedFocalMm,
              framingViewMode: FramingViewMode.frameLines,
            )
            .gpuViewfinderView;
        expect(
          cropView.cropScale,
          stop.cropFactor.clamp(
            LayoutConstants.unscaledCropFactor,
            LayoutConstants.maxViewfinderCropScale,
          ),
          reason: stop.focalLabel,
        );
        expect(
          frameLines.cropScale,
          LayoutConstants.unscaledCropFactor,
          reason: stop.focalLabel,
        );
      }
    });

    test('grades only while a screen shows the live canvas', () {
      final state = _initialState();
      for (final tab in WorkspaceTab.values) {
        expect(
          state.copyWith(activeWorkspace: tab).gpuViewfinderView.onScreen,
          _liveCanvasTabs.contains(tab),
          reason: tab.name,
        );
      }
    });

    test('treats an on/off-screen change as a new view', () {
      expect(_onScreenView, isNot(_offScreenView));
      expect(
        _onScreenView,
        const GpuViewfinderView(
          mirror: false,
          splitRatio: null,
          cropScale: LayoutConstants.unscaledCropFactor,
          onScreen: true,
        ),
      );
    });

    test(
      'pushes effectiveLiveOrCaptureRecipe to WebGPU canvas without double-applying hardware EV',
      () async {
        final hwEvService = _RecordingGpuCameraService(
          capabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            deviceMake: 'Test',
            deviceModel: 'Hardware EV GPU cam',
            cfaPattern: HardwareCameraCapabilities.noCfaPattern,
            sensorWidth: _frameWidth,
            sensorHeight: _frameHeight,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
            exposureCompensationRangeStops: ExposureCompensationRange(
              minEv: -2.0,
              maxEv: 2.0,
              stepEv: 1.0 / 3.0,
            ),
          ),
        );
        final hwContainer = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(hwEvService),
          ],
        );
        final hwController = hwContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await hwController.connectLiveCamera();
        expect(
          hwContainer.read(filmicStudioControllerProvider).livePreviewSurface,
          LivePreviewSurface.gpuCanvas,
        );
        expect(hwEvService.appliedRecipes, isNotEmpty);

        const bridge = FilmicBridgeService();
        hwController.setExposureCompensation(1.5);
        // +1.5 EV is fully handled by hardware AE bias ([-2, +2]); GPU shader EV stays 0.0.
        final withinRangeRecipe = bridge.fromJson(
          hwEvService.appliedRecipes.last.recipeJson,
        );
        expect(withinRangeRecipe.exposureCompensation, closeTo(0.0, 1e-6));

        hwController.setExposureCompensation(3.0);
        // +3.0 EV exceeds +2.0 hardware ceiling -> +1.0 residual EV pushed to GPU shader.
        final overflowRecipe = bridge.fromJson(
          hwEvService.appliedRecipes.last.recipeJson,
        );
        expect(overflowRecipe.exposureCompensation, closeTo(1.0, 1e-6));

        // On browser webcams without hardware EV range, GPU shader receives full EV.
        final webcamService = _RecordingGpuCameraService(
          capabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            deviceMake: 'Test',
            deviceModel: 'Browser webcam',
            cfaPattern: HardwareCameraCapabilities.noCfaPattern,
            sensorWidth: _frameWidth,
            sensorHeight: _frameHeight,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
          ),
        );
        final webcamContainer = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(webcamService),
          ],
        );
        final webcamController = webcamContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await webcamController.connectLiveCamera();
        webcamController.setExposureCompensation(1.5);
        final webcamRecipe = bridge.fromJson(
          webcamService.appliedRecipes.last.recipeJson,
        );
        expect(webcamRecipe.exposureCompensation, closeTo(1.5, 1e-6));
      },
    );
  });

  testWidgets('ViewfinderCanvas shows the GPU surface instead of BMP frames', (
    tester,
  ) async {
    final placeholderBmp = Uint8List.fromList(<int>[_bmpSigB, _bmpSigM]);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SizedBox(
            width: _canvasWidth,
            height: _canvasHeight,
            child: ViewfinderCanvas(
              gradedBmpBytes: placeholderBmp,
              ungradedBmpBytes: placeholderBmp,
              gridMode: ViewfinderGridMode.ruleOfThirds,
              lensFacing: CameraLensFacing.front,
              frameWidth: _frameWidth,
              frameHeight: _frameHeight,
              splitCompareEnabled: true,
              splitCompareRatio: _splitRatio,
              falseColorEnabled: false,
              focusDistanceM: _focusDistanceM,
              focusSharpnessScore: _focusSharpnessScore,
              stockCode: _stockCode,
              onUpdateSplitRatio: (_) {},
              onSelectStop: (_) {},
              liveSurface: const SizedBox.expand(key: _liveSurfaceKey),
            ),
          ),
        ),
      ),
    );

    expect(find.byKey(_liveSurfaceKey), findsOneWidget);
    // The GPU blit mirrors the selfie camera itself; no Flutter flip on top.
    expect(find.byKey(_mirrorFlipKey), findsNothing);
    final frame = tester.widget<AspectRatio>(find.byKey(_aspectFrameKey));
    expect(
      frame.aspectRatio,
      closeTo(_frameWidth / _frameHeight, _aspectTolerance),
    );
  });

  testWidgets(
    'livePreviewSurfaceWidget renders zero-copy Texture for flutterTexture',
    (tester) async {
      const int testTextureId = 7;
      const Key flutterTextureKey = Key('viewfinder_flutter_texture');
      final placeholderBmp = Uint8List.fromList(<int>[_bmpSigB, _bmpSigM]);
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SizedBox(
              width: _canvasWidth,
              height: _canvasHeight,
              child: ViewfinderCanvas(
                gradedBmpBytes: placeholderBmp,
                ungradedBmpBytes: placeholderBmp,
                gridMode: ViewfinderGridMode.ruleOfThirds,
                lensFacing: CameraLensFacing.back,
                frameWidth: _frameWidth,
                frameHeight: _frameHeight,
                splitCompareEnabled: false,
                splitCompareRatio: _splitRatio,
                falseColorEnabled: false,
                focusDistanceM: _focusDistanceM,
                focusSharpnessScore: _focusSharpnessScore,
                stockCode: _stockCode,
                onUpdateSplitRatio: (_) {},
                liveSurface: livePreviewSurfaceWidget(
                  LivePreviewSurface.flutterTexture,
                  previewTextureId: testTextureId,
                  renderMode: PreviewRenderMode.flutterTexture,
                ),
              ),
            ),
          ),
        ),
      );

      expect(find.byKey(flutterTextureKey), findsOneWidget);
      final textureWidget = tester.widget<Texture>(
        find.byKey(flutterTextureKey),
      );
      expect(textureWidget.textureId, testTextureId);
      expect(
        livePreviewSurfaceWidget(
          LivePreviewSurface.bitmapFrames,
          previewTextureId: null,
          renderMode: PreviewRenderMode.engineFrameStream,
        ),
        isNull,
      );
      final gpuCanvas = livePreviewSurfaceWidget(
        LivePreviewSurface.gpuCanvas,
        renderMode: PreviewRenderMode.htmlElementCanvas,
      );
      expect(gpuCanvas, isA<HtmlElementView>());
      expect(
        (gpuCanvas! as HtmlElementView).viewType,
        filmicWebgpuPreviewCanvasElementId,
      );
      final service = CrossPlatformCameraService();
      expect(await service.gpuViewfinderReadbacks.isEmpty, isTrue);

      final gridPainters = tester
          .widgetList<CustomPaint>(find.byType(CustomPaint))
          .map((paint) => paint.painter)
          .whereType<ViewfinderGridPainter>()
          .toList();
      expect(gridPainters, isNotEmpty);
      expect(gridPainters.single.showBottomCenterTick, isTrue);

      final darkTheme = FilmicTheme.buildDarkTheme();
      final tooltipDecoration =
          darkTheme.tooltipTheme.decoration as BoxDecoration?;
      expect(tooltipDecoration?.color, FilmicColors.matteElevatedSurface);
    },
  );

  testWidgets(
    'ViewfinderCanvas suppresses bottom-center brightline tick when lens pills overlay the frame',
    (tester) async {
      final placeholderBmp = Uint8List.fromList(<int>[_bmpSigB, _bmpSigM]);
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SizedBox(
              width: _canvasWidth,
              height: 320.0,
              child: ViewfinderCanvas(
                gradedBmpBytes: placeholderBmp,
                ungradedBmpBytes: placeholderBmp,
                gridMode: ViewfinderGridMode.none,
                lensFacing: CameraLensFacing.back,
                frameWidth: _frameWidth,
                frameHeight: _frameHeight,
                splitCompareEnabled: false,
                splitCompareRatio: _splitRatio,
                falseColorEnabled: false,
                focusDistanceM: _focusDistanceM,
                focusSharpnessScore: _focusSharpnessScore,
                stockCode: _stockCode,
                onUpdateSplitRatio: (_) {},
                onSelectStop: (_) {},
                liveSurface: const SizedBox.expand(key: _liveSurfaceKey),
              ),
            ),
          ),
        ),
      );

      final gridPainter = tester
          .widgetList<CustomPaint>(find.byType(CustomPaint))
          .map((paint) => paint.painter)
          .whereType<ViewfinderGridPainter>()
          .single;
      expect(gridPainter.showBottomCenterTick, isFalse);
    },
  );
}

final class _RecordingGpuCameraService extends CrossPlatformCameraService {
  _RecordingGpuCameraService({required this._capabilities});

  final HardwareCameraCapabilities _capabilities;
  final StreamController<GpuViewfinderReadback> _readbacks =
      StreamController<GpuViewfinderReadback>.broadcast();
  final StreamController<GravityVector> _gravity =
      StreamController<GravityVector>.broadcast();
  final List<GpuViewfinderRecipe> appliedRecipes = <GpuViewfinderRecipe>[];

  @override
  bool get isWebCameraSupported => true;

  @override
  HardwareCameraCapabilities get capabilities => _capabilities;

  @override
  Stream<GpuViewfinderReadback> get gpuViewfinderReadbacks => _readbacks.stream;

  @override
  Stream<GravityVector> get gravityVectors => _gravity.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _capabilities;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
    started: true,
    previewRenderMode: PreviewRenderMode.htmlElementCanvas,
    htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
  );

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => liveStreamState;

  @override
  void applyGpuViewfinderRecipe(GpuViewfinderRecipe recipe) {
    appliedRecipes.add(recipe);
  }

  @override
  void applyGpuViewfinderView(GpuViewfinderView view) {}

  @override
  Future<bool> setExposureBias(double evStops) async => true;

  @override
  Future<bool> setZoomFactor(double factor) async => true;

  @override
  void disableLiveCamera() {}

  @override
  void dispose() {
    unawaited(_readbacks.close());
    unawaited(_gravity.close());
  }
}
