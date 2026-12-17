import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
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

Future<ProviderContainer> pumpStudioApp(WidgetTester tester) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(const Duration(milliseconds: 50));
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S7 & S7b Video Capture, 10-Bit Log UI, and Unified RollItem', () {
    testWidgets(
      'S7: switching to CaptureMode.video defaults shutter to 1/60 (180°), renders red shutter, shows ● REC 00:12 & dropped frames, and stops via the shutter',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final scope = await pumpStudioApp(tester);
        final controller = scope.read(filmicStudioControllerProvider.notifier);

        // Initially in photo mode; red video shutter indicator is absent.
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );
        expect(
          scope.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingIdle>(),
        );
        expect(
          find.byKey(const Key('video_red_shutter_indicator')),
          findsNothing,
        );

        // Switch to CaptureMode.video via controller.
        controller.setCaptureMode(CaptureMode.video);
        await tester.pump();

        final videoModeState = scope.read(filmicStudioControllerProvider);
        expect(videoModeState.captureMode, equals(CaptureMode.video));
        // 180° shutter default for 30fps = 1/60 s.
        expect(videoModeState.shutterSpeedS, closeTo(1.0 / 60.0, 1e-6));
        expect(
          find.byKey(const Key('video_red_shutter_indicator')),
          findsOneWidget,
        );

        // Tap the red shutter button to start recording.
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();

        expect(
          scope.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingActive>(),
        );

        // Advance recording elapsed to 00:12 with 2 dropped frames.
        controller.advanceRecordingElapsed(
          const Duration(seconds: 12),
          droppedFrames: 2,
        );
        await tester.pump();

        final elapsedBadge = find.byKey(const Key('video_rec_elapsed_badge'));
        expect(elapsedBadge, findsOneWidget);
        expect(
          find.descendant(of: elapsedBadge, matching: find.text('00:12')),
          findsOneWidget,
        );
        expect(
          find.text('${StringConstants.videoHudRecPrefix}00:12'),
          findsNothing,
        );
        expect(
          tester.getSemantics(elapsedBadge).label,
          contains('${StringConstants.videoHudRecPrefix}00:12'),
        );
        final videoHud = find.byKey(FilmicViewfinderKeys.videoRecordingHudBar);
        expect(
          find.descendant(of: videoHud, matching: find.text('AUTO')),
          findsNothing,
        );
        expect(
          find.descendant(of: videoHud, matching: find.textContaining('dB')),
          findsNothing,
        );
        expect(
          find.descendant(
            of: videoHud,
            matching: find.byWidgetPredicate(
              (w) =>
                  w is Container &&
                  w.decoration is BoxDecoration &&
                  (w.decoration! as BoxDecoration).border != null,
            ),
          ),
          findsNothing,
        );
        expect(
          find.byKey(const Key('video_rec_dropped_frames_badge')),
          findsOneWidget,
        );
        expect(find.text('DROP 2'), findsOneWidget);

        // Stop recording via the red shutter (the HUD has no STOP chip).
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();

        final savedState = scope.read(filmicStudioControllerProvider);
        expect(savedState.recordingState, isA<RecordingSaved>());
        expect(savedState.capturedVideoClips, hasLength(1));
        final clip = savedState.capturedVideoClips.first;
        expect(clip.durationLabel, equals('00:12'));
        expect(clip.droppedFrames, equals(2));
        expect(clip.resolutionLabel, equals('1920×1080'));
        expect(clip.fpsLabel, equals('30fps'));
      },
    );

    testWidgets(
      'S7: unifiedRollItems contains both PhotoRollItem and VideoRollItem, and VideoClipPlayerCard displays metadata and toggles inline playback',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final scope = await pumpStudioApp(tester);
        final controller = scope.read(filmicStudioControllerProvider.notifier);

        // Capture a still photo first, then record a video clip.
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(
            const Duration(seconds: 12),
            droppedFrames: 0,
          );
          await controller.stopVideoCapture();
        });
        await tester.pump(const Duration(milliseconds: 600));

        final state = scope.read(filmicStudioControllerProvider);
        final unified = state.unifiedRollItems;
        expect(unified, hasLength(2));
        expect(unified.whereType<PhotoRollItem>(), hasLength(1));
        expect(unified.whereType<VideoRollItem>(), hasLength(1));
        // Video clip was captured after the photo, so it sorts first (descending).
        expect(unified.first, isA<VideoRollItem>());
        expect(unified.last, isA<PhotoRollItem>());

        // Open Darkroom and verify full-screen poster preview, floating
        // transport bar, and zero duplicate video card row above the gallery.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_video_clip_card')),
          findsNothing,
        );
        const clipReadouts = <String>['00:12', '1920×1080', '30fps'];
        expect(
          find.text(clipReadouts.join(StringConstants.readoutSeparator)),
          findsOneWidget,
        );
        expect(find.byKey(DarkroomVideoPreview.posterKey), findsOneWidget);
        expect(
          find.byKey(DarkroomVideoPreview.transportPlayKey),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('video_clip_poster_image')),
          findsNothing,
        );
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isFalse,
        );

        await tester.tap(find.byKey(DarkroomVideoPreview.transportPlayKey));
        await tester.pump();

        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isTrue,
        );
        expect(
          find.byKey(const Key('video_clip_inline_player_viewport')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'S7b: Log Video is a Settings choice (hidden without capability), the viewfinder shows FLAT and a read-only LOG badge while recording, and Log cannot change mid-clip',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final scope = await pumpStudioApp(tester);
        final controller = scope.read(filmicStudioControllerProvider.notifier);
        controller.setCaptureMode(CaptureMode.video);
        controller.setLogRecordingCapability(available: false);
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump();

        // Hidden on 8-bit ISP cameras where canEnableLogRecording == false.
        final logSetting = find.byKey(const Key('toggle_log_recording_button'));
        expect(logSetting, findsNothing);

        // Enable 10-bit Log capability: the Settings choice appears.
        controller.setLogRecordingCapability(
          available: true,
          logSourceLabel: 'ACEScct',
        );
        await tester.pump();
        expect(logSetting, findsOneWidget);
        expect(find.text('10-Bit ACEScct'), findsOneWidget);

        await tester.ensureVisible(logSetting);
        await tester.pump();
        await tester.tap(logSetting);
        await tester.pump();
        final logState = scope.read(filmicStudioControllerProvider);
        expect(logState.logRecordingEnabled, isTrue);
        expect(logState.logFlatViewEnabled, isFalse);

        // Back on the viewfinder: no LOG toggle there, FLAT is available,
        // and the LOG badge only appears once recording.
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump();
        expect(logSetting, findsNothing);
        expect(
          find.byKey(const Key('toggle_log_flat_view_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('viewfinder_log_monitoring_badge')),
          findsNothing,
        );

        await controller.startVideoCapture();
        await tester.pump();
        expect(
          find.byKey(const Key('viewfinder_log_monitoring_badge')),
          findsOneWidget,
        );

        // The encoding is fixed for the whole clip.
        controller.toggleLogRecording();
        await tester.pump();
        expect(
          scope.read(filmicStudioControllerProvider).logRecordingEnabled,
          isTrue,
        );

        // Toggle one-tap FLAT view while False Color / Zebra remain active on the log signal.
        controller.toggleFalseColor();
        controller.toggleZebraStripes();
        await tester.tap(find.byKey(const Key('toggle_log_flat_view_button')));
        await tester.pump();

        final flatState = scope.read(filmicStudioControllerProvider);
        expect(flatState.logFlatViewEnabled, isTrue);
        expect(flatState.activeRecipe.falseColorEnabled, isTrue);
        expect(flatState.activeRecipe.zebraStripesEnabled, isTrue);

        await controller.stopVideoCapture();
        await tester.pump();
      },
    );

    testWidgets(
      'S7b: tapping darkroom_develop_log_clip_button develops a 10-bit Log VideoRollItem into a new graded VideoRollItem while leaving the original Log clip untouched',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final scope = await pumpStudioApp(tester);
        final controller = scope.read(filmicStudioControllerProvider.notifier);
        controller.setCaptureMode(CaptureMode.video);
        controller.setLogRecordingCapability(
          available: true,
          logSourceLabel: 'ACEScct',
        );
        controller.toggleLogRecording();

        // Record a 10-bit Log clip under Kodachrome 64.
        await tester.runAsync(() async {
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(const Duration(seconds: 15));
          await controller.stopVideoCapture();
        });
        await tester.pump();

        final originalLogClip =
            scope.read(filmicStudioControllerProvider).capturedVideoClips.first;
        expect(originalLogClip.is10BitLog, isTrue);
        final originalLogPath = originalLogClip.videoFilePath;

        // Switch active stock to CineStill 800T and open Darkroom.
        controller.selectFilmStock(FilmStockId.tungsten800T);
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_develop_log_clip_button')),
          findsOneWidget,
        );

        // Tap 'Develop Clip' button.
        await tester.tap(
          find.byKey(const Key('darkroom_develop_log_clip_button')),
        );
        await tester.pump();

        final afterDevelop = scope.read(filmicStudioControllerProvider);
        expect(afterDevelop.capturedVideoClips, hasLength(2));

        final developedClip = afterDevelop.capturedVideoClips.first;
        final preservedLogClip = afterDevelop.capturedVideoClips.last;

        // Verify new graded clip has active CineStill 800T recipe and links to source Log clip.
        expect(developedClip.is10BitLog, isFalse);
        expect(
          developedClip.developedFromLogClipId,
          equals(originalLogClip.id),
        );
        expect(developedClip.stockId, equals(FilmStockId.tungsten800T));
        expect(developedClip.videoFilePath, isNot(equals(originalLogPath)));
        expect(
            developedClip.gradedClipPath, equals(developedClip.videoFilePath));
        expect(developedClip.posterFrameBmp, isNotEmpty);
        expect(File(developedClip.videoFilePath).existsSync(), isTrue);

        // Verify original 10-bit Log clip and its file path are 100% untouched.
        expect(preservedLogClip.id, equals(originalLogClip.id));
        expect(preservedLogClip.is10BitLog, isTrue);
        expect(preservedLogClip.videoFilePath, equals(originalLogPath));
        expect(preservedLogClip.gradedClipPath,
            equals(developedClip.videoFilePath));
        expect(preservedLogClip.stockId, equals(FilmStockId.chrome64));
        expect(File(originalLogPath).existsSync(), isTrue);
      },
    );

    test(
      'S16.2: FilmicBridgeService exposes 180-degree shutter denominator, real grading benchmark, and batch 10-bit Log frame development',
      () async {
        const bridge = FilmicBridgeService();
        expect(bridge.default180DegreeShutterDenominator(24), equals(48));
        expect(bridge.default180DegreeShutterDenominator(30), equals(60));
        expect(bridge.default180DegreeShutterDenominator(60), equals(120));

        final seed0 = bridge.nextVideoGrainSeed(
          baseSeed: 42,
          frameIndex: 0,
        );
        final seed1 = bridge.nextVideoGrainSeed(
          baseSeed: 42,
          frameIndex: 1,
        );
        expect(seed0, isNot(equals(seed1)));

        final recipe = bridge.defaultRecipe();
        final report = await bridge.benchmarkVideoGradingMode(
          mode: const VideoResolutionMode(width: 1280, height: 720, fps: 30),
          recipe: recipe,
          sampleWidth: 32,
          sampleHeight: 18,
          sampleFrames: 2,
        );
        expect(report.mode.width, equals(1280));
        expect(report.mode.height, equals(720));
        expect(report.mode.fps, equals(30));
        expect(report.avgFrameMs, greaterThan(0.0));
        expect(report.maxFrameMs, greaterThanOrEqualTo(report.avgFrameMs));

        final frameA = bridge.buildSynthetic10BitLogFrame(
          width: 16,
          height: 16,
          frameIndex: 0,
        );
        final frameB = bridge.buildSynthetic10BitLogFrame(
          width: 16,
          height: 16,
          frameIndex: 1,
        );
        final gradedFrames = bridge.developLogClipFramesSync(
          logFrames10Bit: <Uint16List>[frameA, frameB],
          width: 16,
          height: 16,
          recipe: recipe,
          source: HardwareLogSource.appleLog,
          stockId: FilmStockId.tungsten800T,
        );
        expect(gradedFrames, hasLength(2));
        expect(gradedFrames[0], hasLength(16 * 16 * 3));
        expect(gradedFrames[1], hasLength(16 * 16 * 3));
        expect(gradedFrames[0], isNot(equals(gradedFrames[1])));
      },
    );

    testWidgets(
      'quick_video_record_button starts and stops video recording directly without switching captureMode',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final scope = await pumpStudioApp(tester);
        final controller = scope.read(filmicStudioControllerProvider.notifier);

        // Start in photo mode and verify quick_video_record_button is next to the shutter button.
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );
        final quickVideoBtn =
            find.byKey(const Key('quick_video_record_button'));
        expect(quickVideoBtn, findsOneWidget);

        // Tap quick_video_record_button to start video recording without switching modes.
        await tester.tap(quickVideoBtn);
        await tester.pump();
        expect(
          scope.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingActive>(),
        );
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );

        // Advance video duration and tap quick_video_record_button again to stop recording.
        controller.advanceRecordingElapsed(const Duration(seconds: 6));
        await tester.tap(quickVideoBtn);
        await tester.pump();

        final afterStopState = scope.read(filmicStudioControllerProvider);
        expect(afterStopState.recordingState, isA<RecordingSaved>());
        expect(afterStopState.captureMode, equals(CaptureMode.photo));
        expect(afterStopState.capturedRoll, isEmpty);
        expect(afterStopState.capturedVideoClips, hasLength(1));

        // Tap quick_video_record_button again to start a second video recording,
        // then tap the main white shutter button to capture a still photo while
        // video recording continues, and finally stop video via quick_video_record_button.
        await tester.tap(quickVideoBtn);
        await tester.pump();
        expect(
          scope.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingActive>(),
        );
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
        });
        await tester.pump();

        final duringVideoPhotoState =
            scope.read(filmicStudioControllerProvider);
        expect(duringVideoPhotoState.recordingState, isA<RecordingActive>());
        expect(duringVideoPhotoState.capturedRoll, hasLength(1));

        await tester.tap(quickVideoBtn);
        await tester.pump();

        final finalState = scope.read(filmicStudioControllerProvider);
        expect(finalState.recordingState, isA<RecordingSaved>());
        expect(finalState.captureMode, equals(CaptureMode.photo));
        expect(finalState.capturedRoll, hasLength(1));
        expect(finalState.capturedVideoClips, hasLength(2));
        expect(finalState.unifiedRollItems, hasLength(3));
      },
    );

    testWidgets(
      'Selected VideoRollItem in Darkroom opens in Film Lab via darkroom_open_in_film_lab_button and grades with normal Film Lab controls',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final scope = await pumpStudioApp(tester);
        final controller = scope.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(const Duration(seconds: 5));
          await controller.stopVideoCapture();
        });
        await tester.pump();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        final editBtn =
            find.byKey(const Key('darkroom_open_in_film_lab_button'));
        expect(editBtn, findsOneWidget);

        await tester.tap(editBtn);
        await tester.pump();

        final inLabState = scope.read(filmicStudioControllerProvider);
        expect(inLabState.activeWorkspace, equals(WorkspaceTab.filmLab));
        expect(inLabState.filmLabGradesSelectedPhoto, isTrue);
        expect(
          find.byKey(const Key('film_lab_photo_grading_canvas')),
          findsOneWidget,
        );

        controller.selectFilmStock(FilmStockId.vivid400);
        controller.setContrast(1.35);
        await tester.pump();

        // Done stays fully on screen on a phone even once edit-history
        // buttons appear in the header (it used to scroll off the edge).
        final doneButton = find.byKey(const Key('film_lab_photo_done_button'));
        final screen = Offset.zero & tester.view.physicalSize;
        expect(
          screen.intersect(tester.getRect(doneButton)),
          tester.getRect(doneButton),
        );
        await tester.tap(doneButton);
        await tester.pump();

        final afterDoneState = scope.read(filmicStudioControllerProvider);
        expect(afterDoneState.activeWorkspace, equals(WorkspaceTab.darkroom));
        expect(afterDoneState.filmLabGradesSelectedPhoto, isFalse);
        final gradedClip = afterDoneState.selectedVideoClip!;
        expect(gradedClip.stockId, equals(FilmStockId.vivid400));
        expect(gradedClip.recipeSnapshot.contrast, closeTo(1.35, 1e-4));
      },
    );

    testWidgets(
      'Hardware camera with 10-bit Log support prefers recording in high-res Log by default and grades after the fact via developVideoClip',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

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

        Map<Object?, Object?>? capturedStartVideoArgs;
        Map<Object?, Object?>? capturedDevelopArgs;
        final tempDir = Directory.systemTemp.createTempSync('filmic_vid_log_');
        addTearDown(() => tempDir.deleteSync(recursive: true));

        final androidCameraService = CrossPlatformCameraService(
          controllerOverride: PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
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
            capturedStartVideoArgs =
                Map<Object?, Object?>.from(call.arguments as Map);
            return true;
          }
          if (call.method == HardwareCameraMethod.stopVideoRecording.wire) {
            final logFile = File('${tempDir.path}/raw_log_1080p.mp4')
              ..writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: logFile.path,
              HardwareCameraKey.posterBmpBytes: Uint8List(0),
              HardwareCameraKey.width: 1920,
              HardwareCameraKey.height: 1080,
              HardwareCameraKey.fps: 30,
              HardwareCameraKey.durationMs: 4000,
              HardwareCameraKey.droppedFrames: 0,
              HardwareCameraKey.orientationDegrees: 0,
              HardwareCameraKey.is10BitLog: true,
              HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
            };
          }
          if (call.method == HardwareCameraMethod.developVideoClip.wire) {
            capturedDevelopArgs =
                Map<Object?, Object?>.from(call.arguments as Map);
            final outPath =
                capturedDevelopArgs![HardwareCameraArg.outputClipPath]
                    as String;
            File(outPath)
                .writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
            return <Object?, Object?>{
              HardwareCameraKey.videoFilePath: outPath,
              HardwareCameraKey.developedFrames: 120,
              HardwareCameraKey.developElapsedMs: 85,
            };
          }
          return true;
        });

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await controller
              .selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
        });
        await tester.pump();

        final connectedState = container.read(filmicStudioControllerProvider);
        expect(connectedState.canEnableLogRecording, isTrue);
        expect(connectedState.logRecordingEnabled, isTrue);
        expect(connectedState.logSourceLabel, equals('HLG10'));

        await tester.runAsync(() async {
          await controller.startVideoCapture();
          await controller.stopVideoCapture();
          await Future<void>.delayed(const Duration(milliseconds: 80));
        });
        await tester.pump();

        expect(capturedStartVideoArgs, isNotNull);
        expect(
          capturedStartVideoArgs![HardwareCameraArg.width],
          equals(1920),
        );
        expect(
          capturedStartVideoArgs![HardwareCameraArg.height],
          equals(1080),
        );
        expect(
          capturedStartVideoArgs![HardwareCameraArg.record10BitLog],
          isTrue,
        );
        expect(capturedDevelopArgs, isNotNull);
        expect(
          capturedDevelopArgs![HardwareCameraArg.logSource],
          equals(HardwareLogSource.hlg10.wire),
        );
        final savedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .first;
        expect(savedClip.width, equals(1920));
        expect(savedClip.height, equals(1080));
        expect(savedClip.is10BitLog, isTrue);
        expect(savedClip.developedVideoPath, isNotNull);
      },
    );
  });
}
