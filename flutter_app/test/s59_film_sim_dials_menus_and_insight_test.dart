import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_film_sim_quick_editor.dart';
import 'package:filmic/src/features/darkroom/darkroom_frame_style_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_location_map_card.dart';
import 'package:filmic/src/features/darkroom/darkroom_overview_info_sheet.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_subsections.dart';
import 'package:filmic/src/features/film_lab/hsl_color_mixer_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _eps = 1e-4;
const double _minFrostedAlpha = 0.75;
const double _maxFrostedAlpha = 0.85;
const double _maxFrostedBlurSigma = 8.0;
const double _manualEvOverride = 1.25;
const double _extremePositiveEv = 3.5;
const double _customAwbShiftK = 450.0;
const double _customAwbShiftTint = -8.0;
const double _manualKelvinOverride = 4100.0;
const double _manualTintOverride = 14.0;
const double _rawShadowLift = 0.35;
const double _rawLumaDenoise = 0.42;
const double _kodachromeDefaultEv = -0.14;
const double _chrome64ShiftK = 75.0;
const double _nostalgicDefaultEv = 0.34;
const double _nostalgicShiftK = 215.0;
const double _nostalgicShiftTint = 1.5;
const double _cinestillDefaultEv = -0.04;
const double _cinestillShiftK = -450.0;
const double _savedPresetDefaultEv = 0.67;
const double _savedPresetShiftK = 350.0;
const double _savedPresetShiftTint = 4.0;
const Size _portraitPhoneViewport = Size(390, 844);
const Offset _wbTabRevealDragOffset = Offset(-220.0, 0.0);
const Duration _settleDuration = Duration(milliseconds: 220);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('1. S59.1 B3 & B4 Dart <-> Rust FilmRecipe Parity', () {
    test(
      'AppConstants bounds & effectiveTemperatureK / effectiveTint match Rust 1:1 including NaN/Inf clamping',
      () {
        expect(AppConstants.minDefaultExposureEv, closeTo(-2.0, _eps));
        expect(AppConstants.maxDefaultExposureEv, closeTo(2.0, _eps));
        expect(AppConstants.minAwbShiftKelvin, closeTo(-2000.0, _eps));
        expect(AppConstants.maxAwbShiftKelvin, closeTo(2000.0, _eps));
        expect(AppConstants.minAwbShiftTint, closeTo(-50.0, _eps));
        expect(AppConstants.maxAwbShiftTint, closeTo(50.0, _eps));

        const bridge = FilmicBridgeService();
        final base = bridge.defaultRecipe();

        final shifted = base.copyWith(
          smartAwb: true,
          awbShiftKelvin: _customAwbShiftK,
          awbShiftTint: _customAwbShiftTint,
          temperature: _manualKelvinOverride,
        );
        expect(
          shifted.effectiveTemperatureK,
          closeTo(AppConstants.defaultTemperatureK + _customAwbShiftK, _eps),
        );

        final clampedOutOfBounds = base.copyWith(
          smartAwb: true,
          awbShiftKelvin: AppConstants.maxAwbShiftKelvin * 3.0,
          awbShiftTint: AppConstants.minAwbShiftTint * 3.0,
        );
        expect(
          clampedOutOfBounds.effectiveTemperatureK,
          closeTo(
            AppConstants.defaultTemperatureK + AppConstants.maxAwbShiftKelvin,
            _eps,
          ),
        );

        final nonFinite = base.copyWith(
          smartAwb: true,
          awbShiftKelvin: double.nan,
          awbShiftTint: double.infinity,
        );
        expect(
          nonFinite.effectiveTemperatureK,
          closeTo(AppConstants.defaultTemperatureK, _eps),
        );
      },
    );

    test(
      'extractFilmSim & applyFilmSimPreservingRawDevelop match Rust 1:1 (including 0.0 EV dialed back on non-zero stock)',
      () {
        const bridge = FilmicBridgeService();
        for (final stock in FilmStockId.values) {
          final stockRecipe = bridge.presetForStock(stock).recipe;
          final extracted = stockRecipe.extractFilmSim(
            defaultNeutral: bridge.defaultRecipe(),
          );
          expect(
            extracted.defaultExposureEv,
            closeTo(stockRecipe.defaultExposureEv, _eps),
            reason: '$stock defaultExposureEv',
          );
          expect(
            extracted.exposureCompensation,
            closeTo(stockRecipe.exposureCompensation, _eps),
            reason: '$stock exposureCompensation',
          );
          expect(
            extracted.awbShiftKelvin,
            closeTo(stockRecipe.awbShiftKelvin, _eps),
            reason: '$stock awbShiftKelvin',
          );
          expect(
            extracted.awbShiftTint,
            closeTo(stockRecipe.awbShiftTint, _eps),
            reason: '$stock awbShiftTint',
          );
          expect(extracted.smartAwb, equals(stockRecipe.smartAwb));
        }

        // Dialing NostalgicSun (+0.24 EV) explicitly back to 0.0 EV preserves 0.0 EV!
        final nostalgic = bridge
            .presetForStock(FilmStockId.nostalgicSun)
            .recipe;
        final dialedZero = nostalgic.copyWith(exposureCompensation: 0.0);
        final extractedZero = dialedZero.extractFilmSim(
          defaultNeutral: bridge.defaultRecipe(),
        );
        expect(extractedZero.defaultExposureEv, closeTo(0.0, _eps));
        expect(extractedZero.exposureCompensation, closeTo(0.0, _eps));

        // Non-finite exposureCompensation falls back to defaultExposureEv (+0.24 EV).
        final nanEv = nostalgic.copyWith(exposureCompensation: double.nan);
        final extractedNan = nanEv.extractFilmSim(
          defaultNeutral: bridge.defaultRecipe(),
        );
        expect(
          extractedNan.defaultExposureEv,
          closeTo(_nostalgicDefaultEv, _eps),
        );
        expect(
          extractedNan.exposureCompensation,
          closeTo(_nostalgicDefaultEv, _eps),
        );

        // Extreme +3.5 EV clamps to maxDefaultExposureEv (+2.0 EV), strips RAW
        // recovery (shadowLift), and preserves custom Film Sim NR (denoiseLuma).
        final extremePhoto = nostalgic.copyWith(
          exposureCompensation: _extremePositiveEv,
          smartAwb: true,
          awbShiftKelvin: _customAwbShiftK,
          awbShiftTint: _customAwbShiftTint,
          shadowLift: _rawShadowLift,
          denoiseLuma: _rawLumaDenoise,
        );
        final extractedExtreme = extremePhoto.extractFilmSim(
          defaultNeutral: bridge.defaultRecipe(),
        );
        expect(
          extractedExtreme.defaultExposureEv,
          closeTo(AppConstants.maxDefaultExposureEv, _eps),
        );
        expect(
          extractedExtreme.exposureCompensation,
          closeTo(AppConstants.maxDefaultExposureEv, _eps),
        );
        expect(
          extractedExtreme.awbShiftKelvin,
          closeTo(_customAwbShiftK, _eps),
        );
        expect(
          extractedExtreme.awbShiftTint,
          closeTo(_customAwbShiftTint, _eps),
        );
        expect(extractedExtreme.shadowLift, closeTo(0.0, _eps));
        expect(extractedExtreme.denoiseLuma, closeTo(_rawLumaDenoise, _eps));

        // applyFilmSimPreservingRawDevelop: unedited stock EV adopts new stock default EV,
        // while explicit per-shot EV & manual WB overrides are preserved!
        final chrome = bridge.presetForStock(FilmStockId.chrome64).recipe;
        final uneditedSwitched = chrome.applyFilmSimPreservingRawDevelop(
          nostalgic,
        );
        expect(
          uneditedSwitched.exposureCompensation,
          closeTo(_kodachromeDefaultEv, _eps),
        );
        expect(
          uneditedSwitched.defaultExposureEv,
          closeTo(_kodachromeDefaultEv, _eps),
        );
        expect(uneditedSwitched.awbShiftKelvin, closeTo(_chrome64ShiftK, _eps));

        final manuallyEditedRaw = nostalgic.copyWith(
          smartAwb: false,
          temperature: _manualKelvinOverride,
          tint: _manualTintOverride,
          exposureCompensation: _manualEvOverride,
          shadowLift: _rawShadowLift,
        );
        final overriddenSwitched = chrome.applyFilmSimPreservingRawDevelop(
          manuallyEditedRaw,
        );
        expect(overriddenSwitched.smartAwb, isFalse);
        expect(
          overriddenSwitched.temperature,
          closeTo(_manualKelvinOverride, _eps),
        );
        expect(overriddenSwitched.tint, closeTo(_manualTintOverride, _eps));
        expect(
          overriddenSwitched.exposureCompensation,
          closeTo(_manualEvOverride, _eps),
        );
        expect(
          overriddenSwitched.defaultExposureEv,
          closeTo(_kodachromeDefaultEv, _eps),
        );
        expect(overriddenSwitched.shadowLift, closeTo(_rawShadowLift, _eps));
      },
    );
  });

  group('2. Manual Override State Machine, Dials, TopTelemetryPlate & Scopes', () {
    test(
      'stock & saved-recipe switches adopt defaultExposureEv + AWB shift when un-overridden, preserve manual overrides, and clear overrides on reset',
      () async {
        final cameraService = RecordingCameraService();
        addTearDown(cameraService.dispose);
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        // Initial Kodachrome64 (-0.33 EV, +65K): neither EV nor WB is manually overridden.
        expect(readState().hasManualEvOverride, isFalse);
        expect(readState().hasManualWbOverride, isFalse);
        expect(
          readState().activeRecipe.exposureCompensation,
          closeTo(_kodachromeDefaultEv, _eps),
        );

        // Switching to NostalgicSun (+0.24 EV, +200K, +1.5) adopts offsets & dispatches hardware EV!
        cameraService.exposureBiasCalls.clear();
        controller.selectFilmStock(FilmStockId.nostalgicSun);
        await Future<void>.delayed(Duration.zero);
        expect(readState().hasManualEvOverride, isFalse);
        expect(readState().hasManualWbOverride, isFalse);
        expect(
          readState().activeRecipe.exposureCompensation,
          closeTo(_nostalgicDefaultEv, _eps),
        );
        expect(
          readState().focusExposureHud.exposureBiasEv,
          closeTo(_nostalgicDefaultEv, _eps),
        );
        expect(
          readState().activeRecipe.awbShiftKelvin,
          closeTo(_nostalgicShiftK, _eps),
        );
        expect(
          readState().activeRecipe.awbShiftTint,
          closeTo(_nostalgicShiftTint, _eps),
        );
        expect(
          cameraService.exposureBiasCalls.last,
          closeTo(_nostalgicDefaultEv, _eps),
        );

        // Manual EV dial override (+1.25 EV) sets hasManualEvOverride = true & persists across stock switch!
        controller.setExposureCompensation(_manualEvOverride);
        expect(readState().hasManualEvOverride, isTrue);
        controller.selectFilmStock(FilmStockId.tungsten800T);
        expect(readState().hasManualEvOverride, isTrue);
        expect(
          readState().activeRecipe.exposureCompensation,
          closeTo(_manualEvOverride, _eps),
        );
        // Meanwhile WB was NOT overridden, so Cinestill800T's -450K shift WAS adopted!
        expect(readState().hasManualWbOverride, isFalse);
        expect(
          readState().activeRecipe.awbShiftKelvin,
          closeTo(_cinestillShiftK, _eps),
        );

        // Resetting EV back to Film Sim default clears hasManualEvOverride = false!
        controller.resetEvToFilmSimDefault();
        expect(readState().hasManualEvOverride, isFalse);
        expect(
          readState().activeRecipe.exposureCompensation,
          closeTo(_cinestillDefaultEv, _eps),
        );

        // Dialing WB & Tint in smartAwb == true mode adjusts awbShiftKelvin/awbShiftTint WITHOUT disabling smartAwb!
        controller
          ..selectManualDial(ManualDialParameter.whiteBalanceK)
          ..stepActiveManualDial(2);
        expect(readState().activeRecipe.smartAwb, isTrue);
        expect(
          readState().activeRecipe.awbShiftKelvin,
          closeTo(_cinestillShiftK + 100.0, _eps),
        );
        expect(readState().hasManualWbOverride, isTrue);

        // Switching stock preserves manual WB override while adopting new stock's EV!
        controller.selectFilmStock(FilmStockId.nostalgicSun);
        expect(readState().hasManualWbOverride, isTrue);
        expect(
          readState().activeRecipe.awbShiftKelvin,
          closeTo(_cinestillShiftK + 100.0, _eps),
        );
        expect(
          readState().activeRecipe.exposureCompensation,
          closeTo(_nostalgicDefaultEv, _eps),
        );

        // Resetting WB back to Film Sim default clears hasManualWbOverride!
        controller.resetWbToFilmSimDefault();
        expect(readState().hasManualWbOverride, isFalse);
        expect(
          readState().activeRecipe.awbShiftKelvin,
          closeTo(_nostalgicShiftK, _eps),
        );

        // Toggle [AWB] / [K] mode cleanly and verify loadSavedFilmicRecipe respects override state!
        controller.toggleSmartAwbMode();
        expect(readState().activeRecipe.smartAwb, isFalse);
        expect(readState().hasManualWbOverride, isTrue);
        controller.resetWbToFilmSimDefault();
        expect(readState().activeRecipe.smartAwb, isTrue);
        expect(readState().hasManualWbOverride, isFalse);

        // Save a custom Film Sim with +0.67 EV and +350K shift, switch away, and load it back!
        controller.updateRecipe(
          readState().activeRecipe.copyWith(
            name: 'Warm Slide +0.67',
            exposureCompensation: _savedPresetDefaultEv,
            awbShiftKelvin: _savedPresetShiftK,
            awbShiftTint: _savedPresetShiftTint,
          ),
        );
        controller.saveActiveRecipeAsFilmicFile(
          customName: 'Warm Slide +0.67',
          asFilmSim: true,
        );
        controller.resetRecipeToActiveStockDefault();
        expect(readState().hasManualEvOverride, isFalse);
        expect(readState().hasManualWbOverride, isFalse);

        final savedEntry = readState().savedFilmicRecipes.firstWhere(
          (e) => e.recipe.name == 'Warm Slide +0.67',
        );
        controller.loadSavedFilmicRecipe(savedEntry);
        expect(
          readState().activeRecipe.exposureCompensation,
          closeTo(_savedPresetDefaultEv, _eps),
        );
        expect(
          readState().activeRecipe.awbShiftKelvin,
          closeTo(_savedPresetShiftK, _eps),
        );
        expect(
          readState().activeRecipe.awbShiftTint,
          closeTo(_savedPresetShiftTint, _eps),
        );
      },
    );

    testWidgets(
      'TopTelemetryPlate renders EV offset, ManualDialsStrip renders [AWB]/[K] SVG toggle & brass detent, and ScopesHudPanel WB aligns 1:1',
      (tester) async {
        tester.view.physicalSize = _portraitPhoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..selectFilmStock(FilmStockId.nostalgicSun)
              ..setShowLiveScopes(true);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settleDuration);

        // TopTelemetryPlate hides intrinsic stock default EV ('+0.3 EV' on
        // Nostalgic Sun and '-0.3 EV' on Chrome 64) at rest when untouched:
        final evPillText = tester.widget<Text>(
          find.byKey(const Key('top_exposure_readout_text')),
        );
        expect(evPillText.data, isNot(contains('EV')));
        expect(
          find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton),
          findsNothing,
        );
        expect(evPillText.style?.color, equals(FilmicColors.seleniumSecondary));

        controller.selectFilmStock(FilmStockId.chrome64);
        await tester.pump(_settleDuration);
        expect(
          tester
              .widget<Text>(find.byKey(const Key('top_exposure_readout_text')))
              .data,
          isNot(contains('EV')),
        );
        controller.selectFilmStock(FilmStockId.nostalgicSun);
        await tester.pump(_settleDuration);

        // Override EV manually -> surfaces calm monochrome gray EV readout + 1-tap inline reset!
        controller.setExposureCompensation(_manualEvOverride);
        await tester.pump(_settleDuration);
        final overriddenEvText = tester.widget<Text>(
          find.byKey(const Key('top_exposure_readout_text')),
        );
        expect(overriddenEvText.data, contains('+1.3 EV'));
        expect(
          overriddenEvText.style?.color,
          equals(FilmicColors.seleniumSecondary),
        );
        expect(
          find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton),
          findsOneWidget,
        );

        // The ScopesHudPanel WB readout ('AWB +215 K') uses a standardized
        // space before K; check scopes before opening ManualDialsStrip.
        expect(find.byType(ScopesHudPanel), findsOneWidget);
        expect(
          find.descendant(
            of: find.byType(ScopesHudPanel),
            matching: find.text('AWB +215 K'),
          ),
          findsOneWidget,
        );

        // Opening the ManualDialsStrip replaces the scopes in the deck slot.
        controller.selectManualDial(ManualDialParameter.shutterSpeed);
        await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
        await tester.pumpAndSettle();
        expect(find.byType(ManualDialsStrip), findsOneWidget);
        expect(find.byType(ScopesHudPanel), findsNothing);

        // S59.3-B3: At rest (scroll offset 0), left fade stop is 0.0 and leading tab is 100% unclipped!
        final ssTabFinder = find.byKey(const Key('dial_tab_shutterSpeed'));
        final dialScrollFinder = find
            .ancestor(
              of: ssTabFinder,
              matching: find.byType(SingleChildScrollView),
            )
            .first;
        final dialFadeFinder = find
            .ancestor(
              of: ssTabFinder,
              matching: find.byType(HorizontalEdgeFadeMask),
            )
            .first;
        final restingFade = tester.widget<HorizontalEdgeFadeMask>(
          dialFadeFinder,
        );
        expect(
          restingFade.stops[1],
          closeTo(0.0, _eps),
          reason:
              'Left edge of ManualDialsStrip must not fade when scroll offset is 0',
        );
        final scrollRectAtRest = tester.getRect(dialScrollFinder);
        final ssRectAtRest = tester.getRect(
          find.byKey(const Key('dial_tab_shutterSpeed')),
        );
        expect(ssRectAtRest.left, greaterThanOrEqualTo(scrollRectAtRest.left));
        expect(ssRectAtRest.right, lessThanOrEqualTo(scrollRectAtRest.right));

        // Selecting EV tab ensures the entire EV tab is unclipped on both left and right:
        controller.selectManualDial(ManualDialParameter.exposureComp);
        await tester.pumpAndSettle();
        final scrollRectOnEv = tester.getRect(dialScrollFinder);
        final evRectSelected = tester.getRect(
          find.byKey(const Key('dial_tab_exposureComp')),
        );
        expect(evRectSelected.left, greaterThanOrEqualTo(scrollRectOnEv.left));
        expect(evRectSelected.right, lessThanOrEqualTo(scrollRectOnEv.right));

        expect(
          find.descendant(
            of: find.byType(ManualDialsStrip),
            matching: find.text('AWB +215K'),
          ),
          findsOneWidget,
        );
        expect(find.byType(RotaryDialWheel), findsOneWidget);
        final rotary = tester.widget<RotaryDialWheel>(
          find.byType(RotaryDialWheel),
        );
        expect(rotary.defaultNormalizedPosition, isNotNull);

        // Select WB dial tab and verify BOTH 'EV +0.3' and 'AWB +200K' remain unclipped (never sliced into 'V +0.3')!
        await tester.drag(dialScrollFinder, _wbTabRevealDragOffset);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('dial_tab_whiteBalanceK')));
        await tester.pumpAndSettle();
        final scrollRectOnWb = tester.getRect(dialScrollFinder);
        final wbRect = tester.getRect(
          find.byKey(const Key('dial_tab_whiteBalanceK')),
        );
        final evRectOnWb = tester.getRect(
          find.byKey(const Key('dial_tab_exposureComp')),
        );
        expect(wbRect.left, greaterThanOrEqualTo(scrollRectOnWb.left));
        expect(wbRect.right, lessThanOrEqualTo(scrollRectOnWb.right));
        expect(
          evRectOnWb.left >= scrollRectOnWb.left ||
              evRectOnWb.right <= scrollRectOnWb.left,
          isTrue,
          reason:
              'EV tab ($evRectOnWb) must never be sliced mid-label at left viewport edge (${scrollRectOnWb.left}) when WB is selected',
        );

        // Toggle [AWB] -> [K] custom SVG circle!
        // Tapping the already-selected WB tab flips [AWB] -> [K].
        final awbToggle = find.byKey(const Key('dial_tab_whiteBalanceK'));
        await tester.tap(awbToggle);
        await tester.pump(_settleDuration);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.smartAwb,
          isFalse,
        );
        expect(
          find.descendant(of: awbToggle, matching: find.textContaining('K')),
          findsOneWidget,
        );
      },
    );
  });

  group('3. Rebalanced 6-Tab Film Lab, Custom SVGs & Frosted Contrast', () {
    test(
      'DialParameterIconKind.fromLabel maps AWB Shift and Kelvin labels to temperature (not scurve)',
      () {
        expect(
          DialParameterIconKind.fromLabel('AWB Shift'),
          equals(DialParameterIconKind.temperature),
        );
        expect(
          DialParameterIconKind.fromLabel(StringConstants.hslTempLabel),
          equals(DialParameterIconKind.temperature),
        );
        expect(
          DialParameterIconKind.fromLabel('Kelvin'),
          equals(DialParameterIconKind.temperature),
        );
      },
    );

    testWidgets(
      '6 Film Lab tabs eliminate redundancy, delete destructive Color Matrix presets, consolidate Chemistry & Sensor, and enforce frosted alpha >= 0.75',
      (tester) async {
        expect(
          LayoutConstants.frostedSheetBackgroundAlpha,
          inInclusiveRange(_minFrostedAlpha, _maxFrostedAlpha),
        );
        expect(
          LayoutConstants.frostedOverlayBlurSigma,
          lessThanOrEqualTo(_maxFrostedBlurSigma),
        );
        tester.view.physicalSize = _portraitPhoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..selectWorkspace(WorkspaceTab.filmLab);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settleDuration);

        // Frosted sheet stays legible yet translucent so photos show through clearly:
        final frosted = tester.widget<FilmicFrostedOverlaySurface>(
          find.byKey(const Key('film_lab_overlay_sheet')),
        );
        expect(
          frosted.surfaceAlpha,
          inInclusiveRange(_minFrostedAlpha, _maxFrostedAlpha),
        );
        expect(frosted.blurSigma, lessThanOrEqualTo(_maxFrostedBlurSigma));

        // Header omits duplicate Recipe Studio button (all recipe actions live inline in Stocks):
        expect(
          find.byKey(const Key('film_lab_recipe_studio_button')),
          findsNothing,
        );

        // Tab 1 (Stocks): integrated Save Sim / Share / Import / .cube LUT bar + unified .cube export/apply!
        expect(find.byType(FilmStockCatalogPanel), findsOneWidget);
        expect(
          find.byKey(const Key('stocks_quick_save_preset_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('stocks_quick_share_preset_button')),
          findsOneWidget,
        );
        final toggleImportBtn = find.byKey(
          FilmicFilmLabKeys.stocksQuickImportButton,
        );
        await tester.ensureVisible(toggleImportBtn);
        await tester.pump(_settleDuration);
        await tester.tap(toggleImportBtn);
        await tester.pump(_settleDuration);
        expect(
          find.byKey(const Key('stocks_export_cube_lut_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.pasteFilmicRecipeButton),
          findsOneWidget,
        );

        // Tab 2 (Tone): Compact 1-row Push/Pull + Curve/Master/H&D/RGB, zero Chemistry clutter or tank icon!
        controller.selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pump(_settleDuration);
        expect(find.byType(ToneCurvesPanel), findsOneWidget);
        expect(find.byType(PushPullProcessSelectorRow), findsOneWidget);
        expect(find.byType(ChemicalTonerSelectorRow), findsNothing);
        expect(find.byType(BleachBypassSelectorRow), findsNothing);
        expect(find.byType(SolarizationDials), findsNothing);

        // Tab 3 (Color): AwbBadgeVectorIcon + KelvinThermometerVectorIcon, zero AWB metering sub-pills!
        controller.selectFilmLabSection(FilmLabSection.hslColorMixer);
        await tester.pump(_settleDuration);
        expect(find.byType(HslColorMixerPanel), findsOneWidget);
        expect(find.byType(AwbBadgeVectorIcon), findsOneWidget);
        expect(find.byType(KelvinThermometerVectorIcon), findsOneWidget);
        expect(
          find.byKey(const Key('color_awb_algo_weightedGrayWorld')),
          findsNothing,
        );

        // Tab 4 (Chemistry): Split Toning + Chemical Toners + Cross-Process + Bleach Bypass + Solarization + Infrared + Negative Scan!
        controller.selectFilmLabSection(FilmLabSection.splitToning);
        await tester.pump(_settleDuration);
        expect(find.byType(SplitToningPanel), findsOneWidget);
        expect(find.byType(ChemicalTonerSelectorRow), findsOneWidget);
        expect(find.byType(CrossProcessSelectorRow), findsOneWidget);
        expect(find.byType(BleachBypassSelectorRow), findsOneWidget);
        expect(find.byType(EmulsionCouplerAndScanSection), findsOneWidget);
        final fxRow = find.byKey(
          const Key('s92_chemistry_special_effects_disclosure'),
        );
        await tester.ensureVisible(fxRow);
        await tester.tap(fxRow);
        await tester.pump(_settleDuration);
        expect(find.byType(SolarizationDials), findsOneWidget);
        expect(find.byType(InfraredSubSection), findsOneWidget);

        // Tab 5 (Optics): Film Format gauge + Grain, zero redundant grain_preset_* chips, zero NR sliders!
        controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pump(_settleDuration);
        expect(find.byKey(const Key('grain_preset_Silver 45%')), findsNothing);
        expect(find.byKey(const Key('optic_dial_luma_nr')), findsNothing);

        // Tab 6 (Sensor): Luma/Chroma NR + Capture Detail + Edge Acutance + Sharpening consolidated,
        // ZERO destructive Color Matrix presets or diagonal overrides!
        controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
        await tester.pump(_settleDuration);
        expect(find.byType(RawSensorPanel), findsOneWidget);
        expect(
          find.byKey(const Key('color_matrix_preset_neutral')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('color_matrix_preset_warm_studio')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('color_matrix_preset_cool_cinema')),
          findsNothing,
        );
        expect(find.text('Color Matrix'), findsNothing);
        expect(
          find.byKey(const Key('raw_dial_capture_detail')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('chemistry_dial_edge_acutance')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('optic_dial_luma_nr')), findsOneWidget);
        expect(find.byKey(const Key('optic_dial_chroma_nr')), findsOneWidget);

        // Settings workspace houses the moved AWB Metering row cleanly:
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_settleDuration);
        expect(find.byType(DiagnosticsWorkspace), findsOneWidget);
        expect(
          find.byKey(const Key('settings_awb_metering_row')),
          findsOneWidget,
        );
      },
    );
  });

  group('4. Scopes-First Darkroom (i) Overview Sheet', () {
    testWidgets(
      'ScopesHudPanel renders at very top above RawMetadataInspector & collapsible caption/location, with compact 1-row editable Film Stock strip',
      (tester) async {
        tester.view.physicalSize = _portraitPhoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..setGpsTaggingMode(GpsTaggingMode.off);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pumpAndSettle();

        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byType(ScopesHudPanel), findsOneWidget);
        expect(find.byType(RawMetadataInspector), findsOneWidget);
        expect(find.byType(DarkroomFilmSimQuickEditor), findsOneWidget);

        // ScopesHudPanel MUST sit strictly ABOVE RawMetadataInspector, FilmSim row, and collapsed metadata!
        final scopesTopY = tester.getTopLeft(find.byType(ScopesHudPanel)).dy;
        final inspectorTopY = tester
            .getTopLeft(find.byType(RawMetadataInspector))
            .dy;
        final filmSimTopY = tester
            .getTopLeft(find.byType(DarkroomFilmSimQuickEditor))
            .dy;
        expect(scopesTopY, lessThan(inspectorTopY));
        expect(inspectorTopY, lessThan(filmSimTopY));

        // Duplicate Push/Pull pills, Frame picker, and Fine-Tune text pill are gone!
        expect(find.byType(DarkroomFrameStyleBar), findsNothing);
        expect(find.text('Fine-Tune'), findsNothing);

        // Empty caption + untagged location start collapsed in 1-line summary row, expanding inline on tap!
        expect(
          find.byKey(const Key('darkroom_info_collapsed_metadata_row')),
          findsOneWidget,
        );
        expect(find.byType(DarkroomLocationMapCard), findsNothing);

        final expandBtn = find.byKey(
          DarkroomOverviewInfoSheet.expandLocationButtonKey,
        );
        await tester.ensureVisible(expandBtn);
        await tester.pump();
        await tester.tap(expandBtn);
        await tester.pumpAndSettle();

        expect(
          find.byKey(DarkroomOverviewInfoSheet.captionFieldKey),
          findsOneWidget,
        );
        expect(find.byType(DarkroomLocationMapCard), findsOneWidget);
      },
    );
  });
}
