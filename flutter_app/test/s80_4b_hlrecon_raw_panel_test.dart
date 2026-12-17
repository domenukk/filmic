import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/raw_highlight_reconstruct_section.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _panelViewport = Size(420.0, 960.0);

void _setViewport(WidgetTester tester) {
  tester.view.physicalSize = _panelViewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Widget _wrapPanel({
  required FilmRecipe recipe,
  required ValueChanged<FilmRecipe> onUpdate,
  bool hasBayerRawInput = true,
}) =>
    MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          child: RawSensorPanel(
            recipe: recipe,
            onUpdateRecipe: onUpdate,
            hasBayerRawInput: hasBayerRawInput,
          ),
        ),
      ),
    );

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S80.4b — RawSensorPanel Highlight Reconstruction UI & Layer-1 State',
      () {
    testWidgets(
      'renders borderless 4-mode selector, hides tuning dials when Off, and hides section on non-RAW',
      (tester) async {
        _setViewport(tester);
        var current = const FilmicBridgeService().defaultRecipe();

        await tester.pumpWidget(
          StatefulBuilder(
            builder: (context, setState) => _wrapPanel(
              recipe: current,
              onUpdate: (next) => setState(() => current = next),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final hlDisclosure =
            find.byKey(S92UiPolishKeys.sensorHighlightRecoveryDisclosure);
        expect(hlDisclosure, findsOneWidget);
        await tester.ensureVisible(hlDisclosure);
        await tester.tap(hlDisclosure);
        await tester.pumpAndSettle();

        final sectionFinder =
            find.byKey(FilmicFilmLabKeys.rawHighlightReconstructSection);
        expect(sectionFinder, findsOneWidget);
        expect(
          find.text(S92UiPolishStrings.sensorHighlightRecoveryTitle),
          findsOneWidget,
        );
        for (final mode in HighlightReconstructMode.values) {
          expect(
            find.byKey(
              FilmicFilmLabKeys.rawHighlightReconstructModePill(mode.name),
            ),
            findsOneWidget,
          );
        }

        // Verify zero Border.all / BoxBorder outlines inside RawHighlightReconstructSection.
        final containers = tester.widgetList<Container>(
          find.descendant(
            of: sectionFinder,
            matching: find.byType(Container),
          ),
        );
        for (final container in containers) {
          final dec = container.decoration;
          if (dec is BoxDecoration) {
            expect(dec.border, isNull);
          }
        }
        final animatedContainers = tester.widgetList<AnimatedContainer>(
          find.descendant(
            of: sectionFinder,
            matching: find.byType(AnimatedContainer),
          ),
        );
        for (final container in animatedContainers) {
          final dec = container.decoration;
          if (dec is BoxDecoration) {
            expect(dec.border, isNull);
          }
        }

        // Default Auto mode exposes all 3 tuning dials.
        expect(
          current.highlightReconstruct.mode,
          equals(HighlightReconstructMode.autoPyramid),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.rawHighlightReconstructWhiteScaleDial),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.rawHighlightReconstructDesatDial),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.rawHighlightReconstructSoftnessDial),
          findsOneWidget,
        );

        // Switching to Off updates recipe and hides tuning dials.
        final offPill = find.byKey(
          FilmicFilmLabKeys.rawHighlightReconstructModePill(
            HighlightReconstructMode.off.name,
          ),
        );
        await tester.ensureVisible(offPill);
        await tester.tap(offPill);
        await tester.pumpAndSettle();
        expect(
          current.highlightReconstruct.mode,
          equals(HighlightReconstructMode.off),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.rawHighlightReconstructWhiteScaleDial),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.rawHighlightReconstructDesatDial),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.rawHighlightReconstructSoftnessDial),
          findsNothing,
        );

        // Switching to Pyramid restores all 3 dials and dial callbacks update config.
        final pyramidPill = find.byKey(
          FilmicFilmLabKeys.rawHighlightReconstructModePill(
            HighlightReconstructMode.forcePyramid.name,
          ),
        );
        await tester.ensureVisible(pyramidPill);
        await tester.tap(pyramidPill);
        await tester.pumpAndSettle();
        expect(
          current.highlightReconstruct.mode,
          equals(HighlightReconstructMode.forcePyramid),
        );

        final whiteDial = tester.widget<TactileDialRow>(
          find.ancestor(
            of: find.byKey(
              FilmicFilmLabKeys.rawHighlightReconstructWhiteScaleDial,
            ),
            matching: find.byType(TactileDialRow),
          ),
        );
        whiteDial.onChanged(0.82);
        await tester.pumpAndSettle();
        expect(
            current.highlightReconstruct.whiteLevelScale, closeTo(0.82, 1e-6));
        expect(
          whiteDial.min,
          equals(S79GradingBounds.hlreconMinWhiteLevelScale),
        );
        expect(
          whiteDial.max,
          equals(S79GradingBounds.hlreconMaxWhiteLevelScale),
        );

        final desatDial = tester.widget<TactileDialRow>(
          find.ancestor(
            of: find.byKey(FilmicFilmLabKeys.rawHighlightReconstructDesatDial),
            matching: find.byType(TactileDialRow),
          ),
        );
        desatDial.onChanged(1.45);
        await tester.pumpAndSettle();
        expect(current.highlightReconstruct.desatStrength, closeTo(1.45, 1e-6));

        final softnessDial = tester.widget<TactileDialRow>(
          find.ancestor(
            of: find.byKey(
              FilmicFilmLabKeys.rawHighlightReconstructSoftnessDial,
            ),
            matching: find.byType(TactileDialRow),
          ),
        );
        softnessDial.onChanged(2.10);
        await tester.pumpAndSettle();
        expect(current.highlightReconstruct.softness, closeTo(2.10, 1e-6));

        // Non-RAW input hides the highlight reconstruction section cleanly.
        await tester.pumpWidget(
          _wrapPanel(
            recipe: current,
            onUpdate: (_) {},
            hasBayerRawInput: false,
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(RawHighlightReconstructSection), findsNothing);
      },
    );

    testWidgets(
      'supports Undo/Redo history and persists across selectFilmStock via Layer-1 NegativeDevelopState',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
          ctrl.openSelectedPhotoInFilmLab();
          await Future<void>.delayed(const Duration(milliseconds: 50));
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final initial =
            container.read(filmicStudioControllerProvider).activeRecipe;
        const customHl = HighlightReconstructConfig(
          mode: HighlightReconstructMode.forcePyramid,
          whiteLevelScale: 0.75,
          desatStrength: 1.25,
          softness: 1.75,
        );
        final updated = initial.copyWith(highlightReconstruct: customHl);

        expect(isMonitoringOnlyRecipeDelta(initial, updated), isFalse);
        ctrl.updateRecipe(updated);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .highlightReconstruct,
          equals(customHl),
        );
        expect(
          container.read(filmicStudioControllerProvider).canUndoEdit,
          isTrue,
        );

        expect(ctrl.undoEdit(), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .highlightReconstruct,
          equals(initial.highlightReconstruct),
        );

        expect(ctrl.redoEdit(), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .highlightReconstruct,
          equals(customHl),
        );

        // Switching base film stock preserves Layer-1 highlight reconstruction.
        ctrl.selectFilmStock(FilmStockId.fadedNewsprint);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .highlightReconstruct,
          equals(customHl),
        );
        ctrl.selectFilmStock(FilmStockId.sundayMorning);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .highlightReconstruct,
          equals(customHl),
        );
        expect(
          ctrl.currentEditDocument().negative.highlightReconstruct,
          equals(customHl),
        );
      },
    );
  });
}
