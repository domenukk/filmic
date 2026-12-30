import 'package:filmic/main.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _dialGeometryTolerance = 0.5;
const List<ManualDialParameter> _auditedSixDials = <ManualDialParameter>[
  ManualDialParameter.shutterSpeed,
  ManualDialParameter.isoSensitivity,
  ManualDialParameter.exposureComp,
  ManualDialParameter.focusDistance,
  ManualDialParameter.whiteBalanceK,
  ManualDialParameter.whiteBalanceTint,
];

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('S5 Tap Focus+Meter Reticle, Vertical EV Drag, and Long-Press AE·AF L', () {
    testWidgets(
      'tapping viewfinder places reticle mapped via Rust mapViewPointToSensor, vertical drag steps EV in 1/3 stops within ±3 EV, and long-press engages AE·AF L badge',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = RecordingCameraService();
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        expect(
          find.byKey(const Key('focus_exposure_hud_overlay')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('viewfinder_focus_reticle')), findsNothing);

        // Tap inside the viewfinder gesture area to place focus+meter reticle.
        final gestureArea = find.byKey(
          const Key('focus_exposure_hud_gesture_area'),
        );
        await tester.tapAt(tester.getCenter(gestureArea));
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_focus_reticle')),
          findsOneWidget,
        );
        expect(cameraService.focusMeteringCalls, isNotEmpty);
        final mappedCall = cameraService.focusMeteringCalls.last;
        expect(mappedCall['normX'], closeTo(0.5, 0.05));
        expect(mappedCall['normY'], closeTo(0.5, 0.05));
        expect(
          mappedCall['sensorRight']!,
          greaterThan(mappedCall['sensorLeft']!),
        );
        expect(
          mappedCall['sensorBottom']!,
          greaterThan(mappedCall['sensorTop']!),
        );

        // Drag vertically to step EV in 1/3 stops (Chrome 64 starts at -0.14 EV, nearest 1/3 stop 0.0 -> +2/3 EV) and verify clamping at ±3.0 EV.
        await controller.dragExposureBiasByThirdStops(2);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .exposureBiasEv,
          closeTo(2.0 / 3.0, 1e-2),
        );
        expect(cameraService.exposureBiasCalls.last, closeTo(2.0 / 3.0, 1e-2));

        await controller.dragExposureBiasByThirdStops(20);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .exposureBiasEv,
          equals(3.0),
        );

        await controller.dragExposureBiasByThirdStops(-30);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .exposureBiasEv,
          equals(-3.0),
        );

        // Long-press engages AE·AF L lock badge.
        expect(
          find.byKey(const Key('viewfinder_ae_af_lock_badge')),
          findsNothing,
        );
        await tester.longPressAt(tester.getCenter(gestureArea));
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_ae_af_lock_badge')),
          findsOneWidget,
        );
        expect(find.text('AE·AF L'), findsNothing);
        expect(cameraService.aeAfLockCalls.last, isTrue);

        // Locked reticle stays at 1.0 past 3 s; unlocked converged reticle
        // holds < 1.5 s then auto-fades to 0.0 by 3 s (including faceEye mode)
        // while keeping underlying focusReticleNormalized intact.
        FadeTransition reticleFade() => tester.widget<FadeTransition>(
          find
              .ancestor(
                of: find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
                matching: find.byType(FadeTransition),
              )
              .first,
        );
        await tester.pump(const Duration(seconds: 3));
        expect(reticleFade().opacity.value, closeTo(1.0, 1e-3));
        controller.setAfTrackingMode(AfTrackingMode.facePriority);
        await tester.tapAt(
          tester.getCenter(gestureArea) + const Offset(80.0, 0.0),
        );
        await tester.pump(
          const Duration(
            milliseconds: LayoutConstants.afMinimumVisibleScanDurationMs + 30,
          ),
        );
        await tester.pump(const Duration(milliseconds: 16));
        await tester.pump(const Duration(milliseconds: 1200));
        expect(reticleFade().opacity.value, closeTo(1.0, 1e-2));
        await tester.pump(const Duration(milliseconds: 1500));
        expect(reticleFade().opacity.value, closeTo(0.0, 1e-2));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          isNotNull,
        );
      },
    );
  });

  group('S5 SS/ISO Sensor Control & Camera Shake Hint', () {
    testWidgets(
      'slow shutter (1/15 at 50mm) + gyro motion displays viewfinder_shake_hint_badge, and holding still hides it',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = RecordingCameraService();
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        final targetStop = container
            .read(filmicStudioControllerProvider)
            .defaultFocalStop!;
        await controller.selectFocalStopWithRouting(targetStop);
        await controller.setManualSensorExposure(
          shutterDenominator: 15,
          iso: 400,
        );
        await tester.pump();

        expect(cameraService.manualExposureCalls, isNotEmpty);
        expect(cameraService.manualExposureCalls.last['iso'], equals(400));

        // Gyro still (0.0 rad/s) -> no shake warning badge.
        expect(
          find.byKey(const Key('viewfinder_shake_hint_badge')),
          findsNothing,
        );

        // Gyro motion active (0.35 rad/s) with 1/15s > 1/(2*50)=1/100s -> shows shake badge.
        controller.updateGyroMotion(0.35);
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_shake_hint_badge')),
          findsOneWidget,
        );

        // Holding still (0.02 rad/s) hides the shake badge.
        controller.updateGyroMotion(0.02);
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_shake_hint_badge')),
          findsNothing,
        );
      },
    );
  });

  group('S5 Darkroom 1:1 Loupe', () {
    testWidgets(
      'press-and-hold in Darkroom shows darkroom_one_to_one_loupe_overlay and releasing hides it',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        await controller.triggerShutterCapture();
        await tester.pump();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );

        final darkroomDetector = find.byKey(
          const Key('darkroom_loupe_gesture_detector'),
        );
        expect(darkroomDetector, findsOneWidget);

        // Press and hold on the Darkroom preview canvas.
        final gesture = await tester.startGesture(
          tester.getCenter(darkroomDetector),
        );
        await tester.pump(const Duration(milliseconds: 600));

        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsOneWidget,
        );
        expect(find.text('1:1 100%'), findsOneWidget);

        // Release finger -> hides the 1:1 loupe.
        await gesture.up();
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );
      },
    );
  });

  group(
    'S5 Exposure SSOT, Tappable HUD Badges, Constant-Height Dials & MF Loupe Lifecycle',
    () {
      testWidgets(
        'syncs EV across Film Lab/Undo/Viewfinder, supports 1-tap EV reset & AE·AF L unlock, keeps ManualDialsStrip constant height across WB/Tint, and cleans up MF loupe & AF reticle',
        (tester) async {
          await tester.binding.setSurfaceSize(const Size(430, 932));
          addTearDown(() => tester.binding.setSurfaceSize(null));

          final cameraService = RecordingCameraService();
          final locations = createTestStorageLocations();
          await tester.pumpWidget(
            ProviderScope(
              overrides: <Override>[
                storageOverride(locations),
                crossPlatformCameraServiceProvider.overrideWithValue(
                  cameraService,
                ),
              ],
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump();

          final element = tester.element(find.byType(FilmicCameraApp));
          final container = ProviderScope.containerOf(element);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.calibrationBench,
          );
          await tester.pump();

          // 1. Changing exposureCompensation via updateRecipe (Film Lab Tone) or Push/Pull
          // or Undo/Redo updates focusExposureHud.exposureBiasEv and hardware setExposureBias.
          cameraService.exposureBiasCalls.clear();
          controller.updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(exposureCompensation: 1.0),
          );
          await tester.pump();
          var state = container.read(filmicStudioControllerProvider);
          expect(state.focusExposureHud.exposureBiasEv, closeTo(1.0, 1e-3));
          expect(cameraService.exposureBiasCalls.last, closeTo(1.0, 1e-3));

          // Undo restores exposureBiasEv to Chrome 64's defaultExposureEv (-0.14 EV) and dispatches to hardware.
          expect(controller.undoEdit(), isTrue);
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.focusExposureHud.exposureBiasEv, closeTo(-0.14, 1e-2));
          expect(cameraService.exposureBiasCalls.last, closeTo(-0.14, 1e-2));

          // Redo restores +1.0 EV, and vertical viewfinder drag steps from +1.0 EV -> +1.33 EV.
          expect(controller.redoEdit(), isTrue);
          await tester.pump();
          await controller.dragExposureBiasByThirdStops(1);
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(
            state.activeRecipe.exposureCompensation,
            closeTo(4.0 / 3.0, 1e-3),
          );
          expect(
            state.focusExposureHud.exposureBiasEv,
            closeTo(4.0 / 3.0, 1e-3),
          );

          // 2. Standalone HudExposureBiasBadge ('+1.3 EV') resets to the active Film Sim's
          // defaultExposureEv (-0.14 EV on Chrome 64) and clears hasManualEvOverride on 1 tap
          // without placing a tap-to-focus reticle.
          expect(
            find.byKey(const Key('reset_exposure_bias_badge_button')),
            findsOneWidget,
          );
          await tester.tap(
            find.byKey(const Key('reset_exposure_bias_badge_button')),
          );
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.activeRecipe.exposureCompensation, closeTo(-0.14, 1e-2));
          expect(state.focusExposureHud.exposureBiasEv, closeTo(-0.14, 1e-2));
          expect(state.hasManualEvOverride, isFalse);
          expect(state.focusExposureHud.focusReticleNormalized, isNull);

          // Switch to neutral Standard (0.0 EV default), override EV, and verify 1-tap reset to 0.0 EV:
          controller
            ..selectFilmStock(FilmStockId.standard)
            ..setExposureCompensation(1.0);
          await tester.pump();
          await tester.tap(
            find.byKey(const Key('reset_exposure_bias_badge_button')),
          );
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.activeRecipe.exposureCompensation, closeTo(0.0, 1e-4));
          expect(state.focusExposureHud.exposureBiasEv, closeTo(0.0, 1e-4));
          expect(state.hasManualEvOverride, isFalse);

          // Verify vertical EV drag also syncs the Push/Pull baseline (_syncPushPullBaselineOnSliderUpdate).
          controller.selectPushPullStop(FilmPushPullStop.push1);
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .exposureCompensation,
            closeTo(FilmPushPullStop.push1.exposureEvOffset, 1e-3),
          );
          await controller.dragExposureBiasByThirdStops(3); // +1.0 EV delta
          await tester.pump();
          controller.selectPushPullStop(FilmPushPullStop.boxSpeed);
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(
            state.activeRecipe.exposureCompensation,
            closeTo(5.0 / 3.0 - FilmPushPullStop.push1.exposureEvOffset, 1e-3),
          );
          expect(
            state.focusExposureHud.exposureBiasEv,
            closeTo(5.0 / 3.0 - FilmPushPullStop.push1.exposureEvOffset, 1e-3),
          );
          controller.setExposureCompensation(0.0);
          await tester.pump();

          // 3. Long-press to engage AE·AF L, then tap HudAeAfLockBadge ('unlock_ae_af_badge_button')
          // to unlock AE·AF L and clear the reticle in 1 tap.
          final gestureArea = find.byKey(
            const Key('focus_exposure_hud_gesture_area'),
          );
          await tester.longPressAt(tester.getCenter(gestureArea));
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .aeAfLocked,
            isTrue,
          );
          expect(
            find.byKey(const Key('unlock_ae_af_badge_button')),
            findsOneWidget,
          );
          await tester.tap(find.byKey(const Key('unlock_ae_af_badge_button')));
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.focusExposureHud.aeAfLocked, isFalse);
          expect(state.focusExposureHud.focusReticleNormalized, isNull);
          expect(cameraService.aeAfLockCalls.last, isFalse);

          // 4. Open ManualDialsStrip in Auto Exposure (AE) mode -> defaults to EV so rotary
          // wheel scrubbing adjusts EV without accidentally dropping out of AE into Manual mode.
          // Verify constant strip height in Manual (M) mode and 0.0dp tab/wheel jump in AE mode
          // when the contextual guardrail row opens above the dial selector tabs on SS/ISO.
          await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeDial,
            equals(ManualDialParameter.exposureComp),
          );
          await controller.setAutoExposure(false);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeDial,
            equals(ManualDialParameter.shutterSpeed),
          );
          final manualBaseHeight = tester
              .getSize(find.byType(ManualDialsStrip))
              .height;
          for (final dial in _auditedSixDials) {
            controller.selectManualDial(dial);
            await tester.pumpAndSettle();
            expect(
              tester.getSize(find.byType(ManualDialsStrip)).height,
              closeTo(manualBaseHeight, _dialGeometryTolerance),
              reason:
                  'ManualDialsStrip height must stay constant in M mode on $dial',
            );
          }

          controller.selectManualDial(ManualDialParameter.shutterSpeed);
          await tester.pumpAndSettle();
          await controller.setAutoExposure(true);
          await tester.pumpAndSettle();
          expect(
            container.read(filmicStudioControllerProvider).activeDial,
            equals(ManualDialParameter.exposureComp),
          );
          final aeBaseHeight = tester
              .getSize(find.byType(ManualDialsStrip))
              .height;
          final tabsTopY = tester
              .getTopLeft(find.byKey(const Key('toggle_auto_exposure_button')))
              .dy;
          final wheelTopY = tester.getTopLeft(find.byType(RotaryDialWheel)).dy;

          for (final dial in _auditedSixDials) {
            controller.selectManualDial(dial);
            await tester.pumpAndSettle();
            final hasGuardrailRow =
                dial == ManualDialParameter.shutterSpeed ||
                dial == ManualDialParameter.isoSensitivity;
            final expectedHeight = hasGuardrailRow
                ? aeBaseHeight + LayoutConstants.dialGuardrailRowHeight
                : aeBaseHeight;
            expect(
              tester
                  .getTopLeft(
                    find.byKey(const Key('toggle_auto_exposure_button')),
                  )
                  .dy,
              closeTo(tabsTopY, _dialGeometryTolerance),
              reason: 'Dial selector tabs must not jump vertically on $dial',
            );
            expect(
              tester.getTopLeft(find.byType(RotaryDialWheel)).dy,
              closeTo(wheelTopY, _dialGeometryTolerance),
              reason: 'RotaryDialWheel must not jump vertically on $dial',
            );
            expect(
              tester.getSize(find.byType(ManualDialsStrip)).height,
              closeTo(expectedHeight, _dialGeometryTolerance),
              reason: 'ManualDialsStrip AE height mismatch on $dial',
            );
          }

          // Tapping the selected WB tab flips AWB <-> Kelvin (no separate
          // toggle button or preset-pill row).
          controller.selectManualDial(ManualDialParameter.whiteBalanceK);
          await tester.pumpAndSettle();
          final wbTab = find.byKey(const Key('dial_tab_whiteBalanceK'));
          await tester.ensureVisible(wbTab);
          await tester.pumpAndSettle();
          final wasAwb = container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .smartAwb;
          await tester.tap(wbTab);
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .smartAwb,
            !wasAwb,
          );
          await tester.tap(wbTab);
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .smartAwb,
            wasAwb,
          );
          expect(
            find.byKey(const Key('toggle_smart_awb_mode_button')),
            findsNothing,
          );
          expect(find.byKey(const Key('wb_quick_chip_3200')), findsNothing);

          // 5. Place an AF tap reticle, then fold into Focus dial tab (AF -> MF):
          // - selects ManualDialParameter.focusDistance and switches to MF
          // - clears the stale AF reticle
          // - shows the 5× PEAK focus loupe
          // - tapping the selected focus tab again (back to AF) hides the loupe.
          await controller.tapFocusAndMeterAt(const Offset(0.4, 0.4));
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .focusReticleNormalized,
            isNotNull,
          );
          final focusDialTab = find.byKey(const Key('dial_tab_focusDistance'));
          await tester.ensureVisible(focusDialTab);
          await tester.tap(focusDialTab);
          await tester.pumpAndSettle();
          if (container.read(filmicStudioControllerProvider).isAutoFocus) {
            await tester.ensureVisible(focusDialTab);
            await tester.tap(focusDialTab);
            await tester.pump();
          }
          state = container.read(filmicStudioControllerProvider);
          expect(state.isAutoFocus, isFalse);
          expect(state.activeDial, equals(ManualDialParameter.focusDistance));
          expect(state.focusExposureHud.focusReticleNormalized, isNull);
          expect(state.focusExposureHud.isMfDialActive, isTrue);
          expect(
            find.byKey(const Key('viewfinder_focus_loupe_overlay')),
            findsOneWidget,
          );

          // Tapping the selected focus tab again returns to AF and dismisses the
          // 5× PEAK loupe immediately.
          await tester.ensureVisible(focusDialTab);
          await tester.tap(focusDialTab);
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.isAutoFocus, isTrue);
          expect(state.focusExposureHud.isMfDialActive, isFalse);
          expect(
            state.focusExposureHud.activeLoupe,
            equals(FocusLoupeMagnification.off),
          );
          expect(
            find.byKey(const Key('viewfinder_focus_loupe_overlay')),
            findsNothing,
          );

          // Closing ManualDialsStrip while MF loupe is active also dismisses the loupe.
          await controller.setManualFocusWithLoupe(1.0);
          await tester.pump();
          expect(
            find.byKey(const Key('viewfinder_focus_loupe_overlay')),
            findsOneWidget,
          );
          await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
          await tester.pumpAndSettle();
          expect(
            find.byKey(const Key('viewfinder_focus_loupe_overlay')),
            findsNothing,
          );
        },
      );
    },
  );
}
