import 'dart:typed_data';

import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_rangefinder_top_plate.dart';
import 'package:filmic/src/rust/api.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const nativeStop24 = LensRoute(
    physicalCameraId: 'cam_wide',
    cropFactor: 1.0,
    equivalentFocalMm: 24.0,
    effectiveMegapixels: 48.0,
  );
  const cropStop48 = LensRoute(
    physicalCameraId: 'cam_wide',
    cropFactor: 2.0,
    equivalentFocalMm: 24.0,
    effectiveMegapixels: 12.0,
  );
  const nativeStop120 = LensRoute(
    physicalCameraId: 'cam_tele',
    cropFactor: 1.0,
    equivalentFocalMm: 120.0,
    effectiveMegapixels: 12.0,
  );

  group(
    'RangefinderTopPlateHistogramPainter.downsampleTo64Bins unit tests',
    () {
      test(
        'handles null and empty input by returning exactly 64 filled bins',
        () {
          final nullBins =
              RangefinderTopPlateHistogramPainter.downsampleTo64Bins(null);
          expect(
            nullBins.length,
            equals(LayoutConstants.rangefinderTopPlateHistogramBinCount),
          );
          expect(nullBins.every((b) => b == 1), isTrue);

          final emptyBins =
              RangefinderTopPlateHistogramPainter.downsampleTo64Bins(<int>[]);
          expect(
            emptyBins.length,
            equals(LayoutConstants.rangefinderTopPlateHistogramBinCount),
          );
          expect(emptyBins.every((b) => b == 1), isTrue);
        },
      );

      test(
        'downsamples 256 bins into exactly 64 bins preserving bucket sums',
        () {
          final source = List<int>.generate(256, (i) => i + 1);
          final downsampled =
              RangefinderTopPlateHistogramPainter.downsampleTo64Bins(source);

          expect(downsampled.length, equals(64));
          // Each bucket groups 4 adjacent bins: 0..3, 4..7, etc.
          expect(downsampled[0], equals(1 + 2 + 3 + 4));
          expect(downsampled[1], equals(5 + 6 + 7 + 8));

          final totalSourceSum = source.fold<int>(0, (a, b) => a + b);
          final totalDownsampledSum = downsampled.fold<int>(0, (a, b) => a + b);
          expect(totalDownsampledSum, equals(totalSourceSum));
        },
      );
    },
  );

  group('lensEngravingForStop unit tests', () {
    test(
      'formats dynamic device stops with hardware aperture and crop without trademarked brands',
      () {
        expect(lensEngravingForStop(null), isEmpty);
        expect(
          lensEngravingForStop(nativeStop24, apertureFNumber: 1.78),
          equals('24mm 1:1.8'),
        );
        expect(
          lensEngravingForStop(cropStop48, apertureFNumber: 1.78),
          equals('48mm 1:1.8 · 2.0× CROP'),
        );
        expect(lensEngravingForStop(nativeStop120), equals('120mm'));

        for (final stop in <LensRoute>[
          nativeStop24,
          cropStop48,
          nativeStop120,
        ]) {
          final formula = lensEngravingForStop(stop, apertureFNumber: 1.8);
          expect(formula.toLowerCase().contains('leica'), isFalse);
          expect(formula.toLowerCase().contains('fuji'), isFalse);
          expect(formula.toLowerCase().contains('summilux'), isFalse);
          expect(formula.toLowerCase().contains('summicron'), isFalse);
          expect(formula.toLowerCase().contains('elmarit'), isFalse);
          expect(formula.toLowerCase().contains('noctilux'), isFalse);
        }
      },
    );
  });

  group('LensOpticalCropDescriptor unit tests', () {
    test(
      'formats optical physical cameras and digital sensor crops correctly',
      () {
        final opticalDesc = LensOpticalCropDescriptor.fromStop(nativeStop24);
        expect(opticalDesc.isPrimaryForPhysicalCamera, isTrue);
        expect(opticalDesc.detailBadgeLabel, equals('OPT 24'));

        final cropDesc = LensOpticalCropDescriptor.fromStop(cropStop48);
        expect(cropDesc.isPrimaryForPhysicalCamera, isFalse);
        expect(cropDesc.detailBadgeLabel, equals('2.0×'));
      },
    );
  });

  group('ViewfinderRangefinderTopPlateBand widget tests', () {
    FrameScopes createSyntheticScopes({
      double meanLumaIre = 50.0,
      double drStops = 12.4,
    }) {
      return FrameScopes(
        redHistogram: Uint32List.fromList(List<int>.filled(256, 10)),
        greenHistogram: Uint32List.fromList(List<int>.filled(256, 10)),
        blueHistogram: Uint32List.fromList(List<int>.filled(256, 10)),
        lumaHistogram: Uint32List.fromList(List<int>.filled(256, 10)),
        waveformColumns: const <WaveformColumn>[],
        shadowClippingRatio: 0.0,
        highlightClippingRatio: 0.0,
        meanLumaIre: meanLumaIre,
        dynamicRangeStops: drStops,
        focusSharpnessScore: 0.85,
        estimatedTemperatureK: 5500.0,
        estimatedTint: 0.0,
        vectorscopeBins: Float32List(0),
        rgbParadeBins: Float32List(0),
      );
    }

    testWidgets(
      'renders in engraving mode by default and cycles to histogram mode on toggle tap',
      (tester) async {
        final scopes = createSyntheticScopes(meanLumaIre: 50.0, drStops: 13.2);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                height: 60.0,
                width: 400.0,
                child: ViewfinderRangefinderTopPlateBand(
                  activeStop: nativeStop24,
                  apertureFNumber: 1.8,
                  scopes: scopes,
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        // Default mode: Minimal top plate with a single HistogramVectorIcon button
        // (no redundant 24mm 1:1.8, DR 13.2 EV, or 'HIST' text clutter), while
        // lens engraving and DR are exposed to screen readers via Semantics.
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_histogram_mode'),
          ),
          findsNothing,
        );
        expect(find.text('24mm 1:1.8'), findsNothing);
        expect(find.text('DR 13.2 EV'), findsNothing);
        expect(find.text('HIST'), findsNothing);
        expect(find.byType(HistogramVectorIcon), findsOneWidget);
        expect(
          find.byTooltip(StringConstants.rangefinderTopPlateHistToggleTooltip),
          findsOneWidget,
        );
        expect(
          tester
              .widget<Semantics>(
                find.byKey(
                  const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
                ),
              )
              .properties
              .label,
          equals('24mm 1:1.8, DR 13.2 EV'),
        );

        // Tap toggle button -> switches to histogram mode
        await tester.tap(
          find.byKey(const Key('viewfinder_rangefinder_top_plate_hist_toggle')),
        );
        await tester.pump();

        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
          ),
          findsNothing,
        );
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_histogram_mode'),
          ),
          findsOneWidget,
        );
        expect(find.byType(CustomPaint), findsWidgets);

        // Verify Ansel Adams zone labels render (I to X)
        for (final label in StringConstants.anselAdamsZoneScaleLabels) {
          expect(find.text(label), findsOneWidget);
        }

        // Tap toggle button again -> returns to minimal resting mode
        await tester.tap(
          find.byKey(const Key('viewfinder_rangefinder_top_plate_hist_toggle')),
        );
        await tester.pump();

        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_histogram_mode'),
          ),
          findsNothing,
        );
      },
    );

    testWidgets('renders gracefully with null scopes', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(
            body: SizedBox(
              height: 60.0,
              width: 400.0,
              child: ViewfinderRangefinderTopPlateBand(
                activeStop: cropStop48,
                apertureFNumber: 1.8,
                scopes: null,
              ),
            ),
          ),
        ),
      );
      await tester.pump();

      expect(
        find.byKey(
          const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
        ),
        findsOneWidget,
      );
      expect(find.text('48mm 1:1.8 · 2.0× CROP'), findsNothing);
      expect(find.text('DR 11.4 EV'), findsNothing);
      expect(find.byType(HistogramVectorIcon), findsOneWidget);
      expect(
        tester
            .widget<Semantics>(
              find.byKey(
                const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
              ),
            )
            .properties
            .label,
        equals('48mm 1:1.8 · 2.0× CROP, DR 11.4 EV'),
      );

      // Switch to histogram mode with null scopes -> renders fallback bins without exception
      await tester.tap(
        find.byKey(const Key('viewfinder_rangefinder_top_plate_hist_toggle')),
      );
      await tester.pump();

      expect(
        find.byKey(
          const Key('viewfinder_rangefinder_top_plate_histogram_mode'),
        ),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    });

    test('RangefinderVulcaniteTexturePainter shouldRepaint returns false', () {
      const painter1 = RangefinderVulcaniteTexturePainter();
      const painter2 = RangefinderVulcaniteTexturePainter();
      expect(painter1.shouldRepaint(painter2), isFalse);
    });
  });
}
