import 'dart:async';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/gps_location_service_io.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' show AppLifecycleState;
import 'package:flutter_test/flutter_test.dart';

import '../test_support.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('GPS Location Formatting', () {
    test(
      'formatGpsDms formats positive latitude and longitude with altitude',
      () {
        const coords = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
          altitudeM: 408.0,
        );
        final dms = formatGpsDms(coords);
        expect(dms, contains('47°22\''));
        expect(dms, contains('N'));
        expect(dms, contains('8°32\''));
        expect(dms, contains('E'));
        expect(dms, contains('408m'));
      },
    );

    test(
      'formatGpsDms formats Southern and Western coordinates without altitude',
      () {
        const coords = GpsCoordinates(
          latitudeDeg: -33.8688,
          longitudeDeg: -70.6483,
        );
        final dms = formatGpsDms(coords);
        expect(dms, contains('33°52\''));
        expect(dms, contains('S'));
        expect(dms, contains('70°38\''));
        expect(dms, contains('W'));
        expect(dms, isNot(contains('m')));
      },
    );

    test('formatGpsDms handles negative altitude and zero coordinates', () {
      const deadSeaHalfway = GpsCoordinates(
        latitudeDeg: 31.5,
        longitudeDeg: 35.5,
        altitudeM: -430.5,
      );
      expect(
        formatGpsDms(deadSeaHalfway),
        equals('31°30\'0"N 35°30\'0"E -430m'),
      );

      const deadSea = GpsCoordinates(
        latitudeDeg: 31.5,
        longitudeDeg: 35.5,
        altitudeM: -430.6,
      );
      expect(formatGpsDms(deadSea), equals('31°30\'0"N 35°30\'0"E -431m'));

      const nullIsland = GpsCoordinates(latitudeDeg: 0.0, longitudeDeg: 0.0);
      expect(formatGpsDms(nullIsland), contains('0°0\'0"N 0°0\'0"E'));
    });

    test('formatGpsIso6709 formats 6-decimal standard ISO-6709 strings', () {
      const coordsWithAlt = GpsCoordinates(
        latitudeDeg: 47.3769,
        longitudeDeg: 8.5417,
        altitudeM: 408.0,
      );
      expect(
        formatGpsIso6709(coordsWithAlt),
        equals('+47.376900+008.541700+408.0/'),
      );

      const coordsWithoutAlt = GpsCoordinates(
        latitudeDeg: -33.8688,
        longitudeDeg: -70.6483,
      );
      expect(
        formatGpsIso6709(coordsWithoutAlt),
        equals('-33.868800-070.648300/'),
      );
    });
  });

  group('DeterministicGpsLocationService', () {
    test('reports initial snapshot and emits updates on stream', () async {
      final service = DeterministicGpsLocationService(
        initial: const GpsLocationSnapshot.off(),
      );
      addTearDown(service.dispose);

      var initial = await service.queryCurrentLocation();
      expect(initial.status, equals(GpsFixStatus.off));
      expect(initial.hasFix, isFalse);

      final events = <GpsLocationSnapshot>[];
      final sub = service.locationStream.listen(events.add);
      addTearDown(sub.cancel);

      const testCoords = GpsCoordinates(
        latitudeDeg: 47.3769,
        longitudeDeg: 8.5417,
        altitudeM: 408.0,
        timestampUtcUnixS: null,
      );
      const lockedSnapshot = GpsLocationSnapshot.locked(testCoords);

      service.emitSnapshot(lockedSnapshot);
      await pumpEventQueue();

      expect(events, hasLength(1));
      expect(events.first.status, equals(GpsFixStatus.locked));
      expect(events.first.hasFix, isTrue);
      expect(events.first.coordinates?.latitudeDeg, closeTo(47.3769, 0.0001));

      final queried = await service.queryCurrentLocation();
      expect(queried, equals(lockedSnapshot));
    });

    test(
      'honestly models denied and unavailable states with zero fake coordinates',
      () async {
        final service = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('User declined access'),
        );
        addTearDown(service.dispose);

        final denied = await service.queryCurrentLocation();
        expect(denied.status, equals(GpsFixStatus.denied));
        expect(denied.coordinates, isNull);
        expect(denied.hasFix, isFalse);

        service.emitSnapshot(
          const GpsLocationSnapshot.unavailable('No GPS signal'),
        );
        final unavail = await service.queryCurrentLocation();
        expect(unavail.status, equals(GpsFixStatus.unavailable));
        expect(unavail.coordinates, isNull);
        expect(unavail.hasFix, isFalse);
      },
    );
  });

  group('NativeGpsLocationService', () {
    test(
      'starts location updates on listen and cancels on cancel/dispose',
      () async {
        TestWidgetsFlutterBinding.ensureInitialized();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const channel = MethodChannel(HardwareCameraChannelName.control);

        var startCalls = 0;
        var stopCalls = 0;
        var queryCalls = 0;
        var currentLatitude = 47.3769;

        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.startLocationUpdates.wire) {
            startCalls++;
            return true;
          }
          if (call.method == HardwareCameraMethod.stopLocationUpdates.wire) {
            stopCalls++;
            return true;
          }
          if (call.method == HardwareCameraMethod.queryGpsLocation.wire) {
            queryCalls++;
            return <Object?, Object?>{
              HardwareCameraKey.status: 'locked',
              HardwareCameraKey.latitude: currentLatitude,
              HardwareCameraKey.longitude: 8.5417,
              HardwareCameraKey.altitude: 408.0,
              HardwareCameraKey.timestampUtcS: 1728100000,
            };
          }
          return null;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
        });

        final service = NativeGpsLocationService(channelOverride: channel);

        expect(startCalls, equals(0));
        expect(queryCalls, equals(0));

        final snapshots = <GpsLocationSnapshot>[];
        final subscription = service.locationStream.listen(snapshots.add);

        await pumpEventQueue();
        expect(startCalls, equals(1));
        expect(queryCalls, greaterThanOrEqualTo(1));
        expect(snapshots, isNotEmpty);
        expect(
          snapshots.last.coordinates?.latitudeDeg,
          closeTo(47.3769, 0.0001),
        );

        // Simulate device movement
        currentLatitude = 47.3800;
        final secondSnapshot = await service.queryCurrentLocation();
        expect(
          secondSnapshot.coordinates?.latitudeDeg,
          closeTo(47.3800, 0.0001),
        );
        await pumpEventQueue();
        expect(
          snapshots.last.coordinates?.latitudeDeg,
          closeTo(47.3800, 0.0001),
        );

        await subscription.cancel();
        expect(stopCalls, equals(1));

        service.dispose();
      },
    );

    test(
      'requestLocationPermission always checks live native authorization so One-Time expiry and OS revocation are respected',
      () async {
        TestWidgetsFlutterBinding.ensureInitialized();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const channel = MethodChannel(HardwareCameraChannelName.control);

        var permissionCalls = 0;
        var nativeAuthorized = true;
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method ==
              HardwareCameraMethod.requestLocationPermission.wire) {
            permissionCalls++;
            return nativeAuthorized;
          }
          return null;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
        });

        final service = NativeGpsLocationService(channelOverride: channel);
        addTearDown(service.dispose);

        expect(
          await service.requestLocationPermission(),
          equals(GpsPermissionOutcome.granted),
        );
        // Simulate Android "Only this time" expiry or OS Settings revocation.
        nativeAuthorized = false;
        expect(
          await service.requestLocationPermission(),
          equals(GpsPermissionOutcome.denied),
        );
        expect(permissionCalls, equals(2));
      },
    );

    test(
      'requestLocationPermission re-checks native authorization after denial and distinguishes unavailable errors',
      () async {
        TestWidgetsFlutterBinding.ensureInitialized();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const channel = MethodChannel(HardwareCameraChannelName.control);

        var permissionCalls = 0;
        var grantedInSettings = false;
        var throwPlatformError = false;
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method ==
              HardwareCameraMethod.requestLocationPermission.wire) {
            permissionCalls++;
            if (throwPlatformError) {
              throw PlatformException(code: 'TIMEOUT', message: 'GPS timeout');
            }
            return grantedInSettings;
          }
          return null;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
        });

        final service = NativeGpsLocationService(channelOverride: channel);
        addTearDown(service.dispose);

        expect(
          await service.requestLocationPermission(),
          equals(GpsPermissionOutcome.denied),
        );
        grantedInSettings = true;
        expect(
          await service.requestLocationPermission(),
          equals(GpsPermissionOutcome.granted),
        );
        throwPlatformError = true;
        expect(
          await service.requestLocationPermission(),
          equals(GpsPermissionOutcome.unavailable),
        );
        expect(permissionCalls, equals(3));

        final desktopService = NativeGpsLocationService(
          channelOverride: channel,
          isMobileOverride: false,
        );
        addTearDown(desktopService.dispose);
        expect(
          await desktopService.requestLocationPermission(),
          equals(GpsPermissionOutcome.unavailable),
        );
      },
    );
  });

  group('FilmicStudioController Continuous GPS Tracking & Startup Permission', () {
    setUpAll(() async {
      TestWidgetsFlutterBinding.ensureInitialized();
      await FilmicBridgeService.ensureInitialized();
    });

    test(
      'prompts on startup, enables and tracks live moves when granted, and stops when toggled off',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final mockGpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.acquiring(),
          permissionGrantedOverride: true,
        );
        addTearDown(mockGpsService.dispose);

        final container = createTestContainer(
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(mockGpsService),
          ],
        );

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        var state = container.read(filmicStudioControllerProvider);

        // Starts off before the startup permission prompt resolves.
        expect(state.gpsTaggingMode, equals(GpsTaggingMode.off));
        expect(state.gpsFixStatus, equals(GpsFixStatus.off));
        expect(state.lastGpsCoordinates, isNull);

        // Startup prompt resolves granted -> switches ON and subscribes to locationStream.
        await pumpEventQueue();
        state = container.read(filmicStudioControllerProvider);
        expect(mockGpsService.permissionRequestCount, equals(1));
        expect(state.gpsTaggingMode, equals(GpsTaggingMode.on));

        // Emit first coordinate (Point A)
        const coordA = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
          altitudeM: 408.0,
        );
        mockGpsService.emitSnapshot(const GpsLocationSnapshot.locked(coordA));
        await pumpEventQueue();

        state = container.read(filmicStudioControllerProvider);
        expect(state.gpsFixStatus, equals(GpsFixStatus.locked));
        expect(state.lastGpsCoordinates, equals(coordA));

        // Emit second coordinate (Point B - device moved!)
        const coordB = GpsCoordinates(
          latitudeDeg: 47.3820,
          longitudeDeg: 8.5490,
          altitudeM: 412.0,
        );
        mockGpsService.emitSnapshot(const GpsLocationSnapshot.locked(coordB));
        await pumpEventQueue();

        // State is updated with fresh coordinates, NOT stuck on stale coordA
        state = container.read(filmicStudioControllerProvider);
        expect(state.gpsFixStatus, equals(GpsFixStatus.locked));
        expect(state.lastGpsCoordinates, equals(coordB));

        // Turn GPS Tagging OFF -> controller cancels subscription and clears coordinates
        controller.setGpsTaggingMode(GpsTaggingMode.off);
        state = container.read(filmicStudioControllerProvider);
        expect(state.gpsTaggingMode, equals(GpsTaggingMode.off));
        expect(state.gpsFixStatus, equals(GpsFixStatus.off));
        expect(state.lastGpsCoordinates, isNull);

        // Subsequent emissions on stream do not modify state
        const coordC = GpsCoordinates(latitudeDeg: 50.0, longitudeDeg: 10.0);
        mockGpsService.emitSnapshot(const GpsLocationSnapshot.locked(coordC));
        await pumpEventQueue();

        state = container.read(filmicStudioControllerProvider);
        expect(state.lastGpsCoordinates, isNull);
      },
    );

    test(
      'persists declined startup prompt as off so subsequent launches do not re-prompt',
      () async {
        final locations = createTestStorageLocations();
        final declinedGpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('Declined'),
          permissionGrantedOverride: false,
        );
        addTearDown(declinedGpsService.dispose);

        final firstLaunch = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(declinedGpsService),
          ],
        );
        firstLaunch.read(filmicStudioControllerProvider);
        await pumpEventQueue();

        expect(declinedGpsService.permissionRequestCount, equals(1));
        expect(
          firstLaunch.read(filmicStudioControllerProvider).gpsTaggingMode,
          equals(GpsTaggingMode.off),
        );
        firstLaunch.dispose();

        // Relaunch with the same persisted storage -> must NOT re-prompt.
        final relaunchGpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('Declined'),
          permissionGrantedOverride: false,
        );
        addTearDown(relaunchGpsService.dispose);

        final secondLaunch = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(relaunchGpsService),
          ],
        );
        secondLaunch.read(filmicStudioControllerProvider);
        await pumpEventQueue();

        expect(relaunchGpsService.permissionRequestCount, equals(0));
        expect(
          secondLaunch.read(filmicStudioControllerProvider).gpsTaggingMode,
          equals(GpsTaggingMode.off),
        );
      },
    );

    test(
      'persists granted startup prompt as on and resumes tracking on relaunch without re-prompting',
      () async {
        final locations = createTestStorageLocations();
        const startupCoord = GpsCoordinates(
          latitudeDeg: 35.6762,
          longitudeDeg: 139.6503,
          altitudeM: 40.0,
        );
        final firstGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(startupCoord),
          permissionGrantedOverride: true,
        );
        addTearDown(firstGps.dispose);

        final firstLaunch = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(firstGps),
          ],
        );
        firstLaunch.read(filmicStudioControllerProvider);
        await pumpEventQueue();

        final firstState = firstLaunch.read(filmicStudioControllerProvider);
        expect(firstGps.permissionRequestCount, equals(1));
        expect(firstState.gpsTaggingMode, equals(GpsTaggingMode.on));
        expect(firstState.gpsFixStatus, equals(GpsFixStatus.locked));
        expect(firstState.lastGpsCoordinates, equals(startupCoord));
        firstLaunch.dispose();

        final secondGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(startupCoord),
          permissionGrantedOverride: true,
        );
        addTearDown(secondGps.dispose);

        final secondLaunch = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(secondGps),
          ],
        );
        secondLaunch.read(filmicStudioControllerProvider);
        await pumpEventQueue();

        final secondState = secondLaunch.read(filmicStudioControllerProvider);
        expect(secondGps.permissionRequestCount, equals(0));
        expect(secondState.gpsTaggingMode, equals(GpsTaggingMode.on));
        expect(secondState.gpsFixStatus, equals(GpsFixStatus.locked));
        expect(secondState.lastGpsCoordinates, equals(startupCoord));
      },
    );

    testWidgets(
      'auto-resets CaptureStatusFailed back to CaptureStatusIdle after 4 seconds',
      (tester) async {
        final container = createTestContainer();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Trigger a CaptureStatusFailed (e.g. malformed recipe import)
        final imported = controller.importRecipeDeepLinkOrJson(
          '{malformed_json',
        );
        expect(imported, isFalse);
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusFailed>(),
        );

        // Still failed at 3 seconds
        await tester.pump(const Duration(seconds: 3));
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusFailed>(),
        );

        // Auto-resets to CaptureStatusIdle at 4 seconds
        await tester.pump(const Duration(seconds: 1));
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusIdle>(),
        );
      },
    );

    test(
      'transient unavailable outcome does not persist permanent opt-out and surfaces unavailable instead of denied',
      () async {
        final locations = createTestStorageLocations();
        final transientGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.unavailable(
            'Browser prompt timeout',
          ),
          permissionOutcomeOverride: GpsPermissionOutcome.unavailable,
        );
        addTearDown(transientGps.dispose);

        final firstLaunch = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(transientGps),
          ],
        );
        firstLaunch.read(filmicStudioControllerProvider);
        await pumpEventQueue();
        expect(transientGps.permissionRequestCount, equals(1));
        expect(
          firstLaunch.read(filmicStudioControllerProvider).gpsTaggingMode,
          equals(GpsTaggingMode.off),
        );
        firstLaunch.dispose();

        // Next launch MUST still prompt because transient timeout was not saved as denied.
        const recoveredCoord = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
        );
        final secondGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(recoveredCoord),
          permissionOutcomeOverride: GpsPermissionOutcome.granted,
        );
        addTearDown(secondGps.dispose);
        final secondLaunch = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(secondGps),
          ],
        );
        secondLaunch.read(filmicStudioControllerProvider);
        await pumpEventQueue();
        expect(secondGps.permissionRequestCount, equals(1));
        expect(
          secondLaunch.read(filmicStudioControllerProvider).gpsTaggingMode,
          equals(GpsTaggingMode.on),
        );

        // Explicit toggle with unavailable outcome reports unavailable (NOT denied)
        // and still receives a late fix once watchPosition resolves.
        final indoorGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.unavailable('Indoor timeout'),
          permissionOutcomeOverride: GpsPermissionOutcome.unavailable,
        );
        addTearDown(indoorGps.dispose);
        final indoorContainer = createTestContainer(
          extraOverrides: [gpsLocationOverride(indoorGps)],
        );
        final indoorCtrl = indoorContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        indoorCtrl.setGpsTaggingMode(GpsTaggingMode.on);
        await pumpEventQueue();
        expect(
          indoorContainer.read(filmicStudioControllerProvider).gpsFixStatus,
          equals(GpsFixStatus.unavailable),
        );
        indoorGps.emitSnapshot(
          const GpsLocationSnapshot.locked(recoveredCoord),
        );
        await pumpEventQueue();
        expect(
          indoorContainer.read(filmicStudioControllerProvider).gpsFixStatus,
          equals(GpsFixStatus.locked),
        );
      },
    );

    test(
      'setGpsTaggingMode awaits permission before subscribing, pauses subscription on background, and tears down Darkroom one-shot GPS',
      () async {
        final permGate = Completer<GpsPermissionOutcome>();
        var streamListens = 0;
        var streamCancels = 0;
        final streamCtrl = StreamController<GpsLocationSnapshot>.broadcast(
          onListen: () => streamListens++,
          onCancel: () => streamCancels++,
        );
        addTearDown(streamCtrl.close);
        final gatedService = _GatedTestGpsService(
          onRequest: () => permGate.future,
          onQuery: () async => const GpsLocationSnapshot.unavailable(),
          stream: streamCtrl.stream,
        );

        final container = createTestContainer(
          extraOverrides: [gpsLocationOverride(gatedService)],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.setGpsTaggingMode(GpsTaggingMode.on);
        // Before permission resolves, _syncGpsTrackingState MUST NOT have subscribed.
        expect(streamListens, equals(0));

        permGate.complete(GpsPermissionOutcome.granted);
        await pumpEventQueue();
        expect(streamListens, equals(1));
        expect(streamCancels, equals(0));

        // App pause cancels GPS subscription & timer; resume re-subscribes cleanly.
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        expect(streamCancels, equals(1));
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        expect(streamListens, equals(2));

        // Turn continuous GPS off -> subscription cancelled.
        ctrl.setGpsTaggingMode(GpsTaggingMode.off);
        expect(streamCancels, equals(2));

        // Darkroom one-shot "Use current location" on cold grant waits for fix and
        // tears down temporary subscription in finally without leaking continuous GPS.
        await selectCalibrationBench(container);
        await ctrl.triggerShutterCapture();
        const oneShotCoords = GpsCoordinates(
          latitudeDeg: 35.6762,
          longitudeDeg: 139.6503,
          altitudeM: 42.0,
        );
        final oneShotService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.unavailable('Warming up'),
          permissionOutcomeOverride: GpsPermissionOutcome.granted,
          onStreamListen: () {
            scheduleMicrotask(() {});
          },
        );
        addTearDown(oneShotService.dispose);
        final darkroomContainer = createTestContainer(
          extraOverrides: [gpsLocationOverride(oneShotService)],
        );
        final darkroomCtrl = darkroomContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        darkroomCtrl.setGpsTaggingMode(GpsTaggingMode.off);
        await selectCalibrationBench(darkroomContainer);
        await darkroomCtrl.triggerShutterCapture();
        expect(oneShotService.isListening, isFalse);

        final applyFuture = darkroomCtrl.applyCurrentDeviceGpsToSelectedItem(
          coldFixTimeout: const Duration(milliseconds: 500),
        );
        await pumpEventQueue();
        expect(oneShotService.isListening, isTrue);
        oneShotService.emitSnapshot(
          const GpsLocationSnapshot.locked(oneShotCoords),
        );
        expect(await applyFuture, isTrue);
        expect(oneShotService.isListening, isFalse);
        expect(
          darkroomContainer.read(filmicStudioControllerProvider).gpsTaggingMode,
          equals(GpsTaggingMode.off),
        );
        expect(
          darkroomContainer
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .gps,
          equals(oneShotCoords),
        );

        // Timeout path also tears down temporary listener in finally.
        final timeoutGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.unavailable('No satellites'),
          permissionOutcomeOverride: GpsPermissionOutcome.granted,
        );
        addTearDown(timeoutGps.dispose);
        final timeoutContainer = createTestContainer(
          extraOverrides: [gpsLocationOverride(timeoutGps)],
        );
        final timeoutCtrl = timeoutContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        timeoutCtrl.setGpsTaggingMode(GpsTaggingMode.off);
        await selectCalibrationBench(timeoutContainer);
        await timeoutCtrl.triggerShutterCapture();
        final timedOut = await timeoutCtrl.applyCurrentDeviceGpsToSelectedItem(
          coldFixTimeout: const Duration(milliseconds: 30),
        );
        expect(timedOut, isFalse);
        expect(timeoutGps.isListening, isFalse);
        expect(
          timeoutGps.streamCancelCount,
          equals(timeoutGps.streamListenCount),
        );
      },
    );

    test(
      'saved gpsTaggingMode suppresses startup re-prompt even when pre-restore settings are dirty',
      () async {
        final locations = createTestStorageLocations();
        final firstGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('Declined'),
          permissionOutcomeOverride: GpsPermissionOutcome.denied,
        );
        addTearDown(firstGps.dispose);
        final firstContainer = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(firstGps),
          ],
        );
        firstContainer.read(filmicStudioControllerProvider);
        await pumpEventQueue();
        expect(firstGps.permissionRequestCount, equals(1));
        firstContainer.dispose();

        final secondGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied('Declined'),
          permissionOutcomeOverride: GpsPermissionOutcome.denied,
        );
        addTearDown(secondGps.dispose);
        final secondContainer = createTestContainer(
          locations: locations,
          extraOverrides: [
            connectedLiveCameraOverride(),
            gpsLocationOverride(secondGps),
          ],
        );
        // Dirty studio settings synchronously while roll restore is still pending!
        secondContainer
            .read(filmicStudioControllerProvider.notifier)
            .selectFilmStock(FilmStockId.golden200);
        await pumpEventQueue();
        expect(secondGps.permissionRequestCount, equals(0));
      },
    );
  });
}

final class _GatedTestGpsService implements GpsLocationService {
  const _GatedTestGpsService({
    required this.onRequest,
    required this.onQuery,
    required this.stream,
  });

  final Future<GpsPermissionOutcome> Function() onRequest;
  final Future<GpsLocationSnapshot> Function() onQuery;
  final Stream<GpsLocationSnapshot> stream;

  @override
  Future<GpsPermissionOutcome> requestLocationPermission() => onRequest();

  @override
  Future<GpsLocationSnapshot> queryCurrentLocation() => onQuery();

  @override
  Stream<GpsLocationSnapshot> get locationStream => stream;

  @override
  void dispose() {}
}
