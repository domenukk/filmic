import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/constants/s91_lut_and_spectral_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_colors.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet_widgets.dart';
import 'package:filmic/src/features/film_lab/emulsion_chemistry_panel.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/film_lab/pro_lut_export_sheet.dart';
import 'package:filmic/src/features/viewfinder/capture_format_menu.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _tabletopPortraitFoldable = Size(600.0, 900.0);
const Size _tabletopLandscapeFoldable = Size(841.0, 701.0);
const Size _bookPortraitFoldable = Size(626.0, 890.0);
const Size _phonePortraitViewport = Size(390.0, 844.0);
const Rect _portraitHorizontalCrease = Rect.fromLTWH(0.0, 440.0, 600.0, 20.0);
const Rect _landscapeHorizontalCrease = Rect.fromLTWH(0.0, 340.0, 841.0, 20.0);
const Rect _portraitVerticalCrease = Rect.fromLTWH(305.0, 0.0, 16.0, 890.0);
const Duration _settleDuration = Duration(milliseconds: 220);
const double _expectedEdgeFadeLeftStop = 0.22;
const double _expectedEdgeFadeRightStop = 0.78;
const double _floatEpsilon = 1e-4;
const int _rasterCanvasPx = 48;
const double _renderIconSize = 28.0;
const int _minLitIconPixels = 20;
const int _litChannelThreshold = 16;
const String _sampleSavedPresetFileName = 's94-custom-look.filmic';
const String _sampleSavedPresetName = 'S94 Custom Look';
const String _sampleFrameId = 's94-frame-001';
const String _sampleFrameCaption = '01 · 35mm';

void _setViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

class _FixedDisplayPostureNotifier extends DisplayPostureNotifier {
  _FixedDisplayPostureNotifier(this._fixed);

  final DisplayPosture _fixed;

  @override
  DisplayPosture build() => _fixed;
}

Future<ProviderContainer> _pumpWorkspaceWithPosture(
  WidgetTester tester, {
  required Size viewport,
  required Widget child,
  DisplayPosture? nativePosture,
  bool captureSampleFrame = false,
}) async {
  _setViewport(tester, viewport);
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer(
      extraOverrides: nativePosture == null
          ? const <Override>[]
          : <Override>[
              displayPostureProvider.overrideWith(
                () => _FixedDisplayPostureNotifier(nativePosture),
              ),
            ],
    );
    await selectCalibrationBench(container);
    if (captureSampleFrame) {
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      await ctrl.triggerShutterCapture();
      await ctrl.waitForPendingCaptureFlushes();
    }
  });
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        home: Scaffold(body: child),
      ),
    ),
  );
  await tester.pump(_settleDuration);
  return container;
}

Future<Uint8List> _rasterizeIcon(WidgetTester tester, Widget icon) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(
              width: _rasterCanvasPx.toDouble(),
              height: _rasterCanvasPx.toDouble(),
              child: Center(child: icon),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  final boundary =
      boundaryKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  late final Uint8List rgba;
  await tester.runAsync(() async {
    final img = await boundary.toImage(pixelRatio: 1.0);
    final bd = await img.toByteData(format: ui.ImageByteFormat.rawRgba);
    img.dispose();
    rgba = bd!.buffer.asUint8List();
  });
  return rgba;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Wave S94 — Viewfinder, Film Lab & Darkroom UI/UX Polish', () {
    testWidgets(
      '1. Darkroom Tabletop & Book split thread centerInAvailableBounds=true so portrait hero photo avoids double 116dp bottom clearance',
      (tester) async {
        // Tabletop portrait viewport where Expanded above bottomControls is portrait-ish
        // (600 x ~790), so double-subtracting portraitStageDarkroomBottomClearance would shrink it.
        await _pumpWorkspaceWithPosture(
          tester,
          viewport: _tabletopPortraitFoldable,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            hingeAngleDegrees: 110.0,
            divisionRects: <Rect>[_portraitHorizontalCrease],
            isFoldableDevice: true,
          ),
          captureSampleFrame: true,
          child: const DarkroomWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomTabletopLayout),
          findsOneWidget,
        );

        final stageFinder = find.byType(StudioStagePositionedFrame);
        expect(stageFinder, findsOneWidget);
        final stageFrame = tester.widget<StudioStagePositionedFrame>(
          stageFinder,
        );
        expect(stageFrame.centerInAvailableBounds, isTrue);

        final stageBoxSize = tester.getSize(stageFinder);
        final solvedDoubleSubtracted = StudioStageGeometry.solve(
          stageBoxSize,
        ).sensorStageRect;
        final resolvedHeroRect = stageFrame.resolveStageRect(
          BoxConstraints.tight(stageBoxSize),
        );
        expect(
          resolvedHeroRect.height,
          greaterThan(solvedDoubleSubtracted.height),
          reason:
              'Tabletop hero photo stage must fill Expanded preview height instead of subtracting portraitStageDarkroomBottomClearance twice',
        );
        expect(
          resolvedHeroRect.height,
          closeTo(stageBoxSize.height, _floatEpsilon),
        );

        // Book split also sets centerInAvailableBounds=true so left page & resting hero stay maximized.
        await _pumpWorkspaceWithPosture(
          tester,
          viewport: _bookPortraitFoldable,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            hingeAngleDegrees: 115.0,
            divisionRects: <Rect>[_portraitVerticalCrease],
            isFoldableDevice: true,
          ),
          captureSampleFrame: true,
          child: const DarkroomWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomBookLayout),
          findsOneWidget,
        );
        expect(
          tester
              .widget<StudioStagePositionedFrame>(
                find.byType(StudioStagePositionedFrame),
              )
              .centerInAvailableBounds,
          isTrue,
        );
      },
    );

    testWidgets(
      '2. Film Lab B&W FILTER strip renders only on filmStocks and hslColorMixer, never on tone, chemistry, optics, or sensor',
      (tester) async {
        final container = await _pumpWorkspaceWithPosture(
          tester,
          viewport: _phonePortraitViewport,
          child: const FilmLabWorkspace(),
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.selectFilmStock(FilmStockId.classicBw);
        await tester.pump(_settleDuration);

        final stripFinder =
            find.byKey(FilmicFilmLabKeys.filmLabMonoContrastFilterStrip);

        for (final visibleSection in const <FilmLabSection>[
          FilmLabSection.filmStocks,
          FilmLabSection.hslColorMixer,
        ]) {
          ctrl.selectFilmLabSection(visibleSection);
          await tester.pump(_settleDuration);
          expect(tester.takeException(), isNull);
          expect(
            stripFinder,
            findsOneWidget,
            reason: 'B&W FILTER strip must render on ${visibleSection.name}',
          );
        }

        for (final hiddenSection in const <FilmLabSection>[
          FilmLabSection.toneCurves,
          FilmLabSection.splitToning,
          FilmLabSection.grainAndOptics,
          FilmLabSection.rawSensorPreDemosaic,
        ]) {
          ctrl.selectFilmLabSection(hiddenSection);
          await tester.pump(_settleDuration);
          expect(tester.takeException(), isNull);
          expect(
            stripFinder,
            findsNothing,
            reason: 'B&W FILTER strip must be absent on ${hiddenSection.name}',
          );
        }
      },
    );

    testWidgets(
      '3. Viewfinder Tabletop lower pane and Book right pane center decks with Alignment.center and non-reversed Book scroll',
      (tester) async {
        await _pumpWorkspaceWithPosture(
          tester,
          viewport: _tabletopLandscapeFoldable,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            hingeAngleDegrees: 105.0,
            divisionRects: <Rect>[_landscapeHorizontalCrease],
            isFoldableDevice: true,
          ),
          child: const ViewfinderWorkspace(),
        );
        expect(tester.takeException(), isNull);
        final tabletopLowerPane = find.byKey(
          FilmicViewfinderKeys.viewfinderTabletopLowerPane,
        );
        expect(tabletopLowerPane, findsOneWidget);
        final tabletopAlign = tester.widget<Align>(
          find
              .descendant(
                of: tabletopLowerPane,
                matching: find.byType(Align),
              )
              .first,
        );
        expect(tabletopAlign.alignment, equals(Alignment.center));

        await _pumpWorkspaceWithPosture(
          tester,
          viewport: _bookPortraitFoldable,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            hingeAngleDegrees: 110.0,
            divisionRects: <Rect>[_portraitVerticalCrease],
            isFoldableDevice: true,
          ),
          child: const ViewfinderWorkspace(),
        );
        expect(tester.takeException(), isNull);
        final bookRightPane = find.byKey(
          FilmicViewfinderKeys.viewfinderBookRightPane,
        );
        expect(bookRightPane, findsOneWidget);
        final bookAlign = tester.widget<Align>(
          find
              .descendant(
                of: bookRightPane,
                matching: find.byType(Align),
              )
              .first,
        );
        expect(bookAlign.alignment, equals(Alignment.center));
        final bookScrollView = tester.widget<SingleChildScrollView>(
          find
              .descendant(
                of: bookRightPane,
                matching: find.byType(SingleChildScrollView),
              )
              .first,
        );
        expect(bookScrollView.reverse, isFalse);
      },
    );

    testWidgets(
      '4. QuickFilmStockStrip displays active FilmicBrassTally without overflow at standard & compact heights and widens edge fade stops to 0.22/0.78',
      (tester) async {
        expect(
          LayoutConstants.quickStockStripEdgeFadeStops,
          equals(
            const <double>[
              0.0,
              _expectedEdgeFadeLeftStop,
              _expectedEdgeFadeRightStop,
              1.0,
            ],
          ),
        );

        final container = createTestContainer();
        addTearDown(container.dispose);
        final catalog =
            container.read(filmicStudioControllerProvider).filmStockCatalog;

        for (final stripHeight in const <double>[
          LayoutConstants.filmStockStripHeight,
          LayoutConstants.compactFilmStockStripHeight,
        ]) {
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: SizedBox(
                  width: _phonePortraitViewport.width,
                  child: QuickFilmStockStrip(
                    catalog: catalog,
                    activeStockId: FilmStockId.golden200,
                    stripHeight: stripHeight,
                    onSelectStock: (_) {},
                  ),
                ),
              ),
            ),
          );
          await tester.pump(_settleDuration);
          expect(
            tester.takeException(),
            isNull,
            reason: 'No vertical overflow at stripHeight=$stripHeight',
          );

          final activeSlug =
              catalog.firstWhere((p) => p.id == FilmStockId.golden200).slug;
          final inactiveSlug =
              catalog.firstWhere((p) => p.id == FilmStockId.standard).slug;
          final activePill = find.byKey(
            FilmicViewfinderKeys.quickStock(activeSlug),
          );
          final inactivePill = find.byKey(
            FilmicViewfinderKeys.quickStock(inactiveSlug),
          );
          final activeTally = tester.widget<FilmicBrassTally>(
            find.descendant(
              of: activePill,
              matching: find.byType(FilmicBrassTally),
            ),
          );
          final inactiveTally = tester.widget<FilmicBrassTally>(
            find.descendant(
              of: inactivePill,
              matching: find.byType(FilmicBrassTally),
            ),
          );
          expect(activeTally.isActive, isTrue);
          expect(inactiveTally.isActive, isFalse);
        }
      },
    );

    testWidgets(
      '5. MonoContrastFilterStrip and MonoContrastFilterSelectorRow render None without gold tally while Red activates gold tally',
      (tester) async {
        // Viewfinder strip: None selected -> zero active tallies.
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  MonoContrastFilterStrip(
                    activeFilter: MonoContrastGlassFilter.none,
                    onSelectFilter: (_) {},
                  ),
                  MonoContrastFilterSelectorRow(
                    selectedFilter: MonoContrastGlassFilter.none,
                    onSelectFilter: (_) {},
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();
        for (final finder in <Finder>[
          find.byType(MonoContrastFilterStrip),
          find.byType(MonoContrastFilterSelectorRow),
        ]) {
          final activeCount = find
              .descendant(of: finder, matching: find.byType(FilmicBrassTally))
              .evaluate()
              .map((e) => e.widget as FilmicBrassTally)
              .where((t) => t.isActive)
              .length;
          expect(
            activeCount,
            equals(0),
            reason: 'None must behave as isOffOption with zero gold tally',
          );
        }

        // Red selected -> active gold tally renders on Red in both strips.
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  MonoContrastFilterStrip(
                    activeFilter: MonoContrastGlassFilter.red,
                    onSelectFilter: (_) {},
                  ),
                  MonoContrastFilterSelectorRow(
                    selectedFilter: MonoContrastGlassFilter.red,
                    onSelectFilter: (_) {},
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();
        final vfRedTally = tester.widget<FilmicBrassTally>(
          find.descendant(
            of: find.byKey(
              FilmicViewfinderKeys.monoFilterChip(
                MonoContrastGlassFilter.red.name,
              ),
            ),
            matching: find.byType(FilmicBrassTally),
          ),
        );
        final labRedTally = tester.widget<FilmicBrassTally>(
          find.descendant(
            of: find.byKey(
              FilmicFilmLabKeys.filmLabMonoFilterChip(
                MonoContrastGlassFilter.red.name,
              ),
            ),
            matching: find.byType(FilmicBrassTally),
          ),
        );
        expect(vfRedTally.isActive, isTrue);
        expect(labRedTally.isActive, isTrue);
      },
    );

    testWidgets(
      '6. Resting selected ContactSheetRollCard has zero 4-sided Border.all while composite multi-select retains its highlight border, and CaptureFormatSheet unifies active still/video icon colors',
      (tester) async {
        const restingCardKey = Key('s94_resting_selected_contact_card');
        const compositeCardKey = Key('s94_composite_selected_contact_card');
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Row(
                children: <Widget>[
                  ContactSheetRollCard(
                    cardKey: restingCardKey,
                    frameId: _sampleFrameId,
                    caption: _sampleFrameCaption,
                    isSelected: true,
                    isCompositeSelected: false,
                    onTap: () {},
                    session: FilmRollSession.unloaded(),
                    previewBytes: Uint8List(0),
                    isDeveloping: false,
                  ),
                  ContactSheetRollCard(
                    cardKey: compositeCardKey,
                    frameId: _sampleFrameId,
                    caption: _sampleFrameCaption,
                    isSelected: false,
                    isCompositeSelected: true,
                    onTap: () {},
                    session: FilmRollSession.unloaded(),
                    previewBytes: Uint8List(0),
                    isDeveloping: false,
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();

        final restingContainer = tester.widget<Container>(
          find
              .descendant(
                of: find.byKey(restingCardKey),
                matching: find.byType(Container),
              )
              .first,
        );
        expect(
          (restingContainer.decoration as BoxDecoration?)?.border,
          isNull,
          reason:
              'Resting selected filmstrip frame must use brass tally + tonal fill with no Border.all',
        );

        final compositeContainer = tester.widget<Container>(
          find
              .descendant(
                of: find.byKey(compositeCardKey),
                matching: find.byType(Container),
              )
              .first,
        );
        expect(
          (compositeContainer.decoration as BoxDecoration?)?.border,
          isNotNull,
          reason:
              'Composite multi-select filmstrip frame must retain its highlight border',
        );

        // CaptureFormatSheet unified icon colors: active Video & 10-Bit Log use silverHalidePrimary just like Single.
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..setCaptureMode(CaptureMode.video);
        final videoState = container.read(filmicStudioControllerProvider);
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: CaptureFormatSheet(
                studioState: videoState,
                onSelectCaptureMode: ctrl.setCaptureMode,
                onReturnToSinglePhoto: ctrl.returnToSinglePhotoMode,
                onToggleLogRecording: ctrl.toggleLogRecording,
              ),
            ),
          ),
        );
        await tester.pump();
        final videoTileIcon = tester.widget<CinemaVideoModeVectorIcon>(
          find.descendant(
            of: find.byKey(FilmicViewfinderKeys.formatMenuModeVideo),
            matching: find.byType(CinemaVideoModeVectorIcon),
          ),
        );
        expect(videoTileIcon.color, equals(FilmicColors.silverHalidePrimary));

        ctrl.toggleLogRecording();
        final logState = container.read(filmicStudioControllerProvider);
        if (logState.canEnableLogRecording) {
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: CaptureFormatSheet(
                  studioState: logState,
                  onSelectCaptureMode: ctrl.setCaptureMode,
                  onReturnToSinglePhoto: ctrl.returnToSinglePhotoMode,
                  onToggleLogRecording: ctrl.toggleLogRecording,
                ),
              ),
            ),
          );
          await tester.pump();
          final logTileIcon = tester.widget<CinemaVideoModeVectorIcon>(
            find.descendant(
              of: find.byKey(FilmicViewfinderKeys.formatMenuLogVideo),
              matching: find.byType(CinemaVideoModeVectorIcon),
            ),
          );
          expect(logTileIcon.color, equals(FilmicColors.silverHalidePrimary));
        }
      },
    );

    testWidgets(
      '7. Film Lab Chemistry droplet icon is crisp & pairwise-distinct, Export LUT footer collapses to one button, and preset color swatches meet 44dp touch targets',
      (tester) async {
        // Pairwise distinctness of all 6 FilmLabSectionVectorIcon glyphs.
        final sectionRasters = <(FilmLabSection, Uint8List)>[];
        for (final section in FilmLabSection.values) {
          final pixels = await _rasterizeIcon(
            tester,
            FilmLabSectionVectorIcon(
              section: section,
              isActive: false,
              size: _renderIconSize,
              color: Colors.white,
            ),
          );
          var lit = 0;
          for (var i = 0; i < pixels.length; i += 4) {
            if (pixels[i] > _litChannelThreshold ||
                pixels[i + 1] > _litChannelThreshold ||
                pixels[i + 2] > _litChannelThreshold) {
              lit += 1;
            }
          }
          expect(
            lit,
            greaterThan(_minLitIconPixels),
            reason: '${section.name} tab icon must render visible strokes',
          );
          sectionRasters.add((section, pixels));
        }
        for (var i = 0; i < sectionRasters.length; i++) {
          for (var j = i + 1; j < sectionRasters.length; j++) {
            expect(
              sectionRasters[i].$2,
              isNot(equals(sectionRasters[j].$2)),
              reason:
                  '${sectionRasters[i].$1.name} and ${sectionRasters[j].$1.name} tab icons must be pairwise distinct',
            );
          }
        }

        // Single 'Export LUT' button in FilmStockCatalogPanel with ProviderScope (no duplicate '.cube' + 'LUT').
        _setViewport(tester, _phonePortraitViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final state = container.read(filmicStudioControllerProvider);
        final savedPreset = SavedFilmicRecipeEntry(
          fileName: _sampleSavedPresetFileName,
          filePath: '/tmp/$_sampleSavedPresetFileName',
          recipe: state.activeRecipe.copyWith(name: _sampleSavedPresetName),
          rawFilmicContent: '{}',
        );
        // Save a custom preset to exercise the long-press preset options dialog swatch targets too.
        await tester.runAsync(() async {
          ctrl.saveActiveRecipeAsFilmicFile(
            customName: _sampleSavedPresetName,
          );
        });

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmStockCatalogPanel(
                    catalog: state.filmStockCatalog,
                    activeStockId: state.activeStockId,
                    customLutSummary: null,
                    savedCubeLuts: const <SavedCubeLutEntry>[],
                    onSelectStock: (_) {},
                    onImportCustomCubeLut: (_) {},
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settleDuration);

        expect(
          find.text(FilmicFilmLabStrings.stocksExportLutLabel),
          findsOneWidget,
        );
        expect(
          find.text(FilmicFilmLabStrings.stocksExportCubeLabel),
          findsNothing,
        );
        expect(
          find.text(S91LutAndSpectralStrings.proLutButtonLabel),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksExportCubeLutButton),
          findsOneWidget,
        );
        expect(
          find.byKey(S79GradingKeys.lutShelfExportCubeButton),
          findsOneWidget,
        );
        expect(
          find.byKey(S91LutAndSpectralKeys.proLutExportButton),
          findsOneWidget,
        );

        // Tapping 'Export LUT' opens the Pro LUT Export sheet.
        final exportBtn =
            find.byKey(FilmicFilmLabKeys.stocksExportCubeLutButton);
        await tester.ensureVisible(exportBtn);
        await tester.pump();
        await tester.tap(exportBtn);
        await tester.pumpAndSettle();
        expect(
          find.byKey(S91LutAndSpectralKeys.proLutExportSheet),
          findsOneWidget,
        );
        Navigator.of(tester.element(find.byType(ProLutExportSheet))).pop();
        await tester.pumpAndSettle();

        // Long-pressing saved preset opens color swatch dialog with >= 44dp touch targets and zero overflow.
        final savedEntries = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .where((e) => e.recipe.name == savedPreset.recipe.name)
            .toList(growable: false);
        expect(savedEntries, isNotEmpty);
        final savedTile = find.byKey(
          FilmicFilmLabKeys.loadSavedFilmic(savedEntries.first.fileName),
        );
        await tester.ensureVisible(savedTile);
        await tester.pump();
        await tester.longPress(savedTile);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        for (final swatch in FilmicPresetAccentSwatch.values) {
          final swatchTooltip = find.byTooltip(
            '${FilmicFilmLabStrings.presetColorSwatchTooltipPrefix}${swatch.label}',
          );
          expect(swatchTooltip, findsOneWidget);
          final size = tester.getSize(swatchTooltip);
          expect(
            size.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
          expect(
            size.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
        }
      },
    );

    testWidgets(
      '8. Viewfinder tools button uses consistent Camera Tools tooltip & semantics at rest and with Manual Dials open, and switches to Close when Camera Tools is open',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          final container = await _pumpWorkspaceWithPosture(
            tester,
            viewport: _phonePortraitViewport,
            child: const ViewfinderWorkspace(),
          );
          final ctrl = container.read(filmicStudioControllerProvider.notifier);

          Tooltip readToolsTooltip() => tester.widget<Tooltip>(
                find.ancestor(
                  of: find.byKey(
                    FilmicViewfinderKeys.toggleViewfinderToolsButton,
                  ),
                  matching: find.byType(Tooltip),
                ),
              );

          // Resting: 'Camera Tools' semantics and tooltip.
          expect(
            find.bySemanticsLabel(ViewfinderBottomDeck.proToolsSemanticsLabel),
            findsOneWidget,
          );
          expect(
            readToolsTooltip().message,
            equals(ViewfinderBottomDeck.proToolsSemanticsLabel),
          );
          expect(readToolsTooltip().excludeFromSemantics, isTrue);

          // Manual Dials open: STILL 'Camera Tools' (never flipped to 'Tools Menu').
          ctrl.toggleManualDials();
          await tester.pump(_settleDuration);
          expect(
            find.bySemanticsLabel(ViewfinderBottomDeck.proToolsSemanticsLabel),
            findsOneWidget,
          );
          expect(
            find.bySemanticsLabel(StringConstants.proToolsMenuButtonSemantics),
            findsNothing,
          );
          expect(
            readToolsTooltip().message,
            equals(ViewfinderBottomDeck.proToolsSemanticsLabel),
          );

          // Camera Tools open: switches consistently to 'Close'.
          await tester.tap(
            find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
          );
          await tester.pump(_settleDuration);
          expect(
            readToolsTooltip().message,
            equals(StringConstants.shortcutsDismissLabel),
          );
          expect(
            find.bySemanticsLabel(StringConstants.shortcutsDismissLabel),
            findsWidgets,
          );
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    testWidgets(
      '9. Darkroom 1:1 loupe overlay and native ROI share previewArea bounds and resolveLoupeChromeHidden parity in Tabletop split',
      (tester) async {
        // Verify canonical SSoT helper across all mode combinations.
        expect(
          DarkroomInteractivePhotoArea.resolveLoupeChromeHidden(
            isChromeHidden: false,
            expandStageWhenChromeHidden: false,
            centerInAvailableBounds: true,
          ),
          isTrue,
        );
        expect(
          DarkroomInteractivePhotoArea.resolveLoupeChromeHidden(
            isChromeHidden: true,
            expandStageWhenChromeHidden: false,
            centerInAvailableBounds: false,
          ),
          isFalse,
        );
        expect(
          DarkroomInteractivePhotoArea.resolveLoupeChromeHidden(
            isChromeHidden: true,
            expandStageWhenChromeHidden: true,
            centerInAvailableBounds: false,
          ),
          isTrue,
        );

        // Regression proof against the verifier-measured 3:4 portrait Tabletop drift:
        // outer 791x820 vs Expanded previewArea 791x660 with isChromeHidden=true vs false.
        const outerSize = Size(791.0, 820.0);
        const previewSize = Size(791.0, 660.0);
        const portraitAspect = 3.0 / 4.0;
        for (final vy in const <double>[0.50, 0.85]) {
          final press = Offset(0.5, vy);
          final overlayNorm =
              DarkroomOneToOneLoupeOverlay.resolveImageNormalizedPosition(
            viewportNormalized: press,
            viewportSize: previewSize,
            frameAspectRatio: portraitAspect,
            isChromeHidden: true,
          );
          final buggyLegacyRoiNorm =
              DarkroomOneToOneLoupeOverlay.resolveImageNormalizedPosition(
            viewportNormalized: press,
            viewportSize: outerSize,
            frameAspectRatio: portraitAspect,
            isChromeHidden: false,
          );
          expect(overlayNorm.dy, closeTo(vy, 0.0001));
          expect(
            (buggyLegacyRoiNorm.dy - overlayNorm.dy).abs(),
            greaterThan(0.08),
            reason:
                'Legacy outer-viewport + isChromeHidden=false drifted >8% vertically',
          );
        }

        // Pump real DarkroomWorkspace in Tabletop split and activate 1:1 loupe.
        final container = await _pumpWorkspaceWithPosture(
          tester,
          viewport: _tabletopPortraitFoldable,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            hingeAngleDegrees: 110.0,
            divisionRects: <Rect>[_portraitHorizontalCrease],
            isFoldableDevice: true,
          ),
          captureSampleFrame: true,
          child: const DarkroomWorkspace(),
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final photoAreaSize = tester.getSize(
          find.byType(DarkroomInteractivePhotoArea),
        );
        expect(
          photoAreaSize.height,
          lessThan(_tabletopPortraitFoldable.height),
        );

        await tester.runAsync(() async {
          ctrl.setDarkroomOneToOneLoupe(
            active: true,
            normalizedPosition: const Offset(0.5, 0.5),
          );
          await Future<void>.delayed(_settleDuration);
        });
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);

        final consumer = tester.widget<DarkroomOneToOneLoupeConsumer>(
          find.byType(DarkroomOneToOneLoupeConsumer),
        );
        expect(consumer.isChromeHidden, isTrue);

        // Standard flat phone portrait keeps isChromeHidden=false when chrome is visible.
        final phoneContainer = await _pumpWorkspaceWithPosture(
          tester,
          viewport: _phonePortraitViewport,
          captureSampleFrame: true,
          child: const DarkroomWorkspace(),
        );
        phoneContainer
            .read(filmicStudioControllerProvider.notifier)
            .setDarkroomOneToOneLoupe(
              active: true,
              normalizedPosition: const Offset(0.5, 0.5),
            );
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        final phoneConsumer = tester.widget<DarkroomOneToOneLoupeConsumer>(
          find.byType(DarkroomOneToOneLoupeConsumer),
        );
        expect(phoneConsumer.isChromeHidden, isFalse);
      },
    );
  });
}
