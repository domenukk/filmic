import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/io_camera/engine_frame_stream_pump.dart';
import 'package:filmic/src/services/io_camera/io_video_recorder_service.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _testCameraId = 'back-pro-cinema';
const String _testDeviceMake = 'Filmic';
const String _testDeviceModel = 'Cinema S72.3';
const String _testCfaPattern = 'RGGB';
const int _testSensorWidth = 4032;
const int _testSensorHeight = 3024;
const int _testMaxVideoFps = 60;
const int _testMinExpNs = 100000;
const int _testMaxExpNs = 1000000000;
const int _testMinIso = 50;
const int _testMaxIso = 6400;

const int _palFps = 25;
const int _cinemaFps = 24;
const int _ntscFps = 30;
const int _highFps = 60;
const int _pal180ShutterDenom = 50;
const int _pal180ExposureNs = 20000000;
const double _palFrameBudgetMs = 40.0;
const int _shutter90At24Ns = 10416667;
const int _shutter270At25Ns = 30000000;
const int _shutter360At25Ns = 40000000;
const double _manualShutterS = 1.0 / 250.0;
const int _manualShutterNs = 4000000;

const int _frameWidth = 16;
const int _frameHeight = 12;
const int _rgbChannels = 3;
const int _midGrayLuma = 120;
const double _audioRmsSample = 0.25;
const double _audioPeakSample = 0.5;
const double _floatTol = 1e-6;
const Duration _ioSettle = Duration(milliseconds: 40);
const Duration _pumpPollInterval = Duration(milliseconds: 33);
const Duration _pumpWarmupSpan = Duration(milliseconds: 50);
const Duration _pumpPauseSpan = Duration(seconds: 10);
const Duration _pumpShortPauseSpan = Duration(seconds: 5);
const Duration _manualElapsedOverride = Duration(seconds: 3);
const int _clipWidth = 1920;
const int _clipHeight = 1080;
const int _clipDurationMs = 1500;
const String _palClipFilename = 's72_3_pal_25p.mov';
const String _pumpChannelName = 'co.dmnk.filmic.test/pump_s72_3';

const HardwareCameraCapabilities _proVideoCapabilities =
    HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      cameraId: _testCameraId,
      deviceMake: _testDeviceMake,
      deviceModel: _testDeviceModel,
      cfaPattern: _testCfaPattern,
      sensorWidth: _testSensorWidth,
      sensorHeight: _testSensorHeight,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.standard,
      supportedLogSource: HardwareLogSource.appleLog,
      supports10BitHdrEncode: true,
      exposureTimeRangeNs: ExposureTimeRange(
        minNs: _testMinExpNs,
        maxNs: _testMaxExpNs,
      ),
      isoRange: IsoRange(minIso: _testMinIso, maxIso: _testMaxIso),
      maxVideoFps: _testMaxVideoFps,
      supportsOpticalStabilization: true,
      supportsVideoStabilization: true,
    );

typedef _ConfiguredVideoModeCall = ({
  bool record10BitLog,
  int width,
  int height,
  int fps,
});

final class _RecordingSpyCameraService extends CrossPlatformCameraService {
  _RecordingSpyCameraService({
    required this.clipPath,
    this.audioPermissionDeniedOnRecord = false,
  });

  final String clipPath;
  final bool audioPermissionDeniedOnRecord;
  final List<_ConfiguredVideoModeCall> videoModeCalls =
      <_ConfiguredVideoModeCall>[];
  final List<VideoRecordingRequest> recordingRequests =
      <VideoRecordingRequest>[];
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  bool _recording = false;

  @override
  HardwareCameraCapabilities get capabilities => _proVideoCapabilities;

  @override
  bool get isLiveCameraStreaming => true;

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get lastRecordingAudioPermissionDenied => audioPermissionDeniedOnRecord;

  @override
  bool get supportsVideoDevelop => false;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
    started: true,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _frames.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _proVideoCapabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async => true;

  @override
  Future<bool> configureVideoMode({
    required bool record10BitLog,
    required int width,
    required int height,
    required int fps,
    bool? inVideoMode,
    VideoStabilizationMode? videoStabilizationMode,
    int? exposureTimeNs,
    bool lock180ShutterAngle = false,
  }) async {
    videoModeCalls.add((
      record10BitLog: record10BitLog,
      width: width,
      height: height,
      fps: fps,
    ));
    return true;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    recordingRequests.add(request);
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final lastReq = recordingRequests.last;
    final outFile = File(clipPath);
    outFile.parent.createSync(recursive: true);
    outFile.writeAsBytesSync(const <int>[0, 0, 0, 1]);
    return RecordedVideoClip(
      videoFilePath: clipPath,
      posterBmpBytes: Uint8List(0),
      width: _clipWidth,
      height: _clipHeight,
      fps: lastReq.fpsValue,
      durationMs: _clipDurationMs,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: lastReq.record10BitLog,
      logSource: lastReq.logSource,
    );
  }

  void pushFrame(CapturedRgbCameraFrame frame) => _frames.add(frame);

  void closeFrames() => unawaited(_frames.close());
}

Future<(ProviderContainer, FilmicStudioController)> _mountLiveController(
  _RecordingSpyCameraService camera,
) async {
  addTearDown(camera.closeFrames);
  final locations = createTestStorageLocations();
  final container = createTestContainer(
    locations: locations,
    extraOverrides: <Override>[
      crossPlatformCameraServiceProvider.overrideWithValue(camera),
    ],
  );
  addTearDown(container.dispose);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  await controller.connectLiveCamera();
  await Future<void>.delayed(_ioSettle);
  return (container, controller);
}

CapturedRgbCameraFrame _makeSampleRgbFrame({
  double? audioRmsLinear,
  double? audioPeakLinear,
}) => CapturedRgbCameraFrame(
  width: _frameWidth,
  height: _frameHeight,
  rgbBytes: Uint8List.fromList(
    List<int>.filled(_frameWidth * _frameHeight * _rgbChannels, _midGrayLuma),
  ),
  audioRmsLinear: audioRmsLinear,
  audioPeakLinear: audioPeakLinear,
);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S72.3 — 25p PAL Frame Rate & Live Video Mode Sync', () {
    test(
      'VideoFrameRate.fps25 preserves PAL 25p without downgrading to 24p and handles exhaustive switches',
      () {
        expect(VideoFrameRate.fps25.fps, _palFps);
        expect(VideoFrameRate.fps25.label, '25fps');
        expect(
          VideoFrameRate.fps25.default180DegreeShutterDenominator,
          _pal180ShutterDenom,
        );
        expect(
          VideoFrameRate.fps25.default180DegreeExposureTimeNs,
          _pal180ExposureNs,
        );
        expect(
          VideoFrameRate.fps25.frameBudgetMs,
          closeTo(_palFrameBudgetMs, _floatTol),
        );

        expect(VideoFrameRate.fromFps(_cinemaFps), VideoFrameRate.fps24);
        expect(VideoFrameRate.fromFps(_palFps), VideoFrameRate.fps25);
        expect(VideoFrameRate.fromFps(26), VideoFrameRate.fps25);
        expect(VideoFrameRate.fromFps(_ntscFps), VideoFrameRate.fps30);
        expect(VideoFrameRate.fromFps(_highFps), VideoFrameRate.fps60);

        for (final proRate in ProVideoFrameRate.values) {
          final mapped = VideoFrameRate.fromFps(proRate.fps);
          expect(mapped.fps, proRate.fps);
          final label = switch (mapped) {
            VideoFrameRate.fps24 => '24p',
            VideoFrameRate.fps25 => '25p',
            VideoFrameRate.fps30 => '30p',
            VideoFrameRate.fps60 => '60p',
          };
          expect(label, proRate.code);
        }

        final decodedClip = decodeRecordedVideoClip(<Object?, Object?>{
          HardwareCameraKey.videoFilePath: '/tmp/$_palClipFilename',
          HardwareCameraKey.width: _clipWidth,
          HardwareCameraKey.height: _clipHeight,
          HardwareCameraKey.fps: _palFps,
        });
        expect(decodedClip.fps, _palFps);
        expect(decodedClip.frameRatePreset, VideoFrameRate.fps25);
      },
    );

    test(
      'entering video mode and changing ProVideoFrameRate sync exact chosen fps to native configureVideoMode',
      () async {
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_s72_3_fps_sync_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final camera = _RecordingSpyCameraService(
          clipPath: '${tempDir.path}/$_palClipFilename',
        );
        final (_, controller) = await _mountLiveController(camera);

        controller.setProVideoFrameRate(ProVideoFrameRate.fps25);
        camera.videoModeCalls.clear();

        controller.setCaptureMode(CaptureMode.video);
        await Future<void>.delayed(_ioSettle);
        expect(camera.videoModeCalls, hasLength(1));
        expect(camera.videoModeCalls.last.fps, _palFps);
        expect(camera.videoModeCalls.last.record10BitLog, isTrue);

        controller.setProVideoFrameRate(ProVideoFrameRate.fps24);
        await Future<void>.delayed(_ioSettle);
        expect(camera.videoModeCalls.last.fps, _cinemaFps);

        controller.setProVideoFrameRate(ProVideoFrameRate.fps60);
        await Future<void>.delayed(_ioSettle);
        expect(camera.videoModeCalls.last.fps, _highFps);

        controller.setProVideoFrameRate(ProVideoFrameRate.fps25);
        await Future<void>.delayed(_ioSettle);
        expect(camera.videoModeCalls.last.fps, _palFps);

        await controller.startVideoCapture();
        expect(camera.recordingRequests.single.fps, VideoFrameRate.fps25);
        expect(camera.recordingRequests.single.fpsValue, _palFps);
        await controller.stopVideoCapture();
      },
    );
  });

  group('Track S72.3 — Auto vs Locked Shutter Angle Wire Payload Parity', () {
    test(
      'Auto shutter angle omits exposureTimeNs, preserves manual shutter when engaged, and sends exact ns + lock180 when locked',
      () async {
        // 1. Default Auto VideoRecordingRequest omits both exposureTimeNs and lock180ShutterAngle.
        final autoWire = encodeStartVideoRecording(
          const VideoRecordingRequest(fps: VideoFrameRate.fps25),
        );
        expect(autoWire[HardwareCameraArg.fps], _palFps);
        expect(autoWire.containsKey(HardwareCameraArg.exposureTimeNs), isFalse);
        expect(
          autoWire.containsKey(HardwareCameraArg.lock180ShutterAngle),
          isFalse,
        );

        // 2. Explicit 180-degree shutter lock at 25p PAL sends both 1/50s ns and lock180ShutterAngle.
        final pal180Wire = encodeStartVideoRecording(
          const VideoRecordingRequest(
            fps: VideoFrameRate.fps25,
            lock180ShutterAngle: true,
            stabilizationMode: VideoStabilizationMode.optical,
            audioInputMode: ProAudioInputMode.unprocessed,
          ),
        );
        expect(pal180Wire[HardwareCameraArg.exposureTimeNs], _pal180ExposureNs);
        expect(pal180Wire[HardwareCameraArg.lock180ShutterAngle], isTrue);
        expect(
          pal180Wire[HardwareCameraArg.videoStabilizationMode],
          VideoStabilizationMode.optical.name,
        );
        expect(
          pal180Wire[HardwareCameraArg.audioInputMode],
          ProAudioInputMode.unprocessed.name,
        );

        // 3. IoVideoRecorderService records 0 exposure lock for Auto and exact ns for locked.
        final capturedPayloads = <Map<String, Object?>>[];
        final recorder = IoVideoRecorderService(
          invokeRaw: (method, args) async {
            if (method == HardwareCameraMethod.startVideoRecording) {
              capturedPayloads.add(Map<String, Object?>.of(args));
              return true;
            }
            return null;
          },
          invokeMap: (_, _) async => const <Object?, Object?>{},
          resolveCaptureCacheDir: () async => Directory.systemTemp,
          grabCurrentRgbFrame: () => null,
        );
        expect(
          await recorder.startVideoRecording(
            request: const VideoRecordingRequest(fps: VideoFrameRate.fps25),
            isStreaming: true,
            capabilities: _proVideoCapabilities,
            platform: HostCameraPlatform.android,
            driverOverride: null,
          ),
          isTrue,
        );
        expect(recorder.lastAppliedVideoExposureTimeNs, 0);
        expect(
          capturedPayloads.last.containsKey(HardwareCameraArg.exposureTimeNs),
          isFalse,
        );
        recorder.cancelActiveRecording();

        // 4. Controller live path: Auto+AE -> Auto+Manual -> 180deg -> 90deg / 270deg / 360deg.
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_s72_3_shutter_wire_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final camera = _RecordingSpyCameraService(
          clipPath: '${tempDir.path}/$_palClipFilename',
        );
        final (container, controller) = await _mountLiveController(camera);

        controller.setProVideoFrameRate(ProVideoFrameRate.fps25);
        controller.setProVideoShutterAngle(ProVideoShutterAngle.off);
        controller.setCaptureMode(CaptureMode.video);
        await Future<void>.delayed(_ioSettle);

        // Auto shutter + Auto exposure => no forced exposureTimeNs!
        await controller.startVideoCapture();
        final reqAuto = camera.recordingRequests.last;
        expect(reqAuto.exposureTimeNsOverride, isNull);
        expect(reqAuto.lockedExposureTimeNs, isNull);
        expect(reqAuto.lock180ShutterAngle, isFalse);
        await controller.stopVideoCapture();

        // Auto shutter + User manual shutter 1/250s => preserves 4,000,000 ns (never clobbered to 1/60s!).
        controller.setShutterSpeed(_manualShutterS);
        expect(
          container.read(filmicStudioControllerProvider).isAutoExposure,
          isFalse,
        );
        await controller.startVideoCapture();
        expect(
          container.read(filmicStudioControllerProvider).shutterSpeedS,
          closeTo(_manualShutterS, _floatTol),
        );
        final reqManual = camera.recordingRequests.last;
        expect(reqManual.exposureTimeNsOverride, _manualShutterNs);
        expect(reqManual.lock180ShutterAngle, isFalse);
        await controller.stopVideoCapture();

        // 180 deg at 25p PAL => 20,000,000 ns + lock180ShutterAngle == true.
        controller.setProVideoShutterAngle(ProVideoShutterAngle.deg180);
        await controller.startVideoCapture();
        final req180 = camera.recordingRequests.last;
        expect(req180.exposureTimeNsOverride, _pal180ExposureNs);
        expect(req180.lock180ShutterAngle, isTrue);
        await controller.stopVideoCapture();

        // 270 deg at 25p PAL => 30,000,000 ns, lock180ShutterAngle == false.
        controller.setProVideoShutterAngle(ProVideoShutterAngle.deg270);
        await controller.startVideoCapture();
        final req270 = camera.recordingRequests.last;
        expect(req270.exposureTimeNsOverride, _shutter270At25Ns);
        expect(req270.lock180ShutterAngle, isFalse);
        await controller.stopVideoCapture();

        // 360 deg at 25p PAL => 40,000,000 ns, lock180ShutterAngle == false.
        controller.setProVideoShutterAngle(ProVideoShutterAngle.deg360);
        await controller.startVideoCapture();
        final req360 = camera.recordingRequests.last;
        expect(req360.exposureTimeNsOverride, _shutter360At25Ns);
        expect(req360.lock180ShutterAngle, isFalse);
        await controller.stopVideoCapture();

        // 90 deg at 24p => 10,416,667 ns.
        controller.setProVideoFrameRate(ProVideoFrameRate.fps24);
        controller.setProVideoShutterAngle(ProVideoShutterAngle.deg90);
        await controller.startVideoCapture();
        final req90 = camera.recordingRequests.last;
        expect(req90.exposureTimeNsOverride, _shutter90At24Ns);
        expect(req90.lock180ShutterAngle, isFalse);
        await controller.stopVideoCapture();
      },
    );
  });

  group(
    'Track S72.3 — Atomic Per-Frame Video Updates & audioMutedByPermission Preservation',
    () {
      test(
        'live video frame with audio telemetry emits ONE atomic state update and preserves audioMutedByPermission',
        () async {
          final tempDir = Directory.systemTemp.createTempSync(
            'filmic_s72_3_atomic_rec_',
          );
          addTearDown(() => tempDir.deleteSync(recursive: true));
          final camera = _RecordingSpyCameraService(
            clipPath: '${tempDir.path}/$_palClipFilename',
            audioPermissionDeniedOnRecord: true,
          );
          final (container, controller) = await _mountLiveController(camera);

          controller.setCaptureMode(CaptureMode.video);
          await controller.startVideoCapture();

          final startedRec = container
              .read(filmicStudioControllerProvider)
              .recordingState;
          expect(startedRec, isA<RecordingActive>());
          expect(
            (startedRec as RecordingActive).audioMutedByPermission,
            isTrue,
          );

          var stateEmissionCount = 0;
          final sub = container.listen<FilmicStudioState>(
            filmicStudioControllerProvider,
            (_, _) => stateEmissionCount += 1,
          );
          addTearDown(sub.close);

          camera.pushFrame(
            _makeSampleRgbFrame(
              audioRmsLinear: _audioRmsSample,
              audioPeakLinear: _audioPeakSample,
            ),
          );
          await Future<void>.delayed(_ioSettle);

          expect(
            stateEmissionCount,
            1,
            reason:
                'Frame grade, live audio VU telemetry, and recording elapsed must coalesce into a single atomic _setState call',
          );

          final afterFrame1 = container.read(filmicStudioControllerProvider);
          expect(afterFrame1.recordingState, isA<RecordingActive>());
          expect(
            (afterFrame1.recordingState as RecordingActive)
                .audioMutedByPermission,
            isTrue,
            reason:
                'audioMutedByPermission must remain true after live frames arrive',
          );
          final expectedAudio = LiveAudioLevelTelemetry.fromLinearAmplitude(
            rmsLinear: _audioRmsSample,
            peakLinear: _audioPeakSample,
          );
          expect(afterFrame1.liveAudioTelemetry, expectedAudio);

          // A second frame and explicit advanceRecordingElapsed also preserve audioMutedByPermission.
          camera.pushFrame(
            _makeSampleRgbFrame(
              audioRmsLinear: _audioRmsSample,
              audioPeakLinear: _audioPeakSample,
            ),
          );
          await Future<void>.delayed(_ioSettle);
          expect(stateEmissionCount, 2);
          expect(
            (container.read(filmicStudioControllerProvider).recordingState
                    as RecordingActive)
                .audioMutedByPermission,
            isTrue,
          );

          controller.advanceRecordingElapsed(_manualElapsedOverride);
          final afterOverride =
              container.read(filmicStudioControllerProvider).recordingState
                  as RecordingActive;
          expect(afterOverride.elapsed, _manualElapsedOverride);
          expect(afterOverride.audioMutedByPermission, isTrue);

          await controller.stopVideoCapture();
        },
      );
    },
  );

  group('Track S72.3 — EngineFrameStreamPump Zero-Spin Offscreen Pause Gate', () {
    testWidgets(
      'setPausedOffscreen(true) parks pump on Completer with 0 polls and 0 scheduled timers, resuming immediately on unpause or stop',
      (tester) async {
        addTearDown(() => EngineFrameStreamPump.setPausedOffscreen(false));
        EngineFrameStreamPump.setPausedOffscreen(false);

        final sink = StreamController<CapturedRgbCameraFrame>.broadcast();
        final deliveredFrames = <CapturedRgbCameraFrame>[];
        final listener = sink.stream.listen(deliveredFrames.add);
        var pollAttempts = 0;
        var createdTimers = 0;
        var streaming = true;

        final pumpZone = Zone.current.fork(
          specification: ZoneSpecification(
            createTimer: (self, parent, zone, duration, callback) {
              createdTimers += 1;
              return parent.createTimer(zone, duration, callback);
            },
          ),
        );

        final pump = EngineFrameStreamPump(
          channel: const MethodChannel(_pumpChannelName),
          previewFramesSink: sink,
          pollInterval: _pumpPollInterval,
          decodeFrame: (_) => _makeSampleRgbFrame(),
          onFramePolled: (_) {},
          pollDesktopFrame: () async {
            pollAttempts += 1;
            return _makeSampleRgbFrame();
          },
        );

        // 1. Active pump polls normally before pause.
        pumpZone.run(() {
          pump.schedulePump(
            usesNativeChannel: false,
            isStreaming: () => streaming,
          );
        });
        await tester.pump(_pumpWarmupSpan);
        expect(pollAttempts, greaterThanOrEqualTo(2));
        expect(deliveredFrames.length, pollAttempts);
        expect(createdTimers, greaterThanOrEqualTo(1));

        // 2. Pausing offscreen parks on the Completer gate with ZERO busy-loop wakeups or timers.
        EngineFrameStreamPump.setPausedOffscreen(true);
        await tester.pump(_pumpPollInterval);
        final pollsAtPause = pollAttempts;
        final timersAtPause = createdTimers;

        await tester.pump(_pumpPauseSpan);
        expect(
          pollAttempts,
          pollsAtPause,
          reason:
              'Zero frame polls may execute while EngineFrameStreamPump is paused offscreen',
        );
        expect(
          createdTimers,
          timersAtPause,
          reason:
              'Paused offscreen pump must schedule zero retry timers (0 Hz / 0% CPU)',
        );

        // 3. Unpausing completes the Completer and resumes polling immediately.
        EngineFrameStreamPump.setPausedOffscreen(false);
        await tester.pump();
        expect(
          pollAttempts,
          greaterThan(pollsAtPause),
          reason: 'Unpausing must immediately resume polling without delay',
        );

        // 4. Backward-compatible static setter `pausedOffscreen = true` + `stop()` exits cleanly while paused.
        EngineFrameStreamPump.pausedOffscreen = true;
        await tester.pump(_pumpPollInterval);
        final pollsBeforeStop = pollAttempts;
        final timersBeforeStop = createdTimers;
        await tester.pump(_pumpShortPauseSpan);
        expect(pollAttempts, pollsBeforeStop);
        expect(createdTimers, timersBeforeStop);

        pump.stop();
        await tester.pump();
        expect(pump.isActive, isFalse);

        streaming = false;
        unawaited(listener.cancel());
        unawaited(sink.close());
        await tester.pump();
        EngineFrameStreamPump.setPausedOffscreen(false);
      },
    );
  });
}
