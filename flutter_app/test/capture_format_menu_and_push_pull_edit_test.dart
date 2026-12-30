import 'package:filmic/main.dart';
import 'package:filmic/src/features/viewfinder/capture_format_menu.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(430, 932);
const Size _narrowPhoneViewport = Size(360, 780);
const Duration _pumpStep = Duration(milliseconds: 60);
const Duration _morphSettleStep = Duration(milliseconds: 250);
const double _epsilon = 1e-4;

Future<ProviderContainer> _pumpBenchApp(
  WidgetTester tester, {
  Size viewport = _phoneViewport,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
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
  await tester.pump(_pumpStep);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Capture Format Menu, Drive Cycling, Push/Pull Edit & Settings Roll', () {
    test(
      'cycleDriveCaptureMode always loops back to JPEG + DNG without stranding',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .captureMode
              .effectiveBadge(
                supportsRawSensor: true,
                isCalibrationBench: true,
              ),
          equals('JPG+DNG'),
        );

        final visited = <CaptureMode>[];
        for (var i = 0; i < 5; i++) {
          controller.cycleDriveCaptureMode();
          visited.add(
            container.read(filmicStudioControllerProvider).captureMode,
          );
        }
        expect(
          visited,
          equals(<CaptureMode>[
            CaptureMode.singleFilmJpeg,
            CaptureMode.burstStack4x,
            CaptureMode.bracketHdr3x,
            CaptureMode.multiExposure2x,
            CaptureMode.singleRawDng,
          ]),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .captureMode
              .effectiveBadge(
                supportsRawSensor: true,
                isCalibrationBench: true,
              ),
          equals('JPG+DNG'),
        );
      },
    );

    test(
      'preferredSinglePhotoMode and live activePushPullStop survive cold restart with exact Normal reversal',
      () async {
        final locations = createTestStorageLocations();
        final container1 = createTestContainer(locations: locations);
        await selectCalibrationBench(container1);
        final controller1 = container1.read(
          filmicStudioControllerProvider.notifier,
        );

        final unpushedBase = container1
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        controller1
          ..setCaptureMode(CaptureMode.singleFilmJpeg)
          ..setCaptureMode(CaptureMode.multiExposure2x)
          ..selectPushPullStop(FilmPushPullStop.push1)
          ..flushPersistedStudioSettings();
        container1.dispose();

        final container2 = createTestContainer(locations: locations);
        final controller2 = container2.read(
          filmicStudioControllerProvider.notifier,
        );
        final restored = container2.read(filmicStudioControllerProvider);
        expect(restored.captureMode, equals(CaptureMode.multiExposure2x));
        expect(
          restored.preferredSinglePhotoMode,
          equals(CaptureMode.singleFilmJpeg),
        );
        expect(restored.activePushPullStop, equals(FilmPushPullStop.push1));
        expect(
          restored.activeRecipe.exposureCompensation,
          closeTo(
            unpushedBase.exposureCompensation +
                FilmPushPullStop.push1.exposureEvOffset,
            _epsilon,
          ),
        );

        controller2.returnToSinglePhotoMode();
        expect(
          container2.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.singleFilmJpeg),
        );

        controller2.selectPushPullStop(FilmPushPullStop.boxSpeed);
        final backToNormal = container2
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          backToNormal.exposureCompensation,
          closeTo(unpushedBase.exposureCompensation, _epsilon),
        );
        expect(backToNormal.contrast, closeTo(unpushedBase.contrast, _epsilon));
        expect(
          backToNormal.grainAmount,
          closeTo(unpushedBase.grainAmount, _epsilon),
        );
      },
    );

    test(
      'loading a saved .filmic recipe while Push +2 is active resets to Normal and Undo restores Push +2',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.saveActiveRecipeAsFilmicFile(customName: 'Clean Studio');
        final savedEntry = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .first;
        final cleanEv = savedEntry.recipe.exposureCompensation;

        controller.selectPushPullStop(FilmPushPullStop.push2);
        expect(
          container.read(filmicStudioControllerProvider).activePushPullStop,
          equals(FilmPushPullStop.push2),
        );

        controller.loadSavedFilmicRecipe(savedEntry);
        final afterLoad = container.read(filmicStudioControllerProvider);
        expect(afterLoad.activePushPullStop, equals(FilmPushPullStop.boxSpeed));
        expect(
          afterLoad.activeRecipe.exposureCompensation,
          closeTo(cleanEv, _epsilon),
        );

        expect(controller.undoEdit(), isTrue);
        final undone = container.read(filmicStudioControllerProvider);
        expect(undone.activePushPullStop, equals(FilmPushPullStop.push2));
        expect(
          undone.activeRecipe.exposureCompensation,
          closeTo(cleanEv + FilmPushPullStop.push2.exposureEvOffset, _epsilon),
        );
      },
    );

    testWidgets(
      'CaptureFormatMenuButton supports chevron/return icons, 10-Bit Log Video, and 360dp narrow viewport',
      (tester) async {
        final container = await _pumpBenchApp(
          tester,
          viewport: _narrowPhoneViewport,
        );
        expect(tester.takeException(), isNull);
        final badgeButton = find.byKey(const Key('capture_mode_toggle_button'));

        // Main TopTelemetryPlate stays minimal without JPG+DNG clutter until ••• opens.
        expect(find.text('JPG+DNG'), findsNothing);
        expect(badgeButton, findsNothing);

        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();

        // Camera Tools Format tile surfaces the active format badge (`JPG+DNG`).
        expect(badgeButton, findsOneWidget);
        expect(find.text('JPG+DNG'), findsOneWidget);
        expect(find.bySemanticsLabel('JPG+DNG'), findsOneWidget);
        expect(
          find.byKey(const Key('capture_format_badge_chevron')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('capture_format_badge_return_icon')),
          findsNothing,
        );

        await tester.longPress(badgeButton);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('capture_format_sheet')), findsOneWidget);
        expect(find.text('FORMAT'), findsOneWidget);
        expect(
          find.text(StringConstants.formatTileStackCaption),
          findsOneWidget,
        );
        expect(find.byKey(const Key('format_menu_log_video')), findsOneWidget);

        // Switch preferred format to JPEG Only (stays open so mode can be adjusted too).
        await tester.tap(find.byKey(const Key('format_menu_jpeg_only')));
        await tester.pump();
        await tester.pump(_pumpStep);
        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.singleFilmJpeg),
        );

        // Select Double Exposure; sheet closes back to shooting. Reopening ••• reveals the return affordance.
        await tester.tap(find.byKey(const Key('format_menu_mode_multi2x')));
        await tester.pump();
        await tester.pump(_pumpStep);
        expect(find.byKey(const Key('capture_format_sheet')), findsNothing);
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();
        expect(find.text('2× EXP'), findsOneWidget);
        expect(
          find.byKey(const Key('capture_format_badge_return_icon')),
          findsOneWidget,
        );

        // Single tap returns to preferred JPEG Only; then tap Format -> 10-Bit Log Video enters Log Cinema Video.
        await tester.ensureVisible(badgeButton);
        await tester.tap(badgeButton);
        await tester.pump(_pumpStep);
        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.singleFilmJpeg),
        );

        await tester.ensureVisible(badgeButton);
        await tester.tap(badgeButton);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('format_menu_log_video')));
        await tester.pump();
        await tester.pump(_pumpStep);
        final logVideoState = container.read(filmicStudioControllerProvider);
        expect(logVideoState.captureMode, equals(CaptureMode.video));
        expect(logVideoState.logRecordingEnabled, isTrue);
        expect(tester.takeException(), isNull);

        // In video mode, capture_mode_toggle_button omits return icon and opens CaptureFormatSheet directly.
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('capture_format_badge_return_icon')),
          findsNothing,
        );
        await tester.ensureVisible(badgeButton);
        await tester.tap(badgeButton);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('capture_format_sheet')), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'CaptureFormatSheet surfaces 48 MP Max Resolution quick toggle on high-res sensors',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        var maxResToggled = false;
        final baseState = container.read(filmicStudioControllerProvider);
        final highResState = baseState.copyWith(
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            deviceMake: 'Apple',
            deviceModel: 'iPhone 16 Pro',
            cfaPattern: 'RGGB',
            sensorWidth: 4000,
            sensorHeight: 3000,
            maxSensorWidth: 8000,
            maxSensorHeight: 6000,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode: RawResolutionMode.none,
          ),
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: CaptureFormatSheet(
                  studioState: highResState,
                  onSelectCaptureMode: (_) {},
                  onReturnToSinglePhoto: () {},
                  onToggleMaxResolution: () => maxResToggled = true,
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('format_menu_max_resolution')),
          findsOneWidget,
        );
        expect(find.textContaining('48 MP'), findsOneWidget);

        await tester.tap(find.byKey(const Key('format_menu_max_resolution')));
        await tester.pumpAndSettle();
        expect(maxResToggled, isTrue);
      },
    );

    testWidgets(
      'Push / Pull processing in Photo & Video Edit applies exact reversible offsets and persists per item',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        await tester.pump(_pumpStep);

        controller
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..openSelectedPhotoInFilmLab();
        await tester.pump(_pumpStep);

        final baselineRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;

        final pull1Chip = find.byKey(const Key('push_pull_chip_pull1'));
        await tester.ensureVisible(pull1Chip);
        await tester.pump(_pumpStep);
        await tester.tap(pull1Chip);
        await tester.pump(_pumpStep);
        await tester.tap(find.byKey(const Key('push_pull_chip_push2')));
        await tester.pump(_pumpStep);
        await tester.tap(find.byKey(const Key('push_pull_chip_boxSpeed')));
        await tester.pump(_pumpStep);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(baselineRecipe.exposureCompensation, _epsilon),
        );

        expect(controller.undoEdit(), isTrue);
        await tester.pump(_pumpStep);
        await tester.runAsync(() async {
          controller.finishPhotoEdit(keepChanges: true);
          await Future<void>.delayed(const Duration(milliseconds: 40));
        });
        await tester.pump(_pumpStep);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .first
              .pushPullStop,
          equals(FilmPushPullStop.push2),
        );

        // Record a video clip, select it in Darkroom, and verify Video Push/Pull parity.
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_pumpStep);
        await tester.runAsync(() async {
          await controller.startVideoCapture();
          await controller.stopVideoCapture();
        });
        await tester.pump(_pumpStep);
        final clipId = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .first
            .id;
        // Keep the photo in capturedRoll AND select the video clip in Darkroom:
        // Film Lab must open & grade the selected video clip (not the photo!).
        controller
          ..selectVideoClip(clipId)
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..openSelectedPhotoInFilmLab();
        await tester.pump(_pumpStep);

        expect(
          container.read(filmicStudioControllerProvider).selectedVideoClip?.id,
          equals(clipId),
        );
        expect(
          find.byKey(const Key('film_lab_editing_context_label')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPhotoDoneButton),
          findsOneWidget,
        );
        final clipBase = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        final videoPush1 = find.byKey(const Key('push_pull_chip_push1'));
        await tester.ensureVisible(videoPush1);
        await tester.pump(_pumpStep);
        await tester.tap(videoPush1);
        await tester.pump(_pumpStep);
        controller.finishPhotoEdit(keepChanges: true);
        await tester.pump(_pumpStep);

        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedVideoClips
              .first
              .pushPullStop,
          equals(FilmPushPullStop.push1),
        );

        controller.openSelectedPhotoInFilmLab();
        await tester.pump(_pumpStep);
        expect(
          container.read(filmicStudioControllerProvider).activePushPullStop,
          equals(FilmPushPullStop.push1),
        );
        await tester.tap(find.byKey(const Key('push_pull_chip_boxSpeed')));
        await tester.pump(_pumpStep);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(clipBase.exposureCompensation, _epsilon),
        );
      },
    );

    testWidgets(
      'Main ShutterReleaseAssembly morphs into stop square at fixed center while recording video and Settings Format is orthogonal',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.setCaptureMode(CaptureMode.video);
        await tester.pump(_pumpStep);

        final shutterFinder = find.byKey(const Key('shutter_release_button'));
        final indicatorFinder = find.byKey(
          const Key('video_red_shutter_indicator'),
        );
        final idleCenter = tester.getCenter(shutterFinder);
        expect(
          tester.getSize(indicatorFinder).width,
          closeTo(LayoutConstants.shutterButtonInnerDiameter, _epsilon),
        );

        // Start recording: center shutter stays anchored while inner disc morphs to stop square.
        await tester.tap(shutterFinder);
        await tester.pump();
        await tester.pump(_morphSettleStep);
        expect(tester.getCenter(shutterFinder), equals(idleCenter));
        expect(
          tester.getSize(indicatorFinder).width,
          closeTo(LayoutConstants.shutterVideoStopSquareSize, _epsilon),
        );

        // Stop recording: expands smoothly back to 58pt disc.
        await tester.tap(shutterFinder);
        await tester.pump();
        await tester.pump(_morphSettleStep);
        expect(tester.getCenter(shutterFinder), equals(idleCenter));
        expect(
          tester.getSize(indicatorFinder).width,
          closeTo(LayoutConstants.shutterButtonInnerDiameter, _epsilon),
        );

        // Camera Settings: changing Format while in Double Exp keeps Double Exp active.
        controller
          ..setCaptureMode(CaptureMode.multiExposure2x)
          ..selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_pumpStep);

        final jpegPill = find.byKey(
          Key('capture_format_${CaptureMode.singleFilmJpeg.name}'),
        );
        await tester.ensureVisible(jpegPill);
        await tester.pump(_pumpStep);
        await tester.tap(jpegPill);
        await tester.pump(_pumpStep);

        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.multiExposure2x),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .preferredSinglePhotoMode,
          equals(CaptureMode.singleFilmJpeg),
        );

        final singlePill = find.byKey(const Key('capture_mode_single'));
        await tester.tap(singlePill);
        await tester.pump(_pumpStep);
        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.singleFilmJpeg),
        );
      },
    );

    testWidgets(
      'Film Roll Mode can be loaded and unloaded (Off) from Camera Settings and hides primary Darkroom canister when Off',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        await tester.pump(_pumpStep);

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_pumpStep);
        expect(
          find.byKey(const Key('darkroom_toggle_roll_controls_button')),
          findsNothing,
        );

        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_pumpStep);
        final roll24Pill = find.byKey(const Key('settings_film_roll_24'));
        await tester.ensureVisible(roll24Pill);
        await tester.pump(_pumpStep);
        await tester.tap(roll24Pill);
        await tester.pump(_pumpStep);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmRollSession
              .isLoaded,
          isTrue,
        );

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_pumpStep);
        expect(
          find.byKey(const Key('darkroom_toggle_roll_controls_button')),
          findsOneWidget,
        );

        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_pumpStep);
        final rollOffPill = find.byKey(const Key('settings_film_roll_off'));
        await tester.ensureVisible(rollOffPill);
        await tester.pump(_pumpStep);
        await tester.tap(rollOffPill);
        await tester.pump(_pumpStep);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmRollSession
              .isLoaded,
          isFalse,
        );
      },
    );
  });
}
