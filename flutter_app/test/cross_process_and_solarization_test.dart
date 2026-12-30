import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/features/film_lab/film_recipe_shelves.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel();
  });

  group('Cross-Processing & Solarization Optical Enums', () {
    test('CrossProcessMode enum codes and conversions', () {
      expect(CrossProcessMode.values.length, equals(6));
      expect(CrossProcessMode.none.code, equals(0));
      expect(CrossProcessMode.e6InC41.code, equals(1));
      expect(CrossProcessMode.c41InE6.code, equals(2));
      expect(CrossProcessMode.colorChrome.code, equals(3));
      expect(CrossProcessMode.colorChromeBlue.code, equals(4));
      expect(CrossProcessMode.lumaSkinPro.code, equals(5));

      expect(CrossProcessMode.fromCode(0), equals(CrossProcessMode.none));
      expect(CrossProcessMode.fromCode(1), equals(CrossProcessMode.e6InC41));
      expect(CrossProcessMode.fromCode(2), equals(CrossProcessMode.c41InE6));
      expect(
        CrossProcessMode.fromCode(3),
        equals(CrossProcessMode.colorChrome),
      );
      expect(
        CrossProcessMode.fromCode(4),
        equals(CrossProcessMode.colorChromeBlue),
      );
      expect(
        CrossProcessMode.fromCode(5),
        equals(CrossProcessMode.lumaSkinPro),
      );
      expect(CrossProcessMode.fromCode(99), equals(CrossProcessMode.none));

      expect(CrossProcessMode.none.label, equals('Standard Processing'));
      expect(
        CrossProcessMode.e6InC41.label,
        equals('E-6 in C-41 (Slide in Color Neg)'),
      );
      expect(
        CrossProcessMode.c41InE6.label,
        equals('C-41 in E-6 (Color Neg in Slide)'),
      );
      expect(
        CrossProcessMode.colorChrome.label,
        equals('Color Chrome (Sub-Surface Dye)'),
      );
      expect(
        CrossProcessMode.colorChromeBlue.label,
        equals('Color Chrome FX Blue (Sky Depth)'),
      );
      expect(
        CrossProcessMode.lumaSkinPro.label,
        equals('Portrait Luma & Skin Uniformity'),
      );
    });

    test('SolarizationMode enum codes and conversions', () {
      expect(SolarizationMode.values.length, equals(3));
      expect(SolarizationMode.none.code, equals(0));
      expect(SolarizationMode.subtle.code, equals(1));
      expect(SolarizationMode.dramatic.code, equals(2));

      expect(SolarizationMode.fromCode(0), equals(SolarizationMode.none));
      expect(SolarizationMode.fromCode(1), equals(SolarizationMode.subtle));
      expect(SolarizationMode.fromCode(2), equals(SolarizationMode.dramatic));
      expect(SolarizationMode.fromCode(42), equals(SolarizationMode.none));
    });
  });

  group('FilmRecipe Extensions for Chemistry & Solarization', () {
    test('Recipe copyWith and mutator extensions', () {
      const bridge = FilmicBridgeService();
      final defaultRecipe = bridge.defaultRecipe();

      expect(
        defaultRecipe.typedCrossProcessMode,
        equals(CrossProcessMode.none),
      );
      expect(
        defaultRecipe.typedSolarizationMode,
        equals(SolarizationMode.none),
      );
      expect(defaultRecipe.solarizationIntensity, closeTo(0.0, 1e-4));
      expect(defaultRecipe.solarizationThreshold, closeTo(0.5, 1e-4));

      final crossProcessed = defaultRecipe.withCrossProcessMode(
        CrossProcessMode.e6InC41,
      );
      expect(
        crossProcessed.crossProcessMode,
        equals(CrossProcessMode.e6InC41.toRust()),
      );
      expect(
        crossProcessed.typedCrossProcessMode,
        equals(CrossProcessMode.e6InC41),
      );

      final solarized = crossProcessed
          .withSolarizationMode(SolarizationMode.dramatic)
          .withSolarizationIntensity(0.85)
          .withSolarizationThreshold(0.40);

      expect(
        solarized.solarizationMode,
        equals(SolarizationMode.dramatic.toRust()),
      );
      expect(
        solarized.typedSolarizationMode,
        equals(SolarizationMode.dramatic),
      );
      expect(solarized.solarizationIntensity, closeTo(0.85, 1e-4));
      expect(solarized.solarizationThreshold, closeTo(0.40, 1e-4));
    });
  });

  group('Pure-Dart Rangefinder Patch Computation', () {
    test(
      'computeRangefinderPatch detects edge sharpness and returns state',
      () {
        const bridge = FilmicBridgeService();
        const width = 32;
        const height = 32;
        final rgbBytes = Uint8List(width * height * 3);

        // Fill with a horizontal step gradient in the center
        for (var y = 0; y < height; y++) {
          for (var x = 0; x < width; x++) {
            final idx = (y * width + x) * 3;
            final val = x < 16 ? 50 : 200;
            rgbBytes[idx] = val;
            rgbBytes[idx + 1] = val;
            rgbBytes[idx + 2] = val;
          }
        }

        final patchState = bridge.computeRangefinderPatch(
          rgbBytes: rgbBytes,
          width: width,
          height: height,
          prevPeakSharpness: 0.1,
          prevSharpness: 0.05,
          dialDeltaM: 0.02,
        );

        expect(patchState.currentSharpness, greaterThan(0.0));
        expect(patchState.peakSharpness, greaterThan(0.0));
        expect(patchState.offsetNorm.abs(), lessThanOrEqualTo(1.0));
      },
    );
  });

  group('Active Aspect Frame Resolution (S3.6)', () {
    testWidgets('maps FramingAspectRatio to AspectFrame', (tester) async {
      await tester.binding.setSurfaceSize(const Size(430, 932));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final locations = createTestStorageLocations();
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[storageOverride(locations)],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final element = tester.element(find.byType(FilmicCameraApp));
      final container = ProviderScope.containerOf(element);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      // Default is openGate -> native
      expect(
        container.read(filmicStudioControllerProvider).activeAspectFrame,
        equals(AspectFrame.native),
      );

      // Set to ratio16x9
      controller.setFramingAspectRatio(FramingAspectRatio.ratio16x9);
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).activeAspectFrame,
        equals(AspectFrame.ratio16X9),
      );

      // Set to ratio1x1
      controller.setFramingAspectRatio(FramingAspectRatio.ratio1x1);
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).activeAspectFrame,
        equals(AspectFrame.ratio1X1),
      );

      // Set to ratio2_39x1 (CinemaScope): the capture crops exactly 2.39:1.
      controller.setFramingAspectRatio(FramingAspectRatio.ratio2_39x1);
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).activeAspectFrame,
        equals(AspectFrame.ratio239X1),
      );

      // Set to ratio4x5: the capture crops exactly 4:5.
      controller.setFramingAspectRatio(FramingAspectRatio.ratio4x5);
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).activeAspectFrame,
        equals(AspectFrame.ratio4X5),
      );

      // Every viewfinder mask maps to a distinct finishing frame (no approximations).
      final frames = <AspectFrame>{
        for (final mask in FramingAspectRatio.values)
          FilmicStudioState.aspectFrameForMask(mask),
      };
      expect(frames.length, equals(FramingAspectRatio.values.length));
    });
  });

  group('ToneCurvesPanel UI & Cross-Processing Controls', () {
    testWidgets('renders Cross-Process chips and Solarization dials in Film Lab', (
      tester,
    ) async {
      await tester.binding.setSurfaceSize(const Size(430, 932));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final locations = createTestStorageLocations();
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[storageOverride(locations)],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final element = tester.element(find.byType(FilmicCameraApp));
      final container = ProviderScope.containerOf(element);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      // Switch to Film Lab workspace
      controller.selectWorkspace(WorkspaceTab.filmLab);
      await tester.pumpAndSettle();

      // Switch to Chemistry & Toning sub-tab (FilmLabSection.splitToning)
      controller.selectFilmLabSection(FilmLabSection.splitToning);
      await tester.pumpAndSettle();

      // Verify Cross-Process chips exist
      final e6Pill = find.byKey(
        Key('cross_process_chip_${CrossProcessMode.e6InC41.label}'),
      );
      final c41Pill = find.byKey(
        Key('cross_process_chip_${CrossProcessMode.c41InE6.label}'),
      );
      expect(e6Pill, findsOneWidget);
      expect(c41Pill, findsOneWidget);

      // Tap E-6 in C-41 chip
      await tester.ensureVisible(e6Pill);
      await tester.tap(e6Pill);
      await tester.pump();

      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedCrossProcessMode,
        equals(CrossProcessMode.e6InC41),
      );

      // Verify Solarization mode chips (inside local Special Effects disclosure)
      final specialFx = find.byKey(
        S92UiPolishKeys.chemistrySpecialEffectsDisclosure,
      );
      await tester.ensureVisible(specialFx);
      await tester.tap(specialFx);
      await tester.pumpAndSettle();
      final subtleSolar = find.byKey(
        Key('solarization_mode_chip_${SolarizationMode.subtle.label}'),
      );
      expect(subtleSolar, findsOneWidget);
      await tester.ensureVisible(subtleSolar);
      await tester.tap(subtleSolar);
      await tester.pump();

      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedSolarizationMode,
        equals(SolarizationMode.subtle),
      );

      // Switch to Optics sub-tab for Clarity, and Sensor sub-tab for Chroma/Luma NR dials
      controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('optic_dial_clarity')), findsOneWidget);

      controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('optic_dial_chroma_nr')), findsOneWidget);
      expect(find.byKey(const Key('optic_dial_luma_nr')), findsOneWidget);

      controller.setClarity(-0.55);
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.clarity,
        closeTo(-0.55, 1e-4),
      );
      controller.setClarity(0.65);
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.clarity,
        closeTo(0.65, 1e-4),
      );
      controller.setDenoiseChroma(0.75);
      controller.setDenoiseLuma(0.40);
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .denoiseChroma,
        closeTo(0.75, 1e-4),
      );
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.denoiseLuma,
        closeTo(0.40, 1e-4),
      );
    });
  });

  group('FilmRecipeImportShelf & Photo XMP Import', () {
    testWidgets('renders Stocks Import shelf and Photo XMP button', (
      tester,
    ) async {
      await tester.binding.setSurfaceSize(const Size(430, 932));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final locations = createTestStorageLocations();
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[storageOverride(locations)],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final element = tester.element(find.byType(FilmicCameraApp));
      final container = ProviderScope.containerOf(element);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      controller.selectWorkspace(WorkspaceTab.filmLab);
      await tester.pumpAndSettle();

      final toggleImport = find.byKey(
        FilmicFilmLabKeys.stocksQuickImportButton,
      );
      expect(toggleImport, findsOneWidget);
      await tester.tap(toggleImport);
      await tester.pumpAndSettle();

      expect(find.byType(FilmRecipeImportShelf), findsOneWidget);
      expect(
        find.byKey(FilmicFilmLabKeys.importPhotoXmpButton),
        findsOneWidget,
      );
    });
  });
}
