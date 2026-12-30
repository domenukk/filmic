import 'dart:async';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_interactive_edit_scope.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/rust/capture/orientation.dart'
    show CaptureOrientation, GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _compactPhoneSize = Size(430.0, 932.0);
const Size _unfoldedTabletPortrait = Size(768.0, 860.0);
const Size _unfoldedBookViewport = Size(880.0, 720.0);
const Size _unfoldedTabletopViewport = Size(720.0, 880.0);
const Size _desktopViewport = Size(1280.0, 800.0);
const Duration _settlePump = Duration(milliseconds: 120);
const double _turnTolerance = 1e-4;
const double _zeroTurns = 0.0;
const double _quarterCcw = -0.25;
const double _quarterCw = 0.25;
const double _halfTurn = 0.5;
const int _rot0 = 0;
const int _rot90 = 90;
const int _rot180 = 180;
const int _rot270 = 270;
const double _bookCreaseLeft = 430.0;
const double _bookCreaseWidth = 20.0;
const double _tabletopCreaseTop = 430.0;
const double _tabletopCreaseHeight = 20.0;
const double _midIntervalFraction = 0.5;
const double _editedExposureEv = 1.25;
const double _editedContrast = 1.45;
const int _videoFrameCount = 5;
const int _videoMidFrameIndex = 2;
const int _videoDurationMs = 4000;
const int _videoWidth = 320;
const int _videoHeight = 240;
const int _videoFps = 24;
const double _evTolerance = 1e-2;
const Offset _speedDragStart = Offset(420.0, 320.0);
const Offset _speedDragTick1 = Offset(480.0, 320.0);
const Offset _speedDragTick2 = Offset(520.0, 320.0);
const Offset _speedDragTick3 = Offset(560.0, 320.0);
const StandardMethodCodec _standardCodec = StandardMethodCodec();

class _FixedPostureNotifier extends DisplayPostureNotifier {
  _FixedPostureNotifier(this._posture);
  final DisplayPosture _posture;

  @override
  DisplayPosture build() => _posture;
}

class _CapturingOrientationCameraService extends CrossPlatformCameraService {
  _CapturingOrientationCameraService() : super(driverOverride: null);

  final StreamController<GravityOrientationSample> samples =
      StreamController<GravityOrientationSample>.broadcast();

  @override
  Stream<GravityOrientationSample> get orientationSamples => samples.stream;
}

VideoRollItem _buildSeededTwoKeyframeVideoClip() {
  const bridge = FilmicBridgeService();
  final baseRecipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
  final endRecipe = baseRecipe.copyWith(exposureCompensation: 0.6);
  final frame = bridge.renderSimulatedViewfinderFrame(
    scene: SyntheticScenePreset.goldenHourPortrait,
    width: _videoWidth,
    height: _videoHeight,
    recipe: baseRecipe,
    stockId: FilmStockId.chrome64,
    iso: 100,
    shutterSpeedS: 1.0 / 125.0,
    focusDistanceM: 2.0,
    timeSec: 0.0,
    useBayerRawPipeline: false,
  );
  final frames = List<Uint8List>.generate(
    _videoFrameCount,
    (_) => Uint8List.fromList(frame.ungradedBmpBytes),
  );
  return VideoRollItem(
    id: 'vid_s90_kf_clip',
    capturedAt: DateTime.utc(2026, 12, 3, 10),
    videoFilePath: '',
    fileStatus: VideoClipFileStatus.placeholder,
    posterBmpBytes: Uint8List.fromList(frame.gradedBmpBytes),
    ungradedPosterBmpBytes: Uint8List.fromList(frame.ungradedBmpBytes),
    recordedFrameBmps: frames,
    selectedPreviewFrameIndex: _videoMidFrameIndex,
    width: _videoWidth,
    height: _videoHeight,
    fps: _videoFps,
    duration: const Duration(milliseconds: _videoDurationMs),
    droppedFrames: 0,
    is10BitLog: false,
    logSourceLabel: 'SDR',
    stockId: FilmStockId.chrome64,
    recipeSnapshot: baseRecipe,
    gradeKeyframes: <VideoGradeKeyframe>[
      VideoGradeKeyframe(
        timeFraction: 0.0,
        stockId: FilmStockId.chrome64,
        recipe: baseRecipe,
      ),
      VideoGradeKeyframe(
        timeFraction: 1.0,
        stockId: FilmStockId.chrome64,
        recipe: endRecipe,
      ),
    ],
  );
}

Future<Object?> _simulateControlCallback(String method, Object? args) async {
  final completer = Completer<ByteData?>();
  TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .handlePlatformMessage(
        HardwareCameraChannelName.control,
        _standardCodec.encodeMethodCall(MethodCall(method, args)),
        completer.complete,
      );
  final reply = await completer.future;
  return reply == null ? null : _standardCodec.decodeEnvelope(reply);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('S90.3/4 P0-1: Unified Viewfinder Rotation & Residual Horizon', () {
    test(
      'resolveViewfinderUiCounterRotationTurns & resolveResidualHorizonTurns cover all chassis and display rotations',
      () {
        for (final orient in CaptureOrientation.values) {
          // Unfolded Android foldable / tablet (`>= 600 dp`, `NOSENSOR`-locked,
          // `displayRotation == 0`) counter-rotates only on-screen UI icons in place.
          expect(
            resolveViewfinderUiCounterRotationTurns(
              captureOrientation: orient,
              displayRotationDegrees: _rot0,
              viewportSize: _unfoldedTabletPortrait,
              platform: TargetPlatform.android,
              isWeb: false,
            ),
            closeTo(orient.counterRotationTurns, _turnTolerance),
          );
          // Unfolded iOS tablet (`>= 600 dp`, OS-rotating) -> strictly 0.0 UI turns.
          expect(
            resolveViewfinderUiCounterRotationTurns(
              captureOrientation: orient,
              displayRotationDegrees: _rot0,
              viewportSize: _unfoldedTabletPortrait,
              platform: TargetPlatform.iOS,
              isWeb: false,
            ),
            equals(_zeroTurns),
          );
          // Book / Tabletop split -> strictly 0.0 UI turns even on smaller splits.
          expect(
            resolveViewfinderUiCounterRotationTurns(
              captureOrientation: orient,
              displayRotationDegrees: _rot0,
              viewportSize: _compactPhoneSize,
              hasFoldableSplit: true,
              platform: TargetPlatform.android,
              isWeb: false,
            ),
            equals(_zeroTurns),
          );
          // Non-zero OS display rotation -> strictly 0.0 UI turns.
          for (final disp in const <int>[_rot90, _rot180, _rot270]) {
            expect(
              resolveViewfinderUiCounterRotationTurns(
                captureOrientation: orient,
                displayRotationDegrees: disp,
                viewportSize: _compactPhoneSize,
                platform: TargetPlatform.android,
                isWeb: false,
              ),
              equals(_zeroTurns),
            );
          }
          // Desktop / Web -> strictly 0.0 UI turns.
          expect(
            resolveViewfinderUiCounterRotationTurns(
              captureOrientation: orient,
              displayRotationDegrees: _rot0,
              viewportSize: _compactPhoneSize,
              platform: TargetPlatform.linux,
              isWeb: false,
            ),
            equals(_zeroTurns),
          );
          expect(
            resolveViewfinderUiCounterRotationTurns(
              captureOrientation: orient,
              displayRotationDegrees: _rot0,
              viewportSize: _compactPhoneSize,
              platform: TargetPlatform.android,
              isWeb: true,
            ),
            equals(_zeroTurns),
          );
        }

        // Portrait-locked compact phone with displayRotation == 0 preserves icon counter-rotation.
        expect(
          resolveViewfinderUiCounterRotationTurns(
            captureOrientation: CaptureOrientation.deg90,
            displayRotationDegrees: _rot0,
            viewportSize: _compactPhoneSize,
            platform: TargetPlatform.android,
            isWeb: false,
          ),
          closeTo(_quarterCcw, _turnTolerance),
        );
        expect(
          resolveViewfinderUiCounterRotationTurns(
            captureOrientation: CaptureOrientation.deg180,
            displayRotationDegrees: _rot0,
            viewportSize: _compactPhoneSize,
            platform: TargetPlatform.android,
            isWeb: false,
          ),
          closeTo(_halfTurn, _turnTolerance),
        );
        expect(
          resolveViewfinderUiCounterRotationTurns(
            captureOrientation: CaptureOrientation.deg270,
            displayRotationDegrees: _rot0,
            viewportSize: _compactPhoneSize,
            platform: TargetPlatform.android,
            isWeb: false,
          ),
          closeTo(_quarterCw, _turnTolerance),
        );

        // Residual horizon cancels matching OS display rotations (0°, 90°, 180°, 270°) -> zero double-rotation.
        expect(
          resolveResidualHorizonTurns(
            captureOrientation: CaptureOrientation.deg270,
            displayRotationDegrees: _rot90,
            viewportSize: _unfoldedTabletPortrait,
          ),
          closeTo(_zeroTurns, _turnTolerance),
        );
        expect(
          resolveResidualHorizonTurns(
            captureOrientation: CaptureOrientation.deg180,
            displayRotationDegrees: _rot180,
            viewportSize: _unfoldedTabletPortrait,
          ),
          closeTo(_zeroTurns, _turnTolerance),
        );
        expect(
          resolveResidualHorizonTurns(
            captureOrientation: CaptureOrientation.deg90,
            displayRotationDegrees: _rot270,
            viewportSize: _unfoldedTabletPortrait,
          ),
          closeTo(_zeroTurns, _turnTolerance),
        );

        // Backwards-compatible wire decoder accepts maps with and without displayRotationDegrees.
        final legacy = decodeGravityOrientationSample(const <Object?, Object?>{
          HardwareCameraKey.gravityX: 0.0,
          HardwareCameraKey.gravityY: -1.0,
          HardwareCameraKey.gravityZ: 0.0,
          HardwareCameraKey.gravitySource: 'gravity',
        });
        expect(legacy.displayRotationDegrees, isNull);
        final modern = decodeGravityOrientationSample(const <Object?, Object?>{
          HardwareCameraKey.gravityX: 0.0,
          HardwareCameraKey.gravityY: 1.0,
          HardwareCameraKey.gravityZ: 0.0,
          HardwareCameraKey.gravitySource: 'gravity',
          HardwareCameraKey.displayRotationDegrees: _rot180,
        });
        expect(modern.displayRotationDegrees, equals(_rot180));
      },
    );

    testWidgets(
      'unfolded tablet at deg180/deg90/deg270 keeps focal pills & icons at 0.0 turns while displayRotationDegrees zeros residual horizon',
      (tester) async {
        tester.view.physicalSize = _unfoldedTabletPortrait;
        tester.view.devicePixelRatio = 1.0;
        await tester.binding.setSurfaceSize(_unfoldedTabletPortrait);
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
          tester.binding.setSurfaceSize(null);
        });

        final cam = _CapturingOrientationCameraService();
        addTearDown(() => unawaited(cam.samples.close()));
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
          ],
        );
        addTearDown(container.dispose);

        await tester.runAsync(() => selectCalibrationBench(container));
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settlePump);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        // Hold unfolded tablet upside-down (`deg180`) with OS display rotated 180°.
        ctrl.updateGravity(
          const GravityVector(
            x: 0.0,
            y: 1.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
          displayRotationDegrees: _rot180,
        );
        await tester.pump(_settlePump);

        final state = container.read(filmicStudioControllerProvider);
        expect(state.captureOrientation, equals(CaptureOrientation.deg180));
        expect(state.displayRotationDegrees, equals(_rot180));

        // Every AnimatedRotation in Viewfinder (focal pills, icons, badges) must be strictly 0.0 turns.
        final rotations = tester
            .widgetList<AnimatedRotation>(
              find.descendant(
                of: find.byType(ViewfinderWorkspace),
                matching: find.byType(AnimatedRotation),
              ),
            )
            .toList();
        expect(rotations, isNotEmpty);
        for (final rot in rotations) {
          expect(rot.turns, closeTo(_zeroTurns, _turnTolerance));
        }

        // Grid/horizon painter residual horizon cancels deg180 + displayRotationDegrees=180 -> 0.0.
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
        final painter = horizonPainters.isNotEmpty
            ? horizonPainters.single
            : painters.single;
        expect(
          painter.effectiveHorizonBaseTurns(_unfoldedTabletPortrait),
          closeTo(_zeroTurns, _turnTolerance),
        );
        // Drain the 900 ms horizon settle timer before Flutter verifies invariants.
        await tester.pump(const Duration(seconds: 1));
      },
    );
  });

  group(
    'S90.3/4 P0-2: Per-Workspace Shortcut Isolation, Darkroom Enter/E, Viewfinder Esc & Cmd+Opt+V',
    () {
      testWidgets(
        'Darkroom and Settings isolate viewfinder/recipe keys, Darkroom Enter/E opens Film Lab, Viewfinder Esc dismisses panels, and Cmd+Opt+V opens Selective Paste',
        (tester) async {
          tester.view.physicalSize = _desktopViewport;
          tester.view.devicePixelRatio = 1.0;
          await tester.binding.setSurfaceSize(_desktopViewport);
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
            tester.binding.setSurfaceSize(null);
          });

          final container = createTestContainer();
          addTearDown(container.dispose);
          await tester.runAsync(() => selectCalibrationBench(container));
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await tester.runAsync(() async {
            await ctrl.triggerShutterCapture();
            await ctrl.waitForPendingCaptureFlushes();
          });

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pumpAndSettle();

          // 1. Viewfinder Escape dismisses Manual Dials, Live Scopes, and Split Compare.
          ctrl.setShowManualDials(true);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).showManualDials,
            isTrue,
          );
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).showManualDials,
            isFalse,
          );

          ctrl.toggleSplitCompare();
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).splitCompareEnabled,
            isTrue,
          );
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).splitCompareEnabled,
            isFalse,
          );

          // 2. Darkroom: hidden viewfinder & recipe keys must NOT mutate state.
          ctrl.selectWorkspace(WorkspaceTab.darkroom);
          await tester.pumpAndSettle();
          final beforeDarkroom = container.read(filmicStudioControllerProvider);
          for (final key in const <LogicalKeyboardKey>[
            LogicalKeyboardKey.digit5,
            LogicalKeyboardKey.numpad1,
            LogicalKeyboardKey.numpad5,
            LogicalKeyboardKey.keyT,
            LogicalKeyboardKey.keyI,
            LogicalKeyboardKey.keyX,
            LogicalKeyboardKey.keyZ,
            LogicalKeyboardKey.keyG,
            LogicalKeyboardKey.keyM,
            LogicalKeyboardKey.keyP,
            LogicalKeyboardKey.bracketRight,
          ]) {
            await tester.sendKeyEvent(key);
            await tester.pump();
          }
          final afterDarkroom = container.read(filmicStudioControllerProvider);
          expect(afterDarkroom.captureMode, equals(beforeDarkroom.captureMode));
          expect(
            afterDarkroom.activeStockId,
            equals(beforeDarkroom.activeStockId),
          );
          expect(
            afterDarkroom.activeRecipe.darkroomToner,
            equals(beforeDarkroom.activeRecipe.darkroomToner),
          );
          expect(
            afterDarkroom.activeRecipe.infraredMode,
            equals(beforeDarkroom.activeRecipe.infraredMode),
          );
          expect(
            afterDarkroom.activeRecipe.zebraStripesEnabled,
            equals(beforeDarkroom.activeRecipe.zebraStripesEnabled),
          );

          // 3. Darkroom Cmd+Option+V (`meta: true, alt: true`) opens Selective Paste Look dialog.
          ctrl.copySelectedCaptureLook();
          await tester.pump();
          await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
          await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
          await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
          await tester.pumpAndSettle();
          expect(
            find.byKey(GradingToolsKeys.selectivePasteDialog),
            findsOneWidget,
          );
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();

          // 4. Darkroom Enter opens selected photo in Film Lab.
          await tester.sendKeyEvent(LogicalKeyboardKey.enter);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.filmLab),
          );
          expect(
            container
                .read(filmicStudioControllerProvider)
                .filmLabGradesSelectedPhoto,
            isTrue,
          );

          // 5. Film Lab isolates Numpad 1..5 & digit 5 from CaptureMode.
          final modeInLab = container
              .read(filmicStudioControllerProvider)
              .captureMode;
          await tester.sendKeyEvent(LogicalKeyboardKey.digit5);
          await tester.sendKeyEvent(LogicalKeyboardKey.numpad5);
          await tester.pump();
          expect(
            container.read(filmicStudioControllerProvider).captureMode,
            equals(modeInLab),
          );

          // 6. Return to Darkroom and test `E` opens Film Lab as well.
          ctrl.finishPhotoEdit(keepChanges: false);
          ctrl.selectWorkspace(WorkspaceTab.darkroom);
          await tester.pumpAndSettle();
          await tester.sendKeyEvent(LogicalKeyboardKey.keyE);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.filmLab),
          );

          // 7. Settings (diagnostics) isolates Split Compare `B` and recipe/capture keys.
          ctrl.finishPhotoEdit(keepChanges: false);
          ctrl.selectWorkspace(WorkspaceTab.diagnostics);
          await tester.pumpAndSettle();
          final beforeSettings = container.read(filmicStudioControllerProvider);
          await tester.sendKeyEvent(LogicalKeyboardKey.keyB);
          await tester.sendKeyEvent(LogicalKeyboardKey.keyT);
          await tester.sendKeyEvent(LogicalKeyboardKey.digit5);
          await tester.pump();
          final afterSettings = container.read(filmicStudioControllerProvider);
          expect(
            afterSettings.splitCompareEnabled,
            equals(beforeSettings.splitCompareEnabled),
          );
          expect(afterSettings.captureMode, equals(beforeSettings.captureMode));

          // 8. Shortcuts overlay documents Darkroom `Edit in Film Lab` and `Cmd+Opt+V`.
          await tester.sendKeyEvent(LogicalKeyboardKey.f1);
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
          expect(
            find.text(StringConstants.shortcutsEditInFilmLabLabel),
            findsOneWidget,
          );
          expect(
            find.text(StringConstants.shortcutsSelectivePasteCmdKey),
            findsOneWidget,
          );
        },
      );
    },
  );

  group('S90.3/4 P0-3: Video Mid-Interval Auto-Pin Keyframe Coalescing & LOD', () {
    testWidgets(
      'Speed-Key multi-tick drag between 2 keyframes auto-pins strictly 1 coalesced keyframe and updates preview',
      (tester) async {
        tester.view.physicalSize = _desktopViewport;
        tester.view.devicePixelRatio = 1.0;
        await tester.binding.setSurfaceSize(_desktopViewport);
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
          tester.binding.setSurfaceSize(null);
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final clip = _buildSeededTwoKeyframeVideoClip();
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          clip,
        ], selectedClipId: clip.id);
        ctrl.openSelectedPhotoInFilmLab();

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .gradeKeyframes
              .length,
          equals(2),
        );

        // Hold Speed Key `1` (Exposure) and scrub across 3 pointer ticks at mid-interval (0.5).
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final gesture = await tester.startGesture(_speedDragStart);
        await gesture.moveTo(_speedDragTick1);
        await tester.pump();
        await gesture.moveTo(_speedDragTick2);
        await tester.pump();
        await gesture.moveTo(_speedDragTick3);
        await tester.pump();
        await gesture.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();

        final updatedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        // Strictly 1 auto-pinned keyframe added at 0.50 (2 -> 3, never duplicated across ticks).
        expect(updatedClip.gradeKeyframes.length, equals(3));
        final midKf = updatedClip.gradeKeyframes[1];
        expect(
          midKf.clampedFraction,
          closeTo(_midIntervalFraction, _evTolerance),
        );
        expect(
          midKf.recipe.exposureCompensation,
          closeTo(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .exposureCompensation,
            _evTolerance,
          ),
        );

        // Subsequent direct slider edit at same mid-interval updates that exact keyframe in place.
        ctrl.setExposureCompensation(_editedExposureEv);
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _editedContrast),
        );
        await tester.pumpAndSettle();
        final afterSliderClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(afterSliderClip.gradeKeyframes.length, equals(3));
        expect(
          afterSliderClip.gradeKeyframes[1].recipe.exposureCompensation,
          closeTo(_editedExposureEv, _evTolerance),
        );
        expect(
          afterSliderClip.gradeKeyframes[1].recipe.contrast,
          closeTo(_editedContrast, _evTolerance),
        );
        expect(
          afterSliderClip.recipeSnapshot.exposureCompensation,
          closeTo(_editedExposureEv, _evTolerance),
        );
      },
    );

    testWidgets(
      'video interactive preview applies scrubbing LOD during active scrub and re-renders full quality on release',
      (tester) async {
        FilmLabInteractiveEditTracker.resetAll();
        addTearDown(FilmLabInteractiveEditTracker.resetAll);

        const bridge = FilmicBridgeService();
        final recordedRecipes = <FilmRecipe>[];
        final spyWorker = _SpyVideoLodWorker(
          FilmicCaptureWorker(bridge: bridge),
          onDevelopEncoded: recordedRecipes.add,
        );
        final container = createTestContainer(
          extraOverrides: <Override>[
            filmicCaptureWorkerProvider.overrideWithValue(spyWorker),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final clip = _buildSeededTwoKeyframeVideoClip();
        final p3Recipe = clip.recipeSnapshot.copyWith(
          colorSpace: OutputColorSpace.displayP3.toRust(),
        );
        final p3Clip = clip.copyWith(
          recipeSnapshot: p3Recipe,
          gradeKeyframes: <VideoGradeKeyframe>[
            VideoGradeKeyframe(
              timeFraction: 0.0,
              stockId: FilmStockId.chrome64,
              recipe: p3Recipe,
            ),
            VideoGradeKeyframe(
              timeFraction: 1.0,
              stockId: FilmStockId.chrome64,
              recipe: p3Recipe.copyWith(exposureCompensation: 0.6),
            ),
          ],
        );
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          p3Clip,
        ], selectedClipId: p3Clip.id);
        ctrl.openSelectedPhotoInFilmLab();
        await tester.pump(_settlePump);

        // 1) Active drag scrub -> LOD reduces DisplayP3 -> sRgb during drag.
        recordedRecipes.clear();
        FilmLabInteractiveEditTracker.begin(
          FilmLabInteractiveEditKind.videoTimeline,
        );
        ctrl.setExposureCompensation(_editedExposureEv);
        await tester.pump();
        expect(recordedRecipes, isNotEmpty);
        expect(
          recordedRecipes.last.typedColorSpace,
          equals(OutputColorSpace.sRgb),
          reason: 'Active video scrub must pass scrubbing LOD recipe',
        );

        // 2) Releasing interactive scrub -> full-quality DisplayP3 re-render fires.
        recordedRecipes.clear();
        FilmLabInteractiveEditTracker.end(
          FilmLabInteractiveEditKind.videoTimeline,
        );
        await tester.pump(_settlePump);
        expect(recordedRecipes, isNotEmpty);
        expect(
          recordedRecipes.last.typedColorSpace,
          equals(OutputColorSpace.displayP3),
          reason: 'Releasing active video scrub must re-render full quality',
        );

        // 3) Discrete timeline scrub applies scrubbing LOD immediately and settles to full quality.
        recordedRecipes.clear();
        ctrl.scrubVideoPreviewFraction(0.25);
        await tester.pump();
        expect(recordedRecipes, isNotEmpty);
        expect(
          recordedRecipes.first.typedColorSpace,
          equals(OutputColorSpace.sRgb),
        );
        await tester.pump(const Duration(milliseconds: 200));
        expect(
          recordedRecipes.last.typedColorSpace,
          equals(OutputColorSpace.displayP3),
        );
      },
    );
  });

  group(
    'S90.3/4 P0-4: Book & Tabletop Darkroom Video Transport & Center Play Visibility',
    () {
      for (final scenario in <(String, Size, DisplayPosture)>[
        (
          'Book split',
          _unfoldedBookViewport,
          const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            isFoldableDevice: true,
            divisionRects: <Rect>[
              Rect.fromLTWH(_bookCreaseLeft, 0.0, _bookCreaseWidth, 720.0),
            ],
          ),
        ),
        (
          'Tabletop split',
          _unfoldedTabletopViewport,
          const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            isFoldableDevice: true,
            divisionRects: <Rect>[
              Rect.fromLTWH(
                0.0,
                _tabletopCreaseTop,
                720.0,
                _tabletopCreaseHeight,
              ),
            ],
          ),
        ),
      ]) {
        testWidgets(
          '${scenario.$1}: opening Info drawer preserves video transport and center play button',
          (tester) async {
            final viewport = scenario.$2;
            tester.view.physicalSize = viewport;
            tester.view.devicePixelRatio = 1.0;
            await tester.binding.setSurfaceSize(viewport);
            addTearDown(() {
              tester.view.resetPhysicalSize();
              tester.view.resetDevicePixelRatio();
              tester.binding.setSurfaceSize(null);
            });

            final container = createTestContainer(
              extraOverrides: <Override>[
                displayPostureProvider.overrideWith(
                  () => _FixedPostureNotifier(scenario.$3),
                ),
              ],
            );
            addTearDown(container.dispose);
            final ctrl = container.read(
              filmicStudioControllerProvider.notifier,
            );
            final clip = _buildSeededTwoKeyframeVideoClip();
            ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
              clip,
            ], selectedClipId: clip.id);
            ctrl.selectWorkspace(WorkspaceTab.darkroom);

            await tester.pumpWidget(
              UncontrolledProviderScope(
                container: container,
                child: MaterialApp(
                  theme: FilmicTheme.buildDarkTheme(),
                  home: MediaQuery(
                    data: MediaQueryData(size: viewport),
                    child: const Scaffold(
                      backgroundColor: FilmicColors.obsidianChassis,
                      body: DarkroomWorkspace(),
                    ),
                  ),
                ),
              ),
            );
            await tester.pump(_settlePump);

            // Open the Info drawer.
            final infoButton = find.byKey(
              FilmicDarkroomKeys.darkroomToggleInfoButton,
            );
            expect(infoButton, findsOneWidget);
            await tester.tap(infoButton);
            await tester.pumpAndSettle();

            // Transport progress track must remain mounted & visible.
            expect(
              find.byKey(FilmicDarkroomKeys.darkroomVideoTransportProgress),
              findsOneWidget,
            );

            // Center play overlay must NOT be suppressed (opacity > 0.5).
            final centerPlay = find.byKey(
              FilmicDarkroomKeys.darkroomVideoCenterPlayButton,
            );
            expect(centerPlay, findsOneWidget);
            final opacityWidget = tester.widget<AnimatedOpacity>(
              find
                  .ancestor(
                    of: centerPlay,
                    matching: find.byType(AnimatedOpacity),
                  )
                  .first,
            );
            expect(opacityWidget.opacity, equals(1.0));
          },
        );
      }
    },
  );

  group(
    'S90.3/4 P1-4: Android Thermal Wire Event Updates TopThermalPressureIndicator',
    () {
      testWidgets(
        'onThermalPressureChanged control callback surfaces TopThermalPressureIndicator',
        (tester) async {
          tester.view.physicalSize = _compactPhoneSize;
          tester.view.devicePixelRatio = 1.0;
          await tester.binding.setSurfaceSize(_compactPhoneSize);
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
            tester.binding.setSurfaceSize(null);
          });

          final cameraService = CrossPlatformCameraService();
          final container = createTestContainer(
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
          );
          addTearDown(container.dispose);
          await tester.runAsync(() => selectCalibrationBench(container));

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_settlePump);

          expect(find.byType(TopThermalPressureIndicator), findsNothing);

          final ack = await _simulateControlCallback(
            HardwareCameraMethod.onThermalPressureChanged.wire,
            const <String, Object?>{
              HardwareCameraKey.thermalState: 'serious',
              HardwareCameraKey.systemPressureLevel: 'serious',
              HardwareCameraKey.systemPressureFactors: <String>[
                'systemTemperature',
              ],
            },
          );
          expect(ack, isTrue);
          await tester.pump(_settlePump);

          expect(
            container.read(cameraThermalPressureProvider).level,
            equals(ThermalPressureLevel.serious),
          );
          expect(find.byType(TopThermalPressureIndicator), findsOneWidget);
        },
      );
    },
  );
}

final class _SpyVideoLodWorker implements FilmicCaptureWorker {
  _SpyVideoLodWorker(this._inner, {required this.onDevelopEncoded});

  final FilmicCaptureWorker _inner;
  final void Function(FilmRecipe recipe) onDevelopEncoded;

  @override
  bool get runsSynchronouslyInTests => _inner.runsSynchronouslyInTests;

  @override
  Future<void> warmUp() => _inner.warmUp();

  @override
  Future<DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) {
    onDevelopEncoded(recipe);
    return _inner.developEncodedPhoto(
      encodedBytes: encodedBytes,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: jpegQuality,
    );
  }

  @override
  Future<DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) => _inner.developDngFileBytes(
    dngBytes: dngBytes,
    recipe: recipe,
    stockId: stockId,
    jpegQuality: jpegQuality,
  );

  @override
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  }) => _inner.developLiveViewfinderFrame(
    rgbBytes: rgbBytes,
    width: width,
    height: height,
    recipe: recipe,
    stockId: stockId,
    jpegQuality: jpegQuality,
    computeRangefinder: computeRangefinder,
    prevPeakSharpness: prevPeakSharpness,
    prevSharpness: prevSharpness,
    dialDeltaM: dialDeltaM,
  );

  @override
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) => _inner.captureSyntheticRawDng(
    scene: scene,
    width: width,
    height: height,
    iso: iso,
    shutterSpeedS: shutterSpeedS,
    focusDistanceM: focusDistanceM,
    recipe: recipe,
    stockId: stockId,
  );

  @override
  Future<DevelopedPhotoResult> captureSyntheticFilmJpeg({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) => _inner.captureSyntheticFilmJpeg(
    scene: scene,
    width: width,
    height: height,
    iso: iso,
    shutterSpeedS: shutterSpeedS,
    focusDistanceM: focusDistanceM,
    timeSec: timeSec,
    recipe: recipe,
    stockId: stockId,
  );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStack({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) => _inner.captureSyntheticBurstStack(
    scene: scene,
    width: width,
    height: height,
    iso: iso,
    shutterSpeedS: shutterSpeedS,
    focusDistanceM: focusDistanceM,
    recipe: recipe,
    stockId: stockId,
  );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdr({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
  }) => _inner.captureSyntheticBracketHdr(
    scene: scene,
    width: width,
    height: height,
    baseShutterSpeedS: baseShutterSpeedS,
    focusDistanceM: focusDistanceM,
    hdrRecipe: hdrRecipe,
    stockId: stockId,
  );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticMultiExposurePass2({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int pass1Iso,
    required double pass1ShutterSpeedS,
    required int pass2Iso,
    required double pass2ShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe compositeRecipe,
    required FilmStockId? stockId,
  }) => _inner.captureSyntheticMultiExposurePass2(
    scene: scene,
    width: width,
    height: height,
    pass1Iso: pass1Iso,
    pass1ShutterSpeedS: pass1ShutterSpeedS,
    pass2Iso: pass2Iso,
    pass2ShutterSpeedS: pass2ShutterSpeedS,
    focusDistanceM: focusDistanceM,
    compositeRecipe: compositeRecipe,
    stockId: stockId,
  );

  @override
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDng({
    required Uint8List bytes,
    required bool isTiff,
    required int sensorWidth,
    required int sensorHeight,
    required String deviceMake,
    required String deviceModel,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
  }) => _inner.developInMemoryRawOrDng(
    bytes: bytes,
    isTiff: isTiff,
    sensorWidth: sensorWidth,
    sensorHeight: sensorHeight,
    deviceMake: deviceMake,
    deviceModel: deviceModel,
    recipe: recipe,
    stockId: stockId,
    includeDng: includeDng,
  );
}
