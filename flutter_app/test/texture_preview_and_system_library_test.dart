import 'dart:async';
import 'dart:io';

import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/services/camera_feed_io.dart';
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/system_photo_library.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const MethodChannel _hardwareChannel = MethodChannel(
  HardwareCameraChannelName.methods,
);
const MethodChannel _controlChannel = MethodChannel(
  HardwareCameraChannelName.control,
);

const int _sensorWidth = 4032;
const int _sensorHeight = 3024;
const int _previewWidth = 1280;
const int _previewHeight = 720;
const int _registeredTextureId = 77;
const int _zslExposureLatencyMs = 18;
const int _maxTargetShutterLatencyMs = 100;
const int _defaultIso = 100;
const double _defaultShutterSpeedS = 1 / 250;
const int _backSensorMountDegrees = 90;
const String _sampleDngPath = 'filmic_test_cache/shot_0001.dng';
const String _sampleJpegPath = 'filmic_test_cache/shot_0001.jpg';

Map<String, Object?> _capabilitiesMap() => <String, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.cameraId: '0',
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: _sensorWidth,
  HardwareCameraKey.sensorHeight: _sensorHeight,
  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
  HardwareCameraKey.sensorOrientationDegrees: _backSensorMountDegrees,
  HardwareCameraKey.rawResolutionMode: RawResolutionMode.maximumResolution.wire,
  HardwareCameraKey.fallbackReason: null,
};

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  tearDown(() {
    messenger.setMockMethodCallHandler(_hardwareChannel, null);
    messenger.setMockMethodCallHandler(_controlChannel, null);
  });

  group('S1 Texture Preview Registration & Zero-Polling Live Stream', () {
    test(
      'startLiveStream returns previewTextureId and does not poll pollPreviewFrame on a timer',
      () async {
        var pollPreviewInvocations = 0;
        messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _capabilitiesMap();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: _registeredTextureId,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.flutterTexture.wire,
            };
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            pollPreviewInvocations++;
            return null;
          }
          if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
            return true;
          }
          return null;
        });

        final controller = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(controller.stopVideoStream);

        final textureEvents = <int?>[];
        final sub = controller.previewTextureIds.listen(textureEvents.add);
        addTearDown(sub.cancel);

        final liveState = await controller.startLiveStream(
          targetWidth: _previewWidth,
          targetHeight: _previewHeight,
        );

        expect(liveState.started, isTrue);
        expect(liveState.previewTextureId, _registeredTextureId);
        expect(liveState.previewRenderMode, PreviewRenderMode.flutterTexture);
        expect(liveState.usesFlutterTexture, isTrue);
        expect(controller.previewTextureId, _registeredTextureId);
        expect(controller.previewRenderMode, PreviewRenderMode.flutterTexture);
        expect(textureEvents, contains(_registeredTextureId));

        await Future<void>.delayed(livePreviewPollInterval * 3);
        expect(pollPreviewInvocations, 0);
      },
    );
  });

  group('S6 Half-Press AF & ZSL Ring Shutter Release', () {
    test(
      'prepareShutterHalfPress followed by releaseShutterFromZslRing invokes native channel with exposureLatencyMs < 100',
      () async {
        final invokedMethods = <String>[];
        messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
          invokedMethods.add(call.method);
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _capabilitiesMap();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: _registeredTextureId,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.flutterTexture.wire,
            };
          }
          if (call.method ==
              HardwareCameraMethod.prepareShutterHalfPress.wire) {
            return true;
          }
          if (call.method ==
              HardwareCameraMethod.releaseShutterFromZslRing.wire) {
            return <String, Object?>{
              HardwareCameraKey.tier:
                  HardwareCameraCaptureTier.hardwareRaw16Dng.wire,
              HardwareCameraKey.width: _sensorWidth,
              HardwareCameraKey.height: _sensorHeight,
              HardwareCameraKey.deviceMake: 'Google',
              HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
              HardwareCameraKey.negatives: <Map<String, Object?>>[
                <String, Object?>{
                  HardwareCameraKey.path: _sampleDngPath,
                  HardwareCameraKey.kind: NegativeKind.dng.wire,
                },
              ],
              HardwareCameraKey.sensorOrientationDegrees:
                  _backSensorMountDegrees,
              HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
              HardwareCameraKey.fallbackReason: null,
              HardwareCameraKey.exposureLatencyMs: _zslExposureLatencyMs,
            };
          }
          return null;
        });

        final controller = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(controller.stopVideoStream);

        await controller.startLiveStream(
          targetWidth: _previewWidth,
          targetHeight: _previewHeight,
        );

        final halfPressed = await controller.prepareShutterHalfPress();
        expect(halfPressed, isTrue);

        final batch = await controller.releaseShutterFromZslRing(
          const HardwareCaptureRequest(
            mode: CaptureMode.singleRawDng,
            iso: _defaultIso,
            shutterSpeedS: _defaultShutterSpeedS,
            tiffOrientation: TiffOrientation.rotate90,
          ),
        );

        expect(
          invokedMethods,
          containsAllInOrder(<String>[
            HardwareCameraMethod.prepareShutterHalfPress.wire,
            HardwareCameraMethod.releaseShutterFromZslRing.wire,
          ]),
        );
        expect(batch, isNotNull);
        expect(batch!.exposureLatencyMs, _zslExposureLatencyMs);
        expect(batch.exposureLatencyMs, lessThan(_maxTargetShutterLatencyMs));
      },
    );
  });

  group('S6 Non-Blocking Capture Queue', () {
    test(
      'enqueueCaptureDevelopment immediately emits QueuedDeveloping shimmer ticket before background development completes',
      () async {
        final bgCompleter = Completer<void>();
        final queue = CaptureQueueService(
          executor: (job) async {
            await bgCompleter.future;
            throw UnimplementedError('customTask overrides default executor');
          },
        );
        addTearDown(queue.dispose);

        final events = <QueuedCaptureTicket>[];
        final sub = queue.ticketEvents.listen(events.add);
        addTearDown(sub.cancel);

        final ticket = queue.enqueueCaptureDevelopment(
          job: const CaptureDevelopmentJob(
            frameId: 'frame_001',
            inputPath: _sampleDngPath,
            outputJpegPath: _sampleJpegPath,
          ),
          developTask: () async {
            await bgCompleter.future;
            return null;
          },
        );

        expect(ticket.state, isA<QueuedDeveloping>());
        expect(ticket.previewShimmerActive, isTrue);
        expect(ticket.isReadyForNextShot, isTrue);
        expect(ticket.readyForNextShot, isTrue);
        expect(queue.isReadyForNextShot, isTrue);

        await Future<void>.delayed(Duration.zero);
        expect(events, isNotEmpty);
        expect(events.first.state, isA<QueuedDeveloping>());
        expect(events.first.previewShimmerActive, isTrue);

        bgCompleter.complete();
        final resolved = await ticket.whenCompleted;

        expect(resolved.state, isA<QueuedCompleted>());
        expect(resolved.previewShimmerActive, isFalse);
        final completedState = resolved.state as QueuedCompleted;
        expect(completedState.outputJpegPath, _sampleJpegPath);
      },
    );
  });

  group('S6 System Photo Library Service', () {
    test(
      'saveCapture writes <basename>.jpg and <basename>.dng with identical basenames into ~/Pictures/Filmic on desktop',
      () async {
        final tempRoot = await Directory.systemTemp.createTemp(
          'filmic_syslib_',
        );
        addTearDown(() => tempRoot.delete(recursive: true));

        final sourceDir = Directory('${tempRoot.path}/cache')
          ..createSync(recursive: true);
        final picturesDir = Directory('${tempRoot.path}/Pictures')
          ..createSync(recursive: true);

        final sourceJpeg = File('${sourceDir.path}/raw_capture_001.jpg')
          ..writeAsBytesSync(<int>[0xFF, 0xD8, 0xFF, 0xD9]);
        final sourceDng = File('${sourceDir.path}/raw_capture_001.dng')
          ..writeAsBytesSync(<int>[0x49, 0x49, 0x2A, 0x00]);

        final service = SystemPhotoLibraryService(
          picturesDirOverride: picturesDir.path,
          platformOverride: HostCameraPlatform.linux,
        );

        final result = await service.saveCapture(
          basename: 'FILMIC_20260930_0001.jpg',
          jpegPath: sourceJpeg.path,
          dngPath: sourceDng.path,
        );

        expect(result.saved, isTrue);
        expect(result.basename, 'FILMIC_20260930_0001');
        final sep = Platform.pathSeparator;
        expect(
          result.savedJpegLocation,
          '${picturesDir.path}${sep}Filmic${sep}FILMIC_20260930_0001.jpg',
        );
        expect(
          result.savedDngLocation,
          '${picturesDir.path}${sep}Filmic${sep}FILMIC_20260930_0001.dng',
        );
        expect(File(result.savedJpegLocation!).existsSync(), isTrue);
        expect(File(result.savedDngLocation!).existsSync(), isTrue);
        expect(File(result.savedJpegLocation!).readAsBytesSync(), <int>[
          0xFF,
          0xD8,
          0xFF,
          0xD9,
        ]);
        expect(File(result.savedDngLocation!).readAsBytesSync(), <int>[
          0x49,
          0x49,
          0x2A,
          0x00,
        ]);
      },
    );

    test(
      'saveCapture dispatches saveToSystemLibrary with DCIM/Filmic and identical basename on Android and iOS',
      () async {
        final recordedCalls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_controlChannel, (call) async {
          recordedCalls.add(call);
          if (call.method == HardwareCameraMethod.saveToSystemLibrary.wire) {
            final args = call.arguments as Map<Object?, Object?>;
            final stem = args[HardwareCameraArg.basename] as String;
            return <String, Object?>{
              HardwareCameraKey.saved: true,
              HardwareCameraKey.savedJpegUri:
                  'content://media/external/images/media/$stem.jpg',
              HardwareCameraKey.savedDngUri:
                  'content://media/external/images/media/$stem.dng',
            };
          }
          return null;
        });

        for (final platform in <HostCameraPlatform>[
          HostCameraPlatform.android,
          HostCameraPlatform.ios,
        ]) {
          final service = SystemPhotoLibraryService(platformOverride: platform);
          final res = await service.saveCapture(
            basename: 'FILMIC_20260930_0042.dng',
            jpegPath: _sampleJpegPath,
            dngPath: _sampleDngPath,
          );
          expect(res.saved, isTrue);
          expect(res.basename, 'FILMIC_20260930_0042');
          expect(res.destinationFolder, defaultSystemLibraryRelativePath);
          expect(
            res.savedJpegLocation,
            'content://media/external/images/media/FILMIC_20260930_0042.jpg',
          );
          expect(
            res.savedDngLocation,
            'content://media/external/images/media/FILMIC_20260930_0042.dng',
          );
        }

        expect(recordedCalls, hasLength(2));
        for (final call in recordedCalls) {
          expect(call.method, HardwareCameraMethod.saveToSystemLibrary.wire);
          final args = call.arguments as Map<Object?, Object?>;
          expect(args[HardwareCameraArg.basename], 'FILMIC_20260930_0042');
          expect(args[HardwareCameraArg.jpegPath], _sampleJpegPath);
          expect(args[HardwareCameraArg.dngPath], _sampleDngPath);
          expect(
            args[HardwareCameraArg.relativePath],
            defaultSystemLibraryRelativePath,
          );
        }
      },
    );
  });
}
