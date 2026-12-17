import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_linux_v4l2.dart';
import 'package:filmic/src/services/io_camera/desktop_ffmpeg_preview_stream.dart';
import 'package:filmic/src/services/io_camera/desktop_ffmpeg_video_encoder.dart';
import 'package:filmic/src/services/io_camera/io_video_recorder_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _binned12MpW = 4000;
const int _binned12MpH = 3000;
const int _max50MpW = 8160;
const int _max50MpH = 6120;
const int _previewW = 32;
const int _previewH = 24;
const int _rgbChannels = 3;
const int _orient90 = 90;
const int _framePumpDelayMs = 25;
const int _sustainStepMs = 500;
const int _dwellAdvanceSec = 3;
const String _camUwId = '3';
const String _camMainId = '2';
const String _camTeleId = '4';
const double _uwFocalMm = 2.2;
const double _uwSensorWMm = 4.95;
const double _uwSensorHMm = 3.71;
const double _uwEquivMm = 16.0;
const double _mainFocalMm = 6.8;
const double _mainSensorWMm = 10.2;
const double _mainSensorHMm = 7.65;
const double _mainEquivMm = 24.0;
const double _teleFocalMm = 19.0;
const double _teleSensorWMm = 6.58;
const double _teleSensorHMm = 4.93;
const double _teleEquivMm = 104.0;
const double _fixedDiopters = 0.0;
const double _mainMinDiopters = 10.2;
const double _macroUwDiopters = 20.0;
const double _teleMinDiopters = 1.25;
const double _teleNearFocusM = 0.82;
const double _teleFarExitM = 1.25;
const double _closeMainFocusM = 0.13;
const double _expectedTeleOnMainCrop = _teleEquivMm / _mainEquivMm;

Uint8List _makeSolidRgb(int w, int h, int r, int g, int b) {
  final out = Uint8List(w * h * _rgbChannels);
  for (var i = 0; i < out.length; i += _rgbChannels) {
    out[i] = r;
    out[i + 1] = g;
    out[i + 2] = b;
  }
  return out;
}

Map<String, Object?> _buildMultiLensCaps({
  required String activeCamId,
  required double uwMinDiopters,
  required bool includeTele,
  bool dualTier50Mp = false,
}) {
  final isFixedUw = activeCamId == _camUwId && uwMinDiopters <= 0.0;
  final activeMinDiopters = activeCamId == _camUwId
      ? uwMinDiopters
      : (activeCamId == _camTeleId ? _teleMinDiopters : _mainMinDiopters);
  return <String, Object?>{
    HardwareCameraKey.hasCameraHardware: true,
    HardwareCameraKey.supportsRawSensor: activeCamId == _camMainId,
    HardwareCameraKey.cameraId: '0',
    HardwareCameraKey.activePhysicalCameraId: activeCamId,
    HardwareCameraKey.deviceMake: 'TestPhone',
    HardwareCameraKey.deviceModel: 'MultiLens',
    HardwareCameraKey.cfaPattern: activeCamId == _camMainId ? 'RGGB' : 'NONE',
    HardwareCameraKey.sensorWidth: _binned12MpW,
    HardwareCameraKey.sensorHeight: _binned12MpH,
    HardwareCameraKey.maxSensorWidth: dualTier50Mp ? _max50MpW : 0,
    HardwareCameraKey.maxSensorHeight: dualTier50Mp ? _max50MpH : 0,
    HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
    HardwareCameraKey.sensorOrientationDegrees: _orient90,
    HardwareCameraKey.rawResolutionMode: dualTier50Mp
        ? RawResolutionMode.maximumResolution.wire
        : RawResolutionMode.standard.wire,
    HardwareCameraKey.supportsFocusRegions: !isFixedUw,
    HardwareCameraKey.supportsExposureRegions: true,
    HardwareCameraKey.supportsAeLock: true,
    HardwareCameraKey.supportsAfLock: !isFixedUw,
    HardwareCameraKey.supportsManualFocus: !isFixedUw,
    HardwareCameraKey.supportsFaceDetection: !isFixedUw,
    HardwareCameraKey.minFocusDistanceDiopters: activeMinDiopters,
    HardwareCameraKey.focusDistanceCalibration: isFixedUw
        ? FocusScaleCalibration.uncalibrated.wire
        : FocusScaleCalibration.calibrated.wire,
    HardwareCameraKey.physicalCameras: <Map<String, Object?>>[
      <String, Object?>{
        HardwareCameraKey.cameraId: _camUwId,
        HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
        HardwareCameraKey.focalLengthMm: _uwFocalMm,
        HardwareCameraKey.sensorWidthMm: _uwSensorWMm,
        HardwareCameraKey.sensorHeightMm: _uwSensorHMm,
        HardwareCameraKey.pixelWidth: _binned12MpW,
        HardwareCameraKey.pixelHeight: _binned12MpH,
        HardwareCameraKey.equivalentFocalMm: _uwEquivMm,
        HardwareCameraKey.apertureFNumber: 2.2,
        HardwareCameraKey.minFocusDistanceDiopters: uwMinDiopters,
      },
      <String, Object?>{
        HardwareCameraKey.cameraId: _camMainId,
        HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
        HardwareCameraKey.focalLengthMm: _mainFocalMm,
        HardwareCameraKey.sensorWidthMm: _mainSensorWMm,
        HardwareCameraKey.sensorHeightMm: _mainSensorHMm,
        HardwareCameraKey.pixelWidth: _binned12MpW,
        HardwareCameraKey.pixelHeight: _binned12MpH,
        HardwareCameraKey.equivalentFocalMm: _mainEquivMm,
        HardwareCameraKey.apertureFNumber: 1.7,
        HardwareCameraKey.minFocusDistanceDiopters: _mainMinDiopters,
      },
      if (includeTele)
        <String, Object?>{
          HardwareCameraKey.cameraId: _camTeleId,
          HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
          HardwareCameraKey.focalLengthMm: _teleFocalMm,
          HardwareCameraKey.sensorWidthMm: _teleSensorWMm,
          HardwareCameraKey.sensorHeightMm: _teleSensorHMm,
          HardwareCameraKey.pixelWidth: _binned12MpW,
          HardwareCameraKey.pixelHeight: _binned12MpH,
          HardwareCameraKey.equivalentFocalMm: _teleEquivMm,
          HardwareCameraKey.apertureFNumber: 3.05,
          HardwareCameraKey.minFocusDistanceDiopters: _teleMinDiopters,
        },
    ],
  };
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(installDefaultMockCameraChannel);

  group('S64.2a Cross-Phone Capabilities, Fixed-Focus Spot-AE & Auto Macro',
      () {
    test(
      'fixed-focus UW + AF main + periscope tele supports tele->main close-focus handoff, never switches to 0.0 D UW, and switches fixed-focus taps to spotMeterOnly',
      () async {
        TestWidgetsFlutterBinding.ensureInitialized();
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        var activeCamId = _camMainId;
        final selectedCams = <String>[];
        final zoomCalls = <double>[];
        var focusMeterCalls = 0;
        var now = DateTime.utc(2026, 11, 23, 12);

        messenger.setMockMethodCallHandler(channel, (call) async {
          switch (call.method) {
            case 'probeCapabilities':
              return _buildMultiLensCaps(
                activeCamId: activeCamId,
                uwMinDiopters: _fixedDiopters,
                includeTele: true,
              );
            case 'startLiveStream':
              return <String, Object?>{
                HardwareCameraKey.started: true,
                HardwareCameraKey.previewRenderMode:
                    PreviewRenderMode.engineFrameStream.wire,
              };
            case 'selectPhysicalCamera':
              final args = (call.arguments as Map).cast<String, Object?>();
              activeCamId = args[HardwareCameraArg.cameraId]! as String;
              selectedCams.add(activeCamId);
              return _buildMultiLensCaps(
                activeCamId: activeCamId,
                uwMinDiopters: _fixedDiopters,
                includeTele: true,
              );
            case 'setZoomFactor':
              final args = (call.arguments as Map).cast<String, Object?>();
              zoomCalls
                  .add((args[HardwareCameraArg.zoomFactor]! as num).toDouble());
              return true;
            case 'setFocusMeteringPoint':
              focusMeterCalls += 1;
              return true;
            case 'pollPreviewFrame':
              return null;
            default:
              return true;
          }
        });
        addTearDown(() => messenger.setMockMethodCallHandler(channel, null));

        final cam = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(cam.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(controllerOverride: cam),
            ),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.debugClockNow = () => now;
        await ctrl.connectLiveCamera();
        final initialState = container.read(filmicStudioControllerProvider);
        expect(initialState.canUseAutoMacroHandoff, isTrue);
        expect(initialState.autoMacroEnabled, isTrue);

        final rgb = _makeSolidRgb(_previewW, _previewH, 112, 118, 124);
        Future<void> pumpSettledFrames(String camId, double focusM) async {
          now = now.add(const Duration(seconds: _dwellAdvanceSec));
          for (var i = 0; i < 2; i++) {
            if (i > 0) {
              now = now.add(const Duration(milliseconds: _sustainStepMs));
            }
            cam.notifyDesktopFrameAvailable(
              CapturedRgbCameraFrame(
                width: _previewW,
                height: _previewH,
                rgbBytes: rgb,
                cameraId: camId,
                activePhysicalCameraId: camId,
                sensorFocusDistanceDiopters: 1.0 / focusM,
                hardwareAfState: HardwareAfState.passiveFocused,
              ),
            );
            await Future<void>.delayed(
              const Duration(milliseconds: _framePumpDelayMs),
            );
          }
        }

        // 1. Close focus on 24mm main NEVER switches to 0.0 D fixed-focus 16mm UW.
        selectedCams.clear();
        await pumpSettledFrames(_camMainId, _closeMainFocusM);
        expect(selectedCams, isEmpty);

        // 2. Selecting native 104mm tele and hitting its near-focus wall hands off to 24mm main (never 16mm UW).
        final teleStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere(
              (s) => s.physicalCameraId == _camTeleId && s.isNativeStop,
            );
        await ctrl.selectFocalStopWithRouting(teleStop);
        selectedCams.clear();
        await pumpSettledFrames(_camTeleId, _teleNearFocusM);
        expect(selectedCams, equals(<String>[_camMainId]));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(_expectedTeleOnMainCrop, 0.05),
        );
        expect(zoomCalls.last, closeTo(_expectedTeleOnMainCrop, 0.05));

        // 3. Returning past the Schmitt-trigger exit distance restores optical 104mm tele.
        await pumpSettledFrames(_camMainId, _teleFarExitM);
        expect(selectedCams, equals(<String>[_camMainId, _camTeleId]));

        // 4. Disabling Auto Macro prevents automatic close-focus switching.
        ctrl.setAutoMacroEnabled(false);
        selectedCams.clear();
        await pumpSettledFrames(_camTeleId, _teleNearFocusM);
        expect(selectedCams, isEmpty);
        expect(
          PersistedStudioSettings.fromJson(
            const PersistedStudioSettings(autoMacroEnabled: false).toJson(),
          ).autoMacroEnabled,
          isFalse,
        );

        // 5. Switching to fixed-focus 16mm UW clears AF tracking overlays and runs spot-AE hold on tap.
        await ctrl.setAfTrackingMode(AfTrackingMode.faceAndObject);
        final uwStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere(
              (s) => s.physicalCameraId == _camUwId && s.isNativeStop,
            );
        await ctrl.selectFocalStopWithRouting(uwStop);
        final uwState = container.read(filmicStudioControllerProvider);
        expect(uwState.canTapToFocus, isFalse);
        expect(uwState.canTapToMeterExposure, isTrue);
        expect(uwState.canControlManualFocus, isFalse);
        expect(uwState.focusExposureHud.trackedSubject, isNull);

        focusMeterCalls = 0;
        await ctrl.tapFocusAndMeterAt(const Offset(0.35, 0.45));
        final afterTap = container.read(filmicStudioControllerProvider);
        expect(focusMeterCalls, equals(1));
        expect(afterTap.focusExposureHud.spotMeterOnly, isTrue);
        expect(afterTap.focusExposureHud.afLocked, isFalse);
        expect(afterTap.focusExposureHud.afFailed, isFalse);
        expect(
          afterTap.focusExposureHud.hardwareAfState,
          HardwareAfState.inactive,
        );
      },
    );

    testWidgets(
      'Settings hides duplicate 12 MP resolution & unsupported Auto Macro on single-tier fixed-UW phone, and shows Max (50 MP) + Auto Macro on macro-AF 50 MP phone',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        var dualTier50Mp = false;
        var uwDiopters = _fixedDiopters;

        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == 'probeCapabilities') {
            return _buildMultiLensCaps(
              activeCamId: _camMainId,
              uwMinDiopters: uwDiopters,
              includeTele: false,
              dualTier50Mp: dualTier50Mp,
            );
          }
          if (call.method == 'startLiveStream') {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.engineFrameStream.wire,
            };
          }
          return true;
        });
        addTearDown(() => messenger.setMockMethodCallHandler(channel, null));

        final cam = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(cam.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(controllerOverride: cam),
            ),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.connectLiveCamera();
        ctrl.selectWorkspace(WorkspaceTab.diagnostics);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(body: DiagnosticsWorkspace()),
            ),
          ),
        );
        await tester.pump();

        // Single-tier 12 MP + fixed-focus UW (no tele): no duplicate Resolution row, no Auto Macro row.
        expect(
          container.read(filmicStudioControllerProvider).canUseAutoMacroHandoff,
          isFalse,
        );
        expect(
          find.byKey(FilmicSettingsKeys.outputResolution('native')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.outputResolution('mp12')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.settingsAutoMacroToggle),
          findsNothing,
        );

        // Upgrade to dual-tier 50 MP + 20 D macro-AF ultrawide: shows Max (50 MP) | Native (12 MP) and Auto Macro.
        dualTier50Mp = true;
        uwDiopters = _macroUwDiopters;
        await ctrl.connectLiveCamera();
        await tester.pump();

        expect(
          container.read(filmicStudioControllerProvider).canUseAutoMacroHandoff,
          isTrue,
        );
        expect(
          find.byKey(FilmicSettingsKeys.outputResolutionMaxSensor),
          findsOneWidget,
        );
        expect(find.text('Max (50 MP)'), findsOneWidget);
        expect(find.text('Native (12 MP)'), findsOneWidget);
        expect(
          find.byKey(FilmicSettingsKeys.outputResolution('mp12')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.settingsAutoMacroToggle),
          findsOneWidget,
        );

        cam.stopVideoStream();
        await tester.pump(const Duration(milliseconds: 50));
      },
    );

    test(
      'FilmRecipe.copyWith preserves all 9 optics, HDR headroom, and default offset fields',
      () {
        const bridge = FilmicBridgeService();
        final base = bridge.loadFilmStockCatalog().first.recipe;
        final rebuilt = base.copyWith(
          tonerIntensity: 0.3,
          defaultExposureEv: 0.42,
          awbShiftKelvin: -320.0,
          awbShiftTint: 6.5,
          defringeAmount: 0.75,
          moireSuppression: 0.6,
          diffusionAmount: 0.35,
          dehazeAmount: 0.25,
          hdrHeadroom: 1.4,
          lensCorrection: LensCorrectionMode.off,
        );
        expect(rebuilt.defaultExposureEv, closeTo(0.42, 1e-5));
        expect(rebuilt.awbShiftKelvin, closeTo(-320.0, 1e-4));
        expect(rebuilt.awbShiftTint, closeTo(6.5, 1e-4));
        expect(rebuilt.defringeAmount, closeTo(0.75, 1e-5));
        expect(rebuilt.moireSuppression, closeTo(0.6, 1e-5));
        expect(rebuilt.diffusionAmount, closeTo(0.35, 1e-5));
        expect(rebuilt.dehazeAmount, closeTo(0.25, 1e-5));
        expect(rebuilt.hdrHeadroom, closeTo(1.4, 1e-5));
        expect(rebuilt.lensCorrection, LensCorrectionMode.off);
        expect(rebuilt.tonerIntensity, closeTo(0.3, 1e-5));
      },
    );
  });

  group('S64.2a Linux V4L2 Control Probing & Real Desktop H.264 MP4 Recording',
      () {
    test(
      'LinuxV4l2Camera.probe reports honest JPEG-only capabilities gated by v4l2-ctl --list-ctrls',
      () async {
        LinuxV4l2Camera.resetGuardrailsForTesting();
        const infoOut = '''
Driver Info:
	Driver name   : uvcvideo
	Card type     : USB Pro Webcam
	Bus info      : usb-0000:00:14.0-1
	Device Caps   : 0x04200001
		Video Capture
		Streaming
''';
        const fmtOut = '''
ioctl: VIDIOC_ENUM_FMT
	[0]: 'MJPG' (Motion-JPEG, compressed)
		Size: Discrete 1920x1080
			Interval: Discrete 0.033s (30.000 fps)
	[1]: 'RG10' (10-bit Bayer RGRG/GBGB)
		Size: Discrete 1920x1080
''';
        const fullCtrls = '''
User Controls
                     auto_exposure 0x009a0901 (menu)   : min=0 max=3 default=3 value=3
                auto_exposure_bias 0x009a0913 (intmenu): min=-2000 max=2000 step=500 default=0 value=0
            exposure_time_absolute 0x009a0902 (int)    : min=5 max=5000 step=1 default=156 value=156 flags=inactive
                    focus_absolute 0x009a090a (int)    : min=10 max=510 step=5 default=10 value=10 flags=inactive
        focus_automatic_continuous 0x009a090c (bool)   : default=1 value=1
''';
        var ctrlsOut = fullCtrls;
        final setCtrlSpecs = <String>[];
        final cam = LinuxV4l2Camera(
          '/dev/video0',
          processRunner: (exe, args, {required timeout}) async {
            if (args.contains('--info')) {
              return ProcessResult(1, 0, infoOut, '');
            }
            if (args.contains('--list-formats-ext')) {
              return ProcessResult(1, 0, fmtOut, '');
            }
            if (args.contains('--list-ctrls')) {
              return ProcessResult(1, 0, ctrlsOut, '');
            }
            for (final arg in args) {
              if (arg.startsWith('--set-ctrl=')) {
                setCtrlSpecs.add(arg);
              }
            }
            return ProcessResult(1, 0, '', '');
          },
        );

        final caps = await cam.probe();
        expect(caps.hasCameraHardware, isTrue);
        expect(caps.supportsRawSensor, isFalse);
        expect(caps.supportsFocusRegions, isFalse);
        expect(caps.supportsExposureRegions, isFalse);
        expect(caps.supportsFaceDetection, isFalse);
        expect(caps.supportedLogSource, HardwareLogSource.none);
        expect(caps.supports10BitHdrEncode, isFalse);
        expect(caps.supportsAeLock, isTrue);
        expect(caps.supportsAfLock, isTrue);
        expect(caps.supportsManualFocus, isTrue);
        expect(caps.exposureCompensationRangeStops.minEv, closeTo(-2.0, 1e-4));
        expect(caps.exposureCompensationRangeStops.maxEv, closeTo(2.0, 1e-4));
        expect(caps.exposureTimeRangeNs.isSupported, isTrue);
        expect(caps.isoRange.isSupported, isFalse);

        // setManualFocus scales across the real probed focus_absolute range (10..510 -> midpoint 260):
        await cam.setManualFocus(0.5);
        expect(
          setCtrlSpecs.last,
          equals('--set-ctrl=focus_automatic_continuous=0,focus_absolute=260'),
        );

        // Fixed-focus UVC webcam with no focus/exposure controls reports false honestly:
        ctrlsOut =
            'brightness 0x00980900 (int) : min=0 max=255 step=1 value=128';
        final basicCaps = await cam.probe();
        expect(basicCaps.supportsAeLock, isFalse);
        expect(basicCaps.supportsAfLock, isFalse);
        expect(basicCaps.supportsManualFocus, isFalse);
        expect(basicCaps.minFocusDistanceDiopters, equals(0.0));
        expect(basicCaps.exposureCompensationRangeStops.isSupported, isFalse);
        expect(basicCaps.exposureTimeRangeNs.isSupported, isFalse);
      },
    );

    test(
      'IoVideoRecorderService encodes a real playable H.264 MP4 clip on Linux and DesktopProcessRunner reaps timed-out subprocesses',
      () async {
        if (!Platform.isLinux) {
          return;
        }
        // Timeout termination check against a hanging subprocess:
        await expectLater(
          DesktopProcessRunner.runWithTermination(
            'sleep',
            const <String>['30'],
            timeout: const Duration(milliseconds: 80),
          ),
          throwsA(isA<TimeoutException>()),
        );

        final ffmpegCheck =
            await Process.run('which', const <String>['ffmpeg']);
        if (ffmpegCheck.exitCode != 0) {
          return;
        }

        final tempDir =
            await Directory.systemTemp.createTemp('filmic_desktop_mp4_');
        addTearDown(() => tempDir.deleteSync(recursive: true));

        const frameW = 160;
        const frameH = 120;
        CapturedRgbCameraFrame? latestFrame = CapturedRgbCameraFrame(
          width: frameW,
          height: frameH,
          rgbBytes: _makeSolidRgb(frameW, frameH, 180, 90, 45),
        );
        final recorder = IoVideoRecorderService(
          invokeRaw: (_, __) async => null,
          invokeMap: (_, __) async => const <Object?, Object?>{},
          resolveCaptureCacheDir: () async => tempDir,
          grabCurrentRgbFrame: () => latestFrame,
          forceDesktopFfmpegEncoder: true,
        );

        final started = await recorder.startVideoRecording(
          request: const VideoRecordingRequest(
            resolution: VideoResolutionPreset.hd720p,
            fps: VideoFrameRate.fps24,
            orientationDegrees: 0,
            record10BitLog: false,
            enableAudio: false,
            recipeJson: '{"name":"Test"}',
          ),
          isStreaming: true,
          capabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            deviceMake: 'Linux V4L2',
            deviceModel: 'Test Cam',
            cfaPattern: 'NONE',
            sensorWidth: frameW,
            sensorHeight: frameH,
            lensFacing: CameraLensFacing.external,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
          ),
          platform: HostCameraPlatform.linux,
          driverOverride: null,
        );
        expect(started, isTrue);

        for (var i = 0; i < 6; i++) {
          latestFrame = CapturedRgbCameraFrame(
            width: frameW,
            height: frameH,
            rgbBytes: _makeSolidRgb(frameW, frameH, 40 + i * 30, 110, 170),
          );
          await recorder.ingestDesktopVideoFrame(latestFrame);
        }

        final clip = await recorder.stopVideoRecording(
          platform: HostCameraPlatform.linux,
          driverOverride: null,
        );
        final mp4File = File(clip.videoFilePath);
        expect(mp4File.existsSync(), isTrue);
        expect(mp4File.lengthSync(), greaterThan(512));
        expect(clip.is10BitLog, isFalse);
        expect(clip.logSource, HardwareLogSource.none);
        expect(clip.xmpSidecarPath, isNotNull);
        expect(File(clip.xmpSidecarPath!).existsSync(), isTrue);
        expect(clip.posterBmpBytes, isNotEmpty);

        // Decode the recorded MP4 with ffmpeg to prove it is a genuine playable H.264 stream (never a stub):
        final decodeRes = await DesktopProcessRunner.runWithTermination(
          DesktopFfmpegVideoEncoder.defaultFfmpegExecutable,
          <String>[
            '-v',
            'error',
            '-i',
            clip.videoFilePath,
            '-frames:v',
            '1',
            '-f',
            'rawvideo',
            '-pix_fmt',
            'rgb24',
            'pipe:1',
          ],
          timeout: const Duration(seconds: 10),
          binaryStdout: true,
        );
        expect(decodeRes.exitCode, equals(0), reason: '${decodeRes.stderr}');
        final decodedRgb = decodeRes.stdout as Uint8List;
        expect(
          decodedRgb.length,
          equals(clip.width * clip.height * _rgbChannels),
        );
      },
    );
  });
}
