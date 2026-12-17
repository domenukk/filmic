import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:filmic/src/features/viewfinder/shutter_release_assembly.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _sensorWidth = 4000;
const int _sensorHeight = 3000;
const int _previewWidth = 64;
const int _previewHeight = 48;
const int _rgbChannels = 3;
const int _lumaFillByte = 120;
const int _clipWidth = 1920;
const int _clipHeight = 1080;
const int _clipFps = 30;
const int _clipDurationMs = 3000;
const int _sensorOrientationDeg = 90;
const double _deckHeight = 124.0;
const double _contactStripHeight = 76.0;
const double _maxSingleLineReadoutHeight = 24.0;
const double _sampleAwbShiftK = -160.0;
const double _minAwbShiftK = -1000.0;
const double _maxAwbShiftK = 1000.0;
const Size _phoneViewport = Size(430, 932);
const Size _closedFoldCoverViewport = Size(411, 797);
const String _awbShiftLabel = 'AWB Shift';
const String _awbShiftReadout = 'AWB -160K';
const String _clipFileName = 'VID-SYNC.mp4';
const String _testDeviceMake = 'TestCameraVendor';
const String _testDeviceModel = 'TestCameraModel';
const String _testCameraId = '0';
const String _testCfaPattern = 'RGGB';
final Uint8List _minimalMp4Bytes = Uint8List.fromList(<int>[0, 0, 0, 1]);

CapturedRgbCameraFrame _sampleRgbFrame() => CapturedRgbCameraFrame(
      width: _previewWidth,
      height: _previewHeight,
      rgbBytes: Uint8List.fromList(
        List<int>.filled(
          _previewWidth * _previewHeight * _rgbChannels,
          _lumaFillByte,
        ),
      ),
    );

HardwareCameraCapabilities _cameraCaps({
  required bool canSwitchWhileRecording,
  required bool canShootStillWhileRecording,
}) =>
    HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      deviceMake: _testDeviceMake,
      deviceModel: _testDeviceModel,
      cfaPattern: _testCfaPattern,
      sensorWidth: _sensorWidth,
      sensorHeight: _sensorHeight,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.standard,
      cameraId: _testCameraId,
      supportedLogSource: HardwareLogSource.hlg10,
      supports10BitHdrEncode: true,
      supportsCameraSwitchWhileRecording: canSwitchWhileRecording,
      supportsStillCaptureWhileRecording: canShootStillWhileRecording,
    );

class _StaticPreviewCameraDriver implements HardwareCameraDriver {
  _StaticPreviewCameraDriver({
    required this.initialCaps,
    required this.sampleFrame,
  });

  final HardwareCameraCapabilities initialCaps;
  final CapturedRgbCameraFrame sampleFrame;
  final StreamController<CapturedRgbCameraFrame> _previewController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      initialCaps;

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => sampleFrame;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi((controller) {
        controller.add(sampleFrame);
        final sub = _previewController.stream.listen(
          controller.add,
          onError: controller.addError,
          onDone: controller.close,
        );
        controller.onCancel = sub.cancel;
      });

  @override
  Stream<GravityVector> gravityVectors() => Stream<GravityVector>.multi(
        (controller) => controller.add(GravityVector.fixedUpright),
      );

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async =>
      null;

  @override
  void stopLiveStream() {}
}

class _DynamicRecordingCapabilityCameraService
    extends CrossPlatformCameraService {
  _DynamicRecordingCapabilityCameraService({
    required this.rollDir,
    required this.initialSwitchWhileRecording,
    required this.initialStillWhileRecording,
    required this.recordingSwitchWhileRecording,
    required this.recordingStillWhileRecording,
    this.startGate,
  }) : super(
          driverOverride: _StaticPreviewCameraDriver(
            initialCaps: _cameraCaps(
              canSwitchWhileRecording: initialSwitchWhileRecording,
              canShootStillWhileRecording: initialStillWhileRecording,
            ),
            sampleFrame: _sampleRgbFrame(),
          ),
        );

  final String rollDir;
  final bool initialSwitchWhileRecording;
  final bool initialStillWhileRecording;
  final bool recordingSwitchWhileRecording;
  final bool recordingStillWhileRecording;
  final Completer<void>? startGate;

  bool _recording = false;

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get supportsCameraSwitchWhileRecording =>
      _recording ? recordingSwitchWhileRecording : initialSwitchWhileRecording;

  @override
  bool get supportsStillCaptureWhileRecording =>
      _recording ? recordingStillWhileRecording : initialStillWhileRecording;

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    final gate = startGate;
    if (gate != null) {
      await gate.future;
    }
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final clip = File(joinStoragePath(rollDir, _clipFileName))
      ..writeAsBytesSync(_minimalMp4Bytes);
    return RecordedVideoClip(
      videoFilePath: clip.path,
      posterBmpBytes: Uint8List(0),
      width: _clipWidth,
      height: _clipHeight,
      fps: _clipFps,
      durationMs: _clipDurationMs,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: true,
      logSource: HardwareLogSource.hlg10,
    );
  }
}

Map<Object?, Object?> _nativeCapabilitiesWire({
  required bool switchWhileRecording,
  required bool stillWhileRecording,
}) =>
    <Object?, Object?>{
      HardwareCameraKey.hasCameraHardware: true,
      HardwareCameraKey.supportsRawSensor: true,
      HardwareCameraKey.deviceMake: _testDeviceMake,
      HardwareCameraKey.deviceModel: _testDeviceModel,
      HardwareCameraKey.cfaPattern: _testCfaPattern,
      HardwareCameraKey.sensorWidth: _sensorWidth,
      HardwareCameraKey.sensorHeight: _sensorHeight,
      HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
      HardwareCameraKey.sensorOrientationDegrees: _sensorOrientationDeg,
      HardwareCameraKey.rawResolutionMode: RawResolutionMode.standard.wire,
      HardwareCameraKey.cameraId: _testCameraId,
      HardwareCameraKey.supportedLogSource: HardwareLogSource.hlg10.wire,
      HardwareCameraKey.supports10BitHdrEncode: true,
      HardwareCameraKey.supportsCameraSwitchWhileRecording:
          switchWhileRecording,
      HardwareCameraKey.supportsStillCaptureWhileRecording: stillWhileRecording,
    };

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Video recording still-capture capability synchronization', () {
    test(
        'syncs supportsStillCaptureWhileRecording 1:1 across start and stop '
        'when both switch and still capabilities drop during recording',
        () async {
      final locations = createTestStorageLocations();
      final service = _DynamicRecordingCapabilityCameraService(
        rollDir: locations.rollDir,
        initialSwitchWhileRecording: true,
        initialStillWhileRecording: true,
        recordingSwitchWhileRecording: false,
        recordingStillWhileRecording: false,
      );
      final container = createTestContainer(
        locations: locations,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
      final controller =
          container.read(filmicStudioControllerProvider.notifier);
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );
      controller.setCaptureMode(CaptureMode.photo);

      var state = container.read(filmicStudioControllerProvider);
      expect(state.canShootStillWhileRecording, isTrue);
      expect(state.canSwitchCameraWhileRecording, isTrue);

      await controller.startVideoCapture();
      state = container.read(filmicStudioControllerProvider);
      expect(state.recordingState, isA<RecordingActive>());
      expect(state.canShootStillWhileRecording, isFalse);
      expect(
        state.hardwareCapabilities.supportsStillCaptureWhileRecording,
        isFalse,
      );
      expect(state.canSwitchCameraWhileRecording, isFalse);
      expect(
        state.hardwareCapabilities.supportsCameraSwitchWhileRecording,
        isFalse,
      );

      await controller.stopVideoCapture();
      state = container.read(filmicStudioControllerProvider);
      expect(state.recordingState, isA<RecordingSaved>());
      expect(state.canShootStillWhileRecording, isTrue);
      expect(
        state.hardwareCapabilities.supportsStillCaptureWhileRecording,
        isTrue,
      );
      expect(state.canSwitchCameraWhileRecording, isTrue);
      expect(
        state.hardwareCapabilities.supportsCameraSwitchWhileRecording,
        isTrue,
      );
    });

    test(
        'syncs supportsStillCaptureWhileRecording even when '
        'supportsCameraSwitchWhileRecording does not change', () async {
      final locations = createTestStorageLocations();
      final service = _DynamicRecordingCapabilityCameraService(
        rollDir: locations.rollDir,
        initialSwitchWhileRecording: false,
        initialStillWhileRecording: true,
        recordingSwitchWhileRecording: false,
        recordingStillWhileRecording: false,
      );
      final container = createTestContainer(
        locations: locations,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
      final controller =
          container.read(filmicStudioControllerProvider.notifier);
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );
      controller.setCaptureMode(CaptureMode.photo);

      expect(
        container
            .read(filmicStudioControllerProvider)
            .canShootStillWhileRecording,
        isTrue,
      );

      await controller.startVideoCapture();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .canShootStillWhileRecording,
        isFalse,
      );

      await controller.stopVideoCapture();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .canShootStillWhileRecording,
        isTrue,
      );
    });

    test(
        'restores supportsStillCaptureWhileRecording when recording is '
        'cancelled while arming', () async {
      final locations = createTestStorageLocations();
      final startGate = Completer<void>();
      final service = _DynamicRecordingCapabilityCameraService(
        rollDir: locations.rollDir,
        initialSwitchWhileRecording: true,
        initialStillWhileRecording: true,
        recordingSwitchWhileRecording: false,
        recordingStillWhileRecording: false,
        startGate: startGate,
      );
      final container = createTestContainer(
        locations: locations,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
      final controller =
          container.read(filmicStudioControllerProvider.notifier);
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );

      final startFuture = controller.startVideoCapture();
      expect(
        container.read(filmicStudioControllerProvider).recordingState,
        isA<RecordingArming>(),
      );

      await controller.stopVideoCapture();
      startGate.complete();
      await startFuture;

      final state = container.read(filmicStudioControllerProvider);
      expect(state.recordingState, isA<RecordingIdle>());
      expect(state.canShootStillWhileRecording, isTrue);
      expect(state.canSwitchCameraWhileRecording, isTrue);
    });

    testWidgets(
        'ShutterControlDeck switches to stop-video square when '
        'supportsStillCaptureWhileRecording drops during quick-video recording',
        (tester) async {
      tester.view.physicalSize = _phoneViewport;
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });

      final locations = createTestStorageLocations();
      final service = _DynamicRecordingCapabilityCameraService(
        rollDir: locations.rollDir,
        initialSwitchWhileRecording: true,
        initialStillWhileRecording: true,
        recordingSwitchWhileRecording: false,
        recordingStillWhileRecording: false,
      );
      final container = createTestContainer(
        locations: locations,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
      final controller =
          container.read(filmicStudioControllerProvider.notifier);
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );
      controller.setCaptureMode(CaptureMode.photo);

      Widget buildDeck() => UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: Consumer(
                  builder: (context, ref, _) => ShutterControlDeck(
                    studioState: ref.watch(filmicStudioControllerProvider),
                    shutterAnimation: const AlwaysStoppedAnimation<double>(0.0),
                    deckHeight: _deckHeight,
                    onTriggerShutter: () =>
                        unawaited(controller.triggerShutterCapture()),
                    onOpenDarkroom: () {},
                    onOpenFilmLab: () {},
                  ),
                ),
              ),
            ),
          );

      await tester.pumpWidget(buildDeck());
      expect(
        tester
            .widget<ShutterReleaseAssembly>(
              find.byType(ShutterReleaseAssembly),
            )
            .isRecordingVideo,
        isFalse,
      );

      await controller.startVideoCapture();
      await tester.pump();

      final activeState = container.read(filmicStudioControllerProvider);
      expect(activeState.recordingState, isA<RecordingActive>());
      expect(activeState.canShootStillWhileRecording, isFalse);
      expect(
        tester
            .widget<ShutterReleaseAssembly>(
              find.byType(ShutterReleaseAssembly),
            )
            .isRecordingVideo,
        isTrue,
        reason:
            'ShutterControlDeck must display the stop-video square when mid-recording still capture is unsupported',
      );
      expect(
        tester
            .widget<QuickVideoRecordButton>(
              find.byType(QuickVideoRecordButton),
            )
            .hideAsRedundantStop,
        isTrue,
        reason:
            'Secondary quick-record button must hide when the main shutter already acts as stop',
      );

      await controller.stopVideoCapture();
      await tester.pump();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .canShootStillWhileRecording,
        isTrue,
      );
      expect(
        tester
            .widget<ShutterReleaseAssembly>(
              find.byType(ShutterReleaseAssembly),
            )
            .isRecordingVideo,
        isFalse,
      );
      expect(
        tester
            .widget<QuickVideoRecordButton>(
              find.byType(QuickVideoRecordButton),
            )
            .hideAsRedundantStop,
        isFalse,
      );
    });

    test(
        'Android HLG10 channel start/stop capability refresh propagates '
        'supportsStillCaptureWhileRecording through controller state',
        () async {
      final locations = createTestStorageLocations();
      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      const channel = MethodChannel(HardwareCameraChannelName.methods);
      var surfaceRecording = false;

      messenger.setMockMethodCallHandler(channel, (call) async {
        if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
          return _nativeCapabilitiesWire(
            switchWhileRecording: !surfaceRecording,
            stillWhileRecording: !surfaceRecording,
          );
        }
        if (call.method == HardwareCameraMethod.startLiveStream.wire) {
          return <Object?, Object?>{
            HardwareCameraKey.started: true,
            HardwareCameraKey.previewRenderMode:
                PreviewRenderMode.engineFrameStream.wire,
          };
        }
        if (call.method == HardwareCameraMethod.startVideoRecording.wire) {
          surfaceRecording = true;
          return true;
        }
        if (call.method == HardwareCameraMethod.stopVideoRecording.wire) {
          surfaceRecording = false;
          final clip = File(joinStoragePath(locations.rollDir, _clipFileName))
            ..writeAsBytesSync(_minimalMp4Bytes);
          return <Object?, Object?>{
            HardwareCameraKey.videoFilePath: clip.path,
            HardwareCameraKey.width: _clipWidth,
            HardwareCameraKey.height: _clipHeight,
            HardwareCameraKey.fps: _clipFps,
            HardwareCameraKey.durationMs: _clipDurationMs,
            HardwareCameraKey.droppedFrames: 0,
            HardwareCameraKey.orientationDegrees: 0,
            HardwareCameraKey.is10BitLog: true,
            HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
          };
        }
        if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
          return null;
        }
        if (call.method == HardwareCameraMethod.developVideoClip.wire) {
          final args = call.arguments as Map<Object?, Object?>;
          final output = args[HardwareCameraArg.outputClipPath]! as String;
          File(output).writeAsBytesSync(_minimalMp4Bytes);
          return <Object?, Object?>{
            HardwareCameraKey.videoFilePath: output,
            HardwareCameraKey.developedFrames: 1,
          };
        }
        return true;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));

      final platformController = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.android,
      );
      final service = CrossPlatformCameraService(
        controllerOverride: platformController,
      );
      final container = createTestContainer(
        locations: locations,
        installCameraMock: false,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
      final controller =
          container.read(filmicStudioControllerProvider.notifier);
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );
      controller.setCaptureMode(CaptureMode.photo);

      var state = container.read(filmicStudioControllerProvider);
      expect(state.canEnableLogRecording, isTrue);
      expect(state.logRecordingEnabled, isTrue);
      expect(state.canShootStillWhileRecording, isTrue);
      expect(state.canSwitchCameraWhileRecording, isTrue);

      await controller.startVideoCapture();
      state = container.read(filmicStudioControllerProvider);
      expect(state.recordingState, isA<RecordingActive>());
      expect(service.supportsStillCaptureWhileRecording, isFalse);
      expect(service.supportsCameraSwitchWhileRecording, isFalse);
      expect(state.canShootStillWhileRecording, isFalse);
      expect(state.canSwitchCameraWhileRecording, isFalse);

      await controller.stopVideoCapture();
      state = container.read(filmicStudioControllerProvider);
      expect(state.recordingState, isA<RecordingSaved>());
      expect(service.supportsStillCaptureWhileRecording, isTrue);
      expect(service.supportsCameraSwitchWhileRecording, isTrue);
      expect(state.canShootStillWhileRecording, isTrue);
      expect(state.canSwitchCameraWhileRecording, isTrue);
    });

    testWidgets(
        'closed-fold cover viewport keeps AWB Shift readout single-line',
        (tester) async {
      tester.view.physicalSize = _closedFoldCoverViewport;
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: Column(
              children: <Widget>[
                TactileDialRow(
                  label: _awbShiftLabel,
                  value: _sampleAwbShiftK,
                  min: _minAwbShiftK,
                  max: _maxAwbShiftK,
                  formatted: _awbShiftReadout,
                  onChanged: (_) {},
                ),
                const Spacer(),
                const SizedBox(height: _contactStripHeight),
              ],
            ),
          ),
        ),
      );

      final readoutRect = tester.getRect(find.text(_awbShiftReadout));
      expect(
        readoutRect.height,
        lessThanOrEqualTo(_maxSingleLineReadoutHeight),
      );
    });

    testWidgets(
        'single-lens selfie camera retains FlipCameraDeckButton when '
        'supportsCameraFlip is true (idle and mid-HLG10-recording) and hides '
        'when false', (tester) async {
      const frontWidth = 3840;
      const frontHeight = 2464;
      const singleFrontLens = <PhysicalCameraSpec>[
        PhysicalCameraSpec(
          cameraId: '5',
          lensFacing: CameraLensFacing.front,
          focalLengthMm: 3.06,
          sensorWidthMm: 4.8,
          sensorHeightMm: 3.6,
          equivalentFocalMm: 24.0,
          pixelWidth: frontWidth,
          pixelHeight: frontHeight,
          apertureFNumber: 2.2,
        ),
      ];
      const dualPhoneFrontCaps = HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        deviceMake: 'FilmicTest',
        deviceModel: 'FoldCover',
        cfaPattern: 'RGGB',
        sensorWidth: frontWidth,
        sensorHeight: frontHeight,
        lensFacing: CameraLensFacing.front,
        sensorOrientation: SensorMountOrientation.deg270,
        rawResolutionMode: RawResolutionMode.standard,
        cameraId: '5',
        activePhysicalCameraId: '5',
        physicalCameras: singleFrontLens,
        supportedLogSource: HardwareLogSource.hlg10,
        supports10BitHdrEncode: true,
        supportsCameraFlip: true,
        supportsCameraSwitchWhileRecording: true,
        supportsStillCaptureWhileRecording: false,
      );
      const singleCamOnlyCaps = HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: false,
        deviceMake: 'FilmicTest',
        deviceModel: 'SingleWebcam',
        cfaPattern: HardwareCameraCapabilities.noCfaPattern,
        sensorWidth: frontWidth,
        sensorHeight: frontHeight,
        lensFacing: CameraLensFacing.front,
        sensorOrientation: SensorMountOrientation.deg0,
        rawResolutionMode: RawResolutionMode.none,
        cameraId: '5',
        activePhysicalCameraId: '5',
        physicalCameras: singleFrontLens,
        supportsCameraFlip: false,
      );

      final locations = createTestStorageLocations();
      final container = createTestContainer(locations: locations);
      final stateBase = container.read(filmicStudioControllerProvider);
      final activeFrontRecState = stateBase.copyWith(
        feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
        captureMode: CaptureMode.video,
        hardwareCapabilities: dualPhoneFrontCaps,
        recordingState: const RecordingActive(elapsed: Duration(seconds: 4)),
      );
      expect(activeFrontRecState.canFlipCamera, isTrue);
      expect(activeFrontRecState.canSwitchCameraWhileRecording, isTrue);
      expect(activeFrontRecState.canShootStillWhileRecording, isFalse);

      var flipCount = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: ShutterControlDeck(
              studioState: activeFrontRecState,
              onTriggerShutter: () {},
              onOpenDarkroom: () {},
              onOpenFilmLab: () {},
              onFlipCamera: () => flipCount += 1,
            ),
          ),
        ),
      );
      expect(
          find.byKey(FilmicViewfinderKeys.topFlipCameraButton), findsOneWidget);
      await tester.tap(find.byKey(FilmicViewfinderKeys.topFlipCameraButton));
      await tester.pump();
      expect(flipCount, 1);

      final singleCamState = stateBase.copyWith(
        feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
        hardwareCapabilities: singleCamOnlyCaps,
      );
      expect(singleCamState.canFlipCamera, isFalse);
      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: ShutterControlDeck(
              studioState: singleCamState,
              onTriggerShutter: () {},
              onOpenDarkroom: () {},
              onOpenFilmLab: () {},
              onFlipCamera: () => flipCount += 1,
            ),
          ),
        ),
      );
      expect(
          find.byKey(FilmicViewfinderKeys.topFlipCameraButton), findsNothing);
    });
  });
}
