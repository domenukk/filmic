import 'dart:io';

import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  const channel = MethodChannel(HardwareCameraChannelName.methods);

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    installDefaultMockCameraChannel();
  });

  group('AF Subject Tracking (Face Priority, Object Tracking & Face+Object)', () {
    test(
      'FilmicStudioController cycles AfTrackingMode and locks onto portrait/object subjects',
      () async {
        final container = createTestContainer();
        container.read(filmicStudioControllerProvider);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        controller.selectScenePreset(SyntheticScenePreset.goldenHourPortrait);

        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .afTrackingMode,
          AfTrackingMode.off,
        );

        // Cycle to FacePriority: should lock onto the portrait face in portraitStudio.
        await controller.cycleAfTrackingMode();
        var state = container.read(filmicStudioControllerProvider);
        expect(
          state.focusExposureHud.afTrackingMode,
          AfTrackingMode.facePriority,
        );
        expect(state.focusExposureHud.trackedSubject, isNotNull);
        expect(state.focusExposureHud.trackedSubject!.trackingLocked, isTrue);
        expect(
          state.focusExposureHud.trackedSubject!.subjectKind,
          TrackedSubjectKind.face,
        );

        // Cycle to ObjectTracking and tap a target region.
        await controller.cycleAfTrackingMode();
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.focusExposureHud.afTrackingMode,
          AfTrackingMode.objectTracking,
        );
        await controller.tapFocusAndMeterAt(const Offset(0.62, 0.54));
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.focusExposureHud.trackingAnchorNormalized,
          const Offset(0.62, 0.54),
        );
        expect(state.focusExposureHud.trackedSubject, isNotNull);
        expect(state.focusExposureHud.trackedSubject!.trackingLocked, isTrue);
        expect(
          state.focusExposureHud.trackedSubject!.subjectKind,
          TrackedSubjectKind.object,
        );

        // Cycle to FaceAndObject.
        await controller.cycleAfTrackingMode();
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.focusExposureHud.afTrackingMode,
          AfTrackingMode.faceAndObject,
        );
        expect(state.focusExposureHud.trackedSubject, isNotNull);
        expect(state.focusExposureHud.trackedSubject!.trackingLocked, isTrue);

        // Cycle back to Off: clears trackedSubject and trackingAnchorNormalized.
        await controller.cycleAfTrackingMode();
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.afTrackingMode, AfTrackingMode.off);
        expect(state.focusExposureHud.trackedSubject, isNull);
        expect(state.focusExposureHud.trackingAnchorNormalized, isNull);
      },
    );

    testWidgets(
      'FocusExposureHudOverlay renders FACE AF and TRACK AF bounding box and badge when tracking is locked',
      (tester) async {
        final faceHud = FocusExposureHudState(
          afTrackingMode: AfTrackingMode.facePriority,
          trackedSubject: const AfTrackingUpdate(
            mode: AfTrackingMode.facePriority,
            subjectKind: TrackedSubjectKind.face,
            trackingLocked: true,
            centerXNorm: 0.50,
            centerYNorm: 0.42,
            widthNorm: 0.26,
            heightNorm: 0.32,
            confidence: 0.92,
            estimatedDistanceM: 1.4,
          ),
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 360,
                height: 480,
                child: FocusExposureHudOverlay(
                  hudState: faceHud,
                  previewBmpBytes: Uint8List(0),
                  onTapFocusAndMeter: (_, _) {},
                  onDragEvThirdStops: (_) {},
                  onLongPressAeAfLock: (_) {},
                  onPinchScale: (_) {},
                  onToggleLoupeMagnification: () {},
                  onSnapHyperfocal: () {},
                ),
              ),
            ),
          ),
        );

        expect(
          find.byKey(const Key('viewfinder_tracked_subject_box')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('viewfinder_tracked_subject_badge')),
          findsOneWidget,
        );
        expect(find.textContaining('FACE AF · 1.4 m'), findsOneWidget);

        final objectHud = faceHud.copyWith(
          afTrackingMode: AfTrackingMode.objectTracking,
          trackedSubject: const AfTrackingUpdate(
            mode: AfTrackingMode.objectTracking,
            subjectKind: TrackedSubjectKind.object,
            trackingLocked: true,
            centerXNorm: 0.65,
            centerYNorm: 0.55,
            widthNorm: 0.22,
            heightNorm: 0.22,
            confidence: 0.85,
            estimatedDistanceM: 2.1,
          ),
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 360,
                height: 480,
                child: FocusExposureHudOverlay(
                  hudState: objectHud,
                  previewBmpBytes: Uint8List(0),
                  onTapFocusAndMeter: (_, _) {},
                  onDragEvThirdStops: (_) {},
                  onLongPressAeAfLock: (_) {},
                  onPinchScale: (_) {},
                  onToggleLoupeMagnification: () {},
                  onSnapHyperfocal: () {},
                ),
              ),
            ),
          ),
        );

        expect(
          find.byKey(const Key('viewfinder_tracked_subject_box')),
          findsOneWidget,
        );
        expect(find.textContaining('TRACK AF · 2.1 m'), findsOneWidget);
      },
    );

    test(
      'macOS AVFoundation controlStateMap responses and iOS continuousTracking are handled across MethodChannel',
      () async {
        final recordedCalls = <MethodCall>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              recordedCalls.add(call);
              if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
                return <String, Object?>{
                  HardwareCameraKey.hasCameraHardware: true,
                  HardwareCameraKey.supportsRawSensor: false,
                  HardwareCameraKey.cameraId: 'mac-continuity-cam',
                  HardwareCameraKey.deviceMake: 'Apple',
                  HardwareCameraKey.deviceModel: 'Continuity Camera',
                  HardwareCameraKey.cfaPattern: 'NONE',
                  HardwareCameraKey.sensorWidth: 4032,
                  HardwareCameraKey.sensorHeight: 3024,
                  HardwareCameraKey.lensFacing: 'back',
                  HardwareCameraKey.sensorOrientationDegrees: 0,
                  HardwareCameraKey.rawResolutionMode: 'none',
                  HardwareCameraKey.supportsFocusRegions: true,
                  HardwareCameraKey.supportsExposureRegions: true,
                  HardwareCameraKey.supportsAeLock: true,
                  HardwareCameraKey.supportsAfLock: true,
                  HardwareCameraKey.supportsManualFocus: true,
                  HardwareCameraKey.supportsFaceDetection: true,
                };
              }
              // macOS MacCameraSession returns a controlStateMap dictionary with 'applied': true
              return <String, Object?>{
                'applied': true,
                'focusDistanceM': 1.2,
                'exposureBiasEv': 0.33,
                'aeAfLocked': false,
              };
            });

        final macCamera = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.macos,
        );
        addTearDown(macCamera.dispose);

        final caps = await macCamera.probeCapabilities();
        expect(caps.hasCameraHardware, isTrue);
        expect(caps.supportsFaceDetection, isTrue);
        expect(caps.supportsFocusRegions, isTrue);

        final focusApplied = await macCamera.setFocusMeteringPoint(
          normX: 0.42,
          normY: 0.38,
          sensorLeft: 1200,
          sensorTop: 900,
          sensorRight: 1800,
          sensorBottom: 1500,
          continuousTracking: true,
        );
        expect(focusApplied, isTrue);

        final evApplied = await macCamera.setExposureBias(0.67);
        expect(evApplied, isTrue);

        final lockApplied = await macCamera.setAeAfLock(locked: true);
        expect(lockApplied, isTrue);

        final mfApplied = await macCamera.setManualFocus(
          focusDioptersOrNorm: 0.8,
        );
        expect(mfApplied, isTrue);

        final meApplied = await macCamera.setManualExposure(
          exposureTimeNs: 8000000,
          iso: 200,
        );
        expect(meApplied, isTrue);

        final focusCall = recordedCalls.firstWhere(
          (c) => c.method == HardwareCameraMethod.setFocusMeteringPoint.wire,
        );
        final focusArgs = focusCall.arguments as Map<Object?, Object?>;
        expect(focusArgs[HardwareCameraArg.continuousTracking], isTrue);
        expect(focusArgs[HardwareCameraArg.normX], closeTo(0.42, 1e-6));
        expect(focusArgs[HardwareCameraArg.normY], closeTo(0.38, 1e-6));
      },
    );

    test(
      'Windows DirectShow / Media Foundation device discovery, capabilities, continuous AF tracking, and video recording',
      () async {
        const sampleDeviceListOutput = '''
[dshow @ 000001] DirectShow video devices (some may be both video and audio devices)
[dshow @ 000001]  "Integrated Studio Webcam" (video)
[dshow @ 000001]     Alternative name "@device_pnp_\\\\?\\usb#vid_046d&pid_085e"
[dshow @ 000001]  "External Pro Capture Card" (video)
[dshow @ 000001] DirectShow audio devices
[dshow @ 000001]  "Studio Microphone" (audio)
''';
        const sampleOptionsOutput = '''
[dshow @ 000001] DirectShow video device options (from video devices)
[dshow @ 000001]  Pin "Capture" (alternative pin name "0")
[dshow @ 000001]   vcodec=mjpeg  min s=640x480 fps=15 max s=1920x1080 fps=60
[dshow @ 000001]   pixel_format=yuyv422  min s=320x240 fps=30 max s=1280x720 fps=30
''';

        final parsedDevices = parseWindowsDshowDeviceList(
          sampleDeviceListOutput,
        );
        expect(parsedDevices.length, 2);
        expect(parsedDevices[0].friendlyName, 'Integrated Studio Webcam');
        expect(parsedDevices[0].alternativeName, contains('vid_046d'));
        expect(parsedDevices[1].friendlyName, 'External Pro Capture Card');

        final parsedOptions = parseWindowsDshowOptions(sampleOptionsOutput);
        expect(parsedOptions.length, 2);
        expect(parsedOptions[0].codecOrPixelFormat, 'mjpeg');
        expect(parsedOptions[0].width, 1920);
        expect(parsedOptions[0].height, 1080);
        expect(parsedOptions[0].maxFps, 60.0);

        final tempDir = await Directory.systemTemp.createTemp(
          'filmic_win_test_',
        );
        addTearDown(() async {
          if (tempDir.existsSync()) {
            await tempDir.delete(recursive: true);
          }
        });

        Future<ProcessResult> fakeWindowsRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_devices')) {
            return ProcessResult(1, 0, '', sampleDeviceListOutput);
          }
          if (arguments.contains('-list_options')) {
            return ProcessResult(1, 0, '', sampleOptionsOutput);
          }
          if (arguments.contains('pipe:1')) {
            final fakeRgb = Uint8List(320 * 240 * 3)
              ..fillRange(0, 320 * 240 * 3, 128);
            return ProcessResult(1, 0, fakeRgb, '');
          }
          final outPath = arguments.last;
          File(outPath)
            ..createSync(recursive: true)
            ..writeAsBytesSync(<int>[0xFF, 0xD8, 0xFF, 0xD9]);
          return ProcessResult(1, 0, '', '');
        }

        final winController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.windows,
          captureCacheDirOverride: tempDir,
          windowsProcessRunnerOverride: fakeWindowsRunner,
        );
        addTearDown(winController.dispose);

        final caps = await winController.probeCapabilities();
        expect(caps.hasCameraHardware, isTrue);
        expect(caps.deviceMake, WindowsCameraDevice.deviceMake);
        expect(caps.deviceModel, 'Integrated Studio Webcam');
        expect(caps.sensorWidth, 1920);
        expect(caps.sensorHeight, 1080);
        expect(caps.supportsFocusRegions, isFalse);
        expect(caps.supportsExposureRegions, isFalse);
        expect(caps.supportsAeLock, isFalse);
        expect(caps.supportsAfLock, isFalse);
        expect(caps.supportsManualFocus, isFalse);
        expect(caps.supportsFaceDetection, isFalse);
        expect(caps.physicalCameras.length, 2);

        final streamStarted = await winController.startVideoStream(
          targetWidth: 320,
          targetHeight: 240,
        );
        expect(streamStarted, isTrue);
        expect(winController.isStreaming, isTrue);

        final focusOk = await winController.setFocusMeteringPoint(
          normX: 0.60,
          normY: 0.45,
          sensorLeft: 900,
          sensorTop: 400,
          sensorRight: 1300,
          sensorBottom: 600,
          continuousTracking: true,
        );
        expect(focusOk, isFalse);
        expect(await winController.setExposureBias(0.5), isFalse);
        expect(await winController.setAeAfLock(locked: true), isFalse);
        expect(
          await winController.setManualFocus(focusDioptersOrNorm: 0.75),
          isFalse,
        );
        expect(
          await winController.setManualExposure(
            exposureTimeNs: 8000000,
            iso: 200,
          ),
          isFalse,
        );

        final recStarted = await winController.startVideoRecording(
          const VideoRecordingRequest(
            resolution: VideoResolutionPreset.fhd1080p,
            fps: VideoFrameRate.fps24,
            orientationDegrees: 0,
            record10BitLog: false,
          ),
        );
        expect(recStarted, isTrue);
        expect(winController.isRecordingVideo, isTrue);
        final recordedClip = await winController.stopVideoRecording();
        expect(File(recordedClip.videoFilePath).existsSync(), isTrue);

        final switched = await winController.switchCamera();
        expect(switched, isTrue);
        expect(
          winController.capabilities.cameraId,
          'External Pro Capture Card',
        );
        expect(winController.capabilities.physicalCameras.length, 2);

        // DirectShow webcams report honest 8-bit SDR capabilities and refuse fake 10-bit Log:
        expect(
          winController.capabilities.supportedLogSource,
          HardwareLogSource.none,
        );
        expect(winController.capabilities.supports10BitHdrEncode, isFalse);
        await expectLater(
          winController.startVideoRecording(
            const VideoRecordingRequest(
              resolution: VideoResolutionPreset.hd720p,
              fps: VideoFrameRate.fps24,
              orientationDegrees: 0,
              record10BitLog: true,
              logSource: HardwareLogSource.filmicLogFromRaw,
            ),
          ),
          throwsStateError,
        );

        // Verify 1-camera desktop Selfie mode toggle (front <-> back):
        const singleDeviceListOutput = '''
[dshow @ 000001] DirectShow video devices (some may be both video and audio devices)
[dshow @ 000001]  "Solo Studio Webcam" (video)
''';
        final singleWinController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.windows,
          captureCacheDirOverride: tempDir,
          windowsProcessRunnerOverride:
              (executable, arguments, {required timeout}) async {
                if (arguments.contains('-list_devices')) {
                  return ProcessResult(1, 0, '', singleDeviceListOutput);
                }
                return fakeWindowsRunner(
                  executable,
                  arguments,
                  timeout: timeout,
                );
              },
        );
        addTearDown(singleWinController.dispose);
        final singleCaps = await singleWinController.probeCapabilities();
        expect(singleCaps.lensFacing, CameraLensFacing.external);
        final flippedToFront = await singleWinController.switchCamera();
        expect(flippedToFront, isTrue);
        expect(
          singleWinController.capabilities.lensFacing,
          CameraLensFacing.front,
        );
        final flippedToBack = await singleWinController.switchCamera();
        expect(flippedToBack, isTrue);
        expect(
          singleWinController.capabilities.lensFacing,
          CameraLensFacing.back,
        );
      },
    );

    testWidgets(
      'FocusExposureHudOverlay follows single-mirror screen-space [0..1] contract on front selfie camera',
      (tester) async {
        const hudState = FocusExposureHudState(
          focusReticleNormalized: Offset(0.30, 0.40),
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 400,
                height: 300,
                child: FocusExposureHudOverlay(
                  hudState: hudState,
                  previewBmpBytes: Uint8List(0),
                  lensFacing: CameraLensFacing.front,
                  onTapFocusAndMeter: (_, _) {},
                  onDragEvThirdStops: (_) {},
                  onLongPressAeAfLock: (_) {},
                  onPinchScale: (_) {},
                  onToggleLoupeMagnification: () {},
                  onSnapHyperfocal: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final reticleFinder = find.byKey(const Key('viewfinder_focus_reticle'));
        expect(reticleFinder, findsOneWidget);
        final reticleCenter = tester.getCenter(reticleFinder);
        // Single-Mirror Contract (`AF-02`): `focusReticleNormalized` is canonical screen-space `[0..1]`,
        // so `0.30` on a `400px` canvas renders directly at `120px` (zero double-mirroring!).
        expect(reticleCenter.dx, closeTo(120.0, 2.0));
      },
    );

    test(
      'Calibration Bench scene preset switch re-evaluates AF subject tracking immediately',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await controller.setAfTrackingMode(AfTrackingMode.faceAndObject);

        controller.selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
        for (var i = 0; i < 50; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 10));
          if (container
                  .read(filmicStudioControllerProvider)
                  .focusExposureHud
                  .trackedSubject
                  ?.trackingLocked ==
              true) {
            break;
          }
        }
        var state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.trackedSubject, isNotNull);
        expect(state.focusExposureHud.trackedSubject!.trackingLocked, isTrue);

        controller.selectScenePreset(SyntheticScenePreset.neonNightStreet);
        for (var i = 0; i < 50; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 10));
          if (container
                  .read(filmicStudioControllerProvider)
                  .focusExposureHud
                  .trackedSubject
                  ?.trackingLocked ==
              true) {
            break;
          }
        }
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.trackedSubject, isNotNull);
        expect(state.focusExposureHud.trackedSubject!.trackingLocked, isTrue);
      },
    );

    test(
      'Smart default autofocus picks up faces or defaults to middle (0.5, 0.5) when no specific focus point is selected',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await controller.setAfTrackingMode(AfTrackingMode.off);

        // 1. Portrait scene with no tap reticle and AfTrackingMode.off ->
        // smart default picks up the portrait face region while keeping the
        // visible yellow tracking box hidden (`trackedSubject == null`).
        controller.selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
        for (var i = 0; i < 50; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 10));
          final region = container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .lastMappedSensorRegion;
          if (region != null && (region.normY - 0.5).abs() > 0.01) {
            break;
          }
        }
        var state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
        expect(state.focusExposureHud.trackedSubject, isNull);
        expect(state.focusExposureHud.lastMappedSensorRegion, isNotNull);
        expect(
          state.focusExposureHud.lastMappedSensorRegion!.normY,
          lessThan(0.49),
        );

        // Enabling Face Priority locks the visible trackedSubject on the portrait face.
        await controller.setAfTrackingMode(AfTrackingMode.facePriority);
        for (var i = 0; i < 50; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 10));
          if (container
                  .read(filmicStudioControllerProvider)
                  .focusExposureHud
                  .trackedSubject
                  ?.trackingLocked ==
              true) {
            break;
          }
        }
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.trackedSubject, isNotNull);
        expect(state.focusExposureHud.trackedSubject!.trackingLocked, isTrue);
        expect(
          state.focusExposureHud.trackedSubject!.subjectKind,
          TrackedSubjectKind.face,
        );

        // 2. Non-portrait scene with no tap reticle and AfTrackingMode.off ->
        // smart default centers on middle (0.5, 0.5).
        await controller.setAfTrackingMode(AfTrackingMode.off);
        controller.selectScenePreset(
          SyntheticScenePreset.highContrastArchitecture,
        );
        for (var i = 0; i < 50; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 10));
          final hud = container
              .read(filmicStudioControllerProvider)
              .focusExposureHud;
          if (hud.trackedSubject == null &&
              hud.lastMappedSensorRegion != null &&
              (hud.lastMappedSensorRegion!.normY - 0.5).abs() < 1e-4) {
            break;
          }
        }
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
        expect(state.focusExposureHud.trackedSubject, isNull);
        expect(state.focusExposureHud.lastMappedSensorRegion, isNotNull);
        expect(
          state.focusExposureHud.lastMappedSensorRegion!.normX,
          closeTo(0.5, 1e-4),
        );
        expect(
          state.focusExposureHud.lastMappedSensorRegion!.normY,
          closeTo(0.5, 1e-4),
        );

        // 3. prepareShutterHalfPress() and clearTapFocusReticle() map smart default focus via Rust.
        controller.prepareShutterHalfPress();
        await controller.clearTapFocusReticle();
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
      },
    );
  });
}
