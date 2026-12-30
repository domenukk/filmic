import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/hsl_color_mixer_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/scopes/rgb_parade_painter.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/scopes/vectorscope_painter.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitPixelRatio = 1.0, _maxAllowedScopeBgAlpha = 0.3201;
const double _minBoxDimension = 20.0, _floatEps = 1e-4, _hueEps = 0.2;
const int _expectedVectorscopeBins = 4096, _expectedRgbParadeBins = 12288;
const int _rasterWidth = 180, _rasterHeight = 104;
const int _litChannelThreshold = 20, _minLitPixels = 50;
const int _synthRgbWidth = 48, _synthRgbHeight = 36, _rgbChannels = 3;
const int _jpegMarkerPrefix = 0xFF, _jpegSoiCode = 0xD8;
const Duration _settlePump = Duration(milliseconds: 120);
const Size _phoneViewport = Size(390.0, 844.0);

const List<Size> _scopeViewports = <Size>[
  Size(320.0, 568.0),
  Size(390.0, 844.0),
  Size(1024.0, 768.0),
];

const List<double> _bandTargetHueShifts = <double>[
  -24.0,
  -16.0,
  -8.0,
  6.0,
  12.0,
  18.0,
  24.0,
  -12.0,
];

Color? _extractBackgroundColor(Widget widget) {
  if (widget is ColoredBox) {
    return widget.color;
  }
  if (widget is DecoratedBox) {
    final dec = widget.decoration;
    return dec is BoxDecoration ? dec.color : null;
  }
  if (widget is Container) {
    if (widget.color != null) {
      return widget.color;
    }
    final dec = widget.decoration;
    return dec is BoxDecoration ? dec.color : null;
  }
  return null;
}

void _assertScopesHudTranslucency(WidgetTester tester, Finder panelFinder) {
  final descendants = find.descendant(
    of: panelFinder,
    matching: find.byWidgetPredicate(
      (w) => w is ColoredBox || w is DecoratedBox || w is Container,
    ),
  );
  for (final element in descendants.evaluate()) {
    final ro = element.renderObject;
    if (ro is! RenderBox ||
        !ro.hasSize ||
        ro.size.width < _minBoxDimension ||
        ro.size.height < _minBoxDimension) {
      continue;
    }
    final color = _extractBackgroundColor(element.widget);
    if (color != null) {
      expect(
        color.a,
        lessThanOrEqualTo(_maxAllowedScopeBgAlpha),
        reason: 'ScopesHudPanel child box must stay translucent (<= 0.32)',
      );
    }
  }
}

Future<Uint8List> _rasterizeScopePanel(
  WidgetTester tester,
  Widget child,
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
              width: _rasterWidth.toDouble(),
              height: _rasterHeight.toDouble(),
              child: child,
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
    if (rgba[i] > _litChannelThreshold ||
        rgba[i + 1] > _litChannelThreshold ||
        rgba[i + 2] > _litChannelThreshold) {
      lit += 1;
    }
  }
  return lit;
}

Uint8List _buildVividGradientRgb(int width, int height) {
  final out = Uint8List(width * height * _rgbChannels);
  var offset = 0;
  for (var y = 0; y < height; y++) {
    for (var x = 0; x < width; x++) {
      out[offset] = ((x * 255) ~/ width).clamp(0, 255);
      out[offset + 1] = ((y * 255) ~/ height).clamp(0, 255);
      out[offset + 2] = (255 - ((x * 200) ~/ width)).clamp(0, 255);
      offset += _rgbChannels;
    }
  }
  return out;
}

FrameScopes _stripDensityBins(FrameScopes src) => FrameScopes(
  lumaHistogram: src.lumaHistogram,
  redHistogram: src.redHistogram,
  greenHistogram: src.greenHistogram,
  blueHistogram: src.blueHistogram,
  waveformColumns: src.waveformColumns,
  shadowClippingRatio: src.shadowClippingRatio,
  highlightClippingRatio: src.highlightClippingRatio,
  meanLumaIre: src.meanLumaIre,
  dynamicRangeStops: src.dynamicRangeStops,
  focusSharpnessScore: src.focusSharpnessScore,
  estimatedTemperatureK: src.estimatedTemperatureK,
  estimatedTint: src.estimatedTint,
  vectorscopeBins: Float32List(0),
  rgbParadeBins: Float32List(0),
);

void _registerLive2dScopesBindingTests() {
  group(
    'S57.2b Deliverable 1 — Live Rust 2D Vectorscope & RGB Parade Binding',
    () {
      testWidgets(
        '1. ScopesHudPanel binds live Rust FrameScopes.vectorscopeBins (4,096) & rgbParadeBins (12,288) without copying, keeps alpha <= 0.32, and falls back cleanly when empty',
        (tester) async {
          const bridge = FilmicBridgeService();
          final frame = bridge.renderSimulatedViewfinderFrame(
            scene: SyntheticScenePreset.colorCheckerStudio,
            recipe: bridge.defaultRecipe(),
            stockId: FilmStockId.chrome64,
            iso: 100,
            shutterSpeedS: 1.0 / 125.0,
            focusDistanceM: 1.2,
            timeSec: 0.0,
            useBayerRawPipeline: true,
          );
          final scopes = frame.scopes;
          expect(
            scopes.vectorscopeBins.length,
            equals(_expectedVectorscopeBins),
          );
          expect(scopes.rgbParadeBins.length, equals(_expectedRgbParadeBins));
          expect(scopes.vectorscopeBins.any((v) => v > 0.0), isTrue);
          expect(scopes.rgbParadeBins.any((v) => v > 0.0), isTrue);

          for (final viewport in _scopeViewports) {
            tester.view.physicalSize = viewport;
            tester.view.devicePixelRatio = _unitPixelRatio;
            var activeMode = ScopeDisplayMode.rgbParade;

            await tester.pumpWidget(
              MaterialApp(
                home: Scaffold(
                  body: StatefulBuilder(
                    builder: (context, setState) => ScopesHudPanel(
                      scopes: scopes,
                      displayMode: activeMode,
                      onSelectDisplayMode: (m) =>
                          setState(() => activeMode = m),
                      onCalibrateOneShotAwb: () {},
                      compact: true,
                    ),
                  ),
                ),
              ),
            );
            await tester.pump();
            expect(tester.takeException(), isNull);

            final paradePaint = tester.widget<CustomPaint>(
              find.byWidgetPredicate(
                (w) => w is CustomPaint && w.painter is RgbParadePainter,
              ),
            );
            final paradePainter = paradePaint.painter! as RgbParadePainter;
            expect(
              identical(paradePainter.densityBins, scopes.rgbParadeBins),
              isTrue,
            );
            expect(
              RgbParadePainter(
                columns: scopes.waveformColumns,
                densityBins: scopes.rgbParadeBins,
              ).densityBins!.length,
              equals(_expectedRgbParadeBins),
            );
            _assertScopesHudTranslucency(tester, find.byType(ScopesHudPanel));

            await tester.tap(
              find.byKey(
                Key('scope_mode_pill_${ScopeDisplayMode.vectorscope.name}'),
              ),
            );
            await tester.pump();
            expect(tester.takeException(), isNull);

            final vectorPaint = tester.widget<CustomPaint>(
              find.byWidgetPredicate(
                (w) => w is CustomPaint && w.painter is VectorscopePainter,
              ),
            );
            final vectorPainter = vectorPaint.painter! as VectorscopePainter;
            expect(
              identical(vectorPainter.densityBins, scopes.vectorscopeBins),
              isTrue,
            );
            _assertScopesHudTranslucency(tester, find.byType(ScopesHudPanel));
          }

          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
          await _verifyRasterAndFallback(tester, scopes);
        },
      );
    },
  );
}

Future<void> _verifyRasterAndFallback(
  WidgetTester tester,
  FrameScopes liveScopes,
) async {
  final emptyScopes = _stripDensityBins(liveScopes);

  final liveVectorRgba = await _rasterizeScopePanel(
    tester,
    CustomPaint(
      painter: VectorscopePainter(
        scopes: liveScopes,
        densityBins: liveScopes.vectorscopeBins,
      ),
    ),
  );
  final fallbackVectorRgba = await _rasterizeScopePanel(
    tester,
    CustomPaint(painter: VectorscopePainter(scopes: emptyScopes)),
  );
  expect(_countLitPixels(liveVectorRgba), greaterThan(_minLitPixels));
  expect(liveVectorRgba, isNot(equals(fallbackVectorRgba)));

  final liveParadeRgba = await _rasterizeScopePanel(
    tester,
    CustomPaint(
      painter: RgbParadePainter(
        columns: liveScopes.waveformColumns,
        densityBins: liveScopes.rgbParadeBins,
      ),
    ),
  );
  final fallbackParadeRgba = await _rasterizeScopePanel(
    tester,
    CustomPaint(
      painter: RgbParadePainter(columns: emptyScopes.waveformColumns),
    ),
  );
  expect(_countLitPixels(liveParadeRgba), greaterThan(_minLitPixels));
  expect(liveParadeRgba, isNot(equals(fallbackParadeRgba)));

  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: ScopesHudPanel(
          scopes: emptyScopes,
          displayMode: ScopeDisplayMode.vectorscope,
          onSelectDisplayMode: (_) {},
          onCalibrateOneShotAwb: null,
        ),
      ),
    ),
  );
  await tester.pump();
  final emptyVectorPaint = tester.widget<CustomPaint>(
    find.byWidgetPredicate(
      (w) => w is CustomPaint && w.painter is VectorscopePainter,
    ),
  );
  expect((emptyVectorPaint.painter! as VectorscopePainter).densityBins, isNull);
}

TactileDialRow _dialByKey(WidgetTester tester, Key dialKey) =>
    tester.widget<TactileDialRow>(
      find.ancestor(
        of: find.byKey(dialKey),
        matching: find.byType(TactileDialRow),
      ),
    );

void _registerHsl8BandHueTests() {
  group('S57.2b Deliverable 2 & 3 — 8-Band HSL Hue Shift (-30°..+30°)', () {
    testWidgets(
      '2. HslColorMixerPanel drives hslHueRed..hslHueMagenta across all 8 bands, shows active indicator dots, and resets on double-tap',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = _unitPixelRatio;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        var recipe = const FilmicBridgeService().defaultRecipe();
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: StatefulBuilder(
                  builder: (context, setState) => HslColorMixerPanel(
                    recipe: recipe,
                    onUpdateRecipe: (u) => setState(() => recipe = u),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        for (var i = 0; i < HslColorBand.values.length; i++) {
          final band = HslColorBand.values[i];
          final targetShift = _bandTargetHueShifts[i];
          final dotKey = Key('hsl_band_active_dot_${band.name}');
          expect(find.byKey(dotKey), findsNothing);
          await tester.tap(
            find.byKey(
              Key('${StringConstants.hslBandSwatchKeyPrefix}${band.name}'),
            ),
          );
          await tester.pump();

          const hueLabel = HslColorMixerPanel.bandHueLabel;
          final hueDial = _dialByKey(tester, FilmicFilmLabKeys.hslBandHueDial);
          expect(hueDial.label, equals(hueLabel));
          expect(hueDial.semanticsLabel, equals('${band.label} $hueLabel'));
          expect(hueDial.min, equals(AppConstants.minHslBandHueDeg));
          expect(hueDial.max, equals(AppConstants.maxHslBandHueDeg));
          expect(
            hueDial.defaultValue,
            equals(LayoutConstants.hslNeutralHueDeg),
          );

          hueDial.onChanged(targetShift);
          await tester.pump();
          expect(recipe.hueForBand(band), closeTo(targetShift, _floatEps));
          expect(find.byKey(dotKey), findsOneWidget);

          await tester.tap(find.text(hueLabel));
          await tester.pump(_settlePump);
          await tester.tap(find.text(hueLabel));
          await tester.pump(_settlePump);
          expect(recipe.hueForBand(band), closeTo(0.0, _floatEps));
          expect(find.byKey(dotKey), findsNothing);
        }
        expect(tester.takeException(), isNull);
      },
    );
  });
}

void _registerFilmLabControllerAndFfiIntegrationTests() {
  group(
    'S57.2b Deliverable 3 & 4 — Chemistry, Format, Keystone & RAW Detail End-to-End',
    () {
      testWidgets(
        '3. Film Lab Tone, Grain & Sensor panels update FilmicStudioController state and grade through Rust renderLiveViewfinderFrame & developRgbImage',
        (tester) async {
          tester.view.physicalSize = _phoneViewport;
          tester.view.devicePixelRatio = _unitPixelRatio;
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
          });

          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer();
            await selectCalibrationBench(container);
          });
          addTearDown(container.dispose);

          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          controller.selectWorkspace(WorkspaceTab.filmLab);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const MaterialApp(
                home: Scaffold(body: FilmLabWorkspace()),
              ),
            ),
          );
          await tester.pump(_settlePump);

          await _verifyToneChemistryControls(tester, container, controller);
          await _verifyGrainFormatAndKeystoneControls(
            tester,
            container,
            controller,
          );
          await _verifyRawCaptureDetailAndRustFfi(
            tester,
            container,
            controller,
          );
        },
      );

      test(
        '4. FilmFormatGaugeOption.fromCode exhaustive mapping & FilmRecipe 15-field copyWith / JSON / DeepLink / FilmSim round-trip',
        _verifyEnumAndRecipeRoundTrip,
      );
    },
  );
}

Future<void> _verifyToneChemistryControls(
  WidgetTester tester,
  ProviderContainer container,
  FilmicStudioController controller,
) async {
  controller.selectFilmLabSection(FilmLabSection.toneCurves);
  await tester.pump(_settlePump);
  expect(find.byType(ToneCurvesPanel), findsOneWidget);

  controller.selectFilmLabSection(FilmLabSection.splitToning);
  await tester.pump(_settlePump);
  expect(find.text('Negative Scan'), findsOneWidget);

  final negOn = find.byKey(const Key('negative_scan_on_chip'));
  await tester.ensureVisible(negOn);
  await tester.pumpAndSettle();
  await tester.tap(negOn);
  await tester.pump(_settlePump);
  expect(
    container
        .read(filmicStudioControllerProvider)
        .activeRecipe
        .negativeScanInversion,
    isTrue,
  );

  controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
  await tester.pump(_settlePump);
  expect(find.text(StringConstants.chemistryEdgeAcutanceLabel), findsOneWidget);

  _dialByKey(tester, const Key('chemistry_dial_edge_acutance')).onChanged(0.64);
  await tester.pump(_settlePump);
  expect(
    container
        .read(filmicStudioControllerProvider)
        .activeRecipe
        .dirCouplerStrength,
    closeTo(0.64, _floatEps),
  );
}

Future<void> _verifyGrainFormatAndKeystoneControls(
  WidgetTester tester,
  ProviderContainer container,
  FilmicStudioController controller,
) async {
  controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
  await tester.pump(_settlePump);
  expect(find.byType(GrainAndOpticsPanel), findsOneWidget);
  expect(find.text(StringConstants.opticsFilmFormatLabel), findsOneWidget);

  for (final option in FilmFormatGaugeOption.values) {
    final pill = find.byKey(Key('film_format_gauge_${option.name}'));
    await tester.ensureVisible(pill);
    await tester.pump();
    await tester.tap(pill);
    await tester.pump(_settlePump);
    final active = container.read(filmicStudioControllerProvider).activeRecipe;
    expect(active.filmFormatGauge, equals(option.toRust()));
    expect(active.typedFilmFormatGauge, equals(option));
  }

  const horizonKey = Key('optic_dial_horizon_roll');
  // Live-camera Film Lab hides per-photo perspective sliders until grading a captured still.
  expect(find.byKey(horizonKey), findsNothing);
  await tester.runAsync(() async {
    await controller.triggerShutterCapture();
    await controller.waitForPendingCaptureFlushes();
  });
  controller
    ..openSelectedPhotoInFilmLab()
    ..selectFilmLabSection(FilmLabSection.grainAndOptics);
  await tester.pump(_settlePump);

  await tester.ensureVisible(find.byKey(horizonKey));
  await tester.pump();
  expect(find.text(StringConstants.opticsHorizonLabel), findsOneWidget);
  expect(find.text(StringConstants.opticsVerticalTiltLabel), findsOneWidget);
  expect(find.text(StringConstants.opticsHorizontalTiltLabel), findsOneWidget);

  _dialByKey(tester, horizonKey).onChanged(6.5);
  await tester.pump();
  _dialByKey(tester, const Key('optic_dial_keystone_pitch')).onChanged(-0.22);
  await tester.pump();
  _dialByKey(tester, const Key('optic_dial_keystone_yaw')).onChanged(0.18);
  await tester.pump(_settlePump);

  final tilted = container.read(filmicStudioControllerProvider).activeRecipe;
  expect(tilted.horizonRollDeg, closeTo(6.5, _floatEps));
  expect(tilted.keystonePitch, closeTo(-0.22, _floatEps));
  expect(tilted.keystoneYaw, closeTo(0.18, _floatEps));

  final resetBtn = find.byKey(const Key('optics_reset_perspective_button'));
  expect(resetBtn, findsOneWidget);
  await tester.ensureVisible(resetBtn);
  await tester.tap(resetBtn);
  await tester.pump(_settlePump);

  final resetRecipe = container
      .read(filmicStudioControllerProvider)
      .activeRecipe;
  expect(resetRecipe.horizonRollDeg, closeTo(0.0, _floatEps));
  expect(resetRecipe.keystonePitch, closeTo(0.0, _floatEps));
  expect(resetRecipe.keystoneYaw, closeTo(0.0, _floatEps));
}

Future<void> _verifyRawCaptureDetailAndRustFfi(
  WidgetTester tester,
  ProviderContainer container,
  FilmicStudioController controller,
) async {
  controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
  await tester.pump(_settlePump);
  expect(find.byType(RawSensorPanel), findsOneWidget);

  const detailKey = Key('raw_dial_capture_detail');
  await tester.ensureVisible(find.byKey(detailKey));
  await tester.pump();
  expect(find.text(StringConstants.rawCaptureDetailLabel), findsOneWidget);

  _dialByKey(tester, detailKey).onChanged(0.72);
  await tester.pump(_settlePump);

  final s57Recipe = container
      .read(filmicStudioControllerProvider)
      .activeRecipe
      .copyWith(
        hslHueRed: 14.0,
        hslHueGreen: -18.0,
        filmFormatGauge: FilmFormatGaugeOption.super8.toRust(),
        horizonRollDeg: 3.5,
        keystonePitch: -0.14,
        keystoneYaw: 0.10,
      );
  controller.updateRecipe(s57Recipe);
  await tester.pump(_settlePump);

  const bridge = FilmicBridgeService();
  final liveOut = bridge.renderSimulatedViewfinderFrame(
    scene: SyntheticScenePreset.highContrastArchitecture,
    recipe: container.read(filmicStudioControllerProvider).activeRecipe,
    stockId: FilmStockId.sundayMorning,
    iso: 400,
    shutterSpeedS: 1.0 / 125.0,
    focusDistanceM: 2.0,
    timeSec: 0.2,
    useBayerRawPipeline: true,
    width: _synthRgbWidth,
    height: _synthRgbHeight,
  );
  expect(liveOut.gradedBmpBytes, isNotEmpty);
  expect(
    liveOut.scopes.vectorscopeBins.length,
    equals(_expectedVectorscopeBins),
  );
  expect(liveOut.scopes.rgbParadeBins.length, equals(_expectedRgbParadeBins));

  final rgbInput = _buildVividGradientRgb(_synthRgbWidth, _synthRgbHeight);
  final neutralJpeg = bridge.developRgbFrame(
    rgbBytes: rgbInput,
    width: _synthRgbWidth,
    height: _synthRgbHeight,
    recipe: bridge.defaultRecipe(),
    stockId: FilmStockId.sundayMorning,
  );
  final gradedJpeg = bridge.developRgbFrame(
    rgbBytes: rgbInput,
    width: _synthRgbWidth,
    height: _synthRgbHeight,
    recipe: container.read(filmicStudioControllerProvider).activeRecipe,
    stockId: FilmStockId.sundayMorning,
  );
  expect(gradedJpeg.jpegBytes.length, greaterThan(64));
  expect(gradedJpeg.jpegBytes[0], equals(_jpegMarkerPrefix));
  expect(gradedJpeg.jpegBytes[1], equals(_jpegSoiCode));
  expect(gradedJpeg.jpegBytes, isNot(equals(neutralJpeg.jpegBytes)));
  expect(tester.takeException(), isNull);
}

void _verifyEnumAndRecipeRoundTrip() {
  expect(FilmFormatGaugeOption.values.length, equals(7));
  for (var code = 0; code <= 6; code++) {
    final option = FilmFormatGaugeOption.fromCode(code);
    expect(option.code, equals(code));
    expect(option.isStockDefault, equals(code == 0));
  }
  expect(
    FilmFormatGaugeOption.fromCode(-1),
    equals(FilmFormatGaugeOption.stockDefault),
  );
  expect(
    FilmFormatGaugeOption.fromCode(99),
    equals(FilmFormatGaugeOption.stockDefault),
  );

  const bridge = FilmicBridgeService();
  final base = bridge.defaultRecipe();
  final customized = base.copyWith(
    hslHueRed: -28.0,
    hslHueOrange: -19.0,
    hslHueYellow: -11.0,
    hslHueGreen: 7.0,
    hslHueAqua: 15.0,
    hslHueBlue: 22.0,
    hslHuePurple: -6.0,
    hslHueMagenta: 29.0,
    filmFormatGauge: FilmFormatGaugeOption.medium6x7.toRust(),
    captureSharpening: 0.68,
    dirCouplerStrength: 0.54,
    negativeScanInversion: true,
    horizonRollDeg: -7.5,
    keystonePitch: 0.26,
    keystoneYaw: -0.32,
  );

  final jsonRoundTrip = bridge.fromJson(bridge.toJson(customized));
  final linkRoundTrip = bridge.decodeDeepLink(
    bridge.encodeDeepLink(customized),
  );
  for (final rt in <FilmRecipe>[customized, jsonRoundTrip, linkRoundTrip]) {
    expect(rt.hslHueRed, closeTo(-28.0, _hueEps));
    expect(rt.hslHueOrange, closeTo(-19.0, _hueEps));
    expect(rt.hslHueYellow, closeTo(-11.0, _hueEps));
    expect(rt.hslHueGreen, closeTo(7.0, _hueEps));
    expect(rt.hslHueAqua, closeTo(15.0, _hueEps));
    expect(rt.hslHueBlue, closeTo(22.0, _hueEps));
    expect(rt.hslHuePurple, closeTo(-6.0, _hueEps));
    expect(rt.hslHueMagenta, closeTo(29.0, _hueEps));
    expect(
      rt.filmFormatGauge,
      equals(FilmFormatGaugeOption.medium6x7.toRust()),
    );
    expect(rt.captureSharpening, closeTo(0.68, _floatEps));
    expect(rt.dirCouplerStrength, closeTo(0.54, _floatEps));
    expect(rt.negativeScanInversion, isTrue);
    expect(rt.horizonRollDeg, closeTo(-7.5, _floatEps));
    expect(rt.keystonePitch, closeTo(0.26, _floatEps));
    expect(rt.keystoneYaw, closeTo(-0.32, _floatEps));
  }

  final sim = customized.extractFilmSim(defaultNeutral: base);
  expect(sim.hslHueRed, closeTo(-28.0, _floatEps));
  expect(sim.filmFormatGauge, equals(FilmFormatGaugeOption.medium6x7.toRust()));
  expect(sim.dirCouplerStrength, closeTo(0.54, _floatEps));
  // Layer 1 (NegativeDevelopState) excludes negativeScanInversion from extracted Film Sims.
  expect(sim.negativeScanInversion, isFalse);
  expect(sim.captureSharpening, closeTo(0.0, _floatEps));
  expect(sim.horizonRollDeg, closeTo(0.0, _floatEps));
  expect(sim.keystonePitch, closeTo(0.0, _floatEps));
  expect(sim.keystoneYaw, closeTo(0.0, _floatEps));

  final reapplied = base
      .copyWith(
        hslHueBlue: 17.0,
        filmFormatGauge: FilmFormatGaugeOption.large4x5.toRust(),
        dirCouplerStrength: 0.42,
        negativeScanInversion: true,
      )
      .applyFilmSimPreservingRawDevelop(customized);
  expect(reapplied.hslHueBlue, closeTo(17.0, _floatEps));
  expect(
    reapplied.filmFormatGauge,
    equals(FilmFormatGaugeOption.large4x5.toRust()),
  );
  expect(reapplied.captureSharpening, closeTo(0.68, _floatEps));
  expect(reapplied.horizonRollDeg, closeTo(-7.5, _floatEps));
  expect(reapplied.keystonePitch, closeTo(0.26, _floatEps));
  expect(reapplied.keystoneYaw, closeTo(-0.32, _floatEps));
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  _registerLive2dScopesBindingTests();
  _registerHsl8BandHueTests();
  _registerFilmLabControllerAndFfiIntegrationTests();
}
