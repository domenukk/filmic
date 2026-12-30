import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size darkroomTestPhoneWindow = Size(430, 932);
const Duration darkroomTestSettlePump = Duration(milliseconds: 50);
const Key darkroomPhotoLoupeKey = Key('darkroom_loupe_gesture_detector');
const Key darkroomFilmLabLoupeKey = Key('film_lab_loupe_gesture_detector');
const Key darkroomFilmLabViewerKey = Key('film_lab_interactive_viewer');
const Key _hudOverlayKey = Key('focus_exposure_hud_overlay');
const Key _hudGestureAreaKey = Key('focus_exposure_hud_gesture_area');

void setDarkroomTestWindow(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<ProviderContainer> createDarkroomBenchContainer(
  WidgetTester tester,
) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  return container;
}

Future<void> pumpInDarkroomTestScope(
  WidgetTester tester,
  ProviderContainer container,
  Widget child,
) async {
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(home: Scaffold(body: child)),
    ),
  );
  await tester.pump(darkroomTestSettlePump);
}

/// Performs a realistic two-finger pinch gesture on [target] by starting two
/// pointers at `center ± initialHalfSpan` and moving them over [steps] steps
/// to `center ± finalHalfSpan`.
Future<void> performTwoFingerPinch(
  WidgetTester tester,
  Finder target, {
  required double initialHalfSpan,
  required double finalHalfSpan,
  int steps = 8,
  Duration stepDuration = const Duration(milliseconds: 16),
}) async {
  final center = tester.getCenter(target);
  final p1Start = center - Offset(initialHalfSpan, 0.0);
  final p2Start = center + Offset(initialHalfSpan, 0.0);
  final g1 = await tester.startGesture(p1Start);
  final g2 = await tester.startGesture(p2Start);
  await tester.pump(stepDuration);

  final deltaPerStep = (finalHalfSpan - initialHalfSpan) / steps;
  for (var i = 0; i < steps; i++) {
    await g1.moveBy(Offset(-deltaPerStep, 0.0));
    await g2.moveBy(Offset(deltaPerStep, 0.0));
    await tester.pump(stepDuration);
  }

  await g1.up();
  await g2.up();
  await tester.pump(stepDuration);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Darkroom, Film Lab, and Viewfinder Gestures & Fluid Animations', () {
    testWidgets(
      'Swipe down on photo in Darkroom dismisses back to Viewfinder',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        expect(find.byKey(darkroomPhotoLoupeKey), findsOneWidget);

        await tester.fling(
          find.byType(InteractiveViewer),
          const Offset(0.0, 400.0),
          1000.0,
        );
        await tester.pumpAndSettle();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.activeWorkspace, equals(WorkspaceTab.viewfinder));
      },
    );

    testWidgets(
      'Swipe left and right on photo in Darkroom navigates roll sequence',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        expect(find.byKey(darkroomPhotoLoupeKey), findsOneWidget);

        final initialFrame = container
            .read(filmicStudioControllerProvider)
            .selectedCapture;
        expect(initialFrame, isNotNull);

        // Fling left (dx < 0) navigates to next roll item (older photo FRM-0001)
        await tester.fling(
          find.byType(InteractiveViewer),
          const Offset(-400.0, 0.0),
          1000.0,
        );
        await tester.pumpAndSettle();

        final nextFrame = container
            .read(filmicStudioControllerProvider)
            .selectedCapture;
        expect(nextFrame?.id, isNot(equals(initialFrame?.id)));

        // Fling right (dx > 0) navigates to previous roll item (newer photo FRM-0002)
        await tester.fling(
          find.byType(InteractiveViewer),
          const Offset(400.0, 0.0),
          1000.0,
        );
        await tester.pumpAndSettle();

        final backFrame = container
            .read(filmicStudioControllerProvider)
            .selectedCapture;
        expect(backFrame?.id, equals(initialFrame?.id));
      },
    );

    testWidgets(
      'Double tap on photo in Darkroom animates zoom fluidly between 1x and 2.5x across intermediate frames',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        expect(find.byKey(darkroomPhotoLoupeKey), findsOneWidget);

        final viewerFinder = find.byType(InteractiveViewer);
        expect(viewerFinder, findsOneWidget);

        double currentScale() => tester
            .widget<InteractiveViewer>(viewerFinder)
            .transformationController!
            .value
            .getMaxScaleOnAxis();

        expect(
          currentScale(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.01),
        );

        // Double tap to zoom in and sample intermediate frames (40ms, 100ms, 220ms)
        await tester.tap(find.byKey(darkroomPhotoLoupeKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(darkroomPhotoLoupeKey));
        await tester.pump();

        await tester.pump(const Duration(milliseconds: 40));
        final scaleAt40ms = currentScale();
        expect(scaleAt40ms, greaterThan(1.05));
        expect(
          scaleAt40ms,
          lessThan(LayoutConstants.doubleTapZoomFactor - 0.1),
        );

        await tester.pump(const Duration(milliseconds: 60));
        final scaleAt100ms = currentScale();
        expect(scaleAt100ms, greaterThan(scaleAt40ms));
        expect(scaleAt100ms, lessThan(LayoutConstants.doubleTapZoomFactor));

        await tester.pumpAndSettle();
        expect(
          currentScale(),
          closeTo(LayoutConstants.doubleTapZoomFactor, 0.05),
        );

        // Second double tap animates smoothly back to 1.0x
        await tester.tap(find.byKey(darkroomPhotoLoupeKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(darkroomPhotoLoupeKey));
        await tester.pump();

        await tester.pump(const Duration(milliseconds: 60));
        final zoomOutMidScale = currentScale();
        expect(
          zoomOutMidScale,
          lessThan(LayoutConstants.doubleTapZoomFactor - 0.1),
        );
        expect(zoomOutMidScale, greaterThan(1.05));

        await tester.pumpAndSettle();
        expect(
          currentScale(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.01),
        );
      },
    );

    testWidgets(
      'Two-finger pinch-to-zoom and single-finger pan while zoomed work in Darkroom without triggering roll swipe or dismiss',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        final viewerFinder = find.byType(InteractiveViewer);
        final initialCaptureId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture
            ?.id;

        // Two-finger pinch out (zoom in from 40px span to 120px span -> > 2.0x scale)
        await performTwoFingerPinch(
          tester,
          viewerFinder,
          initialHalfSpan: 24.0,
          finalHalfSpan: 84.0,
        );

        final zoomedMatrix = tester
            .widget<InteractiveViewer>(viewerFinder)
            .transformationController!
            .value
            .clone();
        final zoomedScale = zoomedMatrix.getMaxScaleOnAxis();
        expect(zoomedScale, greaterThan(1.8));
        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );

        // Pan horizontally and vertically with 1 finger while zoomed in:
        // must translate the zoomed photo and NOT switch roll item or dismiss Darkroom.
        await tester.drag(viewerFinder, const Offset(-90.0, 90.0));
        await tester.pumpAndSettle();

        final pannedMatrix = tester
            .widget<InteractiveViewer>(viewerFinder)
            .transformationController!
            .value;
        expect(
          pannedMatrix.getTranslation().x,
          isNot(closeTo(zoomedMatrix.getTranslation().x, 1.0)),
        );
        final stateAfterPan = container.read(filmicStudioControllerProvider);
        expect(stateAfterPan.activeWorkspace, equals(WorkspaceTab.darkroom));
        expect(stateAfterPan.selectedCapture?.id, equals(initialCaptureId));

        // Pinch back in to return to 1.0x
        await performTwoFingerPinch(
          tester,
          viewerFinder,
          initialHalfSpan: 90.0,
          finalHalfSpan: 24.0,
        );
        await tester.pumpAndSettle();

        final resetScale = tester
            .widget<InteractiveViewer>(viewerFinder)
            .transformationController!
            .value
            .getMaxScaleOnAxis();
        expect(resetScale, closeTo(LayoutConstants.unscaledCropFactor, 0.15));
      },
    );

    testWidgets(
      'Darkroom A/B split compare supports 1-finger curtain drag and 2-finger pinch-to-zoom without arena conflict',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..toggleSplitCompare();

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        final viewerFinder = find.byType(InteractiveViewer);
        expect(
          container.read(filmicStudioControllerProvider).splitCompareEnabled,
          isTrue,
        );
        final initialRatio = container
            .read(filmicStudioControllerProvider)
            .splitCompareRatio;

        // 1-finger horizontal drag scrubs the A/B split curtain
        await tester.drag(viewerFinder, const Offset(100.0, 0.0));
        await tester.pumpAndSettle();
        final updatedRatio = container
            .read(filmicStudioControllerProvider)
            .splitCompareRatio;
        expect(updatedRatio, greaterThan(initialRatio + 0.10));

        // 2-finger pinch-to-zoom still works smoothly while A/B split compare is enabled
        await performTwoFingerPinch(
          tester,
          viewerFinder,
          initialHalfSpan: 24.0,
          finalHalfSpan: 84.0,
        );
        final zoomedScale = tester
            .widget<InteractiveViewer>(viewerFinder)
            .transformationController!
            .value
            .getMaxScaleOnAxis();
        expect(zoomedScale, greaterThan(1.8));
      },
    );

    testWidgets(
      'FilmLabWorkspace viewer supports two-finger pinch-to-zoom, animated double-tap zoom, A/B split drag, and 1:1 loupe',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.openSelectedPhotoInFilmLab();

        await pumpInDarkroomTestScope(
          tester,
          container,
          const FilmLabWorkspace(),
        );
        expect(find.byKey(darkroomFilmLabLoupeKey), findsOneWidget);
        expect(find.byKey(darkroomFilmLabViewerKey), findsOneWidget);

        double currentFilmLabScale() => tester
            .widget<InteractiveViewer>(find.byKey(darkroomFilmLabViewerKey))
            .transformationController!
            .value
            .getMaxScaleOnAxis();

        expect(
          currentFilmLabScale(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.01),
        );

        // 1. Animated double-tap zoom in Film Lab viewer
        await tester.tap(find.byKey(darkroomFilmLabLoupeKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(darkroomFilmLabLoupeKey));
        await tester.pump();

        await tester.pump(const Duration(milliseconds: 50));
        final midZoomScale = currentFilmLabScale();
        expect(midZoomScale, greaterThan(1.05));
        expect(midZoomScale, lessThan(LayoutConstants.doubleTapZoomFactor));

        await tester.pumpAndSettle();
        expect(
          currentFilmLabScale(),
          closeTo(LayoutConstants.doubleTapZoomFactor, 0.05),
        );

        // Double-tap again to smoothly reset to 1.0x
        await tester.tap(find.byKey(darkroomFilmLabLoupeKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(darkroomFilmLabLoupeKey));
        await tester.pumpAndSettle();
        expect(
          currentFilmLabScale(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.01),
        );

        // 2. Two-finger pinch-to-zoom in Film Lab viewer
        await performTwoFingerPinch(
          tester,
          find.byKey(darkroomFilmLabViewerKey),
          initialHalfSpan: 24.0,
          finalHalfSpan: 84.0,
        );
        expect(currentFilmLabScale(), greaterThan(1.8));

        // Double-tap to reset to 1.0x
        await tester.tap(find.byKey(darkroomFilmLabLoupeKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(darkroomFilmLabLoupeKey));
        await tester.pumpAndSettle();
        expect(
          currentFilmLabScale(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.01),
        );

        // 3. Long-press 1:1 pixel loupe in Film Lab viewer
        final holdGesture = await tester.startGesture(
          tester.getCenter(find.byKey(darkroomFilmLabLoupeKey)),
        );
        await tester.pump(const Duration(milliseconds: 600));
        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsOneWidget,
        );
        await holdGesture.up();
        await tester.pump();
        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );
      },
    );

    testWidgets(
      'Viewfinder double-tap zooms between home and next optical detents and two-finger pinch steps lenses',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final homeStop = container
            .read(filmicStudioControllerProvider)
            .defaultFocalStop!;
        final nextStop = container
            .read(filmicStudioControllerProvider)
            .focalStops[1];
        controller.selectFocalStop(homeStop);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const ViewfinderWorkspace(),
        );
        expect(find.byKey(_hudGestureAreaKey), findsOneWidget);
        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(homeStop),
        );

        // 1. Double-tap directly on live ViewfinderWorkspace toggles home -> next
        await tester.tap(find.byKey(_hudGestureAreaKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(_hudGestureAreaKey));
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(nextStop),
        );

        // Second double-tap toggles next -> home
        await tester.tap(find.byKey(_hudGestureAreaKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(_hudGestureAreaKey));
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(homeStop),
        );

        // 2. Two-finger pinch-out on live ViewfinderWorkspace steps lens preset longer
        await performTwoFingerPinch(
          tester,
          find.byKey(_hudGestureAreaKey),
          initialHalfSpan: 24.0,
          finalHalfSpan: 64.0,
        );
        await tester.pumpAndSettle();
        final zoomedOutFromPinch = container
            .read(filmicStudioControllerProvider)
            .effectiveLensFocalMm;
        expect(zoomedOutFromPinch, greaterThan(homeStop.framedFocalMm));

        // Two-finger pinch-in steps lens preset wider
        await performTwoFingerPinch(
          tester,
          find.byKey(_hudGestureAreaKey),
          initialHalfSpan: 84.0,
          finalHalfSpan: 24.0,
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          lessThan(zoomedOutFromPinch),
        );

        // 3. Even when A/B split compare is enabled on ViewfinderWorkspace,
        // 1-finger horizontal drag scrubs the curtain AND 2-finger pinch zooms lenses
        controller.toggleSplitCompare();
        await tester.pump();
        final initialSplit = container
            .read(filmicStudioControllerProvider)
            .splitCompareRatio;
        await tester.drag(
          find.byKey(_hudGestureAreaKey),
          const Offset(80.0, 0.0),
        );
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).splitCompareRatio,
          greaterThan(initialSplit + 0.08),
        );

        await performTwoFingerPinch(
          tester,
          find.byKey(_hudGestureAreaKey),
          initialHalfSpan: 24.0,
          finalHalfSpan: 64.0,
        );
        await tester.pumpAndSettle();
        await tester.pump(
          const Duration(
            milliseconds: LayoutConstants.lensCropTransitionDurationMs,
          ),
        );
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          greaterThan(homeStop.framedFocalMm),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .afLocked,
          isTrue,
        );
      },
    );

    testWidgets(
      'FocusExposureHudOverlay standalone double-tap zooms between home and next stop',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final homeStop = container
            .read(filmicStudioControllerProvider)
            .defaultFocalStop!;
        final nextStop = container
            .read(filmicStudioControllerProvider)
            .focalStops[1];
        controller.selectFocalStop(homeStop);
        final hudState = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud;

        await pumpInDarkroomTestScope(
          tester,
          container,
          FocusExposureHudOverlay(
            key: _hudOverlayKey,
            hudState: hudState,
            previewBmpBytes: Uint8List(0),
            onTapFocusAndMeter: (_, _) {},
            onDragEvThirdStops: (_) {},
            onLongPressAeAfLock: (_) {},
            onPinchScale: (_) {},
            onToggleLoupeMagnification: () {},
            onSnapHyperfocal: () {},
            onDoubleTapZoom: () => controller.toggleDoubleTapZoom(),
          ),
        );

        await tester.tap(find.byKey(_hudOverlayKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(_hudOverlayKey));
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(nextStop),
        );

        await tester.tap(find.byKey(_hudOverlayKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(_hudOverlayKey));
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(homeStop),
        );
      },
    );
  });
}
