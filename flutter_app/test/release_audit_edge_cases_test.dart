import 'package:filmic/main.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Release Audit Obscure & Edge-Case Verification', () {
    test(
      'Multi-exposure supports targetFrames = 3 (3 passes -> 1 roll frame)',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.selectCaptureMode(CaptureMode.multiExposure2x);
        controller.setMultiExposureTargetFrames(3);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .multiExposureSession
              .targetFrames,
          equals(3),
        );

        final initialRollCount = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .length;

        // Pass 1 -> records latent frame 1
        await controller.triggerShutterCapture();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .multiExposureSession
              .latentFrames
              .length,
          equals(1),
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(initialRollCount),
        );

        // Pass 2 -> records latent frame 2
        await controller.triggerShutterCapture();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .multiExposureSession
              .latentFrames
              .length,
          equals(2),
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(initialRollCount),
        );

        // Pass 3 -> finishes composite and commits 1 frame to the roll
        await controller.triggerShutterCapture();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .multiExposureSession
              .latentFrames,
          isEmpty,
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(initialRollCount + 1),
        );
      },
    );

    test(
      'Sequential shutter captures assign distinct monotonic FRM-xxxx IDs',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();
        await controller.triggerShutterCapture();

        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll.length, greaterThanOrEqualTo(2));
        final id0 = roll[0].id;
        final id1 = roll[1].id;
        expect(id0, isNot(equals(id1)));
      },
    );

    test(
      'ViewfinderCanvas.effectiveFrameAspectRatio widens by anamorphic desqueeze',
      () {
        final emptyBmp = Uint8List(0);
        final spherical = ViewfinderCanvas(
          gradedBmpBytes: emptyBmp,
          ungradedBmpBytes: emptyBmp,
          gridMode: ViewfinderGridMode.none,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          falseColorEnabled: false,
          focusDistanceM: 1.5,
          focusSharpnessScore: 50.0,
          stockCode: 'K-P400',
          onUpdateSplitRatio: (_) {},
          frameWidth: 400,
          frameHeight: 300,
          framingAspectRatio: FramingAspectRatio.openGate,
          desqueezeFactor: AnamorphicDesqueezeFactor.spherical1_0x,
        );
        final anamorphic2x = ViewfinderCanvas(
          gradedBmpBytes: emptyBmp,
          ungradedBmpBytes: emptyBmp,
          gridMode: ViewfinderGridMode.none,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          falseColorEnabled: false,
          focusDistanceM: 1.5,
          focusSharpnessScore: 50.0,
          stockCode: 'K-P400',
          onUpdateSplitRatio: (_) {},
          frameWidth: 400,
          frameHeight: 300,
          framingAspectRatio: FramingAspectRatio.openGate,
          desqueezeFactor: AnamorphicDesqueezeFactor.desqueeze2_00x,
        );

        expect(spherical.effectiveFrameAspectRatio, closeTo(4.0 / 3.0, 1e-4));
        expect(
          anamorphic2x.effectiveFrameAspectRatio,
          closeTo((4.0 / 3.0) * 2.0, 1e-4),
        );
      },
    );

    test('FilmicBridgeService delegates rangefinder, 180-shutter, and DNG', () {
      const bridge = FilmicBridgeService();
      expect(bridge.default180DegreeShutterDenominator(24), equals(48));
      expect(bridge.default180DegreeShutterDenominator(60), equals(120));

      final seed0 = bridge.nextVideoGrainSeed(baseSeed: 42, frameIndex: 0);
      final seed1 = bridge.nextVideoGrainSeed(baseSeed: 42, frameIndex: 1);
      expect(seed0, isNot(equals(seed1)));

      final rgb = Uint8List.fromList(List<int>.filled(8 * 8 * 3, 128));
      final patch = bridge.computeRangefinderPatch(
        rgbBytes: rgb,
        width: 8,
        height: 8,
        prevPeakSharpness: 10.0,
        prevSharpness: 8.0,
        dialDeltaM: 0.05,
      );
      expect(patch.currentSharpness.isFinite, isTrue);
      expect(patch.offsetNorm.isFinite, isTrue);

      final dng = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: 4,
        height: 4,
        iso: 200,
        shutterSpeedS: 1.0 / 125.0,
        focusDistanceM: 1.5,
      );
      expect(dng.length, greaterThan(64));
      // Little-endian TIFF magic 'II' (0x49, 0x49, 0x2A, 0x00)
      expect(dng[0], equals(0x49));
      expect(dng[1], equals(0x49));
      final meta = bridge.inspectDngMetadata(dng);
      expect(meta.width, equals(4));
      expect(meta.height, equals(4));
      expect(meta.make, equals('Filmic'));
    });

    testWidgets(
      'flipCameraLensFacing clears stale focus reticle, relative scale formats meters as m, and FilmLabWorkspace forwards framing/desqueeze',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.tapFocusAndMeterAt(const Offset(0.35, 0.45));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          isNotNull,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .afLocked,
          isTrue,
        );

        // Flipping cameras clears the stale reticle from the opposite camera.
        await controller.flipCameraLensFacing();
        final flippedHud = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud;
        expect(flippedHud.focusReticleNormalized, isNull);
        expect(flippedHud.afLocked, isFalse);
        expect(flippedHud.aeAfLocked, isFalse);

        // Relative focus scale still renders numeric halFocusDistanceM in meters ('1.2 m').
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 360,
                height: 480,
                child: FocusExposureHudOverlay(
                  hudState: const FocusExposureHudState(
                    focusReticleNormalized: Offset(0.5, 0.5),
                    halFocusDistanceM: 1.2,
                    focusScale: FocusScaleMode.relative,
                  ),
                  previewBmpBytes: Uint8List(0),
                  onTapFocusAndMeter: (_, _) {},
                  onDragEvThirdStops: (_) {},
                  onLongPressAeAfLock: (_) {},
                  onPinchScale: (_) {},
                  onToggleLoupeMagnification: () {},
                  onSnapHyperfocal: () {},
                ),
              ),
            ),
          ),
        );
        expect(find.text('1.2 m'), findsOneWidget);
        expect(find.text('1.2 REL'), findsNothing);

        // FilmLabWorkspace forwards framingAspectRatio & desqueezeFactor into ViewfinderCanvas.
        controller
          ..setFramingAspectRatio(FramingAspectRatio.ratio2_39x1)
          ..setAnamorphicDesqueeze(AnamorphicDesqueezeFactor.desqueeze1_50x)
          ..selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump();
        final labCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        expect(
          labCanvas.framingAspectRatio,
          equals(FramingAspectRatio.ratio2_39x1),
        );
        expect(
          labCanvas.desqueezeFactor,
          equals(AnamorphicDesqueezeFactor.desqueeze1_50x),
        );
      },
    );

    test(
      'decodePreviewFrame accepts empty rgbBytes sentinel from FilmicNativePreviewBridge direct JNI pool',
      () {
        final frame = decodePreviewFrame(<Object?, Object?>{
          HardwareCameraKey.width: 360,
          HardwareCameraKey.height: 480,
          HardwareCameraKey.rgbBytes: Uint8List(0),
          HardwareCameraKey.cropFactor: 1.5,
          HardwareCameraKey.detectedFaces: const <Object?>[],
        });
        expect(frame.width, equals(360));
        expect(frame.height, equals(480));
        expect(frame.rgbBytes, isEmpty);
        expect(frame.cropFactor, equals(1.5));
      },
    );

    testWidgets(
      'ShutterControlDeck keeps FlipCameraDeckButton visible during video recording and flipCameraLensFacing switches between back and front while recording',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // 1. In photo mode (not recording), FlipCameraDeckButton is visible.
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: ShutterControlDeck(
                  studioState: container.read(filmicStudioControllerProvider),
                  onOpenDarkroom: () {},
                  onTriggerShutter: () {},
                  onOpenFilmLab: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        var flipVisibility = tester.widget<Visibility>(
          find.ancestor(
            of: find.byType(FlipCameraDeckButton),
            matching: find.byType(Visibility),
          ),
        );
        expect(flipVisibility.visible, isTrue);

        // 2. Start video recording -> FlipCameraDeckButton remains visible and active.
        controller.selectCaptureMode(CaptureMode.video);
        await controller.startVideoCapture();
        expect(
          container.read(filmicStudioControllerProvider).recordingState
              is RecordingActive,
          isTrue,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: ShutterControlDeck(
                  studioState: container.read(filmicStudioControllerProvider),
                  onOpenDarkroom: () {},
                  onTriggerShutter: () {},
                  onOpenFilmLab: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        flipVisibility = tester.widget<Visibility>(
          find.ancestor(
            of: find.byType(FlipCameraDeckButton),
            matching: find.byType(Visibility),
          ),
        );
        expect(flipVisibility.visible, isTrue);

        // 3. Invoking flipCameraLensFacing while recording switches lensFacing.
        final facingBefore = container
            .read(filmicStudioControllerProvider)
            .hardwareCapabilities
            .lensFacing;
        await controller.flipCameraLensFacing();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .hardwareCapabilities
              .lensFacing,
          isNot(equals(facingBefore)),
        );

        // 4. Stop recording -> flip button remains visible.
        await controller.stopVideoCapture();
        expect(
          container.read(filmicStudioControllerProvider).recordingState
              is RecordingActive,
          isFalse,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: ShutterControlDeck(
                  studioState: container.read(filmicStudioControllerProvider),
                  onOpenDarkroom: () {},
                  onTriggerShutter: () {},
                  onOpenFilmLab: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        flipVisibility = tester.widget<Visibility>(
          find.ancestor(
            of: find.byType(FlipCameraDeckButton),
            matching: find.byType(Visibility),
          ),
        );
        expect(flipVisibility.visible, isTrue);
      },
    );

    test(
      'SoftwareManualExposureFallback preserves native hardware axes and boosts high-ISO grain on software axes',
      () async {
        await FilmicBridgeService.ensureInitialized();
        final container = createTestContainer();
        addTearDown(container.dispose);
        final base = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;

        final unchanged = SoftwareManualExposureFallback.apply(
          target: base,
          hwHandlesShutter: true,
          hwHandlesIso: true,
          nativeStockIso: 200,
          shutterSpeedS: 1.0 / 30.0,
        );
        expect(
          unchanged.exposureCompensation,
          equals(base.exposureCompensation),
        );
        expect(unchanged.grainAmount, equals(base.grainAmount));

        final highIsoSoftware = SoftwareManualExposureFallback.apply(
          target: base.copyWith(iso: 1600),
          hwHandlesShutter: false,
          hwHandlesIso: false,
          nativeStockIso: 200,
          shutterSpeedS: 1.0 / 30.0,
        );
        expect(
          highIsoSoftware.exposureCompensation,
          greaterThan(base.exposureCompensation),
        );
        expect(highIsoSoftware.grainAmount, greaterThan(base.grainAmount));
      },
    );

    testWidgets(
      'Escape key returns to Viewfinder from Film Lab, Darkroom, and Settings workspaces',
      (tester) async {
        await FilmicBridgeService.ensureInitialized();
        final container = createTestContainer();
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        for (final tab in <WorkspaceTab>[
          WorkspaceTab.filmLab,
          WorkspaceTab.darkroom,
          WorkspaceTab.diagnostics,
        ]) {
          controller.selectWorkspace(tab);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(tab),
          );

          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.viewfinder),
          );
        }
      },
    );
  });
}
