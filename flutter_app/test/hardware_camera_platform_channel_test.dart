import 'dart:async';

import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _methods = MethodChannel(HardwareCameraChannelName.methods);
const MethodChannel _controlChannel = MethodChannel(
  HardwareCameraChannelName.control,
);
const EventChannel _orientation = EventChannel(
  HardwareCameraChannelName.orientation,
);

const int _previewWidth = 4;
const int _previewHeight = 2;
const int _rgbChannels = 3;
const int _sensorWidth = 4032;
const int _sensorHeight = 3024;
const int _backSensorMount = 90;
const int _iso = 200;
const double _shutterSpeedS = 1 / 60;
const String _dngPath = '/cache/captures/filmic_7.dng';
const String _captureFailedCode = 'CAPTURE_FAILED';
const String _pollFailedCode = 'PREVIEW_UNAVAILABLE';
const String _gravityUnavailableCode = 'GRAVITY_SENSOR_UNAVAILABLE';
const Duration _streamTimeout = Duration(seconds: 5);
const int _frontSensorWidth = 1920;
const int _frontSensorHeight = 1080;
const int _frontSensorMount = 270;
const int _minIsoGuardrail = 100;
const int _maxIsoGuardrail = 800;
const int _fastestExposureNs = 250000;
const int _slowestExposureNs = 8000000;
const int _zeroLimit = 0;
const double _nanosPerSecond = 1e9;
const double _focal50Mm = 50.0;
const double _defaultSafetyFactor = 1.0;
const double _safetyFactor1_5 = 1.5;
const double _zeroShutterS = 0.0;
const double _shutterTolerance = 1e-6;
const int _expectedAutoExposureKeyCount = 9;
const double _fastestShutter1_4000 = 1.0 / 4000.0;
const double _boundedShutter1_125 = 1.0 / 125.0;
const int _maxRes48MpWidth = 8064;
const int _maxRes48MpHeight = 6048;
const String _iosDeviceMake = 'Apple';
const String _iosDeviceModel = 'iPhone16,2 (Back Camera)';
const String _iosCfaFromDng = 'DNG_TAG';
const String _maxResDngPath = '/cache/captures/filmic_48mp_pro_raw.dng';
const String _dngOnlyBasename = 'filmic_dng_only';
const String _videoOnlyBasename = 'filmic_clip_01';
const String _videoClipPath = '/cache/captures/filmic_clip_01.mp4';
const String _savedDngAssetUri = 'local-id-dng-001';
const String _savedVideoAssetUri = 'local-id-video-001';
const String _invalidArgumentCode = 'INVALID_ARGUMENT';

/// Portrait phone reading from Android after sign/unit normalization.
const double _uprightY = -1;

const HardwareCaptureRequest _rawRequest = HardwareCaptureRequest(
  mode: CaptureMode.singleRawDng,
  iso: _iso,
  shutterSpeedS: _shutterSpeedS,
  tiffOrientation: TiffOrientation.rotate270,
);

Map<String, Object?> _capabilities() => <String, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.cameraId: '0',
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Cuttlefish',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: _sensorWidth,
  HardwareCameraKey.sensorHeight: _sensorHeight,
  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
  HardwareCameraKey.sensorOrientationDegrees: _backSensorMount,
  HardwareCameraKey.rawResolutionMode: RawResolutionMode.standard.wire,
  HardwareCameraKey.fallbackReason: null,
};

Map<String, Object?> _rawPayload() => <String, Object?>{
  HardwareCameraKey.tier: HardwareCameraCaptureTier.hardwareRaw16Dng.wire,
  HardwareCameraKey.width: _sensorWidth,
  HardwareCameraKey.height: _sensorHeight,
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Cuttlefish',
  HardwareCameraKey.negatives: <Object?>[
    <String, Object?>{
      HardwareCameraKey.path: _dngPath,
      HardwareCameraKey.kind: NegativeKind.dng.wire,
    },
  ],
  HardwareCameraKey.sensorOrientationDegrees: _backSensorMount,
  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
  HardwareCameraKey.fallbackReason: null,
};

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    messenger
      ..setMockMethodCallHandler(_methods, null)
      ..setMockMethodCallHandler(_controlChannel, null)
      ..setMockStreamHandler(_orientation, null);
  });

  _registerCaptureStillPhotoTests(messenger);
  _registerPreviewFramesTests(messenger);
  _registerGravityVectorTests(messenger);
  _registerSwitchCameraTests(messenger);
  _registerAutoExposureDispatchTests(messenger);
  _registerControllerReciprocalSyncTests(messenger);
  _registerBoundedCaptureRequestTests(messenger);
  _registerMaxResolutionAndSystemLibrarySaveTests(messenger);
}

PlatformWebCameraController _androidController() =>
    PlatformWebCameraController(platformOverride: HostCameraPlatform.android);

PlatformWebCameraController _iosController() =>
    PlatformWebCameraController(platformOverride: HostCameraPlatform.ios);

PlatformWebCameraController _macController() =>
    PlatformWebCameraController(platformOverride: HostCameraPlatform.macos);

void _registerCaptureStillPhotoTests(TestDefaultBinaryMessenger messenger) {
  group('captureStillPhoto over the method channel', () {
    test('sends typed request and returns the cached DNG path', () async {
      final calls = <MethodCall>[];
      messenger.setMockMethodCallHandler(_methods, (call) async {
        calls.add(call);
        return _rawPayload();
      });

      final payload = await _androidController().captureStillPhoto(_rawRequest);

      expect(calls.single.method, HardwareCameraMethod.captureStillPhoto.wire);
      final args = calls.single.arguments as Map<Object?, Object?>;
      expect(
        args[HardwareCameraArg.captureMode],
        CaptureMode.singleRawDng.name,
      );
      expect(
        args[HardwareCameraArg.tiffOrientation],
        TiffOrientation.rotate270.code,
      );
      final negative = payload!.negatives.single as FileNegative;
      expect(negative.path, _dngPath);
      expect(payload.sensorOrientationDegrees, _backSensorMount);
    });

    test('native error surfaces as HardwareCaptureFailedException', () async {
      messenger.setMockMethodCallHandler(_methods, (call) async {
        throw PlatformException(
          code: _captureFailedCode,
          message: 'Timed out waiting for RAW_SENSOR image',
        );
      });

      await expectLater(
        _androidController().captureStillPhoto(_rawRequest),
        throwsA(
          isA<HardwareCaptureFailedException>().having(
            (e) => e.code,
            'code',
            _captureFailedCode,
          ),
        ),
      );
    });

    test('null native result is a protocol error, not a silent null', () async {
      messenger.setMockMethodCallHandler(_methods, (call) async => null);

      await expectLater(
        _androidController().captureStillPhoto(_rawRequest),
        throwsA(isA<HardwareCameraProtocolException>()),
      );
    });
  });
}

void _registerPreviewFramesTests(TestDefaultBinaryMessenger messenger) {
  group('previewFrames', () {
    test(
      'emits polled frames and typed poll errors from the existing timer',
      () async {
        var pollCount = 0;
        final previewBytes = Uint8List(
          _previewWidth * _previewHeight * _rgbChannels,
        );
        messenger.setMockMethodCallHandler(_methods, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _capabilities();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return true;
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            pollCount++;
            if (pollCount > 1) {
              throw PlatformException(code: _pollFailedCode);
            }
            return <String, Object?>{
              HardwareCameraKey.width: _previewWidth,
              HardwareCameraKey.height: _previewHeight,
              HardwareCameraKey.rgbBytes: previewBytes,
            };
          }
          return null;
        });
        final controller = _androidController();
        final frame = Completer<CapturedRgbCameraFrame>();
        final error = Completer<Object>();
        final subscription = controller.previewFrames.listen(
          (f) => frame.isCompleted ? null : frame.complete(f),
          onError: (Object e) => error.isCompleted ? null : error.complete(e),
        );
        addTearDown(subscription.cancel);
        addTearDown(controller.stopVideoStream);

        final started = await controller.startVideoStream(
          targetWidth: _previewWidth,
          targetHeight: _previewHeight,
        );

        expect(started, isTrue);
        final first = await frame.future.timeout(_streamTimeout);
        expect(first.width, _previewWidth);
        expect(first.rgbBytes, hasLength(previewBytes.length));
        expect(
          await error.future.timeout(_streamTimeout),
          isA<PreviewFramePollException>(),
        );
      },
    );
  });
}

void _registerGravityVectorTests(TestDefaultBinaryMessenger messenger) {
  group('gravityVectors', () {
    test(
      'Android events decode; sensor errors become GravitySensorException',
      () async {
        messenger.setMockStreamHandler(
          _orientation,
          MockStreamHandler.inline(
            onListen: (arguments, sink) {
              sink
                ..success(<String, Object?>{
                  HardwareCameraKey.gravityX: 0.0,
                  HardwareCameraKey.gravityY: _uprightY,
                  HardwareCameraKey.gravityZ: 0.0,
                  HardwareCameraKey.gravitySource: GravitySource.gravity.wire,
                })
                ..error(code: _gravityUnavailableCode, message: 'no sensor');
            },
          ),
        );
        final vectors = <GravityVector>[];
        final errors = <Object>[];
        final done = Completer<void>();
        final subscription = _androidController().gravityVectors.listen(
          vectors.add,
          onError: (Object e) {
            errors.add(e);
            done.complete();
          },
        );
        addTearDown(subscription.cancel);

        await done.future.timeout(_streamTimeout);

        expect(vectors.single.y, _uprightY);
        expect(vectors.single.source, GravitySource.gravity);
        expect(errors.single, isA<GravitySensorException>());
      },
    );

    test('desktop reports a single fixed upright vector', () async {
      final controller = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.linux,
      );
      final vectors = await controller.gravityVectors.toList();
      expect(vectors.single.source, GravitySource.fixed);
      expect(vectors.single.y, _uprightY);
    });
  });
}

void _registerSwitchCameraTests(TestDefaultBinaryMessenger messenger) {
  group('switchCamera over the method channel', () {
    Map<String, Object?> frontCapabilities() => <String, Object?>{
      ..._capabilities(),
      HardwareCameraKey.supportsRawSensor: false,
      HardwareCameraKey.cameraId: '1',
      HardwareCameraKey.deviceModel: 'Cuttlefish Front',
      HardwareCameraKey.sensorWidth: _frontSensorWidth,
      HardwareCameraKey.sensorHeight: _frontSensorHeight,
      HardwareCameraKey.lensFacing: CameraLensFacing.front.wire,
      HardwareCameraKey.sensorOrientationDegrees: _frontSensorMount,
    };

    test(
      'switches camera and invokes selectPhysicalCamera on dual-camera device',
      () async {
        final calls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_methods, (call) async {
          calls.add(call);
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            final args = call.arguments as Map<Object?, Object?>?;
            final facing = args?[HardwareCameraArg.lensFacing];
            if (facing == CameraLensFacing.front.wire) {
              return frontCapabilities();
            }
            return _capabilities();
          }
          if (call.method == HardwareCameraMethod.selectPhysicalCamera.wire) {
            return true;
          }
          return true;
        });

        final controller = _androidController();
        await controller.probeCapabilities();
        expect(controller.capabilities.lensFacing, CameraLensFacing.back);

        final switched = await controller.switchCamera();
        expect(switched, isTrue);
        expect(controller.capabilities.lensFacing, CameraLensFacing.front);
        expect(controller.capabilities.cameraId, '1');

        final selectCalls = calls.where(
          (c) => c.method == HardwareCameraMethod.selectPhysicalCamera.wire,
        );
        expect(selectCalls, isNotEmpty);
        final selectArgs =
            selectCalls.single.arguments as Map<Object?, Object?>;
        expect(selectArgs[HardwareCameraArg.cameraId], '1');
      },
    );

    test('returns false when secondary camera is unavailable', () async {
      messenger.setMockMethodCallHandler(_methods, (call) async {
        if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
          final args = call.arguments as Map<Object?, Object?>?;
          final facing = args?[HardwareCameraArg.lensFacing];
          if (facing == CameraLensFacing.front.wire) {
            return <String, Object?>{
              HardwareCameraKey.hasCameraHardware: false,
              HardwareCameraKey.fallbackReason: 'No front camera',
            };
          }
          return _capabilities();
        }
        return true;
      });

      final controller = _androidController();
      await controller.probeCapabilities();
      expect(controller.capabilities.lensFacing, CameraLensFacing.back);

      final switched = await controller.switchCamera();
      expect(switched, isFalse);
      expect(controller.capabilities.lensFacing, CameraLensFacing.back);
    });
  });
}

void _registerAutoExposureDispatchTests(TestDefaultBinaryMessenger messenger) {
  group('setAutoExposureLimits over the method channel', () {
    test(
      'dispatches all 9 typed guardrail and 1/f reciprocal keys and accepts bool and macOS applied map responses',
      () async {
        final calls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_methods, (call) async {
          calls.add(call);
          if (calls.length == 1) {
            return true;
          }
          return <String, Object?>{'applied': true};
        });

        const guardrails = AutoExposureGuardrails(
          minIso: MinIsoPreset.iso100,
          maxIso: MaxIsoPreset.iso800,
          minShutter: MinShutterPreset.reciprocalFocal,
          maxShutter: MaxShutterPreset.s1_4000,
        );
        final slowestS = guardrails.effectiveSlowestShutterS(_focal50Mm);
        final fastestS = guardrails.maxShutter.seconds;
        final slowestNs = (slowestS * _nanosPerSecond).round();
        final fastestNs = (fastestS * _nanosPerSecond).round();

        final service = CrossPlatformCameraService(
          controllerOverride: _androidController(),
        );
        final androidApplied = await service.setAutoExposureLimits(
          minExposureTimeNs: fastestNs,
          maxExposureTimeNs: slowestNs,
          minIso: guardrails.minIso.isoValue,
          maxIso: guardrails.maxIso.isoValue,
          slowestShutterSeconds: slowestS,
          fastestShutterSeconds: fastestS,
          enforceReciprocalShutter: true,
          reciprocalSafetyFactor: _safetyFactor1_5,
          effectiveFocalLengthMm: _focal50Mm,
        );
        expect(androidApplied, isTrue);

        final macApplied = await _macController().setAutoExposureLimits(
          minExposureTimeNs: _zeroLimit,
          maxExposureTimeNs: _zeroLimit,
          minIso: _zeroLimit,
          maxIso: _zeroLimit,
        );
        expect(macApplied, isTrue);

        expect(calls, hasLength(2));
        expect(
          calls.first.method,
          HardwareCameraMethod.setAutoExposureLimits.wire,
        );
        expect(calls.first.arguments, <String, Object?>{
          HardwareCameraArg.minExposureTimeNs: _fastestExposureNs,
          HardwareCameraArg.maxExposureTimeNs: (_nanosPerSecond / _focal50Mm)
              .round(),
          HardwareCameraArg.minIso: _minIsoGuardrail,
          HardwareCameraArg.maxIso: _maxIsoGuardrail,
          HardwareCameraArg.slowestShutterSeconds: slowestS,
          HardwareCameraArg.fastestShutterSeconds: fastestS,
          HardwareCameraArg.enforceReciprocalShutter: true,
          HardwareCameraArg.reciprocalSafetyFactor: _safetyFactor1_5,
          HardwareCameraArg.effectiveFocalLengthMm: _focal50Mm,
        });
        expect(calls.last.arguments, <String, Object?>{
          HardwareCameraArg.minExposureTimeNs: _zeroLimit,
          HardwareCameraArg.maxExposureTimeNs: _zeroLimit,
          HardwareCameraArg.minIso: _zeroLimit,
          HardwareCameraArg.maxIso: _zeroLimit,
          HardwareCameraArg.slowestShutterSeconds: _zeroShutterS,
          HardwareCameraArg.fastestShutterSeconds: _zeroShutterS,
          HardwareCameraArg.enforceReciprocalShutter: false,
          HardwareCameraArg.reciprocalSafetyFactor: _defaultSafetyFactor,
          HardwareCameraArg.effectiveFocalLengthMm: _zeroShutterS,
        });
      },
    );
  });
}

void _registerControllerReciprocalSyncTests(
  TestDefaultBinaryMessenger messenger,
) {
  group('FilmicStudioController syncHardwareAutoExposureLimits', () {
    test(
      'pushes all 9 guardrail and 1/f reciprocal keys from production controller state',
      () async {
        final aeCalls = <Map<Object?, Object?>>[];
        messenger.setMockMethodCallHandler(_methods, (call) async {
          if (call.method == HardwareCameraMethod.setAutoExposureLimits.wire) {
            aeCalls.add(call.arguments as Map<Object?, Object?>);
            return true;
          }
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _capabilities();
          }
          return true;
        });
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(
                controllerOverride: _androidController(),
              ),
            ),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..setMinShutterPreset(MinShutterPreset.reciprocalFocal)
              ..setMaxShutterPreset(MaxShutterPreset.s1_4000)
              ..setMinIsoPreset(MinIsoPreset.iso100)
              ..setMaxIsoPreset(MaxIsoPreset.iso800);
        await Future<void>.delayed(Duration.zero);

        expect(aeCalls, isNotEmpty);
        final activeArgs = aeCalls.last;
        expect(activeArgs, hasLength(_expectedAutoExposureKeyCount));
        expect(activeArgs[HardwareCameraArg.enforceReciprocalShutter], isTrue);
        expect(
          activeArgs[HardwareCameraArg.reciprocalSafetyFactor],
          _defaultSafetyFactor,
        );
        final focalMm =
            activeArgs[HardwareCameraArg.effectiveFocalLengthMm] as double;
        expect(focalMm, greaterThan(_zeroShutterS));
        expect(
          activeArgs[HardwareCameraArg.slowestShutterSeconds],
          closeTo(1.0 / focalMm, _shutterTolerance),
        );
        expect(
          activeArgs[HardwareCameraArg.fastestShutterSeconds],
          _fastestShutter1_4000,
        );

        await controller.setAutoExposure(false);
        await Future<void>.delayed(Duration.zero);
        final disabledArgs = aeCalls.last;
        expect(disabledArgs, hasLength(_expectedAutoExposureKeyCount));
        expect(
          disabledArgs[HardwareCameraArg.enforceReciprocalShutter],
          isFalse,
        );
        expect(disabledArgs[HardwareCameraArg.minExposureTimeNs], _zeroLimit);
        expect(disabledArgs[HardwareCameraArg.maxExposureTimeNs], _zeroLimit);
      },
    );
  });
}

void _registerBoundedCaptureRequestTests(TestDefaultBinaryMessenger messenger) {
  group('bounded capture request and guardrail error handling', () {
    test(
      'encodes enforceBoundedExposure on HardwareCaptureRequest and surfaces native errors',
      () async {
        final calls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_methods, (call) async {
          calls.add(call);
          if (call.method == HardwareCameraMethod.setAutoExposureLimits.wire) {
            throw PlatformException(
              code: _captureFailedCode,
              message: 'AE guardrail configure error',
            );
          }
          return _rawPayload();
        });

        const boundedCapture = HardwareCaptureRequest(
          mode: CaptureMode.singleRawDng,
          iso: _maxIsoGuardrail,
          shutterSpeedS: _boundedShutter1_125,
          tiffOrientation: TiffOrientation.normal,
          enforceBoundedExposure: true,
        );
        final payload = await _androidController().captureStillPhoto(
          boundedCapture,
        );
        expect(payload, isNotNull);
        final captureArgs = calls.single.arguments as Map<Object?, Object?>;
        expect(captureArgs[HardwareCameraArg.enforceBoundedExposure], isTrue);

        await expectLater(
          _androidController().setAutoExposureLimits(
            minExposureTimeNs: _fastestExposureNs,
            maxExposureTimeNs: _slowestExposureNs,
            minIso: _minIsoGuardrail,
            maxIso: _maxIsoGuardrail,
          ),
          throwsA(isA<HardwareCaptureFailedException>()),
        );
      },
    );
  });
}

void _registerMaxResolutionAndSystemLibrarySaveTests(
  TestDefaultBinaryMessenger messenger,
) {
  group('iOS 48MP preferMaxResolution and saveToSystemLibrary wire contracts', () {
    test(
      'dispatches preferMaxResolution: true on iOS captureStillPhoto and decodes 48MP capabilities',
      () async {
        final calls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_methods, (call) async {
          calls.add(call);
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return <String, Object?>{
              ..._capabilities(),
              HardwareCameraKey.cameraId: 'built-in_video:0',
              HardwareCameraKey.deviceMake: _iosDeviceMake,
              HardwareCameraKey.deviceModel: _iosDeviceModel,
              HardwareCameraKey.cfaPattern: _iosCfaFromDng,
              HardwareCameraKey.maxSensorWidth: _maxRes48MpWidth,
              HardwareCameraKey.maxSensorHeight: _maxRes48MpHeight,
              HardwareCameraKey.rawResolutionMode:
                  RawResolutionMode.maximumResolution.wire,
            };
          }
          return <String, Object?>{
            ..._rawPayload(),
            HardwareCameraKey.width: _maxRes48MpWidth,
            HardwareCameraKey.height: _maxRes48MpHeight,
            HardwareCameraKey.deviceMake: _iosDeviceMake,
            HardwareCameraKey.deviceModel: _iosDeviceModel,
            HardwareCameraKey.negatives: <Object?>[
              <String, Object?>{
                HardwareCameraKey.path: _maxResDngPath,
                HardwareCameraKey.kind: NegativeKind.dng.wire,
              },
            ],
          };
        });

        final ios = _iosController();
        final caps = await ios.probeCapabilities();
        expect(caps.supportsMaxResolutionCapture, isTrue);
        expect(caps.maxSensorWidth, _maxRes48MpWidth);
        expect(caps.maxSensorHeight, _maxRes48MpHeight);
        expect(caps.rawResolutionMode, RawResolutionMode.maximumResolution);

        const maxResRequest = HardwareCaptureRequest(
          mode: CaptureMode.singleRawDng,
          iso: _iso,
          shutterSpeedS: _shutterSpeedS,
          tiffOrientation: TiffOrientation.normal,
          preferMaxResolution: true,
        );
        final maxPayload = await ios.captureStillPhoto(maxResRequest);
        expect(maxPayload, isNotNull);
        expect(maxPayload!.width, _maxRes48MpWidth);
        expect(maxPayload.height, _maxRes48MpHeight);
        final maxCallArgs = calls.last.arguments as Map<Object?, Object?>;
        expect(maxCallArgs[HardwareCameraArg.preferMaxResolution], isTrue);

        await ios.captureStillPhoto(_rawRequest);
        final stdCallArgs = calls.last.arguments as Map<Object?, Object?>;
        expect(
          stdCallArgs.containsKey(HardwareCameraArg.preferMaxResolution),
          isFalse,
        );
      },
    );

    test(
      'saveToSystemLibrary dispatches dngPath-only and videoPath-only wire payloads and rejects empty paths',
      () async {
        final controlCalls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_controlChannel, (call) async {
          controlCalls.add(call);
          final args = call.arguments as Map<Object?, Object?>;
          final jpeg = args[HardwareCameraArg.jpegPath] as String?;
          final dng = args[HardwareCameraArg.dngPath] as String?;
          final video = args[HardwareCameraArg.videoPath] as String?;
          final hasJpeg = jpeg != null && jpeg.isNotEmpty;
          final hasDng = dng != null && dng.isNotEmpty;
          final hasVideo = video != null && video.isNotEmpty;
          if (!hasJpeg && !hasDng && !hasVideo) {
            throw PlatformException(
              code: _invalidArgumentCode,
              message:
                  'At least one of jpegPath, dngPath, or videoPath must be provided',
            );
          }
          return <String, Object?>{
            HardwareCameraKey.saved: true,
            if (hasDng) HardwareCameraKey.savedDngUri: _savedDngAssetUri,
            if (hasVideo) HardwareCameraKey.savedVideoUri: _savedVideoAssetUri,
          };
        });

        final library = SystemPhotoLibraryService(
          platformOverride: HostCameraPlatform.ios,
          controlChannelOverride: _controlChannel,
        );

        final dngSaved = await library.saveCapture(
          basename: _dngOnlyBasename,
          jpegPath: null,
          dngPath: _dngPath,
        );
        expect(dngSaved.saved, isTrue);
        expect(dngSaved.savedDngLocation, _savedDngAssetUri);
        expect(dngSaved.savedJpegLocation, isNull);
        expect(dngSaved.savedVideoLocation, isNull);
        final dngArgs = controlCalls.single.arguments as Map<Object?, Object?>;
        expect(dngArgs[HardwareCameraArg.jpegPath], isNull);
        expect(dngArgs[HardwareCameraArg.dngPath], _dngPath);
        expect(dngArgs.containsKey(HardwareCameraArg.videoPath), isFalse);
        expect(dngArgs[HardwareCameraArg.basename], _dngOnlyBasename);
        expect(
          dngArgs[HardwareCameraArg.relativePath],
          defaultSystemLibraryRelativePath,
        );

        final videoSaved = await library.saveVideo(
          basename: _videoOnlyBasename,
          videoPath: _videoClipPath,
        );
        expect(videoSaved.saved, isTrue);
        expect(videoSaved.savedVideoLocation, _savedVideoAssetUri);
        final videoArgs = controlCalls.last.arguments as Map<Object?, Object?>;
        expect(videoArgs[HardwareCameraArg.videoPath], _videoClipPath);
        expect(videoArgs[HardwareCameraArg.basename], _videoOnlyBasename);

        await expectLater(
          _controlChannel.invokeMethod<Object?>(
            HardwareCameraMethod.saveToSystemLibrary.wire,
            encodeSaveToSystemLibrary(basename: _dngOnlyBasename),
          ),
          throwsA(
            isA<PlatformException>().having(
              (e) => e.code,
              'code',
              _invalidArgumentCode,
            ),
          ),
        );
      },
    );
  });
}
