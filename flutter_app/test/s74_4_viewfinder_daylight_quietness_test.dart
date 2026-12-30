import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_rangefinder_top_plate.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _foldCoverViewport = Size(411.0, 797.0);
const Size _proMaxViewport = Size(430.0, 932.0);
const EdgeInsets _foldSafeInsets = EdgeInsets.only(top: 51.0, bottom: 24.0);
const Duration _settleDuration = Duration(milliseconds: 250);
const double _manualNegativeEvOverride = -1.0;
const double _layoutEpsilon = 0.6;
const double _maxFilmSimToZoomTextGapDp = 25.0;
const double _tightDisplayZoomBelowFrameDp = 148.0;
const String _savedRecipeFileName = 'quiet-daylight-test.filmic';
const String _savedRecipeDisplayName = 'Quiet Daylight';
const String _minimalFilmicJson = '{}';

Future<ProviderContainer> _pumpViewfinderApp(
  WidgetTester tester,
  Size viewport, {
  EdgeInsets mediaPadding = EdgeInsets.zero,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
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

  final Widget root = mediaPadding == EdgeInsets.zero
      ? const FilmicCameraApp()
      : MediaQuery(
          data: MediaQueryData(
            size: viewport,
            padding: mediaPadding,
            viewPadding: mediaPadding,
          ),
          child: const FilmicCameraApp(),
        );
  await tester.pumpWidget(
    UncontrolledProviderScope(container: container, child: root),
  );
  await tester.pump(_settleDuration);
  return container;
}

bool _hasAnyBorder(Decoration? decoration) => switch (decoration) {
  final BoxDecoration box => box.border != null,
  _ => false,
};

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S74.4 — Daylight Viewfinder Quietness & Spacing', () {
    testWidgets(
      '1. Resting TopTelemetryPlate keeps exposure readout, iris icon, and EV reset in calm monochrome gray even with -1.0 EV and AE limits',
      (tester) async {
        final container = await _pumpViewfinderApp(tester, _proMaxViewport);
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..selectFilmStock(FilmStockId.standard)
              ..setExposureCompensation(_manualNegativeEvOverride)
              ..setMaxIsoPreset(MaxIsoPreset.iso800);
        await tester.pump(_settleDuration);

        final readoutFinder = find.byKey(
          FilmicViewfinderKeys.topExposureReadoutText,
        );
        final readout = tester.widget<Text>(readoutFinder);
        expect(readout.data, contains('-1.0 EV'));
        expect(
          readout.style?.color,
          equals(FilmicColors.seleniumSecondary),
          reason:
              'Resting exposure readout must stay calm monochrome gray, never orange',
        );
        expect(readout.style?.fontWeight, equals(FontWeight.w500));

        final irisFinder = find.descendant(
          of: find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
          matching: find.byType(ApertureIrisIcon),
        );
        expect(
          tester.widget<ApertureIrisIcon>(irisFinder).color,
          equals(FilmicColors.seleniumSecondary),
        );

        final resetIconFinder = find.descendant(
          of: find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton),
          matching: find.byType(ResetRecipeVectorIcon),
        );
        expect(
          tester.widget<ResetRecipeVectorIcon>(resetIconFinder).color,
          equals(FilmicColors.seleniumSecondary),
        );

        // Opening ManualDialsStrip switches readout & iris cleanly to silverHalidePrimary (still zero orange).
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pump(_settleDuration);
        expect(
          tester.widget<Text>(readoutFinder).style?.color,
          equals(FilmicColors.silverHalidePrimary),
        );
        expect(
          tester.widget<ApertureIrisIcon>(irisFinder).color,
          equals(FilmicColors.silverHalidePrimary),
        );
        controller.toggleManualDials();
        await tester.pump(_settleDuration);
      },
    );

    testWidgets(
      '2. QuickFilmStockStrip renders active brass tally under selected film sim and zero deck horizontal hairlines or borders',
      (tester) async {
        final container = await _pumpViewfinderApp(
          tester,
          _foldCoverViewport,
          mediaPadding: _foldSafeInsets,
        );
        final state = container.read(filmicStudioControllerProvider);
        final savedEntry = SavedFilmicRecipeEntry(
          fileName: _savedRecipeFileName,
          filePath: '/tmp/$_savedRecipeFileName',
          recipe: state.activeRecipe.copyWith(name: _savedRecipeDisplayName),
          rawFilmicContent: _minimalFilmicJson,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..selectFilmStock(FilmStockId.standard);
        await tester.pump(_settleDuration);

        final stripFinder = find.byKey(
          FilmicViewfinderKeys.quickFilmStockStrip,
        );
        final activeTallies = find
            .descendant(
              of: stripFinder,
              matching: find.byType(FilmicBrassTally),
            )
            .evaluate()
            .map((e) => e.widget as FilmicBrassTally)
            .where((t) => t.isActive)
            .toList(growable: false);
        expect(
          activeTallies,
          hasLength(1),
          reason:
              'Exactly one active film sim should display the unified brass tally inside QuickFilmStockStrip',
        );
        for (final containerEl
            in find
                .descendant(of: stripFinder, matching: find.byType(Container))
                .evaluate()) {
          final c = containerEl.widget as Container;
          expect(_hasAnyBorder(c.decoration), isFalse);
          expect(_hasAnyBorder(c.foregroundDecoration), isFalse);
        }

        // Verify TopTelemetryPlate, ShutterControlDeck root bars, and resting circular deck buttons carry zero border outlines.
        for (final scope in <Finder>[
          find.byType(TopTelemetryPlate),
          find.byType(ShutterControlDeck),
          find.byType(FlipCameraDeckButton),
          find.byType(FilmLabLauncherButton),
        ]) {
          final rootContainer = tester.widget<Container>(
            find.descendant(of: scope, matching: find.byType(Container)).first,
          );
          expect(_hasAnyBorder(rootContainer.decoration), isFalse);
          expect(_hasAnyBorder(rootContainer.foregroundDecoration), isFalse);
        }
        final recordBody = tester.widget<AnimatedContainer>(
          find.byKey(FilmicViewfinderKeys.quickVideoRecordButtonBody),
        );
        expect(_hasAnyBorder(recordBody.decoration), isFalse);

        // Also check QuickFilmStockStrip with an active SavedFilmicRecipeEntry:
        // brand mark stays silverHalidePrimary and exactly one active tally renders on the saved pill.
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: QuickFilmStockStrip(
                catalog: state.filmStockCatalog,
                activeStockId: FilmStockId.standard,
                savedFilmicRecipes: <SavedFilmicRecipeEntry>[savedEntry],
                activeRecipeName: _savedRecipeDisplayName,
                onSelectStock: controller.selectFilmStock,
              ),
            ),
          ),
        );
        await tester.pump();
        final savedBrandMark = tester.widget<FilmicBrandMarkVectorIcon>(
          find.byType(FilmicBrandMarkVectorIcon),
        );
        expect(savedBrandMark.color, equals(FilmicColors.silverHalidePrimary));
        expect(
          savedBrandMark.accentColor,
          equals(FilmicColors.silverHalidePrimary),
        );
        final activeSavedTallies = find
            .byType(FilmicBrassTally)
            .evaluate()
            .map((e) => e.widget as FilmicBrassTally)
            .where((t) => t.isActive)
            .toList(growable: false);
        expect(activeSavedTallies, hasLength(1));
      },
    );

    testWidgets(
      '3. Film-sim strip sits tightly above zoom row, unselected focal indicators & AF stay monochrome, and compact solver clamps monotonically',
      (tester) async {
        for (final (viewport, insets) in const <(Size, EdgeInsets)>[
          (_proMaxViewport, EdgeInsets.zero),
          (_foldCoverViewport, _foldSafeInsets),
        ]) {
          await _pumpViewfinderApp(tester, viewport, mediaPadding: insets);

          final stripRect = tester.getRect(
            find.byKey(FilmicViewfinderKeys.quickFilmStockStrip),
          );
          final standardTextRect = tester.getRect(
            find.descendant(
              of: find.byKey(FilmicViewfinderKeys.quickStock('standard')),
              matching: find.byType(Text),
            ),
          );
          final lens24Finder = find.byKey(FilmicViewfinderKeys.lensPill('24'));
          final lens24Rect = tester.getRect(lens24Finder);
          final lens24TextRect = tester.getRect(
            find.descendant(of: lens24Finder, matching: find.byType(Text)),
          );

          expect(
            lens24Rect.top - stripRect.bottom,
            lessThanOrEqualTo(_layoutEpsilon),
            reason:
                '$viewport QuickFilmStockStrip must sit flush above zoom strip without extra gap',
          );
          expect(
            lens24TextRect.top - standardTextRect.bottom,
            lessThan(_maxFilmSimToZoomTextGapDp),
            reason:
                '$viewport visual text-to-text spacing between film sim and zoom must stay compact',
          );

          // Resting AF omits the redundant AF badge completely (manual focus only).
          expect(
            find.byKey(FilmicViewfinderKeys.zoneFocusDofBadge),
            findsNothing,
          );

          // Unselected optical focal-stop indicators must not paint brass dots.
          for (final barEl
              in find.byType(LensOpticalCropIndicatorBar).evaluate()) {
            final bar = barEl.widget as LensOpticalCropIndicatorBar;
            if (!bar.isSelected) {
              for (final childContainer
                  in find
                      .descendant(
                        of: find.byElementPredicate(
                          (el) => identical(el, barEl),
                        ),
                        matching: find.byType(Container),
                      )
                      .evaluate()) {
                final c = childContainer.widget as Container;
                final boxColor = switch (c.decoration) {
                  final BoxDecoration d => d.color,
                  _ => c.color,
                };
                expect(
                  boxColor,
                  isNot(equals(FilmicColors.brassDialAccent)),
                  reason:
                      'Unselected focal stops must stay monochrome without orange dots',
                );
              }
            }
          }
        }

        // Monotonic compact solver check when availableBelowFrame < minTotal (e.g. display zoom).
        final full = RestingPortraitDeckMetrics.standard(
          hideFilmStockStrip: false,
          showDeckLensChrome: true,
        );
        final solvedTight = RestingPortraitDeckMetrics.solve(
          isCompactEligible: true,
          availableBelowFrame: _tightDisplayZoomBelowFrameDp,
          hideFilmStockStrip: false,
          showDeckLensChrome: true,
        );
        expect(
          solvedTight.totalControlsHeight,
          lessThan(full.totalControlsHeight),
        );
        expect(
          solvedTight.filmStockStripHeight,
          closeTo(LayoutConstants.compactFilmStockStripHeight, _layoutEpsilon),
        );
      },
    );
  });
}
