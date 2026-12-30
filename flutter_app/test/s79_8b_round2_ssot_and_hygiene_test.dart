import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/constants/s91_lut_and_spectral_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_interactive_edit_scope.dart';
import 'package:filmic/src/features/film_lab/film_lab_lut_library_shelf.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/spectral_filter_and_emulsion_section.dart';
import 'package:filmic/src/rust/api/ssot_recipe/edit_doc_api.dart' as rust_ssot;
import 'package:filmic/src/rust/color_science/lut_3d.dart';
import 'package:filmic/src/rust/color_science/spectral_filter.dart';
import 'package:filmic/src/rust/pipeline/dng/archival.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/storage_locations.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _compactViewport = Size(390.0, 844.0);
const int _cubeDim = 33;
const int _cubePoints = 33 * 33 * 33;
const int _splineSampleCount = 64;

void _setViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<void> _scrollAndTap(WidgetTester tester, Key key) async {
  final finder = find.byKey(key);
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.tap(finder);
  await tester.pump(const Duration(milliseconds: 500));
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S79.8b-ui Round 2 — SSOT EditDoc, LOD, Fresh-Install LUT & Hygiene', () {
    testWidgets(
      'runLayer1AutoSolve(negativeDmin) & FrbPhotoEditDocument round-trip preserve 100% of S79.5b fields and sample film border Dmin',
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
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final base = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        final curves = ColorCurvesConfig(
          masterLuma: const FreeformSplineCurve(
            points: <SplineControlPoint>[
              SplineControlPoint(x: 0.0, y: 0.0),
              SplineControlPoint(x: 0.35, y: 0.26),
              SplineControlPoint(x: 0.75, y: 0.84),
              SplineControlPoint(x: 1.0, y: 1.0),
            ],
          ),
          chromaByLuma: makeF32Array8(<double>[
            1.0,
            1.0,
            1.15,
            1.25,
            1.1,
            1.0,
            0.95,
            0.9,
          ]),
          chromaByChroma: makeF32Array8(<double>[
            1.0,
            1.12,
            1.2,
            1.0,
            1.0,
            0.9,
            0.85,
            0.8,
          ]),
          guidedOklabChromaSmooth: 0.45,
        );
        final gradNd = GraduatedNdRecipeCopyX.neutralDefault().copyWith(
          densityStops: 2.4,
          angleDeg: -15.0,
          anchorY: 0.42,
          softness: 0.36,
        );
        final llap = LocalLaplacianConfigCopyX.defaultConfig.copyWith(
          detailFine: 0.38,
          detailMedium: 0.22,
          shadowLift: 0.14,
          highlightPull: 0.20,
        );
        final rich = base.copyWith(
          colorCurves: curves,
          dehazeMode: DehazeMode.darkChannelGuided,
          graduatedNd: gradNd,
          localContrastMode: LocalContrastMode.fastLocalLaplacian,
          localLaplacianConfig: llap,
          gamutWarningSpace: GamutWarningSpace.displayP3,
          channelIsolationMode: ChannelIsolationMode.luminance,
        );

        final doc = rust_ssot.decomposeRecipeToEditDocument(recipe: rich);
        final compiled = rust_ssot.compilePhotoEditDocument(doc: doc);
        expect(compiled.dehazeMode, equals(DehazeMode.darkChannelGuided));
        expect(compiled.graduatedNd?.densityStops, closeTo(2.4, 1e-3));
        expect(
          compiled.localContrastMode,
          equals(LocalContrastMode.fastLocalLaplacian),
        );
        expect(compiled.localLaplacianConfig?.detailFine, closeTo(0.38, 1e-3));
        expect(
          compiled.colorCurves?.guidedOklabChromaSmooth,
          closeTo(0.45, 1e-2),
        );
        expect(compiled.gamutWarningSpace, equals(GamutWarningSpace.displayP3));
        expect(
          compiled.channelIsolationMode,
          equals(ChannelIsolationMode.luminance),
        );

        ctrl.updateRecipe(rich);
        late final AutoSolveResult? solveRes;
        await tester.runAsync(() async {
          solveRes = await ctrl.runLayer1AutoSolve(AutoSolveKind.negativeDmin);
        });
        expect(solveRes, isNotNull);
        final solved = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(solved.negativeScanInversion, isTrue);
        expect(solved.negativeScanConfig?.enabled, isTrue);
        expect(solved.negativeScanConfig!.dminRgb[0], greaterThan(0.0));
        expect(solved.dehazeMode, equals(DehazeMode.darkChannelGuided));
        expect(solved.graduatedNd?.densityStops, closeTo(2.4, 1e-3));
        expect(
          solved.localContrastMode,
          equals(LocalContrastMode.fastLocalLaplacian),
        );
        expect(solved.localLaplacianConfig?.detailFine, closeTo(0.38, 1e-3));
        expect(
          solved.colorCurves?.guidedOklabChromaSmooth,
          closeTo(0.45, 1e-2),
        );
        expect(solved.gamutWarningSpace, equals(GamutWarningSpace.displayP3));
        expect(
          solved.channelIsolationMode,
          equals(ChannelIsolationMode.luminance),
        );
      },
    );

    testWidgets(
      'live RAW dial scrub uses coarse lod_interact DNG session edge and retains release listener across reopen',
      (tester) async {
        late final ProviderContainer container;
        late final int scrubEdge;
        late final int releasedEdge;
        late final BigInt? preEvScrubSessionId;
        late final BigInt? midEvScrubSessionId;
        late final BigInt? postEvScrubSessionId;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
          ctrl.openSelectedPhotoInFilmLab();
          await Future<void>.delayed(const Duration(milliseconds: 50));

          FilmLabInteractiveEditTracker.begin(
            FilmLabInteractiveEditKind.toneCurve,
          );
          try {
            final r0 = container
                .read(filmicStudioControllerProvider)
                .activeRecipe;
            ctrl.updateRecipe(r0.copyWith(dpcThreshold: 0.08));
            await Future<void>.delayed(const Duration(milliseconds: 50));
            // Second RAW calibration change forces mid-scrub DNG session reopen.
            ctrl.updateRecipe(r0.copyWith(dpcThreshold: 0.14));
            await Future<void>.delayed(const Duration(milliseconds: 50));
            scrubEdge = ctrl.debugActiveDngPreviewSessionMaxEdge ?? -1;
          } finally {
            FilmLabInteractiveEditTracker.end(
              FilmLabInteractiveEditKind.toneCurve,
            );
          }
          await Future<void>.delayed(const Duration(milliseconds: 80));
          releasedEdge = ctrl.debugActiveDngPreviewSessionMaxEdge ?? -1;

          // Non-decode slider drag reuses the exact same open DNG session on
          // both pointer-down (cached scrub plane) and pointer-up (0 re-decode).
          preEvScrubSessionId = ctrl.debugActiveDngPreviewSessionId;
          FilmLabInteractiveEditTracker.begin(
            FilmLabInteractiveEditKind.toneCurve,
          );
          try {
            final r1 = container
                .read(filmicStudioControllerProvider)
                .activeRecipe;
            ctrl.updateRecipe(r1.copyWith(exposureCompensation: 0.6));
            await Future<void>.delayed(const Duration(milliseconds: 50));
            midEvScrubSessionId = ctrl.debugActiveDngPreviewSessionId;
          } finally {
            FilmLabInteractiveEditTracker.end(
              FilmLabInteractiveEditKind.toneCurve,
            );
          }
          await Future<void>.delayed(const Duration(milliseconds: 80));
          postEvScrubSessionId = ctrl.debugActiveDngPreviewSessionId;
        });
        addTearDown(container.dispose);

        expect(scrubEdge, greaterThan(0));
        expect(
          scrubEdge,
          lessThan(AppConstants.dngPreviewSessionMaxLongEdgePx),
        );
        expect(releasedEdge, greaterThan(scrubEdge));
        expect(preEvScrubSessionId, isNotNull);
        expect(midEvScrubSessionId, equals(preEvScrubSessionId));
        expect(postEvScrubSessionId, equals(preEvScrubSessionId));
      },
    );

    testWidgets(
      'fresh-install FilmStockCatalogPanel (empty savedCubeLuts & null customLutSummary) exposes lutShelfExportCubeButton and exports valid 33^3 .cube',
      (tester) async {
        _setViewport(tester, _compactViewport);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
        });
        addTearDown(container.dispose);

        final state = container.read(filmicStudioControllerProvider);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmStockCatalogPanel(
                    catalog: state.filmStockCatalog,
                    activeStockId: state.activeStockId,
                    activeRecipeExplanation: '',
                    savedCubeLuts: const <SavedCubeLutEntry>[],
                    customLutSummary: null,
                    onSelectStock: (_) {},
                    onImportCustomCubeLut: (_) async {},
                    onClearCustomCubeLut: () {},
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final exportBtn = find.byKey(S79GradingKeys.lutShelfExportCubeButton);
        expect(exportBtn, findsOneWidget);
        await tester.ensureVisible(exportBtn);
        await tester.pump();
        await tester.tap(exportBtn);
        await tester.pumpAndSettle();

        final submitBtn = find.byKey(S91LutAndSpectralKeys.proLutSubmitButton);
        expect(submitBtn, findsOneWidget);
        await tester.ensureVisible(submitBtn);
        await tester.pump();
        await tester.runAsync(() async {
          await tester.tap(submitBtn);
          await Future<void>.delayed(const Duration(milliseconds: 100));
        });
        await tester.pumpAndSettle();

        final savedPath = container
            .read(filmicStudioControllerProvider)
            .lastSavedFilmicPath;
        expect(savedPath, isNotNull);
        final cubeText = File(savedPath!).readAsStringSync();
        expect(cubeText, contains('LUT_3D_SIZE $_cubeDim'));
        final parsed = const FilmicBridgeService().parseCustomCubeLut(cubeText);
        expect(parsed.latticePoints, equals(_cubePoints));
      },
    );

    testWidgets(
      'archiveSelectedCaptureDngLossless updates stacked sibling renders and persists negativeSizeBytes to roll_index.json',
      (tester) async {
        late final ProviderContainer container;
        late final ArchivalDngReport? report;
        late final List<int?> coldDiskSizes;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
          await ctrl.duplicateCaptureAsNewRender();
          await ctrl.waitForPendingCaptureFlushes();
          report = await ctrl.archiveSelectedCaptureDngLossless();
          final reloaded = await CaptureRollStore(
            blobs: openCaptureRollBlobs(
              container.read(storageLocationsProvider),
            ),
            bridge: const FilmicBridgeService(),
          ).load();
          coldDiskSizes = reloaded.frames
              .map((f) => f.developed.negativeSizeBytes)
              .toList(growable: false);
        });
        addTearDown(container.dispose);

        expect(report, isNotNull);
        final expectedBytes = report!.archivedBytes.toInt();
        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll.length, equals(2));
        for (final item in roll) {
          expect(item.developed.negativeSizeBytes, equals(expectedBytes));
        }
        expect(coldDiskSizes.length, equals(2));
        for (final size in coldDiskSizes) {
          expect(size, equals(expectedBytes));
        }
      },
    );

    testWidgets(
      'Gamut/Channel toggles skip editHistory, S79 delta labels stay clean, spline SSOT samples 64 pts, and 0.0 strength keeps dials mounted',
      (tester) async {
        _setViewport(tester, _compactViewport);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final initialLen = container
            .read(filmicStudioControllerProvider)
            .editHistory
            .entries
            .length;
        final base = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;

        ctrl
          ..updateRecipe(
            base.copyWith(gamutWarningSpace: GamutWarningSpace.rec2020),
          )
          ..updateRecipe(
            base.copyWith(
              gamutWarningSpace: GamutWarningSpace.rec2020,
              channelIsolationMode: ChannelIsolationMode.blue,
            ),
          );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .entries
              .length,
          equals(initialLen),
        );

        ctrl.updateRecipe(
          base.copyWith(
            spectralGlassFilter: SpectralGlassFilter.didymiumSodiumNotch,
          ),
        );
        final historyAfter = container
            .read(filmicStudioControllerProvider)
            .editHistory;
        expect(historyAfter.entries.length, equals(initialLen + 1));
        expect(
          historyAfter.entries.last.label,
          equals('Glass Filter · Sodium 589'),
        );

        final samples = const FilmicBridgeService().sampleFreeformSplineCurve(
          points: const <SplineControlPoint>[
            SplineControlPoint(x: 0.0, y: 0.0),
            SplineControlPoint(x: 0.3, y: 0.15),
            SplineControlPoint(x: 0.7, y: 0.85),
            SplineControlPoint(x: 1.0, y: 1.0),
          ],
        );
        expect(samples.length, equals(_splineSampleCount));
        expect(samples[16], inExclusiveRange(0.05, 0.25));

        var recipe = base;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => SingleChildScrollView(
                  child: Column(
                    children: <Widget>[
                      OpticalMistSubSection(
                        recipe: recipe,
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                      SpectralGlassFilterSection(
                        recipe: recipe,
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        await _scrollAndTap(
          tester,
          S79GradingKeys.opticalMistProfilePill(
            OpticalMistChoice.warmHalo.code,
          ),
        );
        expect(
          find.byKey(S79GradingKeys.opticalMistStrengthDial),
          findsOneWidget,
        );
        tester
            .widget<TactileDialRow>(
              find.ancestor(
                of: find.byKey(S79GradingKeys.opticalMistStrengthDial),
                matching: find.byType(TactileDialRow),
              ),
            )
            .onChanged(0.0);
        await tester.pump();
        expect(recipe.opticalMistStrength, equals(0.0));
        expect(
          find.byKey(S79GradingKeys.opticalMistStrengthDial),
          findsOneWidget,
        );
        await _scrollAndTap(
          tester,
          S79GradingKeys.opticalMistProfilePill(OpticalMistChoice.off.code),
        );
        expect(
          find.byKey(S79GradingKeys.opticalMistStrengthDial),
          findsNothing,
        );

        await _scrollAndTap(tester, S79GradingKeys.spectralCustomTogglePill);
        expect(
          find.byKey(S79GradingKeys.spectralCustomStrengthDial),
          findsOneWidget,
        );
        tester
            .widget<TactileDialRow>(
              find.ancestor(
                of: find.byKey(S79GradingKeys.spectralCustomStrengthDial),
                matching: find.byType(TactileDialRow),
              ),
            )
            .onChanged(0.0);
        await tester.pump();
        expect(recipe.spectralCustomFilter?.strength, equals(0.0));
        expect(
          find.byKey(S79GradingKeys.spectralCustomStrengthDial),
          findsOneWidget,
        );
        await _scrollAndTap(tester, S79GradingKeys.spectralCustomTogglePill);
        expect(
          find.byKey(S79GradingKeys.spectralCustomStrengthDial),
          findsNothing,
        );
      },
    );
  });

  group('S79.8b-ui Round 3 — EditDoc Resync, Deep History Delta & Single LUT Export', () {
    testWidgets(
      'updateRecipe resyncs activeEditDocument so subsequent modifier toggles and negativeDmin auto-solve preserve all 5 S79.5b edits and bypassed StripToZero modifiers',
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
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        // Step 1: Populate activeEditDocument via a Layer-3 modifier action.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNotNull,
        );

        // Step 2: Apply all 5 S79.5b edits via flat updateRecipe().
        final r = container.read(filmicStudioControllerProvider).activeRecipe;
        final curves = ColorCurvesConfig(
          masterLuma: const FreeformSplineCurve(
            points: <SplineControlPoint>[
              SplineControlPoint(x: 0.0, y: 0.0),
              SplineControlPoint(x: 0.30, y: 0.22),
              SplineControlPoint(x: 0.72, y: 0.82),
              SplineControlPoint(x: 1.0, y: 1.0),
            ],
          ),
          chromaByLuma: makeF32Array8(<double>[
            1.0,
            1.05,
            1.15,
            1.2,
            1.05,
            1.0,
            0.95,
            0.9,
          ]),
          chromaByChroma: makeF32Array8(<double>[
            1.0,
            1.08,
            1.12,
            1.0,
            1.0,
            0.92,
            0.88,
            0.82,
          ]),
          guidedOklabChromaSmooth: 0.45,
        );
        final gradNd = GraduatedNdRecipeCopyX.neutralDefault().copyWith(
          densityStops: 2.4,
          angleDeg: -12.0,
          anchorY: 0.40,
          softness: 0.32,
          tintRgb: makeF32Array3(0.85, 0.62, 0.36),
        );
        final llap = LocalLaplacianConfigCopyX.defaultConfig.copyWith(
          detailFine: 0.36,
          detailMedium: 0.18,
          shadowLift: 0.12,
          highlightPull: 0.16,
        );
        ctrl.updateRecipe(
          r.copyWith(
            dehazeMode: DehazeMode.darkChannelGuided,
            graduatedNd: gradNd,
            localContrastMode: LocalContrastMode.fastLocalLaplacian,
            localLaplacianConfig: llap,
            colorCurves: curves,
            gamutWarningSpace: GamutWarningSpace.displayP3,
          ),
        );

        // Step 3: Toggle FilmGrain modifier again -> all 5 S79.5b edits survive!
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        final afterToggle = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(afterToggle.dehazeMode, equals(DehazeMode.darkChannelGuided));
        expect(afterToggle.graduatedNd?.densityStops, closeTo(2.4, 1e-3));
        expect(
          afterToggle.localContrastMode,
          equals(LocalContrastMode.fastLocalLaplacian),
        );
        expect(
          afterToggle.colorCurves?.guidedOklabChromaSmooth,
          closeTo(0.45, 1e-2),
        );
        expect(afterToggle.colorCurves?.masterLuma?.points.length, equals(4));
        expect(
          afterToggle.gamutWarningSpace,
          equals(GamutWarningSpace.displayP3),
        );

        // Step 4: Run Layer-1 negativeDmin AutoSolve -> all 5 S79.5b edits survive!
        late final AutoSolveResult? solveRes;
        await tester.runAsync(() async {
          solveRes = await ctrl.runLayer1AutoSolve(AutoSolveKind.negativeDmin);
        });
        expect(solveRes, isNotNull);
        final afterSolve = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(afterSolve.negativeScanInversion, isTrue);
        expect(afterSolve.negativeScanConfig?.enabled, isTrue);
        expect(afterSolve.dehazeMode, equals(DehazeMode.darkChannelGuided));
        expect(afterSolve.graduatedNd?.densityStops, closeTo(2.4, 1e-3));
        expect(
          afterSolve.localContrastMode,
          equals(LocalContrastMode.fastLocalLaplacian),
        );
        expect(
          afterSolve.colorCurves?.guidedOklabChromaSmooth,
          closeTo(0.45, 1e-2),
        );
        expect(afterSolve.colorCurves?.masterLuma?.points.length, equals(4));
        expect(
          afterSolve.gamutWarningSpace,
          equals(GamutWarningSpace.displayP3),
        );

        // Step 5: Bypassed StripToZero modifier survives a flat dial updateRecipe().
        expect(ctrl.applyInlineModifierSpec('grain:strip'), isTrue);
        final stripMod = container
            .read(filmicStudioControllerProvider)
            .activeModifiers
            .singleWhere((m) => m.kind == ModifierKind.filmGrain);
        expect(ctrl.toggleModifierById(stripMod.id), isTrue);
        final beforeFlatDial = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          beforeFlatDial.copyWith(gamutWarningSpace: GamutWarningSpace.rec2020),
        );
        final preservedBypassed = container
            .read(filmicStudioControllerProvider)
            .activeModifiers
            .singleWhere((m) => m.kind == ModifierKind.filmGrain);
        expect(preservedBypassed.enabled, isFalse);
        expect(
          preservedBypassed.blendMode,
          equals(ModifierBlendMode.stripToZero),
        );
      },
    );

    testWidgets(
      'selectPushPullStop and undoEdit/redoEdit resync activeEditDocument',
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
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        final beforePush = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNotNull,
        );

        // Push +1 must update activeEditDocument so a follow-up modifier toggle
        // does not rewind exposure/contrast back to boxSpeed.
        ctrl.selectPushPullStop(FilmPushPullStop.push1);
        final afterPush = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          afterPush.exposureCompensation,
          greaterThan(beforePush.exposureCompensation + 0.1),
        );
        expect(
          rust_ssot
              .compilePhotoEditDocument(
                doc: container
                    .read(filmicStudioControllerProvider)
                    .activeEditDocument!,
              )
              .exposureCompensation,
          closeTo(afterPush.exposureCompensation, 1e-3),
        );

        // Undo Push +1 must resync activeEditDocument back to beforePush.
        expect(ctrl.undoEdit(), isTrue);
        final afterUndo = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          afterUndo.exposureCompensation,
          closeTo(beforePush.exposureCompensation, 1e-3),
        );
        expect(
          rust_ssot
              .compilePhotoEditDocument(
                doc: container
                    .read(filmicStudioControllerProvider)
                    .activeEditDocument!,
              )
              .exposureCompensation,
          closeTo(beforePush.exposureCompensation, 1e-3),
        );

        // Redo Push +1 must resync activeEditDocument forward again, and a
        // subsequent modifier toggle must keep the pushed exposure.
        expect(ctrl.redoEdit(), isTrue);
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        final afterRedoAndToggle = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          afterRedoAndToggle.exposureCompensation,
          closeTo(afterPush.exposureCompensation, 1e-3),
        );
      },
    );

    testWidgets(
      'isMonitoringOnlyRecipeDelta deep-compares non-null colorCurves, graduatedNd, negativeScanConfig & localLayers across sanitize() FFI copies',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final base = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        final curves = ColorCurvesConfig(
          masterLuma: const FreeformSplineCurve(
            points: <SplineControlPoint>[
              SplineControlPoint(x: 0.0, y: 0.0),
              SplineControlPoint(x: 0.40, y: 0.34),
              SplineControlPoint(x: 0.80, y: 0.88),
              SplineControlPoint(x: 1.0, y: 1.0),
            ],
          ),
          red: const FreeformSplineCurve(
            points: <SplineControlPoint>[
              SplineControlPoint(x: 0.0, y: 0.0),
              SplineControlPoint(x: 0.50, y: 0.54),
              SplineControlPoint(x: 1.0, y: 1.0),
            ],
          ),
          chromaByLuma: makeF32Array8(<double>[
            1.0,
            1.02,
            1.10,
            1.18,
            1.06,
            1.0,
            0.96,
            0.92,
          ]),
          chromaByChroma: makeF32Array8(<double>[
            1.0,
            1.06,
            1.10,
            1.0,
            1.0,
            0.94,
            0.90,
            0.84,
          ]),
          guidedOklabChromaSmooth: 0.35,
        );
        final gradNd = GraduatedNdRecipeCopyX.neutralDefault().copyWith(
          densityStops: 1.8,
          angleDeg: 8.0,
          tintRgb: makeF32Array3(0.85, 0.62, 0.36),
        );
        final negScan = NegativeScanConfigCopyX.defaultC41(enabled: true);
        final localLayer =
            LocalAdjustmentLayerCopyX.defaultForKind(
              LocalMaskKind.magicSelect,
            ).copyWith(
              exposureEv: 0.4,
              seeds: const <MagicMaskSeed>[
                MagicMaskSeed(x: 0.45, y: 0.55, isPositive: true),
              ],
            );

        ctrl.updateRecipe(
          base.copyWith(
            colorCurves: curves,
            graduatedNd: gradNd,
            negativeScanInversion: true,
            negativeScanConfig: negScan,
            localLayers: <LocalAdjustmentLayer>[localLayer],
          ),
        );
        final historyAfterSetup = container
            .read(filmicStudioControllerProvider)
            .editHistory
            .entries
            .length;

        // Toggling monitoring-only overlays must NOT grow editHistory even with
        // non-null FRB arrays/lists crossing _bridge.sanitize() FFI copies.
        final current1 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          current1.copyWith(gamutWarningSpace: GamutWarningSpace.rec2020),
        );
        final current2 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          current2.copyWith(channelIsolationMode: ChannelIsolationMode.red),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .entries
              .length,
          equals(historyAfterSetup),
        );

        // Changing graduatedNd.tintRgb MUST grow editHistory by +1.
        final current3 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          current3.copyWith(
            graduatedNd: current3.graduatedNd!.copyWith(
              tintRgb: makeF32Array3(0.38, 0.64, 0.90),
            ),
          ),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .entries
              .length,
          equals(historyAfterSetup + 1),
        );

        // Changing a spline knot in colorCurves.masterLuma MUST grow editHistory by +1.
        final current4 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl.updateRecipe(
          current4.copyWith(
            colorCurves: current4.colorCurves!.copyWith(
              masterLuma: const FreeformSplineCurve(
                points: <SplineControlPoint>[
                  SplineControlPoint(x: 0.0, y: 0.0),
                  SplineControlPoint(x: 0.40, y: 0.24),
                  SplineControlPoint(x: 0.80, y: 0.88),
                  SplineControlPoint(x: 1.0, y: 1.0),
                ],
              ),
            ),
          ),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .entries
              .length,
          equals(historyAfterSetup + 2),
        );
      },
    );

    testWidgets(
      'FilmStockCatalogPanel mounts exactly 1 Export .cube button in both empty-LUT and non-empty savedCubeLuts / customLutSummary states',
      (tester) async {
        _setViewport(tester, _compactViewport);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
        });
        addTearDown(container.dispose);

        final state = container.read(filmicStudioControllerProvider);
        var exportTapCount = 0;

        int countVisibleExportCubeButtons() {
          final footerLabels = find
              .text(FilmicFilmLabStrings.stocksExportLutLabel)
              .evaluate();
          final shelfLabels = find
              .text(S79GradingStrings.exportCubeActionLabel)
              .evaluate();
          return footerLabels.length + shelfLabels.length;
        }

        // State 1: Fresh install (empty savedCubeLuts, null customLutSummary).
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmStockCatalogPanel(
                    catalog: state.filmStockCatalog,
                    activeStockId: state.activeStockId,
                    activeRecipeExplanation: '',
                    savedCubeLuts: const <SavedCubeLutEntry>[],
                    customLutSummary: null,
                    onSelectStock: (_) {},
                    onImportCustomCubeLut: (_) {},
                    onExportCubeLut: () => exportTapCount += 1,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.byType(FilmLabLutLibraryShelf), findsNothing);
        expect(countVisibleExportCubeButtons(), equals(1));
        expect(
          find.byKey(S79GradingKeys.lutShelfExportCubeButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksExportCubeLutButton),
          findsOneWidget,
        );
        expect(find.byType(CubeLut3dVectorIcon), findsOneWidget);
        await _scrollAndTap(tester, S79GradingKeys.lutShelfExportCubeButton);
        expect(exportTapCount, equals(1));

        // State 2: Non-empty savedCubeLuts (shelf shown -> footer omitted).
        const savedEntry = SavedCubeLutEntry(
          id: 'lut-round3-1',
          title: 'Warm Print 33',
          filePath: '/tmp/warm_print_round3.cube',
          dimension: _cubeDim,
          savedAtEpochMs: 1700000000000,
        );
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmStockCatalogPanel(
                    catalog: state.filmStockCatalog,
                    activeStockId: state.activeStockId,
                    activeRecipeExplanation: '',
                    savedCubeLuts: const <SavedCubeLutEntry>[savedEntry],
                    activeSavedCubeLutId: savedEntry.id,
                    customLutSummary: null,
                    onSelectStock: (_) {},
                    onImportCustomCubeLut: (_) {},
                    onExportCubeLut: () => exportTapCount += 1,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.byType(FilmLabLutLibraryShelf), findsOneWidget);
        expect(countVisibleExportCubeButtons(), equals(1));
        expect(
          find.byKey(S79GradingKeys.lutShelfExportCubeButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksExportCubeLutButton),
          findsNothing,
        );
        expect(find.byType(CubeLut3dVectorIcon), findsOneWidget);
        await _scrollAndTap(tester, S79GradingKeys.lutShelfExportCubeButton);
        expect(exportTapCount, equals(2));

        // State 3: Empty savedCubeLuts with active customLutSummary -> still 1 export button.
        final customSummary = CustomLutSummary(
          title: 'Cinema Warm 33x33x33',
          dimension: _cubeDim,
          latticePoints: _cubePoints,
          domainMin: Float32List.fromList(<double>[0.0, 0.0, 0.0]),
          domainMax: Float32List.fromList(<double>[1.0, 1.0, 1.0]),
        );
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmStockCatalogPanel(
                    catalog: state.filmStockCatalog,
                    activeStockId: state.activeStockId,
                    activeRecipeExplanation: '',
                    savedCubeLuts: const <SavedCubeLutEntry>[],
                    customLutSummary: customSummary,
                    onSelectStock: (_) {},
                    onImportCustomCubeLut: (_) {},
                    onExportCubeLut: () => exportTapCount += 1,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.byType(FilmLabLutLibraryShelf), findsOneWidget);
        expect(countVisibleExportCubeButtons(), equals(1));
        expect(
          find.byKey(S79GradingKeys.lutShelfExportCubeButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksExportCubeLutButton),
          findsNothing,
        );
      },
    );
  });
}
