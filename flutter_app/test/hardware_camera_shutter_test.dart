import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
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
enum _ShutterBehavior { noCameraStack, nativeError, jpegFile, rawDngFile }

/// Fake driver whose live preview works, so any photo that appears without a
/// negative would have come from the preview (the removed fallback).
class _ShutterFakeDriver implements HardwareCameraDriver {
  _ShutterFakeDriver({
    required this.behavior,
    required this.jpegFile,
    this.dngFile,
    this.maxSensorWidth = 0,
    this.maxSensorHeight = 0,
  });

  _ShutterBehavior behavior;
  final File jpegFile;
  final File? dngFile;
  final int maxSensorWidth;
  final int maxSensorHeight;
  Future<void>? Function()? captureGate;
  Future<void>? Function(CameraLensFacing facing)? startStreamGate;
  int previewGrabs = 0;
  int captureCalls = 0;
  int halfPressCalls = 0;
  CameraLensFacing activeFacing = CameraLensFacing.back;
  HardwareCaptureRequest? lastCaptureRequest;

  static final CapturedRgbCameraFrame _preview = CapturedRgbCameraFrame(
    width: _frameWidth,
    height: _frameHeight,
    rgbBytes: Uint8List(_frameWidth * _frameHeight * _rgbChannels)
      ..fillRange(0, _frameWidth * _frameHeight * _rgbChannels, _previewByte),
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: behavior == _ShutterBehavior.rawDngFile,
    deviceMake: _make,
    deviceModel: _model,
    cfaPattern: behavior == _ShutterBehavior.rawDngFile
        ? 'RGGB'
        : HardwareCameraCapabilities.noCfaPattern,
    sensorWidth: _frameWidth,
    sensorHeight: _frameHeight,
    maxSensorWidth: maxSensorWidth,
    maxSensorHeight: maxSensorHeight,
    lensFacing: lensFacing,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: behavior == _ShutterBehavior.rawDngFile
        ? RawResolutionMode.standard
        : RawResolutionMode.none,
  );

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    final gate = startStreamGate?.call(lensFacing);
    if (gate != null) {
      await gate;
    }
    activeFacing = lensFacing;
    return true;
  }

  Future<bool> prepareShutterHalfPress() async {
    halfPressCalls++;
    return true;
  }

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
  ) async {
    lastCaptureRequest = request;
    captureCalls++;
    final shotIndex = captureCalls;
    final gate = captureGate?.call();
    if (gate != null) {
      await gate;
    }
    return switch (behavior) {
      _ShutterBehavior.noCameraStack => null,
      _ShutterBehavior.nativeError =>
        throw const HardwareCaptureFailedException(
          code: _nativeErrorCode,
          message: 'Timed out waiting for JPEG image',
        ),
      _ShutterBehavior.jpegFile => () {
        final perShotFile = File(
          '${jpegFile.parent.path}/negative_$shotIndex${NegativeKind.jpeg.fileExtension}',
        )..writeAsBytesSync(jpegFile.readAsBytesSync());
        return HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareJpegFallback,
          width: _frameWidth,
          height: _frameHeight,
          deviceMake: _make,
          deviceModel: _model,
          negatives: <CapturedNegative>[
            FileNegative(path: perShotFile.path, kind: NegativeKind.jpeg),
          ],
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: activeFacing,
        );
      }(),
      _ShutterBehavior.rawDngFile => () {
        final bytes = dngFile!.readAsBytesSync();
        final bd = ByteData.sublistView(bytes);
        final ifdOffset = bd.getUint32(4, Endian.little);
        final count = bd.getUint16(ifdOffset, Endian.little);
        for (var i = 0; i < count; i++) {
          final entryOffset = ifdOffset + 2 + i * 12;
          if (bd.getUint16(entryOffset, Endian.little) == 0x0112) {
            bd.setUint16(
              entryOffset + 8,
              request.tiffOrientation.code,
              Endian.little,
            );
            break;
          }
        }
        dngFile!.writeAsBytesSync(bytes);
        return HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          width: request.preferMaxResolution && maxSensorWidth > 0
              ? maxSensorWidth
              : _frameWidth,
          height: request.preferMaxResolution && maxSensorHeight > 0
              ? maxSensorHeight
              : _frameHeight,
          deviceMake: _make,
          deviceModel: _model,
          negatives: <CapturedNegative>[
            FileNegative(path: dngFile!.path, kind: NegativeKind.dng),
          ],
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
        );
      }(),
    };
  }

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
      recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
      stockId: FilmStockId.chrome64,
      iso: _iso,
      shutterSpeedS: _shutterSpeedS,
      focusDistanceM: _focusDistanceM,
      timeSec: 0,
      useBayerRawPipeline: false,
    );
    jpegFile = File(
      '${captureDir.path}/negative${NegativeKind.jpeg.fileExtension}',
    )..writeAsBytesSync(frame.ungradedBmpBytes);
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

  test(
    'no camera stack: typed failure, no preview frame saved as a photo',
    () async {
      final (container, driver) = await liveCamera(
        _ShutterBehavior.noCameraStack,
      );
      final rollBefore = container
          .read(filmicStudioControllerProvider)
          .capturedRoll;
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
    },
  );

  test('native capture error is surfaced with its code', () async {
    final (container, _) = await liveCamera(_ShutterBehavior.nativeError);
    final rollBefore = container
        .read(filmicStudioControllerProvider)
        .capturedRoll;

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

  test(
    'JPEG negative in the capture cache is developed into the roll',
    () async {
      final (container, _) = await liveCamera(_ShutterBehavior.jpegFile);
      final rollBefore = container
          .read(filmicStudioControllerProvider)
          .capturedRoll;

      await container
          .read(filmicStudioControllerProvider.notifier)
          .triggerShutterCapture();

      final state = container.read(filmicStudioControllerProvider);
      expect(state.capturedRoll, hasLength(rollBefore.length + 1));
      expect(
        state.capturedRoll.first.captureTier,
        HardwareCameraCaptureTier.hardwareJpegFallback,
      );
    },
  );

  test(
    'max-resolution RAW DNG capture and offline re-develop preserve negative and framing',
    () async {
      const bridge = FilmicBridgeService();
      final maxWidth = _frameWidth * 2;
      final maxHeight = _frameHeight * 2;
      final dngBytes = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: maxWidth,
        height: maxHeight,
        iso: _iso,
        shutterSpeedS: _shutterSpeedS,
        focusDistanceM: _focusDistanceM,
      );
      final dngFile = File(
        '${captureDir.path}/max_negative${NegativeKind.dng.fileExtension}',
      )..writeAsBytesSync(dngBytes);

      final locations = createTestStorageLocations();
      final driver = _ShutterFakeDriver(
        behavior: _ShutterBehavior.rawDngFile,
        jpegFile: jpegFile,
        dngFile: dngFile,
        maxSensorWidth: maxWidth,
        maxSensorHeight: maxHeight,
      );
      final container = ProviderContainer(
        overrides: <Override>[
          storageOverride(locations),
          crossPlatformCameraServiceProvider.overrideWithValue(
            CrossPlatformCameraService(driverOverride: driver),
          ),
        ],
      );
      addTearDown(container.dispose);

      final notifier = container.read(filmicStudioControllerProvider.notifier);
      await notifier.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );
      notifier.selectCaptureMode(CaptureMode.singleRawDng);
      notifier.setMaxResolutionCaptureEnabled(true);

      expect(
        container
            .read(filmicStudioControllerProvider)
            .effectiveMaxResolutionCapture,
        isTrue,
      );

      await notifier.triggerShutterCapture();
      expect(driver.lastCaptureRequest?.preferMaxResolution, isTrue);

      final captured = container
          .read(filmicStudioControllerProvider)
          .capturedRoll
          .first;
      expect(captured.summary.hasNegative, isTrue);
      // Sensor is 90° mounted and upright -> rotated 90° CW -> height x width.
      expect(captured.summary.width, maxHeight);
      expect(captured.summary.height, maxWidth);

      // Staged capture-cache DNG has already been moved into roll/FRM-0001/negative.dng;
      // switch to Calibration Bench ("offline") to verify that re-developing the
      // persisted roll negative works offline.
      expect(dngFile.existsSync(), isFalse);
      await notifier.selectFeedSourceMode(
        CameraFeedSourceMode.calibrationBench,
      );
      notifier.updateRecipe(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(framingMask: FramingAspectRatio.ratio16x9.toRust()),
      );
      await notifier.redevelopSelectedCaptureWithActiveRecipe();

      final redeveloped = container
          .read(filmicStudioControllerProvider)
          .capturedRoll
          .first;
      expect(redeveloped.summary.hasNegative, isTrue);
      // 16:9 crop inside a portrait (128x192) oriented frame is 108x192.
      expect(redeveloped.summary.height, maxWidth);
      expect(redeveloped.summary.width, lessThan(maxHeight));
    },
  );

  test(
    'rapid back-to-back prepareShutterHalfPress and triggerShutterCapture burst completes all frames in order without state corruption',
    () async {
      final (container, driver) = await liveCamera(_ShutterBehavior.jpegFile);
      final notifier = container.read(filmicStudioControllerProvider.notifier);
      final rollBefore = container
          .read(filmicStudioControllerProvider)
          .capturedRoll
          .length;

      const burstShots = 5;
      final futures = <Future<void>>[];
      for (var i = 0; i < burstShots; i++) {
        notifier.prepareShutterHalfPress();
        futures.add(notifier.triggerShutterCapture());
      }
      await Future.wait(futures);

      final state = container.read(filmicStudioControllerProvider);
      expect(driver.captureCalls, burstShots);
      expect(state.capturedRoll, hasLength(rollBefore + burstShots));
      expect(state.captureStatus, isNot(isA<CaptureStatusFailed>()));
      expect(state.inFlightCaptureFrameId, isNull);
      expect(state.liveCameraStatus, isA<LiveCameraStreaming>());
      expect(state.capturedRoll.every((r) => !r.isDeveloping), isTrue);
    },
  );

  test(
    'switching cameras concurrently with shutter capture serializes cleanly and keeps liveCameraStatus streaming',
    () async {
      final (container, driver) = await liveCamera(_ShutterBehavior.jpegFile);
      final notifier = container.read(filmicStudioControllerProvider.notifier);

      // 1. Trigger a failed capture first so captureStatus is CaptureStatusFailed,
      //    then verify that switching cameras clears the stale error and waits for
      //    any in-flight capture/switch to settle cleanly.
      driver.behavior = _ShutterBehavior.nativeError;
      await notifier.triggerShutterCapture();
      expect(
        container.read(filmicStudioControllerProvider).captureStatus,
        isA<CaptureStatusFailed>(),
      );

      driver.behavior = _ShutterBehavior.jpegFile;
      final switchCompleter = Completer<void>();
      driver.startStreamGate = (_) => switchCompleter.future;

      // Start flipping camera lens facing and immediately press the shutter while
      // the stream reopen is still in flight.
      final flipFuture = notifier.flipCameraLensFacing();
      expect(
        container.read(filmicStudioControllerProvider).captureStatus,
        isA<CaptureStatusIdle>(),
      );
      final captureDuringSwitchFuture = notifier.triggerShutterCapture();

      // Release the camera switch gate and verify both the switch and the capture succeed.
      switchCompleter.complete();
      await Future.wait(<Future<void>>[flipFuture, captureDuringSwitchFuture]);

      final stateAfter = container.read(filmicStudioControllerProvider);
      expect(
        stateAfter.hardwareCapabilities.lensFacing,
        CameraLensFacing.front,
      );
      expect(stateAfter.liveCameraStatus, isA<LiveCameraStreaming>());
      expect(stateAfter.captureStatus, isNot(isA<CaptureStatusFailed>()));
      expect(stateAfter.capturedRoll, isNotEmpty);
      expect(driver.activeFacing, CameraLensFacing.front);
    },
  );

  testWidgets(
    'viewfinder capture error banner renders at the top without overlapping bottom deck controls and clears on tap',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(430, 932));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final driver = _ShutterFakeDriver(
        behavior: _ShutterBehavior.nativeError,
        jpegFile: jpegFile,
      );
      final locations = createTestStorageLocations();

      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[
            storageOverride(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(driverOverride: driver),
            ),
          ],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      final element = tester.element(find.byType(FilmicStudioShell));
      final container = ProviderScope.containerOf(element);
      final notifier = container.read(filmicStudioControllerProvider.notifier);
      await notifier.selectFeedSourceMode(
        CameraFeedSourceMode.webOrDeviceCamera,
      );
      notifier.selectCaptureMode(CaptureMode.singleFilmJpeg);
      await tester.pump();

      await notifier.triggerShutterCapture();
      await tester.pump();

      final errorBannerFinder = find.byKey(
        const Key('viewfinder_capture_error_banner'),
      );
      final shutterButtonFinder = find.byKey(
        const Key('shutter_release_button'),
      );
      expect(errorBannerFinder, findsOneWidget);
      expect(shutterButtonFinder, findsOneWidget);

      final bannerRect = tester.getRect(errorBannerFinder);
      final shutterButtonRect = tester.getRect(shutterButtonFinder);
      expect(
        bannerRect.bottom,
        lessThan(shutterButtonRect.top),
        reason:
            'Capture error banner must render near the top of the viewfinder and never overlap the bottom shutter controls.',
      );

      // Tapping the banner dismisses the error state immediately.
      await tester.tap(errorBannerFinder);
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).captureStatus,
        isA<CaptureStatusIdle>(),
      );
      expect(errorBannerFinder, findsNothing);
    },
  );
}
