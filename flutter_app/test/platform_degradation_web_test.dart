// Graceful degradation of browser video/camera features when WASM bindings are
// absent, and lens-flip refusal while recording.
//
// Browser video development activates once `MediaRecorder` and `wasm_bindgen`
// video exports (`gradeVideoRgbaFrame`, `timeStretchInterleavedF32`, ...) are
// initialized. Without initialized WASM bindings (as in this isolated unit
// test), the controller must report `supportsVideoDevelop == false` and fail
// develop requests typed, and must always refuse lens flips while recording.
//
// Run with: flutter test --platform chrome test/platform_degradation_web_test.dart
@TestOn('browser')
library;

import 'dart:async';
import 'dart:typed_data';

import 'package:filmic/src/services/camera_feed_web.dart';
import 'package:flutter_test/flutter_test.dart';

const String _jobId = 'platform-degradation-web-job';
const String _sourceUrl = 'blob:negative';
const String _outputUrl = 'blob:positive';
const String _recipeJson = '{}';
const String _stockName = 'portra400';
const String _cameraId = 'web-camera-0';
const String _deviceMake = 'Browser';
const String _deviceModel = 'Fake Webcam';
const int _frameWidth = 4;
const int _frameHeight = 3;
const int _rgbChannels = 3;

/// Reports a `MediaRecorder` session as in flight without touching the DOM.
final class _RecordingInFlightService extends WebVideoRecorderService {
  @override
  bool get isRecording => true;
}

/// Deterministic two-facing webcam that counts probe / stream requests.
final class _TwoFacingDriver implements HardwareCameraDriver {
  final List<CameraLensFacing> probedFacings = <CameraLensFacing>[];
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    probedFacings.add(lensFacing);
    return HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: '$_cameraId-${lensFacing.wire}',
      deviceMake: _deviceMake,
      deviceModel: _deviceModel,
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: _frameWidth,
      sensorHeight: _frameHeight,
      lensFacing: lensFacing,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
    );
  }

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => CapturedRgbCameraFrame(
    width: _frameWidth,
    height: _frameHeight,
    rgbBytes: Uint8List(_frameWidth * _frameHeight * _rgbChannels),
  );

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() => _frames.stream;

  @override
  Stream<GravityVector> gravityVectors() => const Stream<GravityVector>.empty();

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async => null;

  @override
  void stopLiveStream() {}

  Future<void> close() => _frames.close();
}

void main() {
  group('web video develop is unavailable', () {
    test('supportsVideoDevelop is false and develop fails typed', () async {
      final controller = PlatformWebCameraController();
      addTearDown(controller.dispose);

      expect(controller.supportsVideoDevelop, isFalse);
      await expectLater(
        controller.developVideoClip(
          jobId: _jobId,
          sourcePath: _sourceUrl,
          outputPath: _outputUrl,
          recipeJson: _recipeJson,
          stockName: _stockName,
          logSource: HardwareLogSource.none,
        ),
        throwsA(isA<HardwareCaptureUnavailableException>()),
      );
      expect(await controller.videoDevelopProgress(_jobId), isNull);
      await controller.cancelVideoDevelop(_jobId);
    });
  });

  group('web camera flip while recording', () {
    late _TwoFacingDriver driver;

    setUp(() {
      driver = _TwoFacingDriver();
      addTearDown(driver.close);
    });

    Future<PlatformWebCameraController> streamingController({
      WebVideoRecorderService? recorder,
    }) async {
      final controller = PlatformWebCameraController(
        driverOverride: driver,
        videoRecorderService: recorder,
      );
      addTearDown(controller.dispose);
      final started = await controller.startVideoStream(
        targetWidth: _frameWidth,
        targetHeight: _frameHeight,
      );
      expect(started, isTrue);
      driver.probedFacings.clear();
      return controller;
    }

    test('flips to the other facing when idle', () async {
      final controller = await streamingController();

      expect(await controller.switchCamera(), isTrue);
      expect(driver.probedFacings, isNotEmpty);
      expect(driver.probedFacings, everyElement(CameraLensFacing.front));
      expect(controller.capabilities.lensFacing, CameraLensFacing.front);
    });

    test(
      'refuses to flip while a MediaRecorder session is in flight',
      () async {
        final controller = await streamingController(
          recorder: _RecordingInFlightService(),
        );

        expect(await controller.switchCamera(), isFalse);
        expect(
          driver.probedFacings,
          isEmpty,
          reason: 'the live stream feeding the recorder must not be reopened',
        );
        expect(controller.capabilities.lensFacing, CameraLensFacing.back);
        expect(controller.isStreaming, isTrue);
      },
    );
  });
}
