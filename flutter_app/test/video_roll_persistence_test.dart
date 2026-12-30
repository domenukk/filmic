import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Map<Object?, Object?> _pixel9ProHlgCapabilities = <Object?, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.cameraId: '0',
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: 4032,
  HardwareCameraKey.sensorHeight: 3024,
  HardwareCameraKey.lensFacing: 'back',
  HardwareCameraKey.sensorOrientationDegrees: 90,
  HardwareCameraKey.rawResolutionMode: 'maximumResolution',
  HardwareCameraKey.supportedLogSource: 'hlg10',
  HardwareCameraKey.supports10BitHdrEncode: true,
  HardwareCameraKey.fallbackReason: null,
};

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S7b Video Roll Persistence, Lifecycle Resume, and Store Indexing', () {
    testWidgets(
      'S7b: recorded video roll items and checkpointed develop progress persist across app restarts and automatically resume unfinished grading',
      (tester) async {
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        const orientationChannel = MethodChannel(
          HardwareCameraChannelName.orientation,
        );
        installDefaultMockCameraChannel();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        messenger.setMockMethodCallHandler(orientationChannel, (call) async {
          return null;
        });
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_video_persist_',
        );
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
          messenger.setMockMethodCallHandler(orientationChannel, null);
          if (tempDir.existsSync()) {
            tempDir.deleteSync(recursive: true);
          }
        });

        var developAttempt = 0;
        final observedJobIds = <String>[];
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _pixel9ProHlgCapabilities;
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <Object?, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: null,
              HardwareCameraKey.previewRenderMode: 'engineFrameStream',
            };
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            return null;
          }
          if (call.method == HardwareCameraMethod.startVideoRecording.wire) {
            return true;
          }
          if (call.method == HardwareCameraMethod.stopVideoRecording.wire) {
            final logFile = File('${tempDir.path}/persist_log_1080p.mp4')
              ..writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: logFile.path,
              HardwareCameraKey.posterBmpBytes: Uint8List(0),
              HardwareCameraKey.width: 1920,
              HardwareCameraKey.height: 1080,
              HardwareCameraKey.fps: 30,
              HardwareCameraKey.durationMs: 3000,
              HardwareCameraKey.droppedFrames: 0,
              HardwareCameraKey.orientationDegrees: 0,
              HardwareCameraKey.is10BitLog: true,
              HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
            };
          }
          if (call.method == HardwareCameraMethod.videoDevelopProgress.wire) {
            return <Object?, Object?>{HardwareCameraKey.developProgress: 0.55};
          }
          if (call.method == HardwareCameraMethod.developVideoClip.wire) {
            developAttempt += 1;
            final args = Map<Object?, Object?>.from(call.arguments as Map);
            final jobId = args[HardwareCameraArg.developJobId] as String;
            observedJobIds.add(jobId);
            if (developAttempt == 1) {
              throw PlatformException(
                code: 'INTERRUPTED',
                message: 'Simulated OS interruption mid-grade',
              );
            }
            final outPath = args[HardwareCameraArg.outputClipPath] as String;
            File(
              outPath,
            ).writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: outPath,
              HardwareCameraKey.developedFrames: 90,
              HardwareCameraKey.developElapsedMs: 60,
            };
          }
          return true;
        });

        final sharedStorage = createTestStorageLocations();

        final firstContainer = createTestContainer(
          locations: sharedStorage,
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );

        final firstController = firstContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await firstController.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await firstController.startVideoCapture();
          await firstController.stopVideoCapture();
          await Future<void>.delayed(const Duration(milliseconds: 80));
        });
        await tester.pump();

        final firstClip = firstContainer
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(firstClip.developedVideoPath, isNull);
        expect(firstClip.pendingDevelopJobId, isNotNull);

        // Simulate app restart with a fresh ProviderContainer reading the same storage.
        final secondContainer = createTestContainer(
          locations: sharedStorage,
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );

        await tester.runAsync(() async {
          secondContainer.read(filmicStudioControllerProvider);
          await Future<void>.delayed(const Duration(milliseconds: 120));
        });
        await tester.pump();

        // Cold startup inside the live camera viewfinder must NOT spin up
        // background video development while the camera preview is active.
        final coldClips = secondContainer
            .read(filmicStudioControllerProvider)
            .capturedVideoClips;
        expect(coldClips, hasLength(1));
        expect(coldClips.single.developedVideoPath, isNull);
        expect(
          coldClips.single.pendingDevelopJobId,
          equals(firstClip.pendingDevelopJobId),
        );
        expect(observedJobIds, hasLength(1));

        // Leaving the live viewfinder (opening Darkroom) immediately resumes
        // the deferred video development with the preserved job ID.
        final secondController = secondContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          secondController.selectWorkspace(WorkspaceTab.darkroom);
          await Future<void>.delayed(const Duration(milliseconds: 120));
        });
        await tester.pump();

        final restoredClips = secondContainer
            .read(filmicStudioControllerProvider)
            .capturedVideoClips;
        expect(restoredClips, hasLength(1));
        final restoredClip = restoredClips.single;
        expect(restoredClip.id, equals(firstClip.id));
        expect(restoredClip.is10BitLog, isTrue);
        expect(restoredClip.developedVideoPath, isNotNull);
        expect(restoredClip.pendingDevelopJobId, isNull);
        expect(restoredClip.developProgress, isNull);
        expect(observedJobIds.length, greaterThanOrEqualTo(2));
        expect(observedJobIds.last, equals(observedJobIds.first));
      },
    );

    testWidgets(
      'S7b: Android background pause -> resume flushes video roll state, defers resume during live viewfinder, and automatically resumes when opening Darkroom',
      (tester) async {
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        const orientationChannel = MethodChannel(
          HardwareCameraChannelName.orientation,
        );
        installDefaultMockCameraChannel();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        messenger.setMockMethodCallHandler(orientationChannel, (call) async {
          return null;
        });
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_video_lifecycle_',
        );
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
          messenger.setMockMethodCallHandler(orientationChannel, null);
          if (tempDir.existsSync()) {
            tempDir.deleteSync(recursive: true);
          }
        });

        var failDevelop = true;
        var developCalls = 0;
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _pixel9ProHlgCapabilities;
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <Object?, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: null,
              HardwareCameraKey.previewRenderMode: 'engineFrameStream',
            };
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            return null;
          }
          if (call.method == HardwareCameraMethod.startVideoRecording.wire) {
            return true;
          }
          if (call.method == HardwareCameraMethod.stopVideoRecording.wire) {
            final logFile = File('${tempDir.path}/lifecycle_log_1080p.mp4')
              ..writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: logFile.path,
              HardwareCameraKey.posterBmpBytes: Uint8List(0),
              HardwareCameraKey.width: 1920,
              HardwareCameraKey.height: 1080,
              HardwareCameraKey.fps: 30,
              HardwareCameraKey.durationMs: 2500,
              HardwareCameraKey.droppedFrames: 0,
              HardwareCameraKey.orientationDegrees: 0,
              HardwareCameraKey.is10BitLog: true,
              HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
            };
          }
          if (call.method == HardwareCameraMethod.developVideoClip.wire) {
            developCalls += 1;
            final args = Map<Object?, Object?>.from(call.arguments as Map);
            if (failDevelop) {
              throw PlatformException(
                code: 'PAUSED',
                message: 'Interrupted before foreground resume',
              );
            }
            final outPath = args[HardwareCameraArg.outputClipPath] as String;
            File(
              outPath,
            ).writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: outPath,
              HardwareCameraKey.developedFrames: 75,
              HardwareCameraKey.developElapsedMs: 50,
            };
          }
          return true;
        });

        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await controller.startVideoCapture();
          await controller.stopVideoCapture();
          await Future<void>.delayed(const Duration(milliseconds: 60));
        });
        await tester.pump();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedVideoClips
              .single
              .developedVideoPath,
          isNull,
        );
        expect(developCalls, 1);

        // Transition to paused and then resumed while still in live viewfinder:
        // must not immediately launch background video development during live preview.
        failDevelop = false;
        await tester.runAsync(() async {
          controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
          await Future<void>.delayed(const Duration(milliseconds: 30));
          controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
          await Future<void>.delayed(const Duration(milliseconds: 80));
        });
        await tester.pump();
        expect(developCalls, 1);

        // Leaving live camera for Darkroom immediately resumes unfinished grading.
        await tester.runAsync(() async {
          controller.selectWorkspace(WorkspaceTab.darkroom);
          await Future<void>.delayed(const Duration(milliseconds: 100));
        });
        await tester.pump();

        final clipAfterResume = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(clipAfterResume.developedVideoPath, isNotNull);
        expect(clipAfterResume.developError, isNull);
        expect(developCalls, 2);
      },
    );

    testWidgets(
      'S92.7: cold restore reconciles already-completed *_dev_<job>.mp4 sidecar without re-developing',
      (tester) async {
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        const orientationChannel = MethodChannel(
          HardwareCameraChannelName.orientation,
        );
        installDefaultMockCameraChannel();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        messenger.setMockMethodCallHandler(orientationChannel, (call) async {
          return null;
        });
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_video_reconcile_',
        );
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
          messenger.setMockMethodCallHandler(orientationChannel, null);
          if (tempDir.existsSync()) {
            tempDir.deleteSync(recursive: true);
          }
        });

        var developCalls = 0;
        String? capturedOutPath;
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _pixel9ProHlgCapabilities;
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <Object?, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: null,
              HardwareCameraKey.previewRenderMode: 'engineFrameStream',
            };
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            return null;
          }
          if (call.method == HardwareCameraMethod.startVideoRecording.wire) {
            return true;
          }
          if (call.method == HardwareCameraMethod.stopVideoRecording.wire) {
            final logFile = File('${tempDir.path}/reconcile_log_1080p.mp4')
              ..writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: logFile.path,
              HardwareCameraKey.posterBmpBytes: Uint8List(0),
              HardwareCameraKey.width: 1920,
              HardwareCameraKey.height: 1080,
              HardwareCameraKey.fps: 30,
              HardwareCameraKey.durationMs: 2500,
              HardwareCameraKey.droppedFrames: 0,
              HardwareCameraKey.orientationDegrees: 0,
              HardwareCameraKey.is10BitLog: true,
              HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
            };
          }
          if (call.method == HardwareCameraMethod.developVideoClip.wire) {
            developCalls += 1;
            final args = Map<Object?, Object?>.from(call.arguments as Map);
            capturedOutPath = args[HardwareCameraArg.outputClipPath] as String;
            throw PlatformException(
              code: 'KILLED',
              message: 'App killed before Dart persisted completed output',
            );
          }
          return true;
        });

        final sharedStorage = createTestStorageLocations();
        final firstContainer = createTestContainer(
          locations: sharedStorage,
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );
        final firstController = firstContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await firstController.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await firstController.startVideoCapture();
          await firstController.stopVideoCapture();
          await Future<void>.delayed(const Duration(milliseconds: 80));
        });
        await tester.pump();
        expect(developCalls, 1);
        expect(capturedOutPath, isNotNull);

        // Simulate native background service finishing and committing the output
        // MP4 to disk before the next cold launch.
        File(
          capturedOutPath!,
        ).writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70, 1, 2]);

        final secondContainer = createTestContainer(
          locations: sharedStorage,
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );
        await tester.runAsync(() async {
          secondContainer.read(filmicStudioControllerProvider);
          await Future<void>.delayed(const Duration(milliseconds: 120));
          secondContainer
              .read(filmicStudioControllerProvider.notifier)
              .selectWorkspace(WorkspaceTab.darkroom);
          await Future<void>.delayed(const Duration(milliseconds: 120));
        });
        await tester.pump();

        final reconciled = secondContainer
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(reconciled.developedVideoPath, equals(capturedOutPath));
        expect(reconciled.pendingDevelopJobId, isNull);
        expect(reconciled.developProgress, isNull);
        expect(
          developCalls,
          1,
          reason: 'Completed video output on disk must never be re-developed',
        );
      },
    );

    test(
      'CaptureRollStore.persistVideoRoll avoids O(N) poster blob rewrites during progress updates and controller supports Hold-for-Original, Undo/Redo/History, 1:1 slider coalescing & sub-1.0x zoom',
      () async {
        final locations = createTestStorageLocations();
        final innerBlobs = openCaptureRollBlobs(locations);
        final countingBlobs = _WriteCountingBlobs(innerBlobs);
        const bridge = FilmicBridgeService();
        final store = CaptureRollStore(blobs: countingBlobs, bridge: bridge);

        final dummyVidFile = File('${locations.rollDir}/vid1.mp4');
        if (!dummyVidFile.existsSync()) {
          dummyVidFile.writeAsBytesSync(<int>[1, 2, 3, 4]);
        }
        final dummyDevFile = File('${locations.rollDir}/vid1_dev.mov');
        if (!dummyDevFile.existsSync()) {
          dummyDevFile.writeAsBytesSync(<int>[5, 6, 7, 8]);
        }

        final posterA = Uint8List.fromList(<int>[0x42, 0x4D, 1, 2, 3, 4]);
        final posterB = Uint8List.fromList(<int>[0x42, 0x4D, 5, 6, 7, 8]);
        final clipA = VideoRollItem(
          id: 'VID-0001',
          capturedAt: DateTime.utc(2026, 10, 21, 12),
          videoFilePath: dummyVidFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: posterA,
          width: 1920,
          height: 1080,
          fps: 30,
          duration: const Duration(seconds: 4),
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: 'HLG10',
          logSource: HardwareLogSource.hlg10,
          stockId: FilmStockId.chrome64,
          recipeSnapshot: bridge.presetForStock(FilmStockId.chrome64).recipe,
          pendingDevelopJobId: 'VID-0001-100',
          developProgress: 0.05,
        );

        await store.persistVideoRoll(<VideoRollItem>[clipA]);
        expect(countingBlobs.writesFor('VID-0001/poster.jpg'), equals(1));

        // Subsequent progress ticks must only rewrite video_roll_index.json, never VID-0001/poster.jpg.
        await store.persistVideoRoll(<VideoRollItem>[
          clipA.copyWith(developProgress: 0.35),
        ]);
        await store.persistVideoRoll(<VideoRollItem>[
          clipA.copyWith(developProgress: 0.75),
        ]);
        await store.persistVideoRoll(<VideoRollItem>[
          clipA.copyWith(
            developedVideoPath: dummyDevFile.path,
            clearPendingDevelopJobId: true,
            clearDevelopProgress: true,
          ),
        ]);
        expect(countingBlobs.writesFor('VID-0001/poster.jpg'), equals(1));

        // Adding a second clip writes only VID-0002/poster.jpg without rewriting VID-0001/poster.jpg.
        final clipB = clipA.copyWith(id: 'VID-0002', posterBmpBytes: posterB);
        await store.persistVideoRoll(<VideoRollItem>[clipB, clipA]);
        expect(countingBlobs.writesFor('VID-0001/poster.jpg'), equals(1));
        expect(countingBlobs.writesFor('VID-0002/poster.jpg'), equals(1));

        // Updating a clip's poster with a new Uint8List writes the updated poster exactly once.
        final updatedPosterA = Uint8List.fromList(<int>[
          0x42,
          0x4D,
          9,
          9,
          9,
          9,
        ]);
        await store.persistVideoRoll(<VideoRollItem>[
          clipB,
          clipA.copyWith(posterBmpBytes: updatedPosterA),
        ]);
        expect(countingBlobs.writesFor('VID-0001/poster.jpg'), equals(2));
        expect(countingBlobs.writesFor('VID-0002/poster.jpg'), equals(1));

        // Verify loadVideoRoll resilience against corrupt index JSON and malformed clip entries.
        await countingBlobs.write(
          StorageConstants.videoRollIndexFileName,
          Uint8List.fromList(utf8.encode('{corrupt json')),
        );
        expect(await store.loadVideoRoll(), isEmpty);
        await countingBlobs.write(
          StorageConstants.videoRollIndexFileName,
          Uint8List.fromList(
            utf8.encode(
              jsonEncode(<String, Object?>{
                VideoRollJsonKeys.formatVersion: 1,
                VideoRollJsonKeys.clips: <Object?>[
                  <String, Object?>{
                    VideoRollJsonKeys.id: 'VID-BAD',
                    VideoRollJsonKeys.capturedAt: '2026-10-21T12:00:00Z',
                    VideoRollJsonKeys.videoFilePath: dummyVidFile.path,
                    VideoRollJsonKeys.width: 1920,
                    VideoRollJsonKeys.height: 1080,
                    VideoRollJsonKeys.fps: 30,
                    VideoRollJsonKeys.durationMs: 1000,
                    VideoRollJsonKeys.stockId: 'unknownStock',
                    VideoRollJsonKeys.recipeJson: '{}',
                  },
                  <String, Object?>{
                    ...clipB
                        .copyWith(fileStatus: VideoClipFileStatus.placeholder)
                        .toJson(
                          posterKey: 'VID-0002/poster.bmp',
                          encodeRecipe: bridge.toJson,
                        ),
                    VideoRollJsonKeys.xmpSidecarPath: 999,
                    VideoRollJsonKeys.droppedFrames: 'invalid',
                    VideoRollJsonKeys.logSourceLabel: 42,
                    VideoRollJsonKeys.developedFromLogClipId: 77,
                  },
                ],
              }),
            ),
          ),
        );
        final recovered = await store.loadVideoRoll();
        expect(recovered.map((c) => c.id), equals(<String>['VID-0002']));
        expect(recovered.single.droppedFrames, equals(0));
        expect(recovered.single.xmpSidecarPath, isNull);

        // Verify Hold-for-Original, Undo/Redo/History stack, 1:1 slider coalescing, sub-1.0x zoom, and cancelVideoDevelop.
        expect(LayoutConstants.minInteractiveZoomScale, closeTo(0.5, 1e-6));
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);
        expect(await controller.cancelVideoDevelop('VID-0002'), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedVideoClips
              .single
              .pendingDevelopJobId,
          isNull,
        );

        controller.setHoldingOriginalCompare(true);
        expect(
          container.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isTrue,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveSplitCompareRatio,
          closeTo(LayoutConstants.splitCompareFullyUngraded, 1e-6),
        );
        controller.setHoldingOriginalCompare(false);

        final initialContrast = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .contrast;
        final initialHistoryCount = container
            .read(filmicStudioControllerProvider)
            .editHistory
            .entries
            .length;
        currentDialScrubSessionId = 4242;
        controller.setContrast(1.25);
        controller.setContrast(1.45);
        currentDialScrubSessionId = null;
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .entries
              .length,
          equals(initialHistoryCount + 1),
        );
        controller.undoEdit();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.contrast,
          closeTo(initialContrast, 1e-4),
        );
        controller.redoEdit();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.contrast,
          closeTo(1.45, 1e-4),
        );
        controller.jumpToEditHistory(0);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .currentIndex,
          equals(0),
        );
      },
    );

    test(
      'rebaseIosContainerPath updates rotated iOS sandbox container UUIDs and leaves non-iOS paths intact',
      () {
        const currentRef =
            '/var/mobile/Containers/Data/Application/63C3C1C2-3D27-4552-9AF7-98F4C2FD6E7F/Library/Application Support/roll/video_roll_index.json';
        const oldPersisted =
            '/var/mobile/Containers/Data/Application/FAA0FC95-11D0-40DE-9EDD-F2CD356FD92F/Library/Caches/captures/filmic_ios_1792793048478_log10.mp4';
        expect(
          CaptureRollStore.rebaseIosContainerPath(
            oldPersisted,
            currentReferencePath: currentRef,
          ),
          equals(
            '/var/mobile/Containers/Data/Application/63C3C1C2-3D27-4552-9AF7-98F4C2FD6E7F/Library/Caches/captures/filmic_ios_1792793048478_log10.mp4',
          ),
        );
        expect(
          CaptureRollStore.rebaseIosContainerPath(
            '/tmp/filmic/clip.mp4',
            currentReferencePath: currentRef,
          ),
          equals('/tmp/filmic/clip.mp4'),
        );
        expect(
          CaptureRollStore.rebaseIosContainerPath(
            oldPersisted,
            currentReferencePath: '/tmp/filmic/roll/video_roll_index.json',
          ),
          equals(oldPersisted),
        );
      },
    );

    testWidgets(
      'VideoRollItem persists orientationDegrees through JSON round-trip, version clones, and developSelectedLogVideoClip after tilting device sideways',
      (tester) async {
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        const orientationChannel = MethodChannel(
          HardwareCameraChannelName.orientation,
        );
        installDefaultMockCameraChannel();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        messenger.setMockMethodCallHandler(orientationChannel, (call) async {
          return null;
        });
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_video_orient_',
        );
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
          messenger.setMockMethodCallHandler(orientationChannel, null);
          if (tempDir.existsSync()) {
            tempDir.deleteSync(recursive: true);
          }
        });

        const capturedOrientationDeg = 90;
        final recordedDevelopOrientations = <int>[];
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _pixel9ProHlgCapabilities;
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <Object?, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: null,
              HardwareCameraKey.previewRenderMode: 'engineFrameStream',
            };
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            return null;
          }
          if (call.method == HardwareCameraMethod.startVideoRecording.wire) {
            return true;
          }
          if (call.method == HardwareCameraMethod.stopVideoRecording.wire) {
            final logFile = File('${tempDir.path}/orient_log_1080p.mp4')
              ..writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: logFile.path,
              HardwareCameraKey.posterBmpBytes: Uint8List(0),
              HardwareCameraKey.width: 1920,
              HardwareCameraKey.height: 1080,
              HardwareCameraKey.fps: 30,
              HardwareCameraKey.durationMs: 2500,
              HardwareCameraKey.droppedFrames: 0,
              HardwareCameraKey.orientationDegrees: capturedOrientationDeg,
              HardwareCameraKey.is10BitLog: true,
              HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
            };
          }
          if (call.method == HardwareCameraMethod.developVideoClip.wire) {
            final args = Map<Object?, Object?>.from(call.arguments as Map);
            final outPath = args[HardwareCameraArg.outputClipPath] as String;
            File(
              outPath,
            ).writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: outPath,
              HardwareCameraKey.developedFrames: 75,
              HardwareCameraKey.developElapsedMs: 50,
            };
          }
          if (call.method == HardwareCameraMethod.developLogVideoClip.wire) {
            final args = Map<Object?, Object?>.from(call.arguments as Map);
            final outPath = args[HardwareCameraArg.outputClipPath] as String;
            File(
              outPath,
            ).writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: outPath,
              HardwareCameraKey.posterBmpBytes: Uint8List(0),
              HardwareCameraKey.width: 1920,
              HardwareCameraKey.height: 1080,
              HardwareCameraKey.fps: 30,
              HardwareCameraKey.durationMs: 2500,
              HardwareCameraKey.droppedFrames: 0,
              HardwareCameraKey.orientationDegrees: capturedOrientationDeg,
              HardwareCameraKey.is10BitLog: false,
              HardwareCameraKey.logSource: HardwareLogSource.none.wire,
            };
          }
          return true;
        });

        final sharedStorage = createTestStorageLocations();
        final container = createTestContainer(
          locations: sharedStorage,
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => _OrientationRecordingCameraService(
                recordedDevelopOrientations: recordedDevelopOrientations,
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );
        addTearDown(container.dispose);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          controller
            ..setCaptureMode(CaptureMode.video)
            ..updateGravity(
              const GravityVector(
                x: -9.81,
                y: 0.0,
                z: 0.0,
                source: GravitySource.gravity,
              ),
            );
          await controller.startVideoCapture();
          await controller.stopVideoCapture();
          await Future<void>.delayed(const Duration(milliseconds: 60));
        });
        await tester.pump();

        final recordedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(recordedClip.orientationDegrees, equals(capturedOrientationDeg));

        // JSON codec round-trip preserves recorded orientationDegrees and
        // defaults missing legacy keys cleanly to 0.
        const bridge = FilmicBridgeService();
        final encoded = recordedClip.toJson(
          posterKey: 'poster.jpg',
          encodeRecipe: bridge.toJson,
        );
        expect(
          encoded[VideoRollJsonKeys.orientationDegrees],
          equals(capturedOrientationDeg),
        );
        final decoded = VideoRollItem.tryFromJson(
          encoded,
          posterBmpBytes: Uint8List(0),
          decodeRecipe: bridge.fromJson,
        );
        expect(decoded?.orientationDegrees, equals(capturedOrientationDeg));
        final legacyJson = Map<String, Object?>.of(encoded)
          ..remove(VideoRollJsonKeys.orientationDegrees);
        final decodedLegacy = VideoRollItem.tryFromJson(
          legacyJson,
          posterBmpBytes: Uint8List(0),
          decodeRecipe: bridge.fromJson,
        );
        expect(decodedLegacy?.orientationDegrees, equals(0));

        // Version clone preserves recorded orientationDegrees.
        final clonedVariant = await tester.runAsync(
          () => controller.duplicateVideoClipAsNewRender(
            sourceClipId: recordedClip.id,
          ),
        );
        expect(
          clonedVariant?.orientationDegrees,
          equals(capturedOrientationDeg),
        );

        // Tilt the device upright / sideways differently AFTER capture, then
        // re-develop the Log clip. developLogVideoClip must receive the clip's
        // recorded 90°, NOT the live tilted device orientation!
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: 9.81,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .captureOrientation
              .degrees,
          isNot(equals(capturedOrientationDeg)),
        );
        final redeveloped = await tester.runAsync(
          () => controller.developSelectedLogVideoClip(
            clipId: recordedClip.id,
            targetStockId: FilmStockId.golden200,
          ),
        );
        expect(redeveloped, isNotNull);
        expect(redeveloped!.orientationDegrees, equals(capturedOrientationDeg));
        expect(
          recordedDevelopOrientations,
          equals(<int>[capturedOrientationDeg]),
        );
      },
    );
  });
}

final class _OrientationRecordingCameraService
    extends CrossPlatformCameraService {
  _OrientationRecordingCameraService({
    required this.recordedDevelopOrientations,
    super.controllerOverride,
  });

  final List<int> recordedDevelopOrientations;

  @override
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
    String? stockId,
  }) {
    recordedDevelopOrientations.add(sourceClip.orientationDegrees);
    return super.developLogVideoClip(
      sourceClip: sourceClip,
      recipeJson: recipeJson,
      outputDirectoryPath: outputDirectoryPath,
      stockId: stockId,
    );
  }
}

final class _WriteCountingBlobs implements CaptureRollBlobs {
  _WriteCountingBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final Map<String, int> _writeCounts = <String, int>{};

  int writesFor(String key) => _writeCounts[key] ?? 0;

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> move(String fromKey, String toKey) =>
      _inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) => _inner.delete(key);

  @override
  Future<Uint8List?> read(String key) => _inner.read(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();

  @override
  Future<void> write(String key, Uint8List bytes) {
    _writeCounts[key] = (_writeCounts[key] ?? 0) + 1;
    return _inner.write(key, bytes);
  }
}
