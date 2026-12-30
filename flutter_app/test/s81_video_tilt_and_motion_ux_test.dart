import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart'
    show FilmicBridgeService, SyntheticScenePreset;
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/video_recording_models.dart'
    show encodeRgb8ToBmp;
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _standardPhoneViewport = Size(411.0, 797.0);
const Size _desktopViewport = Size(1104.0, 920.0);
const Duration _pumpStep = Duration(milliseconds: 60);
const Duration _doubleTapGap = Duration(milliseconds: 60);
const Duration _clipDuration = Duration(milliseconds: 4000);
const int _clipWidth = 640;
const int _clipHeight = 480;
const int _clipFps = 30;
const int _midpointMs = 2000;
const int _quarterMs = 1000;
const double _startHorizonDeg = -5.0;
const double _endHorizonDeg = 5.0;
const double _startPitch = -0.20;
const double _endPitch = 0.20;
const double _startYaw = 0.10;
const double _endYaw = -0.30;
const double _targetPinchZoom = 1.6;
const double _updatedKeyframeZoom = 1.8;
const double _targetPanX = 0.30;
const double _targetPanY = -0.20;
const double _pinchHalfSpanStart = 50.0;
const double _pinchHalfSpanEngage = 70.0;
const double _pinchHalfSpanEnd = 112.0;
const double _panDragDx = -24.0;
const double _panDragDy = 16.0;
const double _dialDragDx = 42.0;
const Offset _zoomDialDragDelta = Offset(48.0, 0.0);
const double _floatTolerance = 1e-2;
const double _smoothstepQuarterExpected = 0.15625;

const int _synthThumbWidth = 32;
const int _synthThumbHeight = 24;
const int _synthIso = 200;
const double _synthShutterSpeedS = 1.0 / 125.0;
const double _synthFocusDistanceM = 1.5;
const int _rgbChannels = 3;
const int _midGrayByte = 120;
const int _warmRedByte = 160;

Uint8List _syntheticVideoFrameBmp({int seedOffset = 0}) {
  final rgb = Uint8List(_synthThumbWidth * _synthThumbHeight * _rgbChannels);
  for (var i = 0; i < rgb.length; i += _rgbChannels) {
    rgb[i] = _warmRedByte + seedOffset;
    rgb[i + 1] = _midGrayByte;
    rgb[i + 2] = _midGrayByte - seedOffset;
  }
  return encodeRgb8ToBmp(
    rgbBytes: rgb,
    width: _synthThumbWidth,
    height: _synthThumbHeight,
  );
}

VideoRollItem makeS81TestVideoClip({
  required String id,
  required FilmicStudioState baseState,
  String? filePath,
  VideoClipFileStatus fileStatus = VideoClipFileStatus.placeholder,
  bool is10BitLog = false,
  HardwareLogSource logSource = HardwareLogSource.none,
}) {
  final f0 = _syntheticVideoFrameBmp();
  final f1 = _syntheticVideoFrameBmp(seedOffset: 4);
  final f2 = _syntheticVideoFrameBmp(seedOffset: 8);
  return VideoRollItem(
    id: id,
    capturedAt: DateTime.utc(2026, 12, 1, 12),
    videoFilePath: filePath ?? '${Directory.systemTemp.path}/$id.mp4',
    fileStatus: fileStatus,
    posterBmpBytes: f0,
    recordedFrameBmps: <Uint8List>[f0, f1, f2],
    width: _clipWidth,
    height: _clipHeight,
    fps: _clipFps,
    duration: _clipDuration,
    droppedFrames: 0,
    is10BitLog: is10BitLog,
    logSource: logSource,
    logSourceLabel: is10BitLog ? 'Apple Log' : 'SDR',
    stockId: FilmStockId.golden200,
    recipeSnapshot: baseState.filmStockCatalog
        .firstWhere((p) => p.id == FilmStockId.golden200)
        .recipe,
  );
}

Future<void> pumpS81FilmLab(
  WidgetTester tester,
  ProviderContainer container, {
  Size viewport = _standardPhoneViewport,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
    ),
  );
  await tester.pump(_pumpStep);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Wave S81: sleek video horizon/tilt, pinch-pan motion & timeline parity', () {
    testWidgets(
      'Optics PERSPECTIVE is hidden on live camera, visible & interactive on photo and video clips, updates pinned keyframes, and interpolates across scrub',
      (tester) async {
        addTearDown(tester.view.reset);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        // 1. Live viewfinder Film Lab hides STRAIGHTEN & PERSPECTIVE and photo crop.
        ctrl
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.grainAndOptics);
        await pumpS81FilmLab(tester, container, viewport: _desktopViewport);
        expect(find.byType(GrainAndOpticsPanel), findsOneWidget);
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialHorizonRoll),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialKeystonePitch),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialKeystoneYaw),
          findsNothing,
        );
        expect(find.byKey(FilmicFilmLabKeys.opticDialCropZoom), findsNothing);

        // 2. Editing a captured photo shows both Crop Zoom AND Perspective dials.
        final bridge = container.read(filmicBridgeServiceProvider);
        final rawDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _synthThumbWidth,
          height: _synthThumbHeight,
          iso: _synthIso,
          shutterSpeedS: _synthShutterSpeedS,
          focusDistanceM: _synthFocusDistanceM,
        );
        expect(
          ctrl.importExternalPhotoBytes(
            bytes: rawDng,
            fileName: 's81_test_photo.dng',
            openInFilmLab: true,
          ),
          isTrue,
        );
        await ctrl.waitForPendingCaptureFlushes();
        ctrl.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pump(_pumpStep);
        await tester.scrollUntilVisible(
          find.byKey(FilmicFilmLabKeys.opticDialHorizonRoll),
          _dialDragDx,
          scrollable: find.descendant(
            of: find.byKey(
              FilmicFilmLabKeys.filmLabSectionScroll(
                FilmLabSection.grainAndOptics.code,
              ),
            ),
            matching: find.byWidgetPredicate(
              (w) => w is Scrollable && w.axisDirection == AxisDirection.down,
            ),
          ),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialHorizonRoll),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialKeystonePitch),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialKeystoneYaw),
          findsOneWidget,
        );
        expect(find.byKey(FilmicFilmLabKeys.opticDialCropZoom), findsOneWidget);
        ctrl.finishPhotoEdit(keepChanges: false);

        // 3. Editing a video clip shows Perspective dials (with live 6×6 grid on scrub),
        // keeps photo-only Crop Zoom hidden, sets hasUnsavedEdits, updates pinned ◆
        // keyframes in-place, and smoothly interpolates -5.0° -> 0.0° -> +5.0°!
        final video = makeS81TestVideoClip(
          id: 'vid-tilt-1',
          baseState: container.read(filmicStudioControllerProvider),
        );
        ctrl
          ..seedVideoRollItemsForTest(<VideoRollItem>[video])
          ..selectVideoClip(video.id)
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pump(_pumpStep);

        await tester.scrollUntilVisible(
          find.byKey(FilmicFilmLabKeys.opticDialKeystoneYaw),
          _dialDragDx,
          scrollable: find.descendant(
            of: find.byKey(
              FilmicFilmLabKeys.filmLabSectionScroll(
                FilmLabSection.grainAndOptics.code,
              ),
            ),
            matching: find.byWidgetPredicate(
              (w) => w is Scrollable && w.axisDirection == AxisDirection.down,
            ),
          ),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialHorizonRoll),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialKeystonePitch),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialKeystoneYaw),
          findsOneWidget,
        );
        expect(find.byKey(FilmicFilmLabKeys.opticDialCropZoom), findsNothing);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsNothing,
        );

        // Scrub Horizon dial: 6×6 alignment grid appears during active drag and vanishes on release.
        final horizonGesture = await tester.startGesture(
          tester.getCenter(find.byKey(FilmicFilmLabKeys.opticDialHorizonRoll)),
        );
        await horizonGesture.moveBy(const Offset(_dialDragDx, 0.0));
        await tester.pump(_pumpStep);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsOneWidget,
        );
        await horizonGesture.up();
        await tester.pump(_pumpStep);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsNothing,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .horizonRollDeg
              .abs(),
          greaterThan(0.1),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .hasUnsavedEdits,
          isTrue,
        );

        // Pin ◆ at 0.0, then edit perspective in-place -> automatically syncs ◆[0]!
        ctrl
          ..seekVideoEditPreviewTimeMs(0)
          ..toggleVideoGradeKeyframeAtCurrentFrame();
        final baseRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          baseRecipe
              .withHorizonRollDeg(_startHorizonDeg)
              .withKeystonePitch(_startPitch)
              .withKeystoneYaw(_startYaw),
        );
        final afterFirstPin = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!
            .gradeKeyframes;
        expect(afterFirstPin.length, equals(1));
        expect(
          afterFirstPin.first.recipe.horizonRollDeg,
          closeTo(_startHorizonDeg, _floatTolerance),
        );
        expect(
          afterFirstPin.first.recipe.keystonePitch,
          closeTo(_startPitch, _floatTolerance),
        );

        // Scrub to 1.0, set +5.0° / +20% / -30%, and pin second ◆ keyframe.
        ctrl
          ..seekVideoEditPreviewTimeMs(_clipDuration.inMilliseconds)
          ..updateRecipe(
            baseRecipe
                .withHorizonRollDeg(_endHorizonDeg)
                .withKeystonePitch(_endPitch)
                .withKeystoneYaw(_endYaw),
          )
          ..toggleVideoGradeKeyframeAtCurrentFrame();

        // Scrub to 0.5 -> exact midpoint (0.0°, 0.0, -0.10); 0.25 -> cubic smoothstep!
        ctrl.seekVideoEditPreviewTimeMs(_midpointMs);
        final midRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(midRecipe.horizonRollDeg, closeTo(0.0, _floatTolerance));
        expect(midRecipe.keystonePitch, closeTo(0.0, _floatTolerance));
        expect(
          midRecipe.keystoneYaw,
          closeTo((_startYaw + _endYaw) * 0.5, _floatTolerance),
        );

        ctrl.seekVideoEditPreviewTimeMs(_quarterMs);
        final quarterRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        const expectedQuarterRoll =
            _startHorizonDeg +
            (_endHorizonDeg - _startHorizonDeg) * _smoothstepQuarterExpected;
        expect(
          quarterRecipe.horizonRollDeg,
          closeTo(expectedQuarterRoll, _floatTolerance),
        );

        ctrl.seekVideoEditPreviewTimeMs(_clipDuration.inMilliseconds);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .horizonRollDeg,
          closeTo(_endHorizonDeg, _floatTolerance),
        );
      },
    );

    testWidgets(
      'Direct two-finger pinch-to-zoom, single-finger drag-to-pan, double-tap reset, transient grid, Undo/Redo, and keyframe reframe interpolation',
      (tester) async {
        addTearDown(tester.view.reset);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        final clip = makeS81TestVideoClip(
          id: 'vid-pinch-1',
          baseState: container.read(filmicStudioControllerProvider),
        );
        ctrl
          ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
          ..selectVideoClip(clip.id)
          ..openSelectedPhotoInFilmLab();
        await pumpS81FilmLab(tester, container, viewport: _desktopViewport);

        final stageFinder = find.byKey(
          FilmicFilmLabKeys.videoReframeGestureStage,
        );
        expect(stageFinder, findsOneWidget);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsNothing,
        );

        // Two-finger pinch directly from 1.0× -> 1.6× (engage at ±70 = 140px, spread to ±112 = 224px).
        final center = tester.getCenter(stageFinder);
        final finger1 = await tester.startGesture(
          center - const Offset(_pinchHalfSpanStart, 0.0),
        );
        final finger2 = await tester.startGesture(
          center + const Offset(_pinchHalfSpanStart, 0.0),
        );
        await finger1.moveTo(center - const Offset(_pinchHalfSpanEngage, 0.0));
        await finger2.moveTo(center + const Offset(_pinchHalfSpanEngage, 0.0));
        await tester.pump(_pumpStep);
        await finger1.moveTo(center - const Offset(_pinchHalfSpanEnd, 0.0));
        await finger2.moveTo(center + const Offset(_pinchHalfSpanEnd, 0.0));
        await tester.pump(_pumpStep);
        // Grid appears immediately during active two-finger pinch!
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsOneWidget,
        );
        await finger1.up();
        await finger2.up();
        await tester.pump(_pumpStep);

        // Grid hides immediately on finger release; zoom sits cleanly at 1.6×.
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsNothing,
        );
        final afterPinch = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(afterPinch.cropZoom, closeTo(_targetPinchZoom, 0.08));

        // Single-finger drag on zoomed frame pans smoothly and shows transient grid.
        final panGesture = await tester.startGesture(center);
        await panGesture.moveBy(const Offset(_panDragDx, _panDragDy));
        await panGesture.moveBy(const Offset(_panDragDx, _panDragDy));
        await tester.pump(_pumpStep);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsOneWidget,
        );
        await panGesture.up();
        await tester.pump(_pumpStep);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsNothing,
        );
        final afterPan = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(afterPan.panX, greaterThan(0.02));
        expect(afterPan.panY, lessThan(-0.02));

        // Double-tap zoomed video canvas resets reframe back to identity (1.0×, 0, 0).
        await tester.tapAt(center);
        await tester.pump(_doubleTapGap);
        await tester.tapAt(center);
        await tester.pumpAndSettle();
        final afterReset = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(afterReset.reframe.isIdentity, isTrue);
        expect(afterReset.panX, closeTo(0.0, _floatTolerance));
        expect(afterReset.panY, closeTo(0.0, _floatTolerance));

        // Open Speed | Crop single-row strip: verify FilmicBrassTally on active tab
        // and transient alignment grid on Crop/Zoom slider drag.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.videoSpeedModeTab),
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );
        await tester.tap(find.byKey(FilmicFilmLabKeys.videoZoomModeTab));
        await tester.pumpAndSettle();
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.videoZoomModeTab),
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );
        final zoomDialFinder = find.byKey(
          FilmicFilmLabKeys.videoCropZoomSlider,
        );
        expect(
          find.ancestor(
            of: zoomDialFinder,
            matching: find.byType(TactileDialRow),
          ),
          findsOneWidget,
        );
        final zoomDrag = await tester.startGesture(
          tester.getCenter(zoomDialFinder),
        );
        await zoomDrag.moveBy(_zoomDialDragDelta);
        await tester.pump(_pumpStep);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsOneWidget,
        );
        await zoomDrag.up();
        await tester.pump(_pumpStep);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
          findsNothing,
        );

        // Keyframe motion interpolation + in-place edit with Undo/Redo:
        // 0.0 = (1.0×, 0, 0), 1.0 = (1.6×, +0.30, -0.20), then update 1.0 -> 1.8× & undo/redo.
        ctrl
          ..seekVideoEditPreviewTimeMs(0)
          ..setVideoReframe(
            cropZoom: VideoFrameReframe.minZoom,
            panX: 0.0,
            panY: 0.0,
          )
          ..toggleVideoGradeKeyframeAtCurrentFrame()
          ..seekVideoEditPreviewTimeMs(_clipDuration.inMilliseconds)
          ..setVideoReframe(
            cropZoom: _targetPinchZoom,
            panX: _targetPanX,
            panY: _targetPanY,
          )
          ..toggleVideoGradeKeyframeAtCurrentFrame()
          ..setVideoReframe(cropZoom: _updatedKeyframeZoom);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .gradeKeyframes
              .last
              .cropZoom,
          closeTo(_updatedKeyframeZoom, _floatTolerance),
        );
        expect(ctrl.undoEdit(), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .gradeKeyframes
              .last
              .cropZoom,
          closeTo(_targetPinchZoom, _floatTolerance),
        );
        expect(ctrl.redoEdit(), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .gradeKeyframes
              .last
              .cropZoom,
          closeTo(_updatedKeyframeZoom, _floatTolerance),
        );
        expect(ctrl.undoEdit(), isTrue);

        // Scrub to midpoint (0.5) -> smoothstep(0.5) == 0.5 -> (1.30×, +0.15, -0.10).
        ctrl.scrubVideoPreviewFraction(0.5);
        final midClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(
          midClip.cropZoom,
          closeTo(
            (VideoFrameReframe.minZoom + _targetPinchZoom) * 0.5,
            _floatTolerance,
          ),
        );
        expect(midClip.panX, closeTo(_targetPanX * 0.5, _floatTolerance));
        expect(midClip.panY, closeTo(_targetPanY * 0.5, _floatTolerance));
      },
    );
  });
}
