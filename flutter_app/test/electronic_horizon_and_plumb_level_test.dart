import 'package:filmic/main.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _viewportWidth = 430.0;
const double _viewportHeight = 932.0;
const double _angleToleranceDeg = 0.25;
const double _turnTolerance = 1e-4;
const double _quarterTurnCcw = -0.25;
const double _quarterTurnCw = 0.25;
const double _halfTurn = 0.5;
const double _zeroTurns = 0.0;

// 10° tilt components: sin(10°) = 0.173648, cos(10°) = 0.984808.
const double _sin10Deg = 0.173648;
const double _cos10Deg = 0.984808;
const double _expectedTiltedRollCcwDeg = -10.0;
const double _expectedTiltedRollCwDeg = 10.0;

// 30° Dutch-angle tilt components: sin(30°) = 0.5, cos(30°) = 0.866025.
const double _sin30Deg = 0.5;
const double _cos30Deg = 0.866025;

// Flat-lay overhead plumb vectors: |z| -> 1.0, tilt < 25°.
const double _plumbTiltedX = 0.18;
const double _plumbTiltedY = -0.12;
const double _plumbTiltedZ = -0.976;

const Offset _centralFocusPoint = Offset(0.50, 0.50);
const Offset _peripheralFocusPoint = Offset(0.10, 0.12);

const Duration _beforeDetentCooldown = Duration(milliseconds: 300);
const Duration _afterDetentCooldown = Duration(milliseconds: 700);
const Duration _beforeSettleDelay = Duration(milliseconds: 500);
const Duration _fullSettleDelay = Duration(milliseconds: 950);
const Duration _accelFrameInterval = Duration(milliseconds: 20);
const double _accelJitterSmallX = 0.035;
const double _accelJitterBaseY = -0.999;

ViewfinderGridPainter _findViewfinderGridPainter(WidgetTester tester) {
  final canvasFinder = find.byType(ViewfinderCanvas);
  expect(canvasFinder, findsOneWidget);
  final paintFinder = find.descendant(
    of: canvasFinder,
    matching: find.byWidgetPredicate(
      (widget) =>
          widget is CustomPaint && widget.painter is ViewfinderGridPainter,
    ),
  );
  final painters = tester
      .widgetList<CustomPaint>(paintFinder)
      .map((widget) => widget.painter! as ViewfinderGridPainter)
      .toList(growable: false);
  expect(painters, isNotEmpty);
  final horizonPainters = painters
      .where((p) => p.paintHorizonOnly)
      .toList(growable: false);
  if (horizonPainters.isNotEmpty) {
    expect(horizonPainters, hasLength(1));
    return horizonPainters.single;
  }
  expect(painters, hasLength(1));
  return painters.single;
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('Electronic Horizon & 2D Plumb Spirit Level (S4)', () {
    testWidgets(
      'computes world-aligned roll across Deg0, Deg90, Deg180, and Deg270 without landscape clamping or upside-down inversion',
      (tester) async {
        await tester.binding.setSurfaceSize(
          const Size(_viewportWidth, _viewportHeight),
        );
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final container = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        // 0. Calibration Bench / fixed desktop sensor has no live motion sensor -> hidden.
        var painter = _findViewfinderGridPainter(tester);
        expect(
          container.read(filmicStudioControllerProvider).horizonLevel.mode,
          equals(HorizonLevelMode.unavailable),
        );
        expect(painter.drawsActiveHorizonOrPlumb, isFalse);

        // 1. Deg0 upright portrait: level (0°) and +10° CW phone tilt (-10° counter-roll).
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: -1.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        var state = container.read(filmicStudioControllerProvider);
        painter = _findViewfinderGridPainter(tester);
        expect(state.captureOrientation, equals(CaptureOrientation.deg0));
        expect(state.horizonLevel.mode, equals(HorizonLevelMode.horizon));
        expect(state.horizonLevel.isLevel, isTrue);
        expect(state.horizonRollDegrees, closeTo(0.0, _angleToleranceDeg));
        expect(painter.drawsActiveHorizonOrPlumb, isTrue);
        expect(
          painter.baseOrientationTurns,
          closeTo(_zeroTurns, _turnTolerance),
        );

        controller.updateGravity(
          const GravityVector(
            x: _sin10Deg,
            y: -_cos10Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.captureOrientation, equals(CaptureOrientation.deg0));
        expect(state.horizonLevel.isLevel, isFalse);
        expect(
          state.horizonRollDegrees,
          closeTo(_expectedTiltedRollCcwDeg, _angleToleranceDeg),
        );

        // 2. Deg90 landscape right (top edge -> right): dead level = 0° (NOT pegged at -45°!) + ±10° tilts.
        controller.updateGravity(
          const GravityVector(
            x: 1.0,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        painter = _findViewfinderGridPainter(tester);
        expect(state.captureOrientation, equals(CaptureOrientation.deg90));
        expect(state.horizonLevel.mode, equals(HorizonLevelMode.horizon));
        expect(state.horizonLevel.isLevel, isTrue);
        expect(state.horizonRollDegrees, closeTo(0.0, _angleToleranceDeg));
        expect(
          painter.baseOrientationTurns,
          closeTo(_quarterTurnCcw, _turnTolerance),
        );

        // Deg90 + 10° CW phone tilt (100° total CW: x = cos(10°), y = +sin(10°)).
        controller.updateGravity(
          const GravityVector(
            x: _cos10Deg,
            y: _sin10Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.captureOrientation, equals(CaptureOrientation.deg90));
        expect(state.horizonLevel.isLevel, isFalse);
        expect(
          state.horizonRollDegrees,
          closeTo(_expectedTiltedRollCcwDeg, _angleToleranceDeg),
        );

        // 3. Deg180 upside-down portrait: dead level = 0°, +10° CW tilt (190°: x = -sin(10°), y = +cos(10°)) -> -10° counter-roll!
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: 1.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        painter = _findViewfinderGridPainter(tester);
        expect(state.captureOrientation, equals(CaptureOrientation.deg180));
        expect(state.horizonLevel.isLevel, isTrue);
        expect(state.horizonRollDegrees, closeTo(0.0, _angleToleranceDeg));
        expect(
          painter.baseOrientationTurns,
          closeTo(_halfTurn, _turnTolerance),
        );

        controller.updateGravity(
          const GravityVector(
            x: -_sin10Deg,
            y: _cos10Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.captureOrientation, equals(CaptureOrientation.deg180));
        expect(
          state.horizonRollDegrees,
          closeTo(_expectedTiltedRollCcwDeg, _angleToleranceDeg),
        );

        // 4. Deg270 landscape left (top edge -> left): dead level = 0° (NOT pegged at +45°!) + 10° CCW tilt (+10° roll).
        controller.updateGravity(
          const GravityVector(
            x: -1.0,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        painter = _findViewfinderGridPainter(tester);
        expect(state.captureOrientation, equals(CaptureOrientation.deg270));
        expect(state.horizonLevel.isLevel, isTrue);
        expect(state.horizonRollDegrees, closeTo(0.0, _angleToleranceDeg));
        expect(
          painter.baseOrientationTurns,
          closeTo(_quarterTurnCw, _turnTolerance),
        );

        // Deg270 - 10° CCW phone tilt (260° total CW: x = -cos(10°), y = +sin(10°)) -> +10° counter-roll.
        controller.updateGravity(
          const GravityVector(
            x: -_cos10Deg,
            y: _sin10Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.captureOrientation, equals(CaptureOrientation.deg270));
        expect(
          state.horizonRollDegrees,
          closeTo(_expectedTiltedRollCwDeg, _angleToleranceDeg),
        );
      },
    );

    testWidgets(
      'switches to 2D Plumb mode overhead, hides on GravitySource.fixed, stays visible on >= 25° Dutch angle, and smooths raw accelerometer micro-tremor',
      (tester) async {
        await tester.binding.setSurfaceSize(
          const Size(_viewportWidth, _viewportHeight),
        );
        addTearDown(() => tester.binding.setSurfaceSize(null));

        var fakeNow = DateTime.utc(2026, 10, 30, 12);
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final container = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..debugClockNow = () => fakeNow;
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        // 1. GravitySource.fixed stays unavailable so desktop webcams never show a fake green 0° line.
        controller.updateGravity(GravityVector.fixedUpright);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).horizonLevel.mode,
          equals(HorizonLevelMode.unavailable),
        );
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isFalse,
        );

        // 2. Steep >= 25° intentional Dutch angle keeps horizon bar visible while unlocked.
        controller.updateGravity(
          const GravityVector(
            x: _sin30Deg,
            y: -_cos30Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).horizonLevel.mode,
          equals(HorizonLevelMode.dutchAngle),
        );
        expect(
          container.read(filmicStudioControllerProvider).horizonLevel.isLevel,
          isFalse,
        );
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isTrue,
        );

        // 3. Flat-lay overhead tilted -> HorizonLevelMode.plumb with non-zero plumb offsets.
        controller.updateGravity(
          const GravityVector(
            x: _plumbTiltedX,
            y: _plumbTiltedY,
            z: _plumbTiltedZ,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        var state = container.read(filmicStudioControllerProvider);
        var painter = _findViewfinderGridPainter(tester);
        expect(state.horizonLevel.mode, equals(HorizonLevelMode.plumb));
        expect(state.horizonLevel.isLevel, isFalse);
        expect(painter.drawsActiveHorizonOrPlumb, isTrue);
        expect(painter.horizonLevelMode, equals(HorizonLevelMode.plumb));

        // Flat-lay dead-level -> plumb locks green.
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: 0.0,
            z: -1.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.horizonLevel.mode, equals(HorizonLevelMode.plumb));
        expect(state.horizonLevel.isLevel, isTrue);

        // 4. Raw accelerometer micro-tremor (< 6° within 20ms) is damped by EMA.
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: -1.0,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        fakeNow = fakeNow.add(_accelFrameInterval);
        controller.updateGravity(
          const GravityVector(
            x: _accelJitterSmallX,
            y: _accelJitterBaseY,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        final dampedRoll = container
            .read(filmicStudioControllerProvider)
            .horizonRollDegrees
            .abs();
        // Unfiltered 0.035g is ~2.0°; with 20ms / 95ms EMA alpha ≈ 0.19, damped roll is < 1.0°.
        expect(dampedRoll, lessThan(1.0));
      },
    );

    testWidgets(
      'fires HapticPattern.dialDetent on level lock with 650ms cooldown, settles after 900ms, and suppresses during conflicting overlays',
      (tester) async {
        await tester.binding.setSurfaceSize(
          const Size(_viewportWidth, _viewportHeight),
        );
        addTearDown(() => tester.binding.setSurfaceSize(null));

        var fakeNow = DateTime.utc(2026, 10, 30, 14);
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final container = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..debugClockNow = () => fakeNow;
        final haptics = container.read(hapticServiceProvider);

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        // Start tilted (+10° CW), then cross into level (0°) -> fires detent haptic!
        controller.updateGravity(
          const GravityVector(
            x: _sin10Deg,
            y: -_cos10Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        haptics.clearHistory();

        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: -1.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        expect(haptics.history, contains(HapticPattern.dialDetent));
        expect(
          container.read(filmicStudioControllerProvider).isHorizonLevelSettled,
          isFalse,
        );

        // Within 650ms cooldown, tilting out and back in does NOT double-buzz.
        haptics.clearHistory();
        fakeNow = fakeNow.add(_beforeDetentCooldown);
        controller
          ..updateGravity(
            const GravityVector(
              x: _sin10Deg,
              y: -_cos10Deg,
              z: 0.0,
              source: GravitySource.gravity,
            ),
          )
          ..updateGravity(
            const GravityVector(
              x: 0.0,
              y: -1.0,
              z: 0.0,
              source: GravitySource.gravity,
            ),
          );
        await tester.pump();
        expect(haptics.history, isEmpty);

        // After 650ms cooldown, crossing into level fires detent again.
        fakeNow = fakeNow.add(_afterDetentCooldown);
        controller
          ..updateGravity(
            const GravityVector(
              x: _sin10Deg,
              y: -_cos10Deg,
              z: 0.0,
              source: GravitySource.gravity,
            ),
          )
          ..updateGravity(
            const GravityVector(
              x: 0.0,
              y: -1.0,
              z: 0.0,
              source: GravitySource.gravity,
            ),
          );
        await tester.pump();
        expect(haptics.history, contains(HapticPattern.dialDetent));

        // Holding level for 900ms transitions isHorizonLevelSettled -> true; tilting wakes immediately.
        await tester.pump(_beforeSettleDelay);
        expect(
          container.read(filmicStudioControllerProvider).isHorizonLevelSettled,
          isFalse,
        );
        await tester.pump(_fullSettleDelay);
        expect(
          container.read(filmicStudioControllerProvider).isHorizonLevelSettled,
          isTrue,
        );
        expect(
          _findViewfinderGridPainter(tester).isHorizonLevelSettled,
          isTrue,
        );

        controller.updateGravity(
          const GravityVector(
            x: _sin10Deg,
            y: -_cos10Deg,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).isHorizonLevelSettled,
          isFalse,
        );

        // Coexistence suppression:
        // 1. Split compare suppresses horizon
        controller.toggleSplitCompare();
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isFalse,
        );
        controller.toggleSplitCompare();
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isTrue,
        );

        // 2. False color suppresses horizon
        controller.toggleFalseColor();
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isFalse,
        );
        controller.toggleFalseColor();
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isTrue,
        );

        // 3. Manual focus loupe (isMfDialActive) suppresses horizon
        await controller.setManualFocusWithLoupe(
          _viewportWidth / _viewportHeight,
        );
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isFalse,
        );
        controller.endManualFocusGesture();
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isTrue,
        );

        // 4. Central tap-to-focus reticle [0.30..0.70] suppresses horizon, peripheral reticle keeps it!
        await controller.tapFocusAndMeterAt(_centralFocusPoint);
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isFalse,
        );

        await controller.tapFocusAndMeterAt(_peripheralFocusPoint);
        await tester.pump();
        expect(
          _findViewfinderGridPainter(tester).drawsActiveHorizonOrPlumb,
          isTrue,
        );
      },
    );
  });
}
