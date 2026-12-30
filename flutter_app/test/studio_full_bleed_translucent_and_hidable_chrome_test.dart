import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/core/widgets/studio_sideways_rotation_stage.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_composite_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_film_sim_quick_editor.dart';
import 'package:filmic/src/features/darkroom/darkroom_location_map_card.dart';
import 'package:filmic/src/features/darkroom/darkroom_more_menu.dart';
import 'package:filmic/src/features/darkroom/darkroom_overview_info_sheet.dart';
import 'package:filmic/src/features/darkroom/darkroom_trash_sheet.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/film_lab/film_lab_history_panel.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitPixelRatio = 1.0;
const double _centerToleranceDp = 1.5;
const double _maxAllowedFrostedAlpha = 0.85;
const double _minExpectedFrostedAlpha = 0.35;
const double _maxAllowedFrostedBlurSigma = 8.0;
const double _maxCompactFrameDrawerHeight = 120.0;
const double _maxShortRollContactHeight = 220.0;
const double _minPanelContainerWidth = 28.0;
const double _minPanelContainerHeight = 20.0;
const double _minOpaqueBlockAlpha = 0.90;
const Duration _settlePump = Duration(milliseconds: 240);
const Duration _singleTapConfirmPump = Duration(milliseconds: 260);
const Duration _doubleTapGap = Duration(milliseconds: 50);

const Size _compactPhonePortrait360x640 = Size(360, 640);
const Size _phonePortrait390x844 = Size(390, 844);
const Size _compactLandscape640x360 = Size(640, 360);
const Size _phoneLandscape844x390 = Size(844, 390);
const Size _tabletLandscape1024x768 = Size(1024, 768);
const Size _desktopWide1440x900 = Size(1440, 900);

const List<Size> _studioAuditViewports = <Size>[
  _compactPhonePortrait360x640,
  _phonePortrait390x844,
  _compactLandscape640x360,
  _phoneLandscape844x390,
  _tabletLandscape1024x768,
  _desktopWide1440x900,
];

const Key _aspectFrameKey = Key('viewfinder_aspect_ratio_frame');
const Key _filmLabGradingCanvasKey = Key('film_lab_photo_grading_canvas');
const Key _darkroomLoupeKey = Key('darkroom_loupe_gesture_detector');
const Key _filmLabLoupeKey = Key('film_lab_loupe_gesture_detector');
const Key _darkroomSplitKey = Key('darkroom_tablet_split_layout');
const Key _filmLabSplitKey = Key('film_lab_tablet_split_layout');
const Key _contactSheetKey = Key('film_roll_contact_sheet');
const Key _closeActiveDrawerKey = Key('darkroom_close_active_drawer_button');

Future<ProviderContainer> _pumpStudioWithTwoCaptures(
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
  });
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settlePump);

  final controller = container.read(filmicStudioControllerProvider.notifier);
  await tester.runAsync(() async {
    await controller.triggerShutterCapture();
    await controller.triggerShutterCapture();
    await controller.waitForPendingCaptureFlushes();
  });
  await tester.pumpAndSettle();
  return container;
}

void _expectPhotoDeadCenteredOnViewport(
  WidgetTester tester,
  Size viewport, {
  required Finder frameFinder,
  required String contextReason,
  bool isChromeHidden = false,
  bool hasTallRightDrawer = false,
  bool boundsLeftOfRightDock = false,
}) {
  expect(frameFinder, findsOneWidget, reason: contextReason);
  final rect = tester.getRect(frameFinder);
  final isLandscapeDrawerOpen =
      !isChromeHidden &&
      hasTallRightDrawer &&
      StudioLayoutGeometry.isLandscapeStudio(BoxConstraints.tight(viewport));
  final rightClearance = isLandscapeDrawerOpen
      ? StudioLayoutGeometry.resolveSideDockWidth(viewport.width) +
            (boundsLeftOfRightDock
                ? 0.0
                : 2 * LayoutConstants.studioFloatingEdgeMargin)
      : 0.0;
  if (isLandscapeDrawerOpen && boundsLeftOfRightDock) {
    final previewViewport = Size(
      viewport.width - rightClearance,
      viewport.height,
    );
    final boundedStage = Offset.zero & previewViewport;
    expect(
      rect.center.dx,
      closeTo(boundedStage.center.dx, _centerToleranceDp),
      reason: '$contextReason bounded horizontal center on $viewport ($rect)',
    );
    expect(
      rect.center.dy,
      closeTo(boundedStage.center.dy, _centerToleranceDp),
      reason: '$contextReason bounded vertical center on $viewport ($rect)',
    );
    expect(
      rect.right,
      lessThanOrEqualTo(previewViewport.width + _centerToleranceDp),
      reason: '$contextReason preview stays left of side dock on $viewport',
    );
    return;
  }
  final baseStage = StudioStageGeometry.solve(viewport).sensorStageRect;
  final expectedStage =
      StudioStagePositionedFrame.shiftStageIntoUnusedLeftSpace(
        viewport: viewport,
        baseRect: baseStage,
        rightClearance: rightClearance,
      );
  final expectedCenterDx = isChromeHidden
      ? viewport.width * 0.5
      : expectedStage.center.dx;
  expect(
    rect.center.dx,
    closeTo(expectedCenterDx, _centerToleranceDp),
    reason: '$contextReason horizontal center on $viewport ($rect)',
  );
  // Hiding chrome keeps vertical position locked to baseStage.center.dy (0px jump!).
  final expectedCenterDy = baseStage.center.dy;
  expect(
    rect.center.dy,
    closeTo(expectedCenterDy, _centerToleranceDp),
    reason: '$contextReason vertical stage center on $viewport ($rect)',
  );
  if (viewport == _tabletLandscape1024x768) {
    expect(
      rect.width,
      closeTo(_tabletLandscape1024x768.width, _centerToleranceDp),
      reason: '$contextReason 4:3 photo must span full 1024px width',
    );
    expect(
      rect.height,
      closeTo(_tabletLandscape1024x768.height, _centerToleranceDp),
      reason: '$contextReason 4:3 photo must span full 768px height',
    );
  }
}

Color? _extractContainerPaintColor(Widget widget) {
  if (widget is ColoredBox) {
    return widget.color;
  }
  if (widget is DecoratedBox) {
    final dec = widget.decoration;
    if (dec is BoxDecoration) {
      return dec.color;
    }
  }
  if (widget is Container) {
    if (widget.color != null) {
      return widget.color;
    }
    final dec = widget.decoration;
    if (dec is BoxDecoration) {
      return dec.color;
    }
  }
  return null;
}

bool _hasCircleShape(Widget widget) {
  Decoration? dec;
  if (widget is DecoratedBox) {
    dec = widget.decoration;
  } else if (widget is Container) {
    dec = widget.decoration;
  }
  return dec is BoxDecoration && dec.shape == BoxShape.circle;
}

bool _isBrassConfirmAccentCircle(Widget widget, Color color, Size size) =>
    color == FilmicColors.brassDialAccent &&
    size.width <= LayoutConstants.secondaryDeckActionSize &&
    size.height <= LayoutConstants.secondaryDeckActionSize &&
    _hasCircleShape(widget);

void _assertZeroOpaqueChildBoxesBlockingBlur(
  WidgetTester tester,
  Finder frostedRoot, {
  double minWidthToCheck = _minPanelContainerWidth,
  required String contextReason,
}) {
  final descendants = find.descendant(
    of: frostedRoot,
    matching: find.byWidgetPredicate(
      (w) => w is ColoredBox || w is DecoratedBox || w is Container,
    ),
  );
  for (final element in descendants.evaluate()) {
    final renderObj = element.renderObject;
    if (renderObj is! RenderBox || !renderObj.hasSize) {
      continue;
    }
    if (renderObj.size.width < minWidthToCheck ||
        renderObj.size.height < _minPanelContainerHeight) {
      continue;
    }
    final paintColor = _extractContainerPaintColor(element.widget);
    if (paintColor == null ||
        _isBrassConfirmAccentCircle(
          element.widget,
          paintColor,
          renderObj.size,
        )) {
      continue;
    }
    expect(
      paintColor.a,
      lessThan(_minOpaqueBlockAlpha),
      reason:
          '$contextReason found near-opaque ${element.widget.runtimeType} '
          '(${renderObj.size}, alpha=${paintColor.a}) blocking frosted blur',
    );
  }
}

Future<void> _selectDarkroomMoreItem(
  WidgetTester tester,
  Key menuItemKey,
) async {
  await tester.tap(find.byKey(const Key('darkroom_more_button')));
  await tester.pump(_settlePump);
  final itemFinder = find.byKey(menuItemKey);
  await tester.ensureVisible(itemFinder);
  await tester.pump();
  await tester.tap(itemFinder);
  // MenuItemButton schedules its onPressed callback in a post-frame callback.
  await tester.pump();
  await tester.pump(_settlePump);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S51.1 Full-Bleed Centered Stage, Frosted Overlays & Hidable Chrome', () {
    testWidgets(
      '1. Dead-center full-bleed photo stage across 360x640, 390x844, 640x360, 844x390, 1024x768 & 1440x900 in Darkroom and Film Lab',
      (tester) async {
        for (final viewport in _studioAuditViewports) {
          final container = await _pumpStudioWithTwoCaptures(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          controller.selectWorkspace(WorkspaceTab.darkroom);
          await tester.pumpAndSettle();

          // (a) Darkroom resting state
          _expectPhotoDeadCenteredOnViewport(
            tester,
            viewport,
            frameFinder: find.byKey(_aspectFrameKey),
            contextReason: 'Darkroom resting',
          );

          // (b) Darkroom with Composite drawer open
          await _selectDarkroomMoreItem(
            tester,
            const Key('darkroom_toggle_composite_button'),
          );
          expect(find.byType(DarkroomCompositeBar), findsOneWidget);
          _expectPhotoDeadCenteredOnViewport(
            tester,
            viewport,
            frameFinder: find.byKey(_aspectFrameKey),
            contextReason: 'Darkroom Composite open',
          );

          // (c) Darkroom with unified Overview Info drawer open (Scopes-first + Metadata)
          await tester.tap(
            find.byKey(const Key('darkroom_toggle_info_button')),
          );
          await tester.pump(_settlePump);
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
          expect(find.byType(ScopesHudPanel), findsOneWidget);
          expect(find.byType(RawMetadataInspector), findsOneWidget);
          _expectPhotoDeadCenteredOnViewport(
            tester,
            viewport,
            frameFinder: find.byKey(_aspectFrameKey),
            contextReason: 'Darkroom Info open',
            hasTallRightDrawer: true,
          );

          // (d) Close Info drawer, then hide Darkroom chrome via F shortcut -> dead-center with 0px photo jump!
          await tester.tap(find.byKey(_closeActiveDrawerKey));
          await tester.pumpAndSettle();
          final beforeHideRect = tester.getRect(find.byKey(_aspectFrameKey));
          await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
          await tester.pump(_settlePump);
          await tester.pumpAndSettle();
          _expectPhotoDeadCenteredOnViewport(
            tester,
            viewport,
            frameFinder: find.byKey(_aspectFrameKey),
            contextReason: 'Darkroom chrome hidden',
            isChromeHidden: true,
          );
          expect(
            tester.getRect(find.byKey(_aspectFrameKey)),
            equals(beforeHideRect),
            reason: 'Darkroom chrome hide keeps 0px jump on $viewport',
          );
          await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
          await tester.pump(_settlePump);
          await tester.pumpAndSettle();

          // (e) Film Lab across Stocks, Tone, Grain & Optics, and chrome hidden
          controller.openSelectedPhotoInFilmLab();
          await tester.pumpAndSettle();

          final filmLabFrameFinder = find.descendant(
            of: find.byKey(_filmLabGradingCanvasKey),
            matching: find.byKey(_aspectFrameKey),
          );
          for (final section in const <FilmLabSection>[
            FilmLabSection.filmStocks,
            FilmLabSection.toneCurves,
            FilmLabSection.grainAndOptics,
          ]) {
            controller.selectFilmLabSection(section);
            await tester.pump(_settlePump);
            if (StudioLayoutGeometry.isLandscapeStudio(
              BoxConstraints.tight(viewport),
            )) {
              _expectPhotoDeadCenteredOnViewport(
                tester,
                viewport,
                frameFinder: filmLabFrameFinder,
                contextReason: 'Film Lab ${section.name}',
                hasTallRightDrawer: true,
                boundsLeftOfRightDock: true,
              );
            } else {
              // S88 Phase 3: portrait phone Film Lab centers unobstructed above the resting bottom sheet.
              final rect = tester.getRect(filmLabFrameFinder);
              final handleTop = tester
                  .getRect(find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle))
                  .top;
              expect(
                rect.center.dx,
                closeTo(viewport.width * 0.5, _centerToleranceDp),
                reason:
                    'Film Lab ${section.name} horizontal center on $viewport',
              );
              expect(
                rect.bottom,
                lessThanOrEqualTo(handleTop + _centerToleranceDp),
                reason:
                    'Film Lab ${section.name} stays unobstructed above resting sheet on $viewport',
              );
            }
          }

          await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
          await tester.pump(_settlePump);
          await tester.pumpAndSettle();
          if (StudioLayoutGeometry.isLandscapeStudio(
            BoxConstraints.tight(viewport),
          )) {
            _expectPhotoDeadCenteredOnViewport(
              tester,
              viewport,
              frameFinder: filmLabFrameFinder,
              contextReason: 'Film Lab chrome hidden',
              isChromeHidden: true,
            );
          } else {
            final hiddenRect = tester.getRect(filmLabFrameFinder);
            expect(
              hiddenRect.center.dx,
              closeTo(viewport.width * 0.5, _centerToleranceDp),
              reason: 'Film Lab chrome hidden horizontal center on $viewport',
            );
            expect(
              hiddenRect.center.dy,
              closeTo(viewport.height * 0.5, _centerToleranceDp),
              reason: 'Film Lab chrome hidden dead-center Y on $viewport',
            );
          }
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      '2. Intrinsic semi-transparent frosted-glass overlays on 1024x768 mount BackdropFilter with alpha < 0.70, compact height < 120dp across compact drawers, and zero >=28x20dp opaque child blockers across all 4 Darkroom drawers (including expanded Overview sub-editors) & all 8 Film Lab views',
      (tester) async {
        final container = await _pumpStudioWithTwoCaptures(
          tester,
          _tabletLandscape1024x768,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_settlePump);

        // Resting contact sheet rail wraps 2 frames compactly instead of a 768px rail.
        final contactRect = tester.getRect(find.byKey(_contactSheetKey));
        expect(contactRect.height, lessThan(_maxShortRollContactHeight));

        Finder expectDarkroomDrawerFrostedSurface(String drawerLabel) {
          final drawerFinder = find.byKey(_darkroomSplitKey);
          expect(drawerFinder, findsOneWidget, reason: drawerLabel);
          final frostedSurfaceFinder = find.descendant(
            of: drawerFinder,
            matching: find.byType(FilmicFrostedOverlaySurface),
          );
          expect(frostedSurfaceFinder, findsOneWidget, reason: drawerLabel);
          expect(
            find.descendant(
              of: frostedSurfaceFinder,
              matching: find.byType(BackdropFilter),
            ),
            findsOneWidget,
            reason: drawerLabel,
          );
          final frostedWidget = tester.widget<FilmicFrostedOverlaySurface>(
            frostedSurfaceFinder,
          );
          expect(
            frostedWidget.surfaceAlpha,
            lessThan(_maxAllowedFrostedAlpha),
            reason: drawerLabel,
          );
          expect(
            frostedWidget.surfaceAlpha,
            greaterThan(_minExpectedFrostedAlpha),
            reason: drawerLabel,
          );
          expect(
            frostedWidget.blurSigma,
            lessThanOrEqualTo(_maxAllowedFrostedBlurSigma),
            reason: drawerLabel,
          );
          _assertZeroOpaqueChildBoxesBlockingBlur(
            tester,
            frostedSurfaceFinder,
            contextReason: drawerLabel,
          );
          return drawerFinder;
        }

        void expectCompactDarkroomDrawerGeometry(String drawerLabel) {
          final drawerFinder = expectDarkroomDrawerFrostedSurface(drawerLabel);
          final drawerRect = tester.getRect(drawerFinder);
          expect(
            drawerRect.height,
            lessThan(_maxCompactFrameDrawerHeight),
            reason:
                '$drawerLabel card must size intrinsically (< 120dp), never a giant column ($drawerRect)',
          );
          expect(
            find.byKey(_contactSheetKey),
            findsOneWidget,
            reason: '$drawerLabel must keep right contact sheet visible',
          );
        }

        // (1/4) DarkroomActiveDrawer.composite
        await _selectDarkroomMoreItem(
          tester,
          const Key('darkroom_toggle_composite_button'),
        );
        expect(find.byType(DarkroomCompositeBar), findsOneWidget);
        expectCompactDarkroomDrawerGeometry('Darkroom composite frosted card');

        // (2/4) DarkroomActiveDrawer.filmRoll
        await _selectDarkroomMoreItem(
          tester,
          FilmicDarkroomKeys.darkroomTogglePhotoFrameButton,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomFrameStyleBar),
          findsOneWidget,
        );
        expectCompactDarkroomDrawerGeometry(
          'Darkroom photoBorder frosted card',
        );

        // (3/4) DarkroomActiveDrawer.info (Scopes-first Overview: Scopes, Metadata, Film Sim, collapsible Caption/DateTime/Location)
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pump(_settlePump);
        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byType(ScopesHudPanel), findsOneWidget);
        expect(find.byType(RawMetadataInspector), findsOneWidget);
        expect(find.byType(DarkroomFilmSimQuickEditor), findsOneWidget);
        expectDarkroomDrawerFrostedSurface('Darkroom info frosted inspector');

        // Expand DateTime editor, Recipe Link panel, and Location editor inside Overview Info and re-audit translucency!
        final editDtBtn = find.byKey(
          DarkroomOverviewInfoSheet.editDateTimeButtonKey,
        );
        await tester.ensureVisible(editDtBtn);
        await tester.pump();
        await tester.tap(editDtBtn);
        await tester.pump(_settlePump);
        expect(find.byType(DarkroomLocationMapCard), findsOneWidget);
        final deepLinkBtn = find.byKey(
          DarkroomFilmSimQuickEditor.toggleDeepLinkButtonKey,
        );
        await tester.ensureVisible(deepLinkBtn);
        await tester.pump();
        await tester.tap(deepLinkBtn);
        await tester.pump(_settlePump);
        expect(find.byType(DarkroomDeepLinkPanel), findsOneWidget);
        final editLocBtn = find.byKey(
          DarkroomLocationMapCard.editLocationButtonKey,
        );
        await tester.ensureVisible(editLocBtn);
        await tester.pump();
        await tester.tap(editLocBtn);
        await tester.pump(_settlePump);
        expectDarkroomDrawerFrostedSurface(
          'Darkroom info with DateTime, DeepLink & Location editors open',
        );

        // (4/4) DarkroomActiveDrawer.trashBin (with an active trashed item so item row & action circles mount)
        await tester.runAsync(() async {
          await controller.trashSelectedRollItem();
        });
        await tester.pump(_settlePump);
        await _selectDarkroomMoreItem(
          tester,
          const Key('darkroom_toggle_trash_button'),
        );
        expect(find.byType(DarkroomTrashSheet), findsOneWidget);
        expectDarkroomDrawerFrostedSurface('Darkroom trashBin frosted sheet');
        await tester.runAsync(() async {
          await controller.restoreAllTrashedItems();
        });
        await tester.pump(_settlePump);
        await tester.tap(find.byKey(_closeActiveDrawerKey));
        await tester.pump(_settlePump);

        // Also audit bottom EXIF action bar frosted surface in Darkroom.
        for (final darkroomFrosted
            in find
                .byType(FilmicFrostedOverlaySurface)
                .evaluate()
                .map((e) => find.byWidget(e.widget))) {
          _assertZeroOpaqueChildBoxesBlockingBlur(
            tester,
            darkroomFrosted,
            contextReason: 'Darkroom resting frosted chrome',
          );
        }

        // Verify Film Lab right grading card across ALL 6 FilmLabSections + LUT editor + Recipe Studio + History!
        // Docked split mode skips BackdropFilter for GPU throughput; floating Overlay mode mounts BackdropFilter.
        controller.openSelectedPhotoInFilmLab();
        await tester.pump(_settlePump);
        final dockedFrosted = find
            .descendant(
              of: find.byKey(_filmLabSplitKey),
              matching: find.byType(FilmicFrostedOverlaySurface),
            )
            .first;
        expect(
          find.descendant(
            of: dockedFrosted,
            matching: find.byType(BackdropFilter),
          ),
          findsNothing,
        );
        final overlayToggle = find.byKey(
          S92UiPolishKeys.filmLabSideDockOverlayToggle,
        );
        await tester.ensureVisible(overlayToggle);
        await tester.pump();
        await tester.tap(overlayToggle);
        await tester.pump(_settlePump);
        final filmLabFrosted = find
            .descendant(
              of: find.byKey(_filmLabSplitKey),
              matching: find.byType(FilmicFrostedOverlaySurface),
            )
            .first;
        expect(
          find.descendant(
            of: filmLabFrosted,
            matching: find.byType(BackdropFilter),
          ),
          findsOneWidget,
        );
        final filmLabSurface = tester.widget<FilmicFrostedOverlaySurface>(
          filmLabFrosted,
        );
        expect(filmLabSurface.surfaceAlpha, lessThan(_maxAllowedFrostedAlpha));

        for (final section in FilmLabSection.values) {
          controller.selectFilmLabSection(section);
          await tester.pump(_settlePump);
          _assertZeroOpaqueChildBoxesBlockingBlur(
            tester,
            filmLabFrosted,
            contextReason: 'Film Lab ${section.name} frosted sidebar',
          );
        }

        // Audit inline Save Recipe & Import shelves in Stocks (borderless smoked glass)
        controller.selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pump(_settlePump);
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pump(_settlePump);
        expect(find.byType(FilmRecipeSaveShelf), findsOneWidget);
        _assertZeroOpaqueChildBoxesBlockingBlur(
          tester,
          filmLabFrosted,
          contextReason: 'Film Lab Save Recipe shelf frosted sidebar',
        );
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pump(_settlePump);
        expect(find.byType(FilmRecipeImportShelf), findsOneWidget);
        _assertZeroOpaqueChildBoxesBlockingBlur(
          tester,
          filmLabFrosted,
          contextReason: 'Film Lab Import shelf frosted sidebar',
        );
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pump(_settlePump);

        // Push an edit, long-press Undo to open FilmLabHistoryPanel, and audit smoked glass
        controller.selectFilmStock(FilmStockId.tungsten800T);
        await tester.pump(_settlePump);
        await tester.longPress(find.byKey(FilmicFilmLabKeys.filmLabUndoButton));
        await tester.pump(_settlePump);
        expect(find.byType(FilmLabHistoryPanel), findsOneWidget);
        _assertZeroOpaqueChildBoxesBlockingBlur(
          tester,
          filmLabFrosted,
          contextReason: 'Film Lab FilmLabHistoryPanel frosted sidebar',
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '3. Hidable chrome UX has zero floating [⛶] button, toggles smoothly on single-tap canvas (0px photo jump, keeping 2.5x double-tap zoom) and F/Tab shortcuts (with TextField guard)',
      (tester) async {
        bool isStudioChromeHidden() {
          final wrappers = tester
              .widgetList<FilmicAnimatedStudioChrome>(
                find.byType(FilmicAnimatedStudioChrome),
              )
              .toList();
          expect(wrappers, isNotEmpty);
          return wrappers.every((w) => w.isHidden);
        }

        final container = await _pumpStudioWithTwoCaptures(
          tester,
          _tabletLandscape1024x768,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_settlePump);

        // (a) Open Overview Info drawer and close directly via `×` button (`darkroom_close_active_drawer_button`).
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pump(_settlePump);
        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byKey(_closeActiveDrawerKey), findsOneWidget);

        await tester.tap(find.byKey(_closeActiveDrawerKey));
        await tester.pump(_settlePump);
        expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);

        // (b) Keyboard `F` shortcut toggles full-screen chrome with 0px photo jump.
        expect(isStudioChromeHidden(), isFalse);
        final initialPhotoRect = tester.getRect(find.byType(InteractiveViewer));

        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isTrue);
        expect(
          tester.getRect(find.byType(InteractiveViewer)),
          equals(initialPhotoRect),
          reason: 'F shortcut hides Darkroom chrome with 0px photo jump',
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isFalse);
        expect(
          tester.getRect(find.byType(InteractiveViewer)),
          equals(initialPhotoRect),
        );

        // (c) Single-tap on photo canvas: closes open drawer first, hides chrome on 2nd tap, restores on 3rd tap (0px jump)!
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pump(_settlePump);
        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byKey(_darkroomLoupeKey), findsOneWidget);

        const safePhotoTapPoint = Offset(240.0, 220.0);
        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pump(_settlePump);
        expect(
          find.byType(DarkroomOverviewInfoSheet),
          findsNothing,
          reason: '1st single-tap must dismiss open drawer while keeping bar',
        );
        expect(isStudioChromeHidden(), isFalse);

        final rectBeforeTapHide = tester.getRect(
          find.byType(InteractiveViewer),
        );
        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pump(_settlePump);
        expect(
          isStudioChromeHidden(),
          isTrue,
          reason: '2nd single-tap must hide studio chrome cleanly',
        );
        expect(
          tester.getRect(find.byType(InteractiveViewer)),
          equals(rectBeforeTapHide),
          reason: 'Single-tap hide produces 0px photo jump',
        );

        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pump(_settlePump);
        expect(
          isStudioChromeHidden(),
          isFalse,
          reason: '3rd single-tap must restore studio chrome cleanly',
        );
        expect(
          tester.getRect(find.byType(InteractiveViewer)),
          equals(rectBeforeTapHide),
          reason: 'Single-tap restore produces 0px photo jump',
        );

        // (d) Double-tap zoom non-regression: zooms to 2.5x without hiding/flickering chrome!
        double currentDarkroomZoom() => tester
            .widget<InteractiveViewer>(find.byType(InteractiveViewer))
            .transformationController!
            .value
            .getMaxScaleOnAxis();

        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_doubleTapGap);
        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pumpAndSettle();

        expect(
          currentDarkroomZoom(),
          closeTo(LayoutConstants.doubleTapZoomFactor, 0.05),
        );
        expect(
          isStudioChromeHidden(),
          isFalse,
          reason: 'Double-tap zoom must never trigger single-tap chrome hide',
        );

        // Double-tap back to 1.0x
        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_doubleTapGap);
        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pumpAndSettle();
        expect(
          currentDarkroomZoom(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.02),
        );

        // (e) Keyboard `Tab` toggles chrome, `Esc` restores chrome before exiting, and `TextField` focus guards `Tab` & `F`!
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isTrue);

        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
          reason: 'Escape while chrome is hidden restores chrome first',
        );
        expect(isStudioChromeHidden(), isFalse);

        // Open Overview Info -> Recipe Link inline panel and focus its TextField: Tab & F must NOT hide chrome while typing!
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pump(_settlePump);
        final deepLinkToggle = find.byKey(
          const Key('darkroom_toggle_deeplink_button'),
        );
        await tester.ensureVisible(deepLinkToggle);
        await tester.pump();
        await tester.tap(deepLinkToggle);
        await tester.pump(_settlePump);
        final deepLinkField = find.byKey(
          const Key('recipe_deep_link_text_field'),
        );
        await tester.ensureVisible(deepLinkField);
        await tester.pump();
        await tester.tap(deepLinkField);
        await tester.pump();
        expect(FilmicCameraApp.isTextInputActive(), isTrue);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isFalse);

        // Unfocus TextField and close drawer
        FocusManager.instance.primaryFocus?.unfocus();
        await tester.pump();
        await tester.tap(find.byKey(_closeActiveDrawerKey));
        await tester.pump(_settlePump);

        // (f) Film Lab: single-tap shelf dismiss + single-tap chrome toggle (0px jump) + F and Tab shortcuts!
        controller
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isFalse);

        // Open Import shelf in Stocks -> 1st single-tap on canvas closes shelf, 2nd hides chrome, 3rd restores!
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pump(_settlePump);
        expect(find.byType(FilmRecipeImportShelf), findsOneWidget);

        expect(find.byKey(_filmLabLoupeKey), findsOneWidget);
        final filmLabRectBefore = tester.getRect(find.byKey(_filmLabLoupeKey));
        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pump(_settlePump);
        expect(find.byType(FilmRecipeImportShelf), findsNothing);
        expect(isStudioChromeHidden(), isFalse);

        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isTrue);
        expect(
          tester.getRect(find.byKey(_filmLabLoupeKey)),
          equals(Offset.zero & _tabletLandscape1024x768),
          reason:
              'Film Lab single-tap hide expands bounded split preview full-bleed',
        );

        await tester.tapAt(safePhotoTapPoint);
        await tester.pump(_singleTapConfirmPump);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isFalse);
        expect(
          tester.getRect(find.byKey(_filmLabLoupeKey)),
          equals(filmLabRectBefore),
          reason:
              'Film Lab single-tap restore returns cleanly left of side dock',
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isTrue);

        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isFalse);

        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isTrue);

        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump(_settlePump);
        expect(isStudioChromeHidden(), isFalse);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '5. Floating Viewfinder tablet deck keeps translucent film-stock strip & crisp low blur',
      (tester) async {
        await _pumpStudioWithTwoCaptures(tester, _tabletLandscape1024x768);
        final deckFinder = find.byKey(
          const Key('viewfinder_tablet_control_deck'),
        );
        expect(deckFinder, findsOneWidget);
        final frostedFinder = find.descendant(
          of: deckFinder,
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        expect(frostedFinder, findsOneWidget);
        final frosted = tester.widget<FilmicFrostedOverlaySurface>(
          frostedFinder,
        );
        expect(frosted.surfaceAlpha, lessThan(_maxAllowedFrostedAlpha));
        expect(frosted.surfaceAlpha, greaterThan(_minExpectedFrostedAlpha));
        expect(
          frosted.blurSigma,
          lessThanOrEqualTo(_maxAllowedFrostedBlurSigma),
        );
        _assertZeroOpaqueChildBoxesBlockingBlur(
          tester,
          frostedFinder,
          contextReason: 'Viewfinder floating deck & QuickFilmStockStrip',
        );
      },
    );
  });
}
