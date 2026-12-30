import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/utils/dial_readout_format.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_action_pill.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_history_panel.dart';
import 'package:filmic/src/features/film_lab/film_lab_section_tabs.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/hsl_color_mixer_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Phone portrait window used by the screenshot tour.
const Size _phoneWindow = Size(430, 932);
const Size _compact360Viewport = Size(360, 640);
const Duration _settlePump = Duration(milliseconds: 50);

/// Split-tone dial ranges and double-tap resets at HEAD (pre-S17 Split tab).
typedef _DialSpec = ({double min, double max, double step, double reset});
const Map<String, _DialSpec> _headSplitToneDials = <String, _DialSpec>{
  StringConstants.splitToneShadowHueLabel: (
    min: 0.0,
    max: 360.0,
    step: 5.0,
    reset: 210.0,
  ),
  StringConstants.splitToneShadowSaturationLabel: (
    min: 0.0,
    max: 1.0,
    step: 0.02,
    reset: 0.0,
  ),
  StringConstants.splitToneHighlightHueLabel: (
    min: 0.0,
    max: 360.0,
    step: 5.0,
    reset: 42.0,
  ),
  StringConstants.splitToneHighlightSaturationLabel: (
    min: 0.0,
    max: 1.0,
    step: 0.02,
    reset: 0.0,
  ),
  StringConstants.splitToneBalanceLabel: (
    min: -1.0,
    max: 1.0,
    step: 0.05,
    reset: 0.0,
  ),
  FilmicFilmLabStrings.chemistryBleachBypassLabel: (
    min: 0.0,
    max: 1.0,
    step: LayoutConstants.hslDialStep,
    reset: 0.0,
  ),
};

/// Off-default split-tone values, so every reset is observable.
const double _offDefaultHue = 100.0;
const double _offDefaultFraction = 0.5;

/// Non-zero, off-step peaking sensitivity for the Settings readout check.
const double _settingsPeakingSensitivity = 0.35;

const int _sampleLutDimension = 2;
const int _toneCurveSampleCount = 64;
const String _sampleLutName = 'Filmic Warm Amber';
const String _sampleLutTitleWithLattice = '$_sampleLutName 2x2x2';
const String _bareLutTitle = 'Portra Look';
const String _legacyBenchIdleStatus = 'Off (bench active)';
const String _calibrationBenchShortDescription =
    'Reference scenes for testing. Not a live camera.';
const double _expectedEdgeFadePx360 = 10.8;
const double _edgeFadeTolerance = 1e-4;

const Key _awbAutoPillKey = Key('color_awb_mode_auto');
const Key _awbManualPillKey = Key('color_awb_mode_manual');
const Key _noCameraPlateKey = Key('viewfinder_plate_noCamera');
const Key _filmLabOverlaySheetKey = Key('film_lab_overlay_sheet');
const Key _liveCameraRetryKey = Key('live_camera_retry_button');
const Key _liveCameraBenchHintKey = Key('live_camera_open_settings_hint');

CustomLutSummary _lutSummary(String title) => CustomLutSummary(
  title: title,
  dimension: _sampleLutDimension,
  latticePoints:
      _sampleLutDimension * _sampleLutDimension * _sampleLutDimension,
  domainMin: Float32List(3),
  domainMax: Float32List.fromList(<double>[1.0, 1.0, 1.0]),
);

void _setWindow(WidgetTester tester, Size window) {
  tester.view.physicalSize = window;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<void> _pumpScrollable(WidgetTester tester, Widget child) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(body: SingleChildScrollView(child: child)),
    ),
  );
  await tester.pump();
}

Future<ProviderContainer> _benchContainer(WidgetTester tester) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  return container;
}

Future<void> _pumpInScope(
  WidgetTester tester,
  ProviderContainer container,
  Widget child,
) async {
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(home: Scaffold(body: child)),
    ),
  );
  await tester.pump(_settlePump);
}

BoxDecoration _decorationInside(WidgetTester tester, Finder finder) {
  final container = tester.widget<Container>(
    find
        .descendant(
          of: finder,
          matching: find.byWidgetPredicate(
            (widget) => widget is Container && widget.decoration != null,
          ),
        )
        .first,
  );
  return container.decoration! as BoxDecoration;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('F1 HSL colour mixer band selector', () {
    testWidgets('shows Master Sat, 8 swatches, and only the selected band', (
      tester,
    ) async {
      _setWindow(tester, _phoneWindow);
      FilmRecipe recipe = getDefaultRecipe();
      await _pumpScrollable(
        tester,
        StatefulBuilder(
          builder: (context, setState) => HslColorMixerPanel(
            recipe: recipe,
            onUpdateRecipe: (updated) => setState(() => recipe = updated),
          ),
        ),
      );

      Finder bandDialSemantics(HslColorBand band, String channelLabel) =>
          find.byWidgetPredicate(
            (widget) =>
                widget is TactileDialRow &&
                widget.label == channelLabel &&
                widget.semanticsLabel == '${band.label} $channelLabel',
          );

      expect(
        find.byWidgetPredicate(
          (widget) =>
              widget is TactileDialRow &&
              widget.label == HslColorMixerPanel.saturationLabel &&
              widget.semanticsLabel == 'Master Saturation',
        ),
        findsOneWidget,
      );
      for (final band in HslColorBand.values) {
        final swatch = find.byKey(
          Key('${StringConstants.hslBandSwatchKeyPrefix}${band.name}'),
        );
        expect(swatch, findsOneWidget);
        final size = tester.getSize(swatch);
        expect(
          size.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          size.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
      }

      const first = HslColorBand.reds;
      const other = HslColorBand.blues;
      expect(
        bandDialSemantics(first, HslColorMixerPanel.bandHueLabel),
        findsOneWidget,
      );
      expect(
        bandDialSemantics(first, HslColorMixerPanel.bandSaturationLabel),
        findsOneWidget,
      );
      expect(
        bandDialSemantics(first, HslColorMixerPanel.bandLuminanceLabel),
        findsOneWidget,
      );
      expect(
        bandDialSemantics(other, HslColorMixerPanel.bandSaturationLabel),
        findsNothing,
      );

      await tester.tap(
        find.byKey(
          Key('${StringConstants.hslBandSwatchKeyPrefix}${other.name}'),
        ),
      );
      await tester.pump();
      expect(
        bandDialSemantics(other, HslColorMixerPanel.bandHueLabel),
        findsOneWidget,
      );
      expect(
        bandDialSemantics(other, HslColorMixerPanel.bandSaturationLabel),
        findsOneWidget,
      );
      expect(
        bandDialSemantics(other, HslColorMixerPanel.bandLuminanceLabel),
        findsOneWidget,
      );
      expect(
        bandDialSemantics(first, HslColorMixerPanel.bandSaturationLabel),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    });
  });

  group('F1 Split tab dials match HEAD', () {
    testWidgets('ranges, readouts and double-tap resets', (tester) async {
      _setWindow(tester, _phoneWindow);
      FilmRecipe recipe = getDefaultRecipe()
          .copyWith(
            splitShadowHue: _offDefaultHue,
            splitHighlightHue: _offDefaultHue,
            splitShadowSaturation: _offDefaultFraction,
            splitHighlightSaturation: _offDefaultFraction,
            splitBalance: _offDefaultFraction,
          )
          .withBleachBypassAmount(_offDefaultFraction);
      await _pumpScrollable(
        tester,
        StatefulBuilder(
          builder: (context, setState) => SplitToningPanel(
            recipe: recipe,
            onUpdateRecipe: (updated) => setState(() => recipe = updated),
          ),
        ),
      );

      final dials = <String, TactileDialRow>{
        for (final dial in tester.widgetList<TactileDialRow>(
          find.byType(TactileDialRow),
        ))
          dial.label: dial,
      };
      expect(dials.keys, unorderedEquals(_headSplitToneDials.keys));
      for (final MapEntry(key: label, value: spec)
          in _headSplitToneDials.entries) {
        final dial = dials[label]!;
        expect(dial.min, spec.min, reason: '$label min');
        expect(dial.max, spec.max, reason: '$label max');
        expect(dial.step, spec.step, reason: '$label step');
      }
      expect(
        dials[StringConstants.splitToneHighlightHueLabel]!.formatted,
        '${_offDefaultHue.round()}${StringConstants.degreesSuffix}',
      );
      expect(
        dials[StringConstants.splitToneShadowSaturationLabel]!.formatted,
        '${(_offDefaultFraction * LayoutConstants.percentScale).round()}'
        '${StringConstants.percentSuffix}',
      );
      expect(
        dials[StringConstants.splitToneBalanceLabel]!.formatted,
        _offDefaultFraction.toStringAsFixed(
          AppConstants.dialReadoutDecimalPlaces,
        ),
      );

      for (final label in _headSplitToneDials.keys) {
        final labelText = find.text(label);
        await tester.ensureVisible(labelText);
        await tester.tap(labelText);
        await tester.pump(_settlePump);
        await tester.tap(labelText);
        await tester.pump(_settlePump);
      }
      final resets = <String, double>{
        StringConstants.splitToneShadowHueLabel: recipe.splitShadowHue,
        StringConstants.splitToneShadowSaturationLabel:
            recipe.splitShadowSaturation,
        StringConstants.splitToneHighlightHueLabel: recipe.splitHighlightHue,
        StringConstants.splitToneHighlightSaturationLabel:
            recipe.splitHighlightSaturation,
        StringConstants.splitToneBalanceLabel: recipe.splitBalance,
        FilmicFilmLabStrings.chemistryBleachBypassLabel:
            recipe.effectiveBleachBypassBeta,
      };
      for (final MapEntry(key: label, value: spec)
          in _headSplitToneDials.entries) {
        expect(resets[label], spec.reset, reason: '$label double-tap reset');
      }
      expect(recipe.typedBleachBypassMode, BleachBypassMode.none);
      expect(tester.takeException(), isNull);
    });
  });

  group('F2 Stocks header LUT title', () {
    test('strips the trailing lattice size and keeps plain titles', () {
      expect(
        displayLutTitle(_lutSummary(_sampleLutTitleWithLattice)),
        equals(_sampleLutName),
      );
      expect(displayLutTitle(_lutSummary(_bareLutTitle)), _bareLutTitle);
    });
  });

  group('F3 Stocks direct Save Recipe · Share · Import · .cube LUT actions', () {
    testWidgets(
      'exposes borderless Save Recipe, Share, Import, and .cube LUT shelves directly inside Stocks without Recipe Studio',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _benchContainer(tester);
        final state = container.read(filmicStudioControllerProvider);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await _pumpInScope(
          tester,
          container,
          SingleChildScrollView(
            child: FilmStockCatalogPanel(
              catalog: state.filmStockCatalog,
              activeStockId: state.activeStockId,
              customLutSummary: state.customLutSummary,
              onSelectStock: ctrl.selectFilmStock,
              onImportCustomCubeLut: ctrl.saveAndApplyCustomCubeLut,
            ),
          ),
        );

        expect(find.text('Film Recipe Studio'), findsNothing);
        for (final label in const <String>[
          FilmicFilmLabStrings.stocksSaveRecipeLabel,
          FilmicFilmLabStrings.stocksImportLabel,
          FilmicFilmLabStrings.stocksShareLabel,
        ]) {
          expect(find.text(label), findsOneWidget);
        }

        // Expand Save Preset shelf -> single Preset name field + Cancel + Save icon (no redundant notes box).
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        expect(find.byKey(FilmicFilmLabKeys.recipeNameInput), findsOneWidget);
        expect(
          find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton),
          findsOneWidget,
        );

        // Expand Import shelf (mutually exclusive with Save Preset) -> 1-tap File, Photo, Paste (zero duplicate TextField).
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pumpAndSettle();
        expect(find.byKey(FilmicFilmLabKeys.recipeNameInput), findsNothing);
        expect(
          find.descendant(
            of: find.byType(FilmRecipeImportShelf),
            matching: find.byType(TextField),
          ),
          findsNothing,
        );
        for (final key in const <Key>[
          FilmicFilmLabKeys.openRecipeFileButton,
          FilmicFilmLabKeys.importPhotoXmpButton,
          FilmicFilmLabKeys.pasteFilmicRecipeButton,
        ]) {
          expect(find.byKey(key), findsOneWidget);
        }
      },
    );
  });

  group('F4 selected chemistry chips use calm borderless FilmicBrassTally', () {
    testWidgets(
      'Solarization exposes Off / Subtle / Dramatic chips with borderless FilmicBrassTally',
      (tester) async {
        final activeMode = SolarizationMode.values[1];
        await _pumpScrollable(
          tester,
          SolarizationDials(
            recipe: getDefaultRecipe().withSolarizationMode(activeMode),
            onUpdateRecipe: (_) {},
          ),
        );
        for (final expectedLabel in const <String>[
          'Off',
          'Subtle',
          'Dramatic',
        ]) {
          expect(find.text(expectedLabel), findsOneWidget);
        }
        final selectedChip = find.byKey(
          FilmicFilmLabKeys.solarizationModeChip(activeMode.label),
        );
        expect(
          find.descendant(
            of: selectedChip,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );
        final decoration = _decorationInside(tester, selectedChip);
        expect(decoration.border, isNull);
        expect(decoration.color, equals(FilmicColors.brassDialAccent));
      },
    );
  });

  group('F5 White Balance mode in Color tab and peaking in Settings', () {
    testWidgets(
      'Color tab owns WB Auto/Fixed K pills and Sensor tab has no duplicate Smart AWB switch',
      (tester) async {
        FilmRecipe recipe = getDefaultRecipe();
        await _pumpScrollable(
          tester,
          StatefulBuilder(
            builder: (context, setState) => RawSensorPanel(
              recipe: recipe,
              onUpdateRecipe: (updated) => setState(() => recipe = updated),
            ),
          ),
        );
        expect(find.byKey(const Key('smart_awb_toggle')), findsNothing);
        expect(
          find.text(StringConstants.settingsPeakingColorLabel),
          findsNothing,
        );

        await _pumpScrollable(
          tester,
          StatefulBuilder(
            builder: (context, setState) => HslColorMixerPanel(
              recipe: recipe,
              onUpdateRecipe: (updated) => setState(() => recipe = updated),
            ),
          ),
        );
        expect(find.byKey(_awbAutoPillKey), findsOneWidget);
        expect(find.byKey(_awbManualPillKey), findsOneWidget);

        await tester.tap(find.byKey(_awbManualPillKey));
        await tester.pump();
        expect(recipe.smartAwb, isFalse);

        await tester.tap(find.byKey(_awbAutoPillKey));
        await tester.pump();
        expect(recipe.smartAwb, isTrue);
      },
    );

    testWidgets('Settings MONITORING drives peaking colour via controller', (
      tester,
    ) async {
      _setWindow(tester, _phoneWindow);
      final container = await _benchContainer(tester);
      await _pumpInScope(tester, container, const DiagnosticsWorkspace());

      final section = find.text(StringConstants.settingsMonitoringSection);
      await tester.ensureVisible(section);
      expect(section, findsOneWidget);
      // Sensitivity stays hidden while Peaking is Off and appears once a color swatch is selected.
      expect(
        find.text(StringConstants.settingsPeakingSensitivityLabel),
        findsNothing,
      );

      const target = FocusPeakingColor.blue;
      final pill = find.byKey(Key('settings_peaking_color_${target.name}'));
      await tester.ensureVisible(pill);
      await tester.tap(pill);
      await tester.pump();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .peakingColor,
        equals(target.toRust()),
      );
      expect(
        find.text(StringConstants.settingsPeakingSensitivityLabel),
        findsOneWidget,
      );
    });

    testWidgets(
      'Settings MONITORING Sensitivity readout uses DialReadoutFormat',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _benchContainer(tester);
        await _pumpInScope(tester, container, const DiagnosticsWorkspace());

        container.read(filmicStudioControllerProvider.notifier)
          ..setFocusPeakingColor(FocusPeakingColor.red)
          ..setFocusPeakingSensitivity(_settingsPeakingSensitivity);
        await tester.pump();

        final expected = DialReadoutFormat.percent(_settingsPeakingSensitivity);
        final dial = find.byWidgetPredicate(
          (widget) =>
              widget is TactileDialRow &&
              widget.label == StringConstants.settingsPeakingSensitivityLabel,
        );
        await tester.ensureVisible(dial);
        expect(tester.widget<TactileDialRow>(dial).formatted, expected);
        expect(
          find.descendant(of: dial, matching: find.text(expected)),
          findsOneWidget,
        );
      },
    );
  });

  group('S1/S2 Settings cleanup', () {
    testWidgets('drops duplicate sections, status row, and Color Space', (
      tester,
    ) async {
      _setWindow(tester, _phoneWindow);
      final container = await _benchContainer(tester);
      await _pumpInScope(tester, container, const DiagnosticsWorkspace());

      for (final removed in const <String>[
        'EMULSION & OPTICS',
        'STUDIO SUMMARY',
        'Sensor Mode',
        'Color Space',
        _legacyBenchIdleStatus,
      ]) {
        expect(find.text(removed), findsNothing, reason: removed);
      }
      expect(
        CameraFeedSourceMode.calibrationBench.description,
        equals(_calibrationBenchShortDescription),
      );
      expect(find.text(_calibrationBenchShortDescription), findsOneWidget);
    });
  });

  group(
    'Surface 3 Invariants: Darkroom Loupe, Emulsion Chemistry & Split Toning',
    () {
      testWidgets('1:1 circular loupe geometry, scale and flip physics', (
        tester,
      ) async {
        const loupeKey = Key('darkroom_one_to_one_loupe_overlay');
        final emptyBmp = Uint8List(0);

        expect(LayoutConstants.darkroomLoupeDiameter, equals(136.0));
        expect(LayoutConstants.darkroomLoupeMagnificationScale, equals(4.0));
        expect(LayoutConstants.darkroomLoupeRingBorderWidth, equals(1.2));
        expect(LayoutConstants.darkroomLoupeRingAlpha, equals(0.85));
        expect(LayoutConstants.darkroomLoupeFlipThresholdY, equals(0.22));
        expect(LayoutConstants.darkroomLoupeOffsetDy, equals(72.0));

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: _compact360Viewport.width,
                height: _compact360Viewport.height,
                child: DarkroomOneToOneLoupeOverlay(
                  key: loupeKey,
                  normalizedPosition: const Offset(0.5, 0.10),
                  previewBmpBytes: emptyBmp,
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byKey(loupeKey), findsOneWidget);
        expect(
          find.text(StringConstants.darkroomLoupe100PercentBadge),
          findsOneWidget,
        );
      });

      test('Split-toning dual-wheel physics defaults and step invariants', () {
        expect(LayoutConstants.splitToneShadowsHueDefault, equals(210.0));
        expect(LayoutConstants.splitToneHighlightsHueDefault, equals(42.0));
        expect(AppConstants.minSplitToneBalance, equals(-1.0));
        expect(AppConstants.maxSplitToneBalance, equals(1.0));
        expect(LayoutConstants.splitToneBalanceDialStep, equals(0.05));
      });

      test(
        'Emulsion Chemistry 3% edge fade stops and resting 0% dimming on 360dp',
        () {
          expect(
            LayoutConstants.filmRollModeEdgeFadeShaderStops,
            equals(const <double>[0.0, 0.03, 0.97, 1.0]),
          );
          final fadeBoundaryPx =
              _compact360Viewport.width *
              LayoutConstants.filmRollModeEdgeFadeShaderStops[1];
          expect(
            fadeBoundaryPx,
            closeTo(_expectedEdgeFadePx360, _edgeFadeTolerance),
          );
          expect(LayoutConstants.space16, greaterThan(fadeBoundaryPx));
        },
      );

      testWidgets(
        '360dp phone viewport zero overflow on Tone, Chemistry, Split & Color',
        (tester) async {
          _setWindow(tester, _compact360Viewport);
          final recipe = getDefaultRecipe();
          final samples = ToneCurveSamples(
            xAxis: Float32List(_toneCurveSampleCount),
            masterLuma: Float32List(_toneCurveSampleCount),
            red: Float32List(_toneCurveSampleCount),
            green: Float32List(_toneCurveSampleCount),
            blue: Float32List(_toneCurveSampleCount),
          );

          await _pumpScrollable(
            tester,
            ToneCurvesPanel(
              recipe: recipe,
              curveSamples: samples,
              onUpdateRecipe: (_) {},
            ),
          );
          expect(tester.takeException(), isNull);

          await _pumpScrollable(
            tester,
            SplitToningPanel(recipe: recipe, onUpdateRecipe: (_) {}),
          );
          expect(tester.takeException(), isNull);

          await _pumpScrollable(
            tester,
            HslColorMixerPanel(recipe: recipe, onUpdateRecipe: (_) {}),
          );
          expect(tester.takeException(), isNull);
          final autoPillSize = tester.getSize(find.byKey(_awbAutoPillKey));
          expect(
            autoPillSize.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
          expect(
            autoPillSize.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );

          await _pumpScrollable(
            tester,
            GrainAndOpticsPanel(recipe: recipe, onUpdateRecipe: (_) {}),
          );
          expect(tester.takeException(), isNull);
          final gaugePillSize = tester.getSize(
            find.byKey(const Key('film_format_gauge_stockDefault')),
          );
          expect(
            gaugePillSize.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
          expect(
            gaugePillSize.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
        },
      );
    },
  );

  group('F7 FilmLabWorkspace missing-frame plate inset', () {
    testWidgets(
      'positions No camera connected plate cleanly above FilmLabSmoothBottomOverlaySheet without overlap',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await container
              .read(filmicStudioControllerProvider.notifier)
              .connectLiveCamera();
        });
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.filmLab);
        await _pumpInScope(tester, container, const FilmLabWorkspace());

        expect(find.byKey(_noCameraPlateKey), findsOneWidget);
        expect(find.byKey(_filmLabOverlaySheetKey), findsOneWidget);
        expect(find.byKey(_liveCameraRetryKey), findsOneWidget);
        expect(find.byKey(_liveCameraBenchHintKey), findsOneWidget);

        final plateRect = tester.getRect(find.byKey(_noCameraPlateKey));
        final sheetRect = tester.getRect(find.byKey(_filmLabOverlaySheetKey));
        final retryRect = tester.getRect(find.byKey(_liveCameraRetryKey));
        final benchHintRect = tester.getRect(
          find.byKey(_liveCameraBenchHintKey),
        );

        expect(
          plateRect.bottom,
          lessThanOrEqualTo(sheetRect.top + _edgeFadeTolerance),
        );
        expect(
          retryRect.bottom,
          lessThanOrEqualTo(sheetRect.top + _edgeFadeTolerance),
        );
        expect(
          benchHintRect.bottom,
          lessThanOrEqualTo(sheetRect.top + _edgeFadeTolerance),
        );
        expect(tester.takeException(), isNull);
      },
    );
  });

  group('S71.4 Unified Borderless Studio Chrome', () {
    void expectZeroBorderOrCircleWrapper(
      WidgetTester tester,
      Finder root, {
      required String label,
    }) {
      for (final element
          in find
              .descendant(
                of: root,
                matching: find.byWidgetPredicate(
                  (w) => w is Container || w is DecoratedBox,
                ),
              )
              .evaluate()) {
        final Decoration? dec = switch (element.widget) {
          final Container c => c.decoration,
          final DecoratedBox d => d.decoration,
          _ => null,
        };
        if (dec is! BoxDecoration) {
          continue;
        }
        expect(
          dec.border,
          isNull,
          reason: '$label must not render a bordered wrapper ($dec)',
        );
        expect(
          dec.shape,
          isNot(BoxShape.circle),
          reason: '$label must not render a circular filled wrapper ($dec)',
        );
      }
    }

    testWidgets(
      'FilmicFrostedOverlaySurface defaults to borderless smoked glass (border == null)',
      (tester) async {
        const surfaceKey = Key('s71_4_default_frosted_surface');
        await _pumpScrollable(
          tester,
          const FilmicFrostedOverlaySurface(
            key: surfaceKey,
            child: SizedBox(width: 120.0, height: 48.0),
          ),
        );
        final surface = tester.widget<FilmicFrostedOverlaySurface>(
          find.byKey(surfaceKey),
        );
        expect(surface.border, isNull);
        final decoratedBox = tester.widget<DecoratedBox>(
          find.descendant(
            of: find.byKey(surfaceKey),
            matching: find.byType(DecoratedBox),
          ),
        );
        expect((decoratedBox.decoration as BoxDecoration).border, isNull);
      },
    );

    testWidgets(
      'FilmLabHeaderBar, FilmLabSectionTabs, FilmStockCatalogPanel, and FilmLabHistoryPanel use unified borderless chrome + FilmicBrassTally',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.filmStocks)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: 1.16),
          );
        await _pumpInScope(tester, container, const FilmLabWorkspace());

        // 1. FilmLabHeaderBar renders crisp 6-icon photo edit bar with zero circle/border wrappers.
        expect(find.byType(FilmLabHeaderBar), findsOneWidget);
        expect(
          find.byKey(const Key('film_lab_editing_context_label')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabHistoryButton),
          findsNothing,
        );
        for (final key in const <Key>[
          FilmicFilmLabKeys.filmLabUndoButton,
          FilmicFilmLabKeys.filmLabRedoButton,
          FilmicFilmLabKeys.filmLabToggleSplitButton,
          FilmicFilmLabKeys.filmLabPhotoRevertButton,
          FilmicFilmLabKeys.filmLabSaveNewRenderButton,
          FilmicFilmLabKeys.filmLabPhotoDoneButton,
        ]) {
          final finder = find.byKey(key);
          expect(finder, findsOneWidget, reason: '$key must be mounted');
          expectZeroBorderOrCircleWrapper(tester, finder, label: '$key');
        }

        // 2. FilmLabSectionTabs replaces chunky bottom border with centered FilmicBrassTally.
        expect(find.byType(FilmLabSectionTabs), findsOneWidget);
        final activeTabFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSection(FilmLabSection.filmStocks.code),
        );
        expectZeroBorderOrCircleWrapper(
          tester,
          activeTabFinder,
          label: 'FilmLabSectionTabs active tab',
        );
        expect(
          find.descendant(
            of: activeTabFinder,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );

        // 3. Selected _FilmStockRow has zero Border.all outline, and stock action chips are borderless with zero pill background.
        final activeStockSlug = container
            .read(filmicStudioControllerProvider)
            .activeStockPreset
            .slug;
        final selectedRowDecoration = _decorationInside(
          tester,
          find.byKey(FilmicFilmLabKeys.filmStockCard(activeStockSlug)),
        );
        expect(selectedRowDecoration.border, isNull);
        expect(
          selectedRowDecoration.color,
          equals(
            FilmicColors.silverHalidePrimary.withValues(
              alpha: LayoutConstants.borderlessChipSelectedNeutralAlpha,
            ),
          ),
        );
        for (final chipKey in const <Key>[
          FilmicFilmLabKeys.stocksQuickSavePresetButton,
          FilmicFilmLabKeys.stocksQuickImportButton,
          FilmicFilmLabKeys.stocksQuickSharePresetButton,
        ]) {
          final chipFinder = find.byKey(chipKey);
          expect(chipFinder, findsOneWidget);
          expectZeroBorderOrCircleWrapper(
            tester,
            chipFinder,
            label: '$chipKey',
          );
          expect(
            find.descendant(
              of: chipFinder,
              matching: find.byWidgetPredicate(
                (w) =>
                    w is Container &&
                    w.decoration is BoxDecoration &&
                    (w.decoration! as BoxDecoration).color != null &&
                    (w.decoration! as BoxDecoration).color !=
                        Colors.transparent,
              ),
            ),
            findsNothing,
            reason: '$chipKey must have zero pill background fill at rest',
          );
        }

        // Long-press Undo to open History panel -> History button appears with FilmicBrassTally,
        // active history row has zero border, Close action has zero circle/border.
        await tester.longPress(find.byKey(FilmicFilmLabKeys.filmLabUndoButton));
        await tester.pump(_settlePump);
        expect(find.byType(FilmLabHistoryPanel), findsOneWidget);
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabHistoryButton),
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );
        final activeHistoryIndex = container
            .read(filmicStudioControllerProvider)
            .editHistory
            .currentIndex;
        final activeHistoryDecoration = _decorationInside(
          tester,
          find.byKey(FilmicFilmLabKeys.filmLabHistoryItem(activeHistoryIndex)),
        );
        expect(activeHistoryDecoration.border, isNull);
        expectZeroBorderOrCircleWrapper(
          tester,
          find.byKey(FilmicFilmLabKeys.closeFilmLabHistoryButton),
          label: 'closeFilmLabHistoryButton',
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'DarkroomActionPill active Info button and DarkroomFilmSimQuickEditor stock chips are borderless with FilmicBrassTally',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await _pumpInScope(tester, container, const DarkroomWorkspace());

        final infoBtn = find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton);
        await tester.tap(infoBtn);
        await tester.pumpAndSettle();

        expect(find.byType(DarkroomFilmSimQuickEditor), findsOneWidget);
        expect(find.byType(DarkroomActionPill), findsWidgets);
        expectZeroBorderOrCircleWrapper(
          tester,
          infoBtn,
          label: 'darkroomToggleInfoButton',
        );
        expect(
          find.descendant(
            of: infoBtn,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );

        final activeStockId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .stockPreset
            .id;
        final activeStockChip = find.byKey(
          DarkroomFilmSimQuickEditor.stockPillKey(activeStockId),
        );
        expectZeroBorderOrCircleWrapper(
          tester,
          activeStockChip,
          label: 'DarkroomFilmSimQuickEditor active stock chip',
        );
        expect(
          find.descendant(
            of: activeStockChip,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}
