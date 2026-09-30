import 'dart:typed_data';

import 'package:filmic_flutter/main.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const bridge = FilmicBridgeService();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmicBridgeService FFI & Rust Single Source of Truth', () {
    test('queryEngineInfo reports 6 WGSL kernels, 10 film stocks, and 7 3D LUTs', () {
      final info = bridge.queryEngineInfo();
      expect(info.engineVersion, isNotEmpty);
      expect(info.compiledKernelCount, equals(6));
      expect(info.filmStockCount, equals(10));
      expect(info.embeddedLutCount, equals(7));
      expect(info.activeBackend, isNotEmpty);
    });

    test('loadFilmStockCatalog returns all 10 canonical film stocks with valid recipes', () {
      final catalog = bridge.loadFilmStockCatalog();
      expect(catalog, hasLength(10));

      final ids = catalog.map((p) => p.id).toSet();
      expect(ids, containsAll(FilmStockId.values));

      final kodachrome = bridge.presetForStock(FilmStockId.kodachrome64);
      expect(kodachrome.code, equals('KR-64'));
      expect(kodachrome.isoNative, equals(64));
      expect(kodachrome.lutAssetName, equals('luts/chrome_64.cube'));

      final cinestill = bridge.presetForStock(FilmStockId.cinestill800T);
      expect(cinestill.code, equals('CS-800T'));
      expect(cinestill.recipe.halationAmount, greaterThan(0.3));
    });

    test('sanitize clamps out-of-bounds recipe fields and repairs color matrix', () {
      final base = bridge.defaultRecipe();
      final extreme = base.copyWith(
        temperature: 99999.0,
        tint: -500.0,
        iso: 999999,
        exposureCompensation: 12.0,
        colorMatrix: Float32List.fromList(<double>[1.0, 2.0]),
      );
      final sanitized = bridge.sanitize(extreme);
      expect(sanitized.temperature, equals(12000.0));
      expect(sanitized.tint, equals(-100.0));
      expect(sanitized.iso, equals(25600));
      expect(sanitized.exposureCompensation, equals(4.0));
      expect(sanitized.colorMatrix, hasLength(16));
    });

    test('evaluateToneCurves computes 64-point RGB and master luma curves', () {
      final recipe = bridge.presetForStock(FilmStockId.vivid400).recipe;
      final samples = bridge.evaluateToneCurves(recipe, numPoints: 64);

      expect(samples.xAxis, hasLength(64));
      expect(samples.masterLuma, hasLength(64));
      expect(samples.red, hasLength(64));
      expect(samples.green, hasLength(64));
      expect(samples.blue, hasLength(64));

      expect(samples.xAxis.first, closeTo(0.0, 1e-5));
      expect(samples.xAxis.last, closeTo(1.0, 1e-5));
      expect(samples.masterLuma.last, greaterThan(samples.masterLuma.first));
    });

    test('encodeDeepLink and decodeDeepLink roundtrip FilmRecipe losslessly', () {
      final original = bridge.presetForStock(FilmStockId.cinestill800T).recipe.copyWith(
            name: 'Midnight Tungsten Test',
            iso: 1600,
            exposureCompensation: 0.7,
            hslSatReds: 0.35,
            hslLumBlues: -0.25,
          );
      final deepLink = bridge.encodeDeepLink(original);
      expect(deepLink, startsWith(AppConstants.recipeDeepLinkSchemePrefix));

      final decoded = bridge.decodeDeepLink(deepLink);
      expect(decoded.name, equals('Midnight Tungsten Test'));
      expect(decoded.iso, equals(1600));
      expect(decoded.exposureCompensation, closeTo(0.7, 1e-4));
      expect(decoded.hslSatReds, closeTo(0.35, 1e-4));
      expect(decoded.hslLumBlues, closeTo(-0.25, 1e-4));
    });

    test('parseCustomCubeLut parses valid .cube 3D LUT and reports lattice dimensions', () {
      final summary = bridge.parseCustomCubeLut(AppConstants.sampleWarmCineCubeLut);
      expect(summary.title, equals('Filmic Warm Amber 2x2x2'));
      expect(summary.dimension, equals(2));
      expect(summary.latticePoints, equals(8));
    });

    test('renderSimulatedViewfinderFrame grades both 8-bit RGB and 16-bit Bayer RAW frames', () {
      final recipe = bridge.presetForStock(FilmStockId.kodachrome64).recipe;
      final frameRaw = bridge.renderSimulatedViewfinderFrame(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: 96,
        height: 64,
        recipe: recipe,
        stockId: FilmStockId.kodachrome64,
        iso: 100,
        shutterSpeedS: 1.0 / 125.0,
        focusDistanceM: 1.2,
        timeSec: 0.0,
        useBayerRawPipeline: true,
      );

      expect(frameRaw.width, equals(96));
      expect(frameRaw.height, equals(64));
      // Verify 24-bit BMP magic header 'BM' (0x42, 0x4D).
      expect(frameRaw.gradedBmpBytes[0], equals(0x42));
      expect(frameRaw.gradedBmpBytes[1], equals(0x4D));
      expect(frameRaw.ungradedBmpBytes[0], equals(0x42));
      expect(frameRaw.scopes.lumaHistogram, hasLength(256));
      expect(frameRaw.scopes.waveformColumns, hasLength(64));
      expect(frameRaw.scopes.estimatedTemperatureK, inInclusiveRange(2000.0, 12000.0));
      expect(frameRaw.scopes.focusSharpnessScore, greaterThan(0.0));
    });

    test('exportSyntheticDng, inspectDngMetadata, and developDngFileBytes roundtrip 16-bit DNG', () {
      final dngBytes = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.goldenHourPortrait,
        width: 80,
        height: 60,
        iso: 200,
        shutterSpeedS: 1.0 / 250.0,
        focusDistanceM: 1.2,
      );
      expect(dngBytes.length, greaterThan(80 * 60 * 2));

      final meta = bridge.inspectDngMetadata(dngBytes);
      expect(meta.width, equals(80));
      expect(meta.height, equals(60));
      expect(meta.cfaPattern, equals('RGGB'));
      expect(meta.wbCoeffs.take(3).every((c) => c.isFinite && c > 0.0), isTrue);

      final recipe = bridge.presetForStock(FilmStockId.golden200).recipe;
      final developed = bridge.developDngFileBytes(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: FilmStockId.golden200,
      );
      expect(developed.width, equals(80));
      expect(developed.height, equals(60));
      // Verify JPEG SOI marker (0xFF, 0xD8).
      expect(developed.jpegBytes[0], equals(0xFF));
      expect(developed.jpegBytes[1], equals(0xD8));
    });

    test('mergeAndDevelopBurst aligns and stacks 4 16-bit Bayer RAW frames', () {
      const width = 64;
      const height = 48;
      const tiffHeaderBytes = 8;
      const rawByteLen = width * height * 2;
      final frames = <Uint8List>[];
      for (var i = 0; i < 4; i++) {
        final dng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.neonNightStreet,
          width: width,
          height: height,
          iso: 800 + i * 50,
          shutterSpeedS: 1.0 / 60.0,
          focusDistanceM: 1.2,
        );
        // TiffEncoder writes the uncompressed 16-bit LE Bayer strip immediately
        // after the 8-byte TIFF header (followed by the trailing IFD directory).
        frames.add(
          Uint8List.sublistView(
            dng,
            tiffHeaderBytes,
            tiffHeaderBytes + rawByteLen,
          ),
        );
      }

      final recipe = bridge.presetForStock(FilmStockId.cinestill800T).recipe;
      final stacked = bridge.mergeAndDevelopBurst(
        frames: frames,
        width: width,
        height: height,
        recipe: recipe,
        stockId: FilmStockId.cinestill800T,
      );

      expect(stacked.width, equals(width));
      expect(stacked.height, equals(height));
      expect(stacked.jpegBytes, isNotEmpty);
      expect(stacked.dngBytes, isNotNull);
      expect(stacked.dngBytes!.length, greaterThan(rawByteLen));

      // Also verify mergeAndDevelopBurst directly on full DNG buffers.
      final dngFrame = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.neonNightStreet,
        width: width,
        height: height,
        iso: 800,
        shutterSpeedS: 1.0 / 60.0,
        focusDistanceM: 1.2,
      );
      final stackedDng = bridge.mergeAndDevelopBurst(
        frames: <Uint8List>[dngFrame, dngFrame],
        width: width,
        height: height,
        recipe: recipe,
        stockId: FilmStockId.cinestill800T,
      );
      expect(stackedDng.width, equals(width));
      expect(stackedDng.height, equals(height));
      expect(stackedDng.jpegBytes, isNotEmpty);
    });

    test('syncActiveRecipe, toJson, fromJson, computeAwb, computeScopes, developRgbFrame, developEncodedPhoto, and developBayerRaw all work end-to-end', () {
      const width = 32;
      const height = 24;
      final base = bridge.presetForStock(FilmStockId.vivid400).recipe;
      final synced = bridge.syncActiveRecipe(base);
      expect(synced.name, equals(base.name));

      final jsonStr = bridge.toJson(synced);
      final fromJsonRecipe = bridge.fromJson(jsonStr);
      expect(fromJsonRecipe.name, equals(synced.name));

      final rgbBytes = Uint8List.fromList(
        List<int>.generate(width * height * 3, (i) => (i * 17) & 0xFF),
      );

      for (final algo in AwbAlgorithm.values) {
        final awb = bridge.computeAwb(
          rgbBytes: rgbBytes,
          width: width,
          algorithm: algo,
        );
        expect(awb.estimatedTemperatureK, inInclusiveRange(2000.0, 12000.0));
        expect(algo.code, isNotEmpty);
        expect(algo.label, isNotEmpty);

        final scopes = bridge.computeScopes(
          rgbBytes: rgbBytes,
          width: width,
          height: height,
          awbAlgorithm: algo,
        );
        expect(scopes.lumaHistogram, hasLength(256));
        expect(scopes.waveformColumns, hasLength(width));
      }

      final developedRgb = bridge.developRgbFrame(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        recipe: synced,
        stockId: FilmStockId.vivid400,
      );
      expect(developedRgb.width, equals(width));
      expect(developedRgb.height, equals(height));
      expect(developedRgb.jpegBytes[0], equals(0xFF));
      expect(developedRgb.jpegBytes[1], equals(0xD8));

      final developedEncoded = bridge.developEncodedPhoto(
        encodedBytes: developedRgb.ungradedBmpBytes,
        recipe: synced,
        stockId: FilmStockId.vivid400,
      );
      expect(developedEncoded.width, equals(width));
      expect(developedEncoded.height, equals(height));
      expect(developedEncoded.jpegBytes, isNotEmpty);

      final raw8Bytes = Uint8List.fromList(
        List<int>.generate(width * height, (i) => (i * 29) & 0xFF),
      );
      final developedBayer = bridge.developBayerRaw(
        rawBytes: raw8Bytes,
        width: width,
        height: height,
        recipe: synced,
        stockId: FilmStockId.vivid400,
        includeDng: true,
      );
      expect(developedBayer.width, equals(width));
      expect(developedBayer.height, equals(height));
      expect(developedBayer.dngBytes, isNotNull);
    });

    test('FilmRecipeCopyAndTypedAccessX and camera_enums extensions cover all variants', () {
      var recipe = bridge.defaultRecipe();
      for (final band in HslColorBand.values) {
        expect(band.code, isNotEmpty);
        expect(band.label, isNotEmpty);
        recipe = recipe.withBandSaturation(band, 0.25);
        recipe = recipe.withBandLuminance(band, -0.15);
        expect(recipe.saturationForBand(band), closeTo(0.25, 1e-5));
        expect(recipe.luminanceForBand(band), closeTo(-0.15, 1e-5));
      }

      for (final tm in TonemapCurveMode.values) {
        final r = recipe.copyWith(tonemapMode: tm.id);
        expect(r.typedTonemapMode, equals(tm));
      }
      for (final log in SensorLogMode.values) {
        final r = recipe.copyWith(logMode: log.id);
        expect(r.typedLogMode, equals(log));
      }
      for (final cs in OutputColorSpace.values) {
        final r = recipe.copyWith(colorSpace: cs.rustKey);
        expect(r.typedColorSpace, equals(cs));
      }
      for (final pk in FocusPeakingColor.values) {
        final r = recipe.copyWith(peakingColor: pk.id);
        expect(r.typedPeakingColor, equals(pk));
      }
      for (final scene in SyntheticScenePreset.values) {
        expect(scene.code, isNotEmpty);
        expect(scene.title, isNotEmpty);
      }
      for (final cat in FilmStockCategory.values) {
        expect(cat.label, isNotEmpty);
      }
    });
  });
}

