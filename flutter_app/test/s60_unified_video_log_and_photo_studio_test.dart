import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/features/darkroom/darkroom_film_sim_quick_editor.dart';
import 'package:filmic/src/features/darkroom/darkroom_overview_info_sheet.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart'
    show DarkroomWorkspace;
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/video_recording_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(390.0, 844.0);
const Duration _pumpStep = Duration(milliseconds: 50);

const int _posterWidth = 32;
const int _posterHeight = 18;
const int _fps30 = 30;
const int _fps24 = 24;
const int _clipDurationSec = 4;

const int _frame0Red = 118;
const int _frame0Green = 124;
const int _frame0Blue = 132;

const int _frame1Red = 212;
const int _frame1Green = 186;
const int _frame1Blue = 142;

const int _frame2Red = 92;
const int _frame2Green = 148;
const int _frame2Blue = 88;

const int _testYear = 2026;
const int _testMonth = 11;
const int _testDay = 20;
const int _testHour = 18;
const int _testMinute = 30;
const int _testUtcOffsetMins = 480;

const double _testGpsLat = 35.6762;
const double _testGpsLon = 139.6503;
const double _testGpsAlt = 44.0;
const double _gpsTolerance = 1e-4;

const double _motionGrainAmount = 0.55;
const double _cameraCustomContrast = 1.28;
const String _testClipCaption = 'Shibuya neon rain take 2';
const String _hlgClipId = 'VID-LOG-HLG';
const String _appleClipId = 'VID-LOG-APL';

void _configureViewport(WidgetTester tester, [Size size = _phoneViewport]) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Widget _wrapWithScope(ProviderContainer container, Widget child) {
  return UncontrolledProviderScope(
    container: container,
    child: MaterialApp(
      theme: FilmicTheme.buildDarkTheme(),
      home: Scaffold(body: child),
    ),
  );
}

VideoRollItem _buildMultiFrameLogClip({
  required FilmicBridgeService bridge,
  required String id,
  required HardwareLogSource logSource,
  required String logSourceLabel,
  required int fps,
  FilmStockId stockId = FilmStockId.nostalgicSun,
  FilmPushPullStop pushPullStop = FilmPushPullStop.boxSpeed,
  String? caption,
  GpsCoordinates? gps,
}) {
  final frame0 = encodeSolidPosterBmp(
    width: _posterWidth,
    height: _posterHeight,
    r: _frame0Red,
    g: _frame0Green,
    b: _frame0Blue,
  );
  final frame1 = encodeSolidPosterBmp(
    width: _posterWidth,
    height: _posterHeight,
    r: _frame1Red,
    g: _frame1Green,
    b: _frame1Blue,
  );
  final frame2 = encodeSolidPosterBmp(
    width: _posterWidth,
    height: _posterHeight,
    r: _frame2Red,
    g: _frame2Green,
    b: _frame2Blue,
  );
  final preset = bridge.presetForStock(stockId);
  final recipe = bridge.sanitize(pushPullStop.applyToBaseRecipe(preset.recipe));
  return VideoRollItem(
    id: id,
    capturedAt: DateTime.utc(
      _testYear,
      _testMonth,
      _testDay,
      _testHour,
      _testMinute,
    ),
    videoFilePath: '$id.mp4',
    fileStatus: VideoClipFileStatus.placeholder,
    posterBmpBytes: frame0,
    recordedFrameBmps: <Uint8List>[frame0, frame1, frame2],
    width: _posterWidth,
    height: _posterHeight,
    fps: fps,
    duration: const Duration(seconds: _clipDurationSec),
    droppedFrames: 0,
    is10BitLog: true,
    logSource: logSource,
    logSourceLabel: logSourceLabel,
    stockId: stockId,
    recipeSnapshot: recipe,
    pushPullStop: pushPullStop,
    userCaption: caption,
    utcOffsetMinutes: _testUtcOffsetMins,
    gps: gps,
  );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S60.2c — Unified 10-Bit Log Video & RAW Photo Studio', () {
    testWidgets(
      'a) FilmLabWorkspace grades 10-bit Log multi-frame video with Sensor 180° shutter, '
      'Motion Grain stepping, Video Frame Scrubber, Display-Neutral A/B Split, and commit',
      (tester) async {
        _configureViewport(tester);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        const bridge = FilmicBridgeService();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final hlgClip = _buildMultiFrameLogClip(
          bridge: bridge,
          id: _hlgClipId,
          logSource: HardwareLogSource.hlg10,
          logSourceLabel: 'HLG10',
          fps: _fps30,
          stockId: FilmStockId.vivid400,
        );
        final appleClip = _buildMultiFrameLogClip(
          bridge: bridge,
          id: _appleClipId,
          logSource: HardwareLogSource.appleLog,
          logSourceLabel: 'Apple Log',
          fps: _fps24,
          stockId: FilmStockId.chrome64,
        );
        expect(
          RawSensorPanel.formatVideoTransferAndShutterReadout(appleClip),
          equals('APPLE LOG · 1/48s (180°)'),
        );

        controller
          ..seedVideoRollItemsForTest(<VideoRollItem>[
            hlgClip,
            appleClip,
          ], selectedClipId: _hlgClipId)
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);

        await tester.pumpWidget(
          _wrapWithScope(container, const FilmLabWorkspace()),
        );
        await tester.pump(_pumpStep);

        // Sensor tab hides Bayer CFA sliders & still-only Profile on 10-bit Log video,
        // keeps shared Color Pipeline (collapsed by default) & Detail dials, and shows 180° + Motion Grain!
        expect(find.text('Black Level'), findsNothing);
        expect(find.text('Hot Pixel'), findsNothing);
        expect(find.text('Green Bal'), findsNothing);
        expect(find.text('Profile'), findsNothing);
        expect(
          find.byKey(S92UiPolishKeys.sensorCalibrationDisclosure),
          findsNothing,
        );
        final pipelineDisclosure = find.byKey(
          S92UiPolishKeys.sensorColorPipelineDisclosure,
        );
        await tester.ensureVisible(pipelineDisclosure);
        await tester.tap(pipelineDisclosure);
        await tester.pump(_pumpStep);
        expect(find.text(StringConstants.rawTonemapLabel), findsOneWidget);
        expect(find.text(StringConstants.rawGamutLabel), findsOneWidget);
        expect(
          find.byKey(FilmicFilmLabKeys.videoLogAndMotionHeader),
          findsOneWidget,
        );
        final shutterReadout = tester.widget<Text>(
          find.byKey(FilmicFilmLabKeys.videoLogShutterReadout),
        );
        expect(shutterReadout.data, equals('10-BIT HLG10 · 1/60s (180°)'));

        // Enable visible grain, then step Motion Grain via UI button -> advances recipe.time & poster!
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(grainAmount: _motionGrainAmount),
        );
        await tester.pump(_pumpStep);
        final timeBeforeGrainStep = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .time;
        final posterBeforeGrainStep = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!
            .posterBmpBytes;

        final motionGrainBtn = find.byKey(
          FilmicFilmLabKeys.videoStepMotionGrainButton,
        );
        await tester.ensureVisible(motionGrainBtn);
        await tester.tap(motionGrainBtn);
        await tester.pump(_pumpStep);

        final afterGrainState = container.read(filmicStudioControllerProvider);
        expect(
          afterGrainState.activeRecipe.time,
          isNot(equals(timeBeforeGrainStep)),
        );
        expect(
          afterGrainState.selectedVideoClip!.posterBmpBytes,
          isNot(equals(posterBeforeGrainStep)),
        );

        // Video Frame Scrubber is thumb-docked inside the sheet and steps from frame 0 ('F 1/3') to frame 1 ('F 2/3')!
        expect(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubber),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.videoTimelineScrubRuler),
          findsOneWidget,
        );
        expect(
          tester
              .widget<Text>(
                find.byKey(FilmicFilmLabKeys.videoFrameScrubberReadout),
              )
              .data,
          equals('F 1/3'),
        );
        final clipFrame0 = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(clipFrame0.scopes, isNotNull);

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubberNextButton),
        );
        await tester.pump(_pumpStep);

        expect(
          tester
              .widget<Text>(
                find.byKey(FilmicFilmLabKeys.videoFrameScrubberReadout),
              )
              .data,
          equals('F 2/3'),
        );
        final clipFrame1 = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(clipFrame1.selectedPreviewFrameIndex, equals(1));
        expect(
          clipFrame1.posterBmpBytes,
          isNot(equals(clipFrame0.posterBmpBytes)),
        );
        expect(clipFrame1.scopes, isNotNull);
        expect(
          clipFrame1.scopes!.meanLumaIre,
          greaterThan(clipFrame0.scopes!.meanLumaIre),
          reason: 'Frame 1 is brighter than frame 0 in both poster and scopes',
        );

        // A/B Split Compare computes & renders the Display-Neutral Log baseline
        // on demand when enabled (neither flat raw Log source nor Vivid 400 grade)!
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabToggleSplitButton),
        );
        await tester.pump(_pumpStep);
        final splitClipFrame1 = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        final canvas = tester.widget<ViewfinderCanvas>(
          find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
        );
        expect(canvas.splitCompareEnabled, isTrue);
        expect(canvas.ungradedBmpBytes, isNotEmpty);
        expect(
          canvas.ungradedBmpBytes,
          equals(splitClipFrame1.ungradedPosterBmpBytes),
        );
        expect(
          canvas.ungradedBmpBytes,
          isNot(equals(hlgClip.recordedFrameBmps[1])),
          reason:
              'A/B baseline must be display-neutral developed Log, not flat raw Log',
        );
        expect(
          canvas.ungradedBmpBytes,
          isNot(equals(splitClipFrame1.posterBmpBytes)),
          reason:
              'Display-neutral Standard baseline differs from Vivid 400 + grain grade',
        );

        // Switch stock to Cinestill 800T and commit via finishPhotoEdit(keepChanges: true).
        controller
          ..selectFilmStock(FilmStockId.tungsten800T)
          ..finishPhotoEdit(keepChanges: true);
        await tester.pump(_pumpStep);

        final committedState = container.read(filmicStudioControllerProvider);
        expect(committedState.filmLabGradesSelectedPhoto, isFalse);
        expect(committedState.activeWorkspace, equals(WorkspaceTab.darkroom));
        final committedClip = committedState.selectedVideoClip!;
        expect(committedClip.stockId, equals(FilmStockId.tungsten800T));
        expect(committedClip.selectedPreviewFrameIndex, equals(1));
        expect(committedClip.hasUnsavedEdits, isTrue);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'b) DarkroomOverviewInfoSheet hydrates & renders 4-mode ScopesHudPanel on VideoRollItem '
      'and DarkroomFilmSimQuickEditor quick-stock switching updates Log poster & scopes with QuickUndo',
      (tester) async {
        _configureViewport(tester);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        const bridge = FilmicBridgeService();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final logClip = _buildMultiFrameLogClip(
          bridge: bridge,
          id: _hlgClipId,
          logSource: HardwareLogSource.hlg10,
          logSourceLabel: 'HLG10',
          fps: _fps30,
          stockId: FilmStockId.nostalgicSun,
        );
        expect(logClip.scopes, isNull);
        controller
          ..seedVideoRollItemsForTest(<VideoRollItem>[logClip])
          ..selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          _wrapWithScope(container, const DarkroomWorkspace()),
        );
        await tester.pump(_pumpStep);

        // Open (i) Overview Info sheet on the selected VideoRollItem.
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
        );
        await tester.pumpAndSettle();

        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byType(ScopesHudPanel), findsOneWidget);
        final hydratedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(hydratedClip.scopes, isNotNull);
        expect(
          FilmicStudioController.hasHydratedScopes(hydratedClip.scopes!),
          isTrue,
        );

        // Cycle through all 4 distinct compact scope pills (Histogram, Waveform, Parade, Vectorscope) on video!
        for (final mode in ScopesHudPanel.compactDetailModes) {
          final pill = find.byKey(
            FilmicViewfinderKeys.scopeModePill(mode.name),
          );
          await tester.ensureVisible(pill);
          await tester.tap(pill);
          await tester.pump(_pumpStep);
          expect(
            container.read(filmicStudioControllerProvider).scopeDisplayMode,
            equals(mode),
          );
        }

        // Quick-switch film stock in DarkroomFilmSimQuickEditor -> updates poster, scopes & QuickUndo!
        final posterBeforeQuickStock = hydratedClip.posterBmpBytes;
        final scopesBeforeQuickStock = hydratedClip.scopes!;
        final monochromePill = find.byKey(
          DarkroomFilmSimQuickEditor.stockPillKey(FilmStockId.classicBw),
        );
        await tester.ensureVisible(monochromePill);
        await tester.tap(monochromePill);
        await tester.pumpAndSettle();

        final switchedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(switchedClip.stockId, equals(FilmStockId.classicBw));
        expect(
          switchedClip.posterBmpBytes,
          isNot(equals(posterBeforeQuickStock)),
        );
        expect(switchedClip.scopes, isNotNull);
        expect(
          switchedClip.scopes!.redHistogram,
          isNot(equals(scopesBeforeQuickStock.redHistogram)),
        );
        expect(
          container.read(filmicStudioControllerProvider).quickUndoBanner,
          isNotNull,
        );

        // QuickUndo restores Nostalgic Sun poster & scopes!
        await tester.runAsync(controller.undoLastQuickAction);
        await tester.pumpAndSettle();
        final undoneClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(undoneClip.stockId, equals(FilmStockId.nostalgicSun));
        expect(undoneClip.posterBmpBytes, equals(posterBeforeQuickStock));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'c) DarkroomMoreMenu on VideoRollItem applies Camera Look (with QuickUndo) '
      'and extracts a graded Still CapturedFrameRecord into capturedRoll preserving metadata',
      (tester) async {
        _configureViewport(tester);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        const bridge = FilmicBridgeService();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        const clipGps = GpsCoordinates(
          latitudeDeg: _testGpsLat,
          longitudeDeg: _testGpsLon,
          altitudeM: _testGpsAlt,
        );
        final appleClip = _buildMultiFrameLogClip(
          bridge: bridge,
          id: _appleClipId,
          logSource: HardwareLogSource.appleLog,
          logSourceLabel: 'Apple Log',
          fps: _fps24,
          stockId: FilmStockId.standard,
          caption: _testClipCaption,
          gps: clipGps,
        );

        // Configure a distinctive live camera look: Cinestill 800T + Push +1 + custom contrast.
        controller
          ..selectFilmStock(FilmStockId.tungsten800T)
          ..selectPushPullStop(FilmPushPullStop.push1)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: _cameraCustomContrast),
          )
          ..seedVideoRollItemsForTest(<VideoRollItem>[appleClip])
          ..selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          _wrapWithScope(container, const DarkroomWorkspace()),
        );
        await tester.pump(_pumpStep);

        final posterBeforeCameraLook = appleClip.posterBmpBytes;

        // 1. Apply camera look to selected 10-bit Log video (recording QuickUndo).
        await tester.runAsync(controller.applyCameraLookToSelectedVideoClip);
        await tester.pumpAndSettle();

        final appliedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(appliedClip.stockId, equals(FilmStockId.tungsten800T));
        expect(appliedClip.pushPullStop, equals(FilmPushPullStop.push1));
        expect(
          appliedClip.recipeSnapshot.contrast,
          closeTo(
            _cameraCustomContrast,
            LayoutConstants.fineFloatComparisonEpsilon,
          ),
        );
        expect(
          appliedClip.posterBmpBytes,
          isNot(equals(posterBeforeCameraLook)),
        );
        expect(appliedClip.scopes, isNotNull);
        expect(
          container.read(filmicStudioControllerProvider).quickUndoBanner?.label,
          equals('${StringConstants.undoLabelCameraLookPrefix}$_appleClipId'),
        );

        // Verify QuickUndo reverses Apply Camera Look cleanly, then re-apply for still extraction!
        await tester.runAsync(controller.undoLastQuickAction);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .stockId,
          equals(FilmStockId.standard),
        );

        await tester.runAsync(controller.applyCameraLookToSelectedVideoClip);
        await tester.pumpAndSettle();

        // 2. Open DarkroomMoreMenu (`...`) and tap `Extract Still to Roll`.
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          isEmpty,
        );
        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        final extractBtn = find.byKey(
          FilmicDarkroomKeys.darkroomExtractVideoStillButton,
        );
        expect(extractBtn, findsOneWidget);
        await tester.tap(extractBtn);
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        await tester.pumpAndSettle();

        final postExtractState = container.read(filmicStudioControllerProvider);
        expect(postExtractState.capturedRoll, hasLength(1));
        expect(
          postExtractState.selectedVideoClipId,
          isNull,
          reason: 'Newly extracted still photo is selected in Darkroom',
        );
        final extracted = postExtractState.capturedRoll.first;
        expect(extracted.stockPreset.id, equals(FilmStockId.tungsten800T));
        expect(extracted.pushPullStop, equals(FilmPushPullStop.push1));
        expect(
          extracted.recipeSnapshot.contrast,
          closeTo(
            _cameraCustomContrast,
            LayoutConstants.fineFloatComparisonEpsilon,
          ),
        );
        expect(extracted.userCaption, equals(_testClipCaption));
        expect(extracted.capturedAt, equals(appleClip.capturedAt));
        expect(extracted.utcOffsetMinutes, equals(_testUtcOffsetMins));
        expect(extracted.gps, isNotNull);
        expect(extracted.gps!.latitudeDeg, closeTo(_testGpsLat, _gpsTolerance));
        expect(
          extracted.gps!.longitudeDeg,
          closeTo(_testGpsLon, _gpsTolerance),
        );
        expect(
          FilmicStudioController.hasHydratedScopes(extracted.summary.scopes),
          isTrue,
        );
        expect(extracted.summary.previewBmpBytes, isNotEmpty);
        expect(tester.takeException(), isNull);
      },
    );
  });
}
