import 'dart:typed_data';

import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter_test/flutter_test.dart';

const String _dngPath =
    '/data/user/0/co.dmnk.filmic/cache/captures/filmic_1.dng';
const String _jpegPath =
    '/data/user/0/co.dmnk.filmic/cache/captures/filmic_2.jpg';
const int _width = 4032;
const int _height = 3024;
const int _backSensorMount = 90;
const int _invalidMount = 45;
const int _burstFrames = 4;
const int _frontSensorMount = 270;
const int _iso = 400;
const double _shutterSpeedS = 1 / 125;

/// EXIF/TIFF `Orientation` value for "rotate 90° CW" (TIFF 6.0 spec).
const int _exifRotate90Cw = 6;

Map<Object?, Object?> _negative(String path, NegativeKind kind) =>
    <Object?, Object?>{
      HardwareCameraKey.path: path,
      HardwareCameraKey.kind: kind.wire,
    };

Map<Object?, Object?> _payloadMap({
  required HardwareCameraCaptureTier tier,
  required List<Object?> negatives,
  int sensorOrientation = _backSensorMount,
}) => <Object?, Object?>{
  HardwareCameraKey.tier: tier.wire,
  HardwareCameraKey.width: _width,
  HardwareCameraKey.height: _height,
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
  HardwareCameraKey.negatives: negatives,
  HardwareCameraKey.sensorOrientationDegrees: sensorOrientation,
  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
  HardwareCameraKey.fallbackReason: null,
};

Map<Object?, Object?> _capabilitiesMap() => <Object?, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.cameraId: '0',
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: _width,
  HardwareCameraKey.sensorHeight: _height,
  HardwareCameraKey.lensFacing: CameraLensFacing.front.wire,
  HardwareCameraKey.sensorOrientationDegrees: _frontSensorMount,
  HardwareCameraKey.rawResolutionMode: RawResolutionMode.maximumResolution.wire,
  HardwareCameraKey.fallbackReason: null,
};

final Matcher _throwsProtocolError = throwsA(
  isA<HardwareCameraProtocolException>(),
);

void main() {
  group('decodePhotoPayload', () {
    test(
      'RAW payload yields one DNG FileNegative with sensor mount + facing',
      () {
        final payload = decodePhotoPayload(
          _payloadMap(
            tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
            negatives: <Object?>[_negative(_dngPath, NegativeKind.dng)],
          ),
        );
        expect(payload.tier, HardwareCameraCaptureTier.hardwareRaw16Dng);
        expect(payload.width, _width);
        expect(payload.height, _height);
        expect(payload.sensorOrientationDegrees, _backSensorMount);
        expect(payload.lensFacing, CameraLensFacing.back);
        final negative = payload.negatives.single;
        expect(negative, isA<FileNegative>());
        expect((negative as FileNegative).path, _dngPath);
        expect(negative.kind, NegativeKind.dng);
      },
    );

    test('burst payload keeps one DNG file per frame', () {
      final payload = decodePhotoPayload(
        _payloadMap(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          negatives: <Object?>[
            for (var i = 0; i < _burstFrames; i++)
              _negative('$_dngPath.$i', NegativeKind.dng),
          ],
        ),
      );
      expect(payload.negatives, hasLength(_burstFrames));
      expect(
        payload.negatives.map((n) => n.kind),
        everyElement(NegativeKind.dng),
      );
    });

    test('JPEG tier carrying a DNG is rejected', () {
      expect(
        () => decodePhotoPayload(
          _payloadMap(
            tier: HardwareCameraCaptureTier.hardwareJpegFallback,
            negatives: <Object?>[_negative(_dngPath, NegativeKind.dng)],
          ),
        ),
        _throwsProtocolError,
      );
    });

    test('burst with a single frame is rejected', () {
      expect(
        () => decodePhotoPayload(
          _payloadMap(
            tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
            negatives: <Object?>[_negative(_dngPath, NegativeKind.dng)],
          ),
        ),
        _throwsProtocolError,
      );
    });

    test('legacy byte payload without negatives is rejected', () {
      final legacy =
          _payloadMap(
              tier: HardwareCameraCaptureTier.hardwareJpegFallback,
              negatives: const <Object?>[],
            )
            ..remove(HardwareCameraKey.negatives)
            ..['encodedImageBytes'] = Uint8List(_burstFrames);
      expect(() => decodePhotoPayload(legacy), _throwsProtocolError);
    });

    test('unknown tier is an error instead of silently becoming JPEG', () {
      final map = _payloadMap(
        tier: HardwareCameraCaptureTier.hardwareJpegFallback,
        negatives: <Object?>[_negative(_jpegPath, NegativeKind.jpeg)],
      )..[HardwareCameraKey.tier] = 'previewRgb';
      expect(() => decodePhotoPayload(map), _throwsProtocolError);
    });

    test('sensor orientation outside 0/90/180/270 is rejected', () {
      expect(
        () => decodePhotoPayload(
          _payloadMap(
            tier: HardwareCameraCaptureTier.hardwareJpegFallback,
            negatives: <Object?>[_negative(_jpegPath, NegativeKind.jpeg)],
            sensorOrientation: _invalidMount,
          ),
        ),
        _throwsProtocolError,
      );
    });

    test('empty negative path is rejected', () {
      expect(
        () => decodePhotoPayload(
          _payloadMap(
            tier: HardwareCameraCaptureTier.hardwareJpegFallback,
            negatives: <Object?>[_negative('', NegativeKind.jpeg)],
          ),
        ),
        _throwsProtocolError,
      );
    });
  });

  group('decodeCapabilities', () {
    test('full capability map keeps facing, mount and unbinned RAW mode', () {
      final caps = decodeCapabilities(_capabilitiesMap());
      expect(caps.hasCameraHardware, isTrue);
      expect(caps.sensorWidth, _width);
      expect(caps.lensFacing, CameraLensFacing.front);
      expect(caps.sensorOrientation, SensorMountOrientation.deg270);
      expect(caps.rawResolutionMode, RawResolutionMode.maximumResolution);
    });

    test('no-hardware map maps to noHardware with the native reason', () {
      const reason = 'No physical camera sensors detected on device';
      final caps = decodeCapabilities(<Object?, Object?>{
        HardwareCameraKey.hasCameraHardware: false,
        HardwareCameraKey.fallbackReason: reason,
      });
      expect(caps.hasCameraHardware, isFalse);
      expect(caps.fallbackReason, reason);
    });

    test('missing lens facing is a protocol error, not a default', () {
      final map = _capabilitiesMap()..remove(HardwareCameraKey.lensFacing);
      expect(() => decodeCapabilities(map), _throwsProtocolError);
    });

    test('mid-recording switch/still support defaults to off', () {
      final caps = decodeCapabilities(_capabilitiesMap());
      expect(caps.supportsCameraSwitchWhileRecording, isFalse);
      expect(caps.supportsStillCaptureWhileRecording, isFalse);
    });

    test(
      'mid-recording switch/still support decodes and survives copyWith',
      () {
        final caps = decodeCapabilities(
          _capabilitiesMap()
            ..[HardwareCameraKey.supportsCameraSwitchWhileRecording] = true
            ..[HardwareCameraKey.supportsStillCaptureWhileRecording] = true,
        );
        expect(caps.supportsCameraSwitchWhileRecording, isTrue);
        expect(caps.supportsStillCaptureWhileRecording, isTrue);
        final flipped = caps.copyWith(lensFacing: CameraLensFacing.back);
        expect(flipped.supportsCameraSwitchWhileRecording, isTrue);
        expect(flipped.supportsStillCaptureWhileRecording, isTrue);
      },
    );

    test(
      'optional maxSensorWidth and maxSensorHeight enable supportsMaxResolutionCapture',
      () {
        final withoutMax = decodeCapabilities(_capabilitiesMap());
        expect(withoutMax.maxSensorWidth, 0);
        expect(withoutMax.maxSensorHeight, 0);
        expect(withoutMax.supportsMaxResolutionCapture, isFalse);

        final withMax = decodeCapabilities(<Object?, Object?>{
          ..._capabilitiesMap(),
          HardwareCameraKey.maxSensorWidth: 8160,
          HardwareCameraKey.maxSensorHeight: 6144,
        });
        expect(withMax.maxSensorWidth, 8160);
        expect(withMax.maxSensorHeight, 6144);
        expect(withMax.supportsMaxResolutionCapture, isTrue);
      },
    );
  });

  group('gravity + request encoding', () {
    test('gravity event decodes into g-unit vector with source', () {
      final vector = decodeGravityEvent(<Object?, Object?>{
        HardwareCameraKey.gravityX: 0.0,
        HardwareCameraKey.gravityY: -1.0,
        HardwareCameraKey.gravityZ: 0,
        HardwareCameraKey.gravitySource: GravitySource.gravity.wire,
      });
      expect(vector.y, -1.0);
      expect(vector.z, 0.0);
      expect(vector.source, GravitySource.gravity);
    });

    test('gravity event with unknown source is rejected', () {
      expect(
        () => decodeGravityEvent(<Object?, Object?>{
          HardwareCameraKey.gravityX: 0.0,
          HardwareCameraKey.gravityY: -1.0,
          HardwareCameraKey.gravityZ: 0.0,
          HardwareCameraKey.gravitySource: 'magnetometer',
        }),
        _throwsProtocolError,
      );
    });

    test('capture request carries mode wire and TIFF orientation code', () {
      final args = encodeCaptureRequest(
        const HardwareCaptureRequest(
          mode: CaptureMode.burstStack4x,
          iso: _iso,
          shutterSpeedS: _shutterSpeedS,
          tiffOrientation: TiffOrientation.rotate90,
        ),
      );
      expect(args[HardwareCameraArg.captureMode], 'burstStack4x');
      expect(args[HardwareCameraArg.tiffOrientation], _exifRotate90Cw);
      expect(args[HardwareCameraArg.iso], _iso);
      expect(args.containsKey(HardwareCameraArg.preferMaxResolution), isFalse);

      final maxArgs = encodeCaptureRequest(
        const HardwareCaptureRequest(
          mode: CaptureMode.singleRawDng,
          iso: _iso,
          shutterSpeedS: _shutterSpeedS,
          tiffOrientation: TiffOrientation.rotate90,
          preferMaxResolution: true,
        ),
      );
      expect(maxArgs[HardwareCameraArg.preferMaxResolution], isTrue);
    });
  });
}
