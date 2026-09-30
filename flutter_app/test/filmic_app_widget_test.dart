import 'package:filmic_flutter/main.dart';
import 'package:filmic_flutter/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmicCameraApp Phone-First Camera & Darkroom UI', () {
    testWidgets(
      'Phone portrait camera layout renders dominant viewfinder (>70% height) and minimal controls',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        await tester.pumpWidget(
          const ProviderScope(
            child: FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // ViewfinderCanvas must be the dominant centerpiece (>650px tall on a 932px phone screen).
        final vfSize = tester.getSize(find.byType(ViewfinderCanvas));
        expect(vfSize.height, greaterThan(650.0));
        expect(vfSize.width, greaterThan(400.0));

        // Verify clean, minimal exposure pill (Chrome 64 starts at native ISO 64) and active stock pill.
        expect(find.textContaining('ISO 64'), findsOneWidget);
        expect(find.text('KR-64'), findsOneWidget);

        // Switch film stock via single-row strip to Tungsten 800T (native ISO 800).
        final cinestillQuickChip = find.byKey(
          const Key('quick_stock_tungsten-800t'),
        );
        await tester.ensureVisible(cinestillQuickChip);
        await tester.tap(cinestillQuickChip);
        await tester.pumpAndSettle();

        expect(find.text('CS-800T'), findsOneWidget);
        expect(find.textContaining('ISO 800'), findsOneWidget);

        // Toggle manual dials strip via top exposure pill and verify all 12 parameters including Grain & Size.
        await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('dial_tab_isoSensitivity')), findsOneWidget);
        expect(find.byKey(const Key('dial_tab_grainAmount')), findsOneWidget);
        expect(find.byKey(const Key('dial_tab_grainRoughness')), findsOneWidget);

        // Select Grain dial in Viewfinder and step it up via rotary dial.
        await tester.tap(find.byKey(const Key('dial_tab_grainAmount')));
        await tester.pumpAndSettle();
        await tester.drag(
          find.byKey(const Key('rotary_dial_gesture_area')),
          const Offset(-64, 0),
        );
        await tester.pumpAndSettle();

        // Close manual dials strip.
        await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
        await tester.pumpAndSettle();

        // Trigger shutter release button.
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pumpAndSettle();

        // Navigate to Film Lab via bottom-right stock pill.
        await tester.tap(find.byKey(const Key('workspace_nav_filmLab')));
        await tester.pumpAndSettle();

        // Verify quick Emulsion Grain dial is directly accessible on the Stocks screen.
        expect(find.byKey(const Key('stocks_quick_grain_dial')), findsOneWidget);

        // Open custom .cube LUT editor and validate in Rust.
        final customLutBtn = find.byKey(
          const Key('toggle_custom_lut_editor_button'),
        );
        await tester.ensureVisible(customLutBtn);
        await tester.tap(customLutBtn);
        await tester.pumpAndSettle();
        final applyLutBtn = find.byKey(
          const Key('validate_and_apply_cube_lut_button'),
        );
        await tester.ensureVisible(applyLutBtn);
        await tester.tap(applyLutBtn);
        await tester.pumpAndSettle();
        expect(
          find.textContaining('3D LUT: Filmic Warm Amber 2x2x2'),
          findsOneWidget,
        );

        // Switch through all 6 Film Lab sub-panels.
        await tester.tap(find.byKey(const Key('film_lab_section_CURVE')));
        await tester.pumpAndSettle();
        expect(find.text('Contrast'), findsOneWidget);

        await tester.tap(find.byKey(const Key('film_lab_section_HSL-8')));
        await tester.pumpAndSettle();
        expect(find.text('Master Sat'), findsOneWidget);

        await tester.tap(find.byKey(const Key('film_lab_section_SPLIT')));
        await tester.pumpAndSettle();
        expect(find.text('Shadow Hue'), findsOneWidget);

        await tester.tap(find.byKey(const Key('film_lab_section_OPTIC')));
        await tester.pumpAndSettle();
        expect(find.text('Grain Strength'), findsOneWidget);
        final grainPresetFinder = find.byKey(const Key('grain_preset_Tri-X 45%'));
        await tester.ensureVisible(grainPresetFinder);
        await tester.pumpAndSettle();
        await tester.tap(grainPresetFinder);
        await tester.pumpAndSettle();
        expect(find.text('45%'), findsWidgets);

        await tester.tap(find.byKey(const Key('film_lab_section_BAYER')));
        await tester.pumpAndSettle();
        expect(find.text('Tonemap'), findsOneWidget);

        // Navigate to Camera Settings from Film Lab top bar and verify zero leaked WGSL details.
        await tester.tap(find.byKey(const Key('workspace_nav_diagnostics')));
        await tester.pumpAndSettle();
        expect(find.text('Camera Settings'), findsOneWidget);
        expect(find.textContaining('.wgsl'), findsNothing);
        expect(find.textContaining('Vulkan'), findsNothing);

        // Return to Camera viewfinder.
        await tester.tap(find.byKey(const Key('workspace_nav_viewfinder')));
        await tester.pumpAndSettle();

        // Open Darkroom via bottom-left roll thumbnail button.
        await tester.tap(find.byKey(const Key('workspace_nav_darkroom')));
        await tester.pumpAndSettle();

        // Open Info sheet in Darkroom and verify RGGB Color Filter metadata.
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pumpAndSettle();
        expect(find.text('RGGB'), findsOneWidget);
        expect(find.text('Color Filter'), findsOneWidget);

        // Trigger 4x Burst stack in Darkroom.
        await tester.tap(find.byKey(const Key('darkroom_burst_stack_button')));
        await tester.pumpAndSettle();
        expect(find.textContaining('FRM-0003'), findsWidgets);
      },
    );

    testWidgets(
      'Snapped photo shutter animation renders curtain flash, confirmation badge, flying contact print, and roll landing bounce',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        await tester.pumpWidget(
          const ProviderScope(
            child: FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Initially 1 capture in roll ('1' badge on workspace_nav_darkroom).
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_darkroom')),
            matching: find.text('1'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('shutter_snap_confirmation_pill')),
          findsNothing,
        );

        // Tap shutter release and step into mid-flight (t ~ 160ms < 364ms landing).
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 160));

        // Confirmation pill should be visible during mid-flight.
        expect(
          find.byKey(const Key('shutter_snap_confirmation_pill')),
          findsOneWidget,
        );
        expect(
          find.textContaining('SNAPPED · FRM-0002 · Chrome 64'),
          findsOneWidget,
        );

        // While the new print is still flying in the air, the bottom-left roll
        // slot preserves the prior count ('1') until landing impact.
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_darkroom')),
            matching: find.text('1'),
          ),
          findsOneWidget,
        );

        // Advance past landing impact (t ~ 400ms >= 365ms landing).
        await tester.pump(const Duration(milliseconds: 240));
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_darkroom')),
            matching: find.text('2'),
          ),
          findsOneWidget,
        );

        // Settle animation completely; overlay confirmation pill disappears cleanly.
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('shutter_snap_confirmation_pill')),
          findsNothing,
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_darkroom')),
            matching: find.text('2'),
          ),
          findsOneWidget,
        );
      },
    );
  });
}
