import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_widgets.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _liveLoupeWidth = 96;
const int _liveLoupeHeight = 72;
const int _liveLoupeChannels = 3;
const int _liveLoupeByteMask = 0xFF;
const double _testLoupeFocusM = 0.8;
const double _testGyroRadPerSec = 0.35;
const double _testGravityX = 0.08;
const double _testGravityY = -9.75;
const double _testGravityZ = 0.25;
const int _meteredExposureTimeNsA = 8000000;
const int _meteredExposureTimeNsB = 12000000;
const int _meteredIsoA = 200;
const int _meteredIsoB = 320;
const double _zeroPeaking = 0.0;
const double _peakingTolerance = 1e-6;
const Duration _liveFramePumpStep = Duration(milliseconds: 16);

final class _ManualFocusStreamingDriver extends DelayedHardwareCameraDriver {
  _ManualFocusStreamingDriver({
    required super.sampleRgbFrame,
    required super.sampleEncodedBytes,
  });

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: false,
    deviceMake: 'TestMake',
    deviceModel: 'TestModel',
    cfaPattern: 'RGGB',
    sensorWidth: sampleRgbFrame.width,
    sensorHeight: sampleRgbFrame.height,
    lensFacing: lensFacing,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.none,
    cameraId: '0',
    supportsManualFocus: true,
    focusDistanceCalibration: FocusScaleCalibration.calibrated,
    minFocusDistanceDiopters: 10.0,
    exposureTimeRangeNs: const ExposureTimeRange(
      minNs: 125000,
      maxNs: 1000000000,
    ),
    isoRange: const IsoRange(minIso: 50, maxIso: 6400),
  );
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('S5 MF Dial Focus Loupe (5×/10×) & Zone Focusing (Hyperfocal)', () {
    testWidgets(
      'turning MF dial shows focus loupe (5×/10×) and zone focus DoF badge, releasing hides loupe, and double-tapping snaps to hyperfocal',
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
          find.byKey(const Key('viewfinder_focus_loupe_overlay')),
          findsNothing,
        );
        // Zone Focus DoF badge is hidden while continuous AF is idle.
        expect(find.byKey(const Key('zone_focus_dof_badge')), findsNothing);

        // Turning MF dial shows 5× Focus Loupe and reveals Zone Focus DoF badge with numerical meters.
        await controller.setManualFocusWithLoupe(1.5);
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_focus_loupe_overlay')),
          findsOneWidget,
        );
        expect(find.text('5× PEAK'), findsOneWidget);
        expect(find.byKey(const Key('zone_focus_dof_badge')), findsOneWidget);
        expect(
          find.descendant(
            of: find.byKey(const Key('zone_focus_dof_badge')),
            matching: find.textContaining('m'),
          ),
          findsOneWidget,
        );
        expect(cameraService.manualFocusCalls.last, closeTo(1.0 / 1.5, 1e-3));

        // Toggle 5× -> 10× loupe magnification.
        await tester.tap(
          find.byKey(const Key('toggle_focus_loupe_magnification_button')),
        );
        await tester.pump();
        expect(find.text('10× PEAK'), findsOneWidget);

        // Releasing MF gesture hides the focus loupe.
        controller.endManualFocusGesture();
        await tester.pump();
        expect(
          find.byKey(const Key('viewfinder_focus_loupe_overlay')),
          findsNothing,
        );

        // Double-tap on Zone Focus DoF badge snaps focus to hyperfocal distance.
        final dofBadge = find.byKey(const Key('zone_focus_dof_badge'));
        await tester.tap(dofBadge);
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(dofBadge);
        await tester.pumpAndSettle();

        final stateAfterSnap = container.read(filmicStudioControllerProvider);
        expect(
          stateAfterSnap.focusDistanceM,
          closeTo(
            stateAfterSnap.focusExposureHud.dofZone.hyperfocalDistanceM,
            0.05,
          ),
        );
        expect(
          stateAfterSnap.focusExposureHud.dofZone.farLimitM.isInfinite,
          isTrue,
        );

        // Focusing beyond 10m (e.g. 25.0 m) preserves the exact distance and sends 1/25.0 D.
        await controller.setManualFocusWithLoupe(25.0);
        await tester.pump();
        final stateAt25m = container.read(filmicStudioControllerProvider);
        expect(stateAt25m.focusDistanceM, closeTo(25.0, 1e-3));
        expect(cameraService.manualFocusCalls.last, closeTo(1.0 / 25.0, 1e-4));
        expect(AppConstants.formatFocusDistance(25.0), equals('25.0m'));

        // Focusing at optical infinity (AppConstants.maxFocusDistanceM = 100.0)
        // sends 0.0 D (Camera2 LENS_FOCUS_DISTANCE = 0.0f), formats as '∞', and
        // yields an infinite far limit on every focal length (including 85mm and 135mm).
        controller.setFocusDistance(AppConstants.maxFocusDistanceM);
        await tester.pump();
        final stateAtInf = container.read(filmicStudioControllerProvider);
        expect(AppConstants.isInfinityFocus(stateAtInf.focusDistanceM), isTrue);
        expect(
          AppConstants.formatFocusDistance(stateAtInf.focusDistanceM),
          equals('∞'),
        );
        expect(
          AppConstants.formatHudFocusDistance(stateAtInf.focusDistanceM),
          equals('∞'),
        );
        expect(cameraService.manualFocusCalls.last, closeTo(0.0, 1e-6));
        expect(
          stateAtInf.focusExposureHud.dofZone.farLimitM.isInfinite,
          isTrue,
        );
        for (final focalMm in <double>[24.0, 35.0, 50.0, 85.0, 135.0]) {
          final infZone = DepthOfFieldZone.compute(
            focalLengthMm: focalMm,
            focusDistanceM: AppConstants.maxFocusDistanceM,
          );
          expect(
            infZone.farLimitM.isInfinite,
            isTrue,
            reason: 'farLimitM must be infinite at ∞ for ${focalMm}mm',
          );
          expect(
            infZone.nearLimitM,
            closeTo(infZone.hyperfocalDistanceM, 0.05),
          );
          expect(infZone.summaryLabel, endsWith('m–∞'));
        }
      },
    );
  });

  group(
    'S5 Off-Center Reticle Loupe Alignment & Transient MF Loupe Peaking Isolation',
    () {
      testWidgets(
        'Long-press AE·AF L focuses at atPoint first, setAutoFocus preserves Manual Exposure, and FocusLoupeWindowWidget magnifies active reticle',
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

          // 1. Long-press AE·AF L at off-center point (0.25, 0.75) focuses/meters at atPoint FIRST before locking:
          cameraService.focusMeteringCalls.clear();
          cameraService.aeAfLockCalls.clear();
          await controller.toggleAeAfLock(atPoint: const Offset(0.25, 0.75));
          await tester.pump();

          expect(cameraService.focusMeteringCalls, isNotEmpty);
          expect(cameraService.aeAfLockCalls.last, isTrue);
          var state = container.read(filmicStudioControllerProvider);
          expect(state.focusExposureHud.aeAfLocked, isTrue);
          expect(
            state.focusExposureHud.focusReticleNormalized,
            equals(const Offset(0.25, 0.75)),
          );

          // Single-tapping while AE·AF L is engaged explicitly releases hardware AE/AF lock first.
          cameraService.aeAfLockCalls.clear();
          cameraService.focusMeteringCalls.clear();
          await controller.tapFocusAndMeterAt(
            const Offset(0.65, 0.35),
            viewportSize: const Size(844.0, 390.0),
          );
          await tester.pump();
          expect(cameraService.aeAfLockCalls, equals(<bool>[false]));
          expect(cameraService.focusMeteringCalls, isNotEmpty);
          state = container.read(filmicStudioControllerProvider);
          expect(state.focusExposureHud.aeAfLocked, isFalse);
          expect(
            state.focusExposureHud.focusReticleNormalized,
            equals(const Offset(0.65, 0.35)),
          );

          // 2. Dial Manual Exposure (1/500s, ISO 800), switch to Manual Focus, then back to Auto Focus (`setAutoFocus()`):
          // Manual Exposure MUST be preserved without resetting to Auto Exposure!
          await controller.clearTapFocusReticle();
          await controller.setManualSensorExposure(
            shutterDenominator: 500,
            iso: 800,
          );
          await tester.pump();
          expect(
            container.read(filmicStudioControllerProvider).isAutoExposure,
            isFalse,
          );

          await controller.tapFocusAndMeterAt(const Offset(0.22, 0.78));
          await tester.pump();
          await controller.setManualFocusWithLoupe(0.8);
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.isAutoFocus, isFalse);
          expect(state.isAutoExposure, isFalse);
          expect(state.activeRecipe.iso, equals(800));
          expect(state.shutterSpeedS, closeTo(1.0 / 500.0, 1e-5));

          // FocusLoupeWindowWidget centers magnification on active reticle `(0.22, 0.78)` instead of `(0.5, 0.5)`:
          expect(
            state.focusExposureHud.effectiveLoupeCenterNormalized,
            equals(const Offset(0.22, 0.78)),
          );
          final expectedAlign =
              FocusLoupeWindowWidget.magnificationAlignmentForTarget(
                const Offset(0.22, 0.78),
                5.0,
              );
          expect(expectedAlign, isNot(equals(Alignment.center)));
          expect(expectedAlign.x, lessThan(-0.5));
          expect(expectedAlign.y, greaterThan(0.5));

          final loupeTransform = tester.widget<Transform>(
            find.byKey(const Key('focus_loupe_magnified_transform')),
          );
          expect(loupeTransform.alignment, equals(expectedAlign));

          // Switch MF -> AF (`setAutoFocus()`): preserves Manual Exposure (`isAutoExposure == false`, `ISO 800`, `1/500s`)!
          controller.setAutoFocus();
          await tester.pump();
          state = container.read(filmicStudioControllerProvider);
          expect(state.isAutoFocus, isTrue);
          expect(state.isAutoExposure, isFalse);
          expect(state.activeRecipe.iso, equals(800));
          expect(state.shutterSpeedS, closeTo(1.0 / 500.0, 1e-5));
        },
      );

      testWidgets(
        'transient MF focus-loupe peaking does not leak into persisted settings, dirty live/gyro ticks, workspace switches, or photo edits',
        (tester) async {
          final locations = createTestStorageLocations();
          final trackingBlobs = WriteTrackingRollBlobs(
            openCaptureRollBlobs(locations),
          );
          final sampleRgb = Uint8List.fromList(
            List<int>.generate(
              _liveLoupeWidth * _liveLoupeHeight * _liveLoupeChannels,
              (i) => i & _liveLoupeByteMask,
            ),
          );
          const bridge = FilmicBridgeService();
          final sim = bridge.renderSimulatedViewfinderFrame(
            scene: SyntheticScenePreset.goldenHourPortrait,
            width: _liveLoupeWidth,
            height: _liveLoupeHeight,
            recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
            stockId: FilmStockId.chrome64,
            iso: _meteredIsoA,
            shutterSpeedS: 1.0 / 125.0,
            focusDistanceM: _testLoupeFocusM,
            timeSec: 0.0,
            useBayerRawPipeline: false,
          );
          final liveDriver = _ManualFocusStreamingDriver(
            sampleRgbFrame: CapturedRgbCameraFrame(
              width: _liveLoupeWidth,
              height: _liveLoupeHeight,
              rgbBytes: sampleRgb,
              sensorExposureTimeNs: _meteredExposureTimeNsA,
              sensorIso: _meteredIsoA,
            ),
            sampleEncodedBytes: sim.ungradedBmpBytes,
          );
          await tester.pumpWidget(
            ProviderScope(
              overrides: <Override>[
                storageOverride(locations),
                systemPhotoLibraryOverride(locations),
                captureRollStoreProvider.overrideWithValue(
                  CaptureRollStore(blobs: trackingBlobs, bridge: bridge),
                ),
                crossPlatformCameraServiceProvider.overrideWithValue(
                  CrossPlatformCameraService(driverOverride: liveDriver),
                ),
              ],
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_liveFramePumpStep);

          final element = tester.element(find.byType(FilmicCameraApp));
          final container = ProviderScope.containerOf(element);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await tester.pump(_liveFramePumpStep);
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );

          // Engage temporary MF loupe peaking (`0.0 -> 0.75`).
          trackingBlobs.clearLog();
          await controller.setManualFocusWithLoupe(_testLoupeFocusM);
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .peakingSensitivity,
            greaterThan(0.5),
          );

          // (a) Live camera frames, live AE metering swaps, and gyro/gravity IMU ticks
          // while MF loupe is open must NOT mark settings dirty or write `studio_settings.json`.
          trackingBlobs.clearLog();
          liveDriver.pushPreviewFrame(
            CapturedRgbCameraFrame(
              width: _liveLoupeWidth,
              height: _liveLoupeHeight,
              rgbBytes: sampleRgb,
              sensorExposureTimeNs: _meteredExposureTimeNsA,
              sensorIso: _meteredIsoA,
            ),
          );
          await tester.pump(_liveFramePumpStep);
          liveDriver.pushPreviewFrame(
            CapturedRgbCameraFrame(
              width: _liveLoupeWidth,
              height: _liveLoupeHeight,
              rgbBytes: sampleRgb,
              sensorExposureTimeNs: _meteredExposureTimeNsB,
              sensorIso: _meteredIsoB,
            ),
          );
          await tester.pump(_liveFramePumpStep);
          controller
            ..updateGyroMotion(_testGyroRadPerSec)
            ..updateGravity(
              const GravityVector(
                x: _testGravityX,
                y: _testGravityY,
                z: _testGravityZ,
                source: GravitySource.gravity,
              ),
            )
            ..flushPersistedStudioSettings();
          await tester.pump();
          expect(
            trackingBlobs.writtenKeys.where(
              (key) => key == StorageConstants.studioSettingsFileName,
            ),
            isEmpty,
          );

          // Make sure another dirty setting persists while the loupe is open; neither
          // `studio_settings.json` nor `camera_session.json` may capture temporary `0.75` peaking.
          controller.toggleHorizonLevelIndicator();
          await tester.pump();
          controller.flushPersistedStudioSettings();
          await controller.flushPersistedCameraSession();
          await tester.pump();

          final reader = CaptureRollStore(
            blobs: openCaptureRollBlobs(locations),
            bridge: bridge,
          );
          final loaded = await reader.load();
          expect(loaded.studioSettings, isNotNull);
          expect(loaded.studioSettings!.activeRecipe, isNotNull);
          expect(
            loaded.studioSettings!.activeRecipe!.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );
          expect(loaded.cameraSession, isNotNull);
          expect(
            loaded.cameraSession!.activeRecipe.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );

          // (b) Switching away from Viewfinder (`selectWorkspace(WorkspaceTab.filmLab)`) flushes
          // `endManualFocusGesture()` so `0.75` peaking never shows in Film Lab.
          controller.selectWorkspace(WorkspaceTab.filmLab);
          await tester.pump();
          final inFilmLab = container.read(filmicStudioControllerProvider);
          expect(inFilmLab.activeWorkspace, equals(WorkspaceTab.filmLab));
          expect(inFilmLab.focusExposureHud.isMfDialActive, isFalse);
          expect(
            inFilmLab.focusExposureHud.activeLoupe,
            equals(FocusLoupeMagnification.off),
          );
          expect(
            inFilmLab.activeRecipe.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );

          // Return to Viewfinder, capture a bench frame, re-engage MF loupe, and verify
          // `openSelectedPhotoInFilmLab()` flushes the loupe before stashing `_cameraRecipeBeforePhotoEdit`.
          controller.selectWorkspace(WorkspaceTab.viewfinder);
          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.calibrationBench,
          );
          await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
          await controller.waitForPendingCaptureFlushes();
          await tester.pump();

          await controller.setManualFocusWithLoupe(_testLoupeFocusM);
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .peakingSensitivity,
            greaterThan(0.5),
          );

          controller.openSelectedPhotoInFilmLab();
          await tester.pump();
          final duringPhotoEdit = container.read(
            filmicStudioControllerProvider,
          );
          expect(duringPhotoEdit.filmLabGradesSelectedPhoto, isTrue);
          expect(duringPhotoEdit.focusExposureHud.isMfDialActive, isFalse);
          expect(
            duringPhotoEdit.activeRecipe.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );

          controller.toggleHorizonLevelIndicator();
          controller.flushPersistedStudioSettings();
          await controller.flushPersistedCameraSession();
          final loadedDuringEdit = await CaptureRollStore(
            blobs: openCaptureRollBlobs(locations),
            bridge: bridge,
          ).load();
          expect(loadedDuringEdit.studioSettings?.activeRecipe, isNotNull);
          expect(
            loadedDuringEdit.studioSettings!.activeRecipe!.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );
          expect(loadedDuringEdit.cameraSession, isNotNull);
          expect(
            loadedDuringEdit.cameraSession!.activeRecipe.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );

          controller.finishPhotoEdit(
            keepChanges: false,
            returnTo: WorkspaceTab.viewfinder,
          );
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );

          // App lifecycle pause (`inactive`) dismisses the transient loupe & restores `0.0`.
          await controller.setManualFocusWithLoupe(_testLoupeFocusM);
          await tester.pump();
          controller.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
          await tester.pump();
          final afterPause = container.read(filmicStudioControllerProvider);
          expect(afterPause.focusExposureHud.isMfDialActive, isFalse);
          expect(
            afterPause.activeRecipe.peakingSensitivity,
            closeTo(_zeroPeaking, _peakingTolerance),
          );
        },
      );
    },
  );
}
