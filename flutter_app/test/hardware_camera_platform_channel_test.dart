import 'dart:async';

import 'package:filmic_flutter/src/core/models/camera_enums.dart';
import 'package:filmic_flutter/src/services/camera_feed_io.dart';
import 'package:filmic_flutter/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const MethodChannel _methods = MethodChannel(HardwareCameraChannelName.methods);
const EventChannel _orientation =
    EventChannel(HardwareCameraChannelName.orientation);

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

  tearDown(() {
    messenger
      ..setMockMethodCallHandler(_methods, null)
      ..setMockStreamHandler(_orientation, null);
  });

  PlatformWebCameraController androidController() =>
      PlatformWebCameraController(platformOverride: HostCameraPlatform.android);

  group('captureStillPhoto over the method channel', () {
    test('sends typed request and returns the cached DNG path', () async {
      final calls = <MethodCall>[];
      messenger.setMockMethodCallHandler(_methods, (call) async {
        calls.add(call);
        return _rawPayload();
      });

      final payload = await androidController().captureStillPhoto(_rawRequest);

      expect(calls.single.method, HardwareCameraMethod.captureStillPhoto.wire);
      final args = calls.single.arguments as Map<Object?, Object?>;
      expect(
          args[HardwareCameraArg.captureMode], CaptureMode.singleRawDng.name);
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
        androidController().captureStillPhoto(_rawRequest),
        throwsA(
          isA<HardwareCaptureFailedException>()
              .having((e) => e.code, 'code', _captureFailedCode),
        ),
      );
    });

    test('null native result is a protocol error, not a silent null', () async {
      messenger.setMockMethodCallHandler(_methods, (call) async => null);

      await expectLater(
        androidController().captureStillPhoto(_rawRequest),
        throwsA(isA<HardwareCameraProtocolException>()),
      );
    });
  });

  group('previewFrames', () {
    test('emits polled frames and typed poll errors from the existing timer',
        () async {
      var pollCount = 0;
      final previewBytes =
          Uint8List(_previewWidth * _previewHeight * _rgbChannels);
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
      final controller = androidController();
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
    });
  });

  group('gravityVectors', () {
    test('Android events decode; sensor errors become GravitySensorException',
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
      final subscription = androidController().gravityVectors.listen(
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
    });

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
