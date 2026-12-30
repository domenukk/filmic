import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

Future<void> _pumpSmooth(WidgetTester tester, Duration duration) async {
  const step = Duration(milliseconds: 16);
  final steps = (duration.inMilliseconds / step.inMilliseconds).ceil().clamp(
    1,
    300,
  );
  for (var i = 0; i < steps; i++) {
    await tester.pump(step);
    await tester.runAsync(() => Future<void>.delayed(step));
  }
}

Future<void> _smoothDrag(
  WidgetTester tester,
  Finder finder,
  Offset offset,
  Duration duration, {
  Duration holdBeforeUp = Duration.zero,
}) async {
  const step = Duration(milliseconds: 16);
  final steps = (duration.inMilliseconds / step.inMilliseconds).ceil().clamp(
    4,
    120,
  );
  final delta = offset / steps.toDouble();
  final gesture = await tester.startGesture(tester.getCenter(finder));
  await tester.pump(step);
  for (var i = 0; i < steps; i++) {
    await gesture.moveBy(delta, timeStamp: step * (i + 1));
    await tester.pump(step);
    await tester.runAsync(() => Future<void>.delayed(step));
  }
  if (holdBeforeUp > Duration.zero) {
    await _pumpSmooth(tester, holdBeforeUp);
  }
  await gesture.up();
}

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  testWidgets(
    'Filmic End-to-End iOS Simulator Test: Boot, Calibration Bench, Tools HUD, Shutter Capture, and Darkroom Navigation',
    (WidgetTester tester) async {
      // 1. Initialize FFI and platform storage
      await FilmicBridgeService.ensureInitialized();
      final storageLocations = await resolveStorageLocations();

      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[
            storageLocationsProvider.overrideWithValue(storageLocations),
            gpsLocationServiceProvider.overrideWithValue(
              DeterministicGpsLocationService(),
            ),
          ],
          child: const FilmicCameraApp(),
        ),
      );
      await _pumpSmooth(tester, const Duration(milliseconds: 600));

      // 2. Verify initial app frame mounted
      expect(find.byType(FilmicCameraApp), findsOneWidget);

      // 3. Open the camera tools sheet, then switch to the Calibration Bench
      // (the camera source lives in Camera Settings on a live device).
      final toolsButton = find.byKey(
        const Key('toggle_viewfinder_tools_button'),
      );
      expect(toolsButton, findsOneWidget);
      await tester.tap(toolsButton);
      await _pumpSmooth(tester, const Duration(milliseconds: 320));
      expect(find.byKey(const Key('pro_tools_hud_bar')), findsOneWidget);

      await ProviderScope.containerOf(
            tester.element(find.byType(FilmicCameraApp)),
          )
          .read(filmicStudioControllerProvider.notifier)
          .selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      await _pumpSmooth(tester, const Duration(milliseconds: 400));

      // Wait for synthetic sensor simulator frame to produce
      for (var i = 0; i < 25; i++) {
        await _pumpSmooth(tester, const Duration(milliseconds: 120));
        if (find.byType(ViewfinderCanvas).evaluate().isNotEmpty) {
          break;
        }
      }

      // 4. Verify ViewfinderCanvas is active and rendering synthetic frames
      expect(find.byType(ViewfinderCanvas), findsOneWidget);
      await _pumpSmooth(tester, const Duration(milliseconds: 400));

      // 5. Toggle Histogram scope in assist row
      final histogramToggle = find.byKey(const Key('assist_toggle_histogram'));
      if (histogramToggle.evaluate().isNotEmpty) {
        await tester.ensureVisible(histogramToggle);
        await _pumpSmooth(tester, const Duration(milliseconds: 120));
        await tester.tap(histogramToggle);
        await _pumpSmooth(tester, const Duration(milliseconds: 280));
      }

      // Close tools bar so viewfinder is clean for orientation, lens, and shutter animations
      await tester.tap(toolsButton);
      await _pumpSmooth(tester, const Duration(milliseconds: 300));

      final element = tester.element(find.byType(FilmicCameraApp));
      final container = ProviderScope.containerOf(element);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      // 5b. Exercise Orientation Counter-Rotation (Portrait 0° -> Landscape 90° -> Portrait 0°)
      controller.updateGravity(
        const GravityVector(
          x: 1.0,
          y: 0.0,
          z: 0.0,
          source: GravitySource.gravity,
        ),
      );
      await _pumpSmooth(tester, const Duration(milliseconds: 360));
      expect(
        container.read(filmicStudioControllerProvider).captureOrientation,
        CaptureOrientation.deg90,
      );
      controller.updateGravity(
        const GravityVector(
          x: 0.0,
          y: -1.0,
          z: 0.0,
          source: GravitySource.gravity,
        ),
      );
      await _pumpSmooth(tester, const Duration(milliseconds: 360));
      expect(
        container.read(filmicStudioControllerProvider).captureOrientation,
        CaptureOrientation.deg0,
      );

      // 5c. Exercise Optical Focal Stop Switching (35mm -> 50mm -> 35mm)
      final pill50 = find.byKey(const Key('lens_pill_50'));
      final pill35 = find.byKey(const Key('lens_pill_35'));
      if (pill50.evaluate().isNotEmpty && pill35.evaluate().isNotEmpty) {
        await tester.tap(pill50);
        await _pumpSmooth(tester, const Duration(milliseconds: 320));
        await tester.tap(pill35);
        await _pumpSmooth(tester, const Duration(milliseconds: 320));
      }

      // 6. Trigger Photo #1 Shutter Capture (watch optical gate blink + flying frame into roll thumbnail)
      final shutterButton = find.byKey(const Key('shutter_release_button'));
      expect(shutterButton, findsOneWidget);
      await tester.tap(shutterButton);
      await _pumpSmooth(tester, const Duration(milliseconds: 850));

      // 7. Trigger Photo #2 Shutter Capture so the roll has multiple frames to swipe through
      await tester.tap(shutterButton);
      await _pumpSmooth(tester, const Duration(milliseconds: 850));

      // 8. Navigate to Darkroom / Film Roll (watch workspace entrance animation)
      final darkroomNav = find.byKey(const Key('workspace_nav_darkroom'));
      expect(darkroomNav, findsOneWidget);
      await tester.tap(darkroomNav);
      await _pumpSmooth(tester, const Duration(milliseconds: 550));

      // 9. Verify Darkroom Workspace is mounted
      expect(find.byType(DarkroomWorkspace), findsOneWidget);

      // 10. Exercise Darkroom gallery animations:
      // 10a. Overscroll right at first frame (rubber-band + brass crescent glow + FIRST FRAME pill)
      final viewerFinder = find.byType(DarkroomInteractiveViewer);
      if (viewerFinder.evaluate().isNotEmpty) {
        await _smoothDrag(
          tester,
          viewerFinder,
          const Offset(180.0, 0.0),
          const Duration(milliseconds: 240),
          holdBeforeUp: const Duration(milliseconds: 240),
        );
        await _pumpSmooth(tester, const Duration(milliseconds: 380));

        // 10b. Swipe left to navigate to next photo (FRM-0001) + auto-center contact sheet
        await _smoothDrag(
          tester,
          viewerFinder,
          const Offset(-240.0, 0.0),
          const Duration(milliseconds: 200),
        );
        await _pumpSmooth(tester, const Duration(milliseconds: 480));

        // 10c. Overscroll left at end of roll (rubber-band + brass crescent glow + END OF ROLL pill)
        await _smoothDrag(
          tester,
          viewerFinder,
          const Offset(-180.0, 0.0),
          const Duration(milliseconds: 240),
          holdBeforeUp: const Duration(milliseconds: 240),
        );
        await _pumpSmooth(tester, const Duration(milliseconds: 380));

        // 10d. Tap first thumbnail on Contact Sheet to slide back to FRM-0002
        final firstThumb = find.byKey(const Key('contact_strip_item_FRM-0002'));
        if (firstThumb.evaluate().isNotEmpty) {
          await tester.tap(firstThumb);
          await _pumpSmooth(tester, const Duration(milliseconds: 420));
        }

        // 10e. Double-tap to zoom in (2.5x), pan into border rails, then tap zoom HUD pill to reset
        final center = tester.getCenter(viewerFinder);
        await tester.tapAt(center);
        await tester.pump(const Duration(milliseconds: 40));
        await tester.tapAt(center);
        await _pumpSmooth(tester, const Duration(milliseconds: 420));

        await _smoothDrag(
          tester,
          viewerFinder,
          const Offset(200.0, 140.0),
          const Duration(milliseconds: 240),
          holdBeforeUp: const Duration(milliseconds: 220),
        );
        await _pumpSmooth(tester, const Duration(milliseconds: 320));

        final zoomPill = find.byKey(DarkroomInteractiveViewer.zoomHudPillKey);
        if (zoomPill.evaluate().isNotEmpty) {
          await tester.tap(zoomPill);
          await _pumpSmooth(tester, const Duration(milliseconds: 420));
        }
      }

      // 11. Toggle Darkroom Info / EXIF Metadata Sheet
      final infoBtn = find.byKey(const Key('darkroom_toggle_info_button'));
      if (infoBtn.evaluate().isNotEmpty) {
        await tester.tap(infoBtn);
        await _pumpSmooth(tester, const Duration(milliseconds: 320));
        await tester.tap(infoBtn);
        await _pumpSmooth(tester, const Duration(milliseconds: 280));
      }

      // 12. Open Photo in Film Lab & exercise Tone, Color, Grain tabs + A/B Split Compare
      final openInFilmLabBtn = find.byKey(
        const Key('darkroom_open_in_film_lab_button'),
      );
      if (openInFilmLabBtn.evaluate().isNotEmpty) {
        await tester.tap(openInFilmLabBtn);
        await _pumpSmooth(tester, const Duration(milliseconds: 450));
        expect(find.byType(FilmLabWorkspace), findsOneWidget);

        for (final code in <String>['CURVE', 'HSL-8', 'OPTIC']) {
          final tab = find.byKey(Key('film_lab_section_$code'));
          if (tab.evaluate().isNotEmpty) {
            await tester.tap(tab);
            await _pumpSmooth(tester, const Duration(milliseconds: 280));
          }
        }

        final splitBtn = find.byKey(const Key('film_lab_toggle_split_button'));
        if (splitBtn.evaluate().isNotEmpty) {
          await tester.tap(splitBtn);
          await _pumpSmooth(tester, const Duration(milliseconds: 320));
          await tester.tap(splitBtn);
          await _pumpSmooth(tester, const Duration(milliseconds: 260));
        }

        final doneBtn = find.byKey(const Key('film_lab_photo_done_button'));
        if (doneBtn.evaluate().isNotEmpty) {
          await tester.tap(doneBtn);
          await _pumpSmooth(tester, const Duration(milliseconds: 450));
        }
      }

      // 13. Exercise Diagnostics / Settings Workspace
      controller.selectWorkspace(WorkspaceTab.diagnostics);
      await _pumpSmooth(tester, const Duration(milliseconds: 420));
      expect(find.byType(DiagnosticsWorkspace), findsOneWidget);

      // 14. Return to Viewfinder
      controller.selectWorkspace(WorkspaceTab.viewfinder);
      await _pumpSmooth(tester, const Duration(milliseconds: 450));
      expect(find.byType(ViewfinderCanvas), findsOneWidget);
    },
  );
}
