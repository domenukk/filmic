import 'dart:async';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/viewfinder/smooth_lens_crop_transform.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('S3 Live Stream Physical Camera Routing & Pinch Step', () {
    testWidgets(
      'selecting or pinching across focal lengths calls selectPhysicalCamera with routed camera ID and steps through reachable focals',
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

        // Configure 3 physical cameras: ultrawide 14mm ('cam_uw'), main 24mm ('cam_main'), tele 85mm ('cam_tele').
        controller.setAvailablePhysicalCameras(const <PhysicalCamera>[
          PhysicalCamera(
            cameraId: 'cam_uw',
            focalLengthMm: 2.2,
            sensorWidthMm: 5.6,
            sensorHeightMm: 4.2,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
          PhysicalCamera(
            cameraId: 'cam_main',
            focalLengthMm: 6.8,
            sensorWidthMm: 9.8,
            sensorHeightMm: 7.35,
            pixelWidth: 8000,
            pixelHeight: 6000,
          ),
          PhysicalCamera(
            cameraId: 'cam_tele',
            focalLengthMm: 14.0,
            sensorWidthMm: 5.6,
            sensorHeightMm: 4.2,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
        ]);
        await tester.pump();

        final mainStop = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_main')!;
        final teleStop = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_tele')!;

        await controller.selectFocalStopWithRouting(mainStop);
        await tester.pump();
        expect(cameraService.selectedCameraIds, contains('cam_main'));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_main'),
        );

        // Pinch in (scale > 1.15) steps to next longer stop.
        await controller.pinchStepFocalLens(1.30);
        final currentStop =
            container.read(filmicStudioControllerProvider).activeFocalStop!;
        expect(
          currentStop.framedFocalMm,
          greaterThan(mainStop.framedFocalMm),
        );
        expect(currentStop.physicalCameraId, equals('cam_main'));

        await controller.selectFocalStopWithRouting(teleStop);
        await tester.pump();
        expect(cameraService.selectedCameraIds.last, equals('cam_tele'));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_tele'),
        );

        // Pinch out (scale < 0.85) steps from tele stop back down to cam_main.
        await controller.pinchStepFocalLens(0.75);
        await tester.pump();
        final steppedDown =
            container.read(filmicStudioControllerProvider).activeFocalStop!;
        expect(
          steppedDown.framedFocalMm,
          lessThan(teleStop.framedFocalMm),
        );
        expect(cameraService.selectedCameraIds.last, equals('cam_main'));
      },
    );

    test(
      'evaluateSmoothLensCropScale zooms IN on outer lens before handing off to inner lens and zooms OUT without ever inverting direction',
      () {
        // 1. Zooming IN across physical lenses: 50mm on 24mm main (crop = 2.083x) -> 85mm on 77mm tele (crop = 1.104x).
        // Must NEVER interpolate downward from 2.083x -> 1.104x!
        // Instead, while F(u) < 77mm (u < 0.771), scale on the 24mm outer lens must strictly increase
        // from 2.083x up to 77/24 = 3.208x, then hand off at 1.0x on the 77mm tele lens and increase to 1.104x.
        final outerSamples = <double>[
          for (final u in <double>[0.0, 0.15, 0.30, 0.45, 0.60, 0.75])
            evaluateSmoothLensCropScale(
              startFocalMm: 50.0,
              endFocalMm: 85.0,
              startSensorEquivalentFocalMm: 24.0,
              endSensorEquivalentFocalMm: 77.0,
              startCropFactor: 50.0 / 24.0,
              endCropFactor: 85.0 / 77.0,
              u: u,
            ),
        ];
        expect(outerSamples.first, closeTo(50.0 / 24.0, 1e-4));
        for (var i = 1; i < outerSamples.length; i++) {
          expect(
            outerSamples[i],
            greaterThan(outerSamples[i - 1]),
            reason:
                'Outer lens scale must strictly increase at step $i ($outerSamples)',
          );
        }
        expect(outerSamples.last, greaterThan(3.1));

        // After optical handoff (F(u) >= 77mm, u in [0.78, 1.0]), inner 77mm tele lens scale
        // starts near 1.0x and strictly increases to 85/77 = 1.1039x.
        final innerSamples = <double>[
          for (final u in <double>[0.78, 0.85, 0.92, 1.0])
            evaluateSmoothLensCropScale(
              startFocalMm: 50.0,
              endFocalMm: 85.0,
              startSensorEquivalentFocalMm: 24.0,
              endSensorEquivalentFocalMm: 77.0,
              startCropFactor: 50.0 / 24.0,
              endCropFactor: 85.0 / 77.0,
              u: u,
            ),
        ];
        expect(innerSamples.first, closeTo(1.0039, 1e-2));
        for (var i = 1; i < innerSamples.length; i++) {
          expect(
            innerSamples[i],
            greaterThan(innerSamples[i - 1]),
            reason:
                'Inner tele lens scale must strictly increase at step $i ($innerSamples)',
          );
        }
        expect(innerSamples.last, closeTo(85.0 / 77.0, 1e-4));

        // 2. Zooming IN to an exact 1.0x inner lens: 50mm on 24mm main (2.083x) -> 85mm on 85mm tele (1.0x).
        // For all u < 1.0, outer lens zooms IN from 2.083x -> 3.542x, then snaps to 1.0x at u = 1.0.
        final exactTelePreHandoff = <double>[
          for (final u in <double>[0.0, 0.25, 0.50, 0.75, 0.95])
            evaluateSmoothLensCropScale(
              startFocalMm: 50.0,
              endFocalMm: 85.0,
              startSensorEquivalentFocalMm: 24.0,
              endSensorEquivalentFocalMm: 85.0,
              startCropFactor: 50.0 / 24.0,
              endCropFactor: 1.0,
              u: u,
            ),
        ];
        for (var i = 1; i < exactTelePreHandoff.length; i++) {
          expect(
            exactTelePreHandoff[i],
            greaterThan(exactTelePreHandoff[i - 1]),
          );
        }
        expect(exactTelePreHandoff.last, closeTo(83.25 / 24.0, 1e-3));
        expect(
          evaluateSmoothLensCropScale(
            startFocalMm: 50.0,
            endFocalMm: 85.0,
            startSensorEquivalentFocalMm: 24.0,
            endSensorEquivalentFocalMm: 85.0,
            startCropFactor: 50.0 / 24.0,
            endCropFactor: 1.0,
            u: 1.0,
          ),
          closeTo(1.0, 1e-4),
        );

        // 3. Zooming OUT across physical lenses: 85mm on 85mm tele (crop = 1.0x) -> 50mm on 24mm main (crop = 2.083x).
        // Must NEVER interpolate upward from 1.0x -> 2.083x!
        // Instead, on the 24mm outer lens it starts at 85/24 = 3.542x and strictly decreases to 50/24 = 2.083x.
        final zoomOutSamples = <double>[
          for (final u in <double>[0.0, 0.25, 0.50, 0.75, 1.0])
            evaluateSmoothLensCropScale(
              startFocalMm: 85.0,
              endFocalMm: 50.0,
              startSensorEquivalentFocalMm: 85.0,
              endSensorEquivalentFocalMm: 24.0,
              startCropFactor: 1.0,
              endCropFactor: 50.0 / 24.0,
              u: u,
            ),
        ];
        expect(zoomOutSamples.first, closeTo(85.0 / 24.0, 1e-4));
        for (var i = 1; i < zoomOutSamples.length; i++) {
          expect(
            zoomOutSamples[i],
            lessThan(zoomOutSamples[i - 1]),
            reason:
                'Zoom-out scale on outer lens must strictly decrease at step $i ($zoomOutSamples)',
          );
        }
        expect(zoomOutSamples.last, closeTo(50.0 / 24.0, 1e-4));
      },
    );

    testWidgets(
      'selectLensPresetWithRouting zooms IN on outer lens before switching hardware camera and keeps outer camera scale while switch is in flight',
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

        // Configure 3 physical cameras: 13mm ultrawide ('cam_uw'), 30mm main ('cam_main'), 108mm tele ('cam_tele').
        controller.setAvailablePhysicalCameras(const <PhysicalCamera>[
          PhysicalCamera(
            cameraId: 'cam_uw',
            focalLengthMm: 2.2,
            sensorWidthMm: 5.6,
            sensorHeightMm: 4.2,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
          PhysicalCamera(
            cameraId: 'cam_main',
            focalLengthMm: 6.8,
            sensorWidthMm: 9.8,
            sensorHeightMm: 7.35,
            pixelWidth: 8000,
            pixelHeight: 6000,
          ),
          PhysicalCamera(
            cameraId: 'cam_tele',
            focalLengthMm: 14.0,
            sensorWidthMm: 5.6,
            sensorHeightMm: 4.2,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
        ]);
        await tester.pump();

        // Start on native stop of 'cam_main'.
        final mainStop = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_main')!;
        await controller.selectFocalStopWithRouting(mainStop);
        await tester.pumpAndSettle();
        expect(mainStop.physicalCameraId, equals('cam_main'));

        // Gate the next hardware camera switch so we can inspect the in-flight zoom state!
        cameraService.callOrderLog.clear();
        cameraService.zoomFactorCalls.clear();
        cameraService.switchCameraGate = Completer<bool>();

        // Switch to a stop on 'cam_tele'.
        final teleStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere(
                (s) => s.physicalCameraId == 'cam_tele' && s.cropFactor > 1.0);
        final switchFuture = controller.selectFocalStopWithRouting(teleStop);
        await tester.pump();

        // While selectPhysicalCamera('cam_tele') is still in flight:
        // 1. Pre-switch setZoomFactor was called FIRST on the outer camera with handoff zoom (> mainStop.cropFactor)!
        expect(cameraService.zoomFactorCalls, isNotEmpty);
        expect(
          cameraService.zoomFactorCalls.first,
          greaterThan(mainStop.cropFactor),
        );
        expect(
          cameraService.callOrderLog.first,
          startsWith('setZoomFactor:'),
        );
        expect(
          cameraService.callOrderLog[1],
          equals('selectPhysicalCamera:cam_tele'),
        );

        // 2. activePhysicalCameraId stays pinned to 'cam_main' until the switch completes
        final inFlightState = container.read(filmicStudioControllerProvider);
        expect(
          inFlightState.focusExposureHud.activePhysicalCameraId,
          equals('cam_main'),
        );
        expect(
          inFlightState.effectiveViewfinderCropFactor,
          greaterThan(mainStop.cropFactor),
        );

        // Pump 80ms into the transition while hardware switch is still in flight:
        // The live ViewfinderCanvas Transform.scale must have increased above mainStop.cropFactor!
        await tester.pump(const Duration(milliseconds: 80));
        final cropTransformFinder = find.descendant(
          of: find.byKey(const Key('viewfinder_lens_crop_tween')),
          matching: find.byType(Transform),
        );
        expect(cropTransformFinder, findsWidgets);
        final midFlightTransform =
            tester.widget<Transform>(cropTransformFinder.first);
        final midFlightScale = midFlightTransform.transform.getMaxScaleOnAxis();
        expect(midFlightScale, greaterThan(mainStop.cropFactor));

        // Complete the hardware camera switch to 'cam_tele':
        cameraService.switchCameraGate!.complete(true);
        cameraService.switchCameraGate = null;
        await switchFuture;
        await tester.pumpAndSettle();

        final completedState = container.read(filmicStudioControllerProvider);
        expect(
          completedState.focusExposureHud.activePhysicalCameraId,
          equals('cam_tele'),
        );
        expect(
          completedState.effectiveViewfinderCropFactor,
          closeTo(teleStop.cropFactor, 1e-4),
        );
        expect(
          cameraService.zoomFactorCalls.last,
          closeTo(teleStop.cropFactor, 1e-4),
        );
      },
    );
  });
}
