import 'dart:async';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _methodsChannel = MethodChannel(
  HardwareCameraChannelName.methods,
);
const MethodChannel _controlChannel = MethodChannel(
  HardwareCameraChannelName.control,
);

const int _sensorWidth = 4000;
const int _sensorHeight = 3000;
const int _sensorOrientation90 = 90;
const int _displayRot0 = 0;
const int _displayRot90 = 90;
const int _displayRot180 = 180;
const int _displayRot270 = 270;
const Size _unfoldedLandscapeViewport = Size(1104.0, 920.0);
const Size _unfoldedPortraitViewport = Size(920.0, 1104.0);
const Offset _asymmetricTap = Offset(0.22, 0.74);
const double _coordTolerance = 1e-4;
const double _distinctRotationDelta = 0.08;
const double _meteringHalfNorm = defaultMeteringRegionHalfSizeNorm;
const double _slowYawRadPerSec = 0.12;
const double _quietDipRadPerSec = 0.02;
const double _jitterSpikeRadPerSec = 0.25;
const double _microJitterRadPerSec = 0.03;
const int _graceWaitMs = 400;
const int _slowPanStepMs = 150;
const int _quietDipStepMs = 50;
const int _slowPanIterations = 36;
const int _quietDipEveryN = 3;
const int _stillDecayWaitMs = 2000;
const int _stillDecaySteps = 4;
const double _centerNorm = 0.5;
const int _sampleLiveFrameEdge = 4;
const int _rgbChannels = 3;
const int _neutralGrayByte = 128;

class _LiveWbCameraService extends RecordingCameraService {
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  bool throwOnWhiteBalanceLock = false;
  bool _streaming = false;

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _frames.stream;

  void emitSampleFrame() {
    _frames.add(
      CapturedRgbCameraFrame(
        width: _sampleLiveFrameEdge,
        height: _sampleLiveFrameEdge,
        rgbBytes: Uint8List.fromList(
          List<int>.filled(
            _sampleLiveFrameEdge * _sampleLiveFrameEdge * _rgbChannels,
            _neutralGrayByte,
          ),
        ),
      ),
    );
  }

  Future<void> disposeFrames() => _frames.close();

  @override
  bool get isLiveCameraStreaming => _streaming;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
    started: _streaming,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _streaming = true;
    return true;
  }

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
    bool forceHdr10Bit = false,
  }) async {
    _streaming = true;
    return liveStreamState;
  }

  @override
  Future<void> disableLiveCamera() async {
    _streaming = false;
  }

  @override
  Future<bool> setWhiteBalanceLock({required bool locked}) async {
    whiteBalanceLockCalls.add(locked);
    if (throwOnWhiteBalanceLock) {
      throw StateError('simulated hardware WB lock failure');
    }
    return true;
  }
}

SensorRegion _expectedRegion({
  required Size viewport,
  required CaptureOrientation captureOrientation,
  LensFacing lensFacing = LensFacing.back,
}) => mapViewPointToSensor(
  point: ViewPoint(xNorm: _asymmetricTap.dx, yNorm: _asymmetricTap.dy),
  transform: ViewTransform(
    viewportWidth: viewport.width,
    viewportHeight: viewport.height,
    sensorWidth: _sensorWidth,
    sensorHeight: _sensorHeight,
    fit: PreviewFit.cover,
    cropFactor: 1.0,
    aspect: AspectFrame.native,
    sensorOrientationDegrees: _sensorOrientation90,
    lensFacing: lensFacing,
    captureOrientation: captureOrientation,
    regionHalfSizeNorm: _meteringHalfNorm,
  ),
);

Future<(ProviderContainer, FilmicStudioController, List<Map<Object?, Object?>>)>
_mountAndroidController({
  required bool fixedFocusFront,
  required DateTime Function() clockNow,
}) async {
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final focusCalls = <Map<Object?, Object?>>[];
  messenger
    ..setMockMethodCallHandler(_methodsChannel, (call) async {
      if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
        return <String, Object?>{
          HardwareCameraKey.hasCameraHardware: true,
          HardwareCameraKey.supportsRawSensor: !fixedFocusFront,
          HardwareCameraKey.cameraId: fixedFocusFront ? '1' : '0',
          HardwareCameraKey.deviceMake: 'Google',
          HardwareCameraKey.deviceModel: 'Pixel Fold Test',
          HardwareCameraKey.cfaPattern: 'RGGB',
          HardwareCameraKey.sensorWidth: _sensorWidth,
          HardwareCameraKey.sensorHeight: _sensorHeight,
          HardwareCameraKey.lensFacing: fixedFocusFront ? 'front' : 'back',
          HardwareCameraKey.sensorOrientationDegrees: _sensorOrientation90,
          HardwareCameraKey.rawResolutionMode: 'standard',
          HardwareCameraKey.supportsFocusRegions: !fixedFocusFront,
          HardwareCameraKey.supportsExposureRegions: true,
          HardwareCameraKey.supportsAeLock: true,
          HardwareCameraKey.supportsAfLock: !fixedFocusFront,
          HardwareCameraKey.supportsManualFocus: !fixedFocusFront,
          HardwareCameraKey.minFocusDistanceDiopters: fixedFocusFront
              ? 0.0
              : 10.0,
        };
      }
      if (call.method == HardwareCameraMethod.startLiveStream.wire) {
        return <String, Object?>{
          HardwareCameraKey.started: true,
          HardwareCameraKey.previewRenderMode: 'engineFrameStream',
        };
      }
      if (call.method == HardwareCameraMethod.setFocusMeteringPoint.wire) {
        focusCalls.add(
          Map<Object?, Object?>.from(call.arguments as Map<Object?, Object?>),
        );
        return true;
      }
      if (call.method == HardwareCameraMethod.queryGpsLocation.wire) {
        return <Object?, Object?>{
          HardwareCameraKey.status: HardwareGpsStatus.unavailable.wire,
        };
      }
      return true;
    })
    ..setMockMethodCallHandler(_controlChannel, (call) async {
      if (call.method == HardwareCameraMethod.setFocusMeteringPoint.wire) {
        focusCalls.add(
          Map<Object?, Object?>.from(call.arguments as Map<Object?, Object?>),
        );
      }
      if (call.method == HardwareCameraMethod.queryGpsLocation.wire) {
        return <Object?, Object?>{
          HardwareCameraKey.status: HardwareGpsStatus.unavailable.wire,
        };
      }
      return true;
    });

  final camController = PlatformWebCameraController(
    platformOverride: HostCameraPlatform.android,
  );
  addTearDown(() {
    camController.dispose();
    messenger
      ..setMockMethodCallHandler(_methodsChannel, null)
      ..setMockMethodCallHandler(_controlChannel, null);
  });
  final container = createTestContainer(
    installCameraMock: false,
    extraOverrides: <Override>[
      crossPlatformCameraServiceProvider.overrideWithValue(
        CrossPlatformCameraService(controllerOverride: camController),
      ),
    ],
  );
  addTearDown(container.dispose);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  controller.debugClockNow = clockNow;
  await controller.connectLiveCamera();
  return (container, controller, focusCalls);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Finding #3: AF tap mapping uses displayRotationDegrees', () {
    test(
      'ignores gravity drift on rotation-locked sideways foldable and tracks 90/180/270 surface rotations',
      () async {
        final now = DateTime.utc(2026, 12, 4, 4, 0, 0);
        final (container, controller, _) = await _mountAndroidController(
          fixedFocusFront: false,
          clockNow: () => now,
        );

        // (a) Rotation-locked unfolded foldable held sideways:
        // isLandscape == true, displayRotationDegrees == 0, gravity == deg90.
        await controller.adaptViewfinderOrientation(isLandscape: true);
        controller.updateDisplayRotationDegrees(_displayRot0);
        controller.updateGravity(
          const GravityVector(
            x: 1.0,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        expect(
          container.read(filmicStudioControllerProvider).captureOrientation,
          CaptureOrientation.deg90,
        );
        await controller.tapFocusAndMeterAt(
          _asymmetricTap,
          viewportSize: _unfoldedLandscapeViewport,
        );
        final lockedSidewaysRegion = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .lastMappedSensorRegion!;
        final expectedRot0 = _expectedRegion(
          viewport: _unfoldedLandscapeViewport,
          captureOrientation: CaptureOrientation.deg0,
        );
        expect(
          lockedSidewaysRegion.normX,
          closeTo(expectedRot0.normX, _coordTolerance),
        );
        expect(
          lockedSidewaysRegion.normY,
          closeTo(expectedRot0.normY, _coordTolerance),
        );

        // (b) Unfolded foldable rotated to portrait window:
        // isLandscape == false, displayRotationDegrees == 90 -> CaptureOrientation.deg270.
        await controller.adaptViewfinderOrientation(isLandscape: false);
        controller.updateDisplayRotationDegrees(_displayRot90);
        await controller.tapFocusAndMeterAt(
          _asymmetricTap,
          viewportSize: _unfoldedPortraitViewport,
        );
        final portraitRot90Region = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .lastMappedSensorRegion!;
        final expectedRot90 = _expectedRegion(
          viewport: _unfoldedPortraitViewport,
          captureOrientation: CaptureOrientation.deg270,
        );
        final wrongPortraitDeg0 = _expectedRegion(
          viewport: _unfoldedPortraitViewport,
          captureOrientation: CaptureOrientation.deg0,
        );
        expect(
          portraitRot90Region.normX,
          closeTo(expectedRot90.normX, _coordTolerance),
        );
        expect(
          portraitRot90Region.normY,
          closeTo(expectedRot90.normY, _coordTolerance),
        );
        expect(
          (portraitRot90Region.normX - wrongPortraitDeg0.normX).abs() +
              (portraitRot90Region.normY - wrongPortraitDeg0.normY).abs(),
          greaterThan(_distinctRotationDelta),
        );

        // (c) Inverted portrait: displayRotationDegrees == 180 -> CaptureOrientation.deg180.
        controller.updateDisplayRotationDegrees(_displayRot180);
        await controller.tapFocusAndMeterAt(
          _asymmetricTap,
          viewportSize: _unfoldedPortraitViewport,
        );
        final invertedRegion = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .lastMappedSensorRegion!;
        final expectedRot180 = _expectedRegion(
          viewport: _unfoldedPortraitViewport,
          captureOrientation: CaptureOrientation.deg180,
        );
        expect(
          invertedRegion.normX,
          closeTo(expectedRot180.normX, _coordTolerance),
        );
        expect(
          invertedRegion.normY,
          closeTo(expectedRot180.normY, _coordTolerance),
        );

        // (d) 270 deg CCW surface rotation -> CaptureOrientation.deg90.
        controller.updateDisplayRotationDegrees(_displayRot270);
        await controller.tapFocusAndMeterAt(
          _asymmetricTap,
          viewportSize: _unfoldedPortraitViewport,
        );
        final rot270Region = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .lastMappedSensorRegion!;
        final expectedRot270 = _expectedRegion(
          viewport: _unfoldedPortraitViewport,
          captureOrientation: CaptureOrientation.deg90,
        );
        expect(
          rot270Region.normX,
          closeTo(expectedRot270.normX, _coordTolerance),
        );
        expect(
          rot270Region.normY,
          closeTo(expectedRot270.normY, _coordTolerance),
        );
      },
    );
  });

  group('Finding #7: toggleWhiteBalanceLock', () {
    test(
      'locks smartAwb on first call, unlocks back to AWB on second call',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isTrue,
        );

        controller.toggleWhiteBalanceLock();
        final lockedState = container.read(filmicStudioControllerProvider);
        expect(lockedState.activeRecipe.smartAwb, isFalse);
        expect(lockedState.hasManualWbOverride, isTrue);

        // Direct one-shot calibration remains idempotently locked while re-sampling.
        controller.triggerOneShotAwbCalibration();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isFalse,
        );

        // Toggling while locked restores smartAwb back to true.
        controller.toggleWhiteBalanceLock();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isTrue,
        );
      },
    );

    test(
      'forwards setWhiteBalanceLock on live camera for toggle, setSmartAwb, reset, and handles errors cleanly',
      () async {
        final fakeCamera = _LiveWbCameraService();
        addTearDown(fakeCamera.disposeFrames);
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(fakeCamera),
          ],
        );
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Calibration bench must not dispatch hardware WB lock calls.
        await selectCalibrationBench(container);
        controller.setSmartAwb(false);
        controller.setSmartAwb(true);
        expect(fakeCamera.whiteBalanceLockCalls, isEmpty);

        // Connect live camera and feed a frame so one-shot AWB calibration succeeds.
        await controller.connectLiveCamera();
        fakeCamera.emitSampleFrame();
        await Future<void>.delayed(Duration.zero);
        fakeCamera.whiteBalanceLockCalls.clear();

        controller.setSmartAwb(false);
        await Future<void>.delayed(Duration.zero);
        expect(fakeCamera.whiteBalanceLockCalls, equals(<bool>[true]));

        // Toggling while locked unlocks back to smartAwb: true and releases HW WB lock.
        controller.toggleWhiteBalanceLock();
        await Future<void>.delayed(Duration.zero);
        expect(fakeCamera.whiteBalanceLockCalls, equals(<bool>[true, false]));

        // Toggling while unlocked calibrates from live frame and locks HW WB.
        controller.toggleWhiteBalanceLock();
        await Future<void>.delayed(Duration.zero);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isFalse,
        );
        expect(
          fakeCamera.whiteBalanceLockCalls,
          equals(<bool>[true, false, true]),
        );

        // Resetting active recipe restores smartAwb: true and clears HW WB lock.
        controller.resetRecipeToActiveStockDefault();
        await Future<void>.delayed(Duration.zero);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isTrue,
        );
        expect(
          fakeCamera.whiteBalanceLockCalls,
          equals(<bool>[true, false, true, false]),
        );

        // Hardware error from setWhiteBalanceLock is caught and logged without crashing.
        fakeCamera.throwOnWhiteBalanceLock = true;
        controller.setSmartAwb(false);
        await Future<void>.delayed(Duration.zero);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isFalse,
        );
        expect(
          fakeCamera.whiteBalanceLockCalls,
          equals(<bool>[true, false, true, false, true]),
        );
      },
    );
  });

  group('Finding #8: symmetric preview overlay mutual exclusion', () {
    test(
      'False Color clears Gamut Check and Channel Isolation and vice versa',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        FilmRecipe recipe() =>
            container.read(filmicStudioControllerProvider).activeRecipe;

        controller
          ..setGamutWarningSpace(GamutWarningSpace.rec709)
          ..setChannelIsolationMode(ChannelIsolationMode.red);
        expect(recipe().gamutWarningSpace, GamutWarningSpace.rec709);
        expect(recipe().channelIsolationMode, ChannelIsolationMode.red);
        expect(recipe().falseColorEnabled, isFalse);

        // Enabling False Color clears both Gamut Check and Channel Isolation.
        controller.toggleFalseColor();
        expect(recipe().falseColorEnabled, isTrue);
        expect(recipe().gamutWarningSpace, GamutWarningSpace.off);
        expect(recipe().channelIsolationMode, ChannelIsolationMode.off);

        // Enabling Gamut Check clears False Color.
        controller.setGamutWarningSpace(GamutWarningSpace.displayP3);
        expect(recipe().gamutWarningSpace, GamutWarningSpace.displayP3);
        expect(recipe().falseColorEnabled, isFalse);

        // Re-enabling False Color clears Gamut Check again.
        controller.toggleFalseColor();
        expect(recipe().falseColorEnabled, isTrue);
        expect(recipe().gamutWarningSpace, GamutWarningSpace.off);

        // Enabling Channel Isolation clears False Color.
        controller.setChannelIsolationMode(ChannelIsolationMode.luminance);
        expect(recipe().channelIsolationMode, ChannelIsolationMode.luminance);
        expect(recipe().falseColorEnabled, isFalse);

        // Clearing Channel Isolation to off leaves False Color off.
        controller.setChannelIsolationMode(ChannelIsolationMode.off);
        expect(recipe().channelIsolationMode, ChannelIsolationMode.off);
        expect(recipe().falseColorEnabled, isFalse);
      },
    );
  });

  group('Finding #11: gyro pan decay and full-frame metering reset', () {
    test(
      'slow smooth yaw pan with quiet dips releases fixed-focus AE reticle while micro jitter decays',
      () async {
        var now = DateTime.utc(2026, 12, 4, 4, 10, 0);
        final (container, controller, _) = await _mountAndroidController(
          fixedFocusFront: true,
          clockNow: () => now,
        );

        await controller.tapFocusAndMeterAt(_asymmetricTap);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          equals(_asymmetricTap),
        );

        // Brief jitter bump followed by prolonged micro jitter must decay without releasing.
        now = now.add(const Duration(milliseconds: _graceWaitMs));
        controller.updateGyroMotion(_jitterSpikeRadPerSec);
        for (var i = 0; i < _stillDecaySteps; i++) {
          now = now.add(const Duration(milliseconds: _stillDecayWaitMs));
          controller.updateGyroMotion(_microJitterRadPerSec);
        }
        await Future<void>.delayed(Duration.zero);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          equals(_asymmetricTap),
        );

        // Slow smooth yaw pan (0.12 rad/s < 0.15 shake threshold) with intermittent quiet frames
        // accumulates across dips via exponential decay and releases the reticle.
        for (var i = 0; i < _slowPanIterations; i++) {
          final isDip = i > 0 && i % _quietDipEveryN == 0;
          now = now.add(
            Duration(milliseconds: isDip ? _quietDipStepMs : _slowPanStepMs),
          );
          controller.updateGyroMotion(
            isDip ? _quietDipRadPerSec : _slowYawRadPerSec,
          );
        }
        await Future<void>.delayed(Duration.zero);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          isNull,
        );
      },
    );

    test(
      'clearTapFocusReticle dispatches full-frame sensor rect when no tracked subject is active',
      () async {
        final now = DateTime.utc(2026, 12, 4, 4, 20, 0);
        final (
          container,
          controller,
          focusCalls,
        ) = await _mountAndroidController(
          fixedFocusFront: false,
          clockNow: () => now,
        );

        await controller.tapFocusAndMeterAt(_asymmetricTap);
        focusCalls.clear();

        await controller.clearTapFocusReticle();
        expect(focusCalls, isNotEmpty);
        final resetCall = focusCalls.last;
        expect(resetCall[HardwareCameraArg.sensorLeft], equals(0));
        expect(resetCall[HardwareCameraArg.sensorTop], equals(0));
        expect(resetCall[HardwareCameraArg.sensorRight], equals(_sensorWidth));
        expect(
          resetCall[HardwareCameraArg.sensorBottom],
          equals(_sensorHeight),
        );
        expect(resetCall[HardwareCameraArg.continuousTracking], isTrue);
        expect(
          resetCall[HardwareCameraArg.normX],
          closeTo(_centerNorm, _coordTolerance),
        );
        expect(
          resetCall[HardwareCameraArg.normY],
          closeTo(_centerNorm, _coordTolerance),
        );

        final region = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .lastMappedSensorRegion!;
        expect(region.left, equals(0));
        expect(region.top, equals(0));
        expect(region.right, equals(_sensorWidth));
        expect(region.bottom, equals(_sensorHeight));
      },
    );
  });
}
