import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_location_map_card.dart';
import 'package:filmic/src/features/dials/vernier_track_painter.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_setting_toast.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _zurichLat = 47.3769;
const double _zurichLon = 8.5417;
const Size _unfoldedFoldViewport = Size(1104.0, 920.0);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Honest Optics, Timer Toast, Scrub-Fade, World Map & Quick RAW Import',
      () {
    test('formatRelativeZoomMultiplier formats .7x, 1x, 2x, and 5x cleanly',
        () {
      expect(formatRelativeZoomMultiplier(16.2 / 24.5), equals('.7x'));
      expect(formatRelativeZoomMultiplier(1.0), equals('1x'));
      expect(formatRelativeZoomMultiplier(2.0), equals('2x'));
      expect(formatRelativeZoomMultiplier(5.0), equals('5x'));
    });

    test('Self-timer toast formats TIMER · 3S without repeating TIMER', () {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final baseState = container.read(filmicStudioControllerProvider);
      final nextState = baseState.copyWith(selfTimer: SelfTimerDuration.sec3);
      expect(
        ViewfinderSettingToast.describeChange(baseState, nextState),
        equals('Timer · 3s'),
      );
      expect(
        ViewfinderSettingToast.describeChange(nextState, baseState),
        equals('Timer · Off'),
      );
    });

    testWidgets(
      'Multi-lens uncalibrated camera renders .7x / 1x / 5x pills without guessing mm',
      (tester) async {
        tester.view.physicalSize = _unfoldedFoldViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const uncalibratedSpecs = <PhysicalCameraSpec>[
          PhysicalCameraSpec(
            cameraId: 'uw',
            lensFacing: CameraLensFacing.back,
            focalLengthMm: 2.22,
            sensorWidthMm: 4.74,
            sensorHeightMm: 3.56,
            pixelWidth: 3792,
            pixelHeight: 2848,
            equivalentFocalMm: 16.8,
            hasCalibratedFocalLength: false,
          ),
          PhysicalCameraSpec(
            cameraId: 'main',
            lensFacing: CameraLensFacing.back,
            focalLengthMm: 4.53,
            sensorWidthMm: 6.40,
            sensorHeightMm: 4.80,
            pixelWidth: 4000,
            pixelHeight: 3000,
            equivalentFocalMm: 24.0,
            hasCalibratedFocalLength: false,
          ),
          PhysicalCameraSpec(
            cameraId: 'tele',
            lensFacing: CameraLensFacing.back,
            focalLengthMm: 16.68,
            sensorWidthMm: 4.85,
            sensorHeightMm: 3.34,
            pixelWidth: 3976,
            pixelHeight: 2736,
            equivalentFocalMm: 122.5,
            hasCalibratedFocalLength: false,
          ),
        ];
        const uncalibratedCaps = HardwareCameraCapabilities(
          hasCameraHardware: true,
          supportsRawSensor: false,
          cameraId: 'main',
          activePhysicalCameraId: 'main',
          deviceMake: 'Generic',
          deviceModel: 'USB Array',
          cfaPattern: HardwareCameraCapabilities.noCfaPattern,
          sensorWidth: 4000,
          sensorHeight: 3000,
          lensFacing: CameraLensFacing.back,
          sensorOrientation: SensorMountOrientation.deg90,
          rawResolutionMode: RawResolutionMode.none,
          physicalCameras: uncalibratedSpecs,
        );

        final fakeService = _LiveStreamingFakeCameraService(uncalibratedCaps);
        final locations = createTestStorageLocations();
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = ProviderContainer(
            overrides: <Override>[
              ...testStorageOverrides(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(fakeService),
            ],
          );
        });
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(const Duration(milliseconds: 260));
        await tester.pumpAndSettle();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .hasCalibratedFocalLength,
          isFalse,
        );
        expect(
            find.byKey(FilmicViewfinderKeys.lensPill('.7x')), findsOneWidget);
        expect(find.byKey(FilmicViewfinderKeys.lensPill('1x')), findsOneWidget);
        expect(find.byKey(FilmicViewfinderKeys.lensPill('5x')), findsOneWidget);
        expect(find.byKey(FilmicViewfinderKeys.lensPill('24')), findsNothing);
      },
    );

    testWidgets(
      'Film Lab frosted overlay fades translucent during slider scrub and Darkroom filmstrip exposes pinned + Import RAW button',
      (tester) async {
        tester.view.physicalSize = const Size(390.0, 844.0);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          activeDialScrubNotifier.value = null;
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        // Darkroom contact sheet shows pinned 1-tap Import Photo / RAW button.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicDarkroomKeys.contactSheetImportButton),
          findsOneWidget,
        );

        // Film Lab resting frosted glass is darker (0.68) and fades translucent (0.16) on slider scrub.
        controller.openSelectedPhotoInFilmLab();
        await tester.pumpAndSettle();
        final restingSurface = tester.widget<FilmicFrostedOverlaySurface>(
          find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
        );
        expect(
          restingSurface.surfaceAlpha,
          closeTo(LayoutConstants.frostedOverlaySurfaceAlpha, 1e-3),
        );

        activeDialScrubNotifier.value = const ActiveDialScrubState(
          label: 'Exposure',
          formatted: '+0.3 EV',
          normalized: 0.55,
          originNormalized: 0.50,
          accentColor: FilmicColors.brassDialAccent,
          valueColor: FilmicColors.silverHalidePrimary,
        );
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 160));
        final scrubbingSurface = tester.widget<FilmicFrostedOverlaySurface>(
          find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
        );
        expect(
          scrubbingSurface.surfaceAlpha,
          closeTo(LayoutConstants.filmLabScrubSurfaceAlpha, 1e-2),
        );
      },
    );

    testWidgets(
      'DarkroomLocationMapCard opens external Maps when tapping tagged map or Open-in-Maps button, and edits pin when in edit mode',
      (tester) async {
        final openedLocations = <GpsCoordinates>[];
        GpsCoordinates? savedCoords = const GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: StatefulBuilder(
              builder: (context, setHostState) => Scaffold(
                body: Center(
                  child: DarkroomLocationMapCard(
                    coordinates: savedCoords,
                    onSaveCoordinates: (c) =>
                        setHostState(() => savedCoords = c),
                    onClearCoordinates: () =>
                        setHostState(() => savedCoords = null),
                    onOpenExternalMaps: openedLocations.add,
                  ),
                ),
              ),
            ),
          ),
        );

        // 1. Tapping the map canvas on a tagged photo opens Maps instead of overwriting coordinates.
        await tester.tap(find.byKey(DarkroomLocationMapCard.mapCanvasKey));
        await tester.pump();
        expect(openedLocations, hasLength(1));
        expect(openedLocations.single.latitudeDeg, closeTo(_zurichLat, 1e-4));
        expect(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          findsNothing,
        );

        // 2. Explicit Open-in-Maps header button also opens Maps.
        await tester
            .tap(find.byKey(DarkroomLocationMapCard.openInMapsButtonKey));
        await tester.pump();
        expect(openedLocations, hasLength(2));

        // 3. Tapping Edit Location enables pin placement on canvas tap.
        await tester
            .tap(find.byKey(DarkroomLocationMapCard.editLocationButtonKey));
        await tester.pump();
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomInfoLocationField),
          findsOneWidget,
        );
      },
    );
  });
}

final class _LiveStreamingFakeCameraService extends RecordingCameraService {
  _LiveStreamingFakeCameraService(HardwareCameraCapabilities caps) {
    capabilitiesToReturn = caps;
  }

  static final Uint8List _sampleRgb = Uint8List(64 * 48 * 3)
    ..fillRange(0, 64 * 48 * 3, 128);

  @override
  bool get isLiveCameraStreaming => true;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
        started: true,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      const LiveStreamState(
        started: true,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() => CapturedRgbCameraFrame(
        width: 64,
        height: 48,
        rgbBytes: _sampleRgb,
      );
}
