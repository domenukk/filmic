import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/scopes/rgb_parade_painter.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/scopes/vectorscope_painter.dart';
import 'package:filmic/src/rust/capture/orientation.dart' show GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitPixelRatio = 1.0;
const double _expectedSigmoidDynamicRangeEv = 16.0;
const int _expectedSigmoidId = 3;
const int _livePreviewW = 64, _livePreviewH = 48, _rgbChannels = 3;
const int _midGrayByte = 128, _bytesPerU16 = 2, _bracketBurstCount = 3;
const int _syntheticBayerVal = 12000;
const int _rasterW = 180, _rasterH = 100, _litThreshold = 20, _minLitPx = 60;
const int _densityDim = 16, _paradeCols = 8, _paradeRows = 16, _paradeLanes = 3;
const double _peakDensity = 0.85, _minBoxW = 28.0, _minBoxH = 20.0;
const double _minOpaqueAlpha = 0.90, _maxFrostedAlpha = 0.85, _hitEps = 0.5;
const Duration _settlePump = Duration(milliseconds: 240);

const List<Size> _testViewports = <Size>[
  Size(320.0, 568.0),
  Size(360.0, 640.0),
  Size(390.0, 844.0),
  Size(640.0, 360.0),
  Size(1024.0, 768.0),
];

/// Delegating bridge preserving `TonemapCurveMode.sigmoid` (`id: 3`) across
/// `syncActiveRecipe` before Wave S56.1 widens Rust `recipe_validation` to `0..=3`.
class _SigmoidPreservingBridgeService extends FilmicBridgeService {
  const _SigmoidPreservingBridgeService();

  @override
  FilmRecipe syncActiveRecipe(FilmRecipe recipe) {
    final synced = super.syncActiveRecipe(recipe);
    return recipe.typedTonemapMode == TonemapCurveMode.sigmoid
        ? synced.copyWith(tonemapMode: TonemapCurveMode.sigmoid.toRust())
        : synced;
  }
}

class _BracketBurstHardwareDriver implements HardwareCameraDriver {
  final StreamController<GravityVector> _gravity =
      StreamController<GravityVector>.broadcast();

  static final CapturedRgbCameraFrame _preview = CapturedRgbCameraFrame(
    width: _livePreviewW,
    height: _livePreviewH,
    rgbBytes: Uint8List(
      _livePreviewW * _livePreviewH * _rgbChannels,
    )..fillRange(0, _livePreviewW * _livePreviewH * _rgbChannels, _midGrayByte),
  );

  static Uint8List _buildBayerBytes() {
    final count = _livePreviewW * _livePreviewH;
    final samples = Uint16List(count)..fillRange(0, count, _syntheticBayerVal);
    return samples.buffer.asUint8List(0, count * _bytesPerU16);
  }

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: 'cam_main',
    deviceMake: 'TestMake',
    deviceModel: 'TestModel',
    cfaPattern: 'RGGB',
    sensorWidth: _livePreviewW,
    sensorHeight: _livePreviewH,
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
      Stream<CapturedRgbCameraFrame>.multi((c) => c.add(_preview));

  @override
  Stream<GravityVector> gravityVectors() => _gravity.stream;

  @override
  void stopLiveStream() {}

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final frameBytes = _buildBayerBytes();
    final negatives = List<CapturedNegative>.generate(
      _bracketBurstCount,
      (_) => InMemoryNegative(
        bytes: Uint8List.fromList(frameBytes),
        kind: NegativeKind.dng,
      ),
    );
    return HardwareCameraPhotoPayload(
      tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
      negatives: negatives,
      width: _livePreviewW,
      height: _livePreviewH,
      deviceMake: 'TestMake',
      deviceModel: 'TestModel',
      sensorOrientation: SensorMountOrientation.deg90,
      lensFacing: CameraLensFacing.back,
    );
  }

  Future<void> dispose() => _gravity.close();
}

Color? _extractBoxColor(Widget widget) => switch (widget) {
  ColoredBox(:final color) => color,
  DecoratedBox(decoration: BoxDecoration(:final color)) => color,
  Container(:final color?) => color,
  Container(decoration: BoxDecoration(:final color)) => color,
  _ => null,
};

Future<Uint8List> _rasterizePainter(
  WidgetTester tester,
  CustomPainter painter,
) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(
              width: _rasterW.toDouble(),
              height: _rasterH.toDouble(),
              child: CustomPaint(painter: painter),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  final boundary =
      boundaryKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  late final Uint8List rgba;
  await tester.runAsync(() async {
    final image = await boundary.toImage(pixelRatio: _unitPixelRatio);
    final byteData = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    image.dispose();
    rgba = byteData!.buffer.asUint8List();
  });
  return rgba;
}

int _countLitPixels(Uint8List rgba) {
  var lit = 0;
  for (var i = 0; i < rgba.length; i += 4) {
    if (rgba[i] > _litThreshold ||
        rgba[i + 1] > _litThreshold ||
        rgba[i + 2] > _litThreshold) {
      lit += 1;
    }
  }
  return lit;
}

Future<void> _verifySigmoidAndHardwareBracketPreservation() async {
  final hwDriver = _BracketBurstHardwareDriver();
  addTearDown(hwDriver.dispose);
  final hwService = CrossPlatformCameraService(driverOverride: hwDriver);
  final sigmoidContainer = createTestContainer(
    extraOverrides: <Override>[
      filmicBridgeServiceProvider.overrideWithValue(
        const _SigmoidPreservingBridgeService(),
      ),
      crossPlatformCameraServiceProvider.overrideWithValue(hwService),
    ],
  );
  addTearDown(hwService.dispose);

  final ctrl = sigmoidContainer.read(filmicStudioControllerProvider.notifier);
  await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  ctrl
    ..updateRecipe(
      sigmoidContainer
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .copyWith(tonemapMode: TonemapCurveMode.sigmoid.toRust()),
    )
    ..selectCaptureMode(CaptureMode.bracketHdr3x);
  await ctrl.triggerShutterCapture();
  await ctrl.waitForPendingCaptureFlushes();

  expect(
    sigmoidContainer
        .read(filmicStudioControllerProvider)
        .capturedRoll
        .first
        .recipeSnapshot
        .tonemapMode,
    equals(TonemapCurveMode.sigmoid.toRust()),
  );

  await ctrl.selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
  await ctrl.connectLiveCamera();
  for (final hwMode in const <TonemapCurveMode>[
    TonemapCurveMode.acesFilmic,
    TonemapCurveMode.sigmoid,
  ]) {
    ctrl
      ..updateRecipe(
        sigmoidContainer
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(tonemapMode: hwMode.toRust()),
      )
      ..selectCaptureMode(CaptureMode.bracketHdr3x);
    await ctrl.triggerShutterCapture();
    await ctrl.waitForPendingCaptureFlushes();

    expect(
      sigmoidContainer
          .read(filmicStudioControllerProvider)
          .capturedRoll
          .first
          .recipeSnapshot
          .tonemapMode,
      equals(hwMode.toRust()),
    );
  }
}

void _assertDarkroomScopesFrostedTranslucency(WidgetTester tester) {
  final scopesPanel = find.byType(ScopesHudPanel);
  final frostedWidget = tester.widget<FilmicFrostedOverlaySurface>(
    find.ancestor(
      of: scopesPanel,
      matching: find.byType(FilmicFrostedOverlaySurface),
    ),
  );
  expect(frostedWidget.surfaceAlpha, lessThan(_maxFrostedAlpha));

  final boxDescendants = find.descendant(
    of: scopesPanel,
    matching: find.byWidgetPredicate(
      (w) => w is ColoredBox || w is DecoratedBox || w is Container,
    ),
  );
  for (final element in boxDescendants.evaluate()) {
    final ro = element.renderObject;
    if (ro is! RenderBox ||
        !ro.hasSize ||
        ro.size.width < _minBoxW ||
        ro.size.height < _minBoxH) {
      continue;
    }
    final color = _extractBoxColor(element.widget);
    if (color != null) {
      expect(color.a, lessThan(_minOpaqueAlpha));
    }
  }
}

void _assertLiveScopeModePills(WidgetTester tester) {
  final rects = <Rect>[];
  // Scopes exposes three core non-overlapping modes (Dual = Hist + Wave,
  // RGB Parade, Vectorscope); standalone Hist / Wave and minimalHud are
  // omitted from the header.
  for (final mode in ScopesHudPanel.coreModes) {
    final pillKey = Key('scope_mode_pill_${mode.name}');
    expect(find.byKey(pillKey), findsOneWidget);
    final rect = tester.getRect(find.byKey(pillKey));
    expect(
      rect.width,
      greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
    );
    expect(
      rect.height,
      greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
    );
    for (final prev in rects) {
      expect(rect.deflate(_hitEps).overlaps(prev.deflate(_hitEps)), isFalse);
    }
    rects.add(rect);
  }

  for (final mode in const <ScopeDisplayMode>[
    ScopeDisplayMode.rgbParade,
    ScopeDisplayMode.vectorscope,
  ]) {
    final iconWidget = tester.widget<ScopeModeVectorIcon>(
      find.descendant(
        of: find.byKey(Key('scope_mode_pill_${mode.name}')),
        matching: find.byType(ScopeModeVectorIcon),
      ),
    );
    expect(iconWidget.color, equals(FilmicColors.seleniumSecondary));
  }
}

Future<void> _verifyScopesViewport(WidgetTester tester, Size viewport) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitPixelRatio;

  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
    final c = container.read(filmicStudioControllerProvider.notifier);
    await c.triggerShutterCapture();
    await c.waitForPendingCaptureFlushes();
  });

  final controller = container.read(filmicStudioControllerProvider.notifier);
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settlePump);

  controller.setShowLiveScopes(true);
  await tester.pump(_settlePump);
  expect(find.byType(ScopesHudPanel), findsOneWidget);
  expect(tester.takeException(), isNull);
  _assertLiveScopeModePills(tester);

  await tester.tap(
    find.byKey(Key('scope_mode_pill_${ScopeDisplayMode.rgbParade.name}')),
  );
  await tester.pump(_settlePump);
  expect(
    find.byWidgetPredicate(
      (w) => w is CustomPaint && w.painter is RgbParadePainter,
    ),
    findsOneWidget,
  );
  expect(tester.takeException(), isNull);

  await tester.tap(
    find.byKey(Key('scope_mode_pill_${ScopeDisplayMode.vectorscope.name}')),
  );
  await tester.pump(_settlePump);
  expect(
    find.byWidgetPredicate(
      (w) => w is CustomPaint && w.painter is VectorscopePainter,
    ),
    findsOneWidget,
  );
  for (final prefix in const <String>[
    StringConstants.scopesShadowsPrefix,
    StringConstants.scopesHighlightsPrefix,
    StringConstants.scopesWhiteBalancePrefix,
  ]) {
    expect(find.bySemanticsLabel(RegExp('^$prefix')), findsOneWidget);
  }
  expect(tester.takeException(), isNull);

  controller.selectWorkspace(WorkspaceTab.darkroom);
  await tester.pump(_settlePump);
  await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
  await tester.pump(_settlePump);

  for (final drawerMode in const <ScopeDisplayMode>[
    ScopeDisplayMode.rgbParade,
    ScopeDisplayMode.vectorscope,
  ]) {
    controller.selectScopeDisplayMode(drawerMode);
    await tester.pump(_settlePump);
    _assertDarkroomScopesFrostedTranslucency(tester);
    expect(tester.takeException(), isNull);
  }

  await tester.pumpWidget(const SizedBox.shrink());
  await tester.pump();
  container.dispose();
}

void _registerTonemapTests() {
  group(
    'S54.2 TonemapCurveMode.sigmoid & Bracket HDR tonemapMode Preservation',
    () {
      testWidgets(
        '1. TonemapCurveMode.sigmoid (id == 3) round-trips fromId and updates recipe.tonemapMode == 3 in RawSensorPanel',
        (tester) async {
          expect(TonemapCurveMode.sigmoid.id, equals(_expectedSigmoidId));
          expect(
            TonemapCurveMode.sigmoid.code,
            StringConstants.tonemapSigmoidCode,
          );
          expect(
            TonemapCurveMode.sigmoid.label,
            StringConstants.tonemapSigmoidLabel,
          );
          expect(
            TonemapCurveMode.sigmoid.dynamicRangeEv,
            _expectedSigmoidDynamicRangeEv,
          );
          expect(
            TonemapCurveMode.fromId(_expectedSigmoidId),
            TonemapCurveMode.sigmoid,
          );

          const bridge = FilmicBridgeService();
          var currentRecipe = bridge.defaultRecipe();
          expect(
            currentRecipe.tonemapMode,
            TonemapCurveMode.agxDefault.toRust(),
          );

          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    child: RawSensorPanel(
                      recipe: currentRecipe,
                      onUpdateRecipe: (updated) =>
                          setState(() => currentRecipe = updated),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          final pipelineRow = find.byKey(
            const Key('s92_sensor_color_pipeline_disclosure'),
          );
          await tester.ensureVisible(pipelineRow);
          await tester.tap(pipelineRow);
          await tester.pump();
          final sigmoidPill = find.byKey(const Key('raw_tonemap_Sigmoid'));
          await tester.ensureVisible(sigmoidPill);
          await tester.pumpAndSettle();
          await tester.tap(sigmoidPill);
          await tester.pump();

          expect(
            currentRecipe.tonemapMode,
            equals(TonemapCurveMode.sigmoid.toRust()),
          );
          expect(
            currentRecipe.typedTonemapMode,
            equals(TonemapCurveMode.sigmoid),
          );
        },
      );

      test(
        '2. CaptureMode.bracketHdr3x preserves non-default tonemapMode (ACES, Reinhard & Sigmoid) across synthetic and hardware captures instead of clobbering to 0',
        () async {
          final benchContainer = createTestContainer();
          await selectCalibrationBench(benchContainer);
          final benchCtrl = benchContainer.read(
            filmicStudioControllerProvider.notifier,
          );

          for (final expectedMode in const <TonemapCurveMode>[
            TonemapCurveMode.acesFilmic,
            TonemapCurveMode.reinhardExtended,
          ]) {
            final base = benchContainer
                .read(filmicStudioControllerProvider)
                .activeRecipe;
            benchCtrl
              ..updateRecipe(base.copyWith(tonemapMode: expectedMode.toRust()))
              ..selectCaptureMode(CaptureMode.bracketHdr3x);
            await benchCtrl.triggerShutterCapture();
            await benchCtrl.waitForPendingCaptureFlushes();

            final shot = benchContainer
                .read(filmicStudioControllerProvider)
                .capturedRoll
                .first;
            expect(
              shot.recipeSnapshot.tonemapMode,
              equals(expectedMode.toRust()),
            );
            expect(shot.recipeSnapshot.typedTonemapMode, equals(expectedMode));
          }

          await _verifySigmoidAndHardwareBracketPreservation();
        },
      );
    },
  );
}

Future<void> _verifyDensityBinRasters(
  WidgetTester tester,
  FrameScopes colorScopes,
  Uint8List paradeColorRgba,
  Uint8List vectorColorRgba,
) async {
  final vectorDensity = List<double>.filled(_densityDim * _densityDim, 0)
    ..[(_densityDim * 5) + 6] = _peakDensity
    ..[(_densityDim * 6) + 5] = _peakDensity;
  final vectorDensityRgba = await _rasterizePainter(
    tester,
    VectorscopePainter(
      scopes: colorScopes,
      densityBins: vectorDensity,
      gridDim: _densityDim,
    ),
  );
  expect(vectorDensityRgba, isNot(equals(vectorColorRgba)));

  final paradeDensity =
      List<double>.filled(_paradeLanes * _paradeCols * _paradeRows, 0)
        ..[4] = _peakDensity
        ..[(_paradeCols * _paradeRows) + 9] = _peakDensity;
  final paradeDensityRgba = await _rasterizePainter(
    tester,
    RgbParadePainter(
      columns: colorScopes.waveformColumns,
      densityBins: paradeDensity,
      densityRows: _paradeRows,
    ),
  );
  expect(paradeDensityRgba, isNot(equals(paradeColorRgba)));
}

void _registerScopesUiTests() {
  group('S54.2 RgbParadePainter, VectorscopePainter & ScopesHudPanel UI Craft', () {
    testWidgets(
      '3. RgbParadePainter and VectorscopePainter render distinct live traces and precomputed density bins',
      (tester) async {
        const bridge = FilmicBridgeService();
        final colorFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          recipe: bridge.defaultRecipe(),
          stockId: FilmStockId.chrome64,
          iso: 100,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 0.0,
          useBayerRawPipeline: true,
        );
        final monoFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.monochromeStillLife,
          recipe: bridge.presetForStock(FilmStockId.classicBw).recipe,
          stockId: FilmStockId.classicBw,
          iso: 400,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 0.0,
          useBayerRawPipeline: true,
        );

        final paradeColorRgba = await _rasterizePainter(
          tester,
          RgbParadePainter(columns: colorFrame.scopes.waveformColumns),
        );
        final vectorColorRgba = await _rasterizePainter(
          tester,
          VectorscopePainter(scopes: colorFrame.scopes),
        );
        final vectorMonoRgba = await _rasterizePainter(
          tester,
          VectorscopePainter(scopes: monoFrame.scopes),
        );
        expect(_countLitPixels(paradeColorRgba), greaterThan(_minLitPx));
        expect(_countLitPixels(vectorColorRgba), greaterThan(_minLitPx));
        expect(paradeColorRgba, isNot(equals(vectorColorRgba)));
        expect(vectorColorRgba, isNot(equals(vectorMonoRgba)));
        await _verifyDensityBinRasters(
          tester,
          colorFrame.scopes,
          paradeColorRgba,
          vectorColorRgba,
        );
      },
    );

    testWidgets(
      '4. ScopesHudPanel renders rgbParade & vectorscope across 320..1024dp viewports with 0 overflows, 44dp monochrome pills, preserved telemetry semantics, and translucent frosted compatibility',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          for (final viewport in _testViewports) {
            await _verifyScopesViewport(tester, viewport);
          }
        } finally {
          semanticsHandle.dispose();
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        }
      },
    );
  });
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  _registerTonemapTests();
  _registerScopesUiTests();
}
