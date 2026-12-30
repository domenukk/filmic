import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/viewfinder/deck_panel_sheet.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_setting_toast.dart';
import 'package:filmic/src/rust/frb_generated.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneLogicalSize = Size(402.0, 874.0);
const double _phoneDevicePixelRatio = 3.0;
const Duration _settle = Duration(milliseconds: 400);
const double _settingsScrollStep = 200.0;
const double _cropStopMinFactor = 1.01;

const Key _filmStrip = Key('viewfinder_quick_film_stock_strip');
const Key _filmLabNav = Key('workspace_nav_filmLab');
const Key _grabber = Key('deck_panel_grabber');
const Key _dialsToggle = Key('toggle_manual_dials_button');
const Key _toolsToggle = Key('toggle_viewfinder_tools_button');
const Key _aspectToggle = Key('top_aspect_selector_button');
const Key _formatTile = Key('capture_mode_toggle_button');
const Key _scopesTile = Key('assist_toggle_scopes_hud');
const Key _toolsPanel = Key('deck_panel_camera_tools');
const Key _framingViewFrameLinesKey = Key('settings_framing_view_frameLines');
const Key _filmLabTitle = Key('film_lab_title');
const Key _filmLabSheetDragHandle = Key('film_lab_sheet_drag_handle');
const Key _gpsOpenSettingsButton = Key('gps_open_system_settings_button');

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });
  tearDownAll(RustLib.dispose);

  Future<ProviderContainer> pumpViewfinder(
    WidgetTester tester, {
    bool useBench = true,
  }) async {
    tester.view.physicalSize = _phoneLogicalSize * _phoneDevicePixelRatio;
    tester.view.devicePixelRatio = _phoneDevicePixelRatio;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final container = createTestContainer();
    addTearDown(container.dispose);
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const FilmicCameraApp(),
      ),
    );
    await tester.pump(_settle);
    if (useBench) {
      await tester.runAsync(() => selectCalibrationBench(container));
      await tester.pump(_settle);
    }
    await tester.pump(_settle);
    return container;
  }

  Future<void> tapKey(WidgetTester tester, Key key) async {
    await tester.tap(find.byKey(key));
    await tester.pump(_settle);
  }

  FilmicStudioState stateOf(ProviderContainer container) =>
      container.read(filmicStudioControllerProvider);

  String? toastText(WidgetTester tester) {
    final toast = find.byKey(ViewfinderSettingToast.toastKey);
    return toast.evaluate().isEmpty ? null : tester.widget<Text>(toast).data;
  }

  group('Film Lab entry on the shutter deck', () {
    testWidgets(
      'Film Lab stays in the symmetric bottom-right shutter slot without crowding the stock strip',
      (tester) async {
        final container = await pumpViewfinder(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        final button = find.byKey(_filmLabNav);
        expect(button, findsOneWidget);
        expect(
          find.descendant(of: find.byKey(_filmStrip), matching: button),
          findsNothing,
          reason: 'stock strip stays full-width and uncluttered',
        );
        // Bottom-right corner of the shutter deck, full touch target.
        final rect = tester.getRect(button);
        expect(rect.left, greaterThan(_phoneLogicalSize.width / 2.0));
        expect(rect.top, greaterThan(_phoneLogicalSize.height * 0.75));
        expect(
          rect.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          rect.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        await tester.tap(button);
        await tester.pump(_settle);
        expect(stateOf(container).activeWorkspace, WorkspaceTab.filmLab);
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settle);
      },
    );

    testWidgets('long-pressing a stock still opens Film Lab', (tester) async {
      final container = await pumpViewfinder(tester);
      final state = stateOf(container);
      final activeSlug = state.activeStockPreset.slug;
      await tester.longPress(find.byKey(Key('quick_stock_$activeSlug')));
      await tester.pump(_settle);
      expect(stateOf(container).activeWorkspace, WorkspaceTab.filmLab);
      container
          .read(filmicStudioControllerProvider.notifier)
          .selectWorkspace(WorkspaceTab.viewfinder);
      await tester.pump(_settle);
    });

    testWidgets(
      'while a panel covers the strip the shutter deck keeps the same Film Lab button in place',
      (tester) async {
        final container = await pumpViewfinder(tester);
        await tapKey(tester, _toolsToggle);
        expect(find.byKey(_toolsPanel), findsOneWidget);
        expect(find.byKey(_filmLabNav), findsOneWidget);

        await tapKey(tester, _filmLabNav);
        expect(stateOf(container).activeWorkspace, WorkspaceTab.filmLab);
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settle);
      },
    );
  });

  group('Deck panels name themselves', () {
    void expectCleanGrabberWithSemantics(
      WidgetTester tester,
      DeckPanelKind kind,
    ) {
      final grabber = find.byKey(_grabber);
      expect(grabber, findsOneWidget, reason: '$kind shows grabber');
      // Clean centered pill without cramped corner text; accessible label announces panel name.
      expect(
        find.descendant(of: grabber, matching: find.byType(Text)),
        findsNothing,
      );
      expect(
        tester.getSize(grabber).height,
        LayoutConstants.deckPanelGrabberHeight,
      );
      expect(tester.getSemantics(grabber).label, startsWith(kind.title!));
    }

    testWidgets(
      'every deck panel exposes its name semantically with a clean grabber',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          final container = await pumpViewfinder(tester);
          expect(find.byKey(_grabber), findsNothing);

          await tapKey(tester, _dialsToggle);
          expectCleanGrabberWithSemantics(tester, DeckPanelKind.manualDials);

          await tapKey(tester, _toolsToggle);
          expectCleanGrabberWithSemantics(tester, DeckPanelKind.cameraTools);

          await tapKey(tester, _formatTile);
          expectCleanGrabberWithSemantics(tester, DeckPanelKind.formatMenu);
          await tapKey(tester, _toolsToggle);
          expect(find.byKey(_grabber), findsNothing);

          await tapKey(tester, _aspectToggle);
          expectCleanGrabberWithSemantics(tester, DeckPanelKind.aspectPicker);

          await tapKey(tester, _toolsToggle);
          await tapKey(tester, _scopesTile);
          expect(stateOf(container).showLiveScopes, isTrue);
          expectCleanGrabberWithSemantics(tester, DeckPanelKind.liveScopes);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    test('every panel kind except the resting strip has a distinct title', () {
      final titles = <String>{};
      for (final kind in DeckPanelKind.values) {
        if (kind == DeckPanelKind.none) {
          expect(kind.title, isNull);
          continue;
        }
        expect(kind.title, isNotEmpty);
        expect(titles.add(kind.title!), isTrue, reason: '$kind title unique');
      }
    });

    test('grabber header matches the deck height estimate', () {
      expect(
        DeckPanelSheet.headerHeight(showGrabberPill: true, hasTitle: true),
        LayoutConstants.deckPanelGrabberHeight,
      );
      expect(
        DeckPanelSheet.headerHeight(showGrabberPill: false, hasTitle: true),
        LayoutConstants.deckPanelCompactGrabberHitHeight,
      );
      expect(
        DeckPanelSheet.headerHeight(showGrabberPill: false, hasTitle: false),
        LayoutConstants.deckPanelCompactGrabberHitHeight,
      );
    });

    testWidgets('the height estimate matches the rendered titled panel', (
      tester,
    ) async {
      final container = await pumpViewfinder(tester);
      await tapKey(tester, _toolsToggle);
      final state = stateOf(container);
      const shutterBarHeight = LayoutConstants.bottomDeckHeight;
      final withPanel = ViewfinderBottomDeck.estimateActiveBottomDeckHeight(
        studioState: state,
        liveFrame: state.liveFrame,
        showLiveScopes: false,
        showToolsBar: true,
        showManualDials: false,
        hideFilmStockStrip: false,
        showDeckLensChrome: false,
        shutterBarHeight: shutterBarHeight,
      );
      final panelHeight = tester.getSize(find.byKey(_toolsPanel)).height;
      expect(
        withPanel,
        closeTo(
          LayoutConstants.topTelemetryPlateHeight +
              panelHeight +
              shutterBarHeight,
          1.0,
        ),
      );
    });
  });

  group('Controls never fail silently', () {
    Future<void> openFramingSetting(
      WidgetTester tester,
      ProviderContainer container,
    ) async {
      container
          .read(filmicStudioControllerProvider.notifier)
          .selectWorkspace(WorkspaceTab.diagnostics);
      await tester.pump(_settle);
      await tester.pump(_settle);
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings_framing_view_frameLines')),
        _settingsScrollStep,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pump(_settle);
    }

    testWidgets(
      'framing view stays hidden at 1x full frame when it has no visual effect',
      (tester) async {
        final container = await pumpViewfinder(tester);
        expect(stateOf(container).framingViewModeHasVisibleEffect, isFalse);

        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_settle);
        await tester.pump(_settle);
        expect(find.byKey(_framingViewFrameLinesKey), findsNothing);
      },
    );

    testWidgets('framing view appears and stores choice once view is cropped', (
      tester,
    ) async {
      final container = await pumpViewfinder(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final cropStop = stateOf(container).focalStops
          .where((stop) => stop.cropFactor > _cropStopMinFactor)
          .firstOrNull;
      expect(cropStop, isNotNull, reason: 'bench exposes a digital crop stop');
      controller.selectFocalStop(cropStop!);
      await tester.pump(_settle);
      expect(stateOf(container).framingViewModeHasVisibleEffect, isTrue);

      await openFramingSetting(tester, container);
      expect(find.byKey(_framingViewFrameLinesKey), findsOneWidget);
      final before = stateOf(container).framingViewMode;
      final target = FramingViewMode.values.firstWhere((m) => m != before);
      await tapKey(tester, Key('settings_framing_view_${target.name}'));
      expect(stateOf(container).framingViewMode, target);
    });

    testWidgets(
      'top-plate badge taps are confirmed by a toast even with no sheet open',
      (tester) async {
        final container = await pumpViewfinder(tester);
        container
            .read(filmicStudioControllerProvider.notifier)
            .cycleSelfTimer();
        await tester.pump();
        await tester.pump();
        expect(toastText(tester), startsWith('TIMER'));
        await tester.pump(const Duration(seconds: 2));
        expect(toastText(tester), isNull);

        final badge = find.byKey(const Key('top_self_timer_badge'));
        expect(badge, findsOneWidget);
        final timerBefore = stateOf(container).selfTimer;
        await tester.tap(badge);
        await tester.pump();
        await tester.pump();
        expect(stateOf(container).selfTimer, isNot(timerBefore));
        expect(toastText(tester), startsWith('TIMER'));
        await tester.pump(const Duration(seconds: 2));
      },
    );

    testWidgets(
      'Scopes says why it cannot open without a live image instead of '
      'closing the tools sheet onto nothing',
      (tester) async {
        final container = await pumpViewfinder(tester, useBench: false);
        expect(stateOf(container).liveFrame, isNull);

        await tapKey(tester, _toolsToggle);
        expect(find.byKey(_toolsPanel), findsOneWidget);
        await tester.tap(find.byKey(_scopesTile));
        await tester.pump();
        await tester.pump();
        expect(
          toastText(tester),
          StringConstants.settingToastScopesUnavailable.toUpperCase(),
        );
        expect(stateOf(container).showLiveScopes, isFalse);
        expect(find.byKey(_toolsPanel), findsOneWidget);
        await tester.pump(const Duration(seconds: 2));
      },
    );
  });

  group('Film Lab section titles and GPS Settings recovery', () {
    testWidgets(
      'Film Lab drag handle engraves the active section title with zero extra height',
      (tester) async {
        final container = await pumpViewfinder(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tapKey(tester, _filmLabNav);
        expect(stateOf(container).activeWorkspace, WorkspaceTab.filmLab);

        void expectFilmLabTitle(String expected) {
          if (expected == FilmLabSection.filmStocks.title) {
            expect(
              find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
              findsOneWidget,
            );
          } else {
            final titleFinder = find.byKey(_filmLabTitle);
            expect(titleFinder, findsOneWidget);
            expect(
              tester.widget<Semantics>(titleFinder).properties.label,
              expected,
            );
          }
          final grabberFinder = find.byKey(_filmLabSheetDragHandle);
          expect(
            tester.getSize(grabberFinder).height,
            LayoutConstants.filmLabSheetGrabberHeight,
          );
          expect(
            find.descendant(of: grabberFinder, matching: find.byType(Text)),
            findsNothing,
          );
        }

        expectFilmLabTitle(FilmLabSection.filmStocks.title);

        await tapKey(
          tester,
          Key('film_lab_section_${FilmLabSection.toneCurves.code}'),
        );
        expectFilmLabTitle(FilmLabSection.toneCurves.title);

        await tapKey(
          tester,
          Key('film_lab_section_${FilmLabSection.hslColorMixer.code}'),
        );
        expectFilmLabTitle(FilmLabSection.hslColorMixer.title);

        controller.updateRecipe(
          stateOf(container).activeRecipe.copyWith(contrast: 1.16),
        );
        await tester.pump(_settle);
        await tester.longPress(find.byKey(const Key('film_lab_undo_button')));
        await tester.pump(_settle);
        expectFilmLabTitle(FilmicFilmLabStrings.filmLabHistorySheetTitle);

        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settle);
      },
    );

    testWidgets(
      'Settings offers Open Settings when GPS permission is denied on iOS',
      (tester) async {
        debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
        try {
          final deniedGps = DeterministicGpsLocationService(
            initial: const GpsLocationSnapshot.denied('Denied by user'),
            permissionGrantedOverride: false,
          );
          addTearDown(deniedGps.dispose);

          tester.view.physicalSize = _phoneLogicalSize * _phoneDevicePixelRatio;
          tester.view.devicePixelRatio = _phoneDevicePixelRatio;
          addTearDown(tester.view.resetPhysicalSize);
          addTearDown(tester.view.resetDevicePixelRatio);

          final container = createTestContainer(
            extraOverrides: <Override>[gpsLocationOverride(deniedGps)],
          );
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_settle);
          await tester.runAsync(() => selectCalibrationBench(container));
          await tester.pump(_settle);

          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          )..selectWorkspace(WorkspaceTab.diagnostics);
          await tester.pump(_settle);

          await tester.scrollUntilVisible(
            find.byKey(const Key('gps_tagging_on')),
            _settingsScrollStep,
            scrollable: find.byType(Scrollable).first,
          );
          await tester.pump(_settle);
          expect(find.byKey(_gpsOpenSettingsButton), findsNothing);

          await tapKey(tester, const Key('gps_tagging_on'));
          await tester.pump(_settle);
          expect(stateOf(container).gpsFixStatus, GpsFixStatus.denied);

          await tester.scrollUntilVisible(
            find.byKey(_gpsOpenSettingsButton),
            _settingsScrollStep,
            scrollable: find.byType(Scrollable).first,
          );
          await tester.pump(_settle);
          expect(find.byKey(_gpsOpenSettingsButton), findsOneWidget);

          controller.setGpsTaggingMode(GpsTaggingMode.off);
          await tester.pump(_settle);
          expect(find.byKey(_gpsOpenSettingsButton), findsNothing);
        } finally {
          debugDefaultTargetPlatformOverride = null;
        }
      },
    );
  });
}
