import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_recipe_shelves.dart';
import 'package:filmic/src/features/film_lab/video_timeline_scrubber.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/rust/capture/lens.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/io_camera/engine_frame_stream_pump.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(412.0, 915.0);
const Duration _pumpStep = Duration(milliseconds: 80);

void main() {
  group('v15 release polish: startup, presets, scrub, motion & speed', () {
    test(
      'effectiveLiveViewfinderFrame exposes zero-copy GPU texture immediately on stream start',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final base = container.read(filmicStudioControllerProvider);
        expect(base.liveFrame, isNull);
        expect(base.effectiveLiveViewfinderFrame, isNull);

        final connected = base.copyWith(
          liveCameraStatus: const LiveCameraStreaming(),
          livePreviewSurface: LivePreviewSurface.flutterTexture,
          previewTextureId: 7,
          hardwareCapabilities: HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            cameraId: '0',
            deviceMake: 'Test',
            deviceModel: 'Camera',
            cfaPattern:
                const HardwareCameraCapabilities.noHardware().cfaPattern,
            sensorWidth: 4000,
            sensorHeight: 3000,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode:
                const HardwareCameraCapabilities.noHardware().rawResolutionMode,
          ),
        );
        final bootstrap = connected.effectiveLiveViewfinderFrame;
        expect(bootstrap, isNotNull);
        // Upright aspect ratio swaps 4000x3000 -> 3:4 for 90-degree sensor orientation,
        // even when unfolded into a landscape viewport (`isLandscape: true`).
        expect(bootstrap!.width, lessThan(bootstrap.height));
        expect(bootstrap.gradedBmpBytes, isEmpty);
        final unfoldedRear = connected.copyWith(isLandscape: true);
        final unfoldedRearFrame = unfoldedRear.effectiveLiveViewfinderFrame!;
        expect(unfoldedRearFrame.width, lessThan(unfoldedRearFrame.height));

        // 0-degree inner unfolded selfie sensor stays landscape (3280x2464).
        final unfoldedFront = unfoldedRear.copyWith(
          hardwareCapabilities: HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            cameraId: '6',
            deviceMake: 'Test',
            deviceModel: 'Camera',
            cfaPattern:
                const HardwareCameraCapabilities.noHardware().cfaPattern,
            sensorWidth: 3280,
            sensorHeight: 2464,
            lensFacing: CameraLensFacing.front,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode:
                const HardwareCameraCapabilities.noHardware().rawResolutionMode,
          ),
        );
        final unfoldedFrontFrame = unfoldedFront.effectiveLiveViewfinderFrame!;
        expect(
          unfoldedFrontFrame.width,
          greaterThan(unfoldedFrontFrame.height),
        );

        // Falls back to null when holding original compare so split/original uses full frames.
        final comparing = connected.copyWith(holdingOriginalCompare: true);
        expect(comparing.effectiveLiveViewfinderFrame, isNull);
      },
    );

    testWidgets(
      'Save Preset places color swatches above name and saves optional description in single-row Stocks',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.reset);

        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..selectWorkspace(WorkspaceTab.filmLab)
              ..selectFilmLabSection(FilmLabSection.filmStocks);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump(_pumpStep);

        // Single unified row: stocksPresetActionBar lives directly inside FilmLabHeaderBar.
        final actionBar = find.byKey(FilmicFilmLabKeys.stocksPresetActionBar);
        expect(actionBar, findsOneWidget);
        expect(
          find.ancestor(of: actionBar, matching: find.byType(FilmLabHeaderBar)),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();

        final saveShelf = find.byType(FilmRecipeSaveShelf);
        expect(saveShelf, findsOneWidget);
        final swatchFinder = find.byKey(
          FilmicFilmLabKeys.savedPresetColorSwatch(
            FilmicPresetAccentSwatch.teal.hex,
          ),
        );
        final nameFinder = find.byKey(FilmicFilmLabKeys.recipeNameInput);
        final descFinder = find.byKey(FilmicFilmLabKeys.recipeDescriptionInput);
        expect(swatchFinder, findsOneWidget);
        expect(nameFinder, findsOneWidget);
        expect(descFinder, findsOneWidget);

        // Colors sit strictly above Preset name, and Description sits below Preset name.
        expect(
          tester.getTopLeft(swatchFinder).dy,
          lessThan(tester.getTopLeft(nameFinder).dy),
        );
        expect(
          tester.getTopLeft(descFinder).dy,
          greaterThan(tester.getTopLeft(nameFinder).dy),
        );

        await tester.tap(swatchFinder);
        await tester.pump(_pumpStep);
        await tester.enterText(nameFinder, 'Zurich Dawn');
        await tester.enterText(
          descFinder,
          'Crisp teal shadows for morning fog.',
        );
        await tester.tap(find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton));
        await tester.pumpAndSettle();

        final state = container.read(filmicStudioControllerProvider);
        final saved = state.savedFilmicRecipes
            .where((e) => e.recipe.name == 'Zurich Dawn')
            .firstOrNull;
        expect(saved, isNotNull);
        expect(
          saved!.accentColorHex,
          equals(FilmicPresetAccentSwatch.teal.hex),
        );
        expect(
          saved.recipe.description,
          equals('Crisp teal shadows for morning fog.'),
        );
        expect(
          find.text('Crisp teal shadows for morning fog.'),
          findsOneWidget,
        );
        controller.deleteSavedFilmicRecipe(saved.filePath);
      },
    );

    test(
      'keyframed crop/pan smoothstep interpolation, playback speed, and JSON persistence round-trip',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final baseState = container.read(filmicStudioControllerProvider);
        final bwPreset = baseState.filmStockCatalog.firstWhere(
          (p) => p.id == FilmStockId.ironAndSilver,
        );
        final warmPreset = baseState.filmStockCatalog.firstWhere(
          (p) => p.id == FilmStockId.golden200,
        );
        final keyframes = <VideoGradeKeyframe>[
          VideoGradeKeyframe(
            timeFraction: 0.0,
            stockId: FilmStockId.ironAndSilver,
            recipe: bwPreset.recipe,
            cropZoom: 1.0,
            panX: -0.6,
            panY: 0.0,
          ),
          VideoGradeKeyframe(
            timeFraction: 1.0,
            stockId: FilmStockId.golden200,
            recipe: warmPreset.recipe,
            cropZoom: 1.6,
            panX: 0.6,
            panY: -0.4,
          ),
        ];

        final startEval = evaluateVideoGradeTimeline(keyframes, 0.0)!;
        final midEval = evaluateVideoGradeTimeline(keyframes, 0.5)!;
        final endEval = evaluateVideoGradeTimeline(keyframes, 1.0)!;
        expect(startEval.reframe.cropZoom, closeTo(1.0, 1e-3));
        expect(midEval.reframe.cropZoom, closeTo(1.3, 1e-2));
        expect(midEval.reframe.panX, closeTo(0.0, 1e-2));
        expect(endEval.reframe.cropZoom, closeTo(1.6, 1e-3));
        expect(endEval.reframe.panX, closeTo(0.6, 1e-3));
        expect(endEval.reframe.panY, closeTo(-0.4, 1e-3));

        final clip = VideoRollItem(
          id: 'vid-motion-1',
          capturedAt: DateTime.utc(2026, 12, 1),
          videoFilePath: '/tmp/vid_motion_1.mp4',
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: Uint8List(0),
          width: 1080,
          height: 1920,
          fps: 30,
          duration: const Duration(milliseconds: 4000),
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: 'HLG10',
          stockId: FilmStockId.golden200,
          recipeSnapshot: warmPreset.recipe,
          gradeKeyframes: keyframes,
          trimStartMs: 500,
          trimEndMs: 2500,
          playbackSpeed: 0.5,
          cropZoom: 1.4,
          panX: 0.25,
          panY: -0.15,
        );
        // Trimmed span is 2000ms; at 0.5x slow-motion output duration is 4000ms.
        expect(clip.effectiveTrimmedDuration.inMilliseconds, equals(2000));
        expect(clip.effectiveOutputDuration.inMilliseconds, equals(4000));
        expect(clip.durationLabel, equals('00:04'));
        expect(clip.singleFrameStepMs, equals(33));

        final bridge = container.read(filmicBridgeServiceProvider);
        final persisted = clip.toJson(
          posterKey: 'poster-1',
          encodeRecipe: bridge.toJson,
        );
        final restored = VideoRollItem.fromJson(
          persisted,
          posterBmpBytes: Uint8List(0),
          decodeRecipe: bridge.fromJson,
        );
        expect(restored, isNotNull);
        expect(restored!.playbackSpeed, closeTo(0.5, 1e-3));
        expect(restored.cropZoom, closeTo(1.4, 1e-3));
        expect(restored.panX, closeTo(0.25, 1e-3));
        expect(restored.panY, closeTo(-0.15, 1e-3));
        expect(restored.gradeKeyframes.last.cropZoom, closeTo(1.6, 1e-3));

        final wireJson = encodeVideoDevelopRecipeJson(
          baseRecipeJson: bridge.toJson(warmPreset.recipe),
          keyframes: restored.gradeKeyframes,
          totalFrames: 60,
          encodeRecipe: bridge.toJson,
          trimStartMs: restored.trimStartMs,
          trimEndMs: restored.trimEndMs,
          sourceDurationMs: restored.duration.inMilliseconds,
          playbackSpeed: restored.playbackSpeed,
          staticReframe: restored.reframe,
        );
        expect(wireJson, contains('"video_playback_speed":0.5'));
        expect(wireJson, contains('"crop_zoom":1.6'));
        expect(wireJson, contains('"video_crop_zoom":1.4'));

        // Save as Copy (saveVideoEditAsNewRender) forwards trim, speed, crop/pan,
        // and keyframes to the new stacked version while leaving v1 untouched.
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
          ..openSelectedPhotoInFilmLab()
          ..setVideoPlaybackSpeed(1.5)
          ..setVideoReframe(cropZoom: 1.75, panX: -0.3, panY: 0.2);
        final copy = await ctrl.saveVideoEditAsNewRender();
        expect(copy, isNotNull);
        expect(copy!.playbackSpeed, closeTo(1.5, 1e-3));
        expect(copy.cropZoom, closeTo(1.75, 1e-3));
        expect(copy.panX, closeTo(-0.3, 1e-3));
        expect(copy.panY, closeTo(0.2, 1e-3));
        expect(copy.trimStartMs, equals(500));
        expect(copy.trimEndMs, equals(2500));
        expect(copy.gradeKeyframes.length, equals(2));
        final originalAfter = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .firstWhere((c) => c.id == clip.id);
        expect(originalAfter.playbackSpeed, closeTo(0.5, 1e-3));
        expect(originalAfter.cropZoom, closeTo(1.4, 1e-3));
      },
    );

    testWidgets(
      'VideoTimelineScrubberBar shows M:SS.ff timecode, steps single frames, and toggles motion/speed strip',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final recipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        var steppedDelta = 0;
        double? selectedSpeed;
        double? updatedZoom;
        final clip = VideoRollItem(
          id: 'vid-scrub-1',
          capturedAt: DateTime.utc(2026, 12, 1),
          videoFilePath: '/tmp/vid_scrub_1.mp4',
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: Uint8List(0),
          width: 1080,
          height: 1920,
          fps: 30,
          duration: const Duration(milliseconds: 3000),
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: 'HLG10',
          stockId: FilmStockId.standard,
          recipeSnapshot: recipe,
          selectedPreviewTimeMs: 1500,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: VideoTimelineScrubberBar(
                clip: clip,
                onSelectFrame: (_) {},
                onSeekTimeMs: (_) {},
                onStepFrame: (d) => steppedDelta = d,
                onSelectSpeed: (s) => selectedSpeed = s,
                onUpdateReframe: ({cropZoom, panX, panY}) =>
                    updatedZoom = cropZoom,
                onToggleKeyframe: () {},
              ),
            ),
          ),
        );

        // 1500ms at 30fps = 0:01.15.
        expect(
          tester
              .widget<Text>(
                find.byKey(FilmicFilmLabKeys.videoFrameScrubberReadout),
              )
              .data,
          equals('0:01.15'),
        );
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubberNextButton),
        );
        expect(steppedDelta, equals(1));

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.videoMotionSpeedStrip),
          findsOneWidget,
        );
        expect(
          find.text(FilmicFilmLabStrings.videoSpeedRowLabel),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoSpeedPresetButton('half')),
        );
        expect(selectedSpeed, equals(0.5));

        // Switch the single-row strip to Crop mode without stacking extra rows.
        final speedHeight = tester
            .getSize(find.byKey(FilmicFilmLabKeys.videoMotionSpeedStrip))
            .height;
        await tester.tap(find.text(FilmicFilmLabStrings.videoZoomRowLabel));
        await tester.pumpAndSettle();
        final cropHeight = tester
            .getSize(find.byKey(FilmicFilmLabKeys.videoMotionSpeedStrip))
            .height;
        expect(cropHeight, closeTo(speedHeight, 0.5));
        expect(
          cropHeight,
          lessThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        final dial = tester.widget<TactileDialRow>(
          find.ancestor(
            of: find.byKey(FilmicFilmLabKeys.videoCropZoomSlider),
            matching: find.byType(TactileDialRow),
          ),
        );
        dial.onChanged(1.35);
        expect(updatedZoom, closeTo(1.35, 1e-3));
      },
    );

    testWidgets(
      'FloatingFocalLengthSelector counter-rotates entire label & indicator column on orientation change',
      (tester) async {
        const stop24 = LensRoute(
          physicalCameraId: '0',
          equivalentFocalMm: 24.0,
          cropFactor: 1.0,
          effectiveMegapixels: 12.0,
        );
        const stop48 = LensRoute(
          physicalCameraId: '0',
          equivalentFocalMm: 24.0,
          cropFactor: 2.0,
          effectiveMegapixels: 12.0,
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: FloatingFocalLengthSelector(
                stops: const <LensRoute>[stop24, stop48],
                activeStop: stop24,
                apertureForStop: (_) => 1.7,
                counterRotationTurns: 0.25,
                axis: Axis.vertical,
                onSelectStop: (_) {},
              ),
            ),
          ),
        );
        final rot24Finder = find.byKey(
          FilmicViewfinderKeys.lensPillRotation('24'),
        );
        final rot48Finder = find.byKey(
          FilmicViewfinderKeys.lensPillRotation('48'),
        );
        expect(
          tester.widget<AnimatedRotation>(rot24Finder).turns,
          equals(0.25),
        );
        expect(
          tester.widget<AnimatedRotation>(rot48Finder).turns,
          equals(0.25),
        );
        // Both text label and optical indicator bar live inside AnimatedRotation.
        expect(
          find.descendant(of: rot24Finder, matching: find.text('24mm')),
          findsOneWidget,
        );
        expect(
          find.descendant(of: rot48Finder, matching: find.text('48')),
          findsOneWidget,
        );
      },
    );

    test(
      'FlutterTexture idles secondary polling at 1 Hz until scopes, histogram, MF, or AF tracking activate',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final resting = container.read(filmicStudioControllerProvider);
        expect(
          FilmicStudioControllerLivePipelineX.needsLiveScopeOrAfPolling(
            resting,
          ),
          isFalse,
        );
        expect(
          EngineFrameStreamPump.textureIdlePollInterval,
          greaterThanOrEqualTo(const Duration(milliseconds: 1000)),
        );
        expect(
          FilmicStudioControllerLivePipelineX.needsLiveScopeOrAfPolling(
            resting.copyWith(showLiveScopes: true),
          ),
          isTrue,
        );
        expect(
          FilmicStudioControllerLivePipelineX.needsLiveScopeOrAfPolling(
            resting.copyWith(showRangefinderHistogram: true),
          ),
          isTrue,
        );
        expect(
          FilmicStudioControllerLivePipelineX.needsLiveScopeOrAfPolling(
            resting.copyWith(isAutoFocus: false),
          ),
          isTrue,
        );
        EngineFrameStreamPump.setPreferScopeRatePolling(true);
        expect(EngineFrameStreamPump.preferScopeRatePolling, isTrue);
        EngineFrameStreamPump.setPreferScopeRatePolling(false);
        expect(EngineFrameStreamPump.preferScopeRatePolling, isFalse);
      },
    );

    testWidgets(
      'tablet Film Lab docks with shutter placement, renders trailing directional close arrow, and dismisses via horizontal swipe',
      (tester) async {
        tester.view.physicalSize = const Size(960, 700);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.selectWorkspace(WorkspaceTab.filmLab);
        ctrl.setTabletShutterPlacement(TabletShutterPlacement.rightSide);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final backFinder = find.byKey(FilmicWidgetKeys.workspaceNavViewfinder);
        final panelFinder = find.descendant(
          of: find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        final rightPanelRect = tester.getRect(panelFinder);
        final rightBackRect = tester.getRect(backFinder);
        expect(rightPanelRect.right, closeTo(960.0, 1.0));
        expect(
          rightBackRect.center.dx,
          greaterThan(rightPanelRect.center.dx),
          reason:
              'Right-docked Film Lab chevron sits on the trailing right edge',
        );
        final rightRotated = tester.widget<RotatedBox>(
          find.descendant(of: backFinder, matching: find.byType(RotatedBox)),
        );
        expect(rightRotated.quarterTurns, equals(2));

        // Swipe right on the inner vertical grabber dismisses back to Viewfinder.
        final handleFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        await tester.fling(handleFinder, const Offset(180, 0), 900);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );

        // Re-open with left-side shutter placement: panel docks on the left,
        // close chevron `<` sits on the trailing right seam, and swipe-left closes.
        ctrl.setTabletShutterPlacement(TabletShutterPlacement.leftSide);
        ctrl.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();

        final leftPanelRect = tester.getRect(panelFinder);
        final leftBackRect = tester.getRect(backFinder);
        expect(leftPanelRect.left, closeTo(0.0, 1.0));
        expect(
          leftBackRect.center.dx,
          greaterThan(leftPanelRect.center.dx),
          reason:
              'Left-docked Film Lab `<` chevron sits on the right seam facing center',
        );
        final leftRotated = tester.widget<RotatedBox>(
          find.descendant(of: backFinder, matching: find.byType(RotatedBox)),
        );
        expect(leftRotated.quarterTurns, equals(0));

        await tester.fling(handleFinder, const Offset(-180, 0), 900);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );
      },
    );

    test(
      'hasUnsavedEditSessionChanges detects video trim, speed, reframe, and keyframe edits',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        await ctrl.startVideoCapture();
        ctrl.advanceRecordingElapsed(const Duration(seconds: 4));
        await ctrl.stopVideoCapture();
        final clip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .first;
        ctrl.selectVideoClip(clip.id);
        ctrl.openSelectedPhotoInFilmLab();
        expect(ctrl.hasUnsavedEditSessionChanges, isFalse);

        ctrl.setVideoPlaybackSpeed(1.5);
        expect(ctrl.hasUnsavedEditSessionChanges, isTrue);
        ctrl.setVideoPlaybackSpeed(1.0);
        expect(ctrl.hasUnsavedEditSessionChanges, isFalse);

        ctrl.setVideoTrimStartMs(500);
        expect(ctrl.hasUnsavedEditSessionChanges, isTrue);
        ctrl.setVideoTrimStartMs(null);
        expect(ctrl.hasUnsavedEditSessionChanges, isFalse);

        ctrl.setVideoReframe(cropZoom: 1.25, panX: 0.1);
        expect(ctrl.hasUnsavedEditSessionChanges, isTrue);
        ctrl.setVideoReframe(cropZoom: 1.0, panX: 0.0, panY: 0.0);
        expect(ctrl.hasUnsavedEditSessionChanges, isFalse);

        ctrl.toggleVideoGradeKeyframeAtCurrentFrame();
        expect(ctrl.hasUnsavedEditSessionChanges, isTrue);
      },
    );

    testWidgets(
      'tapping near a keyframe diamond snaps directly and foldable tabletop/book layouts dock video timeline',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final baseRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        final poster = Uint8List.fromList(List<int>.filled(64, 2));
        final clip = VideoRollItem(
          id: 'VID-SNAP-1',
          capturedAt: DateTime.utc(2026, 12, 1),
          videoFilePath: '/tmp/vid_snap_1.mp4',
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: poster,
          recordedFrameBmps: <Uint8List>[poster, poster, poster, poster],
          width: 640,
          height: 360,
          fps: 30,
          duration: const Duration(seconds: 4),
          droppedFrames: 0,
          is10BitLog: false,
          logSource: HardwareLogSource.none,
          logSourceLabel: '',
          stockId: FilmStockId.chrome64,
          recipeSnapshot: baseRecipe,
          gradeKeyframes: <VideoGradeKeyframe>[
            VideoGradeKeyframe(
              timeFraction: 0.50,
              stockId: FilmStockId.golden200,
              recipe: baseRecipe,
            ),
          ],
        );

        int? lastSeekMs;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 400.0,
                child: VideoTimelineScrubberBar(
                  clip: clip,
                  onSelectFrame: (_) {},
                  onSeekTimeMs: (ms) => lastSeekMs = ms,
                  onToggleKeyframe: () {},
                  isKeyframeAtCurrentFrame: false,
                ),
              ),
            ),
          ),
        );
        final ruler = find.byKey(FilmicFilmLabKeys.videoTimelineScrubRuler);
        final rulerRect = tester.getRect(ruler);
        // Tap 8dp off exact 0.50 center — within 12dp diamond snap radius.
        await tester.tapAt(
          Offset(
            rulerRect.left + rulerRect.width * 0.50 + 8.0,
            rulerRect.center.dy,
          ),
        );
        await tester.pump();
        expect(lastSeekMs, equals(2000));

        // Foldable tabletop & book postures must both mount the docked timeline.
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        await ctrl.startVideoCapture();
        ctrl.advanceRecordingElapsed(const Duration(seconds: 4));
        await ctrl.stopVideoCapture();
        final recordedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .first;
        ctrl.selectVideoClip(recordedClip.id);
        ctrl.openSelectedPhotoInFilmLab();
        for (final (size, feature) in <(Size, ui.DisplayFeature)>[
          (
            const Size(800, 700),
            const ui.DisplayFeature(
              bounds: Rect.fromLTWH(0, 348, 800, 4),
              type: ui.DisplayFeatureType.hinge,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ),
          (
            const Size(900, 700),
            const ui.DisplayFeature(
              bounds: Rect.fromLTWH(448, 0, 4, 700),
              type: ui.DisplayFeatureType.hinge,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ),
        ]) {
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: MediaQuery(
                  data: MediaQueryData(
                    size: size,
                    displayFeatures: <ui.DisplayFeature>[feature],
                  ),
                  child: const Scaffold(body: FilmLabWorkspace()),
                ),
              ),
            ),
          );
          await tester.pump(_pumpStep);
          expect(
            find.byKey(FilmicFilmLabKeys.videoFrameScrubber),
            findsOneWidget,
            reason: 'Video timeline must render on foldable $size ($feature)',
          );
        }
      },
    );
  });
}
