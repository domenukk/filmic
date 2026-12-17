import 'dart:convert';
import 'dart:io';

import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/rust/api.dart' as rust_api;
import 'package:filmic/src/rust/api/dng_preview_session.dart'
    show DngPreviewSessionInfo;
import 'package:filmic/src/rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import 'package:filmic/src/rust/color_science/photo_encoder.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/rust/scopes.dart'
    show AwbAlgorithm, FrameScopes, SyntheticScenePreset;
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/storage_locations.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _debounceSlackMs = 120;
const Duration _debounceSettleWait = Duration(
  milliseconds: AppConstants.cameraSessionPersistDebounceMs + _debounceSlackMs,
);
const List<double> _rapidContrastSteps = <double>[1.1, 1.2, 1.3, 1.4, 1.5];
const double _flushContrastTarget = 1.75;
const double _backgroundContrastTarget = 1.9;
const double _disposeContrastTarget = 2.05;
const double _contrastEpsilon = 1e-4;
const String _sampleExportStem = 'FILMIC_20261124_120000';
const String _unrelatedExportFileName = 'OTHER_FRAME.jxl';
const String _quotaErrorRawMessage =
    'IndexedDB request failed: QuotaExceededError (storage quota exceeded)';
const String _quotaTransactionRawMessage =
    'IndexedDB transaction failed: QuotaExceededError (browser storage full)';

String _sample2x2CubeLut() => '''
TITLE "S67 Blocker Spy LUT"
LUT_3D_SIZE 2
0.000000 0.000000 0.000000
1.000000 0.080000 0.000000
0.080000 0.920000 0.000000
1.000000 0.920000 0.000000
0.000000 0.080000 0.900000
1.000000 0.080000 0.900000
0.080000 0.920000 0.900000
1.000000 0.920000 0.900000
''';

/// Spy wrapper around [CaptureRollBlobs] that records every write to
/// `camera_session.json` so debounce coalescing and lifecycle flushes can be
/// asserted deterministically.
final class _SpyCaptureRollBlobs implements CaptureRollBlobs {
  _SpyCaptureRollBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<Uint8List> cameraSessionWrites = <Uint8List>[];

  @override
  Future<Uint8List?> read(String key) => _inner.read(key);

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) {
    if (key == StorageConstants.cameraSessionFileName) {
      cameraSessionWrites.add(Uint8List.fromList(bytes));
    }
    return _inner.write(key, bytes);
  }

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

/// Spy [AuxiliaryOffThreadCaptureWorker] delegating real Rust operations to
/// [FilmicCaptureWorker] while exposing [runsSynchronouslyInTests] and recording
/// every off-thread [parseCustomCubeLut] call.
final class _SpyAuxiliaryCaptureWorker
    implements AuxiliaryOffThreadCaptureWorker {
  _SpyAuxiliaryCaptureWorker({
    required FilmicBridgeService bridge,
    required this.runsSynchronouslyInTests,
  })  : _bridge = bridge,
        _delegate = FilmicCaptureWorker(bridge: bridge);

  final FilmicBridgeService _bridge;
  final FilmicCaptureWorker _delegate;

  @override
  final bool runsSynchronouslyInTests;

  final List<String> parsedCubeLuts = <String>[];

  @override
  Future<void> warmUp() => SynchronousFuture<void>(null);

  @override
  Future<CustomLutSummary> parseCustomCubeLut(String cubeText) {
    parsedCubeLuts.add(cubeText);
    return SynchronousFuture<CustomLutSummary>(
      _bridge.parseCustomCubeLut(cubeText),
    );
  }

  @override
  Future<Uint8List> renderFramedPhoto({
    required Uint8List photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) =>
      SynchronousFuture<Uint8List>(
        _bridge.renderFramedPhoto(
          photoBytes: photoBytes,
          spec: spec,
          recipe: recipe,
          stockId: stockId,
          format: format,
          quality: quality,
        ),
      );

  @override
  Future<AfTrackingUpdate> evaluateAfSubjectTracking({
    required Uint8List rgbBytes,
    required AfTrackingRequest request,
  }) =>
      SynchronousFuture<AfTrackingUpdate>(
        _bridge.evaluateAfSubjectTracking(
          rgbBytes: rgbBytes,
          request: request,
        ),
      );

  @override
  Future<DngPreviewSessionInfo> openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  }) =>
      SynchronousFuture<DngPreviewSessionInfo>(
        _bridge.openDngPreviewSession(
          dngBytes: dngBytes,
          recipe: recipe,
          maxLongEdge: maxLongEdge,
        ),
      );

  @override
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    int scrubMaxLongEdge = 0,
  }) =>
      SynchronousFuture<rust_api.DevelopedPhotoResult>(
        _bridge.gradeDngPreviewSessionWithLod(
          sessionId: sessionId,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
          cropFactor: cropFactor,
          scrubMaxLongEdge: scrubMaxLongEdge,
        ),
      );

  @override
  Future<bool> closeDngPreviewSession(BigInt sessionId) =>
      SynchronousFuture<bool>(_bridge.closeDngPreviewSession(sessionId));

  @override
  Future<LoupeRoiCropResult> renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      SynchronousFuture<LoupeRoiCropResult>(
        _bridge.renderEncodedPhotoRoiCropBmp(
          encodedBytes: encodedBytes,
          normX: normX,
          normY: normY,
          outWidth: outWidth,
          outHeight: outHeight,
        ),
      );

  @override
  Future<LoupeRoiCropResult> renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      SynchronousFuture<LoupeRoiCropResult>(
        _bridge.renderDngFullResRoiCropBmp(
          dngBytes: dngBytes,
          recipe: recipe,
          stockId: stockId,
          normX: normX,
          normY: normY,
          outWidth: outWidth,
          outHeight: outHeight,
        ),
      );

  @override
  Future<LogVideoPreviewOutput> developLogVideoPreview({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  }) =>
      SynchronousFuture<LogVideoPreviewOutput>(
        _bridge.developLogVideoPreviewSync(
          sourcePosterBmp: sourcePosterBmp,
          recipe: recipe,
          source: source,
          stockId: stockId,
          awbAlgorithm: awbAlgorithm,
          includeNeutralBaseline: includeNeutralBaseline,
        ),
      );

  @override
  Future<FrameScopes?> computePreviewScopes({
    required Uint8List encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  }) =>
      SynchronousFuture<FrameScopes?>(
        _bridge.computeScopesFromBmpBytes(
          encodedBytes,
          awbAlgorithm: awbAlgorithm,
        ),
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
      _delegate.developLiveViewfinderFrame(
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
      _delegate.captureSyntheticRawDng(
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
  Future<rust_api.DevelopedPhotoResult> captureSyntheticFilmJpeg({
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
      _delegate.captureSyntheticFilmJpeg(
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
      _delegate.captureSyntheticBurstStack(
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
      _delegate.captureSyntheticBracketHdr(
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
      _delegate.captureSyntheticMultiExposurePass2(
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
      _delegate.developInMemoryRawOrDng(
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

  @override
  Future<rust_api.DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _delegate.developEncodedPhoto(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _delegate.developDngFileBytes(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );
}

PersistedCameraSession _decodeSessionWrite(
  Uint8List bytes,
  FilmicBridgeService bridge,
) {
  final decoded = jsonDecode(utf8.decode(bytes)) as Map<String, Object?>;
  return PersistedCameraSession.tryFromJson(
    decoded,
    decodeRecipe: bridge.resolveRecipeOrDefault,
  )!;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  const bridge = FilmicBridgeService();

  group('S67.1 Blocker remediation regressions', () {
    test(
      'Blocker 1: rapid updateRecipe ticks coalesce into one debounced camera_session.json write, and flush/background/dispose write immediately',
      () async {
        final locations = createTestStorageLocations();
        final spyBlobs = _SpyCaptureRollBlobs(openCaptureRollBlobs(locations));
        final store = CaptureRollStore(blobs: spyBlobs, bridge: bridge);
        final asyncWorker = _SpyAuxiliaryCaptureWorker(
          bridge: bridge,
          runsSynchronouslyInTests: false,
        );
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            captureRollStoreProvider.overrideWithValue(store),
            filmicCaptureWorkerProvider.overrideWithValue(asyncWorker),
          ],
        );
        var containerDisposed = false;
        addTearDown(() {
          if (!containerDisposed) {
            container.dispose();
          }
        });

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await pumpEventQueue();
        spyBlobs.cameraSessionWrites.clear();

        // 1. Five rapid recipe ticks must NOT write immediately.
        for (final contrast in _rapidContrastSteps) {
          controller.updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: contrast),
          );
        }
        expect(
          spyBlobs.cameraSessionWrites,
          isEmpty,
          reason:
              'Rapid slider updates must be debounced, not written per tick',
        );

        // After the debounce window elapses, exactly ONE coalesced write fires with the latest recipe.
        await Future<void>.delayed(_debounceSettleWait);
        expect(spyBlobs.cameraSessionWrites.length, equals(1));
        final coalesced = _decodeSessionWrite(
          spyBlobs.cameraSessionWrites.last,
          bridge,
        );
        expect(
          coalesced.activeRecipe.contrast,
          closeTo(_rapidContrastSteps.last, _contrastEpsilon),
        );

        // 2. Explicit flushPersistedCameraSession() writes immediately and cancels the timer.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _flushContrastTarget),
        );
        expect(spyBlobs.cameraSessionWrites.length, equals(1));
        await controller.flushPersistedCameraSession();
        expect(spyBlobs.cameraSessionWrites.length, equals(2));
        expect(
          _decodeSessionWrite(spyBlobs.cameraSessionWrites.last, bridge)
              .activeRecipe
              .contrast,
          closeTo(_flushContrastTarget, _contrastEpsilon),
        );
        await Future<void>.delayed(_debounceSettleWait);
        expect(
          spyBlobs.cameraSessionWrites.length,
          equals(2),
          reason: 'Flushing must cancel the pending debounce timer',
        );

        // 3. App backgrounding flushes immediately without waiting for the debounce timer.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _backgroundContrastTarget),
        );
        controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        await pumpEventQueue();
        expect(spyBlobs.cameraSessionWrites.length, equals(3));
        expect(
          _decodeSessionWrite(spyBlobs.cameraSessionWrites.last, bridge)
              .activeRecipe
              .contrast,
          closeTo(_backgroundContrastTarget, _contrastEpsilon),
        );

        // 4. Controller disposal flushes the latest dirty session immediately and cancels timers.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _disposeContrastTarget),
        );
        container.dispose();
        containerDisposed = true;
        await pumpEventQueue();
        expect(spyBlobs.cameraSessionWrites.length, equals(4));
        expect(
          _decodeSessionWrite(spyBlobs.cameraSessionWrites.last, bridge)
              .activeRecipe
              .contrast,
          closeTo(_disposeContrastTarget, _contrastEpsilon),
        );
      },
    );

    test(
      'Blocker 2: registered web storage quota-exceeded handler emits CaptureStatusFailed and unregisters cleanly without clobbering newer controllers',
      () {
        final containerA = createTestContainer();
        containerA.read(filmicStudioControllerProvider);

        triggerWebStorageQuotaExceededForTesting(_quotaErrorRawMessage);
        final stateA = containerA.read(filmicStudioControllerProvider);
        expect(stateA.captureStatus, isA<CaptureStatusFailed>());
        expect(
          (stateA.captureStatus as CaptureStatusFailed).errorMessage,
          equals(StringConstants.captureErrorStorageFullMessage),
        );
        expect(
          stateA.lastCaptureFailureMessage,
          equals(StringConstants.captureErrorStorageFullMessage),
        );

        // A second controller replaces the global handler; disposing containerA
        // must NOT unregister containerB's active callback.
        final containerB = createTestContainer();
        containerB.read(filmicStudioControllerProvider);
        containerA.dispose();

        triggerWebStorageQuotaExceededForTesting(_quotaTransactionRawMessage);
        final stateB = containerB.read(filmicStudioControllerProvider);
        expect(stateB.captureStatus, isA<CaptureStatusFailed>());
        expect(
          (stateB.captureStatus as CaptureStatusFailed).errorMessage,
          equals(StringConstants.captureErrorStorageFullMessage),
        );

        // Disposing containerB unregisters the callback so late notifications are a safe no-op.
        containerB.dispose();
        expect(
          () => triggerWebStorageQuotaExceededForTesting(_quotaErrorRawMessage),
          returnsNormally,
        );
      },
    );

    test(
      'Blocker 3: startup reset, clearCustomCubeLut, and selectFilmStock all dispatch parseCustomCubeLut(\'\') to off-thread worker and clear raw LUT text',
      () async {
        final spyWorker = _SpyAuxiliaryCaptureWorker(
          bridge: bridge,
          runsSynchronouslyInTests: true,
        );
        final container = createTestContainer(
          extraOverrides: <Override>[
            filmicCaptureWorkerProvider.overrideWithValue(spyWorker),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        // 1. Startup reset dispatches empty LUT clear to the off-thread worker.
        expect(spyWorker.parsedCubeLuts, contains(''));

        // 2. Apply custom .cube LUT, then clearCustomCubeLut() clears both main engine & off-thread worker.
        spyWorker.parsedCubeLuts.clear();
        final applied =
            await controller.saveAndApplyCustomCubeLut(_sample2x2CubeLut());
        expect(applied, isNotNull);
        expect(applied!.dimension, equals(2));
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNotNull,
        );
        expect(spyWorker.parsedCubeLuts.any((t) => t.isNotEmpty), isTrue);

        spyWorker.parsedCubeLuts.clear();
        controller.clearCustomCubeLut();
        await pumpEventQueue();
        expect(spyWorker.parsedCubeLuts, equals(<String>['']));
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNull,
        );
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          isNull,
        );

        // 3. Re-apply custom .cube LUT, then selectFilmStock() clears off-thread worker & _activeCustomCubeLutRawText.
        final reapplied =
            await controller.saveAndApplyCustomCubeLut(_sample2x2CubeLut());
        expect(reapplied, isNotNull);
        spyWorker.parsedCubeLuts.clear();

        controller.selectFilmStock(FilmStockId.classicBw);
        await pumpEventQueue();
        expect(spyWorker.parsedCubeLuts, equals(<String>['']));
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNull,
        );
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          isNull,
        );

        // Adjusting LUT mix strength after switching to a built-in stock must NOT resurrect stale custom LUT text.
        spyWorker.parsedCubeLuts.clear();
        await controller.setCustomLutMixStrength(0.5);
        expect(spyWorker.parsedCubeLuts, isEmpty);
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNull,
        );
      },
    );

    test(
      'Blocker 4: native deleteExportedFilesForStem removes .jxl, _original.jxl, and _original.webp alongside sibling export formats',
      () async {
        final locations = createTestStorageLocations();
        final io = FilmicRecipeIoService(locations: locations);
        const targetSuffixes = <String>[
          AppConstants.jpegFileExtension,
          AppConstants.originalJpegFileSuffix,
          AppConstants.webpFileExtension,
          AppConstants.originalWebpFileSuffix,
          AppConstants.jxlFileExtension,
          AppConstants.originalJxlFileSuffix,
          AppConstants.dngFileExtension,
          AppConstants.filmicFileExtension,
        ];
        final createdTargets = <File>[
          for (final suffix in targetSuffixes)
            File(joinStoragePath(
                locations.exportsDir, '$_sampleExportStem$suffix'))
              ..writeAsBytesSync(const <int>[1, 2, 3, 4]),
        ];
        final unrelatedFile = File(
            joinStoragePath(locations.exportsDir, _unrelatedExportFileName))
          ..writeAsBytesSync(const <int>[9, 9, 9]);

        final deletedCount =
            await io.deleteExportedFilesForStem(_sampleExportStem);
        expect(deletedCount, equals(targetSuffixes.length));
        for (final file in createdTargets) {
          expect(
            file.existsSync(),
            isFalse,
            reason: '${file.path} should have been removed by stem cleanup',
          );
        }
        expect(
          unrelatedFile.existsSync(),
          isTrue,
          reason: 'Unrelated export file must not be deleted',
        );
      },
    );
  });
}
