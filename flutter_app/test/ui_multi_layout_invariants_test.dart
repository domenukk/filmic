import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/features/darkroom/darkroom_composite_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_frame_style_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_overview_info_sheet.dart';
import 'package:filmic/src/features/darkroom/darkroom_trash_sheet.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/film_lab/film_lab_history_panel.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace_preview.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitPixelRatio = 1.0;
const Duration _settlePump = Duration(milliseconds: 220);
const double _geomTolerance = 1.0;
const double _minLandscapeFilmLabPreviewWidth = 300.0;

const List<Size> _canonicalViewports = <Size>[
  Size(360, 640),
  Size(390, 844),
  Size(844, 390),
  Size(640, 360),
  Size(640, 340),
  Size(1024, 768),
  Size(1440, 900),
];

const List<Size> _sideDockViewports = <Size>[
  Size(640, 360),
  Size(844, 390),
  Size(1024, 768),
  Size(1440, 900),
];

const List<Size> _narrowPhoneViewports = <Size>[Size(360, 640), Size(390, 844)];

Future<ProviderContainer> _pumpPopulatedStudio(
  WidgetTester tester,
  Size viewport,
) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
    final controller = container.read(filmicStudioControllerProvider.notifier);
    await controller.triggerShutterCapture();
    await controller.triggerShutterCapture();
    await controller.waitForPendingCaptureFlushes();
  });
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settlePump);
  return container;
}

int _countVisibleDarkroomDrawers(WidgetTester tester) {
  var count = 0;
  if (find.byType(DarkroomOverviewInfoSheet).evaluate().isNotEmpty) {
    count += 1;
  }
  if (find.byType(DarkroomFrameStyleBar).evaluate().isNotEmpty) {
    count += 1;
  }
  if (find.byType(DarkroomCompositeBar).evaluate().isNotEmpty) {
    count += 1;
  }
  if (find.byType(FilmRollModeControls).evaluate().isNotEmpty) {
    count += 1;
  }
  if (find.byType(DarkroomTrashSheet).evaluate().isNotEmpty) {
    count += 1;
  }
  return count;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S49.1 Multi-Layout & Compact-Landscape Studio Invariants', () {
    testWidgets(
      '1. Film Lab side-docks cleanly across 640x340, 640x360, 844x390, 1024x768 & 1440x900 with >=300dp preview and 0 overflows across all 6 tabs + Recipe Studio + History',
      (tester) async {
        for (final viewport in const <Size>[
          Size(640, 340),
          Size(640, 360),
          Size(844, 390),
          Size(1024, 768),
          Size(1440, 900),
        ]) {
          final container = await _pumpPopulatedStudio(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          controller
            ..openSelectedPhotoInFilmLab()
            ..selectFilmStock(FilmStockId.tungsten800T);
          await tester.pump(_settlePump);

          final splitFinder = find.byKey(
            const Key('film_lab_tablet_split_layout'),
          );
          expect(
            splitFinder,
            findsOneWidget,
            reason: 'Film Lab must use split layout at $viewport',
          );

          for (final section in FilmLabSection.values) {
            await tester.tap(
              find.byKey(Key('film_lab_section_${section.code}')),
            );
            await tester.pump(_settlePump);
            expect(
              tester.takeException(),
              isNull,
              reason: 'Zero overflow in Film Lab ${section.name} on $viewport',
            );

            final previewRect = tester.getRect(
              find.byType(FilmLabWorkspacePreviewStack),
            );
            expect(
              previewRect.width,
              greaterThanOrEqualTo(_minLandscapeFilmLabPreviewWidth),
              reason:
                  'Film Lab preview width at $viewport (${section.name}) must be >= 300dp',
            );

            if (section == FilmLabSection.grainAndOptics) {
              // Expand Flare & Sunstars disclosure and verify all 4 Streak Tint swatches & all 6 Polygonal Irises fit inside sidebar without clipping!
              final flareRow = find.byKey(
                const Key('s92_optics_flare_disclosure'),
              );
              await tester.ensureVisible(flareRow);
              await tester.pump();
              await tester.tap(flareRow);
              await tester.pump();
              final splitRect = tester.getRect(splitFinder);
              for (final blade in ApertureBladeCount.values) {
                final chip = find.byKey(Key('aperture_blades_${blade.name}'));
                await tester.ensureVisible(chip);
                await tester.pump();
                final r = tester.getRect(chip);
                expect(
                  r.right,
                  lessThanOrEqualTo(splitRect.right + _geomTolerance),
                  reason:
                      'Aperture ${blade.name} must fit inside sidebar on $viewport',
                );
              }
              for (final tint in FlareAnamorphicTint.values) {
                final chip = find.byKey(Key('flare_tint_${tint.name}'));
                await tester.ensureVisible(chip);
                await tester.pump();
                final r = tester.getRect(chip);
                expect(
                  r.right,
                  lessThanOrEqualTo(splitRect.right + _geomTolerance),
                  reason:
                      'Flare tint ${tint.name} must fit inside sidebar on $viewport',
                );
              }
            }
          }

          // Open Save Recipe & Import shelves in Stocks + History Panel down to 340dp height!
          controller.selectFilmLabSection(FilmLabSection.filmStocks);
          await tester.pump(_settlePump);
          final saveBtn = find.byKey(
            FilmicFilmLabKeys.stocksQuickSavePresetButton,
          );
          await tester.ensureVisible(saveBtn);
          await tester.pump();
          await tester.tap(saveBtn);
          await tester.pump(_settlePump);
          expect(find.byType(FilmRecipeSaveShelf), findsOneWidget);
          expect(tester.takeException(), isNull);

          final importBtn = find.byKey(
            FilmicFilmLabKeys.stocksQuickImportButton,
          );
          await tester.ensureVisible(importBtn);
          await tester.pump();
          await tester.tap(importBtn);
          await tester.pump(_settlePump);
          expect(find.byType(FilmRecipeImportShelf), findsOneWidget);
          expect(tester.takeException(), isNull);

          final undoBtn = find.byKey(FilmicFilmLabKeys.filmLabUndoButton);
          await tester.ensureVisible(undoBtn);
          await tester.pump();
          await tester.longPress(undoBtn);
          await tester.pump(_settlePump);
          expect(find.byType(FilmLabHistoryPanel), findsOneWidget);
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      '2. Viewfinder side-dock control deck never collides with sideZoomDock across 640x360, 844x390, 1024x768 & 1440x900',
      (tester) async {
        for (final viewport in _sideDockViewports) {
          final container = await _pumpPopulatedStudio(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          controller
            ..setTabletShutterPlacement(TabletShutterPlacement.rightSide)
            ..setShowLiveScopes(true);
          await tester.pump(_settlePump);

          await tester.tap(
            find.byKey(const Key('toggle_viewfinder_tools_button')),
          );
          await tester.pump(_settlePump);
          await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
          await tester.pump(_settlePump);
          // Close scopes so sideZoomDock is active alongside ManualDialsStrip + ProToolsHudBar!
          controller.setShowLiveScopes(false);
          await tester.pump(_settlePump);

          final controlDeck = find.byKey(
            const Key('viewfinder_tablet_control_deck'),
          );
          final zoomDock = find.byKey(
            const Key('viewfinder_tablet_side_zoom_dock'),
          );
          expect(controlDeck, findsOneWidget, reason: 'controlDeck $viewport');
          expect(zoomDock, findsOneWidget, reason: 'zoomDock $viewport');

          final controlRect = tester.getRect(controlDeck);
          final zoomRect = tester.getRect(zoomDock);
          expect(
            controlRect.overlaps(zoomRect),
            isFalse,
            reason:
                'viewfinder_tablet_control_deck ($controlRect) must never overlap viewfinder_tablet_side_zoom_dock ($zoomRect) on $viewport',
          );

          // Also verify ScopesHudPanel + ProToolsHudBar non-collision!
          await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
          controller.setShowLiveScopes(true);
          await tester.pump(_settlePump);
          expect(
            tester.getRect(controlDeck).overlaps(tester.getRect(zoomDock)),
            isFalse,
            reason:
                'Scopes + Tools controlDeck must not overlap sideZoomDock on $viewport',
          );
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      '3. Darkroom enforces mutually-exclusive DarkroomActiveDrawer across all 4 drawers and side-docks cleanly across all canonical viewports',
      (tester) async {
        for (final viewport in _canonicalViewports) {
          final container = await _pumpPopulatedStudio(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          // Trash one frame so Trash drawer has a real item row to render at narrow widths.
          controller.selectWorkspace(WorkspaceTab.darkroom);
          await tester.pump(_settlePump);
          await tester.runAsync(() => controller.trashSelectedRollItem());
          controller.dismissQuickUndoBanner();
          await tester.pump(_settlePump);

          expect(_countVisibleDarkroomDrawers(tester), equals(0));
          final isLandscape =
              viewport.width > viewport.height &&
              viewport.width >= AppConstants.landscapeStudioMinWidth;
          if (isLandscape) {
            // Vertical 100dp contact-sheet rail on the right when drawers are closed!
            final contactRect = tester.getRect(
              find.byKey(const Key('film_roll_contact_sheet')),
            );
            expect(
              contactRect.width,
              closeTo(AppConstants.contactSheetVerticalRailWidth, 1.0),
            );
          }

          // Capture a second frame so Double Exposure is available, then verify mutual exclusivity!
          await tester.runAsync(
            container
                .read(filmicStudioControllerProvider.notifier)
                .triggerShutterCapture,
          );
          await tester.pump(_settlePump);

          await tester.tap(
            find.byKey(const Key('darkroom_toggle_info_button')),
          );
          await tester.pump(_settlePump);
          expect(_countVisibleDarkroomDrawers(tester), equals(1));
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
          expect(find.byType(ScopesHudPanel), findsOneWidget);
          expect(find.byType(RawMetadataInspector), findsOneWidget);

          for (final moreItemKey in const <Key>[
            FilmicDarkroomKeys.darkroomTogglePhotoFrameButton,
            FilmicDarkroomKeys.darkroomToggleCompositeButton,
          ]) {
            await tester.tap(find.byKey(const Key('darkroom_more_button')));
            await tester.pump(_settlePump);
            await tester.ensureVisible(find.byKey(moreItemKey));
            await tester.pumpAndSettle();
            await tester.tap(find.byKey(moreItemKey));
            await tester.pumpAndSettle();
            expect(
              _countVisibleDarkroomDrawers(tester),
              equals(1),
              reason:
                  'Opening $moreItemKey on $viewport must atomically close previous drawer',
            );
            if (isLandscape) {
              expect(
                find.byKey(const Key('darkroom_tablet_split_layout')),
                findsOneWidget,
              );
            }
            expect(
              tester.takeException(),
              isNull,
              reason: 'Zero overflow for $moreItemKey on $viewport',
            );
          }
        }
      },
    );

    testWidgets(
      '4. Narrow 360x640 & 390x844 DarkroomExifAndActionsBar and FilmLabHeaderBar fit all primary buttons on-screen without scrolling',
      (tester) async {
        for (final viewport in _narrowPhoneViewports) {
          final container = await _pumpPopulatedStudio(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          controller.selectWorkspace(WorkspaceTab.darkroom);
          await tester.pump(_settlePump);

          for (final key in const <Key>[
            Key('darkroom_toggle_info_button'),
            Key('darkroom_open_in_film_lab_button'),
            Key('darkroom_share_button'),
            Key('darkroom_trash_selected_button'),
            Key('darkroom_more_button'),
          ]) {
            final rect = tester.getRect(find.byKey(key));
            expect(rect.left, greaterThanOrEqualTo(0.0));
            expect(
              rect.right,
              lessThanOrEqualTo(viewport.width + _geomTolerance),
              reason: '$key must fit on-screen at $viewport without scrolling',
            );
          }

          controller.openSelectedPhotoInFilmLab();
          await tester.pump(_settlePump);
          // Photo edit header renders clean 6 icons (no source toggle, no studio canister).
          for (final key in const <Key>[
            FilmicFilmLabKeys.filmLabUndoButton,
            FilmicFilmLabKeys.filmLabRedoButton,
            FilmicFilmLabKeys.filmLabToggleSplitButton,
            FilmicFilmLabKeys.filmLabPhotoRevertButton,
            FilmicFilmLabKeys.filmLabSaveNewRenderButton,
            FilmicFilmLabKeys.filmLabPhotoDoneButton,
          ]) {
            final rect = tester.getRect(find.byKey(key));
            expect(rect.left, greaterThanOrEqualTo(0.0));
            expect(
              rect.right,
              lessThanOrEqualTo(viewport.width + _geomTolerance),
              reason: '$key must fit on-screen at $viewport without scrolling',
            );
          }
          expect(tester.takeException(), isNull);
        }
      },
    );
  });
}
