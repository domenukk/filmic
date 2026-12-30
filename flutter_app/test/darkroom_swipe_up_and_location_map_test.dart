import 'dart:typed_data';

import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_location_map_card.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/rust/color_science/bleach_bypass.dart'
    as rust_bleach_bypass;
import 'package:filmic/src/rust/color_science/cross_processing.dart'
    as rust_cross_processing;
import 'package:filmic/src/rust/color_science/infrared.dart' as rust_infrared;
import 'package:filmic/src/rust/color_science/solarization.dart'
    as rust_solarization;
import 'package:filmic/src/rust/color_science/toning.dart' as rust_toning;
import 'package:filmic/src/rust/color_science/working_space.dart'
    as rust_working_space;
import 'package:filmic/src/rust/optics/types.dart' as rust_optics;
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/rust/recipe/grading_extensions.dart';
import 'package:filmic/src/rust/recipe/local_layers.dart';
import 'package:filmic/src/rust/recipe/modes.dart' as rust_modes;
import 'package:filmic/src/rust/recipe/optics_and_emulsion.dart'
    as rust_optics_emulsion;
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const Size _viewportSize = Size(400.0, 640.0);
const Size _mapUnitSize = Size(360.0, 180.0);
const double _flingDispPx = 180.0, _flingSpeed = 950.0, _dragStepPx = 80.0;
const double _subThreshDragPx = 22.0, _fastFlickVel = 460.0;
const double _zurichLat = 47.3769, _zurichLon = 8.5417, _zurichAltM = 408.0;
const double _sgLat = 1.3521, _sgLon = 103.8198;
const double _tokyoLat = 35.6762, _tokyoLon = 139.6503;
const double _minAuditW = 28.0, _minAuditH = 20.0;
const double _maxTranslucentAlpha = 0.305, _opaqueAlpha = 0.90, _eps = 1e-4;
const int _clipW = 1920, _clipH = 1080, _clipFps = 24, _clipSec = 4;
const int _testYear = 2026, _testMonth = 11, _testDay = 17, _testIso = 400;
const int _bmpBytes = 70, _bmpPixelOff = 54, _bmpInfoSz = 40, _bmpDim = 2;
const int _bmpBpp = 24, _bmpPayload = 16, _bmpGray = 0x5A;
const int _bmpSigB = 0x42, _bmpSigM = 0x4D, _offWidth = 18, _offHeight = 22;
const int _offSize = 2, _offData = 10, _offInfo = 14, _offPlanes = 26;
const int _offBpp = 28, _offImgSz = 34;
const Duration _doubleTapGap = Duration(milliseconds: 50);
const Duration _singleTapWait = Duration(milliseconds: 300);

Uint8List _buildSyntheticBmp2x2() {
  final bytes = Uint8List(_bmpBytes);
  final hdr = ByteData.sublistView(bytes);
  bytes[0] = _bmpSigB;
  bytes[1] = _bmpSigM;
  hdr
    ..setUint32(_offSize, _bmpBytes, Endian.little)
    ..setUint32(_offData, _bmpPixelOff, Endian.little)
    ..setUint32(_offInfo, _bmpInfoSz, Endian.little)
    ..setInt32(_offWidth, _bmpDim, Endian.little)
    ..setInt32(_offHeight, _bmpDim, Endian.little)
    ..setUint16(_offPlanes, 1, Endian.little)
    ..setUint16(_offBpp, _bmpBpp, Endian.little)
    ..setUint32(_offImgSz, _bmpPayload, Endian.little);
  bytes.fillRange(_bmpPixelOff, _bmpBytes, _bmpGray);
  return bytes;
}

FilmRecipe _buildTestFilmRecipe() => FilmRecipe(
  smartAwb: true,
  temperature: 0.0,
  tint: 0.0,
  smartExposure: true,
  shadowLift: 0.0,
  highlightRolloff: 0.0,
  saturation: 1.0,
  contrast: 1.0,
  clarity: 0.0,
  sharpening: 0.0,
  denoiseChroma: 0.0,
  denoiseLuma: 0.0,
  facePriorityWeight: 0.0,
  vignetteAmount: 0.0,
  hdrIntensity: 0.0,
  curvesMidpoint: 0.5,
  lightLeakIntensity: 0.0,
  halationAmount: 0.0,
  grainAmount: 0.0,
  grainRoughness: 0.5,
  grainColorCorrelation: 0.5,
  chromaticAberrationAmount: 0.0,
  lensDistortionAmount: 0.0,
  iso: _testIso,
  exposureTimeNs: BigInt.zero,
  exposureCompensation: 0.0,
  filmStock: FilmStockId.chrome64,
  colorMatrix: Float32List(0),
  name: 'Chrome 64',
  author: 'Test',
  description: 'Test',
  peakingSensitivity: 0.0,
  peakingColor: rust_modes.FocusPeakingColor.red,
  overlays: const MonitoringOverlays(
    zebraStripesEnabled: false,
    falseColorEnabled: false,
    waveformEnabled: false,
  ),
  curvesToeR: 0.0,
  curvesToeG: 0.0,
  curvesToeB: 0.0,
  curvesShoulderR: 0.0,
  curvesShoulderG: 0.0,
  curvesShoulderB: 0.0,
  hslSatReds: 0.0,
  hslSatOranges: 0.0,
  hslSatYellows: 0.0,
  hslSatGreens: 0.0,
  hslSatCyans: 0.0,
  hslSatBlues: 0.0,
  hslSatPurples: 0.0,
  hslSatMagentas: 0.0,
  hslLumReds: 0.0,
  hslLumOranges: 0.0,
  hslLumYellows: 0.0,
  hslLumGreens: 0.0,
  hslLumCyans: 0.0,
  hslLumBlues: 0.0,
  hslLumPurples: 0.0,
  hslLumMagentas: 0.0,
  splitShadowHue: 0.0,
  splitShadowSaturation: 0.0,
  splitHighlightHue: 0.0,
  splitHighlightSaturation: 0.0,
  splitBalance: 0.0,
  time: 0.0,
  logMode: rust_modes.SensorLogMode.linearScene,
  tonemapMode: rust_modes.TonemapMode.agX,
  blackLevel: 0.0,
  isRaw: rust_modes.RecipeInputDomain.raw,
  colorSpace: rust_working_space.OutputColorSpace.srgb,
  dpcThreshold: 0.0,
  gicThreshold: 0.0,
  lensShadingR: 0.0,
  lensShadingG: 0.0,
  lensShadingB: 0.0,
  localTonemapStrength: 0.0,
  monoContrastFilter: MonoContrastFilter.none,
  flareAnamorphicStreak: 0.0,
  flareStreakTint: rust_optics.AnamorphicCoating.cookeBlue,
  flareGhostIntensity: 0.0,
  spectralDispersionAmount: 0.0,
  apertureBlades: rust_optics.ApertureBladeCount.circular,
  lensDistortionK2: 0.0,
  desqueezeRatio: rust_optics.AnamorphicDesqueeze.spherical10X,
  framingMask: rust_optics.FramingAspectRatio.openGate,
  framingMaskMode: rust_optics.FramingMaskOpacity.solid100,
  darkroomToner: rust_toning.DarkroomToner.none,
  tonerIntensity: 0.0,
  tonerBalance: 0.0,
  hdGamma: 1.0,
  hdToe: 0.0,
  hdShoulder: 0.0,
  crossProcessMode: rust_cross_processing.CrossProcessMode.none,
  solarizationMode: rust_solarization.SolarizationMode.none,
  solarizationIntensity: 0.0,
  solarizationThreshold: 0.5,
  bleachBypassMode: rust_bleach_bypass.BleachBypassMode.none,
  bleachBypassIntensity: 0.0,
  infraredMode: rust_infrared.InfraredMode.none,
  infraredIntensity: 0.0,
  hslHueRed: 0.0,
  hslHueOrange: 0.0,
  hslHueYellow: 0.0,
  hslHueGreen: 0.0,
  hslHueAqua: 0.0,
  hslHueBlue: 0.0,
  hslHuePurple: 0.0,
  hslHueMagenta: 0.0,
  filmFormatGauge: FilmFormatGauge.stockDefault,
  captureSharpening: 0.0,
  dirCouplerStrength: 0.0,
  negativeScanInversion: false,
  horizonRollDeg: 0.0,
  keystonePitch: 0.0,
  keystoneYaw: 0.0,
  defaultExposureEv: 0.0,
  awbShiftKelvin: 0.0,
  awbShiftTint: 0.0,
  defringeAmount: 0.0,
  moireSuppression: 0.0,
  diffusionAmount: 0.0,
  dehazeAmount: 0.0,
  hdrHeadroom: 0.0,
  lensCorrection: LensCorrectionMode.auto,
  stockIntensity: 1.0,
  colorBalanceThreeWay: ColorBalanceThreeWay(
    shadowLuma: 0.0,
    midtoneHueDeg: 0.0,
    midtoneSaturation: 0.0,
    midtoneLuma: 0.0,
    highlightLuma: 0.0,
  ),
  colorSlices: <TargetedColorSlice>[],
  spotHeals: <SpotHealStroke>[],
  localLayers: <LocalAdjustmentLayer>[],
  highlightReconstruct: const rust_optics_emulsion.HighlightReconstructConfig(
    mode: rust_optics_emulsion.HighlightReconstructMode.autoPyramid,
    whiteLevelScale: 1.0,
    desatStrength: 1.0,
    softness: 1.0,
  ),
);

class _FakeStudioController extends Fake implements FilmicStudioController {}

GpsCoordinates? _parseSimpleDecimalLatLon(String raw) {
  final parts = raw.split(',');
  if (parts.length != 2) return null;
  final lat = double.tryParse(parts[0].trim());
  final lon = double.tryParse(parts[1].trim());
  if (lat == null || lon == null) return null;
  if (lat < -90.0 || lat > 90.0 || lon < -180.0 || lon > 180.0) return null;
  return GpsCoordinates(latitudeDeg: lat, longitudeDeg: lon);
}

Color? _extractBoxPaintColor(Widget w) {
  if (w is ColoredBox) return w.color;
  if (w is DecoratedBox && w.decoration is BoxDecoration) {
    return (w.decoration as BoxDecoration).color;
  }
  if (w is Container) {
    if (w.color != null) return w.color;
    final dec = w.decoration;
    if (dec is BoxDecoration) return dec.color;
  }
  return null;
}

void _setTestViewport(WidgetTester tester) {
  tester.view.physicalSize = _viewportSize;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Offset _screenSwipeUpForTurns(int turns) => switch (turns % 4) {
  1 => const Offset(_flingDispPx, 0.0),
  2 => const Offset(0.0, _flingDispPx),
  3 => const Offset(-_flingDispPx, 0.0),
  _ => const Offset(0.0, -_flingDispPx),
};

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('RollBoundarySwipeTracker & rotation math', () {
    test('damps upward live drag only when canSwipeUp is enabled', () {
      final tracker = RollBoundarySwipeTracker()
        ..dragAccumulatedDy = -_dragStepPx;
      tracker.updateUnzoomedLiveSwipe(true, true);
      expect(tracker.liveSwipeOffset, equals(Offset.zero));

      tracker.updateUnzoomedLiveSwipe(true, true, canSwipeUp: true);
      expect(
        tracker.liveSwipeOffset.dy,
        closeTo(
          -_dragStepPx * LayoutConstants.darkroomVerticalSwipeDamping,
          _eps,
        ),
      );
    });

    test(
      'classifies openInfoUp, dismissDown, and split-compare vertical swipes',
      () {
        const upVel = Offset(0.0, -_fastFlickVel);
        final upFlick = RollBoundarySwipeTracker()
          ..dragAccumulatedDy = -_subThreshDragPx;
        expect(
          upFlick.classifyUnzoomedSwipeEnd(upVel, false),
          equals(DarkroomUnzoomedSwipeOutcome.settleToZero),
        );
        expect(
          upFlick.classifyUnzoomedSwipeEnd(upVel, false, canSwipeUp: true),
          equals(DarkroomUnzoomedSwipeOutcome.openInfoUp),
        );
        expect(
          upFlick.classifyUnzoomedSwipeEnd(upVel, true, canSwipeUp: true),
          equals(DarkroomUnzoomedSwipeOutcome.openInfoUp),
        );

        final upDist = RollBoundarySwipeTracker()
          ..dragAccumulatedDy = -_dragStepPx;
        expect(
          upDist.classifyUnzoomedSwipeEnd(Offset.zero, false, canSwipeUp: true),
          equals(DarkroomUnzoomedSwipeOutcome.openInfoUp),
        );

        final downSplit = RollBoundarySwipeTracker()
          ..dragAccumulatedDy = _dragStepPx;
        expect(
          downSplit.classifyUnzoomedSwipeEnd(
            Offset.zero,
            true,
            canSwipeUp: true,
          ),
          equals(DarkroomUnzoomedSwipeOutcome.dismissDown),
        );
      },
    );

    test(
      'rotateGlobalVectorToLocal maps screen upward swipe across 0..3 & -1',
      () {
        for (final turns in const <int>[0, 1, 2, 3, -1]) {
          final local =
              DarkroomOneToOneLoupeGestureSpec.rotateGlobalVectorToLocal(
                _screenSwipeUpForTurns(turns),
                turns,
              );
          expect(local.dx, closeTo(0.0, _eps));
          expect(local.dy, closeTo(-_flingDispPx, _eps));
        }
      },
    );
  });

  group('DarkroomInteractiveViewer swipe-up across rotations, zoom & split', () {
    testWidgets(
      'unzoomed upward fling triggers onSwipeUpInfo across quarterTurns 0, 1, 2, 3, -1 without firing onSingleTap',
      (tester) async {
        _setTestViewport(tester);
        for (final turns in const <int>[0, 1, 2, 3, -1]) {
          var swipeUpCount = 0, singleTapCount = 0;
          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: RotatedBox(
                  quarterTurns: turns,
                  child: DarkroomInteractiveViewer(
                    viewportQuarterTurns: turns,
                    onSwipeUpInfo: () => swipeUpCount += 1,
                    onSingleTap: () => singleTapCount += 1,
                    child: const ColoredBox(color: Colors.black),
                  ),
                ),
              ),
            ),
          );
          await tester.fling(
            find.byKey(const Key('darkroom_loupe_gesture_detector')),
            _screenSwipeUpForTurns(turns),
            _flingSpeed,
          );
          await tester.pump(_singleTapWait);
          await tester.pumpAndSettle();
          expect(swipeUpCount, equals(1), reason: 'quarterTurns=$turns');
          expect(singleTapCount, equals(0), reason: 'quarterTurns=$turns');
        }
      },
    );

    testWidgets(
      'upward swipe is suppressed at 2.5x zoom, works vertically in splitCompare while horizontal scrubs split, and preserves dismiss/page-turn',
      (tester) async {
        _setTestViewport(tester);
        var swipeUp = 0, swipeDown = 0, swipeNext = 0, swipePrev = 0;
        var splitRatio = 0.5, splitEnabled = true;
        late StateSetter rebuildHost;
        await tester.pumpWidget(
          MaterialApp(
            home: StatefulBuilder(
              builder: (context, setHostState) {
                rebuildHost = setHostState;
                return Scaffold(
                  body: DarkroomInteractiveViewer(
                    splitCompareEnabled: splitEnabled,
                    splitCompareRatio: splitRatio,
                    onUpdateSplitRatio: (r) =>
                        setHostState(() => splitRatio = r.clamp(0.0, 1.0)),
                    onSwipeUpInfo: () => swipeUp += 1,
                    onSwipeDownDismiss: () => swipeDown += 1,
                    onSwipeNext: () => swipeNext += 1,
                    onSwipePrevious: () => swipePrev += 1,
                    child: const ColoredBox(color: Colors.black),
                  ),
                );
              },
            ),
          ),
        );

        final det = find.byKey(const Key('darkroom_loupe_gesture_detector'));
        await tester.drag(det, const Offset(_dragStepPx, 0.0));
        await tester.pumpAndSettle();
        expect(splitRatio, greaterThan(0.55));
        expect(swipePrev, equals(0));

        await tester.fling(det, const Offset(0.0, -_flingDispPx), _flingSpeed);
        await tester.pumpAndSettle();
        expect(swipeUp, equals(1));

        await tester.fling(det, const Offset(0.0, _flingDispPx), _flingSpeed);
        await tester.pumpAndSettle();
        expect(swipeDown, equals(1));

        rebuildHost(() => splitEnabled = false);
        await tester.pump();

        await tester.fling(det, const Offset(-_flingDispPx, 0.0), _flingSpeed);
        await tester.pumpAndSettle();
        expect(swipeNext, equals(1));

        await tester.fling(det, const Offset(_flingDispPx, 0.0), _flingSpeed);
        await tester.pumpAndSettle();
        expect(swipePrev, equals(1));

        await tester.tap(det);
        await tester.pump(_doubleTapGap);
        await tester.tap(det);
        await tester.pumpAndSettle();

        await tester.fling(det, const Offset(0.0, -_flingDispPx), _flingSpeed);
        await tester.pumpAndSettle();
        expect(swipeUp, equals(1));
      },
    );
  });

  group(
    'DarkroomVideoPreview swipe-up, reversible swipe-down & background tap',
    () {
      testWidgets(
        'poster/Log clip supports upward info fling, downward dismiss callback, and letterbox tap',
        (tester) async {
          _setTestViewport(tester);
          final bmp = _buildSyntheticBmp2x2();
          final clip = VideoRollItem(
            id: 'VID-0001',
            capturedAt: DateTime.utc(_testYear, _testMonth, _testDay),
            videoFilePath: 'VID-0001.mp4',
            fileStatus: VideoClipFileStatus.placeholder,
            posterBmpBytes: bmp,
            recordedFrameBmps: <Uint8List>[bmp, bmp],
            width: _clipW,
            height: _clipH,
            fps: _clipFps,
            duration: const Duration(seconds: _clipSec),
            droppedFrames: 0,
            is10BitLog: true,
            logSourceLabel: 'HLG10',
            logSource: HardwareLogSource.hlg10,
            stockId: FilmStockId.chrome64,
            recipeSnapshot: _buildTestFilmRecipe(),
          );
          var upCount = 0, downCount = 0, bgTapCount = 0;
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: DarkroomVideoPreview(
                  clip: clip,
                  controller: _FakeStudioController(),
                  onSwipeUpInfo: () => upCount += 1,
                  onSwipeDownDismiss: () => downCount += 1,
                  onSingleTapBackground: () => bgTapCount += 1,
                ),
              ),
            ),
          );
          await tester.pump();

          final poster = find.byKey(DarkroomVideoPreview.posterKey);
          expect(poster, findsOneWidget);

          await tester.fling(
            poster,
            const Offset(0.0, -_flingDispPx),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          expect(upCount, equals(1));

          await tester.fling(
            poster,
            const Offset(0.0, _flingDispPx),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          expect(downCount, equals(1));

          await tester.tapAt(const Offset(200.0, 24.0));
          await tester.pump();
          expect(bgTapCount, equals(1));
        },
      );
    },
  );

  group('DarkroomLocationMapCard cartographic view, translucency & editing', () {
    test(
      'FilmicCartographicMapPainter round-trips equirectangular coordinates',
      () {
        const zurich = GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
        );
        final pt = FilmicCartographicMapPainter.coordinatesToOffset(
          zurich,
          _mapUnitSize,
        );
        final rt = FilmicCartographicMapPainter.offsetToCoordinates(
          pt,
          _mapUnitSize,
        );
        expect(rt.latitudeDeg, closeTo(_zurichLat, _eps));
        expect(rt.longitudeDeg, closeTo(_zurichLon, _eps));
      },
    );

    testWidgets(
      'renders DMS/decimal & untagged states, preserves frosted translucency, and supports tap-to-pin, input validation, Use GPS, Copy & Clear',
      (tester) async {
        _setTestViewport(tester);
        String? copiedClipboardText;
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        messenger.setMockMethodCallHandler(SystemChannels.platform, (
          call,
        ) async {
          if (call.method == 'Clipboard.setData') {
            copiedClipboardText =
                (call.arguments as Map<Object?, Object?>)['text'] as String?;
          }
          return null;
        });
        addTearDown(
          () =>
              messenger.setMockMethodCallHandler(SystemChannels.platform, null),
        );

        GpsCoordinates? currentCoords;
        var clearCalls = 0;
        late StateSetter rebuildHost;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: StatefulBuilder(
              builder: (context, setHostState) {
                rebuildHost = setHostState;
                return Scaffold(
                  body: Center(
                    child: FilmicFrostedOverlaySurface(
                      child: DarkroomLocationMapCard(
                        coordinates: currentCoords,
                        rollPeerCoordinates: const <GpsCoordinates>[
                          GpsCoordinates(
                            latitudeDeg: _sgLat,
                            longitudeDeg: _sgLon,
                          ),
                        ],
                        parseCoordinateInput: _parseSimpleDecimalLatLon,
                        onSaveCoordinates: (c) =>
                            setHostState(() => currentCoords = c),
                        onRequestCurrentGps: () async => const GpsCoordinates(
                          latitudeDeg: _tokyoLat,
                          longitudeDeg: _tokyoLon,
                        ),
                        onClearCoordinates: () {
                          clearCalls += 1;
                          setHostState(() => currentCoords = null);
                        },
                      ),
                    ),
                  ),
                );
              },
            ),
          ),
        );

        expect(
          find.byKey(DarkroomLocationMapCard.mapCanvasKey),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.darkroomNoLocationLabel),
          findsOneWidget,
        );
        expect(
          find.byKey(DarkroomLocationMapCard.copyLocationButtonKey),
          findsNothing,
        );
        expect(
          find.byKey(DarkroomLocationMapCard.clearLocationButtonKey),
          findsNothing,
        );

        await tester.tapAt(
          tester.getCenter(find.byKey(DarkroomLocationMapCard.mapCanvasKey)),
        );
        await tester.pump();
        expect(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          findsOneWidget,
        );

        final boxes = find.descendant(
          of: find.byType(DarkroomLocationMapCard),
          matching: find.byWidgetPredicate(
            (w) => w is ColoredBox || w is DecoratedBox || w is Container,
          ),
        );
        for (final el in boxes.evaluate()) {
          final rb = el.renderObject;
          if (rb is! RenderBox ||
              !rb.hasSize ||
              rb.size.width < _minAuditW ||
              rb.size.height < _minAuditH) {
            continue;
          }
          final color = _extractBoxPaintColor(el.widget);
          if (color == null) continue;
          expect(color.a, lessThan(_opaqueAlpha));
          expect(color.a, lessThanOrEqualTo(_maxTranslucentAlpha));
        }

        await tester.tap(
          find.byKey(DarkroomLocationMapCard.applyLocationButtonKey),
        );
        await tester.pump();
        expect(currentCoords, isNotNull);
        expect(currentCoords!.latitudeDeg, closeTo(0.0, 1.0));
        expect(currentCoords!.longitudeDeg, closeTo(0.0, 1.0));

        const zurich = GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
          altitudeM: _zurichAltM,
        );
        rebuildHost(() => currentCoords = zurich);
        await tester.pump();
        expect(find.text(formatGpsDms(zurich)), findsOneWidget);
        expect(
          find.text(DarkroomLocationMapCard.formatDecimalBadge(zurich)),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(DarkroomLocationMapCard.copyLocationButtonKey),
        );
        await tester.pump();
        expect(copiedClipboardText, equals('47.3769, 8.5417'));

        await tester.tap(
          find.byKey(DarkroomLocationMapCard.editLocationButtonKey),
        );
        await tester.pump();
        await tester.enterText(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          'invalid_gps',
        );
        await tester.tap(
          find.byKey(DarkroomLocationMapCard.applyLocationButtonKey),
        );
        await tester.pump();
        expect(
          find.byKey(DarkroomLocationMapCard.validationErrorKey),
          findsOneWidget,
        );
        expect(currentCoords, equals(zurich));

        await tester.enterText(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          '1.3521, 103.8198',
        );
        await tester.tap(
          find.byKey(DarkroomLocationMapCard.applyLocationButtonKey),
        );
        await tester.pump();
        expect(
          find.byKey(DarkroomLocationMapCard.validationErrorKey),
          findsNothing,
        );
        expect(currentCoords!.latitudeDeg, closeTo(_sgLat, _eps));
        expect(currentCoords!.longitudeDeg, closeTo(_sgLon, _eps));

        await tester.tap(
          find.byKey(DarkroomLocationMapCard.editLocationButtonKey),
        );
        await tester.pump();
        await tester.tap(
          find.byKey(DarkroomLocationMapCard.useCurrentGpsButtonKey),
        );
        await tester.pumpAndSettle();
        expect(currentCoords!.latitudeDeg, closeTo(_tokyoLat, _eps));
        expect(currentCoords!.longitudeDeg, closeTo(_tokyoLon, _eps));

        await tester.tap(
          find.byKey(DarkroomLocationMapCard.clearLocationButtonKey),
        );
        await tester.pump();
        expect(clearCalls, equals(1));
        expect(currentCoords, isNull);
      },
    );
  });
}
