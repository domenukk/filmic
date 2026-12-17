import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/darkroom/darkroom_more_menu.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_interactive_edit_scope.dart';
import 'package:filmic/src/features/film_lab/film_lab_lut_library_shelf.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/film_lab/video_timeline_scrubber.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/rust/color_science/diffusion_psf.dart';
import 'package:filmic/src/rust/color_science/spectral_filter.dart';
import 'package:filmic/src/rust/pipeline/dng/archival.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _compactPortraitViewport = Size(390.0, 844.0);
const Size _wideFoldableViewport = Size(1104.0, 920.0);
const List<Size> _auditViewports = <Size>[
  _compactPortraitViewport,
  _wideFoldableViewport,
];
const double _dragDeltaPx = 120.0;
const Duration _gestureSettleDuration = Duration(milliseconds: 500);
const double _easingSampleQuarter = 0.25;
const double _easingTolerance = 1e-4;
const int _sampleFullWidth = 1920;
const int _sampleFullHeight = 1080;
const int _sampleCubeDim = 33;
const int _sampleCubePoints = 33 * 33 * 33;

void _setViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

bool _isFourSidedOutline(BoxBorder? border) {
  if (border is! Border) {
    return false;
  }
  return border.top.style != BorderStyle.none &&
      border.right.style != BorderStyle.none &&
      border.bottom.style != BorderStyle.none &&
      border.left.style != BorderStyle.none;
}

void _expectZeroBorderAllInside(
  WidgetTester tester,
  Finder root, {
  required String contextLabel,
}) {
  expect(root, findsWidgets, reason: '$contextLabel root must exist');
  final boxes = find.descendant(
    of: root,
    matching: find.byWidgetPredicate(
      (widget) => widget is Container || widget is DecoratedBox,
    ),
  );
  for (final element in boxes.evaluate()) {
    final Decoration? dec = switch (element.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    if (dec is BoxDecoration) {
      expect(
        _isFourSidedOutline(dec.border),
        isFalse,
        reason: '$contextLabel must have zero Border.all outlines ($dec)',
      );
    }
  }
}

Future<void> _scrollAndTap(WidgetTester tester, Key key) async {
  final finder = find.byKey(key);
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.tap(finder);
  await tester.pump(_gestureSettleDuration);
}

Future<void> _scrollAndDragDialRight(WidgetTester tester, Key key) async {
  final finder = find.byKey(key);
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.drag(finder, const Offset(_dragDeltaPx, 0.0));
  await tester.pump(_gestureSettleDuration);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S79.8b-ui — Film Lab Wave S79 Controls & Layout Audit', () {
    for (final viewport in _auditViewports) {
      testWidgets(
        'Optics panel wires OpticalMist, DehazeMode, Halation bounces/response, GraduatedND, and LocalLaplacian cleanly at ${viewport.width.toInt()}x${viewport.height.toInt()}',
        (tester) async {
          _setViewport(tester, viewport);
          var recipe = const FilmicBridgeService().defaultRecipe();

          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    child: GrainAndOpticsPanel(
                      recipe: recipe,
                      onUpdateRecipe: (next) => setState(() => recipe = next),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          expect(tester.takeException(), isNull);
          _expectZeroBorderAllInside(
            tester,
            find.byKey(S79GradingKeys.opticalMistSection),
            contextLabel: 'OpticalMistSubSection',
          );
          _expectZeroBorderAllInside(
            tester,
            find.byKey(S79GradingKeys.gradNdSection),
            contextLabel: 'GraduatedNdSubSection',
          );
          _expectZeroBorderAllInside(
            tester,
            find.byKey(S79GradingKeys.localContrastSection),
            contextLabel: 'LocalLaplacianSection',
          );

          // 1. Optical Mist profile + strength/scale/warmth dials
          await _scrollAndTap(
            tester,
            S79GradingKeys.opticalMistProfilePill(
              OpticalMistChoice.warmHalo.code,
            ),
          );
          expect(
              recipe.opticalMistProfile, equals(OpticalMistProfile.warmHalo));
          expect(recipe.opticalMistStrength, greaterThan(0.0));
          expect(
            find.byKey(S79GradingKeys.opticalMistStrengthDial),
            findsOneWidget,
          );
          expect(
            find.byKey(S79GradingKeys.opticalMistScaleDial),
            findsOneWidget,
          );
          expect(
            find.byKey(S79GradingKeys.opticalMistWarmthDial),
            findsOneWidget,
          );
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.opticalMistWarmthDial,
          );
          expect(recipe.opticalMistWarmth, greaterThan(0.0));

          // 2. Halation multi-bounce + energy conserving mode (revealed once Halation > 0)
          await _scrollAndDragDialRight(
            tester,
            FilmicFilmLabKeys.opticDialHalation,
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.halationResponsePill(
              HalationResponseMode.energyConserving.name,
            ),
          );
          expect(
            recipe.halationEnergyConserving,
            equals(HalationResponseMode.energyConserving),
          );
          await _scrollAndTap(tester, S79GradingKeys.halationBounceChip(5));
          expect(recipe.halationBounces, equals(5));

          // 3. Graduated ND density + tint preset
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.gradNdDensityDial,
          );
          expect(recipe.graduatedNd, isNotNull);
          expect(recipe.graduatedNd!.densityStops, greaterThan(0.0));
          await _scrollAndTap(
            tester,
            S79GradingKeys.gradNdTintPresetPill(
                GraduatedNdTintPreset.warm.code),
          );
          expect(
            GraduatedNdTintPreset.matchTintRgb(recipe.graduatedNd!.tintRgb),
            equals(GraduatedNdTintPreset.warm),
          );

          // 4. Local Detail (Fast Local Laplacian)
          await _scrollAndTap(
            tester,
            S79GradingKeys.localContrastModePill(
              LocalContrastMode.fastLocalLaplacian.name,
            ),
          );
          expect(
            recipe.localContrastMode,
            equals(LocalContrastMode.fastLocalLaplacian),
          );
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.llapDetailFineDial,
          );
          expect(recipe.localLaplacianConfig, isNotNull);
          expect(recipe.localLaplacianConfig!.detailFine, greaterThan(0.0));

          // 5. Guided Dehaze checkmark toggle (revealed once Dehaze != 0)
          await _scrollAndDragDialRight(
            tester,
            FilmicFilmLabKeys.opticDialDehaze,
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.dehazeModePill(DehazeMode.darkChannelGuided.name),
          );
          expect(recipe.dehazeMode, equals(DehazeMode.darkChannelGuided));
          expect(tester.takeException(), isNull);
        },
      );

      testWidgets(
        'Chemistry panel wires SpectralGlassFilter + CustomBand, Print Enlarger, and 7-param NegativeScan + Sample Border at ${viewport.width.toInt()}x${viewport.height.toInt()}',
        (tester) async {
          _setViewport(tester, viewport);
          var recipe = const FilmicBridgeService().defaultRecipe();
          var borderSampledCount = 0;

          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    child: SplitToningPanel(
                      recipe: recipe,
                      onUpdateRecipe: (next) => setState(() => recipe = next),
                      onSampleNegativeBorder: () => setState(() {
                        borderSampledCount += 1;
                        recipe = recipe.copyWith(
                          negativeScanInversion: true,
                          negativeScanConfig:
                              recipe.effectiveNegativeScanConfig.copyWith(
                            enabled: true,
                            dminRgb: makeF32Array3(0.72, 0.44, 0.25),
                          ),
                        );
                      }),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
          expect(tester.takeException(), isNull);

          // 1. Spectral Glass Filter preset (Sodium 589) & Custom Band (inside local Special Effects disclosure)
          await _scrollAndTap(
            tester,
            S92UiPolishKeys.chemistrySpecialEffectsDisclosure,
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.spectralGlassPill(
              SpectralGlassFilter.didymiumSodiumNotch.name,
            ),
          );
          expect(
            recipe.spectralGlassFilter,
            equals(SpectralGlassFilter.didymiumSodiumNotch),
          );
          await _scrollAndTap(tester, S79GradingKeys.spectralCustomTogglePill);
          expect(recipe.spectralCustomFilter, isNotNull);
          await _scrollAndTap(
            tester,
            S79GradingKeys.spectralCustomShapePill(
              SpectralFilterShape.bandpass.name,
            ),
          );
          expect(
            recipe.spectralCustomFilter!.shape,
            equals(SpectralFilterShape.bandpass),
          );

          // 2. Print Enlarger (inside local Print Enlarger disclosure)
          await _scrollAndTap(
            tester,
            S92UiPolishKeys.chemistryPrintEnlargerDisclosure,
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.spectralEmulsionModePill(
              SpectralEmulsionMode.analyticalPrintCascade.name,
            ),
          );
          expect(
            recipe.spectralEmulsionMode,
            equals(SpectralEmulsionMode.analyticalPrintCascade),
          );
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.enlargerCyanDial,
          );
          expect(recipe.spectralEnlargerConfig, isNotNull);
          expect(recipe.spectralEnlargerConfig!.filterC, greaterThan(0.0));

          // 3. Negative Scan + Sample Film Border + 7 calibration dials
          await _scrollAndTap(tester, FilmicFilmLabKeys.negativeScanOnChip);
          expect(recipe.negativeScanInversion, isTrue);
          expect(recipe.negativeScanConfig?.enabled, isTrue);
          await _scrollAndTap(
            tester,
            S79GradingKeys.negativeScanSampleBorderButton,
          );
          expect(borderSampledCount, equals(1));
          expect(recipe.negativeScanConfig!.dminRgb[0], closeTo(0.72, 1e-3));
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.negativeScanGammaDial,
          );
          expect(
            recipe.negativeScanConfig!.paperGamma,
            greaterThan(S79GradingBounds.negDefaultGamma),
          );
          expect(tester.takeException(), isNull);
        },
      );

      testWidgets(
        'RAW Sensor & Tone Curves panels wire DirCouplerMode, Sensor Calibration, Gamut/Channel monitoring, Freeform Spline, C/Y, C/C, and Chroma Smooth at ${viewport.width.toInt()}x${viewport.height.toInt()}',
        (tester) async {
          _setViewport(tester, viewport);
          const bridge = FilmicBridgeService();
          var recipe = bridge.defaultRecipe();

          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    child: Column(
                      children: <Widget>[
                        RawSensorPanel(
                          recipe: recipe,
                          hasBayerRawInput: true,
                          onUpdateRecipe: (next) =>
                              setState(() => recipe = next),
                        ),
                        ToneCurvesPanel(
                          recipe: recipe,
                          curveSamples: bridge.evaluateToneCurves(recipe),
                          onUpdateRecipe: (next) =>
                              setState(() => recipe = next),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
          expect(tester.takeException(), isNull);

          // 1. Color Coupling (DIR Coupler Mode) inside local Color Pipeline disclosure
          await _scrollAndTap(
            tester,
            S92UiPolishKeys.sensorColorPipelineDisclosure,
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.dirCouplerModePill(
              DirCouplerMode.fullDensityNeutralPreserving.name,
            ),
          );
          expect(
            recipe.dirCouplerMode,
            equals(DirCouplerMode.fullDensityNeutralPreserving),
          );

          // 2. RAW Sensor Calibration dials (inside local Sensor Calibration disclosure)
          await _scrollAndTap(
            tester,
            S92UiPolishKeys.sensorCalibrationDisclosure,
          );
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.rawDialDpcThreshold,
          );
          expect(
            recipe.dpcThreshold,
            greaterThan(S79GradingBounds.rawDefaultDpcThreshold),
          );

          // 3. Gamut Warning & Channel Isolation selectors (inside local Diagnostics disclosure)
          await _scrollAndTap(
            tester,
            S92UiPolishKeys.sensorDiagnosticsDisclosure,
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.gamutWarningSpacePill(
              GamutWarningSpace.displayP3.name,
            ),
          );
          expect(
            recipe.gamutWarningSpace,
            equals(GamutWarningSpace.displayP3),
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.channelIsolationPill(
              ChannelIsolationMode.luminance.name,
            ),
          );
          expect(
            recipe.channelIsolationMode,
            equals(ChannelIsolationMode.luminance),
          );

          // 4. Freeform multi-point spline curve (inside local Fine Curves disclosure)
          await _scrollAndTap(
            tester,
            S92UiPolishKeys.toneFineCurvesDisclosure,
          );
          final canvasFinder = find.byKey(S79GradingKeys.freeformCurveCanvas);
          await tester.ensureVisible(canvasFinder);
          await tester.pump();
          await tester.tapAt(tester.getCenter(canvasFinder));
          await tester.pump(_gestureSettleDuration);
          expect(recipe.colorCurves?.masterLuma?.points.length, equals(3));

          // 5. Chroma by Luma (C/Y) & Chroma by Sat (C/C) & Chroma Smooth
          await _scrollAndTap(
            tester,
            S79GradingKeys.chromaByLumaBandChip(4),
          );
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.chromaCurveBandDial,
          );
          expect(recipe.colorCurves?.chromaByLuma, isNotNull);
          expect(recipe.colorCurves!.chromaByLuma![4], greaterThan(1.0));

          await _scrollAndTap(
            tester,
            S79GradingKeys.chromaCurveModeTab(ChromaCurveMode.bySat.code),
          );
          await _scrollAndTap(
            tester,
            S79GradingKeys.chromaBySatBandChip(5),
          );
          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.chromaCurveBandDial,
          );
          expect(recipe.colorCurves?.chromaByChroma, isNotNull);
          expect(recipe.colorCurves!.chromaByChroma![5], greaterThan(1.0));

          await _scrollAndDragDialRight(
            tester,
            S79GradingKeys.guidedChromaSmoothDial,
          );
          expect(
            recipe.colorCurves!.guidedOklabChromaSmooth,
            greaterThan(0.0),
          );
          expect(tester.takeException(), isNull);
        },
      );
    }
  });

  group('S79.8b-ui — Monitoring HUD, Keyframe Easing SSOT, LOD & Exports', () {
    testWidgets(
      'ScopesHudPanel cycles GamutWarningSpace & ChannelIsolationMode cleanly without marking live stock modified',
      (tester) async {
        _setViewport(tester, _compactPortraitViewport);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: Consumer(
                  builder: (context, ref, _) {
                    final s = ref.watch(filmicStudioControllerProvider);
                    final c = ref.read(filmicStudioControllerProvider.notifier);
                    return ScopesHudPanel(
                      scopes: s.liveFrame!.scopes,
                      activeRecipe: s.activeRecipe,
                      displayMode: s.scopeDisplayMode,
                      onSelectDisplayMode: c.selectScopeDisplayMode,
                      onCalibrateOneShotAwb: c.triggerOneShotAwbCalibration,
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        await tester.tap(find.byKey(S79GradingKeys.scopesGamutCheckButton));
        await tester.pump();
        var state = container.read(filmicStudioControllerProvider);
        expect(
          state.activeRecipe.gamutWarningSpace,
          equals(GamutWarningSpace.rec709),
        );

        await tester.tap(find.byKey(S79GradingKeys.scopesChannelViewButton));
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.activeRecipe.channelIsolationMode,
          equals(ChannelIsolationMode.red),
        );
        expect(
          FilmLabHeaderBar.hasLiveStockModifications(state),
          isFalse,
          reason:
              'Transient preview-only Gamut/Channel monitoring overlays must not trigger Reset',
        );
        expect(tester.takeException(), isNull);
      },
    );

    test(
      'Real Rust FRB SSOT evaluateKeyframeEasing, lerpFilmRecipeWithEasing, and VideoGradeKeyframe JSON round-trip cover all 5 curves & S79 fields',
      () {
        const bridge = FilmicBridgeService();
        expect(
          bridge.evaluateKeyframeEasing(
            easing: KeyframeEasing.linear,
            t: _easingSampleQuarter,
          ),
          closeTo(0.25, _easingTolerance),
        );
        expect(
          bridge.evaluateKeyframeEasing(
            easing: KeyframeEasing.step,
            t: _easingSampleQuarter,
          ),
          closeTo(0.0, _easingTolerance),
        );
        expect(
          bridge.evaluateKeyframeEasing(
            easing: KeyframeEasing.easeIn,
            t: _easingSampleQuarter,
          ),
          closeTo(0.015625, _easingTolerance),
        );
        expect(
          bridge.evaluateKeyframeEasing(
            easing: KeyframeEasing.easeOut,
            t: _easingSampleQuarter,
          ),
          closeTo(0.578125, _easingTolerance),
        );
        expect(
          bridge.evaluateKeyframeEasing(
            easing: KeyframeEasing.smoothstep,
            t: _easingSampleQuarter,
          ),
          closeTo(0.15625, _easingTolerance),
        );

        final base = bridge.defaultRecipe();
        final start = base.copyWith(
          opticalMistProfile: OpticalMistProfile.warmHalo,
          opticalMistStrength: 0.0,
          graduatedNd: GraduatedNdRecipeCopyX.neutralDefault()
              .copyWith(densityStops: 0.0),
          localContrastMode: LocalContrastMode.fastLocalLaplacian,
          localLaplacianConfig:
              LocalLaplacianConfigCopyX.defaultConfig.copyWith(detailFine: 0.0),
        );
        final end = base.copyWith(
          opticalMistProfile: OpticalMistProfile.warmHalo,
          opticalMistStrength: 1.0,
          graduatedNd: GraduatedNdRecipeCopyX.neutralDefault()
              .copyWith(densityStops: 4.0),
          localContrastMode: LocalContrastMode.fastLocalLaplacian,
          localLaplacianConfig:
              LocalLaplacianConfigCopyX.defaultConfig.copyWith(detailFine: 1.0),
        );

        final linQuarter = interpolateVideoRecipeWithEasing(
          start,
          end,
          _easingSampleQuarter,
          KeyframeEasing.linear,
        );
        final easeInQuarter = interpolateVideoRecipeWithEasing(
          start,
          end,
          _easingSampleQuarter,
          KeyframeEasing.easeIn,
        );
        final stepQuarter = interpolateVideoRecipeWithEasing(
          start,
          end,
          _easingSampleQuarter,
          KeyframeEasing.step,
        );

        expect(linQuarter.opticalMistStrength, closeTo(0.25, 1e-3));
        expect(easeInQuarter.opticalMistStrength, closeTo(0.015625, 1e-3));
        expect(stepQuarter.opticalMistStrength, closeTo(0.0, 1e-4));
        expect(linQuarter.graduatedNd?.densityStops, closeTo(1.0, 1e-2));
        expect(
          linQuarter.localLaplacianConfig?.detailFine,
          closeTo(0.25, 1e-2),
        );

        // JSON persistence round-trip with explicit easing and legacy default Smoothstep (Rust SSOT #[default])
        final kf = VideoGradeKeyframe(
          timeFraction: 0.2,
          stockId: FilmStockId.golden200,
          recipe: end,
          easing: KeyframeEasing.easeOut,
        );
        final encoded = kf.toPersistenceJson(encodeRecipe: bridge.toJson);
        expect(encoded[VideoGradeKeyframeJsonKeys.easing], equals('EaseOut'));
        final parsed = VideoGradeKeyframe.tryFromPersistenceJson(
          encoded,
          decodeRecipe: bridge.fromJson,
        );
        expect(parsed, isNotNull);
        expect(parsed!.easing, equals(KeyframeEasing.easeOut));

        final legacyMap = Map<String, Object?>.of(encoded)
          ..remove(VideoGradeKeyframeJsonKeys.easing);
        final legacyParsed = VideoGradeKeyframe.tryFromPersistenceJson(
          legacyMap,
          decodeRecipe: bridge.fromJson,
        );
        expect(legacyParsed, isNotNull);
        expect(legacyParsed!.easing, equals(KeyframeEasing.smoothstep));
      },
    );

    testWidgets(
      'VideoTimelineScrubberBar renders KeyframeEasing selector when parked on a keyframe and dispatches selection cleanly',
      (tester) async {
        _setViewport(tester, _compactPortraitViewport);
        final baseRecipe = const FilmicBridgeService().defaultRecipe();
        var activeEasing = KeyframeEasing.linear;
        final clip = VideoRollItem(
          id: 'vid-ease-1',
          capturedAt: DateTime.utc(2026, 12, 2),
          videoFilePath: '/tmp/vid_ease.mp4',
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: Uint8List(0),
          width: 1920,
          height: 1080,
          fps: 24,
          duration: const Duration(seconds: 4),
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: '',
          stockId: FilmStockId.standard,
          recipeSnapshot: baseRecipe,
          selectedPreviewFrameIndex: 0,
          selectedPreviewTimeMs: 0,
          recordedFrameBmps: <Uint8List>[Uint8List(0), Uint8List(0)],
          gradeKeyframes: <VideoGradeKeyframe>[
            VideoGradeKeyframe(
              timeFraction: 0.0,
              stockId: FilmStockId.standard,
              recipe: baseRecipe,
              easing: activeEasing,
            ),
          ],
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => VideoTimelineScrubberBar(
                  clip: clip,
                  isKeyframeAtCurrentFrame: true,
                  activeKeyframeEasing: activeEasing,
                  onSelectFrame: (_) {},
                  onToggleKeyframe: () {},
                  onSelectKeyframeEasing: (next) =>
                      setState(() => activeEasing = next),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(
            find.byKey(S79GradingKeys.videoKeyframeEasingRow), findsOneWidget);

        await tester.tap(
          find.byKey(
            S79GradingKeys.videoKeyframeEasingChip(
              KeyframeEasing.smoothstep.name,
            ),
          ),
        );
        await tester.pump();
        expect(activeEasing, equals(KeyframeEasing.smoothstep));
        expect(tester.takeException(), isNull);
      },
    );

    test(
      'FilmLabInteractiveEditTracker delegates FrbInteractiveLodMode preview dims & recipe to Rust FRB SSOT',
      () {
        FilmLabInteractiveEditTracker.resetAll();
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.full),
        );
        final fullDims = FilmLabInteractiveEditTracker.resolvePreviewDims(
          fullWidth: _sampleFullWidth,
          fullHeight: _sampleFullHeight,
        );
        expect(fullDims, equals((_sampleFullWidth, _sampleFullHeight)));

        FilmLabInteractiveEditTracker.begin(
          FilmLabInteractiveEditKind.toneCurve,
        );
        addTearDown(FilmLabInteractiveEditTracker.resetAll);
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.scrubbing),
        );
        final scrubDims = FilmLabInteractiveEditTracker.resolvePreviewDims(
          fullWidth: _sampleFullWidth,
          fullHeight: _sampleFullHeight,
        );
        expect(
          scrubDims,
          equals((_sampleFullWidth ~/ 2, _sampleFullHeight ~/ 2)),
        );

        final recipe = const FilmicBridgeService().defaultRecipe().copyWith(
              colorSpace: OutputColorSpace.displayP3.toRust(),
            );
        final scrubRecipe =
            FilmLabInteractiveEditTracker.resolvePreviewRecipe(recipe);
        expect(
          scrubRecipe.typedColorSpace,
          equals(OutputColorSpace.sRgb),
          reason: 'Scrubbing LOD normalizes preview recipe via Rust SSOT',
        );

        FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.toneCurve);
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.full),
        );
      },
    );

    testWidgets(
      'FilmLabLutLibraryShelf exposes monochrome Export .cube action producing valid 33^3 .cube LUT via exportSrgbRecipeCubeLut',
      (tester) async {
        _setViewport(tester, _compactPortraitViewport);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        String? exportedPath;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: FilmLabLutLibraryShelf(
                savedLuts: const <SavedCubeLutEntry>[],
                activeLutId: null,
                hasActiveCustomLut: false,
                mixStrength: 1.0,
                onSelectLut: (_) {},
                onDeleteLut: (_) {},
                onChangeMixStrength: (_) async {},
                onExportCubeLut: () {
                  ctrl
                      .exportActiveRecipeSrgbCubeLut(dimension: _sampleCubeDim)
                      .then(
                        (p) => exportedPath = p,
                      );
                },
              ),
            ),
          ),
        );
        await tester.pump();
        _expectZeroBorderAllInside(
          tester,
          find.byType(FilmLabLutLibraryShelf),
          contextLabel: 'FilmLabLutLibraryShelf',
        );

        final exportFinder =
            find.byKey(S79GradingKeys.lutShelfExportCubeButton);
        expect(exportFinder, findsOneWidget);
        await tester.tap(exportFinder);
        await tester.runAsync(() async {
          exportedPath ??= await ctrl.exportActiveRecipeSrgbCubeLut(
            dimension: _sampleCubeDim,
          );
        });
        await tester.pump();

        expect(exportedPath, isNotNull);
        final lutFile = File(exportedPath!);
        expect(lutFile.existsSync(), isTrue);
        final cubeText = lutFile.readAsStringSync();
        expect(cubeText, contains('LUT_3D_SIZE $_sampleCubeDim'));
        final parsed = const FilmicBridgeService().parseCustomCubeLut(cubeText);
        expect(parsed.dimension, equals(_sampleCubeDim));
        expect(parsed.latticePoints, equals(_sampleCubePoints));
      },
    );

    testWidgets(
      'DarkroomMoreMenu exposes Archive Lossless DNG and controller archives real RAW negative via compressDngArchivalLossless',
      (tester) async {
        _setViewport(tester, _compactPortraitViewport);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final beforeCapture =
            container.read(filmicStudioControllerProvider).selectedCapture;
        expect(beforeCapture, isNotNull);
        expect(beforeCapture!.summary.hasNegative, isTrue);

        DarkroomMoreAction? tappedAction;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: DarkroomMoreMenu(
                activeActions: const <DarkroomMoreAction>{},
                onSelect: (action) => tappedAction = action,
                showTrashBin: false,
                trashedCount: 0,
                onToggleTrashBin: () {},
                canExportOriginal: true,
              ),
            ),
          ),
        );
        await tester.pump();

        await tester.tap(find.byKey(DarkroomMoreMenu.buttonKey));
        await tester.pumpAndSettle();
        final archiveItemFinder = find.byKey(
          S79GradingKeys.darkroomMoreArchiveLosslessDngButton,
        );
        expect(archiveItemFinder, findsOneWidget);
        await tester.tap(archiveItemFinder);
        await tester.pumpAndSettle();
        expect(tappedAction, equals(DarkroomMoreAction.archiveLosslessDng));

        late final ArchivalDngReport? firstReport;
        late final ArchivalDngReport? secondReport;
        await tester.runAsync(() async {
          firstReport = await ctrl.archiveSelectedCaptureDngLossless();
          secondReport = await ctrl.archiveSelectedCaptureDngLossless();
        });

        expect(firstReport, isNotNull);
        expect(
          firstReport!.outcome,
          anyOf(
            equals(ArchivalDngOutcome.compressed),
            equals(ArchivalDngOutcome.alreadyCompressed),
          ),
        );
        expect(
          firstReport!.archivedBytes.toInt(),
          lessThanOrEqualTo(firstReport!.originalBytes.toInt()),
        );
        expect(secondReport, isNotNull);
        expect(
          secondReport!.outcome,
          equals(ArchivalDngOutcome.alreadyCompressed),
        );
      },
    );
  });
}
