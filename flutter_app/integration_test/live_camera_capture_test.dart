// On-device check of the shared capture pipeline on real camera hardware (iOS, Android, macOS):
//   flutter test integration_test/live_camera_capture_test.dart -d <device-id>
//
// It needs a physical camera, so it is not part of the host `flutter test` suite. It verifies
// that a flip to the front camera opens at the native field of view, that flipping back
// restores the rear framing, and that developed RAW frames match the viewfinder brightness
// (Rust preview exposure match). Results are printed as `LIVE_CAPTURE` lines.

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'device_harness.dart';

/// Largest accepted |developed − viewfinder| mean luma (IRE) after the preview match. The
/// develop path differs from the ISP (local tone mapping, crop), so this is a sanity bound.
const double _maxLumaMismatchIre = 8.0;

Future<void> _pumpFor(WidgetTester tester, Duration duration) =>
    pumpFor(tester, duration);

Future<void> _waitFor(
  WidgetTester tester,
  bool Function() condition, {
  required String what,
  Duration timeout = const Duration(seconds: 30),
}) async {
  final deadline = DateTime.now().add(timeout);
  while (!condition()) {
    if (DateTime.now().isAfter(deadline)) {
      fail('Timed out after ${timeout.inSeconds}s waiting for $what');
    }
    await _pumpFor(tester, const Duration(milliseconds: 200));
  }
}

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  testWidgets(
    'live camera: native front FOV, rear restore, preview-matched RAW exposure',
    (tester) async {
      await FilmicBridgeService.ensureInitialized();
      final sandbox = DeviceSandbox.create();
      addTearDown(() async {
        await tester.pumpWidget(const SizedBox.shrink());
        await tester.pump();
        sandbox.dispose();
      });
      await tester.pumpWidget(
        ProviderScope(
          overrides: sandbox.providerOverrides,
          child: const FilmicCameraApp(),
        ),
      );
      final container = ProviderScope.containerOf(
        tester.element(find.byType(FilmicCameraApp)),
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      FilmicStudioState state() =>
          container.read(filmicStudioControllerProvider);

      await _waitFor(
        tester,
        () =>
            state().liveFrame != null &&
            state().hardwareCapabilities.hasCameraHardware,
        what: 'the first live camera frame',
      );

      Future<void> captureAndCompare(String label) async {
        // Let auto exposure settle on the current camera before snapshotting the viewfinder.
        await _pumpFor(tester, const Duration(seconds: 2));
        final previewLuma = state().liveFrame!.scopes.meanLumaIre;
        final rollBefore = state().capturedRoll.length;
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await _waitFor(
          tester,
          () =>
              state().capturedRoll.length > rollBefore &&
              !state().capturedRoll.first.isDeveloping,
          what: '$label development',
          timeout: const Duration(seconds: 60),
        );
        final record = state().capturedRoll.first;
        final developedLuma = record.developed.scopes.meanLumaIre;
        final matchEv =
            record.recipeSnapshot.exposureCompensation -
            state().activeRecipe.exposureCompensation;
        debugPrint(
          'LIVE_CAPTURE $label tier=${record.captureTier} lens=${record.lensLabel} '
          'preview=${previewLuma.toStringAsFixed(1)}IRE '
          'developed=${developedLuma.toStringAsFixed(1)}IRE '
          'matchEv=${matchEv.toStringAsFixed(2)} '
          'backend=${record.developed.executionBackend}',
        );
        expect(
          (developedLuma - previewLuma).abs(),
          lessThanOrEqualTo(_maxLumaMismatchIre),
          reason: '$label developed frame must match the viewfinder brightness',
        );
      }

      // Rear camera: remember the framing, capture.
      final initialStop =
          state().focalStopNearest(35.0) ?? state().defaultFocalStop!;
      await tester.runAsync(
        () => controller.selectFocalStopWithRouting(initialStop),
      );
      await _pumpFor(tester, const Duration(milliseconds: 600));
      final rearStop = state().activeFocalStop;
      final rearCrop = state().effectiveViewfinderCropFactor;
      debugPrint(
        'LIVE_CAPTURE rear lens=${rearStop?.focalLabel}mm crop=${rearCrop.toStringAsFixed(2)}',
      );
      await captureAndCompare('rear');

      // Front camera: opens on the widest slot at crop 1.0 (native field of view).
      await tester.runAsync(controller.flipCameraLensFacing);
      await _waitFor(
        tester,
        () => state().hardwareCapabilities.lensFacing == CameraLensFacing.front,
        what: 'the front camera',
      );
      await _pumpFor(tester, const Duration(seconds: 1));
      final front = state();
      debugPrint(
        'LIVE_CAPTURE front lens=${front.activeFocalStop?.focalLabel}mm '
        'native=${front.activeFocalStop?.isNativeStop} '
        'focal=${front.effectiveLensFocalMm.toStringAsFixed(1)}mm '
        'crop=${front.effectiveViewfinderCropFactor.toStringAsFixed(2)}',
      );
      expect(front.activeFocalStop?.isNativeStop, isTrue);
      expect(front.effectiveViewfinderCropFactor, closeTo(1.0, 1e-3));
      await captureAndCompare('front');

      // Back to the rear camera: the earlier framing comes back.
      await tester.runAsync(controller.flipCameraLensFacing);
      await _waitFor(
        tester,
        () => state().hardwareCapabilities.lensFacing == CameraLensFacing.back,
        what: 'the rear camera',
      );
      await _pumpFor(tester, const Duration(seconds: 1));
      expect(state().activeFocalStop, rearStop);
      expect(state().effectiveViewfinderCropFactor, closeTo(rearCrop, 1e-3));
      debugPrint(
        'LIVE_CAPTURE restored lens=${state().activeFocalStop?.focalLabel}mm',
      );
    },
  );
}
