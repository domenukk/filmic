import 'package:filmic/main.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:flutter_test/flutter_test.dart';

import '../test_support.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('GPS Geotagging State & Shutter Pipeline', () {
    test(
      'prompts once on initial launch and stays off when location permission is declined',
      () async {
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('Declined at startup'),
          permissionGrantedOverride: false,
        );
        addTearDown(gpsService.dispose);
        final container = createTestContainer(
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(gpsService),
          ],
        );
        var state = container.read(filmicStudioControllerProvider);

        expect(state.gpsTaggingMode, equals(GpsTaggingMode.off));
        expect(state.gpsFixStatus, equals(GpsFixStatus.off));
        expect(state.lastGpsCoordinates, isNull);

        await pumpEventQueue();
        state = container.read(filmicStudioControllerProvider);
        expect(gpsService.permissionRequestCount, equals(1));
        expect(state.gpsTaggingMode, equals(GpsTaggingMode.off));
        expect(state.gpsFixStatus, equals(GpsFixStatus.off));
        expect(state.lastGpsCoordinates, isNull);
      },
    );

    test(
      'skips startup GPS prompt when live camera connection fails',
      () async {
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('Declined at startup'),
          permissionGrantedOverride: false,
        );
        addTearDown(gpsService.dispose);
        final container = createTestContainer(
          extraOverrides: [gpsLocationOverride(gpsService)],
        );
        container.read(filmicStudioControllerProvider);

        await pumpEventQueue();
        final state = container.read(filmicStudioControllerProvider);
        expect(state.liveCameraStatus, isA<LiveCameraUnavailable>());
        expect(gpsService.permissionRequestCount, equals(0));
      },
    );

    test(
      'prompts once on initial launch and enables tracking when location permission is granted',
      () async {
        const sampleCoords = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
          altitudeM: 408.0,
        );
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(sampleCoords),
          permissionGrantedOverride: true,
        );
        addTearDown(gpsService.dispose);
        final container = createTestContainer(
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(gpsService),
          ],
        );
        container.read(filmicStudioControllerProvider);

        await pumpEventQueue();
        final state = container.read(filmicStudioControllerProvider);
        expect(gpsService.permissionRequestCount, equals(1));
        expect(state.gpsTaggingMode, equals(GpsTaggingMode.on));
        expect(state.gpsFixStatus, equals(GpsFixStatus.locked));
        expect(state.lastGpsCoordinates, equals(sampleCoords));
      },
    );

    test('acquires coordinates when GPS tagging is enabled', () async {
      const sampleCoords = GpsCoordinates(
        latitudeDeg: 47.3769,
        longitudeDeg: 8.5417,
        altitudeM: 408.0,
      );
      final gpsService = DeterministicGpsLocationService(
        initial: const GpsLocationSnapshot.locked(sampleCoords),
      );
      final container = createTestContainer(
        extraOverrides: [gpsLocationOverride(gpsService)],
      );

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.setGpsTaggingMode(GpsTaggingMode.on);

      await pumpEventQueue();

      final state = container.read(filmicStudioControllerProvider);
      expect(state.gpsTaggingMode, equals(GpsTaggingMode.on));
      expect(state.gpsFixStatus, equals(GpsFixStatus.locked));
      expect(state.lastGpsCoordinates, equals(sampleCoords));
    });

    test(
      'attaches GPS coordinates to captured photo when tagging is on',
      () async {
        const sampleCoords = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
          altitudeM: 408.0,
        );
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(sampleCoords),
        );
        final container = createTestContainer(
          extraOverrides: [gpsLocationOverride(gpsService)],
        );

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);

        controller.setGpsTaggingMode(GpsTaggingMode.on);
        await pumpEventQueue();

        await controller.triggerShutterCapture();
        await pumpEventQueue();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, isNotEmpty);
        final photo = state.capturedRoll.first;
        expect(photo.gps, isNotNull);
        expect(photo.gps?.latitudeDeg, closeTo(47.3769, 0.0001));
        expect(photo.gps?.longitudeDeg, closeTo(8.5417, 0.0001));
        expect(photo.gps?.altitudeM, closeTo(408.0, 0.1));
      },
    );

    test('omits GPS coordinates when tagging is turned off', () async {
      const sampleCoords = GpsCoordinates(
        latitudeDeg: 47.3769,
        longitudeDeg: 8.5417,
        altitudeM: 408.0,
      );
      final gpsService = DeterministicGpsLocationService(
        initial: const GpsLocationSnapshot.locked(sampleCoords),
      );
      final container = createTestContainer(
        extraOverrides: [gpsLocationOverride(gpsService)],
      );

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await selectCalibrationBench(container);

      // Turn on then turn off
      controller.setGpsTaggingMode(GpsTaggingMode.on);
      await pumpEventQueue();
      controller.setGpsTaggingMode(GpsTaggingMode.off);
      await pumpEventQueue();

      final stateBeforeCapture = container.read(filmicStudioControllerProvider);
      expect(stateBeforeCapture.gpsTaggingMode, equals(GpsTaggingMode.off));
      expect(stateBeforeCapture.lastGpsCoordinates, isNull);
      expect(stateBeforeCapture.gpsFixStatus, equals(GpsFixStatus.off));

      await controller.triggerShutterCapture();
      await pumpEventQueue();

      final state = container.read(filmicStudioControllerProvider);
      expect(state.capturedRoll, isNotEmpty);
      final photo = state.capturedRoll.first;
      expect(photo.gps, isNull);
    });

    test(
      'honestly models denied location with zero fake fallback coordinates',
      () async {
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied(
            'Permission declined by user',
          ),
        );
        final container = createTestContainer(
          extraOverrides: [gpsLocationOverride(gpsService)],
        );

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);

        controller.setGpsTaggingMode(GpsTaggingMode.on);
        await pumpEventQueue();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.gpsTaggingMode, equals(GpsTaggingMode.on));
        expect(state.gpsFixStatus, equals(GpsFixStatus.denied));
        expect(state.lastGpsCoordinates, isNull);

        await controller.triggerShutterCapture();
        await pumpEventQueue();

        final afterCapture = container.read(filmicStudioControllerProvider);
        expect(afterCapture.capturedRoll, isNotEmpty);
        expect(afterCapture.capturedRoll.first.gps, isNull);
      },
    );

    test(
      'tags consecutive photos with updated coordinates as device moves between shots',
      () async {
        const pointA = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
          altitudeM: 408.0,
        );
        const pointB = GpsCoordinates(
          latitudeDeg: 47.3902,
          longitudeDeg: 8.5588,
          altitudeM: 425.0,
        );
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(pointA),
        );
        final container = createTestContainer(
          extraOverrides: [gpsLocationOverride(gpsService)],
        );

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);

        controller.setGpsTaggingMode(GpsTaggingMode.on);
        await pumpEventQueue();

        await controller.triggerShutterCapture();
        await pumpEventQueue();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, hasLength(1));
        expect(state.capturedRoll.first.gps, equals(pointA));

        // Device moves to Point B before second shot
        gpsService.emitSnapshot(const GpsLocationSnapshot.locked(pointB));
        await pumpEventQueue();

        await controller.triggerShutterCapture();
        await pumpEventQueue();

        state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, hasLength(2));
        // Newest capture (index 0) has fresh Point B; first capture (index 1) retains Point A
        expect(state.capturedRoll[0].gps, equals(pointB));
        expect(state.capturedRoll[1].gps, equals(pointA));
      },
    );
  });
}
