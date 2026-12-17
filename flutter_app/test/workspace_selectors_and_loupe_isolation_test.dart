import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _loupeDragSamples = 10;
const double _loupeStartX = 0.25;
const double _loupeStepX = 0.04;
const double _loupeStartY = 0.35;
const double _loupeStepY = 0.02;
const Duration _pumpFrame = Duration(milliseconds: 20);
const Size _phoneViewport = Size(412.0, 892.0);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Gate P+ Riverpod workspace selectors', () {
    test(
      'selectViewfinderControlsSlice invalidates on modifiersBypassed & activeEditDocument while ignoring 60 FPS trackedSubject & AF focusDistanceM noise',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        final initial = container.read(filmicStudioControllerProvider);
        expect(ctrl.applyInlineModifierSpec('mist:0.35'), isTrue);
        final withModifier = container.read(filmicStudioControllerProvider);
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
            initial,
          ),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
                withModifier,
              ),
            ),
          ),
        );

        ctrl.toggleBypassAllModifiers();
        final bypassed = container.read(filmicStudioControllerProvider);
        expect(bypassed.modifiersBypassed, isTrue);
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
            withModifier,
          ),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
                bypassed,
              ),
            ),
          ),
        );

        // High-frequency AF subject tracking box updates and continuous AF
        // lens micro-hunting must not invalidate the Viewfinder chrome shell.
        final trackingA = bypassed.copyWith(
          isAutoFocus: true,
          focusDistanceM: 2.01,
          focusExposureHud: bypassed.focusExposureHud.copyWith(
            trackedSubject: const AfTrackingUpdate(
              mode: AfTrackingMode.facePriority,
              subjectKind: TrackedSubjectKind.face,
              trackingLocked: true,
              centerXNorm: 0.42,
              centerYNorm: 0.48,
              widthNorm: 0.12,
              heightNorm: 0.16,
              confidence: 0.92,
              estimatedDistanceM: 2.01,
            ),
          ),
        );
        final trackingB = bypassed.copyWith(
          isAutoFocus: true,
          focusDistanceM: 2.08,
          focusExposureHud: bypassed.focusExposureHud.copyWith(
            trackedSubject: const AfTrackingUpdate(
              mode: AfTrackingMode.facePriority,
              subjectKind: TrackedSubjectKind.face,
              trackingLocked: true,
              centerXNorm: 0.54,
              centerYNorm: 0.51,
              widthNorm: 0.12,
              heightNorm: 0.16,
              confidence: 0.95,
              estimatedDistanceM: 2.08,
            ),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
            trackingA,
          ),
          equals(
            FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
              trackingB,
            ),
          ),
        );
        // Live preview canvas slice MUST still receive trackedSubject updates.
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(trackingA),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(trackingB),
            ),
          ),
        );

        // Manual focus distance changes MUST still update the controls shell.
        final manualA = bypassed.copyWith(
          isAutoFocus: false,
          focusDistanceM: 1.0,
        );
        final manualB = bypassed.copyWith(
          isAutoFocus: false,
          focusDistanceM: 4.0,
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
            manualA,
          ),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderControlsSlice(
                manualB,
              ),
            ),
          ),
        );
      },
    );

    test(
      'selectFilmLabControlsSlice tracks filmRollSession and selectFilmLabSlice gates focusDistanceM & shutterSpeedS when grading a selected photo',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final base = container.read(filmicStudioControllerProvider);

        final loadedRoll = base.copyWith(
          filmRollSession: const FilmRollSession(
            rollNumber: 1,
            capacity: FilmRollCapacity.exp24,
            lockedStockId: FilmStockId.chrome64,
            lockedStockName: 'Chrome 64',
            exposuresTaken: 0,
            phase: FilmRollPhase.active,
            character: FilmRollCharacterConfig(),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabControlsSlice(
                loadedRoll,
              ),
            ),
          ),
        );

        final photoEditA = base.copyWith(
          filmLabGradesSelectedPhoto: true,
          focusDistanceM: 1.2,
          shutterSpeedS: 1.0 / 60.0,
        );
        final photoEditB = photoEditA.copyWith(
          focusDistanceM: 3.4,
          shutterSpeedS: 1.0 / 500.0,
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(photoEditA),
          equals(
            FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(photoEditB),
          ),
        );

        final liveLabA = base.copyWith(
          filmLabGradesSelectedPhoto: false,
          focusDistanceM: 1.2,
          shutterSpeedS: 1.0 / 60.0,
        );
        final liveLabB = liveLabA.copyWith(
          focusDistanceM: 3.4,
          shutterSpeedS: 1.0 / 500.0,
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(liveLabA),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(liveLabB),
            ),
          ),
        );
      },
    );
  });

  group('60-120 Hz 1:1 Loupe drag rebuild isolation', () {
    testWidgets(
      'dragging Darkroom 1:1 loupe emits 0 DarkroomWorkspace and 0 DarkroomInteractivePhotoArea rebuilds',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        ctrl.selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: DarkroomWorkspace()),
            ),
          ),
        );
        await tester.pump(_pumpFrame);

        ctrl.setDarkroomOneToOneLoupe(
          active: true,
          normalizedPosition: const Offset(_loupeStartX, _loupeStartY),
        );
        await tester.pump(_pumpFrame);
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 40)),
        );
        await tester.pump(_pumpFrame);
        expect(find.byType(DarkroomOneToOneLoupeOverlay), findsOneWidget);

        var workspaceRebuilds = 0;
        var photoAreaRebuilds = 0;
        var loupeOverlayRebuilds = 0;
        final prevHook = debugOnRebuildDirtyWidget;
        debugOnRebuildDirtyWidget = (Element element, bool builtOnce) {
          final w = element.widget;
          if (w is DarkroomWorkspace) {
            workspaceRebuilds += 1;
          } else if (w is DarkroomInteractivePhotoArea) {
            photoAreaRebuilds += 1;
          } else if (w is DarkroomOneToOneLoupeOverlay) {
            loupeOverlayRebuilds += 1;
          }
          prevHook?.call(element, builtOnce);
        };
        addTearDown(() => debugOnRebuildDirtyWidget = prevHook);

        for (var i = 1; i <= _loupeDragSamples; i++) {
          ctrl.setDarkroomOneToOneLoupe(
            active: true,
            normalizedPosition: Offset(
              _loupeStartX + i * _loupeStepX,
              _loupeStartY + i * _loupeStepY,
            ),
          );
          await tester.pump(_pumpFrame);
        }

        expect(workspaceRebuilds, equals(0));
        expect(photoAreaRebuilds, equals(0));
        expect(
          loupeOverlayRebuilds,
          greaterThanOrEqualTo(_loupeDragSamples),
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'dragging Film Lab 1:1 loupe emits 0 FilmLabWorkspace, 0 FilmLabLivePreviewConsumer, and 0 FilmLabWorkspacePreviewStack rebuilds',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        ctrl.openSelectedPhotoInFilmLab();

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );
        await tester.pump(_pumpFrame);

        ctrl.setDarkroomOneToOneLoupe(
          active: true,
          normalizedPosition: const Offset(_loupeStartX, _loupeStartY),
        );
        await tester.pump(_pumpFrame);
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 40)),
        );
        await tester.pump(_pumpFrame);
        expect(find.byType(DarkroomOneToOneLoupeOverlay), findsOneWidget);

        var filmLabRebuilds = 0;
        var previewConsumerRebuilds = 0;
        var previewStackRebuilds = 0;
        var loupeOverlayRebuilds = 0;
        final prevHook = debugOnRebuildDirtyWidget;
        debugOnRebuildDirtyWidget = (Element element, bool builtOnce) {
          final w = element.widget;
          if (w is FilmLabWorkspace) {
            filmLabRebuilds += 1;
          } else if (w is FilmLabLivePreviewConsumer) {
            previewConsumerRebuilds += 1;
          } else if (w is FilmLabWorkspacePreviewStack) {
            previewStackRebuilds += 1;
          } else if (w is DarkroomOneToOneLoupeOverlay) {
            loupeOverlayRebuilds += 1;
          }
          prevHook?.call(element, builtOnce);
        };
        addTearDown(() => debugOnRebuildDirtyWidget = prevHook);

        for (var i = 1; i <= _loupeDragSamples; i++) {
          ctrl.setDarkroomOneToOneLoupe(
            active: true,
            normalizedPosition: Offset(
              _loupeStartX + i * _loupeStepX,
              _loupeStartY + i * _loupeStepY,
            ),
          );
          await tester.pump(_pumpFrame);
        }

        expect(filmLabRebuilds, equals(0));
        expect(previewConsumerRebuilds, equals(0));
        expect(previewStackRebuilds, equals(0));
        expect(
          loupeOverlayRebuilds,
          greaterThanOrEqualTo(_loupeDragSamples),
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}
