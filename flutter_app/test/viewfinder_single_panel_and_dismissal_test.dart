import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/viewfinder/pro_tool_tile.dart';
import 'package:filmic/src/features/viewfinder/pro_tools_hud.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_setting_toast.dart';
import 'package:filmic/src/rust/frb_generated.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneLogicalSize = Size(402.0, 874.0);
const double _phoneDevicePixelRatio = 3.0;
const Duration _settle = Duration(milliseconds: 400);
const Offset _swipeDown = Offset(0.0, 120.0);
const double _rowTolerance = 2.0;
const double _settingsScrollStep = 200.0;

const Key _dialsPanel = Key('deck_panel_manual_dials');
const Key _toolsPanel = Key('deck_panel_camera_tools');
const Key _scopesPanel = Key('deck_panel_live_scopes');
const Key _grabber = Key('deck_panel_grabber');
const Key _scrim = Key('viewfinder_dismiss_panels_scrim');
const Key _dialsToggle = Key('toggle_manual_dials_button');
const Key _toolsToggle = Key('toggle_viewfinder_tools_button');
const Key _aspectToggle = Key('top_aspect_selector_button');
const Key _aspectStrip = Key('top_aspect_picker_strip');
const Key _filmStrip = Key('viewfinder_quick_film_stock_strip');

/// Counts how many deck panel sheets are mounted (must never exceed one).
int _openPanelCount() => <Key>[
  _dialsPanel,
  _toolsPanel,
  _scopesPanel,
].where((key) => find.byKey(key).evaluate().isNotEmpty).length;

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });
  tearDownAll(RustLib.dispose);

  Future<ProviderContainer> pumpBenchViewfinder(WidgetTester tester) async {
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
    await tester.runAsync(() => selectCalibrationBench(container));
    await tester.pump(_settle);
    await tester.pump(_settle);
    return container;
  }

  Future<void> tapKey(WidgetTester tester, Key key) async {
    await tester.tap(find.byKey(key));
    await tester.pump(_settle);
  }

  testWidgets(
    'deck shows exactly one panel at a time: dials, tools and scopes replace '
    'each other and the film stock strip',
    (tester) async {
      await pumpBenchViewfinder(tester);
      expect(_openPanelCount(), 0);
      expect(find.byKey(_filmStrip), findsOneWidget);

      await tapKey(tester, _dialsToggle);
      expect(find.byKey(_dialsPanel), findsOneWidget);
      expect(find.byKey(_filmStrip), findsNothing);
      expect(
        find.byKey(const Key('exposure_pill_chevron_close')),
        findsOneWidget,
      );

      await tapKey(tester, _toolsToggle);
      expect(find.byKey(_toolsPanel), findsOneWidget);
      expect(find.byKey(_dialsPanel), findsNothing);
      expect(find.byKey(const Key('tools_menu_close_icon')), findsOneWidget);
      expect(_openPanelCount(), 1);

      // Live scopes (opened from inside the tools sheet) take over the slot.
      await tapKey(tester, const Key('assist_toggle_scopes_hud'));
      expect(find.byKey(_scopesPanel), findsOneWidget);
      expect(find.byKey(_toolsPanel), findsNothing);
      expect(_openPanelCount(), 1);

      // Opening the dials closes the scopes again.
      await tapKey(tester, _dialsToggle);
      expect(find.byKey(_dialsPanel), findsOneWidget);
      expect(find.byKey(_scopesPanel), findsNothing);
      expect(_openPanelCount(), 1);
    },
  );

  testWidgets(
    'every deck panel closes by swiping down or tapping its grabber',
    (tester) async {
      final container = await pumpBenchViewfinder(tester);

      await tapKey(tester, _dialsToggle);
      await tester.drag(find.byKey(_grabber), _swipeDown);
      await tester.pump(_settle);
      expect(find.byKey(_dialsPanel), findsNothing);
      expect(find.byKey(_filmStrip), findsOneWidget);

      await tapKey(tester, _toolsToggle);
      await tester.fling(find.byKey(_toolsPanel), _swipeDown, 1200.0);
      await tester.pump(_settle);
      expect(find.byKey(_toolsPanel), findsNothing);

      container
          .read(filmicStudioControllerProvider.notifier)
          .setShowLiveScopes(true);
      await tester.pump(_settle);
      expect(find.byKey(_scopesPanel), findsOneWidget);
      await tapKey(tester, _grabber);
      expect(find.byKey(_scopesPanel), findsNothing);
      expect(
        container.read(filmicStudioControllerProvider).showLiveScopes,
        isFalse,
      );
    },
  );

  testWidgets(
    'a short vertical drag on a panel snaps back instead of closing',
    (tester) async {
      await pumpBenchViewfinder(tester);
      await tapKey(tester, _dialsToggle);
      await tester.timedDrag(
        find.byKey(_dialsPanel),
        const Offset(0.0, 24.0),
        const Duration(milliseconds: 800),
      );
      await tester.pump(_settle);
      expect(find.byKey(_dialsPanel), findsOneWidget);
    },
  );

  testWidgets(
    'tapping the viewfinder stays interactive with Manual Dials open while closing modal tools sheet',
    (tester) async {
      await pumpBenchViewfinder(tester);
      expect(find.byKey(_scrim), findsNothing);

      await tapKey(tester, _dialsToggle);
      expect(find.byKey(_dialsPanel), findsOneWidget);
      expect(
        find.byKey(_scrim),
        findsNothing,
        reason:
            'Manual Dials must not block live viewfinder tap-to-focus / pinch / EV drag with a dismiss scrim',
      );
      await tapKey(tester, _grabber);
      expect(find.byKey(_dialsPanel), findsNothing);

      await tapKey(tester, _toolsToggle);
      expect(find.byKey(_scrim), findsOneWidget);
      await tapKey(tester, _scrim);
      expect(find.byKey(_toolsPanel), findsNothing);
      expect(find.byKey(_scrim), findsNothing);
    },
  );

  testWidgets('aspect picker shares the single pop-out rule', (tester) async {
    await pumpBenchViewfinder(tester);

    await tapKey(tester, _aspectToggle);
    expect(find.byKey(_aspectStrip), findsOneWidget);

    await tapKey(tester, _dialsToggle);
    expect(find.byKey(_aspectStrip), findsNothing);
    expect(find.byKey(_dialsPanel), findsOneWidget);

    await tapKey(tester, _aspectToggle);
    expect(find.byKey(_aspectStrip), findsOneWidget);
    expect(find.byKey(_dialsPanel), findsNothing);

    await tapKey(tester, _scrim);
    expect(find.byKey(_aspectStrip), findsNothing);
  });

  testWidgets('camera tools toggles confirm their new state with a toast', (
    tester,
  ) async {
    await pumpBenchViewfinder(tester);

    await tapKey(tester, _toolsToggle);
    final zebra = find.byKey(const Key('assist_toggle_zebra'));
    final zebraTally = find.descendant(
      of: zebra,
      matching: find.byKey(ProToolTileBody.activeTallyKey),
    );
    final wasOn = zebraTally.evaluate().isNotEmpty;
    await tester.tap(zebra);
    await tester.pump();
    await tester.pump();
    // The brass tally under the caption follows the active state.
    expect(zebraTally.evaluate().isNotEmpty, !wasOn);
    final toast = find.byKey(ViewfinderSettingToast.toastKey);
    expect(toast, findsOneWidget);
    expect((tester.widget<Text>(toast).data ?? '').startsWith('ZEBRA'), isTrue);
    // The toast auto-hides.
    await tester.pump(const Duration(seconds: 2));
    expect(find.byKey(ViewfinderSettingToast.toastKey), findsNothing);
  });

  testWidgets(
    'camera tools sheet is one labelled row of core tools, all on screen',
    (tester) async {
      await pumpBenchViewfinder(tester);
      await tapKey(tester, _toolsToggle);
      final screen = Offset.zero & _phoneLogicalSize;
      const coreTools = <Key>[
        Key('capture_mode_toggle_button'),
        Key('assist_cycle_flash_mode'),
        Key('cycle_self_timer_button'),
        Key('assist_toggle_scopes_hud'),
        Key('assist_toggle_zebra'),
        Key('assist_toggle_peaking'),
        Key('assist_open_settings_button'),
      ];
      final rowTop = tester.getRect(find.byKey(coreTools.first)).top;
      for (final key in coreTools) {
        final rect = tester.getRect(find.byKey(key));
        expect(
          screen.contains(rect.topLeft) && screen.contains(rect.bottomRight),
          isTrue,
          reason: '$key must be fully on screen, got $rect',
        );
        expect(
          rect.top,
          closeTo(rowTop, _rowTolerance),
          reason: '$key must sit in the single core tools row',
        );
      }
      for (final caption in const <String>[
        'JPG+DNG',
        StringConstants.settingToastFlash,
        StringConstants.settingToastTimer,
        StringConstants.proToolScopesLabel,
        StringConstants.settingToastZebra,
        StringConstants.settingToastPeaking,
        StringConstants.proToolSettingsLabel,
      ]) {
        expect(
          find.descendant(
            of: find.byType(ProToolsHudBar),
            matching: find.text(caption),
          ),
          findsOneWidget,
          reason: 'tool caption "$caption"',
        );
      }
      // Secondary assists moved to Camera Settings.
      for (final key in const <Key>[
        Key('assist_toggle_split'),
        Key('assist_toggle_false_color'),
        Key('toggle_framing_view_mode_button'),
        Key('assist_toggle_af_assist_light'),
        Key('assist_cycle_af_tracking'),
        Key('assist_cycle_photo_frame'),
        Key('cycle_grid_mode_button'),
        Key('assist_toggle_level'),
      ]) {
        expect(find.byKey(key), findsNothing, reason: '$key moved to Settings');
      }
    },
  );

  testWidgets('moved assists are reachable in Camera Settings', (tester) async {
    final container = await pumpBenchViewfinder(tester);
    final controller = container.read(filmicStudioControllerProvider.notifier)
      ..selectWorkspace(WorkspaceTab.diagnostics);
    await tester.pump(_settle);
    await tester.pump(_settle);

    Future<void> tapSetting(Key key) async {
      final finder = find.byKey(key);
      await tester.scrollUntilVisible(
        finder,
        _settingsScrollStep,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.tap(finder);
      await tester.pump(_settle);
    }

    await tapSetting(const Key('settings_horizon_level_off'));
    expect(
      container.read(filmicStudioControllerProvider).showLevelIndicator,
      isFalse,
    );
    await tapSetting(const Key('settings_horizon_level_on'));
    expect(
      container.read(filmicStudioControllerProvider).showLevelIndicator,
      isTrue,
    );

    await tapSetting(const Key('settings_grid_mode_goldenRatio'));
    expect(
      container.read(filmicStudioControllerProvider).gridMode,
      ViewfinderGridMode.goldenRatio,
    );

    // Framing View hides at 1x openGate and surfaces once a crop ratio is set.
    final before = container
        .read(filmicStudioControllerProvider)
        .framingViewMode;
    final target = FramingViewMode.values.firstWhere((m) => m != before);
    expect(
      find.byKey(Key('settings_framing_view_${target.name}')),
      findsNothing,
    );
    controller.setFramingAspectRatio(FramingAspectRatio.ratio3x2);
    await tester.pump(_settle);
    await tapSetting(Key('settings_framing_view_${target.name}'));
    expect(
      container.read(filmicStudioControllerProvider).framingViewMode,
      target,
    );

    // Split Compare lives in the Film Lab header.
    controller.selectWorkspace(WorkspaceTab.filmLab);
    await tester.pump(_settle);
    await tapKey(tester, FilmicFilmLabKeys.filmLabToggleSplitButton);
    expect(
      container.read(filmicStudioControllerProvider).splitCompareEnabled,
      isTrue,
    );
    await tapKey(tester, FilmicFilmLabKeys.filmLabToggleSplitButton);
    expect(
      container.read(filmicStudioControllerProvider).splitCompareEnabled,
      isFalse,
    );

    // False Color lives inside ScopesHudPanel.
    controller.selectWorkspace(WorkspaceTab.viewfinder);
    await tester.pump(_settle);
    await tapKey(tester, _toolsToggle);
    await tapKey(tester, const Key('assist_toggle_scopes_hud'));
    await tapKey(tester, FilmicSettingsKeys.scopesToggleFalseColorButton);
    expect(
      container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .falseColorEnabled,
      isTrue,
    );
  });

  testWidgets(
    'sheets share one grammar: dials have one control per value, the aspect '
    'picker lives in the deck slot, scopes have no extra close button',
    (tester) async {
      await pumpBenchViewfinder(tester);

      await tapKey(tester, _dialsToggle);
      // Vernier wheel only; no duplicate row of preset pills.
      expect(find.byKey(const Key('dial_step_up_button')), findsOneWidget);
      expect(find.byKey(const Key('ev_quick_chip_0.0')), findsNothing);
      expect(
        find.byKey(const Key('toggle_smart_awb_mode_button')),
        findsNothing,
      );
      // Auto exposure is a labelled switch; long-press jumps straight to
      // Camera Settings where Max ISO / Min Shutter limits live.
      expect(
        find.descendant(
          of: find.byKey(const Key('toggle_auto_exposure_button')),
          matching: find.text(StringConstants.dialAutoModeLabel),
        ),
        findsOneWidget,
      );
      await tester.longPress(
        find.byKey(const Key('toggle_auto_exposure_button')),
      );
      await tester.pump(_settle);
      expect(find.text(StringConstants.settingsTitle), findsOneWidget);
      await tapKey(tester, const Key('workspace_nav_viewfinder'));
      await tester.pump(_settle);

      await tapKey(tester, _aspectToggle);
      expect(find.byKey(const Key('deck_panel_aspect_picker')), findsOneWidget);
      expect(find.byKey(_aspectStrip), findsOneWidget);
      await tester.drag(find.byKey(_grabber), _swipeDown);
      await tester.pump(_settle);
      expect(find.byKey(_aspectStrip), findsNothing);

      await tapKey(tester, _toolsToggle);
      await tapKey(tester, const Key('assist_toggle_scopes_hud'));
      expect(find.byKey(_scopesPanel), findsOneWidget);
      // 3 core scope modes only (Dual, RGB Parade, Vectorscope).
      expect(
        find.byKey(const Key('scope_mode_pill_dualScopes')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('scope_mode_pill_rgbParade')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('scope_mode_pill_vectorscope')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('scope_mode_pill_rgbParadeHistogram')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('scope_mode_pill_lumaWaveformIre')),
        findsNothing,
      );
      expect(find.byKey(const Key('scope_mode_pill_minimalHud')), findsNothing);
    },
  );

  testWidgets(
    'format sheet replaces tools in the single deck slot and closes via grabber, '
    'swipe down, close button, or viewfinder tap',
    (tester) async {
      await pumpBenchViewfinder(tester);

      // Shutter button clears the bottom viewport edge for OS home indicator.
      final shutterRect = tester.getRect(
        find.byKey(const Key('shutter_release_button')),
      );
      expect(
        _phoneLogicalSize.height - shutterRect.bottom,
        greaterThanOrEqualTo(14.0),
      );

      await tapKey(tester, _toolsToggle);
      await tapKey(tester, const Key('capture_mode_toggle_button'));
      expect(find.byKey(const Key('deck_panel_format_menu')), findsOneWidget);
      expect(find.byKey(const Key('capture_format_sheet')), findsOneWidget);
      expect(find.byKey(_toolsPanel), findsNothing);
      expect(find.byKey(const Key('tools_menu_close_icon')), findsOneWidget);

      // Swipe down dismisses the format sheet.
      await tester.drag(find.byKey(_grabber), _swipeDown);
      await tester.pump(_settle);
      expect(find.byKey(const Key('deck_panel_format_menu')), findsNothing);
      expect(find.byKey(_filmStrip), findsOneWidget);

      // Close icon (`✕`) dismisses it straight back to the viewfinder.
      await tapKey(tester, _toolsToggle);
      await tapKey(tester, const Key('capture_mode_toggle_button'));
      expect(find.byKey(const Key('deck_panel_format_menu')), findsOneWidget);
      await tapKey(tester, _toolsToggle);
      expect(find.byKey(const Key('deck_panel_format_menu')), findsNothing);
      expect(find.byKey(_toolsPanel), findsNothing);

      // Tap on viewfinder scrim dismisses it.
      await tapKey(tester, _toolsToggle);
      await tapKey(tester, const Key('capture_mode_toggle_button'));
      await tapKey(tester, _scrim);
      expect(find.byKey(const Key('deck_panel_format_menu')), findsNothing);
    },
  );
}
