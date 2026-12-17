import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  late Directory tempDir;

  setUp(() async {
    tempDir = await Directory.systemTemp.createTemp('filmic_s22_video_test_');
  });

  tearDown(() async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
      const MethodChannel(HardwareCameraChannelName.methods),
      null,
    );
    if (tempDir.existsSync()) {
      for (var attempt = 0; attempt < 5; attempt++) {
        try {
          await tempDir.delete(recursive: true);
          break;
        } on FileSystemException {
          if (attempt == 4) {
            rethrow;
          }
          await Future<void>.delayed(const Duration(milliseconds: 50));
        }
      }
    }
  });

  test(
    'S22.2: decodeDevelopedVideoClip decodes optional graded posterBmpBytes',
    () {
      final gradedPoster = encodeSolidPosterBmp(
        width: 8,
        height: 8,
        r: 210,
        g: 140,
        b: 70,
      );
      final withPoster = decodeDevelopedVideoClip(<Object?, Object?>{
        HardwareCameraKey.videoFilePath: '/tmp/clip_dev_1.mov',
        HardwareCameraKey.developedFrames: 72,
        HardwareCameraKey.developElapsedMs: 640,
        HardwareCameraKey.posterBmpBytes: gradedPoster,
      });
      expect(withPoster.videoFilePath, '/tmp/clip_dev_1.mov');
      expect(withPoster.frames, 72);
      expect(withPoster.elapsed, const Duration(milliseconds: 640));
      expect(withPoster.posterBmpBytes, equals(gradedPoster));

      final withoutPoster = decodeDevelopedVideoClip(<Object?, Object?>{
        HardwareCameraKey.videoFilePath: '/tmp/clip_dev_2.mov',
        HardwareCameraKey.developedFrames: 48,
        HardwareCameraKey.developElapsedMs: 420,
      });
      expect(withoutPoster.posterBmpBytes, isNull);
    },
  );

  test(
    'S22.2: FilmicStudioController.developVideoClip forwards stockId and refreshes VideoRollItem.posterBmpBytes with graded poster',
    () async {
      final rawClipFile = File('${tempDir.path}/raw_clip.mp4')
        ..writeAsBytesSync(<int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);
      final ungradedPoster = encodeSolidPosterBmp(
        width: 8,
        height: 8,
        r: 40,
        g: 40,
        b: 40,
      );
      final gradedPoster = encodeSolidPosterBmp(
        width: 8,
        height: 8,
        r: 220,
        g: 150,
        b: 85,
      );

      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      const channel = MethodChannel(HardwareCameraChannelName.methods);
      const orientationChannel =
          MethodChannel(HardwareCameraChannelName.orientation);
      installDefaultMockCameraChannel();
      messenger.setMockMethodCallHandler(orientationChannel, (call) async {
        return null;
      });
      addTearDown(() {
        messenger.setMockMethodCallHandler(orientationChannel, null);
      });

      final androidCameraService = CrossPlatformCameraService(
        controllerOverride: PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
          captureCacheDirOverride: tempDir,
        ),
      );
      addTearDown(androidCameraService.dispose);
      final container = createTestContainer(
        installCameraMock: false,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider
              .overrideWithValue(androidCameraService),
        ],
      );

      Map<Object?, Object?>? capturedDevelopArgs;
      messenger.setMockMethodCallHandler(
        channel,
        (call) async {
          switch (call.method) {
            case 'probeCapabilities':
              return <String, Object?>{
                'hasCameraHardware': true,
                'supportsRawSensor': true,
                'deviceMake': 'Google',
                'deviceModel': 'Pixel 9 Pro',
                'cfaPattern': 'RGGB',
                'sensorWidth': 4032,
                'sensorHeight': 3024,
                'lensFacing': 'back',
                'sensorOrientationDegrees': 90,
                'rawResolutionMode': 'standard',
                'supportedLogSource': 'hlg10',
                'supports10BitHdrEncode': true,
              };
            case 'startLiveStream':
              return <String, Object?>{
                'started': true,
                'previewTextureId': null,
                'previewRenderMode': 'engineFrameStream',
              };
            case 'startVideoRecording':
              return true;
            case 'stopVideoRecording':
              return <String, Object?>{
                'videoFilePath': rawClipFile.path,
                'posterBmpBytes': ungradedPoster,
                'width': 1920,
                'height': 1080,
                'fps': 24,
                'durationMs': 1500,
                'droppedFrames': 0,
                'orientationDegrees': 0,
                'is10BitLog': false,
                'logSource': 'none',
              };
            case 'developVideoClip':
              final args = Map<Object?, Object?>.from(call.arguments as Map);
              capturedDevelopArgs = args;
              final outPath = args[HardwareCameraArg.outputClipPath] as String;
              File(outPath).writeAsBytesSync(<int>[1, 2, 3, 4, 5, 6]);
              return <String, Object?>{
                HardwareCameraKey.videoFilePath: outPath,
                HardwareCameraKey.posterBmpBytes: gradedPoster,
                HardwareCameraKey.developedFrames: 36,
                HardwareCameraKey.developElapsedMs: 310,
              };
            case 'videoDevelopProgress':
              return <String, Object?>{
                HardwareCameraKey.developProgress: 0.75,
              };
            default:
              return true;
          }
        },
      );

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller
          .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
      final activeStock =
          container.read(filmicStudioControllerProvider).activeStockId;
      controller.setCaptureMode(CaptureMode.video);

      await controller.startVideoCapture();
      await controller.stopVideoCapture();

      for (var i = 0; i < 40; i++) {
        final clips =
            container.read(filmicStudioControllerProvider).capturedVideoClips;
        if (clips.isNotEmpty &&
            clips.first.developedVideoPath != null &&
            !clips.first.isDeveloping) {
          break;
        }
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }

      final developedItem = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .first;

      expect(capturedDevelopArgs, isNotNull);
      expect(
        capturedDevelopArgs![HardwareCameraArg.stockId],
        equals(activeStock.name),
      );
      expect(developedItem.developedVideoPath, isNotNull);
      expect(developedItem.posterBmpBytes, equals(gradedPoster));
      expect(developedItem.posterBmpBytes, isNot(equals(ungradedPoster)));
    },
  );

  test(
    'microphone/arming wait does not advance REC timer before RecordingActive, '
    'and native clip poster takes priority over viewfinder frame',
    () async {
      final rawClipFile = File('${tempDir.path}/armed_clip.mp4')
        ..writeAsBytesSync(<int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);
      final nativeUprightPoster = encodeSolidPosterBmp(
        width: 16,
        height: 9,
        r: 90,
        g: 140,
        b: 200,
      );
      final startGate = Completer<bool>();
      var stopCalls = 0;

      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      const channel = MethodChannel(HardwareCameraChannelName.methods);
      const orientationChannel =
          MethodChannel(HardwareCameraChannelName.orientation);
      messenger.setMockMethodCallHandler(orientationChannel, (call) async {
        return null;
      });
      addTearDown(() {
        messenger.setMockMethodCallHandler(orientationChannel, null);
      });

      final previewRgb = Uint8List.fromList(List<int>.filled(8 * 6 * 3, 128));
      final cameraService = CrossPlatformCameraService(
        controllerOverride: PlatformWebCameraController(
          platformOverride: HostCameraPlatform.ios,
          captureCacheDirOverride: tempDir,
        ),
      );
      addTearDown(cameraService.dispose);
      final container = createTestContainer(
        installCameraMock: false,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
        ],
      );

      messenger.setMockMethodCallHandler(channel, (call) async {
        switch (call.method) {
          case 'probeCapabilities':
            return <String, Object?>{
              'hasCameraHardware': true,
              'supportsRawSensor': true,
              'deviceMake': 'Apple',
              'deviceModel': 'iPhone 16 Pro',
              'cfaPattern': 'RGGB',
              'sensorWidth': 4032,
              'sensorHeight': 3024,
              'lensFacing': 'back',
              'sensorOrientationDegrees': 90,
              'rawResolutionMode': 'standard',
            };
          case 'startLiveStream':
            return <String, Object?>{
              'started': true,
              'previewTextureId': null,
              'previewRenderMode': 'engineFrameStream',
            };
          case 'pollPreviewFrame':
            return <String, Object?>{
              'available': true,
              'width': 8,
              'height': 6,
              'rgbBytes': previewRgb,
              'sensorOrientationDegrees': 90,
              'lensFacing': 'back',
            };
          case 'startVideoRecording':
            return startGate.future;
          case 'stopVideoRecording':
            stopCalls += 1;
            return <String, Object?>{
              'videoFilePath': rawClipFile.path,
              'posterBmpBytes': nativeUprightPoster,
              'width': 1920,
              'height': 1080,
              'fps': 30,
              'durationMs': 1200,
              'droppedFrames': 0,
              'orientationDegrees': 0,
              'is10BitLog': false,
              'logSource': 'none',
            };
          default:
            return false;
        }
      });

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller
          .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
      // Let at least one live viewfinder frame arrive so `liveFrame` is populated.
      for (var i = 0; i < 20; i++) {
        if (container.read(filmicStudioControllerProvider).liveFrame != null) {
          break;
        }
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }
      expect(
          container.read(filmicStudioControllerProvider).liveFrame, isNotNull);

      // Start recording and hold in RecordingArming for 1100 ms (simulating the
      // iOS microphone permission prompt).
      final startFuture = controller.startVideoCapture();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(
        container.read(filmicStudioControllerProvider).recordingState,
        isA<RecordingArming>(),
      );
      await Future<void>.delayed(const Duration(milliseconds: 1100));
      expect(
        container.read(filmicStudioControllerProvider).recordingState,
        isA<RecordingArming>(),
      );

      // Grant microphone permission -> native recorder starts now.
      startGate.complete(true);
      await startFuture;
      final rightAfterGrant =
          container.read(filmicStudioControllerProvider).recordingState;
      expect(rightAfterGrant, isA<RecordingActive>());
      expect(
        (rightAfterGrant as RecordingActive).elapsed,
        equals(Duration.zero),
      );

      // Let live frames continue arriving briefly: elapsed must reflect only time
      // since RecordingActive began (< 500 ms), NEVER the 1.15 s spent arming.
      await Future<void>.delayed(const Duration(milliseconds: 120));
      final afterFirstFrames = container
          .read(filmicStudioControllerProvider)
          .recordingState as RecordingActive;
      expect(
        afterFirstFrames.elapsed,
        lessThan(const Duration(milliseconds: 600)),
      );
      expect(afterFirstFrames.formattedElapsed, equals('00:00'));

      // Stop recording: native upright poster takes priority over liveFrame BMP.
      await controller.stopVideoCapture();
      expect(stopCalls, equals(1));
      final savedClip = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .first;
      expect(savedClip.posterBmpBytes, equals(nativeUprightPoster));
    },
  );

  test(
    'stopping while still in RecordingArming cancels cleanly without saving a placeholder clip',
    () async {
      final startGate = Completer<bool>();
      var stopCalls = 0;

      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      const channel = MethodChannel(HardwareCameraChannelName.methods);
      const orientationChannel =
          MethodChannel(HardwareCameraChannelName.orientation);
      messenger.setMockMethodCallHandler(orientationChannel, (call) async {
        return null;
      });
      addTearDown(() {
        messenger.setMockMethodCallHandler(orientationChannel, null);
      });

      final cameraService = CrossPlatformCameraService(
        controllerOverride: PlatformWebCameraController(
          platformOverride: HostCameraPlatform.ios,
          captureCacheDirOverride: tempDir,
        ),
      );
      addTearDown(cameraService.dispose);
      final container = createTestContainer(
        installCameraMock: false,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
        ],
      );

      messenger.setMockMethodCallHandler(channel, (call) async {
        switch (call.method) {
          case 'probeCapabilities':
            return <String, Object?>{
              'hasCameraHardware': true,
              'supportsRawSensor': false,
              'deviceMake': 'Apple',
              'deviceModel': 'iPhone 16 Pro',
              'cfaPattern': 'NONE',
              'sensorWidth': 4032,
              'sensorHeight': 3024,
              'lensFacing': 'back',
              'sensorOrientationDegrees': 90,
              'rawResolutionMode': 'none',
            };
          case 'startLiveStream':
            return <String, Object?>{
              'started': true,
              'previewTextureId': null,
              'previewRenderMode': 'engineFrameStream',
            };
          case 'startVideoRecording':
            return startGate.future;
          case 'stopVideoRecording':
            stopCalls += 1;
            return <String, Object?>{
              'videoFilePath': '${tempDir.path}/unused.mp4',
              'posterBmpBytes': Uint8List(0),
              'width': 1920,
              'height': 1080,
              'fps': 30,
              'durationMs': 50,
              'droppedFrames': 0,
              'orientationDegrees': 0,
              'is10BitLog': false,
              'logSource': 'none',
            };
          default:
            return false;
        }
      });

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller
          .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);

      final startFuture = controller.startVideoCapture();
      await Future<void>.delayed(const Duration(milliseconds: 25));
      expect(
        container.read(filmicStudioControllerProvider).recordingState,
        isA<RecordingArming>(),
      );

      // User taps stop while still arming: returns immediately to RecordingIdle
      // without saving a bogus clip.
      await controller.toggleVideoCapture();
      expect(
        container.read(filmicStudioControllerProvider).recordingState,
        isA<RecordingIdle>(),
      );
      expect(
        container.read(filmicStudioControllerProvider).capturedVideoClips,
        isEmpty,
      );

      // When the in-flight startVideoRecording later resolves, the orphaned
      // native session is stopped and state stays RecordingIdle.
      startGate.complete(true);
      await startFuture;
      expect(stopCalls, equals(1));
      expect(
        container.read(filmicStudioControllerProvider).recordingState,
        isA<RecordingIdle>(),
      );
      expect(
        container.read(filmicStudioControllerProvider).capturedVideoClips,
        isEmpty,
      );
    },
  );

  test(
    'CaptureQueueService pauses FIFO execution while foreground capture/recording is active '
    'and drains in FIFO order on resume before notifying idle listeners',
    () async {
      final executedFrames = <String>[];
      var idleNotifications = 0;
      final queue = CaptureQueueService()
        ..addIdleListener(() {
          idleNotifications += 1;
        });
      addTearDown(queue.dispose);

      queue.pause();
      expect(queue.isPaused, isTrue);

      final t1 = queue.enqueueCaptureDevelopment(
        job: const CaptureDevelopmentJob(
          frameId: 'FRM-0001',
          inputPath: '/tmp/in1.dng',
          outputJpegPath: '/tmp/out1.jpg',
        ),
        developTask: () async {
          executedFrames.add('FRM-0001');
          return null;
        },
      );
      final t2 = queue.enqueueCaptureDevelopment(
        job: const CaptureDevelopmentJob(
          frameId: 'FRM-0002',
          inputPath: '/tmp/in2.dng',
          outputJpegPath: '/tmp/out2.jpg',
        ),
        developTask: () async {
          executedFrames.add('FRM-0002');
          return null;
        },
      );

      await Future<void>.delayed(const Duration(milliseconds: 30));
      expect(executedFrames, isEmpty);
      expect(queue.pendingCount, equals(2));
      expect(queue.hasActiveOrPendingWork, isTrue);
      expect(idleNotifications, equals(0));

      queue.resume();
      expect(queue.isPaused, isFalse);

      await Future.wait(<Future<Object?>>[t1.whenCompleted, t2.whenCompleted]);
      expect(executedFrames, equals(<String>['FRM-0001', 'FRM-0002']));
      expect(queue.hasActiveOrPendingWork, isFalse);
      expect(idleNotifications, equals(1));
    },
  );

  test(
    'video recording pauses CaptureQueueService and queues background video clip '
    'development until both recording and queued photo developments finish',
    () async {
      final rawClip1 = File('${tempDir.path}/clip1.mp4')
        ..writeAsBytesSync(<int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);
      final rawClip2 = File('${tempDir.path}/clip2.mp4')
        ..writeAsBytesSync(<int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);
      final poster = encodeSolidPosterBmp(
        width: 8,
        height: 8,
        r: 180,
        g: 140,
        b: 90,
      );
      final events = <String>[];
      var clipCounter = 0;

      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      const channel = MethodChannel(HardwareCameraChannelName.methods);
      const orientationChannel =
          MethodChannel(HardwareCameraChannelName.orientation);
      messenger.setMockMethodCallHandler(orientationChannel, (call) async {
        return null;
      });
      addTearDown(() {
        messenger.setMockMethodCallHandler(orientationChannel, null);
      });

      final androidCameraService = CrossPlatformCameraService(
        controllerOverride: PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
          captureCacheDirOverride: tempDir,
        ),
      );
      addTearDown(androidCameraService.dispose);
      final container = createTestContainer(
        installCameraMock: false,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider
              .overrideWithValue(androidCameraService),
        ],
      );

      messenger.setMockMethodCallHandler(channel, (call) async {
        switch (call.method) {
          case 'probeCapabilities':
            return <String, Object?>{
              'hasCameraHardware': true,
              'supportsRawSensor': true,
              'deviceMake': 'Google',
              'deviceModel': 'Pixel 9 Pro',
              'cfaPattern': 'RGGB',
              'sensorWidth': 4032,
              'sensorHeight': 3024,
              'lensFacing': 'back',
              'sensorOrientationDegrees': 90,
              'rawResolutionMode': 'standard',
              'supportedLogSource': 'hlg10',
              'supports10BitHdrEncode': true,
            };
          case 'startLiveStream':
            return <String, Object?>{
              'started': true,
              'previewTextureId': null,
              'previewRenderMode': 'engineFrameStream',
            };
          case 'startVideoRecording':
            return true;
          case 'stopVideoRecording':
            clipCounter += 1;
            final file = clipCounter == 1 ? rawClip1 : rawClip2;
            return <String, Object?>{
              'videoFilePath': file.path,
              'posterBmpBytes': poster,
              'width': 1920,
              'height': 1080,
              'fps': 30,
              'durationMs': 1000,
              'droppedFrames': 0,
              'orientationDegrees': 0,
              'is10BitLog': false,
              'logSource': 'none',
            };
          case 'developVideoClip':
            final args = Map<Object?, Object?>.from(call.arguments as Map);
            final outPath = args[HardwareCameraArg.outputClipPath] as String;
            events.add('video_develop_start');
            File(outPath).writeAsBytesSync(<int>[1, 2, 3, 4]);
            return <String, Object?>{
              HardwareCameraKey.videoFilePath: outPath,
              HardwareCameraKey.posterBmpBytes: poster,
              HardwareCameraKey.developedFrames: 30,
              HardwareCameraKey.developElapsedMs: 120,
            };
          default:
            return true;
        }
      });

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller
          .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
      controller.setCaptureMode(CaptureMode.video);

      // Start recording: CaptureQueueService must pause immediately.
      await controller.startVideoCapture();
      expect(controller.captureQueue.isPaused, isTrue);

      // Enqueue a photo development while recording is active: it must stay
      // queued without running until recording stops.
      final photoTicket = controller.captureQueue.enqueueCaptureDevelopment(
        job: const CaptureDevelopmentJob(
          frameId: 'FRM-0099',
          inputPath: '/tmp/in99.dng',
          outputJpegPath: '/tmp/out99.jpg',
        ),
        developTask: () async {
          events.add('photo_develop_start');
          await Future<void>.delayed(const Duration(milliseconds: 30));
          events.add('photo_develop_done');
          return null;
        },
      );
      await Future<void>.delayed(const Duration(milliseconds: 30));
      expect(events, isEmpty);

      // Stop recording: photo development must run FIRST, and only after it
      // completes may background video clip development start!
      await controller.stopVideoCapture();
      expect(controller.captureQueue.isPaused, isFalse);

      await photoTicket.whenCompleted;
      for (var i = 0; i < 40; i++) {
        final clips =
            container.read(filmicStudioControllerProvider).capturedVideoClips;
        if (clips.isNotEmpty &&
            clips.first.developedVideoPath != null &&
            !clips.first.isDeveloping) {
          break;
        }
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }

      expect(
        events,
        equals(<String>[
          'photo_develop_start',
          'photo_develop_done',
          'video_develop_start',
        ]),
      );
    },
  );
}
