import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart'
    show FilmicBridgeService, SyntheticScenePreset;
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_colors.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_frosted_chrome.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/emulsion_chemistry_panel.dart';
import 'package:filmic/src/features/film_lab/film_lab_canvas_tool_overlay.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_recipe_shelves.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _unfoldedViewport = Size(841.0, 701.0);
const Size _portraitPhoneViewport = Size(411.4, 797.0);
const Size _desktopViewport = Size(1200.0, 820.0);
const Size _compactPhoneViewport = Size(320.0, 690.0);
const Size _compactLandscapeViewport = Size(640.0, 340.0);

const double _topStatusBarInset = 50.0;
const double _bottomGestureInset = 24.0;
const double _minTopBarClearanceDp = 100.0;
const double _minUnfoldedLabelTextWidthDp = 120.0;
const double _scrollStepPx = 120.0;
const double _geomEpsilon = 0.75;
const double _normalizedCoordEpsilon = 0.02;
const double _testLayerRadius = 0.3;
const double _alphaEpsilon = 1e-3;

const Duration _pumpStep = Duration(milliseconds: 60);
const Duration _settleStep = Duration(milliseconds: 220);
const Duration _clipDuration = Duration(milliseconds: 3000);

const int _portraitVideoWidth = 360;
const int _portraitVideoHeight = 640;
const int _portraitThumbWidth = 18;
const int _portraitThumbHeight = 32;
const int _synthPhotoWidth = 32;
const int _synthPhotoHeight = 24;
const int _synthIso = 200;
const double _synthShutterSpeedS = 1.0 / 125.0;
const double _synthFocusDistanceM = 1.5;
const int _clipFps = 30;
const String _emptyFilmicJson = '{}';
const int _rgbChannels = 3;
const int _warmRedByte = 172;
const int _midGreenByte = 128;
const int _coolBlueByte = 104;
const int _frameSeedStep = 4;
const int _secondFrameSeedStep = 8;
const int _expectedTonerChipCount = 6;
const int _utcYear = 2026;
const int _utcMonth = 12;
const int _utcDay = 1;
const int _utcHour = 12;

const String _testPhotoFileName = 's82_overlay_photo.dng';
const String _testVideoClipId = 's82-vertical-video';
const String _sdrSourceLabel = 'SDR';
const String _mp4Extension = '.mp4';
const String _expectedShortMagicPrompt = 'Tap subject';

const List<FilmLabCanvasToolMode> _verifiedCanvasModes =
    <FilmLabCanvasToolMode>[
      FilmLabCanvasToolMode.magicMaskSeed,
      FilmLabCanvasToolMode.wbEyedropper,
      FilmLabCanvasToolMode.spotHeal,
      FilmLabCanvasToolMode.linearGradient,
      FilmLabCanvasToolMode.horizonLine,
    ];

const List<FilmLabCanvasToolMode> _shortPromptCanvasModes =
    <FilmLabCanvasToolMode>[
      FilmLabCanvasToolMode.magicMaskSeed,
      FilmLabCanvasToolMode.wbEyedropper,
      FilmLabCanvasToolMode.linearGradient,
      FilmLabCanvasToolMode.radialGradient,
    ];

Uint8List _makePortraitBmp({int seedOffset = 0}) {
  final rgb = Uint8List(
    _portraitThumbWidth * _portraitThumbHeight * _rgbChannels,
  );
  for (var i = 0; i < rgb.length; i += _rgbChannels) {
    rgb[i] = _warmRedByte + seedOffset;
    rgb[i + 1] = _midGreenByte;
    rgb[i + 2] = _coolBlueByte - seedOffset;
  }
  return encodeRgb8ToBmp(
    rgbBytes: rgb,
    width: _portraitThumbWidth,
    height: _portraitThumbHeight,
  );
}

VideoRollItem _makeVerticalVideoClip(FilmicStudioState baseState) {
  final f0 = _makePortraitBmp();
  final f1 = _makePortraitBmp(seedOffset: _frameSeedStep);
  final f2 = _makePortraitBmp(seedOffset: _secondFrameSeedStep);
  return VideoRollItem(
    id: _testVideoClipId,
    capturedAt: DateTime.utc(_utcYear, _utcMonth, _utcDay, _utcHour),
    videoFilePath:
        '${Directory.systemTemp.path}/$_testVideoClipId$_mp4Extension',
    fileStatus: VideoClipFileStatus.placeholder,
    posterBmpBytes: f0,
    recordedFrameBmps: <Uint8List>[f0, f1, f2],
    width: _portraitVideoWidth,
    height: _portraitVideoHeight,
    fps: _clipFps,
    duration: _clipDuration,
    droppedFrames: 0,
    is10BitLog: false,
    logSource: HardwareLogSource.none,
    logSourceLabel: _sdrSourceLabel,
    stockId: FilmStockId.golden200,
    recipeSnapshot: baseState.filmStockCatalog
        .firstWhere((p) => p.id == FilmStockId.golden200)
        .recipe,
  );
}

Future<void> _seedCapturedPhotoInFilmLab(ProviderContainer container) async {
  final bridge = container.read(filmicBridgeServiceProvider);
  final ctrl = container.read(filmicStudioControllerProvider.notifier);
  final rawDng = bridge.exportSyntheticDng(
    scene: SyntheticScenePreset.colorCheckerStudio,
    width: _synthPhotoWidth,
    height: _synthPhotoHeight,
    iso: _synthIso,
    shutterSpeedS: _synthShutterSpeedS,
    focusDistanceM: _synthFocusDistanceM,
  );
  expect(
    ctrl.importExternalPhotoBytes(
      bytes: rawDng,
      fileName: _testPhotoFileName,
      openInFilmLab: true,
    ),
    isTrue,
  );
  await ctrl.waitForPendingCaptureFlushes();
}

void _seedVerticalVideoInFilmLab(ProviderContainer container) {
  final ctrl = container.read(filmicStudioControllerProvider.notifier);
  final clip = _makeVerticalVideoClip(
    container.read(filmicStudioControllerProvider),
  );
  ctrl
    ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
    ..selectVideoClip(clip.id)
    ..openSelectedPhotoInFilmLab();
}

Future<void> _pumpFilmLab(
  WidgetTester tester,
  ProviderContainer container, {
  required Size viewport,
  EdgeInsets safePadding = EdgeInsets.zero,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        builder: (context, child) {
          final existing = MediaQuery.of(context);
          return MediaQuery(
            data: existing.copyWith(padding: safePadding),
            child: child!,
          );
        },
        home: const Scaffold(body: FilmLabWorkspace()),
      ),
    ),
  );
  await tester.pump(_pumpStep);
  await tester.pump(_settleStep);
}

Finder _sectionVerticalScrollable(FilmLabSection section) {
  return find.descendant(
    of: find.byKey(FilmicFilmLabKeys.filmLabSectionScroll(section.code)),
    matching: find.byWidgetPredicate(
      (w) => w is Scrollable && w.axisDirection == AxisDirection.down,
    ),
  );
}

void _assertOverlayFrameTransparent(
  WidgetTester tester,
  FilmLabCanvasToolMode mode,
) {
  final overlayStageFinder = find.ancestor(
    of: find.byKey(GradingToolsKeys.canvasToolOverlay),
    matching: find.byType(StudioStagePositionedFrame),
  );
  expect(overlayStageFinder, findsOneWidget, reason: 'overlay stage $mode');
  final overlayStage = tester.widget<StudioStagePositionedFrame>(
    overlayStageFinder,
  );
  expect(
    overlayStage.transparentBackground,
    isTrue,
    reason:
        'Overlay StudioStagePositionedFrame must stay transparent for $mode',
  );
  expect(
    find.descendant(of: overlayStageFinder, matching: find.byType(ColoredBox)),
    findsNothing,
    reason: 'Zero opaque ColoredBox allowed inside canvas tool overlay ($mode)',
  );

  final baseStageFinder = find.descendant(
    of: find.byType(DarkroomInteractiveViewer),
    matching: find.byType(StudioStagePositionedFrame),
  );
  expect(baseStageFinder, findsOneWidget, reason: 'base stage $mode');
  final baseStage = tester.widget<StudioStagePositionedFrame>(baseStageFinder);
  expect(baseStage.transparentBackground, isFalse);
  final baseBackgroundBox = tester.widget<ColoredBox>(
    find
        .descendant(of: baseStageFinder, matching: find.byType(ColoredBox))
        .first,
  );
  expect(baseBackgroundBox.color, equals(FilmicColors.obsidianChassis));

  final canvasFinder = find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas);
  expect(canvasFinder, findsOneWidget, reason: 'canvas visible under $mode');
  final canvasRect = tester.getRect(canvasFinder);
  expect(canvasRect.width, greaterThan(0.0));
  expect(canvasRect.height, greaterThan(0.0));
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(clearFilmLabCanvasTool);

  group('Wave S82: Film Lab canvas tool overlay & unfolded layout UX', () {
    testWidgets(
      '1. [P0] Canvas tool overlay stays transparent above photo & video across all tool modes and clears on Film Lab exit',
      (tester) async {
        addTearDown(tester.view.reset);
        final container = createTestContainer();
        addTearDown(container.dispose);

        await _seedCapturedPhotoInFilmLab(container);
        await _pumpFilmLab(tester, container, viewport: _unfoldedViewport);

        for (final mode in _verifiedCanvasModes) {
          filmLabCanvasToolNotifier.value = FilmLabCanvasToolState(mode: mode);
          await tester.pump(_pumpStep);
          _assertOverlayFrameTransparent(tester, mode);
          expect(tester.takeException(), isNull);
        }

        // Verify exiting via the header back button clears an active tool.
        filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState(
          mode: FilmLabCanvasToolMode.magicMaskSeed,
        );
        await tester.pump(_pumpStep);
        expect(filmLabCanvasToolNotifier.value.isActive, isTrue);
        await tester.tap(find.byKey(FilmicWidgetKeys.workspaceNavViewfinder));
        await tester.pump(_settleStep);
        expect(filmLabCanvasToolNotifier.value.isActive, isFalse);

        // Repeat across every verified tool mode on a 9:16 vertical video clip.
        _seedVerticalVideoInFilmLab(container);
        await tester.pump(_settleStep);

        for (final mode in _verifiedCanvasModes) {
          filmLabCanvasToolNotifier.value = FilmLabCanvasToolState(mode: mode);
          await tester.pump(_pumpStep);
          _assertOverlayFrameTransparent(tester, mode);
          expect(tester.takeException(), isNull);
        }

        // Tapping the transparent overlay with a Magic Mask layer places a seed at normalized coordinates.
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final currentRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          currentRecipe.copyWith(
            localLayers: const <LocalAdjustmentLayer>[
              LocalAdjustmentLayer(
                kind: LocalMaskKind.magicSelect,
                enabled: true,
                invert: false,
                showMaskOverlay: false,
                opacity: 1.0,
                feather: GradingToolsBounds.defaultLocalFeather,
                selectivity: GradingToolsBounds.defaultLocalSelectivity,
                startX: 0.5,
                startY: 0.0,
                endX: 0.5,
                endY: 1.0,
                centerX: 0.5,
                centerY: 0.5,
                radiusX: _testLayerRadius,
                radiusY: _testLayerRadius,
                lumaMin: 0.0,
                lumaMax: 1.0,
                seeds: <MagicMaskSeed>[],
                exposureEv: 0.0,
                contrast: 0.0,
                highlights: 0.0,
                shadows: 0.0,
                tempShift: 0.0,
                tintShift: 0.0,
                saturation: 0.0,
                clarity: 0.0,
                dehaze: 0.0,
              ),
            ],
          ),
        );
        filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState(
          mode: FilmLabCanvasToolMode.magicMaskSeed,
        );
        await tester.pump(_pumpStep);
        final overlayCenter = tester.getCenter(
          find.byKey(GradingToolsKeys.canvasToolOverlay),
        );
        await tester.tapAt(overlayCenter);
        await tester.pump(_pumpStep);
        final seeds = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .localLayers
            .first
            .seeds;
        expect(seeds.length, equals(1));
        expect(seeds.first.x, closeTo(0.5, _normalizedCoordEpsilon));
        expect(seeds.first.y, closeTo(0.5, _normalizedCoordEpsilon));

        // Reset unsaved edits and verify tapping the side-dock handle also clears the active tool.
        ctrl.finishPhotoEdit(keepChanges: false);
        _seedVerticalVideoInFilmLab(container);
        filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState(
          mode: FilmLabCanvasToolMode.spotHeal,
        );
        await tester.pump(_settleStep);
        await tester.tap(find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle));
        await tester.pump(_settleStep);
        expect(filmLabCanvasToolNotifier.value.isActive, isFalse);
      },
    );

    testWidgets(
      '2. [P1] Canvas tool prompt bar clears top status bar & bottom gesture inset on unfolded 841x701 and sits above portrait 411.4x797 bottom sheet without truncation',
      (tester) async {
        addTearDown(tester.view.reset);
        const safePadding = EdgeInsets.only(
          top: _topStatusBarInset,
          bottom: _bottomGestureInset,
        );
        expect(
          GradingToolsStrings.bannerMagicMaskPrompt,
          equals(_expectedShortMagicPrompt),
        );

        final container = createTestContainer();
        addTearDown(container.dispose);
        _seedVerticalVideoInFilmLab(container);

        // Unfolded 841x701dp split screen with a 9:16 vertical video clip.
        await _pumpFilmLab(
          tester,
          container,
          viewport: _unfoldedViewport,
          safePadding: safePadding,
        );
        for (final mode in _verifiedCanvasModes) {
          filmLabCanvasToolNotifier.value = FilmLabCanvasToolState(mode: mode);
          await tester.pump(_pumpStep);
          final barFinder = find.byKey(GradingToolsKeys.canvasToolExitBar);
          expect(barFinder, findsOneWidget);
          final barRect = tester.getRect(barFinder);
          expect(
            barRect.top,
            greaterThanOrEqualTo(_topStatusBarInset + _minTopBarClearanceDp),
            reason:
                'Unfolded bar must sit near bottom, clear of status bar ($mode)',
          );
          expect(
            barRect.bottom,
            lessThanOrEqualTo(_unfoldedViewport.height - _bottomGestureInset),
            reason: 'Unfolded bar must clear bottom gesture pill ($mode)',
          );
          if (_shortPromptCanvasModes.contains(mode)) {
            final promptTextFinder = find.descendant(
              of: barFinder,
              matching: find.byType(Text),
            );
            final promptParagraph = tester.renderObject<RenderParagraph>(
              promptTextFinder.first,
            );
            expect(
              promptParagraph.didExceedMaxLines,
              isFalse,
              reason: 'Prompt text must not truncate on unfolded ($mode)',
            );
          }
          expect(tester.takeException(), isNull);
        }

        // Portrait phone 411.4x797dp: resting preview sits above the bottom
        // sheet, and activating any canvas picker auto-collapses the sheet so
        // the bar floats cleanly above the bottom gesture inset.
        filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState();
        await _pumpFilmLab(
          tester,
          container,
          viewport: _portraitPhoneViewport,
          safePadding: safePadding,
        );
        final restingSheetRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
        );
        final restingPreviewRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
        );
        expect(
          restingPreviewRect.bottom,
          lessThanOrEqualTo(restingSheetRect.top + 0.5),
          reason:
              'Portrait resting photo preview must sit 100% above bottom sheet',
        );
        for (final mode in _verifiedCanvasModes) {
          filmLabCanvasToolNotifier.value = FilmLabCanvasToolState(mode: mode);
          await tester.pump(_pumpStep);
          await tester.pump(const Duration(milliseconds: 220));
          final sheetChrome = tester.widget<FilmicAnimatedStudioChrome>(
            find.ancestor(
              of: find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
              matching: find.byType(FilmicAnimatedStudioChrome),
            ),
          );
          expect(
            sheetChrome.isHidden,
            isTrue,
            reason: 'Portrait bottom sheet must auto-collapse during ($mode)',
          );
          final barFinder = find.byKey(GradingToolsKeys.canvasToolExitBar);
          expect(barFinder, findsOneWidget);
          final barRect = tester.getRect(barFinder);
          expect(
            barRect.top,
            greaterThanOrEqualTo(_topStatusBarInset + _minTopBarClearanceDp),
            reason: 'Portrait bar must clear top status bar ($mode)',
          );
          expect(
            barRect.bottom,
            lessThanOrEqualTo(
              _portraitPhoneViewport.height - _bottomGestureInset,
            ),
            reason: 'Portrait bar must clear bottom gesture pill ($mode)',
          );
          expect(
            barRect.bottom,
            greaterThan(restingSheetRect.top),
            reason:
                'Portrait bar should drop into bottom safe zone while sheet is auto-collapsed ($mode)',
          );
          if (_shortPromptCanvasModes.contains(mode)) {
            final promptParagraph = tester.renderObject<RenderParagraph>(
              find.descendant(of: barFinder, matching: find.byType(Text)).first,
            );
            expect(
              promptParagraph.didExceedMaxLines,
              isFalse,
              reason: 'Prompt text must not truncate on portrait ($mode)',
            );
          }
          expect(tester.takeException(), isNull);
        }
        filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState();
        await tester.pump(_pumpStep);
        await tester.pump(const Duration(milliseconds: 220));
        final restoredChrome = tester.widget<FilmicAnimatedStudioChrome>(
          find.ancestor(
            of: find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
            matching: find.byType(FilmicAnimatedStudioChrome),
          ),
        );
        expect(
          restoredChrome.isHidden,
          isFalse,
          reason:
              'Portrait bottom sheet must auto-restore once canvas picker ends',
        );
      },
    );

    testWidgets(
      '3. [P1] Unfolded 841x701 side dock touches preview with 0dp dead gap, centers 9:16 video symmetrically, aligns edge drag handle, and preserves subtle frosted edge separation',
      (tester) async {
        addTearDown(tester.view.reset);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        _seedVerticalVideoInFilmLab(container);
        ctrl.setTabletShutterPlacement(TabletShutterPlacement.rightSide);

        await _pumpFilmLab(tester, container, viewport: _unfoldedViewport);

        final previewRect = tester.getRect(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        final sideDockFinder = find.descendant(
          of: find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        expect(sideDockFinder, findsOneWidget);
        final sideDockRect = tester.getRect(sideDockFinder);
        expect(previewRect.left, closeTo(0.0, _geomEpsilon));
        expect(previewRect.right, closeTo(sideDockRect.left, _geomEpsilon));

        final sideDockSurface = tester.widget<FilmicFrostedOverlaySurface>(
          sideDockFinder,
        );
        expect(
          sideDockSurface.surfaceAlpha,
          closeTo(LayoutConstants.frostedOverlaySurfaceAlpha, _alphaEpsilon),
        );
        expect(sideDockSurface.border, isNull);
        expect(
          find.descendant(
            of: sideDockFinder,
            matching: find.byWidgetPredicate(
              (w) => w is CustomPaint && w.foregroundPainter != null,
            ),
          ),
          findsAtLeastNWidgets(1),
        );
        expect(
          find.descendant(
            of: sideDockFinder,
            matching: find.byWidgetPredicate(
              (w) =>
                  w is DecoratedBox &&
                  w.decoration is BoxDecoration &&
                  (w.decoration as BoxDecoration).gradient is LinearGradient,
            ),
          ),
          findsNothing,
          reason:
              'Side dock edge must use crisp hairline seam painter without a smeared gradient band',
        );

        final handleRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle),
        );
        expect(handleRect.left, closeTo(sideDockRect.left, _geomEpsilon));
        expect(
          handleRect.width,
          closeTo(LayoutConstants.space12, _geomEpsilon),
        );

        final videoFrameRect = tester.getRect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
            matching: find.byKey(
              FilmicViewfinderKeys.viewfinderAspectRatioFrame,
            ),
          ),
        );
        final leftLetterbox = videoFrameRect.left - previewRect.left;
        final rightLetterbox = sideDockRect.left - videoFrameRect.right;
        expect(leftLetterbox, closeTo(rightLetterbox, _geomEpsilon));
        expect(
          videoFrameRect.top,
          closeTo(previewRect.top, _geomEpsilon),
          reason:
              'Unfolded side-docked 9:16 video must fill full stage height without phantom bottom-deck reserve',
        );
        expect(
          videoFrameRect.bottom,
          closeTo(previewRect.bottom, _geomEpsilon),
        );

        // Left-side shutter placement mirrors cleanly with 0dp gap too.
        ctrl.setTabletShutterPlacement(TabletShutterPlacement.leftSide);
        await tester.pump();
        await tester.pump(_settleStep);
        final leftDockRect = tester.getRect(sideDockFinder);
        final rightPreviewRect = tester.getRect(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        final leftDockHandleRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle),
        );
        expect(
          rightPreviewRect.left,
          closeTo(leftDockRect.right, _geomEpsilon),
        );
        expect(
          leftDockHandleRect.right,
          closeTo(leftDockRect.right, _geomEpsilon),
        );
      },
    );

    testWidgets(
      '4. [P2] Horizontal Tilt label renders untruncated and all 6 TONERS chips share a single horizontally scrollable row without orphan wrap',
      (tester) async {
        addTearDown(tester.view.reset);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        _seedVerticalVideoInFilmLab(container);

        for (final viewport in const <Size>[
          _unfoldedViewport,
          _desktopViewport,
        ]) {
          ctrl.selectFilmLabSection(FilmLabSection.grainAndOptics);
          await _pumpFilmLab(tester, container, viewport: viewport);

          final yawDialFinder = find.byKey(
            FilmicFilmLabKeys.opticDialKeystoneYaw,
          );
          await tester.scrollUntilVisible(
            yawDialFinder,
            _scrollStepPx,
            scrollable: _sectionVerticalScrollable(
              FilmLabSection.grainAndOptics,
            ),
          );
          await tester.pump(_pumpStep);

          final labelTextFinder = find.descendant(
            of: yawDialFinder,
            matching: find.text(StringConstants.opticsHorizontalTiltLabel),
          );
          expect(labelTextFinder, findsOneWidget);
          final labelParagraph = tester.renderObject<RenderParagraph>(
            labelTextFinder,
          );
          expect(
            labelParagraph.didExceedMaxLines,
            isFalse,
            reason: 'Horizontal Tilt must never truncate on $viewport',
          );
          final labelSlotFinder = find.ancestor(
            of: labelTextFinder,
            matching: find.byType(Align),
          );
          expect(
            tester.getRect(labelSlotFinder.first).width,
            greaterThanOrEqualTo(_minUnfoldedLabelTextWidthDp),
            reason:
                'Label slot on $viewport must accommodate native 1.0x Roboto Mono',
          );
          expect(tester.takeException(), isNull);

          // Switch to Split Toning and verify all 6 TONERS chips align on a single horizontal row.
          ctrl.selectFilmLabSection(FilmLabSection.splitToning);
          await tester.pump(_settleStep);
          final tonerRowFinder = find.byType(ChemicalTonerSelectorRow);
          await tester.scrollUntilVisible(
            tonerRowFinder,
            _scrollStepPx,
            scrollable: _sectionVerticalScrollable(FilmLabSection.splitToning),
          );
          await tester.pump(_pumpStep);

          expect(
            find.descendant(
              of: tonerRowFinder,
              matching: find.byType(HorizontalEdgeFadeMask),
            ),
            findsOneWidget,
          );
          expect(
            find.descendant(
              of: tonerRowFinder,
              matching: find.byWidgetPredicate(
                (w) =>
                    w is SingleChildScrollView &&
                    w.scrollDirection == Axis.horizontal,
              ),
            ),
            findsOneWidget,
          );

          expect(
            ChemicalTonerType.values.length,
            equals(_expectedTonerChipCount),
          );
          final firstChipRect = tester.getRect(
            find.byKey(
              FilmicFilmLabKeys.chemicalTonerChip(
                ChemicalTonerType.values.first.name,
              ),
            ),
          );
          for (final toner in ChemicalTonerType.values) {
            final chipRect = tester.getRect(
              find.byKey(FilmicFilmLabKeys.chemicalTonerChip(toner.name)),
            );
            expect(
              chipRect.center.dy,
              closeTo(firstChipRect.center.dy, _geomEpsilon),
              reason:
                  'Toner chip ${toner.shortLabel} must sit on row 1 ($viewport)',
            );
          }

          final crossProcessFinder = find.byType(CrossProcessSelectorRow);
          await tester.scrollUntilVisible(
            crossProcessFinder,
            _scrollStepPx,
            scrollable: _sectionVerticalScrollable(FilmLabSection.splitToning),
          );
          await tester.pump(_pumpStep);
          expect(crossProcessFinder, findsOneWidget);
          expect(
            find.descendant(
              of: crossProcessFinder,
              matching: find.byType(HorizontalEdgeFadeMask),
            ),
            findsOneWidget,
          );
          final firstCrossRect = tester.getRect(
            find.byKey(
              FilmicFilmLabKeys.crossProcessChip(
                CrossProcessMode.values.first.label,
              ),
            ),
          );
          for (final mode in CrossProcessSelectorRow.defaultVisibleModes) {
            final chipRect = tester.getRect(
              find.byKey(FilmicFilmLabKeys.crossProcessChip(mode.label)),
            );
            expect(
              chipRect.center.dy,
              closeTo(firstCrossRect.center.dy, _geomEpsilon),
              reason:
                  'Cross process chip ${mode.shortLabel} must sit on row 1 ($viewport)',
            );
          }
          expect(tester.takeException(), isNull);
        }

        // Verify zero overflow on compact 320x690 portrait & 640x340 compact landscape.
        for (final compactViewport in const <Size>[
          _compactPhoneViewport,
          _compactLandscapeViewport,
        ]) {
          ctrl.selectFilmLabSection(FilmLabSection.grainAndOptics);
          await _pumpFilmLab(tester, container, viewport: compactViewport);
          expect(
            find.byType(ViewfinderCanvas),
            findsOneWidget,
            reason: 'Canvas mounted on $compactViewport',
          );
          expect(
            tester.takeException(),
            isNull,
            reason: 'Zero overflow on $compactViewport',
          );
        }
      },
    );

    testWidgets(
      '5. [P1/P2] Unfolded 3:4 photo centers vertically, switching tabs clears unowned canvas tools, drifted built-in seeds never duplicate Stocks, and docked Details hides top grab pill',
      (tester) async {
        addTearDown(tester.view.reset);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        // 1. Seed a photo and confirm symmetric vertical margins on unfolded 841x701.
        await _seedCapturedPhotoInFilmLab(container);
        await _pumpFilmLab(tester, container, viewport: _unfoldedViewport);
        final previewRect = tester.getRect(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        final photoRect = tester.getRect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
            matching: find.byKey(
              FilmicViewfinderKeys.viewfinderAspectRatioFrame,
            ),
          ),
        );
        final topGap = photoRect.top - previewRect.top;
        final bottomGap = previewRect.bottom - photoRect.bottom;
        expect(
          topGap,
          closeTo(bottomGap, _geomEpsilon),
          reason: 'Side-docked unfolded photo must center vertically',
        );

        // 2. Exhaustive owningSection contract + tab-switch auto-clear.
        for (final mode in FilmLabCanvasToolMode.values) {
          if (mode == FilmLabCanvasToolMode.none) {
            expect(mode.owningSection, isNull);
          } else {
            expect(mode.owningSection, isNotNull);
          }
        }
        ctrl.selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pump(_pumpStep);
        filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState(
          mode: FilmLabCanvasToolMode.magicMaskSeed,
        );
        clearFilmLabCanvasToolIfUnownedBy(FilmLabSection.toneCurves);
        expect(filmLabCanvasToolNotifier.value.isActive, isTrue);

        await tester.tap(
          find.byKey(
            FilmicFilmLabKeys.filmLabSection(
              FilmLabSection.grainAndOptics.code,
            ),
          ),
        );
        await tester.pump(_pumpStep);
        expect(
          filmLabCanvasToolNotifier.value.isActive,
          isFalse,
          reason:
              'Switching from Tone to Optics must auto-clear Tone-owned Magic Mask tool',
        );

        // 3. Drifted legacy built-in seed file must not duplicate in Stocks / QuickFilmStockStrip.
        final catalog = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog;
        final chromePreset = catalog.firstWhere(
          (p) => p.id == FilmStockId.chrome64,
        );
        final driftedBuiltInSeed = SavedFilmicRecipeEntry(
          filePath: '/tmp/${chromePreset.slug}.filmic',
          fileName: '${chromePreset.slug}.filmic',
          recipe: chromePreset.recipe.copyWith(
            description: 'Legacy seeded built-in description',
            grainAmount: chromePreset.recipe.grainAmount + _testLayerRadius,
          ),
          rawFilmicContent: _emptyFilmicJson,
        );
        expect(isUserSavedFilmicRecipe(driftedBuiltInSeed, catalog), isFalse);

        final recoloredBuiltIn = SavedFilmicRecipeEntry(
          filePath: '/tmp/${chromePreset.slug}.filmic',
          fileName: '${chromePreset.slug}.filmic',
          recipe: chromePreset.recipe,
          rawFilmicContent: _emptyFilmicJson,
          accentColorHex: FilmicPresetAccentSwatch.crimson.hex,
        );
        expect(isUserSavedFilmicRecipe(recoloredBuiltIn, catalog), isTrue);

        final customNamedPreset = SavedFilmicRecipeEntry(
          filePath: '/tmp/zurich-dawn.filmic',
          fileName: 'zurich-dawn.filmic',
          recipe: chromePreset.recipe.copyWith(name: 'Zurich Dawn'),
          rawFilmicContent: _emptyFilmicJson,
        );
        expect(isUserSavedFilmicRecipe(customNamedPreset, catalog), isTrue);

        // 4. Right-docked Details drawer omits horizontal bottom-sheet grab handle.
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: DarkroomInfoInspectorHeaderAndBody(
                infoInspectorColumn: const SizedBox.shrink(),
                onClose: () {},
                showTopDragHandle: false,
              ),
            ),
          ),
        );
        expect(
          find.byKey(DarkroomInfoInspectorHeaderAndBody.headerDragKey),
          findsOneWidget,
        );
        expect(
          find.byKey(DarkroomInfoInspectorHeaderAndBody.dragHandleKey),
          findsNothing,
        );

        // 5. Split Toning dials stay monochrome/brass (no saturated blue/yellow HSV swatch needles),
        //    and Color Balance Wheels stay calm at stock baseline (Reset hidden until deviated).
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SingleChildScrollView(
                child: SizedBox(
                  width: _unfoldedViewport.width * 0.5,
                  child: SplitToningPanel(
                    recipe: chromePreset.recipe,
                    baselineRecipe: chromePreset.recipe,
                    onUpdateRecipe: (_) {},
                  ),
                ),
              ),
            ),
          ),
        );
        expect(
          find.byKey(GradingToolsKeys.colorWheelsResetButton),
          findsNothing,
          reason: 'Reset stays hidden when wheels rest on stock baseline',
        );
        for (final label in const <String>[
          StringConstants.splitToneShadowHueLabel,
          StringConstants.splitToneShadowSaturationLabel,
          StringConstants.splitToneHighlightHueLabel,
          StringConstants.splitToneHighlightSaturationLabel,
        ]) {
          final dial = tester.widget<TactileDialRow>(
            find.byWidgetPredicate(
              (w) => w is TactileDialRow && w.label == label,
            ),
          );
          expect(
            dial.accentColor,
            anyOf(isNull, equals(FilmicColors.silverHalidePrimary)),
            reason: '$label must not inject saturated HSV needle tinting',
          );
        }

        // Modifying a wheel away from baseline reveals the Reset action.
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SingleChildScrollView(
                child: SizedBox(
                  width: _unfoldedViewport.width * 0.5,
                  child: SplitToningPanel(
                    recipe: chromePreset.recipe.copyWith(
                      splitShadowSaturation: _testLayerRadius,
                    ),
                    baselineRecipe: chromePreset.recipe,
                    showColorWheels: true,
                    onUpdateRecipe: (_) {},
                  ),
                ),
              ),
            ),
          ),
        );
        expect(
          find.byKey(GradingToolsKeys.colorWheelsResetButton),
          findsOneWidget,
        );

        // 6. Compact CROSS PROCESS short labels preserve full accessibility label keys.
        expect(CrossProcessMode.e6InC41.shortLabel, equals('XPro Slide'));
        expect(CrossProcessMode.c41InE6.shortLabel, equals('XPro Neg'));
      },
    );

    testWidgets(
      'Side-dock fast resize fling above minWidth narrows without dismissing, past-minWidth drag dismisses, and left-docked Overlay clears sidebar',
      (tester) async {
        addTearDown(tester.view.reset);
        const widenDragDx = -180.0;
        const fastNarrowDragDx = 120.0;
        const fastFlingVelocity = 1400.0;
        const dismissPastMinDragDx = 320.0;

        final container = createTestContainer();
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl
          ..setTabletShutterPlacement(TabletShutterPlacement.rightSide)
          ..selectWorkspace(WorkspaceTab.filmLab);
        await _pumpFilmLab(tester, container, viewport: _desktopViewport);

        final sideDockFinder = find.descendant(
          of: find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        final handleFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        final initialWidth = tester.getSize(sideDockFinder).width;

        // Widen dock near 500dp so a fast narrow fling stays strictly above minWidth.
        await tester.drag(handleFinder, const Offset(widenDragDx, 0.0));
        await tester.pump(_settleStep);
        final widenedWidth = tester.getSize(sideDockFinder).width;
        expect(widenedWidth, greaterThan(initialWidth + 100.0));

        // Fast fling narrowing from ~500dp toward ~380dp (_sideDockDragOffset == 0)
        // must resize cleanly and NEVER dismiss Film Lab.
        await tester.fling(
          handleFinder,
          const Offset(fastNarrowDragDx, 0.0),
          fastFlingVelocity,
        );
        await tester.pump(_settleStep);
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          WorkspaceTab.filmLab,
          reason:
              'Fast resize fling while wider than minWidth must not dismiss Film Lab',
        );
        final narrowedWidth = tester.getSize(sideDockFinder).width;
        expect(narrowedWidth, lessThan(widenedWidth - 50.0));
        expect(
          narrowedWidth,
          greaterThanOrEqualTo(LayoutConstants.filmLabSideDockMinWidth - 1.0),
        );

        // Dragging past minWidth accumulates _sideDockDragOffset > 0 and dismisses cleanly.
        await tester.fling(
          handleFinder,
          const Offset(dismissPastMinDragDx, 0.0),
          fastFlingVelocity,
        );
        await tester.pump(_settleStep);
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          WorkspaceTab.viewfinder,
          reason: 'Dragging past minWidth must still dismiss Film Lab',
        );

        // Left-docked Overlay mode must propagate symmetric overlayLeftInset.
        ctrl
          ..setTabletShutterPlacement(TabletShutterPlacement.leftSide)
          ..selectWorkspace(WorkspaceTab.filmLab);
        await _pumpFilmLab(tester, container, viewport: _desktopViewport);
        final overlayToggle = find.byKey(
          S92UiPolishKeys.filmLabSideDockOverlayToggle,
        );
        expect(overlayToggle, findsOneWidget);
        await tester.tap(overlayToggle);
        await tester.pump(_settleStep);
        final previewStack = tester.widget<FilmLabWorkspacePreviewStack>(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        expect(previewStack.overlayLeftInset, greaterThan(200.0));
        expect(previewStack.overlayRightInset, equals(0.0));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'portrait Film Lab top sheet drag handle exposes resizeUpDown mouse cursor',
      (WidgetTester tester) async {
        final container = createTestContainer();
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.filmLab);
        await _pumpFilmLab(tester, container, viewport: _portraitPhoneViewport);

        final handleFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        expect(handleFinder, findsOneWidget);
        final mouseRegion = tester.widget<MouseRegion>(
          find
              .ancestor(of: handleFinder, matching: find.byType(MouseRegion))
              .first,
        );
        expect(mouseRegion.cursor, equals(SystemMouseCursors.resizeUpDown));
      },
    );
  });
}
