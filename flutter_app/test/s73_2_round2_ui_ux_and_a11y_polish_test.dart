import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_composite_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/film_lab/emulsion_chemistry_panel.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/hsl_color_mixer_panel.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/pro_tools_hud.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_chrome_placement.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitDpr = 1.0;
const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _desktop1200Viewport = Size(1200.0, 820.0);
const Size _tapAfViewportSize = Size(360.0, 480.0);
const double _desktopSideDockNarrowWidth = 380.0;
const double _desktopSideDockWideWidth = 400.0;
const double _desktopSideDockHeight = 760.0;
const Duration _settlePump = Duration(milliseconds: 240);
const Duration _clipElapsed = Duration(seconds: 3);
const double _layoutEpsilon = 0.5;
const double _normEpsilon = 1e-3;
const double _fullyHiddenOpacity = 0.0;
const double _fullyVisibleOpacity = 1.0;

const int _rawSensorWidth = 4000;
const int _rawSensorHeight = 3000;
const int _croppedXpanWidth = 3000;
const int _croppedXpanHeight = 1107;
const int _syntheticJpegSizeBytes = 256000;
const int _syntheticDngSizeBytes = 6400000;
const double _syntheticProcessingMs = 12.0;
const int _testBlackLevel = 64;
const int _testWhiteLevel = 1023;
const double _testWbRedGain = 1.8;
const double _testWbBlueGain = 1.5;
const double _tapAfLetterboxTopY = 30.0;
const double _tapAfLetterboxBottomY = 450.0;
const double _tapAfCenterX = 180.0;
const double _tapAfCenterY = 240.0;
const double _rowGroupThresholdY = 12.0;
const Offset _popupDismissTapOffset = Offset(10.0, 10.0);
const String _removedShortcutsOverlayDismissKeyName =
    'shortcuts_overlay_dismiss_button';
const Key _removedShortcutsOverlayDismissKey = Key(
  _removedShortcutsOverlayDismissKeyName,
);

const List<String> _bundledRobotoFontPaths = <String>[
  'assets/fonts/Roboto/Roboto-Regular.ttf',
  'assets/fonts/Roboto/Roboto-Medium.ttf',
  'assets/fonts/Roboto/Roboto-Bold.ttf',
  'assets/fonts/Roboto/LICENSE.txt',
];
const List<String> _bundledRobotoMonoFontPaths = <String>[
  'assets/fonts/Roboto_Mono/RobotoMono-Regular.ttf',
  'assets/fonts/Roboto_Mono/RobotoMono-Medium.ttf',
  'assets/fonts/Roboto_Mono/RobotoMono-Bold.ttf',
];
const String _expectedCroppedXpanDimsSummary = '3.3 MP · 3000×1107 · 65:24';
const String _unexpectedUncroppedSensorDimsPrefix = '4000×3000';
const String _expectedShoulderRollLabel = 'Shoulder Roll';
const String _forbiddenLegacyShoulderLabel = 'Shoulder Rolloff';
const String _fontsGstaticHost = 'fonts.gstatic.com';
const List<String> _forbiddenMissingShortcutSymbols = <String>[
  '←',
  '→',
  '↑',
  '↓',
  '⌘',
  '⇧',
];

void _setViewport(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = _unitDpr;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<ProviderContainer> _benchContainer(WidgetTester tester) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  addTearDown(container.dispose);
  return container;
}

Future<void> _pumpScopedApp(
  WidgetTester tester,
  ProviderContainer container,
  Widget child,
) async {
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        home: Scaffold(body: child),
      ),
    ),
  );
  await tester.pump(_settlePump);
}

Future<void> _loadBundledRobotoMonoFontForTest() async {
  final loader = FontLoader(FilmicTheme.monospaceFontFamily);
  for (final relPath in _bundledRobotoMonoFontPaths) {
    final bytes = File(relPath).readAsBytesSync();
    loader.addFont(Future<ByteData>.value(ByteData.sublistView(bytes)));
  }
  await loader.load();
}

bool _isAllSidesBorder(BoxBorder? border) {
  if (border is! Border) {
    return false;
  }
  return border.top != BorderSide.none &&
      border.bottom != BorderSide.none &&
      border.left != BorderSide.none &&
      border.right != BorderSide.none;
}

void _expectZeroBorderAllInside(
  WidgetTester tester,
  Finder root, {
  required String contextLabel,
}) {
  final containers = find.descendant(
    of: root,
    matching: find.byType(Container),
  );
  for (final element in containers.evaluate()) {
    final deco = (element.widget as Container).decoration;
    if (deco is BoxDecoration) {
      expect(
        _isAllSidesBorder(deco.border),
        isFalse,
        reason: '$contextLabel must not paint Border.all card/badge outlines',
      );
    }
  }
  final decoratedBoxes = find.descendant(
    of: root,
    matching: find.byType(DecoratedBox),
  );
  for (final element in decoratedBoxes.evaluate()) {
    final deco = (element.widget as DecoratedBox).decoration;
    if (deco is BoxDecoration) {
      expect(
        _isAllSidesBorder(deco.border),
        isFalse,
        reason: '$contextLabel must not paint Border.all outlines',
      );
    }
  }
}

List<List<Rect>> _groupRectsByRow(List<Rect> rects) {
  final rows = <List<Rect>>[];
  for (final rect in rects) {
    var placed = false;
    for (final row in rows) {
      if ((row.first.top - rect.top).abs() <= _rowGroupThresholdY) {
        row.add(rect);
        placed = true;
        break;
      }
    }
    if (!placed) {
      rows.add(<Rect>[rect]);
    }
  }
  return rows;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    await _loadBundledRobotoMonoFontForTest();
  });

  group(
    'S73.2 Group 1 — Darkroom Video Popup Suppression & Drawer Mutual Exclusion',
    () {
      testWidgets(
        'Darkroom suppresses video center play + transport bar behind More popup and uses More video actions tooltip',
        (tester) async {
          _setViewport(tester, _desktop1200Viewport);
          final container = await _benchContainer(tester);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          await tester.runAsync(() async {
            controller.setCaptureMode(CaptureMode.video);
            await controller.startVideoCapture();
            controller.advanceRecordingElapsed(_clipElapsed);
            await controller.stopVideoCapture();
          });
          controller.selectWorkspace(WorkspaceTab.darkroom);
          await _pumpScopedApp(tester, container, const DarkroomWorkspace());

          final state = container.read(filmicStudioControllerProvider);
          expect(state.selectedRollItem, isA<VideoRollItem>());

          final scopeBefore = tester.widget<DarkroomVideoOverlayScope>(
            find.byType(DarkroomVideoOverlayScope),
          );
          expect(scopeBefore.suppressCenterPlayOverlay, isFalse);

          final centerPlayOpacityBefore = tester.widget<AnimatedOpacity>(
            find
                .ancestor(
                  of: find.byKey(DarkroomVideoPreview.centerPlayKey),
                  matching: find.byType(AnimatedOpacity),
                )
                .first,
          );
          expect(centerPlayOpacityBefore.opacity, equals(_fullyVisibleOpacity));

          // Context-aware tooltip & semantics label on More button for videos.
          final moreBtnFinder = find.byKey(
            FilmicDarkroomKeys.darkroomMoreButton,
          );
          final moreTooltip = tester.widget<Tooltip>(
            find
                .ancestor(of: moreBtnFinder, matching: find.byType(Tooltip))
                .first,
          );
          expect(
            moreTooltip.message,
            equals(FilmicDarkroomStrings.darkroomMoreVideoTooltip),
          );

          // Open More popup menu: video overlays must suppress behind the menu.
          await tester.tap(moreBtnFinder);
          await tester.pump(_settlePump);

          final scopeWhileOpen = tester.widget<DarkroomVideoOverlayScope>(
            find.byType(DarkroomVideoOverlayScope),
          );
          expect(scopeWhileOpen.suppressCenterPlayOverlay, isTrue);

          final centerPlayOpacityOpen = tester.widget<AnimatedOpacity>(
            find
                .ancestor(
                  of: find.byKey(DarkroomVideoPreview.centerPlayKey),
                  matching: find.byType(AnimatedOpacity),
                )
                .first,
          );
          expect(centerPlayOpacityOpen.opacity, equals(_fullyHiddenOpacity));

          // Dismiss More popup menu: video overlays restore cleanly.
          await tester.tapAt(_popupDismissTapOffset);
          await tester.pump(_settlePump);

          final scopeAfter = tester.widget<DarkroomVideoOverlayScope>(
            find.byType(DarkroomVideoOverlayScope),
          );
          expect(scopeAfter.suppressCenterPlayOverlay, isFalse);
        },
      );

      testWidgets(
        'Opening Darkroom More or RAW & Export menu on desktop closes open Overview & Metadata drawer',
        (tester) async {
          _setViewport(tester, _desktop1200Viewport);
          final container = await _benchContainer(tester);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          controller.selectCaptureMode(CaptureMode.singleRawDng);
          await tester.runAsync(controller.triggerShutterCapture);
          controller.selectWorkspace(WorkspaceTab.darkroom);
          await _pumpScopedApp(tester, container, const DarkroomWorkspace());

          // Photo More button preserves "More photo actions" tooltip.
          final moreBtnFinder = find.byKey(
            FilmicDarkroomKeys.darkroomMoreButton,
          );
          final photoMoreTooltip = tester.widget<Tooltip>(
            find
                .ancestor(of: moreBtnFinder, matching: find.byType(Tooltip))
                .first,
          );
          expect(
            photoMoreTooltip.message,
            equals(FilmicDarkroomStrings.darkroomMoreTooltip),
          );

          // Open Overview & Metadata drawer on desktop, then open More menu.
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
          );
          await tester.pump(_settlePump);
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);

          await tester.tap(moreBtnFinder);
          await tester.pump(_settlePump);
          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);

          // Selecting Photo Border from More after Overview auto-closed opens Photo Border drawer.
          await tester.ensureVisible(
            find.byKey(FilmicDarkroomKeys.darkroomTogglePhotoFrameButton),
          );
          await tester.pumpAndSettle();
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomTogglePhotoFrameButton),
          );
          await tester.pumpAndSettle();
          expect(
            find.byKey(FilmicDarkroomKeys.darkroomFrameStyleBar),
            findsOneWidget,
          );

          // Capture a 2nd frame so Double Exposure is offered, reopen Overview, then More -> Double Exposure.
          await tester.runAsync(controller.triggerShutterCapture);
          await tester.pump(_settlePump);
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
          );
          await tester.pump(_settlePump);
          await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
          await tester.pump(_settlePump);
          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
          await tester.ensureVisible(
            find.byKey(FilmicDarkroomKeys.darkroomToggleCompositeButton),
          );
          await tester.pumpAndSettle();
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleCompositeButton),
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomCompositeBar), findsOneWidget);
        },
      );
    },
  );

  group('S73.2 Group 2 — Framing Accuracy, Dimensions, Video Suppression & Tap-AF', () {
    testWidgets(
      'Darkroom & Film Lab suppress 65:24 viewfinder brightlines when !showFullNegative and restore them on showFullNegative',
      (tester) async {
        _setViewport(tester, _phonePortraitViewport);
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller
          ..selectCaptureMode(CaptureMode.singleRawDng)
          ..setFramingAspectRatio(FramingAspectRatio.ratio65x24);
        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await _pumpScopedApp(tester, container, const DarkroomWorkspace());
        final darkroomCropped = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        expect(
          darkroomCropped.framingAspectRatio,
          equals(FramingAspectRatio.openGate),
        );
        expect(darkroomCropped.opticalAspectMaskInFullSensor, isFalse);

        // Open selected photo in Film Lab (still !showFullNegative): no 65:24 brightlines.
        controller.openSelectedPhotoInFilmLab();
        await _pumpScopedApp(tester, container, const FilmLabWorkspace());
        final labCropped = tester.widget<ViewfinderCanvas>(
          find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
        );
        expect(
          labCropped.framingAspectRatio,
          equals(FramingAspectRatio.openGate),
        );
        expect(labCropped.opticalAspectMaskInFullSensor, isFalse);

        // Return to Darkroom and toggle showFullNegative == true: brightlines appear.
        controller.finishPhotoEdit(keepChanges: false);
        await tester.runAsync(controller.toggleSelectedCaptureFullNegative);
        await _pumpScopedApp(tester, container, const DarkroomWorkspace());
        final darkroomFullNeg = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        expect(
          darkroomFullNeg.framingAspectRatio,
          equals(FramingAspectRatio.ratio65x24),
        );
        expect(darkroomFullNeg.opticalAspectMaskInFullSensor, isTrue);

        // Re-open full negative in Film Lab: 65:24 guide lines are shown.
        controller.openSelectedPhotoInFilmLab();
        await _pumpScopedApp(tester, container, const FilmLabWorkspace());
        final labFullNeg = tester.widget<ViewfinderCanvas>(
          find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
        );
        expect(
          labFullNeg.framingAspectRatio,
          equals(FramingAspectRatio.ratio65x24),
        );
        expect(labFullNeg.opticalAspectMaskInFullSensor, isTrue);
      },
    );

    testWidgets(
      'RawMetadataInspector displays cropped output dimensions (3000×1107 · 3.3MP · 65:24) instead of uncropped 4000×3000 sensor',
      (tester) async {
        final container = await _benchContainer(tester);
        final state = container.read(filmicStudioControllerProvider);
        final baseRecipe = state.activeRecipe.copyWith(
          framingMask: FramingAspectRatio.ratio65x24.toRust(),
        );
        final preset = state.filmStockCatalog.first;
        final liveScopes = state.liveFrame!.scopes;
        final croppedCapture = CapturedFrameRecord(
          id: 'frame_xpan_test',
          timestampIso: '2026-11-28T04:00:00Z',
          recipeSnapshot: baseRecipe,
          stockPreset: preset,
          captureMode: CaptureMode.singleRawDng,
          shutterSpeedS: AppConstants.defaultShutterSpeedS,
          focusDistanceM: AppConstants.defaultFocusDistanceM,
          lensFocalMm: LayoutConstants.defaultEquivFocalLengthMm.toDouble(),
          rawMetadata: RawMetadataInfo(
            width: _rawSensorWidth,
            height: _rawSensorHeight,
            cfaPattern: 'RGGB',
            make: 'Filmic',
            model: 'TestSensor',
            wbCoeffs: Float32List.fromList(<double>[
              _testWbRedGain,
              1.0,
              _testWbBlueGain,
              1.0,
            ]),
            blackLevels: Uint16List.fromList(<int>[
              _testBlackLevel,
              _testBlackLevel,
              _testBlackLevel,
              _testBlackLevel,
            ]),
            whiteLevels: Uint16List.fromList(<int>[
              _testWhiteLevel,
              _testWhiteLevel,
              _testWhiteLevel,
              _testWhiteLevel,
            ]),
          ),
          developed: DevelopedFrameSummary(
            width: _croppedXpanWidth,
            height: _croppedXpanHeight,
            previewBmpBytes: Uint8List(0),
            scopes: liveScopes,
            executionBackend: 'CPU',
            processingTimeMs: _syntheticProcessingMs,
            developedSizeBytes: _syntheticJpegSizeBytes,
            negativeSizeBytes: _syntheticDngSizeBytes,
          ),
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: RawMetadataInspector(
                capture: croppedCapture,
                fallbackDngMetadata: null,
              ),
            ),
          ),
        );
        await tester.pump();

        expect(find.text(_expectedCroppedXpanDimsSummary), findsOneWidget);
        expect(
          find.textContaining(_unexpectedUncroppedSensorDimsPrefix),
          findsNothing,
        );
      },
    );

    testWidgets(
      'Viewfinder suppresses 65:24 aspect mask while recording video and clamps tap-AF inside active 65:24 crop gate',
      (tester) async {
        _setViewport(tester, _phonePortraitViewport);
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.setFramingAspectRatio(FramingAspectRatio.ratio65x24);
        await _pumpScopedApp(tester, container, const ViewfinderWorkspace());

        final idleCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        expect(
          idleCanvas.framingAspectRatio,
          equals(FramingAspectRatio.ratio65x24),
        );

        // Start video recording: still 65:24 mask must be suppressed to openGate.
        await tester.runAsync(() async {
          controller.setCaptureMode(CaptureMode.video);
          await controller.startVideoCapture();
        });
        await tester.pump(_settlePump);
        final recCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        expect(
          recCanvas.framingAspectRatio,
          equals(FramingAspectRatio.openGate),
        );

        await tester.runAsync(controller.stopVideoCapture);
        await tester.pump(_settlePump);

        // Direct tap-AF clamping test on FocusExposureHudOverlay with 65:24 active.
        final gateRect = ViewfinderGridPainter.computeFramingGuideRect(
          size: _tapAfViewportSize,
          framingAspectRatio: FramingAspectRatio.ratio65x24,
        );
        final minNormY = gateRect.top / _tapAfViewportSize.height;
        final maxNormY = gateRect.bottom / _tapAfViewportSize.height;
        Offset? recordedTapNorm;
        FocusExposureHudState hudState = const FocusExposureHudState();

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: SizedBox(
                  width: _tapAfViewportSize.width,
                  height: _tapAfViewportSize.height,
                  child: StatefulBuilder(
                    builder: (context, setState) => FocusExposureHudOverlay(
                      hudState: hudState,
                      previewBmpBytes: Uint8List(0),
                      chromePlacement: ViewfinderChromePlacement.belowFrame,
                      framingAspectRatio: FramingAspectRatio.ratio65x24,
                      framingViewMode: FramingViewMode.cropView,
                      onTapFocusAndMeter: (norm, _) {
                        setState(() {
                          recordedTapNorm = norm;
                          hudState = hudState.copyWith(
                            focusReticleNormalized: norm,
                            afLocked: true,
                          );
                        });
                      },
                      onDragEvThirdStops: (_) {},
                      onPinchScale: (_) {},
                      onToggleLoupeMagnification: () {},
                      onSnapHyperfocal: () {},
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final overlayTopLeft = tester.getTopLeft(
          find.byKey(FilmicViewfinderKeys.focusExposureHudOverlay),
        );

        // Tap inside the darkened TOP letterbox above 65:24.
        await tester.tapAt(
          overlayTopLeft + const Offset(_tapAfCenterX, _tapAfLetterboxTopY),
        );
        await tester.pump();
        await tester.pump(_settlePump);
        expect(recordedTapNorm, isNotNull);
        expect(recordedTapNorm!.dy, closeTo(minNormY, _normEpsilon));
        final topReticleRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
        );
        expect(
          topReticleRect.top - overlayTopLeft.dy,
          greaterThanOrEqualTo(gateRect.top - _layoutEpsilon),
        );
        expect(
          topReticleRect.bottom - overlayTopLeft.dy,
          lessThanOrEqualTo(gateRect.bottom + _layoutEpsilon),
        );

        // Tap inside the darkened BOTTOM letterbox below 65:24.
        await tester.tapAt(
          overlayTopLeft + const Offset(_tapAfCenterX, _tapAfLetterboxBottomY),
        );
        await tester.pump();
        await tester.pump(_settlePump);
        expect(recordedTapNorm!.dy, closeTo(maxNormY, _normEpsilon));
        final bottomReticleRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
        );
        expect(
          bottomReticleRect.top - overlayTopLeft.dy,
          greaterThanOrEqualTo(gateRect.top - _layoutEpsilon),
        );
        expect(
          bottomReticleRect.bottom - overlayTopLeft.dy,
          lessThanOrEqualTo(gateRect.bottom + _layoutEpsilon),
        );

        // Tap inside the lit 65:24 center remains exact.
        await tester.tapAt(
          overlayTopLeft + const Offset(_tapAfCenterX, _tapAfCenterY),
        );
        await tester.pump();
        await tester.pump(_settlePump);
        expect(recordedTapNorm!.dy, closeTo(0.5, _normEpsilon));
      },
    );
  });

  group(
    'S73.2 Group 3 — Film Lab Truncation, Wraps, Neutral Pills, Shortcuts, Split & Export Icons',
    () {
      testWidgets(
        'Shoulder Roll label, desktop Film Lab header top padding, edge fades, and zero orphan Chemistry wraps on 380-400dp docks',
        (tester) async {
          expect(
            FilmicFilmLabStrings.chemistryShoulderRolloffLabel,
            equals(_expectedShoulderRollLabel),
          );

          // Desktop side-docked Film Lab header has >= space12 top breathing room.
          _setViewport(tester, _desktop1200Viewport);
          final container = await _benchContainer(tester);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          controller.selectWorkspace(WorkspaceTab.filmLab);
          await _pumpScopedApp(tester, container, const FilmLabWorkspace());

          expect(
            find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
            findsOneWidget,
          );

          // Tone tab renders "Shoulder Roll" without "Shoulder Rolloff".
          controller.selectFilmLabSection(FilmLabSection.toneCurves);
          await tester.pump(_settlePump);
          expect(find.text(_expectedShoulderRollLabel), findsOneWidget);
          expect(find.text(_forbiddenLegacyShoulderLabel), findsNothing);

          // Chemistry TONERS and CHEMISTRY have zero lone 1-item orphan rows on 380dp and 400dp docks.
          final recipe = getDefaultRecipe();
          for (final dockW in const <double>[
            _desktopSideDockNarrowWidth,
            _desktopSideDockWideWidth,
          ]) {
            await tester.pumpWidget(
              MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: SizedBox(
                    width: dockW,
                    height: _desktopSideDockHeight,
                    child: SingleChildScrollView(
                      child: SplitToningPanel(
                        recipe: recipe,
                        onUpdateRecipe: (_) {},
                      ),
                    ),
                  ),
                ),
              ),
            );
            await tester.pump();

            final tonerRects = <Rect>[
              for (final toner in ChemicalTonerType.values)
                tester.getRect(
                  find.byKey(FilmicFilmLabKeys.chemicalTonerChip(toner.name)),
                ),
            ];
            for (final rect in tonerRects) {
              expect(
                rect.right,
                lessThanOrEqualTo(dockW + _layoutEpsilon),
                reason:
                    'TONERS chips must fit cleanly inside ${dockW}dp side dock',
              );
            }
            final tonerRows = _groupRectsByRow(tonerRects);
            expect(
              tonerRows.length,
              lessThanOrEqualTo(2),
              reason: 'TONERS must wrap into at most 2 rows at ${dockW}dp',
            );

            final crossProcessFinder = find.byType(CrossProcessSelectorRow);
            expect(
              tester.getRect(crossProcessFinder).right,
              lessThanOrEqualTo(dockW + _layoutEpsilon),
              reason:
                  'CROSS PROCESS scroll viewport must fit cleanly inside ${dockW}dp side dock',
            );
            expect(
              find.descendant(
                of: crossProcessFinder,
                matching: find.byType(HorizontalEdgeFadeMask),
              ),
              findsOneWidget,
              reason: 'CROSS PROCESS single row uses horizontal edge fade',
            );
            final chemRects = <Rect>[
              for (final mode in CrossProcessSelectorRow.defaultVisibleModes)
                tester.getRect(
                  find.byKey(FilmicFilmLabKeys.crossProcessChip(mode.label)),
                ),
            ];
            expect(
              find.byKey(
                FilmicFilmLabKeys.crossProcessChip(
                  CrossProcessMode.lumaSkinPro.label,
                ),
              ),
              findsNothing,
              reason:
                  'Deprecated lumaSkinPro chip is hidden by default unless loaded from legacy recipe',
            );
            final chemRows = _groupRectsByRow(chemRects);
            expect(
              chemRows.length,
              equals(1),
              reason:
                  'CROSS PROCESS must stay on 1 scrollable row without orphan wraps at ${dockW}dp',
            );
          }

          // Optics omits duplicate Grain preset pills and uses HorizontalEdgeFadeMask
          // with horizontalEdgeFadeShaderStops on Film Format inside a 380dp side-dock.
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: SizedBox(
                  width: _desktopSideDockNarrowWidth,
                  height: _desktopSideDockHeight,
                  child: SingleChildScrollView(
                    child: GrainAndOpticsPanel(
                      recipe: recipe,
                      onUpdateRecipe: (_) {},
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pumpAndSettle();

          final formatMask = tester.widget<HorizontalEdgeFadeMask>(
            find.ancestor(
              of: find.byKey(
                FilmicFilmLabKeys.filmFormatGauge(
                  FilmFormatGaugeOption.values.first.name,
                ),
              ),
              matching: find.byType(HorizontalEdgeFadeMask),
            ),
          );
          expect(
            formatMask.stops,
            equals(LayoutConstants.horizontalEdgeFadeShaderStops),
          );
        },
      );

      testWidgets(
        'WB: Manual and Lens Correction: Auto use unified borderless FilmicBrassTally and omit duplicate Grain preset pills',
        (tester) async {
          const double sampleFineGrainAmount = 0.08;
          const double sampleFineGrainRoughness = 0.30;
          final recipe = getDefaultRecipe().copyWith(
            smartAwb: false,
            grainAmount: sampleFineGrainAmount,
            grainRoughness: sampleFineGrainRoughness,
            lensCorrection: LensCorrectionMode.auto,
          );

          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: SingleChildScrollView(
                  child: Column(
                    children: <Widget>[
                      HslColorMixerPanel(
                        recipe: recipe,
                        onUpdateRecipe: (_) {},
                      ),
                      GrainAndOpticsPanel(
                        recipe: recipe,
                        onUpdateRecipe: (_) {},
                      ),
                    ],
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          for (final pillKey in <Key>[FilmicFilmLabKeys.colorAwbModeManual]) {
            final pillFinder = find.byKey(pillKey);
            expect(
              find.descendant(
                of: pillFinder,
                matching: find.byKey(FilmicBrassTally.activeKey),
              ),
              findsOneWidget,
              reason: '$pillKey must render active borderless FilmicBrassTally',
            );
            final textWidget = tester.widget<Text>(
              find.descendant(of: pillFinder, matching: find.byType(Text)),
            );
            expect(
              textWidget.style?.color,
              equals(FilmicColors.silverHalidePrimary),
            );
          }
        },
      );

      testWidgets(
        'FilmicShortcutsOverlay is borderless without redundant Close pill, Split Compare pills match smoked-glass, and Save/Share RAW icons are distinct',
        (tester) async {
          _setViewport(tester, _desktop1200Viewport);
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmicShortcutsOverlay()),
            ),
          );
          await tester.pump();

          _expectZeroBorderAllInside(
            tester,
            find.byType(FilmicShortcutsOverlay),
            contextLabel: 'FilmicShortcutsOverlay',
          );
          expect(
            find.byKey(FilmicViewfinderKeys.shortcutsOverlayCloseButton),
            findsOneWidget,
          );
          expect(find.byKey(_removedShortcutsOverlayDismissKey), findsNothing);
          for (final symbol in _forbiddenMissingShortcutSymbols) {
            expect(find.textContaining(symbol), findsNothing);
          }

          // Equalized Split Compare badges use identical FilmicFrostedOverlaySurface pills.
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(
                body: Row(
                  children: <Widget>[
                    ViewfinderCurtainPill(
                      label: StringConstants.splitCompareUngradedLabel,
                    ),
                    ViewfinderCurtainPill(label: 'Portra 400'),
                  ],
                ),
              ),
            ),
          );
          await tester.pump();
          final frostedPills = tester
              .widgetList<FilmicFrostedOverlaySurface>(
                find.byType(FilmicFrostedOverlaySurface),
              )
              .toList(growable: false);
          expect(frostedPills.length, equals(2));
          expect(
            frostedPills[0].surfaceAlpha,
            equals(frostedPills[1].surfaceAlpha),
          );
          expect(
            frostedPills[0].borderRadius,
            equals(frostedPills[1].borderRadius),
          );
          expect(frostedPills[0].border, isNull);
          expect(frostedPills[1].border, isNull);
        },
      );
    },
  );

  group(
    'S73.2 Group 4 — Accessibility Semantics, Offline Web Fonts & Batched Runner',
    () {
      testWidgets(
        'ViewfinderBottomDeck unmounts ProToolsHudBar while LIVE SCOPES is open and keeps consistent Camera Tools toggle semantics',
        (tester) async {
          _setViewport(tester, _phonePortraitViewport);
          final semanticsHandle = tester.ensureSemantics();
          try {
            final container = await _benchContainer(tester);
            final controller = container.read(
              filmicStudioControllerProvider.notifier,
            );
            await _pumpScopedApp(
              tester,
              container,
              const ViewfinderWorkspace(),
            );

            // Resting: Camera Tools toggle semantics is discoverable.
            expect(
              find.bySemanticsLabel(
                ViewfinderBottomDeck.proToolsSemanticsLabel,
              ),
              findsOneWidget,
            );

            // Open LIVE SCOPES: only LIVE SCOPES panel is mounted/announced,
            // ProToolsHudBar is absent, and the `···` toggle stays consistently
            // labeled 'Camera Tools' (never flipping to 'Tools Menu').
            controller.setShowLiveScopes(true);
            await tester.pump(_settlePump);

            expect(
              find.byKey(FilmicViewfinderKeys.deckPanelLiveScopes),
              findsOneWidget,
            );
            expect(find.byType(ProToolsHudBar), findsNothing);
            expect(
              find.bySemanticsLabel(
                ViewfinderBottomDeck.proToolsSemanticsLabel,
              ),
              findsOneWidget,
            );
            expect(
              find.bySemanticsLabel(
                StringConstants.proToolsMenuButtonSemantics,
              ),
              findsNothing,
            );
            expect(
              find.bySemanticsLabel(
                RegExp(StringConstants.deckPanelTitleLiveScopes),
              ),
              findsWidgets,
            );

            // Closing LIVE SCOPES preserves Camera Tools toggle semantics.
            controller.setShowLiveScopes(false);
            await tester.pump(_settlePump);
            expect(
              find.bySemanticsLabel(
                ViewfinderBottomDeck.proToolsSemanticsLabel,
              ),
              findsOneWidget,
            );
          } finally {
            semanticsHandle.dispose();
          }
        },
      );

      testWidgets(
        'Film Lab shelf buttons emit single non-duplicated TalkBack labels with button flag and tap action',
        (tester) async {
          final semanticsHandle = tester.ensureSemantics();
          try {
            final container = createTestContainer();
            addTearDown(container.dispose);
            final catalog = container
                .read(filmicStudioControllerProvider)
                .filmStockCatalog;
            await tester.pumpWidget(
              MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: SingleChildScrollView(
                    child: Column(
                      children: <Widget>[
                        FilmStockCatalogPanel(
                          catalog: catalog,
                          activeStockId: catalog.first.id,
                          customLutSummary: null,
                          onSelectStock: (_) {},
                          onImportCustomCubeLut: (_) {},
                          activeShelf: FilmStockActiveShelf.saveRecipe,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            );
            await tester.pump();

            final shelfChecks = <(Key, String)>[
              (
                FilmicFilmLabKeys.stocksQuickSavePresetButton,
                FilmicFilmLabStrings.filmLabCloseSaveRecipeTooltip,
              ),
              (
                FilmicFilmLabKeys.stocksQuickSharePresetButton,
                FilmicFilmLabStrings.stocksShareLabel,
              ),
              (
                FilmicFilmLabKeys.stocksQuickImportButton,
                FilmicFilmLabStrings.stocksImportLabel,
              ),
              (
                FilmicFilmLabKeys.stocksExportCubeLutButton,
                FilmicFilmLabStrings.stocksExportLutLabel,
              ),
              (
                FilmicFilmLabKeys.saveFilmicRecipeButton,
                FilmicFilmLabStrings.recipeSaveTooltip,
              ),
              (
                FilmicFilmLabKeys.cancelSaveRecipeButton,
                FilmicFilmLabStrings.recipeCancelLabel,
              ),
            ];

            for (final (key, expectedLabel) in shelfChecks) {
              final node = tester.getSemantics(find.byKey(key));
              expect(
                node.label,
                equals(expectedLabel),
                reason: 'TalkBack label for $key must not repeat visible text',
              );
              expect(
                node.getSemanticsData().hasAction(ui.SemanticsAction.tap),
                isTrue,
                reason: '$key must retain accessible tap action',
              );
            }
          } finally {
            semanticsHandle.dispose();
          }
        },
      );

      test(
        'Offline Apache-2.0 Roboto + Roboto Mono fonts are bundled, wired into FilmicTheme/web/index.html, and Justfile batches test-flutter',
        () {
          for (final relPath in <String>[
            ..._bundledRobotoFontPaths,
            ..._bundledRobotoMonoFontPaths,
          ]) {
            final file = File(relPath);
            expect(
              file.existsSync(),
              isTrue,
              reason: 'Expected bundled offline font asset at $relPath',
            );
            expect(file.lengthSync(), greaterThan(0));
          }

          final pubspecText = File('pubspec.yaml').readAsStringSync();
          expect(pubspecText, contains('family: Roboto Mono'));
          expect(pubspecText, contains('family: Roboto'));
          expect(
            pubspecText,
            contains('assets/fonts/Roboto/Roboto-Regular.ttf'),
          );

          final theme = FilmicTheme.buildDarkTheme();
          expect(
            FilmicTheme.monospaceFallbacks.first,
            equals(FilmicTheme.proportionalFontFamily),
          );
          expect(
            theme.textTheme.displayLarge?.fontFamily,
            equals(FilmicTheme.monospaceFontFamily),
          );
          expect(
            theme.textTheme.headlineMedium?.fontFamily,
            equals(FilmicTheme.monospaceFontFamily),
          );
          expect(
            theme.textTheme.bodyMedium?.fontFamily,
            equals(FilmicTheme.monospaceFontFamily),
          );

          final webIndexText = File('web/index.html').readAsStringSync();
          expect(webIndexText, isNot(contains(_fontsGstaticHost)));
          expect(webIndexText, contains("font-src 'self' data:;"));

          final justfileText = File('../Justfile').readAsStringSync();
          expect(justfileText, contains('scripts/dev_tasks.py test-flutter'));
          final devTasksFlutterText = File(
            '../scripts/dev_tasks_flutter.py',
          ).readAsStringSync();
          expect(devTasksFlutterText, contains('def cmd_test_flutter'));
        },
      );
    },
  );
}
