import 'package:filmic_flutter/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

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
      'S7: switching to CaptureMode.video defaults shutter to 1/60 (180°), renders red shutter, shows ● REC 00:12 & dropped frames, and stops via HUD button',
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

        // Switch to CaptureMode.video via HUD toggle button.
        await tester.tap(find.byKey(const Key('capture_mode_toggle_button')));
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

        expect(
          find.byKey(const Key('video_rec_elapsed_badge')),
          findsOneWidget,
        );
        expect(find.text('● REC 00:12'), findsOneWidget);
        expect(
          find.byKey(const Key('video_rec_dropped_frames_badge')),
          findsOneWidget,
        );
        expect(find.text('DROP 2'), findsOneWidget);

        // Stop recording via the HUD stop button.
        await tester.tap(find.byKey(const Key('video_stop_recording_button')));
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

        // Open Darkroom and verify VideoClipPlayerCard renders poster, duration, resolution, fps, and inline playback.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_video_clip_card')),
          findsOneWidget,
        );
        expect(find.text('00:12'), findsOneWidget);
        expect(find.text('1920×1080'), findsOneWidget);
        expect(find.text('30fps'), findsOneWidget);
        expect(
          find.byKey(const Key('video_clip_poster_image')),
          findsOneWidget,
        );
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isFalse,
        );

        await tester.tap(
          find.byKey(const Key('video_clip_inline_play_button')),
        );
        await tester.pump();

        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isTrue,
        );
        expect(
          find.byKey(const Key('video_clip_playing_overlay')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'S7b: toggle_log_recording_button is hidden when canEnableLogRecording is false, appears when true, shows LOG badge & toggles one-tap FLAT view',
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
        await tester.pump();

        // Hidden on 8-bit ISP cameras where canEnableLogRecording == false.
        expect(
          find.byKey(const Key('toggle_log_recording_button')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('viewfinder_log_monitoring_badge')),
          findsNothing,
        );

        // Enable 10-bit Log capability.
        controller.setLogRecordingCapability(
          available: true,
          logSourceLabel: 'ACEScct',
        );
        await tester.pump();

        expect(
          find.byKey(const Key('toggle_log_recording_button')),
          findsOneWidget,
        );

        // Enable 10-bit Log recording and verify LOG monitoring badge & FLAT view button appear.
        await tester.tap(find.byKey(const Key('toggle_log_recording_button')));
        await tester.pump();

        final logState = scope.read(filmicStudioControllerProvider);
        expect(logState.logRecordingEnabled, isTrue);
        expect(logState.logFlatViewEnabled, isFalse);
        expect(
          find.byKey(const Key('viewfinder_log_monitoring_badge')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('toggle_log_flat_view_button')),
          findsOneWidget,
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
        controller.selectFilmStock(FilmStockId.cinestill800T);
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
        expect(developedClip.stockId, equals(FilmStockId.cinestill800T));
        expect(developedClip.videoFilePath, isNot(equals(originalLogPath)));

        // Verify original 10-bit Log clip and its file path are 100% untouched.
        expect(preservedLogClip.id, equals(originalLogClip.id));
        expect(preservedLogClip.is10BitLog, isTrue);
        expect(preservedLogClip.videoFilePath, equals(originalLogPath));
        expect(preservedLogClip.stockId, equals(FilmStockId.kodachrome64));
      },
    );
  });
}
