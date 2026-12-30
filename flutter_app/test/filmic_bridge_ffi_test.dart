import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:flutter_test/flutter_test.dart';

const int _tiffHeaderBytes = 8;
const int _tiffLeByteOrderI = 0x49;
const int _tiffMagic42 = 0x2A;
const int _ifd0FirstOffsetPos = 4;
const int _ifdEntryCountBytes = 2;
const int _ifdEntryByteSize = 12;
const int _ifdTypeOffset = 2;
const int _ifdCountOffset = 4;
const int _ifdValueOffset = 8;
const int _tiffTypeShort = 3;
const int _tiffTypeLong = 4;
const int _tagBitsPerSample = 0x0102;
const int _tagCompression = 0x0103;
const int _tagStripOffsets = 0x0111;
const int _tagStripByteCounts = 0x0117;
const int _dngBitsPerSample16 = 16;
const int _dngCompressionDeflate = 8;
const int _bytesPerU16Sample = 2;
const int _byteFlipMask = 0xFF;
const int _burstFrameCount = 4;
const int _bayerMidtoneU16 = 16384;
const int _bayerGradientStepU16 = 64;
const int _bayerShotDeltaStepU16 = 32;
const int _u16MaxSample = 65535;

({
  int bitsPerSample,
  int compression,
  int firstStripOffset,
  int firstStripByteCount,
})
_inspectTiffIfd0(Uint8List dngBytes) {
  expect(
    dngBytes.sublist(0, _ifd0FirstOffsetPos),
    equals(<int>[_tiffLeByteOrderI, _tiffLeByteOrderI, _tiffMagic42, 0]),
  );
  final bd = ByteData.sublistView(dngBytes);
  final ifd0Offset = bd.getUint32(_ifd0FirstOffsetPos, Endian.little);
  final entryCount = bd.getUint16(ifd0Offset, Endian.little);
  var bitsPerSample = 0;
  var compression = 0;
  var firstStripOffset = 0;
  var firstStripByteCount = 0;
  for (var i = 0; i < entryCount; i++) {
    final entryOffset =
        ifd0Offset + _ifdEntryCountBytes + i * _ifdEntryByteSize;
    final tag = bd.getUint16(entryOffset, Endian.little);
    final fieldType = bd.getUint16(entryOffset + _ifdTypeOffset, Endian.little);
    final count = bd.getUint32(entryOffset + _ifdCountOffset, Endian.little);
    int readFirstScalar() {
      if (fieldType == _tiffTypeShort) {
        return count == 1
            ? bd.getUint16(entryOffset + _ifdValueOffset, Endian.little)
            : bd.getUint16(
                bd.getUint32(entryOffset + _ifdValueOffset, Endian.little),
                Endian.little,
              );
      }
      if (fieldType == _tiffTypeLong) {
        return count == 1
            ? bd.getUint32(entryOffset + _ifdValueOffset, Endian.little)
            : bd.getUint32(
                bd.getUint32(entryOffset + _ifdValueOffset, Endian.little),
                Endian.little,
              );
      }
      return 0;
    }

    switch (tag) {
      case _tagBitsPerSample:
        bitsPerSample = readFirstScalar();
      case _tagCompression:
        compression = readFirstScalar();
      case _tagStripOffsets:
        firstStripOffset = readFirstScalar();
      case _tagStripByteCounts:
        firstStripByteCount = readFirstScalar();
    }
  }
  return (
    bitsPerSample: bitsPerSample,
    compression: compression,
    firstStripOffset: firstStripOffset,
    firstStripByteCount: firstStripByteCount,
  );
}

const int _expectedCompiledKernelCount = 6;
const int _expectedFilmStockCount = 12;
const int _expectedEmbeddedLutCount = 4;
const double _maxPreviewJpegQuantizationRmse = 12.5;
const double _maxPreviewChannelMeanDelta = 1.5;
const List<int> _riffMagic = <int>[0x52, 0x49, 0x46, 0x46];
const List<int> _webpMagic = <int>[0x57, 0x45, 0x42, 0x50];

Future<({int width, int height, Uint8List rgba})> _decodeImageRgba(
  Uint8List encodedBytes,
) async {
  final codec = await ui.instantiateImageCodec(encodedBytes);
  final frame = await codec.getNextFrame();
  final image = frame.image;
  final byteData = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
  final result = (
    width: image.width,
    height: image.height,
    rgba: byteData!.buffer.asUint8List(),
  );
  image.dispose();
  codec.dispose();
  return result;
}

Future<double> _computeDecodedRgbRmse(
  Uint8List previewJpegBytes,
  Uint8List referenceBmpBytes,
) async {
  expect(previewJpegBytes[0], equals(0xFF));
  expect(previewJpegBytes[1], equals(0xD8));
  expect(referenceBmpBytes[0], equals(0x42));
  expect(referenceBmpBytes[1], equals(0x4D));
  expect(previewJpegBytes.length, lessThan(referenceBmpBytes.length));

  final decodedPreview = await _decodeImageRgba(previewJpegBytes);
  final decodedRef = await _decodeImageRgba(referenceBmpBytes);
  expect(decodedPreview.width, equals(decodedRef.width));
  expect(decodedPreview.height, equals(decodedRef.height));

  var sumSq = 0.0;
  var samples = 0;
  final sumDiff = <double>[0.0, 0.0, 0.0];
  final pixelCount = decodedRef.rgba.length ~/ 4;
  for (var i = 0; i < decodedRef.rgba.length; i += 4) {
    for (var c = 0; c < 3; c++) {
      final diff = (decodedPreview.rgba[i + c] - decodedRef.rgba[i + c])
          .toDouble();
      sumSq += diff * diff;
      sumDiff[c] += diff;
      samples += 1;
    }
  }
  for (var c = 0; c < 3; c++) {
    expect(
      (sumDiff[c] / pixelCount).abs(),
      lessThan(_maxPreviewChannelMeanDelta),
    );
  }
  return math.sqrt(sumSq / samples);
}

void main() {
  const bridge = FilmicBridgeService();

  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    bridge.parseCustomCubeLut('');
  });

  group('FilmicBridgeService FFI & Rust Single Source of Truth', () {
    test(
      'queryEngineInfo reports 6 WGSL kernels, 12 film stocks, and 4 3D LUTs',
      () {
        final info = bridge.queryEngineInfo();
        expect(info.engineVersion, isNotEmpty);
        expect(info.compiledKernelCount, equals(_expectedCompiledKernelCount));
        expect(info.filmStockCount, equals(_expectedFilmStockCount));
        expect(info.embeddedLutCount, equals(_expectedEmbeddedLutCount));
        expect(info.activeBackend, isNotEmpty);
      },
    );

    test(
      'loadFilmStockCatalog returns all 12 canonical film stocks with valid recipes',
      () {
        final catalog = bridge.loadFilmStockCatalog();
        expect(catalog, hasLength(_expectedFilmStockCount));

        final ids = catalog.map((p) => p.id).toSet();
        expect(ids, containsAll(FilmStockId.values));

        final kodachrome = bridge.presetForStock(FilmStockId.chrome64);
        expect(kodachrome.code, equals('CH-64'));
        expect(kodachrome.isoNative, equals(64));
        expect(kodachrome.lutAssetName, equals('luts/chrome_64.cube'));

        final cinestill = bridge.presetForStock(FilmStockId.tungsten800T);
        expect(cinestill.code, equals('TG-800T'));
        expect(cinestill.recipe.halationAmount, greaterThan(0.1));

        final streetNeg = bridge.presetForStock(FilmStockId.streetNeg);
        expect(streetNeg.code, equals('SN-160'));
        expect(streetNeg.name, equals('Street Neg'));
        expect(streetNeg.isoNative, equals(160));
        expect(streetNeg.lutAssetName, isNull);
      },
    );

    test(
      'sanitize clamps out-of-bounds recipe fields and repairs color matrix',
      () {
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
      },
    );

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

    test(
      'encodeDeepLink and decodeDeepLink roundtrip FilmRecipe losslessly',
      () {
        final original = bridge
            .presetForStock(FilmStockId.tungsten800T)
            .recipe
            .copyWith(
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
      },
    );

    test(
      'parseCustomCubeLut parses valid .cube 3D LUT and reports lattice dimensions',
      () {
        final preset = bridge.presetForStock(FilmStockId.golden200);
        final cubeText = bridge.exportRecipeToCubeLut(
          recipe: preset.recipe,
          stockId: preset.id,
          dimension: 2,
        );
        final summary = bridge.parseCustomCubeLut(cubeText);
        expect(summary.title, equals('${preset.recipe.name} 2x2x2'));
        expect(summary.dimension, equals(2));
        expect(summary.latticePoints, equals(8));

        final reset = bridge.parseCustomCubeLut('');
        expect(reset.dimension, equals(0));
      },
    );

    test(
      'renderSimulatedViewfinderFrame grades both 8-bit RGB and 16-bit Bayer RAW frames',
      () {
        final recipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
        final frameRaw = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: 96,
          height: 64,
          recipe: recipe,
          stockId: FilmStockId.chrome64,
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
        expect(
          frameRaw.scopes.estimatedTemperatureK,
          inInclusiveRange(2000.0, 12000.0),
        );
        expect(frameRaw.scopes.focusSharpnessScore, greaterThan(0.0));
      },
    );

    test(
      'exportSyntheticDng, inspectDngMetadata, and developDngFileBytes roundtrip 16-bit DNG',
      () {
        const width = 80;
        const height = 60;
        const uncompressedRawBytes = width * height * _bytesPerU16Sample;
        final dngBytes = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: width,
          height: height,
          iso: 200,
          shutterSpeedS: 1.0 / 250.0,
          focusDistanceM: 1.2,
        );
        final ifd0 = _inspectTiffIfd0(dngBytes);
        expect(ifd0.bitsPerSample, equals(_dngBitsPerSample16));
        expect(ifd0.compression, equals(_dngCompressionDeflate));
        expect(dngBytes.length, greaterThan(_tiffHeaderBytes));
        expect(dngBytes.length, lessThan(uncompressedRawBytes));
        expect(ifd0.firstStripByteCount, greaterThan(0));
        expect(
          ifd0.firstStripOffset + ifd0.firstStripByteCount,
          lessThanOrEqualTo(dngBytes.length),
        );

        final meta = bridge.inspectDngMetadata(dngBytes);
        expect(meta.width, equals(width));
        expect(meta.height, equals(height));
        expect(meta.cfaPattern, equals('RGGB'));
        expect(
          meta.wbCoeffs.take(3).every((c) => c.isFinite && c > 0.0),
          isTrue,
        );

        final recipe = bridge.presetForStock(FilmStockId.golden200).recipe;
        final developed = bridge.developDngFileBytes(
          dngBytes: dngBytes,
          recipe: recipe,
          stockId: FilmStockId.golden200,
        );
        expect(developed.width, equals(width));
        expect(developed.height, equals(height));
        // Verify JPEG SOI marker (0xFF, 0xD8).
        expect(developed.jpegBytes[0], equals(0xFF));
        expect(developed.jpegBytes[1], equals(0xD8));

        // Corrupting the actual Deflate-compressed strip bytes inside dngBytes.length
        // must fail decompression rather than silently succeeding.
        final corruptedDng = Uint8List.fromList(dngBytes);
        for (var i = 0; i < ifd0.firstStripByteCount; i++) {
          corruptedDng[ifd0.firstStripOffset + i] ^= _byteFlipMask;
        }
        expect(
          () => bridge.developDngFileBytes(
            dngBytes: corruptedDng,
            recipe: recipe,
            stockId: FilmStockId.golden200,
          ),
          throwsA(anything),
        );
      },
    );

    test('mergeAndDevelopBurst aligns and stacks 4 16-bit Bayer RAW frames', () {
      // Sized so Deflate-compressed 16-bit Bayer strip dominates embedded XMP FilmRecipe metadata.
      const width = 96;
      const height = 72;
      const sampleCount = width * height;
      const rawByteLen = sampleCount * _bytesPerU16Sample;
      final rawFrames = <Uint8List>[];
      final dngFrames = <Uint8List>[];
      for (var i = 0; i < _burstFrameCount; i++) {
        final rawBuffer = Uint8List(rawByteLen);
        final rawView = ByteData.sublistView(rawBuffer);
        for (var px = 0; px < sampleCount; px++) {
          final sample =
              (_bayerMidtoneU16 +
                      (px % width) * _bayerGradientStepU16 +
                      i * _bayerShotDeltaStepU16)
                  .clamp(0, _u16MaxSample);
          rawView.setUint16(px * _bytesPerU16Sample, sample, Endian.little);
        }
        rawFrames.add(rawBuffer);

        final dng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.neonNightStreet,
          width: width,
          height: height,
          iso: 800 + i * 50,
          shutterSpeedS: 1.0 / 60.0,
          focusDistanceM: 1.2,
        );
        final dngIfd = _inspectTiffIfd0(dng);
        expect(dngIfd.compression, equals(_dngCompressionDeflate));
        expect(dng.length, lessThan(rawByteLen));
        dngFrames.add(dng);
      }

      final recipe = bridge.presetForStock(FilmStockId.tungsten800T).recipe;
      final stacked = bridge.mergeAndDevelopBurst(
        frames: rawFrames,
        width: width,
        height: height,
        recipe: recipe,
        stockId: FilmStockId.tungsten800T,
      );

      expect(stacked.width, equals(width));
      expect(stacked.height, equals(height));
      expect(stacked.jpegBytes, isNotEmpty);
      expect(stacked.dngBytes, isNotNull);
      final stackedIfd = _inspectTiffIfd0(stacked.dngBytes!);
      expect(stackedIfd.bitsPerSample, equals(_dngBitsPerSample16));
      expect(stackedIfd.compression, equals(_dngCompressionDeflate));
      expect(stacked.dngBytes!.length, lessThan(rawByteLen));

      // Also verify mergeAndDevelopBurst directly on full Deflate-compressed DNG buffers.
      final stackedDng = bridge.mergeAndDevelopBurst(
        frames: dngFrames,
        width: width,
        height: height,
        recipe: recipe,
        stockId: FilmStockId.tungsten800T,
      );
      expect(stackedDng.width, equals(width));
      expect(stackedDng.height, equals(height));
      expect(stackedDng.jpegBytes, isNotEmpty);
      expect(stackedDng.dngBytes, isNotNull);
      expect(
        _inspectTiffIfd0(stackedDng.dngBytes!).compression,
        equals(_dngCompressionDeflate),
      );
    });

    test(
      'syncActiveRecipe, toJson, fromJson, computeAwb, computeScopes, developRgbFrame, developEncodedPhoto, and developBayerRaw all work end-to-end',
      () {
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
      },
    );

    test(
      'FilmRecipeCopyAndTypedAccessX and camera_enums extensions cover all variants',
      () {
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
          final r = recipe.copyWith(tonemapMode: tm.toRust());
          expect(r.typedTonemapMode, equals(tm));
        }
        for (final log in SensorLogMode.values) {
          final r = recipe.copyWith(logMode: log.toRust());
          expect(r.typedLogMode, equals(log));
        }
        for (final cs in OutputColorSpace.values) {
          final r = recipe.copyWith(colorSpace: cs.toRust());
          expect(r.typedColorSpace, equals(cs));
        }
        for (final pk in FocusPeakingColor.values) {
          final r = recipe.copyWith(peakingColor: pk.toRust());
          expect(r.typedPeakingColor, equals(pk));
        }
        for (final scene in SyntheticScenePreset.values) {
          expect(scene.code, isNotEmpty);
          expect(scene.title, isNotEmpty);
        }
        for (final cat in FilmStockCategory.values) {
          expect(cat.label, isNotEmpty);
        }
      },
    );

    test(
      'preview vs rendered parity holds across RGB, encoded image, Bayer RAW, DNG, WebP, and multi-exposure via FFI',
      () async {
        const width = 96;
        const height = 72;
        const iso = 200;
        const shutterSpeedS = 1.0 / 125.0;
        const focusDistanceM = 1.2;
        final recipe = bridge
            .presetForStock(FilmStockId.golden200)
            .recipe
            .copyWith(
              grainAmount: 0.0,
              halationAmount: 0.0,
              vignetteAmount: 0.0,
            );

        final vfRgb = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: width,
          height: height,
          recipe: recipe,
          stockId: FilmStockId.golden200,
          iso: iso,
          shutterSpeedS: shutterSpeedS,
          focusDistanceM: focusDistanceM,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final devFromUngraded = bridge.developEncodedPhoto(
          encodedBytes: vfRgb.ungradedBmpBytes,
          recipe: recipe,
          stockId: FilmStockId.golden200,
        );
        expect(
          await _computeDecodedRgbRmse(
            devFromUngraded.previewBmpBytes,
            vfRgb.gradedBmpBytes,
          ),
          lessThan(_maxPreviewJpegQuantizationRmse),
        );

        final vfRaw = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: width,
          height: height,
          recipe: recipe,
          stockId: FilmStockId.golden200,
          iso: iso,
          shutterSpeedS: shutterSpeedS,
          focusDistanceM: focusDistanceM,
          timeSec: 0.0,
          useBayerRawPipeline: true,
        );
        final synthDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: width,
          height: height,
          iso: iso,
          shutterSpeedS: shutterSpeedS,
          focusDistanceM: focusDistanceM,
        );
        final devDng = bridge.developDngFileBytes(
          dngBytes: synthDng,
          recipe: recipe,
          stockId: FilmStockId.golden200,
        );
        final devBayerDng = bridge.developBayerRaw(
          rawBytes: synthDng,
          width: width,
          height: height,
          recipe: recipe,
          stockId: FilmStockId.golden200,
          includeDng: false,
        );
        expect(devDng.previewBmpBytes, equals(devBayerDng.previewBmpBytes));
        expect(
          await _computeDecodedRgbRmse(
            devDng.previewBmpBytes,
            vfRaw.gradedBmpBytes,
          ),
          lessThan(_maxPreviewJpegQuantizationRmse),
        );

        final devWebp = bridge.developDngFileBytes(
          dngBytes: synthDng,
          recipe: recipe,
          stockId: FilmStockId.golden200,
          format: PhotoDeliveryFormat.webp,
        );
        expect(devWebp.jpegBytes.sublist(0, 4), equals(_riffMagic));
        expect(devWebp.jpegBytes.sublist(8, 12), equals(_webpMagic));

        final composited = bridge.compositeAndDevelop(
          frames: <Uint8List>[synthDng, synthDng],
          blendMode: MultiExposureBlendMode.screen,
          autoEv: true,
          recipe: recipe,
          stockId: FilmStockId.golden200,
          format: PhotoDeliveryFormat.webp,
        );
        expect(composited.jpegBytes.sublist(0, 4), equals(_riffMagic));
        expect(composited.jpegBytes.sublist(8, 12), equals(_webpMagic));
      },
    );
  });
}
