import 'dart:async';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:filmic/src/services/capture_roll_payload_io.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:flutter/foundation.dart' show SynchronousFuture, VoidCallback;
import 'package:flutter_riverpod/flutter_riverpod.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _testFrameId = 'FRM-0001';
const int _thumbWidth = 16;
const int _thumbHeight = 12;
const int _rgbChannels = 3;
const int _seedRed = 140;
const int _seedGreen = 124;
const int _seedBlue = 96;
const double _fixtureFocalMm = 35.0;
const int _batchFrameCount = CaptureRollStore.eagerPreviewLimit + 4;
const Duration _pollStep = Duration(milliseconds: 15);
const int _maxPollSteps = 120;

final class _CountingBlobs implements CaptureRollBlobs {
  _CountingBlobs(this._inner, {this.asyncGate});

  final CaptureRollBlobs _inner;
  Completer<void>? asyncGate;
  final Map<String, int> readCounts = <String, int>{};

  @override
  Future<Uint8List?> read(String key) {
    readCounts[key] = (readCounts[key] ?? 0) + 1;
    final gate = asyncGate;
    if (gate != null) {
      return gate.future.then((_) => _inner.read(key));
    }
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) => _inner.write(key, bytes);

  @override
  Future<void> move(String fromKey, String toKey) =>
      _inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) => _inner.delete(key);

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

Future<void> _awaitCondition(bool Function() predicate) async {
  for (var step = 0; step < _maxPollSteps && !predicate(); step++) {
    await Future<void>.delayed(_pollStep);
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Gallery scroll & preview caching invariants', () {
    test(
      'unifiedRollItems memoizes identical non-empty List per immutable FilmicStudioState',
      () {
        final container = createTestContainer();
        addTearDown(container.dispose);
        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.golden200);
        final rgb = Uint8List(_thumbWidth * _thumbHeight * _rgbChannels);
        final dev = bridge.developRgbFrame(
          rgbBytes: rgb,
          width: _thumbWidth,
          height: _thumbHeight,
          recipe: preset.recipe,
          stockId: preset.id,
        );
        final record = CapturedFrameRecord(
          id: _testFrameId,
          timestampIso: 'JPEG · GD-200 · ISO 200',
          captureMode: CaptureMode.singleFilmJpeg,
          stockPreset: preset,
          recipeSnapshot: preset.recipe,
          baseRecipeSnapshot: preset.recipe,
          developed: DevelopedFrameSummary.of(dev),
          shutterSpeedS: AppConstants.defaultShutterSpeedS,
          focusDistanceM: AppConstants.defaultFocusDistanceM,
          lensFocalMm: _fixtureFocalMm,
          capturedAt: DateTime.utc(2026, 11, 23, 12, 0),
        );
        final baseState = container
            .read(filmicStudioControllerProvider)
            .copyWith(capturedRoll: <CapturedFrameRecord>[record]);
        final first = baseState.unifiedRollItems;
        final second = baseState.unifiedRollItems;
        expect(first, hasLength(1));
        expect(identical(first, second), isTrue);

        final mutated = baseState.copyWith(
          selectedRollItemId: _testFrameId,
        );
        expect(identical(first, mutated.unifiedRollItems), isFalse);
      },
    );

    test(
      'CaptureRollPayloadIo.readUngradedPreview caches LRU hits and deduplicates concurrent reads',
      () async {
        final gate = Completer<void>();
        final blobs = _CountingBlobs(
          openCaptureRollBlobs(createTestStorageLocations()),
          asyncGate: gate,
        );
        const bridge = FilmicBridgeService();
        final payloadIo = CaptureRollPayloadIo(blobs: blobs, bridge: bridge);
        final key =
            '$_testFrameId${StorageConstants.rollKeySeparator}${StorageConstants.rollUngradedJpegFileName}';
        final expected = Uint8List.fromList(<int>[0xFF, 0xD8, 0xFF, 0xD9]);
        final updated = Uint8List.fromList(<int>[0xFF, 0xD8, 0xFE, 0xD9]);
        await blobs.write(key, expected);

        // Concurrent async calls coalesce onto a single underlying blob read.
        final pendingA = payloadIo.readUngradedPreview(_testFrameId);
        final pendingB = payloadIo.readUngradedPreview(_testFrameId);
        expect(identical(pendingA, pendingB), isTrue);
        expect(blobs.readCounts[key], 1);
        gate.complete();
        final concurrent = await Future.wait<Uint8List>(<Future<Uint8List>>[
          pendingA,
          pendingB,
        ]);
        expect(concurrent[0], equals(expected));
        expect(concurrent[1], equals(expected));
        expect(blobs.readCounts[key], 1);

        // Warm LRU returns synchronously without touching storage.
        final cachedFuture = payloadIo.readUngradedPreview(_testFrameId);
        expect(cachedFuture, isA<SynchronousFuture<Uint8List>>());
        expect(await cachedFuture, equals(expected));
        expect(blobs.readCounts[key], 1);

        // Synchronous native read path: invalidation evicts and reads updated bytes cleanly.
        blobs.asyncGate = null;
        await blobs.write(key, updated);
        payloadIo.invalidateUngradedPreviewCache(_testFrameId);
        final fresh = await payloadIo.readUngradedPreview(_testFrameId);
        expect(fresh, equals(updated));
        expect(blobs.readCounts[key], 2);

        // Second sync call hits LRU (no leaked inFlight entry).
        final syncHit = payloadIo.readUngradedPreview(_testFrameId);
        expect(syncHit, isA<SynchronousFuture<Uint8List>>());
        expect(await syncHit, equals(updated));
        expect(blobs.readCounts[key], 2);

        // Second invalidation after sync completion must trigger a fresh read.
        await blobs.write(key, expected);
        payloadIo.invalidateUngradedPreviewCache(_testFrameId);
        expect(
          await payloadIo.readUngradedPreview(_testFrameId),
          equals(expected),
        );
        expect(blobs.readCounts[key], 3);
      },
    );

    test(
      'ensureCapturePreviewLoaded skips manifest scopes when hydrateScopes is false',
      () async {
        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.golden200);
        final rgb = Uint8List(_thumbWidth * _thumbHeight * _rgbChannels);
        for (var i = 0; i < rgb.length; i += _rgbChannels) {
          rgb[i] = _seedRed;
          rgb[i + 1] = _seedGreen;
          rgb[i + 2] = _seedBlue;
        }
        final developed = bridge.developRgbFrame(
          rgbBytes: rgb,
          width: _thumbWidth,
          height: _thumbHeight,
          recipe: preset.recipe,
          stockId: preset.id,
        );
        final seedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        for (var i = 1; i <= _batchFrameCount; i++) {
          await seedStore.persist(
            CapturedFrameRecord(
              id: formatRollFrameId(i),
              timestampIso: 'JPEG · GD-200 · ISO 200',
              captureMode: CaptureMode.singleFilmJpeg,
              stockPreset: preset,
              recipeSnapshot: preset.recipe,
              baseRecipeSnapshot: preset.recipe,
              developed: DevelopedFrameSummary.of(developed),
              shutterSpeedS: AppConstants.defaultShutterSpeedS,
              focusDistanceM: AppConstants.defaultFocusDistanceM,
              lensFocalMm: _fixtureFocalMm,
              capturedAt: DateTime.utc(2026, 11, 23, 12, i),
            ),
            developed,
          );
        }

        final container = createTestContainer(locations: locations);
        addTearDown(container.dispose);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await selectCalibrationBench(container);
        await _awaitCondition(
          () => container.read(filmicStudioControllerProvider).rollRestore
              is RollRestored,
        );
        expect(
          container.read(filmicStudioControllerProvider).rollRestore,
          isA<RollRestored>(),
        );

        final stateBefore = container.read(filmicStudioControllerProvider);
        final unloaded = stateBefore.capturedRoll
            .where((r) => !r.hasLoadedPreview)
            .map((r) => r.id)
            .toList(growable: false);
        expect(unloaded, hasLength(4));

        await Future.wait<void>(
          unloaded.map(
            (id) => controller.ensureCapturePreviewLoaded(
              id,
              hydrateScopes: false,
            ),
          ),
        );

        final stateAfter = container.read(filmicStudioControllerProvider);
        for (final id in unloaded) {
          final frame = stateAfter.capturedRoll.firstWhere((r) => r.id == id);
          expect(frame.hasLoadedPreview, isTrue);
          expect(
            FilmicStudioController.hasHydratedScopes(frame.summary.scopes),
            isFalse,
          );
        }

        // Now hydrate scopes explicitly for one frame and verify manifest scopes populate.
        await controller.ensureCaptureScopesHydrated(unloaded.first);
        final hydrated = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .firstWhere((r) => r.id == unloaded.first);
        expect(
          FilmicStudioController.hasHydratedScopes(hydrated.summary.scopes),
          isTrue,
        );
      },
    );

    test(
      'captureRollStoreProvider offloads on-demand DNG ungraded preview rendering to FilmicCaptureWorker',
      () async {
        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final blobs = openCaptureRollBlobs(locations);
        final dngKey = CaptureRollPayloadIo.negativeBlobKey(_testFrameId);
        final syntheticDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: _thumbWidth,
          height: _thumbHeight,
          iso: 100,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 2.0,
        );
        await blobs.write(dngKey, syntheticDng);

        var workerDngCalls = 0;
        final spyWorker = _SpyDngWorker(
          FilmicCaptureWorker(bridge: bridge),
          onDevelopDng: () => workerDngCalls += 1,
        );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            filmicCaptureWorkerProvider.overrideWithValue(spyWorker),
          ],
        );
        addTearDown(container.dispose);

        final store = container.read(captureRollStoreProvider);
        final ungradedBytes = await store.readUngradedPreview(_testFrameId);
        expect(workerDngCalls, 1);
        expect(ungradedBytes, isNotEmpty);
      },
    );
  });
}

final class _SpyDngWorker implements FilmicCaptureWorker {
  _SpyDngWorker(this._inner, {required this.onDevelopDng});

  final FilmicCaptureWorker _inner;
  final VoidCallback onDevelopDng;

  @override
  bool get runsSynchronouslyInTests => _inner.runsSynchronouslyInTests;

  @override
  Future<void> warmUp() => _inner.warmUp();

  @override
  Future<DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) {
    onDevelopDng();
    return _inner.developDngFileBytes(
      dngBytes: dngBytes,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: jpegQuality,
    );
  }

  @override
  Future<DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _inner.developEncodedPhoto(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  @override
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  }) =>
      _inner.developLiveViewfinderFrame(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        computeRangefinder: computeRangefinder,
        prevPeakSharpness: prevPeakSharpness,
        prevSharpness: prevSharpness,
        dialDeltaM: dialDeltaM,
      );

  @override
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _inner.captureSyntheticRawDng(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<DevelopedPhotoResult> captureSyntheticFilmJpeg({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _inner.captureSyntheticFilmJpeg(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStack({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _inner.captureSyntheticBurstStack(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdr({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
  }) =>
      _inner.captureSyntheticBracketHdr(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: baseShutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticMultiExposurePass2({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int pass1Iso,
    required double pass1ShutterSpeedS,
    required int pass2Iso,
    required double pass2ShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe compositeRecipe,
    required FilmStockId? stockId,
  }) =>
      _inner.captureSyntheticMultiExposurePass2(
        scene: scene,
        width: width,
        height: height,
        pass1Iso: pass1Iso,
        pass1ShutterSpeedS: pass1ShutterSpeedS,
        pass2Iso: pass2Iso,
        pass2ShutterSpeedS: pass2ShutterSpeedS,
        focusDistanceM: focusDistanceM,
        compositeRecipe: compositeRecipe,
        stockId: stockId,
      );

  @override
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDng({
    required Uint8List bytes,
    required bool isTiff,
    required int sensorWidth,
    required int sensorHeight,
    required String deviceMake,
    required String deviceModel,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
  }) =>
      _inner.developInMemoryRawOrDng(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        deviceMake: deviceMake,
        deviceModel: deviceModel,
        recipe: recipe,
        stockId: stockId,
        includeDng: includeDng,
      );
}
