import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  const channel = MethodChannel(HardwareCameraChannelName.methods);

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    installDefaultMockCameraChannel();
  });

  group(
    'S3 physicalCameras, S5 focus/exposure capabilities & S7b LogSource decoding',
    () {
      test(
        'decodes ultrawide + main + tele physicalCameras, ranges, and calibration',
        () {
          final map = <Object?, Object?>{
            HardwareCameraKey.hasCameraHardware: true,
            HardwareCameraKey.supportsRawSensor: true,
            HardwareCameraKey.cameraId: '0',
            HardwareCameraKey.deviceMake: 'Google',
            HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
            HardwareCameraKey.cfaPattern: 'RGGB',
            HardwareCameraKey.sensorWidth: 8160,
            HardwareCameraKey.sensorHeight: 6120,
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.sensorOrientationDegrees: 90,
            HardwareCameraKey.rawResolutionMode: 'maximumResolution',
            HardwareCameraKey.physicalCameras: <Object?>[
              <Object?, Object?>{
                HardwareCameraKey.cameraId: '2',
                HardwareCameraKey.lensFacing: 'back',
                HardwareCameraKey.focalLengthMm: 2.23,
                HardwareCameraKey.sensorWidthMm: 5.6,
                HardwareCameraKey.sensorHeightMm: 4.2,
                HardwareCameraKey.pixelWidth: 4000,
                HardwareCameraKey.pixelHeight: 3000,
                HardwareCameraKey.equivalentFocalMm: 13.0,
              },
              <Object?, Object?>{
                HardwareCameraKey.cameraId: '0',
                HardwareCameraKey.lensFacing: 'back',
                HardwareCameraKey.focalLengthMm: 6.9,
                HardwareCameraKey.sensorWidthMm: 9.8,
                HardwareCameraKey.sensorHeightMm: 7.35,
                HardwareCameraKey.pixelWidth: 8160,
                HardwareCameraKey.pixelHeight: 6120,
                HardwareCameraKey.equivalentFocalMm: 24.0,
              },
              <Object?, Object?>{
                HardwareCameraKey.cameraId: '3',
                HardwareCameraKey.lensFacing: 'back',
                HardwareCameraKey.focalLengthMm: 18.0,
                HardwareCameraKey.sensorWidthMm: 5.6,
                HardwareCameraKey.sensorHeightMm: 4.2,
                HardwareCameraKey.pixelWidth: 4000,
                HardwareCameraKey.pixelHeight: 3000,
                HardwareCameraKey.equivalentFocalMm: 113.0,
              },
            ],
            HardwareCameraKey.supportsFocusRegions: true,
            HardwareCameraKey.supportsExposureRegions: true,
            HardwareCameraKey.supportsAeLock: true,
            HardwareCameraKey.supportsAfLock: true,
            HardwareCameraKey.supportsManualFocus: true,
            HardwareCameraKey.supportsFaceDetection: true,
            HardwareCameraKey.focusDistanceCalibration: 'calibrated',
            HardwareCameraKey.minFocusDistanceDiopters: 10.0,
            HardwareCameraKey.exposureCompensationRangeStops:
                <Object?, Object?>{
                  HardwareCameraKey.minEv: -4.0,
                  HardwareCameraKey.maxEv: 4.0,
                  HardwareCameraKey.stepEv: 0.333333,
                },
            HardwareCameraKey.exposureTimeRangeNs: <Object?, Object?>{
              HardwareCameraKey.minNs: 10000,
              HardwareCameraKey.maxNs: 16000000000,
            },
            HardwareCameraKey.isoRange: <Object?, Object?>{
              HardwareCameraKey.minIso: 50,
              HardwareCameraKey.maxIso: 12800,
            },
            HardwareCameraKey.supportedLogSource: 'hlg10',
            HardwareCameraKey.supports10BitHdrEncode: true,
          };

          final caps = decodeCapabilities(map);
          expect(caps.hasCameraHardware, isTrue);
          expect(caps.physicalCameras, hasLength(3));
          expect(caps.physicalCameras[0].cameraId, '2');
          expect(caps.physicalCameras[0].equivalentFocalMm, 13.0);
          expect(caps.physicalCameras[1].cameraId, '0');
          expect(caps.physicalCameras[1].equivalentFocalMm, 24.0);
          expect(caps.physicalCameras[1].pixelWidth, 8160);
          expect(caps.physicalCameras[2].cameraId, '3');
          expect(caps.physicalCameras[2].equivalentFocalMm, 113.0);

          expect(caps.supportsFocusRegions, isTrue);
          expect(caps.supportsExposureRegions, isTrue);
          expect(caps.supportsAeLock, isTrue);
          expect(caps.supportsAfLock, isTrue);
          expect(caps.supportsManualFocus, isTrue);
          expect(caps.supportsFaceDetection, isTrue);
          expect(
            caps.focusDistanceCalibration,
            FocusScaleCalibration.calibrated,
          );
          expect(caps.minFocusDistanceDiopters, 10.0);
          expect(
            caps.exposureCompensationRangeStops,
            const ExposureCompensationRange(
              minEv: -4.0,
              maxEv: 4.0,
              stepEv: 0.333333,
            ),
          );
          expect(
            caps.exposureTimeRangeNs,
            const ExposureTimeRange(minNs: 10000, maxNs: 16000000000),
          );
          expect(caps.isoRange, const IsoRange(minIso: 50, maxIso: 12800));
          expect(caps.supportedLogSource, HardwareLogSource.hlg10);
          expect(caps.supports10BitHdrEncode, isTrue);
        },
      );

      test(
        'decodes supportedLogSource variants: appleLog, hlg10, filmicLogFromRaw, none (8-bit ISP only)',
        () {
          Map<Object?, Object?> baseMap(
            String logSource, {
            required bool hdr10,
            required bool raw,
          }) => <Object?, Object?>{
            HardwareCameraKey.hasCameraHardware: true,
            HardwareCameraKey.supportsRawSensor: raw,
            HardwareCameraKey.cameraId: '0',
            HardwareCameraKey.deviceMake: 'TestMake',
            HardwareCameraKey.deviceModel: 'TestModel',
            HardwareCameraKey.cfaPattern: raw ? 'RGGB' : 'NONE',
            HardwareCameraKey.sensorWidth: 4032,
            HardwareCameraKey.sensorHeight: 3024,
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.sensorOrientationDegrees: 90,
            HardwareCameraKey.rawResolutionMode: raw ? 'standard' : 'none',
            HardwareCameraKey.focusDistanceCalibration: 'approximate',
            HardwareCameraKey.supportedLogSource: logSource,
            HardwareCameraKey.supports10BitHdrEncode: hdr10,
          };

          final appleLogCaps = decodeCapabilities(
            baseMap('appleLog', hdr10: true, raw: true),
          );
          expect(appleLogCaps.supportedLogSource, HardwareLogSource.appleLog);
          expect(appleLogCaps.supports10BitHdrEncode, isTrue);
          expect(
            appleLogCaps.focusDistanceCalibration,
            FocusScaleCalibration.approximate,
          );

          final hlg10Caps = decodeCapabilities(
            baseMap('hlg10', hdr10: true, raw: true),
          );
          expect(hlg10Caps.supportedLogSource, HardwareLogSource.hlg10);
          expect(hlg10Caps.supports10BitHdrEncode, isTrue);

          final rawLogCaps = decodeCapabilities(
            baseMap('filmicLogFromRaw', hdr10: false, raw: true),
          );
          expect(
            rawLogCaps.supportedLogSource,
            HardwareLogSource.filmicLogFromRaw,
          );
          expect(rawLogCaps.supports10BitHdrEncode, isFalse);

          final eightBitIspOnlyCaps = decodeCapabilities(
            baseMap('none', hdr10: false, raw: false),
          );
          expect(
            eightBitIspOnlyCaps.supportedLogSource,
            HardwareLogSource.none,
          );
          expect(eightBitIspOnlyCaps.supports10BitHdrEncode, isFalse);

          expect(
            () => decodeCapabilities(
              baseMap('fake8BitLog', hdr10: false, raw: false),
            ),
            throwsA(isA<HardwareCameraProtocolException>()),
          );
        },
      );
    },
  );

  group(
    'MethodChannel wire payloads for S3 selectPhysicalCamera & S5 focus/exposure HAL',
    () {
      test(
        'sends exact typed wire payloads and handles responses cleanly',
        () async {
          final recordedCalls = <MethodCall>[];
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(channel, (call) async {
                recordedCalls.add(call);
                if (call.method ==
                    HardwareCameraMethod.selectPhysicalCamera.wire) {
                  return <Object?, Object?>{
                    HardwareCameraKey.hasCameraHardware: true,
                    HardwareCameraKey.supportsRawSensor: true,
                    HardwareCameraKey.cameraId: '3',
                    HardwareCameraKey.deviceMake: 'Google',
                    HardwareCameraKey.deviceModel: 'Pixel 9 Pro Tele',
                    HardwareCameraKey.cfaPattern: 'RGGB',
                    HardwareCameraKey.sensorWidth: 4000,
                    HardwareCameraKey.sensorHeight: 3000,
                    HardwareCameraKey.lensFacing: 'back',
                    HardwareCameraKey.sensorOrientationDegrees: 90,
                    HardwareCameraKey.rawResolutionMode: 'standard',
                    HardwareCameraKey.supportedLogSource: 'filmicLogFromRaw',
                  };
                }
                return true;
              });

          final controller = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );

          final selected = await controller.selectPhysicalCamera('3');
          expect(selected, isTrue);
          expect(controller.capabilities.cameraId, '3');
          expect(
            controller.capabilities.supportedLogSource,
            HardwareLogSource.filmicLogFromRaw,
          );

          final focused = await controller.setFocusMeteringPoint(
            normX: 0.25,
            normY: 0.75,
            sensorLeft: 800,
            sensorTop: 2000,
            sensorRight: 1200,
            sensorBottom: 2400,
          );
          expect(focused, isTrue);

          final biasSet = await controller.setExposureBias(-1.5);
          expect(biasSet, isTrue);

          final locked = await controller.setAeAfLock(locked: true);
          expect(locked, isTrue);

          final manualFocusSet = await controller.setManualFocus(
            focusDioptersOrNorm: 2.5,
          );
          expect(manualFocusSet, isTrue);

          final manualExposureSet = await controller.setManualExposure(
            exposureTimeNs: 8000000,
            iso: 400,
          );
          expect(manualExposureSet, isTrue);

          expect(recordedCalls, hasLength(6));

          expect(recordedCalls[0].method, 'selectPhysicalCamera');
          expect(recordedCalls[0].arguments, <String, Object?>{
            'cameraId': '3',
          });

          expect(recordedCalls[1].method, 'setFocusMeteringPoint');
          expect(recordedCalls[1].arguments, <String, Object?>{
            'normX': 0.25,
            'normY': 0.75,
            'sensorLeft': 800,
            'sensorTop': 2000,
            'sensorRight': 1200,
            'sensorBottom': 2400,
          });

          expect(recordedCalls[2].method, 'setExposureBias');
          expect(recordedCalls[2].arguments, <String, Object?>{
            'evStops': -1.5,
          });

          expect(recordedCalls[3].method, 'setAeAfLock');
          expect(recordedCalls[3].arguments, <String, Object?>{'locked': true});

          expect(recordedCalls[4].method, 'setManualFocus');
          expect(recordedCalls[4].arguments, <String, Object?>{
            'focusDioptersOrNorm': 2.5,
          });

          expect(recordedCalls[5].method, 'setManualExposure');
          expect(recordedCalls[5].arguments, <String, Object?>{
            'exposureTimeNs': 8000000,
            'iso': 400,
          });
        },
      );

      test(
        'decodes detectedFaces from pollPreviewFrame and encodes continuousTracking in setFocusMeteringPoint',
        () {
          final previewFrame = decodePreviewFrame(<Object?, Object?>{
            HardwareCameraKey.width: 4,
            HardwareCameraKey.height: 4,
            HardwareCameraKey.rgbBytes: Uint8List(4 * 4 * 3),
            HardwareCameraKey.detectedFaces: <Object?>[
              <Object?, Object?>{
                HardwareCameraKey.centerXNorm: 0.48,
                HardwareCameraKey.centerYNorm: 0.36,
                HardwareCameraKey.widthNorm: 0.24,
                HardwareCameraKey.heightNorm: 0.30,
                HardwareCameraKey.confidence: 0.94,
              },
            ],
          });
          expect(previewFrame.detectedFaces, hasLength(1));
          expect(
            previewFrame.detectedFaces.first.centerXNorm,
            closeTo(0.48, 1e-4),
          );
          expect(
            previewFrame.detectedFaces.first.centerYNorm,
            closeTo(0.36, 1e-4),
          );
          expect(
            previewFrame.detectedFaces.first.widthNorm,
            closeTo(0.24, 1e-4),
          );
          expect(
            previewFrame.detectedFaces.first.heightNorm,
            closeTo(0.30, 1e-4),
          );
          expect(
            previewFrame.detectedFaces.first.confidence,
            closeTo(0.94, 1e-4),
          );

          final continuousPayload = encodeFocusMeteringPoint(
            normX: 0.48,
            normY: 0.36,
            sensorLeft: 1400,
            sensorTop: 900,
            sensorRight: 2200,
            sensorBottom: 1700,
            continuousTracking: true,
          );
          expect(
            continuousPayload[HardwareCameraArg.continuousTracking],
            isTrue,
          );
        },
      );

      test(
        'dispatches setWhiteBalanceLock with canonical wire method and args',
        () async {
          final recordedCalls = <MethodCall>[];
          const channel = MethodChannel(HardwareCameraChannelName.methods);
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(channel, (call) async {
                recordedCalls.add(call);
                return true;
              });
          addTearDown(() {
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
                .setMockMethodCallHandler(channel, null);
          });

          expect(
            HardwareCameraMethod.setWhiteBalanceLock.wire,
            'setWhiteBalanceLock',
          );
          expect(buildSetWhiteBalanceLockArgs(locked: true), <String, Object?>{
            HardwareCameraArg.locked: true,
          });
          expect(buildSetWhiteBalanceLockArgs(locked: false), <String, Object?>{
            HardwareCameraArg.locked: false,
          });

          final controller = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );
          expect(await controller.setWhiteBalanceLock(locked: true), isTrue);
          expect(await controller.setWhiteBalanceLock(locked: false), isTrue);
          expect(recordedCalls, hasLength(2));
          expect(
            recordedCalls[0].method,
            HardwareCameraMethod.setWhiteBalanceLock.wire,
          );
          expect(recordedCalls[0].arguments, <String, Object?>{
            HardwareCameraArg.locked: true,
          });
          expect(
            recordedCalls[1].method,
            HardwareCameraMethod.setWhiteBalanceLock.wire,
          );
          expect(recordedCalls[1].arguments, <String, Object?>{
            HardwareCameraArg.locked: false,
          });
        },
      );
    },
  );
}
