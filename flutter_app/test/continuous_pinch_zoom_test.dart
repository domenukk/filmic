import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/viewfinder/viewfinder_rangefinder_top_plate.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _uwCameraId = 'cam_uw';
const String _mainCameraId = 'cam_main';
const String _teleCameraId = 'cam_tele';

const Size _phoneViewport = Size(430, 932);
const double _mainApertureF = 1.8;
const double _teleApertureF = 2.8;
const double _focalMatchEpsilon = 0.05;
const double _cropMatchEpsilon = 0.01;
const int _clipWidth = 640;
const int _clipHeight = 360;
const int _clipFps = 30;
const Duration _clipDuration = Duration(seconds: 2);

const List<PhysicalCamera> _flagshipThreeCameraArray = <PhysicalCamera>[
  PhysicalCamera(
    cameraId: _uwCameraId,
    focalLengthMm: 2.2,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
  PhysicalCamera(
    cameraId: _mainCameraId,
    focalLengthMm: 6.8,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    pixelWidth: 8000,
    pixelHeight: 6000,
  ),
  PhysicalCamera(
    cameraId: _teleCameraId,
    focalLengthMm: 19.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
];

class _TrackingPinchCameraService extends CrossPlatformCameraService {
  _TrackingPinchCameraService({
    this.rollDir,
    this.canSwitchWhileRecording = true,
    this.apertureByCameraId,
  });

  final String? rollDir;
  final bool canSwitchWhileRecording;
  final Map<String, double>? apertureByCameraId;

  final List<String> selectedCameraIds = <String>[];
  final List<double> zoomFactors = <double>[];
  String _activeCameraId = _mainCameraId;
  Completer<bool>? pendingCameraSwitchCompleter;
  bool _recording = false;

  @override
  HardwareCameraCapabilities get capabilities {
    final map = apertureByCameraId;
    if (map == null) {
      return super.capabilities;
    }
    return HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      cameraId: _activeCameraId,
      activePhysicalCameraId: _activeCameraId,
      apertureFNumber: map[_activeCameraId],
      deviceMake: 'Apple',
      deviceModel: 'iPhone 16 Pro',
      cfaPattern: 'RGGB',
      sensorWidth: 4000,
      sensorHeight: 3000,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.standard,
      supportsFocusRegions: true,
      supportsExposureRegions: true,
      supportsManualFocus: true,
    );
  }

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get supportsCameraSwitchWhileRecording => canSwitchWhileRecording;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedCameraIds.add(cameraId);
    final pending = pendingCameraSwitchCompleter;
    final ok = pending != null ? await pending.future : true;
    if (ok) {
      _activeCameraId = cameraId;
    }
    return ok;
  }

  @override
  Future<bool> setZoomFactor(double factor) async {
    zoomFactors.add(factor);
    return true;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final dir = rollDir ?? Directory.systemTemp.path;
    final clipFile = File(joinStoragePath(dir, 'pinch_clip.mp4'))
      ..writeAsBytesSync(const <int>[0, 1, 2, 3]);
    return RecordedVideoClip(
      videoFilePath: clipFile.path,
      posterBmpBytes: Uint8List(0),
      width: _clipWidth,
      height: _clipHeight,
      fps: _clipFps,
      durationMs: _clipDuration.inMilliseconds,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Continuous Pinch-to-Zoom & Auto Camera Switching', () {
    test(
      'continuous pinch zooms to arbitrary non-predefined focal lengths and '
      'auto-swaps physical cameras across ultra-wide, main, and telephoto',
      () async {
        final cameraService = _TrackingPinchCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setAvailablePhysicalCameras(_flagshipThreeCameraArray);

        final initial = container.read(filmicStudioControllerProvider);
        expect(initial.pinchZoomMode, PinchZoomMode.continuous);

        final uwNative = initial.nativeStopForCamera(_uwCameraId)!;
        final mainNative = initial.nativeStopForCamera(_mainCameraId)!;
        final teleNative = initial.nativeStopForCamera(_teleCameraId)!;
        await controller.selectFocalStopWithRouting(mainNative);
        cameraService.selectedCameraIds.clear();
        cameraService.zoomFactors.clear();

        // 1. Pinch wider from main (~24mm) to an intermediate 18mm (non-predefined):
        // must auto-swap to ultra-wide and crop it to 18mm / uwEquiv.
        const targetUltraIntermediateMm = 18.0;
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(
            targetUltraIntermediateMm / mainNative.framedFocalMm,
          );
        await pumpEventQueue();

        final atUltraIntermediate =
            container.read(filmicStudioControllerProvider);
        expect(cameraService.selectedCameraIds, contains(_uwCameraId));
        expect(
          atUltraIntermediate.focusExposureHud.activePhysicalCameraId,
          _uwCameraId,
        );
        expect(
          atUltraIntermediate.effectiveLensFocalMm,
          closeTo(targetUltraIntermediateMm, _focalMatchEpsilon),
        );
        expect(
          atUltraIntermediate.effectiveViewfinderCropFactor,
          closeTo(
            targetUltraIntermediateMm / uwNative.equivalentFocalMm,
            _cropMatchEpsilon,
          ),
        );
        expect(atUltraIntermediate.isCropStopActive, isTrue);

        // 2. Continue pinching IN within the same gesture to 35mm (non-predefined):
        // must auto-swap back to main camera and crop to 35mm / mainEquiv.
        const targetStreet35Mm = 35.0;
        controller.updatePinchZoom(targetStreet35Mm / mainNative.framedFocalMm);
        await pumpEventQueue();

        final at35 = container.read(filmicStudioControllerProvider);
        expect(cameraService.selectedCameraIds.last, _mainCameraId);
        expect(at35.focusExposureHud.activePhysicalCameraId, _mainCameraId);
        expect(
          at35.effectiveLensFocalMm,
          closeTo(targetStreet35Mm, _focalMatchEpsilon),
        );
        expect(
          at35.effectiveViewfinderCropFactor,
          closeTo(
            targetStreet35Mm / mainNative.equivalentFocalMm,
            _cropMatchEpsilon,
          ),
        );

        // 3. Continue pinching IN past main's 2x stop to 85mm (still on main),
        // then across telephoto's native focal (~121mm) to 165mm:
        const targetPortrait85Mm = 85.0;
        controller
            .updatePinchZoom(targetPortrait85Mm / mainNative.framedFocalMm);
        await pumpEventQueue();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          _mainCameraId,
        );
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(targetPortrait85Mm, _focalMatchEpsilon),
        );

        const targetTeleIntermediateMm = 165.0;
        controller.updatePinchZoom(
          targetTeleIntermediateMm / mainNative.framedFocalMm,
        );
        await pumpEventQueue();

        final atTele165 = container.read(filmicStudioControllerProvider);
        expect(cameraService.selectedCameraIds.last, _teleCameraId);
        expect(
          atTele165.focusExposureHud.activePhysicalCameraId,
          _teleCameraId,
        );
        expect(
          atTele165.effectiveLensFocalMm,
          closeTo(targetTeleIntermediateMm, _focalMatchEpsilon),
        );
        expect(
          atTele165.effectiveViewfinderCropFactor,
          closeTo(
            targetTeleIntermediateMm / teleNative.equivalentFocalMm,
            _cropMatchEpsilon,
          ),
        );

        // 4. Extreme pinch-in and pinch-out clamp cleanly to [widest native, 5x longest native].
        controller.updatePinchZoom(100.0);
        await pumpEventQueue();
        final atCeiling = container.read(filmicStudioControllerProvider);
        expect(
          atCeiling.effectiveLensFocalMm,
          closeTo(
            teleNative.equivalentFocalMm * maxContinuousLongestLensCropFactor,
            _focalMatchEpsilon,
          ),
        );

        controller
          ..updatePinchZoom(0.05)
          ..endPinchZoom();
        await pumpEventQueue();
        final atFloor = container.read(filmicStudioControllerProvider);
        expect(
          atFloor.effectiveLensFocalMm,
          closeTo(uwNative.framedFocalMm, _focalMatchEpsilon),
        );
        expect(atFloor.focusExposureHud.isPinchZooming, isFalse);
      },
    );

    test(
      'zoom-out hysteresis holds active optical camera near boundary and '
      'switches cleanly once pinched past the hysteresis band',
      () async {
        final cameraService = _TrackingPinchCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setAvailablePhysicalCameras(_flagshipThreeCameraArray);

        final teleNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera(_teleCameraId)!;
        await controller.selectFocalStopWithRouting(teleNative);
        cameraService.selectedCameraIds.clear();

        // Slight 2% dip below tele native (inside the 4% hysteresis band):
        // must hold tele at 1.0x without triggering a hardware camera switch.
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(0.98);
        await pumpEventQueue();

        final heldOnTele = container.read(filmicStudioControllerProvider);
        expect(cameraService.selectedCameraIds, isEmpty);
        expect(
          heldOnTele.focusExposureHud.activePhysicalCameraId,
          _teleCameraId,
        );
        expect(
          heldOnTele.effectiveLensFocalMm,
          closeTo(teleNative.equivalentFocalMm, _focalMatchEpsilon),
        );

        // Deliberate 8% pinch-out (past 0.96 hysteresis threshold):
        // switches cleanly down to main camera at the exact requested focal.
        controller
          ..updatePinchZoom(0.92)
          ..endPinchZoom();
        await pumpEventQueue();

        final switchedToMain = container.read(filmicStudioControllerProvider);
        expect(cameraService.selectedCameraIds, <String>[_mainCameraId]);
        expect(
          switchedToMain.focusExposureHud.activePhysicalCameraId,
          _mainCameraId,
        );
        expect(
          switchedToMain.effectiveLensFocalMm,
          closeTo(teleNative.equivalentFocalMm * 0.92, _focalMatchEpsilon),
        );
      },
    );

    test(
      'in-flight async selectPhysicalCamera never freezes continuous pinch '
      'magnification and settles activePhysicalCameraId on completion',
      () async {
        final switchCompleter = Completer<bool>();
        final cameraService = _TrackingPinchCameraService()
          ..pendingCameraSwitchCompleter = switchCompleter;
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setAvailablePhysicalCameras(_flagshipThreeCameraArray);

        final state0 = container.read(filmicStudioControllerProvider);
        final mainNative = state0.nativeStopForCamera(_mainCameraId)!;
        final teleNative = state0.nativeStopForCamera(_teleCameraId)!;

        cameraService.pendingCameraSwitchCompleter = null;
        await controller.selectFocalStopWithRouting(mainNative);
        cameraService.pendingCameraSwitchCompleter = switchCompleter;

        final crossFocal1 = teleNative.equivalentFocalMm + 2.0;
        final crossFocal2 = teleNative.equivalentFocalMm + 18.0;

        controller
          ..beginPinchZoom()
          ..updatePinchZoom(crossFocal1 / mainNative.framedFocalMm);
        await Future<void>.delayed(Duration.zero);

        // While selectPhysicalCamera(_teleCameraId) is still in flight, continue pinching:
        controller.updatePinchZoom(crossFocal2 / mainNative.framedFocalMm);

        final midSwitch = container.read(filmicStudioControllerProvider);
        expect(
          midSwitch.focusExposureHud.activePhysicalCameraId,
          _mainCameraId,
          reason: 'Streaming camera remains main until hardware switch returns',
        );
        expect(
          midSwitch.effectiveLensFocalMm,
          closeTo(crossFocal2, _focalMatchEpsilon),
          reason: 'Focal tracks fingers immediately without freezing',
        );
        expect(
          midSwitch.effectiveViewfinderCropFactor,
          closeTo(
              crossFocal2 / mainNative.equivalentFocalMm, _cropMatchEpsilon),
        );

        // Complete the async hardware camera switch:
        cameraService.pendingCameraSwitchCompleter = null;
        switchCompleter.complete(true);
        await pumpEventQueue();
        controller.endPinchZoom();

        final settled = container.read(filmicStudioControllerProvider);
        expect(settled.focusExposureHud.activePhysicalCameraId, _teleCameraId);
        expect(
          settled.effectiveLensFocalMm,
          closeTo(crossFocal2, _focalMatchEpsilon),
        );
        expect(
          settled.effectiveViewfinderCropFactor,
          closeTo(
              crossFocal2 / teleNative.equivalentFocalMm, _cropMatchEpsilon),
        );
      },
    );

    test(
      'continuing to pinch across a camera boundary while selectPhysicalCamera '
      'is in flight still syncs new sensor capabilities and aperture',
      () async {
        final switchCompleter = Completer<bool>();
        final cameraService = _TrackingPinchCameraService(
          apertureByCameraId: const <String, double>{
            _mainCameraId: _mainApertureF,
            _teleCameraId: _teleApertureF,
          },
        );
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setAvailablePhysicalCameras(_flagshipThreeCameraArray);

        final state0 = container.read(filmicStudioControllerProvider);
        final mainNative = state0.nativeStopForCamera(_mainCameraId)!;
        final teleNative = state0.nativeStopForCamera(_teleCameraId)!;

        await controller.selectFocalStopWithRouting(mainNative);
        expect(
          container.read(filmicStudioControllerProvider).liveApertureFNumber,
          closeTo(_mainApertureF, _cropMatchEpsilon),
        );

        // Hold the tele physical camera switch open while the user keeps pinching deeper into tele
        // and lifts their fingers before the switch finishes:
        cameraService.pendingCameraSwitchCompleter = switchCompleter;
        final crossFocal1 = teleNative.equivalentFocalMm + 4.0;
        final crossFocal2 = teleNative.equivalentFocalMm + 28.0;
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(crossFocal1 / mainNative.framedFocalMm);
        await Future<void>.delayed(Duration.zero);

        controller
          ..updatePinchZoom(crossFocal2 / mainNative.framedFocalMm)
          ..endPinchZoom();

        // Complete the async physical camera switch after epoch bumped mid-flight:
        cameraService.pendingCameraSwitchCompleter = null;
        switchCompleter.complete(true);
        await pumpEventQueue();

        final settled = container.read(filmicStudioControllerProvider);
        expect(settled.focusExposureHud.activePhysicalCameraId, _teleCameraId);
        expect(
          settled.hardwareCapabilities.activePhysicalCameraId,
          _teleCameraId,
        );
        expect(
          settled.liveApertureFNumber,
          closeTo(_teleApertureF, _cropMatchEpsilon),
        );
        expect(settled.focusExposureHud.isPinchZooming, isFalse);
        expect(
          settled.effectiveLensFocalMm,
          closeTo(crossFocal2, _focalMatchEpsilon),
        );
      },
    );

    testWidgets(
      'FloatingFocalLengthSelector & Leica top plate show live non-predefined '
      'focal length, tapping active pill snaps back to stop, and Settings '
      'omits Pinch Zoom while normalizing legacy steppedStops to continuous',
      (tester) async {
        await tester.binding.setSurfaceSize(_phoneViewport);
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        final cameraService = _TrackingPinchCameraService(
          rollDir: locations.rollDir,
        );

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

        final container = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        controller.setAvailablePhysicalCameras(_flagshipThreeCameraArray);
        await tester.pump();

        final mainStop = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera(_mainCameraId)!;
        await controller.selectFocalStopWithRouting(mainStop);
        await tester.pumpAndSettle();

        // Pinch to 35mm (between 24mm and 48mm):
        const customFocalMm = 35.0;
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(customFocalMm / mainStop.framedFocalMm)
          ..endPinchZoom();
        await tester.pumpAndSettle();

        final pinchedState = container.read(filmicStudioControllerProvider);
        expect(
          pinchedState.effectiveLensFocalMm,
          closeTo(customFocalMm, _focalMatchEpsilon),
        );
        // Anchor pill `lens_pill_<mainFocal>` displays `35mm` live:
        final mainPillFinder =
            find.byKey(Key('lens_pill_${mainStop.focalLabel}'));
        expect(mainPillFinder, findsOneWidget);
        expect(
          find.descendant(of: mainPillFinder, matching: find.text('35mm')),
          findsOneWidget,
        );

        // Leica rangefinder top-plate engraving reflects 35mm + crop factor:
        final engraving = lensEngravingForStop(
          pinchedState.activeLensRoute,
          apertureFNumber: _mainApertureF,
        );
        expect(engraving, contains('35mm 1:1.8'));
        expect(engraving, contains('CROP'));
        expect(
          lensEngravingForStop(
            pinchedState.nativeStopForCamera(_teleCameraId),
            apertureFNumber: _teleApertureF,
          ),
          isNot(contains('CROP')),
        );

        // Tapping the anchor pill while at 35mm snaps cleanly back to mainStop!
        await tester.tap(mainPillFinder);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(mainStop.framedFocalMm, _focalMatchEpsilon),
        );
        expect(
          find.descendant(
            of: mainPillFinder,
            matching: find.text('${mainStop.focalLabel}mm'),
          ),
          findsOneWidget,
        );

        // Pinch again to 35mm, then open Settings and switch Pinch Zoom to `Lens Stops`:
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(customFocalMm / mainStop.framedFocalMm)
          ..endPinchZoom();
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(customFocalMm, _focalMatchEpsilon),
        );

        // Open Settings and verify the retired Pinch Zoom toggle is absent:
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();

        expect(
          find.byKey(const Key('pinch_zoom_mode_steppedStops')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('pinch_zoom_mode_continuous')),
          findsNothing,
        );

        // Even if legacy storage contains steppedStops, restarting a fresh
        // container normalizes pinch zoom to PinchZoomMode.continuous:
        final legacyStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: const FilmicBridgeService(),
        );
        await tester.runAsync(
          () => legacyStore.persistPinchZoomMode(PinchZoomMode.steppedStops),
        );
        final restarted = createTestContainer(locations: locations);
        addTearDown(restarted.dispose);
        expect(
          restarted.read(filmicStudioControllerProvider).pinchZoomMode,
          PinchZoomMode.continuous,
        );

        // Pinching by 1.12x smoothly adjusts focal length continuously:
        await controller.selectFocalStopWithRouting(mainStop);
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(1.12)
          ..endPinchZoom();
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(mainStop.framedFocalMm * 1.12, _focalMatchEpsilon),
        );
      },
    );

    test(
      'photo capture preserves arbitrary pinched focal length and mid-recording '
      'pinch honors supportsCameraSwitchWhileRecording',
      () async {
        final locations = createTestStorageLocations();
        final lockedRecCameraService = _TrackingPinchCameraService(
          rollDir: locations.rollDir,
          canSwitchWhileRecording: false,
        );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              lockedRecCameraService,
            ),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setAvailablePhysicalCameras(_flagshipThreeCameraArray);

        final mainStop = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera(_mainCameraId)!;
        await controller.selectFocalStopWithRouting(mainStop);

        // Capture a still photo at a freeform 37mm pinch zoom:
        const freeformFocalMm = 37.0;
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(freeformFocalMm / mainStop.framedFocalMm)
          ..endPinchZoom();
        await pumpEventQueue();
        await controller.triggerShutterCapture();

        final captured =
            container.read(filmicStudioControllerProvider).capturedRoll.first;
        expect(
            captured.lensFocalMm, closeTo(freeformFocalMm, _focalMatchEpsilon));
        expect(captured.lensLabel, '37mm');

        // Start video recording when supportsCameraSwitchWhileRecording == false:
        // pinching wider than main camera clamps to main camera native focal,
        // while pinching tighter crops digitally on the locked main camera.
        await controller.selectFocalStopWithRouting(mainStop);
        await controller.startVideoCapture();
        lockedRecCameraService.selectedCameraIds.clear();

        controller
          ..beginPinchZoom()
          ..updatePinchZoom(0.5);
        await pumpEventQueue();
        expect(lockedRecCameraService.selectedCameraIds, isEmpty);
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(mainStop.equivalentFocalMm, _focalMatchEpsilon),
        );

        controller
          ..updatePinchZoom(2.5)
          ..endPinchZoom();
        await pumpEventQueue();
        expect(lockedRecCameraService.selectedCameraIds, isEmpty);
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(mainStop.equivalentFocalMm * 2.5, _focalMatchEpsilon),
        );
        await controller.stopVideoCapture();
      },
    );
  });
}
