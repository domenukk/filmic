import 'dart:io';
import 'dart:typed_data';

import 'package:filmic_flutter/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic_flutter/src/services/cross_platform_camera_service.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _frameWidth = 96;
const int _frameHeight = 64;
const int _rgbChannels = 3;
const int _previewByte = 0x7F;
const int _iso = 200;
const double _shutterSpeedS = 1 / 125;
const double _focusDistanceM = 1.2;
const String _make = 'Google';
const String _model = 'Pixel Test';
const String _nativeErrorCode = 'CAPTURE_FAILED';

/// What the fake camera stack does when the shutter fires.
enum _ShutterBehavior { noCameraStack, nativeError, jpegFile }

/// Fake driver whose live preview works, so any photo that appears without a
/// negative would have come from the preview (the removed fallback).
class _ShutterFakeDriver implements HardwareCameraDriver {
  _ShutterFakeDriver({required this.behavior, required this.jpegFile});

  final _ShutterBehavior behavior;
  final File jpegFile;
  int previewGrabs = 0;

  static final CapturedRgbCameraFrame _preview = CapturedRgbCameraFrame(
    width: _frameWidth,
    height: _frameHeight,
    rgbBytes: Uint8List(_frameWidth * _frameHeight * _rgbChannels)
      ..fillRange(0, _frameWidth * _frameHeight * _rgbChannels, _previewByte),
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: false,
        deviceMake: _make,
        deviceModel: _model,
        cfaPattern: HardwareCameraCapabilities.noCfaPattern,
        sensorWidth: _frameWidth,
        sensorHeight: _frameHeight,
        lensFacing: lensFacing,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.none,
      );

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    previewGrabs++;
    return _preview;
  }

  /// Like a live camera, the stream stays open until the listener cancels.
  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi(
        (controller) => controller.add(_preview),
      );

  @override
  Stream<GravityVector> gravityVectors() => Stream<GravityVector>.multi(
        (controller) => controller.add(GravityVector.fixedUpright),
      );

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async =>
      switch (behavior) {
        _ShutterBehavior.noCameraStack => null,
        _ShutterBehavior.nativeError =>
          throw const HardwareCaptureFailedException(
            code: _nativeErrorCode,
            message: 'Timed out waiting for JPEG image',
          ),
        _ShutterBehavior.jpegFile => HardwareCameraPhotoPayload(
            tier: HardwareCameraCaptureTier.hardwareJpegFallback,
            width: _frameWidth,
            height: _frameHeight,
            deviceMake: _make,
            deviceModel: _model,
            negatives: <CapturedNegative>[
              FileNegative(path: jpegFile.path, kind: NegativeKind.jpeg),
            ],
            sensorOrientation: SensorMountOrientation.deg90,
            lensFacing: CameraLensFacing.back,
          ),
      };

  @override
  void stopLiveStream() {}
}

void main() {
  late Directory captureDir;
  late File jpegFile;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    captureDir = Directory.systemTemp.createTempSync('filmic_shutter_test_');
    const bridge = FilmicBridgeService();
    final frame = bridge.renderSimulatedViewfinderFrame(
      scene: SyntheticScenePreset.colorCheckerStudio,
      width: _frameWidth,
      height: _frameHeight,
      recipe: bridge.presetForStock(FilmStockId.kodachrome64).recipe,
      stockId: FilmStockId.kodachrome64,
      iso: _iso,
      shutterSpeedS: _shutterSpeedS,
      focusDistanceM: _focusDistanceM,
      timeSec: 0,
      useBayerRawPipeline: false,
    );
    jpegFile =
        File('${captureDir.path}/negative${NegativeKind.jpeg.fileExtension}')
          ..writeAsBytesSync(frame.ungradedBmpBytes);
  });

  tearDown(() => captureDir.deleteSync(recursive: true));

  Future<(ProviderContainer, _ShutterFakeDriver)> liveCamera(
    _ShutterBehavior behavior,
  ) async {
    final driver = _ShutterFakeDriver(behavior: behavior, jpegFile: jpegFile);
    final container = ProviderContainer(
      overrides: <Override>[
        storageOverride(createTestStorageLocations()),
        crossPlatformCameraServiceProvider.overrideWithValue(
          CrossPlatformCameraService(driverOverride: driver),
        ),
      ],
    );
    addTearDown(container.dispose);
    await container
        .read(filmicStudioControllerProvider.notifier)
        .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
    container
        .read(filmicStudioControllerProvider.notifier)
        .selectCaptureMode(CaptureMode.singleFilmJpeg);
    return (container, driver);
  }

  test('no camera stack: typed failure, no preview frame saved as a photo',
      () async {
    final (container, driver) =
        await liveCamera(_ShutterBehavior.noCameraStack);
    final rollBefore =
        container.read(filmicStudioControllerProvider).capturedRoll;
    final grabsBefore = driver.previewGrabs;

    await container
        .read(filmicStudioControllerProvider.notifier)
        .triggerShutterCapture();

    final state = container.read(filmicStudioControllerProvider);
    expect(state.capturedRoll, hasLength(rollBefore.length));
    expect(driver.previewGrabs, grabsBefore);
    final status = state.captureStatus;
    expect(status, isA<CaptureStatusFailed>());
    expect(
      (status as CaptureStatusFailed).errorMessage,
      contains(const HardwareCaptureUnavailableException('').category),
    );
  });

  test('native capture error is surfaced with its code', () async {
    final (container, _) = await liveCamera(_ShutterBehavior.nativeError);
    final rollBefore =
        container.read(filmicStudioControllerProvider).capturedRoll;

    await container
        .read(filmicStudioControllerProvider.notifier)
        .triggerShutterCapture();

    final state = container.read(filmicStudioControllerProvider);
    expect(state.capturedRoll, hasLength(rollBefore.length));
    expect(
      (state.captureStatus as CaptureStatusFailed).errorMessage,
      contains(_nativeErrorCode),
    );
  });

  test('JPEG negative in the capture cache is developed into the roll',
      () async {
    final (container, _) = await liveCamera(_ShutterBehavior.jpegFile);
    final rollBefore =
        container.read(filmicStudioControllerProvider).capturedRoll;

    await container
        .read(filmicStudioControllerProvider.notifier)
        .triggerShutterCapture();

    final state = container.read(filmicStudioControllerProvider);
    expect(state.capturedRoll, hasLength(rollBefore.length + 1));
    expect(
      state.capturedRoll.first.captureTier,
      HardwareCameraCaptureTier.hardwareJpegFallback,
    );
  });
}
