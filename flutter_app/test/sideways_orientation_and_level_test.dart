import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/widgets/studio_sideways_rotation_stage.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _portraitWindow = Size(430.0, 932.0);
const Size _landscapeWindow = Size(844.0, 390.0);
const Size _constrainedWindow = Size(568.0, 290.0);
const Duration _settlePump = Duration(milliseconds: 60);

const double _quarterCcw = -0.25, _quarterCw = 0.25, _halfTurn = 0.5;
const double _zeroTurns = 0.0, _turnTol = 1e-4, _angleTolDeg = 0.25;
const double _coordTol = 1e-2, _minRefTickPx = 8.0, _sensorTol = 0.01;
const double _dutchTiltDeg = 30.0, _steepRollDeg = -40.0;
const double _insideHysteresisDeg = 50.0, _pastHysteresisDeg = 55.0;
const double _degToRad = math.pi / 180.0;
const double _fullDeg = 360.0, _halfDeg = 180.0, _quarterDeg = 90.0;
const double _evWorldUpDragPx = 78.0, _expectedMinEv = 0.30;
const double _stockFlickPx = 38.0, _stockFlickSpeedPxPerSec = 420.0;
const Offset _portraitTapNorm = Offset(0.22, 0.18);
const Offset _sampleDelta = Offset(12.0, -34.0);
const int _previewW = 360, _previewH = 480, _rgbCh = 3, _midGray = 128;
const int _turnsPerRevolution = 4;
const Duration _stageTurnSettle = Duration(seconds: 1);

class _LineRecorderCanvas extends Fake implements Canvas {
  final List<(Offset, Offset)> segments = <(Offset, Offset)>[];
  final List<(double, double, double)> _stack = <(double, double, double)>[];
  double _tx = 0.0, _ty = 0.0, _rad = 0.0;

  Offset _world(Offset p) => Offset(
    _tx + p.dx * math.cos(_rad) - p.dy * math.sin(_rad),
    _ty + p.dx * math.sin(_rad) + p.dy * math.cos(_rad),
  );

  @override
  void save() => _stack.add((_tx, _ty, _rad));

  @override
  void restore() {
    final (tx, ty, r) = _stack.removeLast();
    _tx = tx;
    _ty = ty;
    _rad = r;
  }

  @override
  void translate(double dx, double dy) {
    final m = _world(Offset(dx, dy));
    _tx = m.dx;
    _ty = m.dy;
  }

  @override
  void rotate(double radians) => _rad += radians;

  @override
  void drawLine(Offset p1, Offset p2, Paint paint) =>
      segments.add((_world(p1), _world(p2)));
}

class _SidewaysCameraService extends CrossPlatformCameraService {
  final StreamController<GravityVector> gravity =
      StreamController<GravityVector>.broadcast();

  bool liveAvailable = true, _streaming = false;
  final List<(double, double)> focusCalls = <(double, double)>[];
  final List<double> zoomCalls = <double>[];
  int aeLimitsCount = 0;

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: 'cam_main',
    deviceMake: 'Google',
    deviceModel: 'Pixel 9 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: 4000,
    sensorHeight: 3000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.standard,
  );

  @override
  bool get isLiveCameraStreaming => _streaming;

  @override
  HardwareCameraCapabilities get capabilities => _caps;

  @override
  Stream<GravityVector> get gravityEvents => gravity.stream;

  @override
  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() => _streaming
      ? CapturedRgbCameraFrame(
          width: _previewW,
          height: _previewH,
          rgbBytes: Uint8List.fromList(
            List<int>.filled(_previewW * _previewH * _rgbCh, _midGray),
          ),
        )
      : null;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _streaming = liveAvailable;

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _streaming = true;
    return const LiveStreamState(
      started: true,
      previewRenderMode: PreviewRenderMode.flutterTexture,
    );
  }

  @override
  void disableLiveCamera() => _streaming = false;

  @override
  Future<bool> setAutoExposureLimits({
    required int minExposureTimeNs,
    required int maxExposureTimeNs,
    required int minIso,
    required int maxIso,
    double slowestShutterSeconds = 0.0,
    double fastestShutterSeconds = 0.0,
    bool enforceReciprocalShutter = false,
    double reciprocalSafetyFactor = 1.0,
    double effectiveFocalLengthMm = 0.0,
  }) async {
    aeLimitsCount += 1;
    return true;
  }

  @override
  Future<bool> setZoomFactor(double factor) async {
    zoomCalls.add(factor);
    return true;
  }

  @override
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
    bool continuousTracking = false,
  }) async {
    focusCalls.add((normX, normY));
    return true;
  }
}

GravityVector _gravityAtDeg(double cwDeg) => GravityVector(
  x: math.sin(cwDeg * _degToRad),
  y: -math.cos(cwDeg * _degToRad),
  z: 0.0,
  source: GravitySource.gravity,
);

ViewfinderGridPainter _levelPainter(
  HorizonLevelMode mode,
  double rollDeg,
  double baseTurns,
) => ViewfinderGridPainter(
  gridMode: ViewfinderGridMode.none,
  framingViewMode: FramingViewMode.cropView,
  cropFactor: 1.0,
  focusDistanceM: 1.5,
  splitCompareEnabled: false,
  splitCompareRatio: 0.5,
  showLevel: true,
  horizonLevelMode: mode,
  rollAngleDegrees: rollDeg,
  baseOrientationTurns: baseTurns,
);

ViewfinderGridPainter _mountedGridPainter(WidgetTester tester) {
  final painters = tester
      .widgetList<CustomPaint>(
        find.descendant(
          of: find.byType(ViewfinderCanvas),
          matching: find.byWidgetPredicate(
            (w) => w is CustomPaint && w.painter is ViewfinderGridPainter,
          ),
        ),
      )
      .map((w) => w.painter! as ViewfinderGridPainter)
      .toList(growable: false);
  final horizonPainters = painters
      .where((p) => p.paintHorizonOnly)
      .toList(growable: false);
  if (horizonPainters.isNotEmpty) {
    return horizonPainters.single;
  }
  return painters.single;
}

Future<(ProviderContainer, FilmicStudioController, _SidewaysCameraService)>
_pumpStudio(
  WidgetTester tester, {
  bool bench = true,
  bool cameraAvailable = true,
}) async {
  tester.view.physicalSize = _portraitWindow;
  tester.view.devicePixelRatio = 1.0;
  await tester.binding.setSurfaceSize(_portraitWindow);
  final cam = _SidewaysCameraService()..liveAvailable = cameraAvailable;
  final locations = createTestStorageLocations();
  addTearDown(() {
    unawaited(cam.gravity.close());
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    tester.binding.setSurfaceSize(null);
  });
  await tester.pumpWidget(
    ProviderScope(
      overrides: <Override>[
        storageOverride(locations),
        crossPlatformCameraServiceProvider.overrideWithValue(cam),
      ],
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump();
  final c = ProviderScope.containerOf(
    tester.element(find.byType(FilmicCameraApp)),
  );
  final ctrl = c.read(filmicStudioControllerProvider.notifier);
  if (bench) {
    await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  } else {
    await ctrl.connectLiveCamera();
  }
  await tester.pump(_settlePump);
  return (c, ctrl, cam);
}

void main() {
  setUpAll(() async => FilmicBridgeService.ensureInitialized());
  setUp(() => FilmicHapticService.instance.clearHistory());

  group('S32 Sideways Orientation, Continuous Level & Viewfinder Gestures', () {
    testWidgets(
      'horizon level stays visible across [-45°, +45°] in all 4 orientations including 30° DutchAngle',
      (tester) async {
        final (container, ctrl, _) = await _pumpStudio(tester);
        const cases = <(CaptureOrientation, double, double)>[
          (CaptureOrientation.deg0, 0.0, _zeroTurns),
          (CaptureOrientation.deg90, _quarterDeg, _quarterCcw),
          (CaptureOrientation.deg180, _halfDeg, _halfTurn),
          (CaptureOrientation.deg270, _fullDeg - _quarterDeg, _quarterCw),
        ];
        for (final (wantOrientation, baseDeg, turns) in cases) {
          ctrl.updateGravity(_gravityAtDeg(baseDeg + _dutchTiltDeg));
          await tester.pump();
          final s = container.read(filmicStudioControllerProvider);
          expect(s.captureOrientation, equals(wantOrientation));
          expect(s.horizonLevel.mode, equals(HorizonLevelMode.dutchAngle));
          expect(s.horizonRollDegrees, closeTo(-_dutchTiltDeg, _angleTolDeg));
          expect(_mountedGridPainter(tester).drawsActiveHorizonOrPlumb, isTrue);

          final rec = _LineRecorderCanvas();
          _levelPainter(
            HorizonLevelMode.dutchAngle,
            _steepRollDeg,
            turns,
          ).paint(rec, _portraitWindow);
          final wing = rec.segments[2];
          final deg =
              math.atan2(wing.$2.dy - wing.$1.dy, wing.$2.dx - wing.$1.dx) /
              _degToRad;
          final wantAngle =
              ((turns * _fullDeg + _steepRollDeg + _halfDeg) % _halfDeg) -
              _quarterDeg;
          final gotAngle = ((deg + _halfDeg) % _halfDeg) - _quarterDeg;
          expect(gotAngle, closeTo(wantAngle, _angleTolDeg));
        }
      },
    );

    test(
      'landscape viewport suppresses quarter-turn tick double-rotation and rotateDeltaToUserFrame maps all 4 orientations',
      () {
        for (final turns in const <double>[_quarterCcw, _quarterCw]) {
          final p = _levelPainter(HorizonLevelMode.horizon, 0.0, turns);
          expect(
            p.effectiveHorizonBaseTurns(_landscapeWindow),
            closeTo(_zeroTurns, _turnTol),
          );
          expect(
            p.effectiveHorizonBaseTurns(_portraitWindow),
            closeTo(turns, _turnTol),
          );
          final rec = _LineRecorderCanvas();
          p.paint(rec, _landscapeWindow);
          final refSeg = rec.segments.first;
          expect((refSeg.$1.dy - refSeg.$2.dy).abs(), lessThan(_coordTol));
          expect(
            (refSeg.$1.dx - refSeg.$2.dx).abs(),
            greaterThan(_minRefTickPx),
          );
        }
        final expectations = <(double, double, double)>[
          (_zeroTurns, _sampleDelta.dx, _sampleDelta.dy),
          (_quarterCcw, -_sampleDelta.dy, _sampleDelta.dx),
          (_quarterCw, _sampleDelta.dy, -_sampleDelta.dx),
          (_halfTurn, -_sampleDelta.dx, -_sampleDelta.dy),
        ];
        for (final (turns, wx, wy) in expectations) {
          final got = FocusExposureHudOverlay.rotateDeltaToUserFrame(
            _sampleDelta,
            turns,
          );
          expect(got.dx, closeTo(wx, _turnTol));
          expect(got.dy, closeTo(wy, _turnTol));
        }
      },
    );

    testWidgets(
      'gravity stream stays active across calibrationBench and unavailable camera and snaps past 52.5° hysteresis',
      (tester) async {
        final (c, ctrl, cam) = await _pumpStudio(
          tester,
          bench: false,
          cameraAvailable: false,
        );
        CaptureOrientation orient() =>
            c.read(filmicStudioControllerProvider).captureOrientation;
        cam.gravity.add(_gravityAtDeg(_insideHysteresisDeg));
        await tester.pump();
        expect(orient(), equals(CaptureOrientation.deg0));
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        await tester.pump();
        cam.gravity.add(_gravityAtDeg(_pastHysteresisDeg));
        await tester.pump();
        expect(orient(), equals(CaptureOrientation.deg90));
      },
    );

    testWidgets(
      'sideways and upside-down gestures step EV & stocks in user world frame, counter-rotate EV pill, and map portrait tap-to-focus',
      (tester) async {
        final (container, ctrl, cam) = await _pumpStudio(tester);
        FilmicStudioState st() =>
            container.read(filmicStudioControllerProvider);
        final catalog = st().filmStockCatalog;
        ctrl.selectFilmStock(catalog.first.id);
        await tester.pump();

        await ctrl.tapFocusAndMeterAt(_portraitTapNorm);
        final (portraitX, portraitY) = cam.focusCalls.last;
        await ctrl.clearTapFocusReticle();
        await tester.pump();

        ctrl.updateGravity(_gravityAtDeg(_quarterDeg));
        await tester.pump();
        final hudArea = find.byKey(
          const Key('focus_exposure_hud_gesture_area'),
        );

        final evDrag = await tester.startGesture(tester.getCenter(hudArea));
        await evDrag.moveBy(const Offset(-_evWorldUpDragPx, 0.0));
        await tester.pump();
        expect(
          st().focusExposureHud.exposureBiasEv,
          greaterThan(_expectedMinEv),
        );
        final evRotKey = find.byKey(
          const Key('viewfinder_ev_bias_badge_rotation'),
        );
        expect(
          tester.widget<AnimatedRotation>(evRotKey).turns,
          closeTo(_quarterCcw, _turnTol),
        );
        await evDrag.up();
        await tester.pump();
        expect(evRotKey, findsNothing);

        await tester.fling(
          hudArea,
          const Offset(0.0, _stockFlickPx),
          _stockFlickSpeedPxPerSec,
        );
        await tester.pump();
        expect(st().activeStockId, equals(catalog[1].id));
        final banner = find.byKey(const Key('viewfinder_stock_banner'));
        expect(tester.widget<AnimatedOpacity>(banner).opacity, equals(1.0));

        for (final deg in const <double>[
          _quarterDeg,
          _fullDeg - _quarterDeg,
          _halfDeg,
        ]) {
          ctrl.updateGravity(_gravityAtDeg(deg));
          await tester.pump();
          await ctrl.tapFocusAndMeterAt(_portraitTapNorm);
          final (sideX, sideY) = cam.focusCalls.last;
          expect(sideX, closeTo(portraitX, _sensorTol));
          expect(sideY, closeTo(portraitY, _sensorTol));
        }
      },
    );

    testWidgets(
      'flipping viewport to landscape adapts stream, re-syncs AE guardrails & zoom, and keeps shutter visible without overflow',
      (tester) async {
        final (container, ctrl, cam) = await _pumpStudio(tester, bench: false);
        ctrl
          ..setMaxIsoPreset(MaxIsoPreset.iso800)
          ..setMinShutterPreset(MinShutterPreset.reciprocalFocal);
        final zoomedStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere((s) => s.cropFactor > 1.0);
        await ctrl.selectFocalStopWithRouting(zoomedStop);
        await tester.pump(_settlePump);

        final aeBefore = cam.aeLimitsCount;
        final zoomBefore = cam.zoomCalls.length;
        tester.view.physicalSize = _landscapeWindow;
        await tester.binding.setSurfaceSize(_landscapeWindow);
        await tester.pump();
        await tester.pump(_settlePump);

        expect(tester.takeException(), isNull);
        expect(cam.aeLimitsCount, greaterThan(aeBefore));
        expect(cam.zoomCalls.length, greaterThan(zoomBefore));
        expect(cam.zoomCalls.last, closeTo(zoomedStop.cropFactor, _turnTol));

        final shutter = find.byKey(const Key('shutter_release_button'));
        expect(shutter, findsOneWidget);
        expect(
          (Offset.zero & _landscapeWindow).contains(
            tester.getRect(shutter).center,
          ),
          isTrue,
        );

        tester.view.physicalSize = _constrainedWindow;
        await tester.binding.setSurfaceSize(_constrainedWindow);
        await tester.pump(_settlePump);
        expect(tester.takeException(), isNull);
        expect(shutter, findsOneWidget);
      },
    );

    testWidgets(
      'sideways Film Lab turns live image layers back so the scene stays world-registered at 90° and 270°',
      (tester) async {
        final (container, ctrl, _) = await _pumpStudio(tester);
        ctrl
          ..selectFilmLabSection(FilmLabSection.toneCurves)
          ..selectWorkspace(WorkspaceTab.filmLab);
        await tester.pump(_settlePump);
        await tester.pump(_settlePump);
        final orientBoxes = find.byKey(
          FilmicViewfinderKeys.viewfinderImageOrientationBox,
        );
        expect(find.byType(ViewfinderCanvas), findsOneWidget);
        expect(orientBoxes, findsNothing);
        final aspectFrame = find.byKey(
          FilmicViewfinderKeys.viewfinderAspectRatioFrame,
        );
        final uprightSize = tester.getSize(aspectFrame);
        final uprightAspect = uprightSize.width / uprightSize.height;
        expect((uprightAspect - 1.0).abs(), greaterThan(_sensorTol));

        for (final (deg, stageTurns) in const <(double, int)>[
          (_quarterDeg, -1),
          (_fullDeg - _quarterDeg, 1),
        ]) {
          ctrl.updateGravity(_gravityAtDeg(deg));
          await tester.pump();
          // Mid-turn the image must already be world-registered: its top
          // edge stays horizontal on screen while the stage still rotates.
          await tester.pump(_settlePump);
          expect(tester.takeException(), isNull);
          final midFrame = tester.renderObject<RenderBox>(orientBoxes.first);
          final midTop =
              midFrame.localToGlobal(midFrame.size.topRight(Offset.zero)) -
              midFrame.localToGlobal(Offset.zero);
          expect(
            math.min(midTop.dx.abs(), midTop.dy.abs()),
            lessThan(_coordTol),
          );
          await tester.pump(_stageTurnSettle);
          expect(
            container
                .read(filmicStudioControllerProvider)
                .captureOrientation
                .sidewaysGalleryQuarterTurns,
            equals(stageTurns),
          );
          expect(orientBoxes, findsWidgets);
          for (final element in orientBoxes.evaluate()) {
            final stage = tester.widget<RotatedBox>(
              find.ancestor(
                of: find.byElementPredicate((e) => e == element),
                matching: find.byKey(
                  StudioSidewaysRotationStage.rotationBoxKey,
                ),
              ),
            );
            expect(stage.quarterTurns, equals(stageTurns));
            final box = element.widget as RotatedBox;
            expect(
              (box.quarterTurns + stage.quarterTurns) % _turnsPerRevolution,
              isZero,
            );
          }
          // Stage-local layout swaps axes; on screen the image keeps the
          // shape it has upright.
          final local = tester.getSize(aspectFrame);
          expect(
            local.width / local.height,
            closeTo(1.0 / uprightAspect, _sensorTol),
          );
          final screen = tester.getRect(aspectFrame);
          expect(
            screen.width / screen.height,
            closeTo(uprightAspect, _sensorTol),
          );
        }

        ctrl.updateGravity(_gravityAtDeg(0.0));
        await tester.pump();
        await tester.pump(_settlePump);
        expect(orientBoxes, findsNothing);
      },
    );
  });
}
