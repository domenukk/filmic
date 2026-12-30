import 'dart:convert';

import 'package:filmic/main.dart';
import 'package:filmic/src/rust/recipe/modes.dart' as rust_modes;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _chrome64ExpectedName = 'Chrome 64';
const String _chrome64ExpectedSlug = 'chrome-64';
const String _tungsten800TExpectedName = 'Tungsten 800T';
const String _tungsten800TExpectedSlug = 'tungsten-800t';
const String _legacyChromeEnumName = 'kodachrome64';
const String _legacyTungstenEnumName = 'cinestill800T';
const String _legacyTungstenDisplayAlias = 'CineStill 800T';
const String _customUnregisteredStockName = 'Custom Lab Emulsion 999';
const String _customRecipeTitle = 'S66 Custom Look';
const String _emptyStockRecipeTitle = 'S66 Blank Stock';
const int _peakingBlueWireCode = 2;
const int _peakingYellowWireCode = 3;

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S66 brand-free FilmStockId & legacy import compatibility', () {
    test(
      'chrome64 and tungsten800T presets and legacy persisted name parsing',
      () {
        const bridge = FilmicBridgeService();
        final chromePreset = bridge.presetForStock(FilmStockId.chrome64);
        expect(chromePreset.id, equals(FilmStockId.chrome64));
        expect(chromePreset.name, equals(_chrome64ExpectedName));
        expect(chromePreset.slug, equals(_chrome64ExpectedSlug));
        expect(chromePreset.recipe.filmStock, equals(FilmStockId.chrome64));

        final tungstenPreset = bridge.presetForStock(FilmStockId.tungsten800T);
        expect(tungstenPreset.id, equals(FilmStockId.tungsten800T));
        expect(tungstenPreset.name, equals(_tungsten800TExpectedName));
        expect(tungstenPreset.slug, equals(_tungsten800TExpectedSlug));
        expect(
          tungstenPreset.recipe.filmStock,
          equals(FilmStockId.tungsten800T),
        );

        for (final stock in FilmStockId.values) {
          expect(tryParseFilmStockId(stock.name), equals(stock));
          expect(parseFilmStockId(stock.name), equals(stock));
        }
        expect(
          tryParseFilmStockId(_legacyChromeEnumName),
          equals(FilmStockId.chrome64),
        );
        expect(
          tryParseFilmStockId(_legacyTungstenEnumName),
          equals(FilmStockId.tungsten800T),
        );
        expect(tryParseFilmStockId('nonexistent_stock'), isNull);
      },
    );

    test(
      'legacy .filmic JSON stock aliases import into chrome64 and tungsten800T',
      () {
        const bridge = FilmicBridgeService();
        final baseMap =
            jsonDecode(bridge.toJson(bridge.defaultRecipe()))
                as Map<String, Object?>;

        final legacyChromeJson = jsonEncode(<String, Object?>{
          ...baseMap,
          'film_stock': _legacyChromeEnumName,
        });
        final decodedChrome = bridge.fromJson(legacyChromeJson);
        expect(decodedChrome.filmStock, equals(FilmStockId.chrome64));

        final legacyTungstenJson = jsonEncode(<String, Object?>{
          ...baseMap,
          'film_stock': _tungsten800TExpectedName,
        });
        final decodedTungsten = bridge.fromJson(legacyTungstenJson);
        expect(decodedTungsten.filmStock, equals(FilmStockId.tungsten800T));

        final legacyAliasTungstenJson = jsonEncode(<String, Object?>{
          ...baseMap,
          'film_stock': _legacyTungstenDisplayAlias,
        });
        final decodedAliasTungsten = bridge.fromJson(legacyAliasTungstenJson);
        expect(
          decodedAliasTungsten.filmStock,
          equals(FilmStockId.tungsten800T),
        );
      },
    );

    test(
      'importing .filmic JSON with empty or custom film_stock produces null and preserves previousState.activeStockId',
      () async {
        const bridge = FilmicBridgeService();
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Move off FilmStockId.standard and FilmStockId.chrome64 so any coercion
        // to a default stock would be caught immediately.
        controller.selectFilmStock(FilmStockId.vivid400);
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(FilmStockId.vivid400),
        );

        final baseMap =
            jsonDecode(bridge.toJson(bridge.defaultRecipe()))
                as Map<String, Object?>;

        final blankStockJson = jsonEncode(<String, Object?>{
          ...baseMap,
          'name': _emptyStockRecipeTitle,
          'film_stock': '',
        });
        expect(bridge.fromJson(blankStockJson).filmStock, isNull);
        expect(controller.importRecipeDeepLinkOrJson(blankStockJson), isTrue);
        final afterBlank = container.read(filmicStudioControllerProvider);
        expect(afterBlank.activeRecipe.name, equals(_emptyStockRecipeTitle));
        expect(afterBlank.activeRecipe.filmStock, isNull);
        expect(afterBlank.activeStockId, equals(FilmStockId.vivid400));

        final customStockJson = jsonEncode(<String, Object?>{
          ...baseMap,
          'name': _customRecipeTitle,
          'film_stock': _customUnregisteredStockName,
        });
        expect(bridge.fromJson(customStockJson).filmStock, isNull);
        expect(controller.importRecipeDeepLinkOrJson(customStockJson), isTrue);
        final afterCustom = container.read(filmicStudioControllerProvider);
        expect(afterCustom.activeRecipe.name, equals(_customRecipeTitle));
        expect(afterCustom.activeRecipe.filmStock, isNull);
        expect(afterCustom.activeStockId, equals(FilmStockId.vivid400));

        final cleared = afterCustom.activeRecipe
            .copyWith(filmStock: FilmStockId.tungsten800T)
            .copyWith(clearFilmStock: true);
        expect(cleared.filmStock, isNull);
      },
    );
  });

  group('S66 strong FilmRecipe mode enums & FocusPeakingColor alignment', () {
    test('FocusPeakingColor blue=2 and yellow=3 match Rust and WGSL codes', () {
      const bridge = FilmicBridgeService();
      expect(FocusPeakingColor.red.id, equals(0));
      expect(FocusPeakingColor.green.id, equals(1));
      expect(FocusPeakingColor.blue.id, equals(_peakingBlueWireCode));
      expect(FocusPeakingColor.yellow.id, equals(_peakingYellowWireCode));

      expect(
        FocusPeakingColor.blue.toRust(),
        equals(rust_modes.FocusPeakingColor.blue),
      );
      expect(
        FocusPeakingColor.yellow.toRust(),
        equals(rust_modes.FocusPeakingColor.yellow),
      );
      expect(
        FocusPeakingColor.fromRust(rust_modes.FocusPeakingColor.blue),
        equals(FocusPeakingColor.blue),
      );
      expect(
        FocusPeakingColor.fromRust(rust_modes.FocusPeakingColor.yellow),
        equals(FocusPeakingColor.yellow),
      );

      final baseMap =
          jsonDecode(bridge.toJson(bridge.defaultRecipe()))
              as Map<String, Object?>;
      final blueDecoded = bridge.fromJson(
        jsonEncode(<String, Object?>{
          ...baseMap,
          'peaking_color': _peakingBlueWireCode,
        }),
      );
      expect(
        blueDecoded.peakingColor,
        equals(rust_modes.FocusPeakingColor.blue),
      );
      expect(blueDecoded.typedPeakingColor, equals(FocusPeakingColor.blue));

      final yellowDecoded = bridge.fromJson(
        jsonEncode(<String, Object?>{
          ...baseMap,
          'peaking_color': _peakingYellowWireCode,
        }),
      );
      expect(
        yellowDecoded.peakingColor,
        equals(rust_modes.FocusPeakingColor.yellow),
      );
      expect(yellowDecoded.typedPeakingColor, equals(FocusPeakingColor.yellow));
    });

    test(
      'all 17 strong FilmRecipe enum fields round-trip across copyWith, Rust sync, JSON, and deep-link',
      () {
        const bridge = FilmicBridgeService();
        final customized = bridge.defaultRecipe().copyWith(
          filmStock: FilmStockId.tungsten800T,
          peakingColor: FocusPeakingColor.blue.toRust(),
          logMode: SensorLogMode.acesCct.toRust(),
          tonemapMode: TonemapCurveMode.sigmoid.toRust(),
          isRaw: rust_modes.RecipeInputDomain.rgb,
          colorSpace: OutputColorSpace.displayP3.toRust(),
          flareStreakTint: FlareAnamorphicTint.magentaSciFi.toRust(),
          apertureBlades: ApertureBladeCount.blades7.toRust(),
          desqueezeRatio: AnamorphicDesqueezeFactor.desqueeze1_60x.toRust(),
          framingMask: FramingAspectRatio.ratio2_39x1.toRust(),
          framingMaskMode: FramingMaskOpacity.matte75.toRust(),
          darkroomToner: ChemicalTonerType.cyanotype.toRust(),
          crossProcessMode: CrossProcessMode.colorChromeBlue.toRust(),
          solarizationMode: SolarizationMode.dramatic.toRust(),
          bleachBypassMode: BleachBypassMode.moderate50.toRust(),
          infraredMode: InfraredMode.superColor590.toRust(),
          filmFormatGauge: FilmFormatGaugeOption.medium6x7.toRust(),
        );

        final synced = bridge.syncActiveRecipe(customized);
        final jsonRoundTrip = bridge.fromJson(bridge.toJson(synced));
        final linkRoundTrip = bridge.decodeDeepLink(
          bridge.encodeDeepLink(synced),
        );

        for (final candidate in <FilmRecipe>[
          customized,
          synced,
          jsonRoundTrip,
          linkRoundTrip,
        ]) {
          expect(candidate.filmStock, equals(FilmStockId.tungsten800T));
          expect(candidate.typedPeakingColor, equals(FocusPeakingColor.blue));
          expect(candidate.typedLogMode, equals(SensorLogMode.acesCct));
          expect(candidate.typedTonemapMode, equals(TonemapCurveMode.sigmoid));
          expect(candidate.isRaw, equals(rust_modes.RecipeInputDomain.rgb));
          expect(candidate.typedColorSpace, equals(OutputColorSpace.displayP3));
          expect(
            candidate.typedFlareStreakTint,
            equals(FlareAnamorphicTint.magentaSciFi),
          );
          expect(
            candidate.typedApertureBlades,
            equals(ApertureBladeCount.blades7),
          );
          expect(
            candidate.typedDesqueezeRatio,
            equals(AnamorphicDesqueezeFactor.desqueeze1_60x),
          );
          expect(
            candidate.typedFramingMask,
            equals(FramingAspectRatio.ratio2_39x1),
          );
          expect(
            candidate.typedFramingMaskMode,
            equals(FramingMaskOpacity.matte75),
          );
          expect(
            candidate.typedDarkroomToner,
            equals(ChemicalTonerType.cyanotype),
          );
          expect(
            candidate.typedCrossProcessMode,
            equals(CrossProcessMode.colorChromeBlue),
          );
          expect(
            candidate.typedSolarizationMode,
            equals(SolarizationMode.dramatic),
          );
          expect(
            candidate.typedBleachBypassMode,
            equals(BleachBypassMode.moderate50),
          );
          expect(
            candidate.typedInfraredMode,
            equals(InfraredMode.superColor590),
          );
          expect(
            candidate.typedFilmFormatGauge,
            equals(FilmFormatGaugeOption.medium6x7),
          );
        }
      },
    );
  });
}
