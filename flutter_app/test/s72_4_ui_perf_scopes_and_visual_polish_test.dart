import 'dart:async';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace_panels.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/scopes/rgb_parade_painter.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/scopes/vectorscope_painter.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/rust/capture/orientation.dart' show GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitDpr = 1.0;
const Size _portraitPhoneViewport = Size(390.0, 844.0);
const Size _foldPortraitViewport = Size(673.0, 841.0);
const Size _landscapePhoneViewport = Size(932.0, 430.0);
const Size _desktop1200Viewport = Size(1200.0, 820.0);
const Size _desktop1440Viewport = Size(1440.0, 900.0);
const Duration _settlePump = Duration(milliseconds: 240);
const Duration _shortPump = Duration(milliseconds: 30);
const Duration _clipElapsed = Duration(seconds: 3);

const int _livePreviewWidth = 64;
const int _livePreviewHeight = 48;
const int _rgbChannels = 3;
const int _liveFrameTickCount = 5;
const int _initialLumaByte = 80;
const int _lumaStepByte = 16;
const int _initialSensorIso = 100;
const int _manualUpdatedIso = 800;
const int _initialExposureNs = 8000000;
const int _isoTickStep = 64;
const int _exposureTickStepNs = 1000000;
const double _updatedContrast = 1.25;
const double _testRollDegrees = 6.5;
const double _testGyroMagnitude = 1.2;

const int _scopeDensityDim = 64;
const int _paradeLaneCount = 3;
const int _maxAllowedScopeDrawCalls = 32;
const Size _scopeCanvasSize = Size(240.0, 120.0);
const double _densityBaseFloor = 0.05;
const double _densitySpan = 0.95;
const int _densityModulus = 17;

const double _geometryTolerance = 0.5;
const double _fullyOpaque = 1.0;
const double _fullyHidden = 0.0;
const int _syntheticImageEdgePx = 2;

const String _expectedBundledMonoFamily = 'Roboto Mono';
const List<String> _bundledFontAssetRelPaths = <String>[
  'assets/fonts/Roboto_Mono/RobotoMono-Regular.ttf',
  'assets/fonts/Roboto_Mono/RobotoMono-Medium.ttf',
  'assets/fonts/Roboto_Mono/RobotoMono-Bold.ttf',
];

const List<int> _aeTickIsos = <int>[160, 250, 400, 640, 800];
const List<int> _aeTickExposuresNs = <int>[
  6000000,
  5000000,
  4000000,
  2500000,
  2000000,
];

class _ControllableLiveHardwareDriver implements HardwareCameraDriver {
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  final StreamController<GravityVector> _gravity =
      StreamController<GravityVector>.broadcast();

  CapturedRgbCameraFrame _latestFrame = _buildFrame(
    lumaByte: _initialLumaByte,
    sensorIso: _initialSensorIso,
    sensorExposureTimeNs: _initialExposureNs,
  );

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: 'cam_main',
    deviceMake: 'TestMake',
    deviceModel: 'TestModel',
    cfaPattern: 'RGGB',
    sensorWidth: _livePreviewWidth,
    sensorHeight: _livePreviewHeight,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.standard,
  );

  static CapturedRgbCameraFrame _buildFrame({
    required int lumaByte,
    int? sensorIso,
    int? sensorExposureTimeNs,
  }) {
    final bytes =
        Uint8List(_livePreviewWidth * _livePreviewHeight * _rgbChannels)
          ..fillRange(
            0,
            _livePreviewWidth * _livePreviewHeight * _rgbChannels,
            lumaByte,
          );
    return CapturedRgbCameraFrame(
      width: _livePreviewWidth,
      height: _livePreviewHeight,
      rgbBytes: bytes,
      sensorIso: sensorIso,
      sensorExposureTimeNs: sensorExposureTimeNs,
    );
  }

  void emitFrame({
    required int lumaByte,
    int? sensorIso,
    int? sensorExposureTimeNs,
  }) {
    _latestFrame = _buildFrame(
      lumaByte: lumaByte,
      sensorIso: sensorIso,
      sensorExposureTimeNs: sensorExposureTimeNs,
    );
    _frames.add(_latestFrame);
  }

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      _caps;

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => _latestFrame;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() => _frames.stream;

  @override
  Stream<GravityVector> gravityVectors() => _gravity.stream;

  @override
  void stopLiveStream() {}

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async =>
      null;

  Future<void> dispose() async {
    await _frames.close();
    await _gravity.close();
  }
}

/// Counting wrapper around a real [Canvas] recording every draw operation
/// emitted by a [CustomPainter].
class _CountingCanvas implements Canvas {
  _CountingCanvas(this._delegate);

  final Canvas _delegate;
  int drawCallCount = 0;

  @override
  void drawRect(Rect rect, Paint paint) {
    drawCallCount += 1;
    _delegate.drawRect(rect, paint);
  }

  @override
  void drawPath(Path path, Paint paint) {
    drawCallCount += 1;
    _delegate.drawPath(path, paint);
  }

  @override
  void drawLine(Offset p1, Offset p2, Paint paint) {
    drawCallCount += 1;
    _delegate.drawLine(p1, p2, paint);
  }

  @override
  void drawCircle(Offset c, double radius, Paint paint) {
    drawCallCount += 1;
    _delegate.drawCircle(c, radius, paint);
  }

  @override
  void drawOval(Rect rect, Paint paint) {
    drawCallCount += 1;
    _delegate.drawOval(rect, paint);
  }

  @override
  void drawRRect(RRect rrect, Paint paint) {
    drawCallCount += 1;
    _delegate.drawRRect(rrect, paint);
  }

  @override
  void drawVertices(ui.Vertices vertices, BlendMode blendMode, Paint paint) {
    drawCallCount += 1;
    _delegate.drawVertices(vertices, blendMode, paint);
  }

  @override
  void drawPoints(ui.PointMode pointMode, List<Offset> points, Paint paint) {
    drawCallCount += 1;
    _delegate.drawPoints(pointMode, points, paint);
  }

  @override
  void save() => _delegate.save();

  @override
  void restore() => _delegate.restore();

  @override
  void clipRect(
    Rect rect, {
    ui.ClipOp clipOp = ui.ClipOp.intersect,
    bool doAntiAlias = true,
  }) =>
      _delegate.clipRect(rect, clipOp: clipOp, doAntiAlias: doAntiAlias);

  @override
  dynamic noSuchMethod(Invocation invocation) {
    if (invocation.memberName.toString().contains('draw')) {
      drawCallCount += 1;
    }
    return null;
  }
}

ui.Image _createSyntheticUiImageSync() {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  canvas.drawRect(
    Rect.fromLTWH(
      0.0,
      0.0,
      _syntheticImageEdgePx.toDouble(),
      _syntheticImageEdgePx.toDouble(),
    ),
    Paint()..color = FilmicColors.brassDialAccent,
  );
  final picture = recorder.endRecording();
  final image = picture.toImageSync(
    _syntheticImageEdgePx,
    _syntheticImageEdgePx,
  );
  picture.dispose();
  return image;
}

void _configureViewport(WidgetTester tester, Size viewport) {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitDpr;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

void _registerRebuildIsolationTests() {
  group('S72.4.1 — ViewfinderWorkspace & FilmLabWorkspace Rebuild Isolation',
      () {
    testWidgets(
      'ViewfinderWorkspace outer shell, bottom deck, shutter deck & stock strip record 0 rebuilds on subsequent liveFrame ticks while live preview & scopes stay live',
      (tester) async {
        _configureViewport(tester, _portraitPhoneViewport);
        final driver = _ControllableLiveHardwareDriver();
        addTearDown(driver.dispose);
        final cameraService = CrossPlatformCameraService(
          driverOverride: driver,
        );
        addTearDown(cameraService.dispose);

        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        addTearDown(container.dispose);

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await controller.connectLiveCamera();
        });

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settlePump);

        // Warm initial frame so ViewfinderWorkspace transitions null -> non-null once.
        driver.emitFrame(lumaByte: _initialLumaByte);
        await tester.pump(_shortPump);

        // Verify selector invariance directly for same-dimension live frames & IMU ticks.
        final stateBefore = container.read(filmicStudioControllerProvider);
        expect(stateBefore.liveFrame, isNotNull);
        final simulatedNext = stateBefore.copyWith(
          liveFrame: LiveViewfinderFrame(
            width: stateBefore.liveFrame!.width,
            height: stateBefore.liveFrame!.height,
            gradedBmpBytes: Uint8List.fromList(
              stateBefore.liveFrame!.gradedBmpBytes,
            ),
            ungradedBmpBytes: Uint8List.fromList(
              stateBefore.liveFrame!.ungradedBmpBytes,
            ),
            scopes: stateBefore.liveFrame!.scopes,
            executionBackend: stateBefore.liveFrame!.executionBackend,
            processingTimeMs: stateBefore.liveFrame!.processingTimeMs,
          ),
          horizonRollDegrees: _testRollDegrees,
          gyroMotionMagnitude: _testGyroMagnitude,
          rangefinderPatch: const RangefinderPatchState(
            offsetNorm: 0.2,
            currentSharpness: 30.0,
            peakSharpness: 40.0,
            aligned: false,
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
            stateBefore,
          ),
          equals(
            FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
              simulatedNext,
            ),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(stateBefore),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(
                simulatedNext,
              ),
            ),
          ),
        );

        var workspaceRebuilds = 0;
        var bottomDeckRebuilds = 0;
        var shutterDeckRebuilds = 0;
        var stockStripRebuilds = 0;
        var livePreviewRebuilds = 0;
        var scopesPanelRebuilds = 0;

        final prevHook = debugOnRebuildDirtyWidget;
        debugOnRebuildDirtyWidget = (Element element, bool builtOnce) {
          final widget = element.widget;
          if (widget is ViewfinderWorkspace) {
            workspaceRebuilds += 1;
          } else if (widget is ViewfinderBottomDeck) {
            bottomDeckRebuilds += 1;
          } else if (widget is ShutterControlDeck) {
            shutterDeckRebuilds += 1;
          } else if (widget is QuickFilmStockStrip) {
            stockStripRebuilds += 1;
          } else if (widget is ViewfinderLivePreviewConsumer) {
            livePreviewRebuilds += 1;
          } else if (widget is ScopesHudPanel) {
            scopesPanelRebuilds += 1;
          }
          prevHook?.call(element, builtOnce);
        };
        addTearDown(() => debugOnRebuildDirtyWidget = prevHook);

        for (var i = 0; i < _liveFrameTickCount; i++) {
          driver.emitFrame(
            lumaByte: _initialLumaByte + ((i + 1) * _lumaStepByte),
          );
          await tester.pump(_shortPump);
        }

        expect(workspaceRebuilds, equals(0));
        expect(bottomDeckRebuilds, equals(0));
        expect(shutterDeckRebuilds, equals(0));
        expect(stockStripRebuilds, equals(0));
        expect(
          livePreviewRebuilds,
          greaterThanOrEqualTo(_liveFrameTickCount),
        );

        // Open live scopes: outer ViewfinderWorkspace & ShutterControlDeck still
        // record 0 rebuilds on subsequent frames while ScopesHudPanel stays live!
        controller.setShowLiveScopes(true);
        await tester.pump(_settlePump);

        workspaceRebuilds = 0;
        shutterDeckRebuilds = 0;
        livePreviewRebuilds = 0;
        scopesPanelRebuilds = 0;

        for (var i = 0; i < _liveFrameTickCount; i++) {
          driver.emitFrame(
            lumaByte: _initialLumaByte + ((i + 2) * _lumaStepByte),
          );
          await tester.pump(_shortPump);
        }

        expect(workspaceRebuilds, equals(0));
        expect(shutterDeckRebuilds, equals(0));
        expect(
          livePreviewRebuilds,
          greaterThanOrEqualTo(_liveFrameTickCount),
        );
        expect(
          scopesPanelRebuilds,
          greaterThanOrEqualTo(_liveFrameTickCount),
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'FilmLabWorkspace controls ignore live-AE iso/exposureTimeNs ticks when isAutoExposure == true but rebuild on grading edits and manual-exposure changes',
      (tester) async {
        _configureViewport(tester, _portraitPhoneViewport);
        final driver = _ControllableLiveHardwareDriver();
        addTearDown(driver.dispose);
        final cameraService = CrossPlatformCameraService(
          driverOverride: driver,
        );
        addTearDown(cameraService.dispose);

        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        addTearDown(container.dispose);

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await controller.connectLiveCamera();
        });
        controller
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.toneCurves);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settlePump);

        // Warm first live frame with AE active.
        driver.emitFrame(
          lumaByte: _initialLumaByte,
          sensorIso: _initialSensorIso,
          sensorExposureTimeNs: _initialExposureNs,
        );
        await tester.pump(_shortPump);

        // Direct selector checks for AE vs Manual vs Grading edits.
        final baseState = container.read(filmicStudioControllerProvider);
        expect(baseState.isAutoExposure, isTrue);

        final aeOnlyMutated = baseState.copyWith(
          activeRecipe: baseState.activeRecipe.copyWith(
            iso: baseState.activeRecipe.iso + _isoTickStep,
            exposureTimeNs: BigInt.from(
              _initialExposureNs - _exposureTickStepNs,
            ),
          ),
          shutterSpeedS: 1.0 / 250.0,
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(baseState),
          equals(
            FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(
              aeOnlyMutated,
            ),
          ),
        );

        final gradingMutated = baseState.copyWith(
          activeRecipe: baseState.activeRecipe.copyWith(
            contrast: _updatedContrast,
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(baseState),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(
                gradingMutated,
              ),
            ),
          ),
        );

        final manualBase = baseState.copyWith(isAutoExposure: false);
        final manualIsoChanged = manualBase.copyWith(
          activeRecipe: manualBase.activeRecipe.copyWith(
            iso: _manualUpdatedIso,
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(
            manualBase,
          ),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(
                manualIsoChanged,
              ),
            ),
          ),
        );

        var filmLabRebuilds = 0;
        var toneCurvesRebuilds = 0;
        var filmLabPreviewRebuilds = 0;

        final prevHook = debugOnRebuildDirtyWidget;
        debugOnRebuildDirtyWidget = (Element element, bool builtOnce) {
          final widget = element.widget;
          if (widget is FilmLabWorkspace) {
            filmLabRebuilds += 1;
          } else if (widget is ToneCurvesPanel) {
            toneCurvesRebuilds += 1;
          } else if (widget is FilmLabLivePreviewConsumer) {
            filmLabPreviewRebuilds += 1;
          }
          prevHook?.call(element, builtOnce);
        };
        addTearDown(() => debugOnRebuildDirtyWidget = prevHook);

        // Emit 5 live AE ticks with changing sensor ISO & shutter exposure time.
        for (var i = 0; i < _liveFrameTickCount; i++) {
          driver.emitFrame(
            lumaByte: _initialLumaByte + ((i + 1) * _lumaStepByte),
            sensorIso: _aeTickIsos[i],
            sensorExposureTimeNs: _aeTickExposuresNs[i],
          );
          await tester.pump(_shortPump);
        }

        expect(filmLabRebuilds, equals(0));
        expect(toneCurvesRebuilds, equals(0));
        expect(
          filmLabPreviewRebuilds,
          greaterThanOrEqualTo(_liveFrameTickCount),
        );

        // Grading parameter change while AE is active MUST rebuild controls immediately.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _updatedContrast),
        );
        await tester.pump(_shortPump);
        expect(filmLabRebuilds, greaterThanOrEqualTo(1));
        expect(toneCurvesRebuilds, greaterThanOrEqualTo(1));

        // Manual exposure ISO edit MUST rebuild controls when isAutoExposure == false.
        controller.setIso(_manualUpdatedIso);
        await tester.pump(_shortPump);
        filmLabRebuilds = 0;
        controller.setIso(_initialSensorIso);
        await tester.pump(_shortPump);
        expect(
          container.read(filmicStudioControllerProvider).isAutoExposure,
          isFalse,
        );
        expect(filmLabRebuilds, greaterThanOrEqualTo(1));
        expect(tester.takeException(), isNull);
      },
    );
  });
}

void _registerBatchedScopePainterTests() {
  group('S72.4.2 — Batched RgbParadePainter & VectorscopePainter Draw Calls',
      () {
    test(
      'RgbParadePainter and VectorscopePainter record <= 32 draw calls for full 64x64 non-zero density grids and respect strict shouldRepaint',
      () {
        const bridge = FilmicBridgeService();
        final frame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          recipe: bridge.defaultRecipe(),
          stockId: FilmStockId.chrome64,
          iso: _initialSensorIso,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 0.0,
          useBayerRawPipeline: true,
        );

        final fullVectorDensity = List<double>.generate(
          _scopeDensityDim * _scopeDensityDim,
          (i) =>
              _densityBaseFloor +
              (((i % _densityModulus) / _densityModulus) * _densitySpan),
          growable: false,
        );
        final fullParadeDensity = List<double>.generate(
          _paradeLaneCount * _scopeDensityDim * _scopeDensityDim,
          (i) =>
              _densityBaseFloor +
              (((i % _densityModulus) / _densityModulus) * _densitySpan),
          growable: false,
        );

        int countPainterCalls(CustomPainter painter) {
          final recorder = ui.PictureRecorder();
          final countingCanvas = _CountingCanvas(Canvas(recorder));
          painter.paint(countingCanvas, _scopeCanvasSize);
          recorder.endRecording().dispose();
          return countingCanvas.drawCallCount;
        }

        final paradeDensityPainter = RgbParadePainter(
          columns: frame.scopes.waveformColumns,
          densityBins: fullParadeDensity,
          densityRows: _scopeDensityDim,
        );
        final paradeDensityCalls = countPainterCalls(paradeDensityPainter);
        expect(paradeDensityCalls, greaterThan(0));
        expect(
          paradeDensityCalls,
          lessThanOrEqualTo(_maxAllowedScopeDrawCalls),
          reason:
              'RgbParadePainter must batch 3x64x64 density bins into <= 32 draw calls',
        );

        final paradeWaveformCalls = countPainterCalls(
          RgbParadePainter(columns: frame.scopes.waveformColumns),
        );
        expect(paradeWaveformCalls, greaterThan(0));
        expect(
          paradeWaveformCalls,
          lessThanOrEqualTo(_maxAllowedScopeDrawCalls),
        );

        final vectorDensityPainter = VectorscopePainter(
          scopes: frame.scopes,
          densityBins: fullVectorDensity,
          gridDim: _scopeDensityDim,
        );
        final vectorDensityCalls = countPainterCalls(vectorDensityPainter);
        expect(vectorDensityCalls, greaterThan(0));
        expect(
          vectorDensityCalls,
          lessThanOrEqualTo(_maxAllowedScopeDrawCalls),
          reason:
              'VectorscopePainter must batch 64x64 density bins into <= 32 draw calls',
        );

        final vectorWaveformCalls = countPainterCalls(
          VectorscopePainter(scopes: frame.scopes),
        );
        expect(vectorWaveformCalls, greaterThan(0));
        expect(
          vectorWaveformCalls,
          lessThanOrEqualTo(_maxAllowedScopeDrawCalls),
        );

        // Strict equality-checked shouldRepaint invariants.
        expect(
          paradeDensityPainter.shouldRepaint(
            RgbParadePainter(
              columns: frame.scopes.waveformColumns,
              densityBins: fullParadeDensity,
              densityRows: _scopeDensityDim,
            ),
          ),
          isFalse,
        );
        expect(
          paradeDensityPainter.shouldRepaint(
            RgbParadePainter(
              columns: frame.scopes.waveformColumns,
              densityBins: List<double>.from(fullParadeDensity),
              densityRows: _scopeDensityDim,
            ),
          ),
          isTrue,
        );
        expect(
          vectorDensityPainter.shouldRepaint(
            VectorscopePainter(
              scopes: frame.scopes,
              densityBins: fullVectorDensity,
              gridDim: _scopeDensityDim,
            ),
          ),
          isFalse,
        );
        expect(
          vectorDensityPainter.shouldRepaint(
            VectorscopePainter(
              scopes: frame.scopes,
              densityBins: List<double>.from(fullVectorDensity),
              gridDim: _scopeDensityDim,
            ),
          ),
          isTrue,
        );
      },
    );
  });
}

void _registerCornerHistogramClearanceTests() {
  group('S72.4.3 — Corner Mini-Histogram vs Top-Right Brightline Clearance',
      () {
    testWidgets(
      'ViewfinderTopRightOverlays clears the top-right brightline corner bracket across portrait, landscape, and desktop viewports',
      (tester) async {
        for (final viewport in const <Size>[
          _portraitPhoneViewport,
          _landscapePhoneViewport,
          _desktop1200Viewport,
          _desktop1440Viewport,
        ]) {
          tester.view.physicalSize = viewport;
          tester.view.devicePixelRatio = _unitDpr;

          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer();
            await selectCalibrationBench(container);
          });
          final controller =
              container.read(filmicStudioControllerProvider.notifier);
          controller.setShowMiniHistogram(true);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_settlePump);

          final frameFinder =
              find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame);
          final histFinder =
              find.byKey(FilmicViewfinderKeys.viewfinderCornerMiniHistogram);
          expect(frameFinder, findsOneWidget);
          expect(histFinder, findsOneWidget);

          final frameRect = tester.getRect(frameFinder);
          final histRect = tester.getRect(histFinder);

          final bracketRight =
              frameRect.right - LayoutConstants.rangefinderBrightlineInset;
          final bracketTop =
              frameRect.top + LayoutConstants.rangefinderBrightlineInset;
          final topRightBracketBounds = Rect.fromLTRB(
            bracketRight - LayoutConstants.rangefinderCornerBracketLength,
            bracketTop,
            bracketRight,
            bracketTop + LayoutConstants.rangefinderCornerBracketLength,
          );

          expect(
            histRect.overlaps(topRightBracketBounds),
            isFalse,
            reason:
                'Mini-histogram $histRect must not overlap top-right brightline bracket $topRightBracketBounds on $viewport',
          );
          expect(
            histRect.top,
            greaterThanOrEqualTo(
              topRightBracketBounds.bottom +
                  LayoutConstants.viewfinderCornerOverlayBracketGap -
                  _geometryTolerance,
            ),
            reason:
                'Mini-histogram must clear below the top-right bracket arm on $viewport',
          );
          expect(
            histRect.right,
            lessThanOrEqualTo(bracketRight + _geometryTolerance),
            reason:
                'Mini-histogram must remain cleanly inset inside the right brightline edge on $viewport',
          );
          expect(frameRect.contains(histRect.topLeft), isTrue);
          expect(frameRect.contains(histRect.bottomRight), isTrue);
          expect(tester.takeException(), isNull);

          await tester.pumpWidget(const SizedBox.shrink());
          await tester.pump();
          container.dispose();
        }
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      },
    );
  });
}

void _registerDarkroomVideoPlaySuppressionTests() {
  group('S72.4.4 — Darkroom Video Center Play Overlay Suppression', () {
    testWidgets(
      'Darkroom VideoRollItem suppresses center play button behind open portrait Overview & Metadata sheet and restores it when closed',
      (tester) async {
        for (final viewport in const <Size>[
          _portraitPhoneViewport,
          _foldPortraitViewport,
        ]) {
          tester.view.physicalSize = viewport;
          tester.view.devicePixelRatio = _unitDpr;

          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer();
            await selectCalibrationBench(container);
            final ctrl =
                container.read(filmicStudioControllerProvider.notifier);
            ctrl.setCaptureMode(CaptureMode.video);
            await ctrl.startVideoCapture();
            ctrl.advanceRecordingElapsed(_clipElapsed);
            await ctrl.stopVideoCapture();
          });
          final ctrl = container.read(filmicStudioControllerProvider.notifier)
            ..selectWorkspace(WorkspaceTab.darkroom);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pumpAndSettle();

          final centerPlayFinder =
              find.byKey(DarkroomVideoPreview.centerPlayKey);
          expect(centerPlayFinder, findsOneWidget);

          AnimatedOpacity centerPlayOpacity() => tester.widget<AnimatedOpacity>(
                find.ancestor(
                  of: centerPlayFinder,
                  matching: find.byType(AnimatedOpacity),
                ),
              );
          IgnorePointer centerPlayIgnore() => tester.widget<IgnorePointer>(
                find
                    .ancestor(
                      of: centerPlayFinder,
                      matching: find.byType(IgnorePointer),
                    )
                    .first,
              );

          expect(centerPlayOpacity().opacity, equals(_fullyOpaque));
          expect(centerPlayIgnore().ignoring, isFalse);

          // Open Overview & Metadata portrait bottom sheet -> center play fades out cleanly.
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
          expect(centerPlayOpacity().opacity, equals(_fullyHidden));
          expect(centerPlayIgnore().ignoring, isTrue);

          // Close Overview & Metadata sheet -> center play button returns cleanly.
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
          expect(centerPlayOpacity().opacity, equals(_fullyOpaque));
          expect(centerPlayIgnore().ignoring, isFalse);

          // Switch to landscape desktop -> side-docked Overview keeps center play visible.
          tester.view.physicalSize = _desktop1200Viewport;
          await tester.pumpAndSettle();
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
          expect(centerPlayOpacity().opacity, equals(_fullyOpaque));
          expect(centerPlayIgnore().ignoring, isFalse);

          ctrl.selectWorkspace(WorkspaceTab.viewfinder);
          await tester.pumpWidget(const SizedBox.shrink());
          await tester.pump();
          container.dispose();
        }
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      },
    );
  });
}

void _registerMonospaceFontTests() {
  group('S72.4.5 — Bundled Cross-Platform Monospace Web Font Consistency', () {
    test(
      'FilmicTheme and FilmRebateConstants target bundled Apache-2.0 Roboto Mono font assets',
      () {
        expect(
          FilmicTheme.monospaceFontFamily,
          equals(_expectedBundledMonoFamily),
        );
        expect(
          FilmRebateConstants.imprintFontFamily,
          equals(_expectedBundledMonoFamily),
        );
        final theme = FilmicTheme.buildDarkTheme();
        for (final style in <TextStyle?>[
          theme.textTheme.labelSmall,
          theme.textTheme.labelMedium,
          theme.textTheme.labelLarge,
          theme.textTheme.bodySmall,
          theme.textTheme.bodyMedium,
          theme.textTheme.bodyLarge,
          theme.textTheme.titleSmall,
          theme.textTheme.titleMedium,
          theme.textTheme.titleLarge,
          theme.textTheme.headlineSmall,
        ]) {
          expect(style, isNotNull);
          expect(style!.fontFamily, equals(_expectedBundledMonoFamily));
          expect(
            style.fontFeatures,
            contains(const FontFeature.tabularFigures()),
          );
        }
        for (final relPath in _bundledFontAssetRelPaths) {
          expect(
            File(relPath).existsSync(),
            isTrue,
            reason: 'Bundled monospace font asset $relPath must exist offline',
          );
        }
      },
    );
  });
}

void _registerGaplessBmpMemoryAndDisposeTests() {
  group('S72.4.6 — GaplessBmpImage Memory-Pressure Eviction & Dispose Safety',
      () {
    testWidgets(
      'GaplessBmpImage evicts LRU & stream caches on didHaveMemoryPressure and disposes late-arriving decoded images after widget disposal',
      (tester) async {
        addTearDown(() {
          GaplessBmpImage.debugImageDecoderOverride = null;
          GaplessBmpImage.clearCaches();
        });
        GaplessBmpImage.clearCaches();

        const bridge = FilmicBridgeService();
        final frameA = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          recipe: bridge.defaultRecipe(),
          stockId: FilmStockId.chrome64,
          iso: _initialSensorIso,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 0.0,
          useBayerRawPipeline: true,
        );
        final frameB = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.monochromeStillLife,
          recipe: bridge.presetForStock(FilmStockId.classicBw).recipe,
          stockId: FilmStockId.classicBw,
          iso: _initialSensorIso,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 1.0,
          useBayerRawPipeline: true,
        );

        await tester.runAsync(() async {
          await GaplessBmpImage.prewarmCache(frameA.gradedBmpBytes);
          await GaplessBmpImage.prewarmCache(frameB.gradedBmpBytes);
        });
        expect(GaplessBmpImage.debugCachedImageCount, equals(2));

        // Dispatch real OS memory-pressure callback through WidgetsBinding.
        tester.binding.handleMemoryPressure();
        await tester.pump();
        expect(GaplessBmpImage.debugCachedImageCount, equals(0));
        expect(GaplessBmpImage.debugRecentStreamCacheCount, equals(0));

        // Verify an in-flight prewarm decode cancelled by memory pressure disposes cleanly.
        final prewarmCompleter = Completer<ui.Image?>();
        GaplessBmpImage.debugImageDecoderOverride =
            (_) => prewarmCompleter.future;
        final latePrewarmImage = _createSyntheticUiImageSync();
        final prewarmFuture =
            GaplessBmpImage.prewarmCache(frameA.gradedBmpBytes);
        tester.binding.handleMemoryPressure();
        prewarmCompleter.complete(latePrewarmImage);
        await tester.runAsync(() => prewarmFuture);
        expect(latePrewarmImage.debugDisposed, isTrue);
        expect(GaplessBmpImage.debugCachedImageCount, equals(0));

        // Verify post-dispose safety: widget disposed mid-decode disposes the
        // late-arriving ui.Image immediately without calling setState or leaking into cache.
        final widgetDecodeCompleter = Completer<ui.Image?>();
        GaplessBmpImage.debugImageDecoderOverride =
            (_) => widgetDecodeCompleter.future;
        final lateWidgetImage = _createSyntheticUiImageSync();

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: GaplessBmpImage(
                bmpBytes: frameA.gradedBmpBytes,
                checkImageCache: true,
              ),
            ),
          ),
        );
        await tester.pump();

        // Dispose widget while decode is still pending.
        await tester.pumpWidget(const SizedBox.shrink());
        await tester.pump();

        // Complete decode AFTER disposal -> must dispose image cleanly and never throw.
        widgetDecodeCompleter.complete(lateWidgetImage);
        await tester.pump();

        expect(tester.takeException(), isNull);
        expect(lateWidgetImage.debugDisposed, isTrue);
        expect(GaplessBmpImage.debugCachedImageCount, equals(0));
        expect(GaplessBmpImage.debugRecentStreamCacheCount, equals(0));
      },
    );
  });
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  _registerRebuildIsolationTests();
  _registerBatchedScopePainterTests();
  _registerCornerHistogramClearanceTests();
  _registerDarkroomVideoPlaySuppressionTests();
  _registerMonospaceFontTests();
  _registerGaplessBmpMemoryAndDisposeTests();
}
