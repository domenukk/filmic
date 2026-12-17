import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/rust/api.dart' as rust_api;
import 'package:filmic/src/rust/capture/transform.dart' as rust_transform;
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _testCameraId = 'cam_edge_main';
const String _testDeviceMake = 'Generic';
const String _testDeviceModel = 'EdgeRecoveryRig';
const String _testCfaPattern = 'RGGB';
const int _testSensorWidth = 64;
const int _testSensorHeight = 48;
const int _testIso = 200;
const double _testShutterSpeedS = 1.0 / 250.0;
const double _testFocusDistanceM = 2.0;
const double _testLensFocalMm = 28.0;
const double _testLensApertureF = 2.0;
const int _testJpegQuality = 88;
const int _testLutDimension = 2;
const int _testSentinelByteCount = 64;
const int _testSentinelByteValue = 0x5A;
const Duration _testSettleDelay = Duration(milliseconds: 30);

const String _testFrame1Id = 'FRM-0001';
const String _testFrame2Id = 'FRM-0002';
const String _testValidJobId = 'pcap_edge_valid_1';
const String _testOtherJobId = 'pcap_edge_other_2';
const String _testDngExt = 'dng';
const String _testBinExt = 'bin';
const String _testLutAlphaTitle = 'EdgeLutAlpha';
const String _testLutBetaTitle = 'EdgeLutBeta';
const String _testInput1BinSuffix = '/input_1.bin';
const String _testInput0BinSuffix = '/input_0.bin';
const String _testMemoryBlobPrefix = 'indexeddb:roll/';

const String _testLutAlphaCube = '''
TITLE "EdgeLutAlpha"
LUT_3D_SIZE 2
0.0 0.0 0.0
0.9 0.0 0.0
0.0 1.0 0.0
0.9 1.0 0.0
0.0 0.0 1.0
0.9 0.0 1.0
0.0 1.0 1.0
0.9 1.0 1.0
''';

const String _testLutBetaCube = '''
TITLE "EdgeLutBeta"
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 0.8 0.0
1.0 0.8 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 0.8 1.0
1.0 0.8 1.0
''';

final DateTime _testT0Utc = DateTime.utc(2026, 7, 1, 10, 0, 0);
final DateTime _testT1Utc = DateTime.utc(2026, 7, 1, 10, 0, 10);

final class _EdgeMockCameraService extends CrossPlatformCameraService {
  final StreamController<CapturedRgbCameraFrame> _previewController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  bool streaming = true;
  HardwareCameraPhotoPayload? nextStillPayload;

  @override
  HardwareCameraCapabilities get capabilities =>
      const HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        cameraId: _testCameraId,
        activePhysicalCameraId: _testCameraId,
        deviceMake: _testDeviceMake,
        deviceModel: _testDeviceModel,
        cfaPattern: _testCfaPattern,
        sensorWidth: _testSensorWidth,
        sensorHeight: _testSensorHeight,
        lensFacing: CameraLensFacing.back,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.maximumResolution,
      );

  @override
  bool get isLiveCameraStreaming => streaming;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
        started: streaming,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _previewController.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      streaming;

  @override
  Future<bool> setZoomFactor(double zoomFactor) async => true;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async =>
      nextStillPayload;

  @override
  void dispose() {
    unawaited(_previewController.close());
    super.dispose();
  }
}

/// Wraps real disk [CaptureRollBlobs] to pause roll restoration and pending-WAL
/// upsert independently, deterministically reproducing the pre-restore race.
final class _GatedRestoreAndPendingBlobs implements CaptureRollBlobs {
  _GatedRestoreAndPendingBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final Completer<void> rollIndexReadGate = Completer<void>();
  final Completer<void> pendingIndexWritten = Completer<void>();
  final Completer<void> pendingIndexWriteRelease = Completer<void>();

  bool _gatedFirstRollRead = false;
  bool _gatedFirstPendingRead = false;
  bool _gatedFirstPendingWrite = false;

  @override
  Future<Uint8List?> read(String key) async {
    if (key == StorageConstants.rollIndexFileName && !_gatedFirstRollRead) {
      _gatedFirstRollRead = true;
      await rollIndexReadGate.future;
    } else if (key == StorageConstants.pendingCapturesIndexFileName &&
        !_gatedFirstPendingRead) {
      _gatedFirstPendingRead = true;
      await rollIndexReadGate.future;
    }
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) async {
    await _inner.write(key, bytes);
    if (key == StorageConstants.pendingCapturesIndexFileName &&
        !_gatedFirstPendingWrite) {
      _gatedFirstPendingWrite = true;
      if (!pendingIndexWritten.isCompleted) {
        pendingIndexWritten.complete();
      }
      await pendingIndexWriteRelease.future;
    }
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

/// Flat key-value [CaptureRollBlobs] mimicking Web IndexedDB (`delete(dirKey)`
/// does NOT cascade-delete children), with injectable per-suffix write failure.
final class _FlatMemoryCaptureRollBlobs implements CaptureRollBlobs {
  final Map<String, Uint8List> _entries = <String, Uint8List>{};
  final List<String> writtenKeys = <String>[];
  final List<String> deletedKeys = <String>[];
  String? failWriteSuffix;

  Set<String> get remainingKeys => Set<String>.unmodifiable(_entries.keys);

  @override
  Future<Uint8List?> read(String key) =>
      SynchronousFuture<Uint8List?>(_entries[key]);

  @override
  Future<bool> exists(String key) =>
      SynchronousFuture<bool>(_entries.containsKey(key));

  @override
  Future<void> write(String key, Uint8List bytes) async {
    final suffix = failWriteSuffix;
    if (suffix != null && key.endsWith(suffix)) {
      throw StateError('Simulated flat-store write failure on $key');
    }
    writtenKeys.add(key);
    _entries[key] = Uint8List.fromList(bytes);
  }

  @override
  Future<void> move(String fromKey, String toKey) async {
    final existing = _entries.remove(fromKey);
    if (existing != null) {
      _entries[toKey] = existing;
    }
  }

  @override
  Future<void> delete(String key) async {
    deletedKeys.add(key);
    _entries.remove(key);
  }

  @override
  String describe(String key) => '$_testMemoryBlobPrefix$key';

  @override
  Future<Set<String>> topLevelNames() => SynchronousFuture<Set<String>>(
        <String>{
          for (final key in _entries.keys)
            key.split(StorageConstants.rollKeySeparator).first,
        },
      );
}

/// Spy [FilmicBridgeService] recording every `.cube` LUT string parsed into Rust.
final class _SpyLutBridge extends FilmicBridgeService {
  _SpyLutBridge();

  final List<String> parsedCubeTexts = <String>[];

  @override
  CustomLutSummary parseCustomCubeLut(String cubeText) {
    parsedCubeTexts.add(cubeText);
    return super.parseCustomCubeLut(cubeText);
  }
}

/// Delegating [FilmicCaptureWorker] that pauses inside `developInMemoryRawOrDng`
/// so tests can mutate active LUT / Film Lab state mid-recovery deterministically.
final class _GatedDevelopWorker implements FilmicCaptureWorker {
  _GatedDevelopWorker(this._delegate);

  final FilmicCaptureWorker _delegate;
  final Completer<void> developEntered = Completer<void>();
  final Completer<void> developRelease = Completer<void>();

  @override
  bool get runsSynchronouslyInTests => _delegate.runsSynchronouslyInTests;

  @override
  Future<void> warmUp() => _delegate.warmUp();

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
  }) async {
    if (!developEntered.isCompleted) {
      developEntered.complete();
    }
    await developRelease.future;
    return _delegate.developInMemoryRawOrDng(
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

File _stageCaptureCacheFile(
  StorageLocations locations,
  String fileName,
  Uint8List bytes,
) {
  final supportDir = Directory(locations.rollDir).parent.path;
  final capturesDir = joinStoragePath(
    supportDir,
    StorageConstants.capturesCacheSubdir,
  );
  return File(joinStoragePath(capturesDir, fileName))
    ..createSync(recursive: true)
    ..writeAsBytesSync(bytes);
}

File _pendingIndexFile(StorageLocations locations) => File(
      joinStoragePath(
        locations.rollDir,
        StorageConstants.pendingCapturesIndexFileName,
      ),
    );

List<File> _listPendingFiles(StorageLocations locations) {
  final dir = Directory(
    joinStoragePath(locations.rollDir, StorageConstants.pendingCapturesSubdir),
  );
  if (!dir.existsSync()) {
    return const <File>[];
  }
  return dir
      .listSync(recursive: true)
      .whereType<File>()
      .toList(growable: false);
}

Future<void> _unawaitedLogged(Future<void> future) => future.catchError((
      Object err,
    ) {
      debugPrint('s92_8_edge_cases_test observed error: $err');
    });

PendingPhotoCaptureEntry _buildEntry({
  required FilmicBridgeService bridge,
  required String jobId,
  required String frameId,
  required List<String> inputBlobKeys,
  PendingCaptureStorageKind storageKind = PendingCaptureStorageKind.rollFile,
  FilmStockId stockId = FilmStockId.classicBw,
  String? committingFrameId,
  String? savedCubeLutId,
  double? customLutMixStrength,
  bool isInMemoryTiff = false,
  int? createdAtEpochMs,
}) {
  final preset = bridge.presetForStock(stockId);
  final recipeJson = bridge.toJson(preset.recipe);
  final epochMs = createdAtEpochMs ?? _testT0Utc.millisecondsSinceEpoch;
  return PendingPhotoCaptureEntry(
    jobId: jobId,
    frameId: frameId,
    storageKind: storageKind,
    inputBlobKeys: inputBlobKeys,
    mergeInputs: false,
    mode: CaptureMode.singleRawDng,
    recordedMode: CaptureMode.singleRawDng,
    captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
    stockId: stockId,
    effectiveRecipeJson: recipeJson,
    baseRecipeJson: recipeJson,
    finishing: const CaptureFinishing(
      framing: FramingSpec(cropFactor: 1.0, aspect: AspectFrame.native),
      orientation: rust_transform.TiffOrientation.topLeft,
      output: OutputResolution.native,
    ),
    captureOrientation: CaptureOrientation.deg0,
    lensFocalMm: _testLensFocalMm,
    lensApertureF: _testLensApertureF,
    cropFactor: 1.0,
    shutterSpeedS: _testShutterSpeedS,
    focusDistanceM: _testFocusDistanceM,
    hasCalibratedFocalLength: true,
    pushPullStop: FilmPushPullStop.boxSpeed,
    capturedAtEpochMs: epochMs,
    utcOffsetMinutes: 0,
    photoFormat: PhotoFileFormat.jpeg,
    photoQuality: _testJpegQuality,
    cameraMake: _testDeviceMake,
    cameraModel: _testDeviceModel,
    rollExposureAlreadyReserved: false,
    savedCubeLutId: savedCubeLutId,
    customLutMixStrength: customLutMixStrength,
    isInMemoryTiff: isInMemoryTiff,
    sensorWidth: _testSensorWidth,
    sensorHeight: _testSensorHeight,
    committingFrameId: committingFrameId,
    createdAtEpochMs: epochMs,
  );
}

Future<void> _seedOnePersistedFrame(
  StorageLocations locations,
  Uint8List dngBytes, {
  FilmStockId stockId = FilmStockId.chrome64,
}) async {
  final mockCam = _EdgeMockCameraService();
  final container = ProviderContainer(
    overrides: <Override>[
      ...testStorageOverrides(locations),
      crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
    ],
  );
  try {
    final ctrl = container.read(filmicStudioControllerProvider.notifier)
      ..debugClockNow = () => _testT0Utc;
    await ctrl.connectLiveCamera();
    ctrl.selectFilmStock(stockId);
    final seedFile =
        _stageCaptureCacheFile(locations, 'seed_frm1.dng', dngBytes);
    mockCam.nextStillPayload = HardwareCameraPhotoPayload(
      tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
      negatives: <CapturedNegative>[
        FileNegative(path: seedFile.path, kind: NegativeKind.dng),
      ],
      width: _testSensorWidth,
      height: _testSensorHeight,
      sensorOrientation: SensorMountOrientation.deg90,
      lensFacing: CameraLensFacing.back,
      deviceMake: _testDeviceMake,
      deviceModel: _testDeviceModel,
      cameraId: _testCameraId,
    );
    await ctrl.triggerShutterCapture();
    await ctrl.waitForPendingCaptureFlushes();
  } finally {
    container.dispose();
  }
}

void main() {
  const bridge = FilmicBridgeService();
  late Uint8List syntheticDngBytes;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel();
    syntheticDngBytes = bridge.exportSyntheticDng(
      scene: SyntheticScenePreset.values.first,
      width: _testSensorWidth,
      height: _testSensorHeight,
      iso: _testIso,
      shutterSpeedS: _testShutterSpeedS,
      focusDistanceM: _testFocusDistanceM,
    );
  });

  group('Track S92.8 audit edge cases', () {
    test(
      'P1-1a: pre-restore capture completing restore during async staging shifts FRM-0001 -> FRM-0002, blocks duplicate resume, and survives unrelated FRM-0001 trash',
      () async {
        final locations = createTestStorageLocations();
        await _seedOnePersistedFrame(locations, syntheticDngBytes);

        final gatedBlobs = _GatedRestoreAndPendingBlobs(
          openCaptureRollBlobs(locations),
        );
        final mockCam = _EdgeMockCameraService();
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
            captureRollStoreProvider.overrideWithValue(
              CaptureRollStore(blobs: gatedBlobs, bridge: bridge),
            ),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testT1Utc;
        await ctrl.connectLiveCamera();
        ctrl.selectFilmStock(FilmStockId.classicBw);
        ctrl.captureQueue.pause();

        final shotDng = _stageCaptureCacheFile(
          locations,
          'pre_restore_shift_a.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: shotDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        final shotFuture = _unawaitedLogged(ctrl.triggerShutterCapture());
        await gatedBlobs.pendingIndexWritten.future;

        // Release roll restore while pending WAL upsert is still mid-await.
        // _activePendingPhotoJobIds must already hold jobId so resumePendingPhotoCaptures skips it.
        gatedBlobs.rollIndexReadGate.complete();
        await Future<void>.delayed(_testSettleDelay);

        final midRoll =
            container.read(filmicStudioControllerProvider).capturedRoll;
        expect(midRoll, hasLength(1));
        expect(midRoll.single.id, equals(_testFrame1Id));
        expect(midRoll.single.isDeveloping, isFalse);

        // Now release staging await -> provisional tile must land as FRM-0002.
        gatedBlobs.pendingIndexWriteRelease.complete();
        await Future<void>.delayed(_testSettleDelay);

        final queuedRoll =
            container.read(filmicStudioControllerProvider).capturedRoll;
        expect(queuedRoll, hasLength(2));
        final provisional =
            queuedRoll.where((r) => r.id == _testFrame2Id).single;
        expect(provisional.isDeveloping, isTrue);
        expect(provisional.stockPreset.id, equals(FilmStockId.classicBw));

        // Trashing unrelated older FRM-0001 must NOT cancel FRM-0002 or delete its journal.
        await ctrl.trashPhotoById(_testFrame1Id);
        expect(_pendingIndexFile(locations).existsSync(), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .any((r) => r.id == _testFrame2Id && r.isDeveloping),
          isTrue,
        );

        // Resuming queue must commit FRM-0002 cleanly.
        ctrl.captureQueue.resume();
        await shotFuture;
        await ctrl.waitForPendingCaptureFlushes();

        final finalState = container.read(filmicStudioControllerProvider);
        expect(finalState.capturedRoll, hasLength(1));
        expect(finalState.capturedRoll.single.id, equals(_testFrame2Id));
        expect(finalState.capturedRoll.single.isDeveloping, isFalse);
        expect(
          finalState.capturedRoll.single.stockPreset.id,
          equals(FilmStockId.classicBw),
        );
        expect(
          finalState.trashedRoll.any((r) => r.id == _testFrame1Id),
          isTrue,
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
      },
    );

    test(
      'P1-1b: explicitly trashing shifted FRM-0002 deletes its pending journal and never resurrects on reopen',
      () async {
        final locations = createTestStorageLocations();
        await _seedOnePersistedFrame(locations, syntheticDngBytes);

        final gatedBlobs = _GatedRestoreAndPendingBlobs(
          openCaptureRollBlobs(locations),
        );
        final mockCam = _EdgeMockCameraService();
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
            captureRollStoreProvider.overrideWithValue(
              CaptureRollStore(blobs: gatedBlobs, bridge: bridge),
            ),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testT1Utc;
        await ctrl.connectLiveCamera();
        ctrl.captureQueue.pause();

        final shotDng = _stageCaptureCacheFile(
          locations,
          'pre_restore_shift_b.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: shotDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        final shotFuture = _unawaitedLogged(ctrl.triggerShutterCapture());
        await gatedBlobs.pendingIndexWritten.future;
        gatedBlobs.rollIndexReadGate.complete();
        await Future<void>.delayed(_testSettleDelay);
        gatedBlobs.pendingIndexWriteRelease.complete();
        await Future<void>.delayed(_testSettleDelay);

        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .any((r) => r.id == _testFrame2Id && r.isDeveloping),
          isTrue,
        );

        await ctrl.trashPhotoById(_testFrame2Id);
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);

        ctrl.captureQueue.resume();
        await shotFuture;
        await ctrl.waitForPendingCaptureFlushes();
        container.dispose();

        final reopen = createTestContainer(locations: locations);
        final reopenCtrl = reopen.read(filmicStudioControllerProvider.notifier);
        await reopenCtrl.waitForPendingCaptureFlushes();
        final reopenedRoll =
            reopen.read(filmicStudioControllerProvider).capturedRoll;
        expect(reopenedRoll, hasLength(1));
        expect(reopenedRoll.single.id, equals(_testFrame1Id));
      },
    );

    test(
      'P1-3: pre-restore pending FRM-0001 (committingFrameId == null) avoids damagedRollEntries & unindexed folder, allocates FRM-0002, and preserves roll/FRM-0001/ untouched',
      () async {
        final sentinelBytes = Uint8List.fromList(
          List<int>.filled(_testSentinelByteCount, _testSentinelByteValue),
        );

        // Case A: FRM-0001 is in damagedRollEntries.
        final damagedLocations = createTestStorageLocations();
        await _seedOnePersistedFrame(damagedLocations, syntheticDngBytes);

        final missingDeveloped = File(
          joinStoragePath(
            joinStoragePath(damagedLocations.rollDir, _testFrame1Id),
            StorageConstants.rollDevelopedFileName,
          ),
        );
        missingDeveloped.deleteSync();
        final preservedNegative = File(
          joinStoragePath(
            joinStoragePath(damagedLocations.rollDir, _testFrame1Id),
            StorageConstants.rollNegativeFileName,
          ),
        )..writeAsBytesSync(sentinelBytes);

        final inputKey = PendingPhotoCaptureIndexCodec.inputBlobKey(
          _testValidJobId,
          0,
          _testDngExt,
        );
        File(joinStoragePath(damagedLocations.rollDir, inputKey))
          ..createSync(recursive: true)
          ..writeAsBytesSync(syntheticDngBytes);
        final entry = _buildEntry(
          bridge: bridge,
          jobId: _testValidJobId,
          frameId: _testFrame1Id,
          inputBlobKeys: <String>[inputKey],
          committingFrameId: null,
        );
        _pendingIndexFile(damagedLocations).writeAsBytesSync(
          PendingPhotoCaptureIndexCodec.encode(
              <PendingPhotoCaptureEntry>[entry]),
        );

        final reportedErrors = <FlutterErrorDetails>[];
        final prevOnError = FlutterError.onError;
        FlutterError.onError = reportedErrors.add;
        try {
          final container = createTestContainer(locations: damagedLocations);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await ctrl.waitForPendingCaptureFlushes();

          final state = container.read(filmicStudioControllerProvider);
          expect(
            state.damagedRollEntries.any((d) => d.id == _testFrame1Id),
            isTrue,
          );
          expect(state.capturedRoll, hasLength(1));
          expect(state.capturedRoll.single.id, equals(_testFrame2Id));
          expect(state.capturedRoll.single.isDeveloping, isFalse);
          expect(preservedNegative.readAsBytesSync(), equals(sentinelBytes));
          expect(_pendingIndexFile(damagedLocations).existsSync(), isFalse);
        } finally {
          FlutterError.onError = prevOnError;
        }

        // Case B: Unindexed roll/FRM-0001/ directory with no roll_index.json.
        final unindexedLocations = createTestStorageLocations();
        final unindexedNegative = File(
          joinStoragePath(
            joinStoragePath(unindexedLocations.rollDir, _testFrame1Id),
            StorageConstants.rollNegativeFileName,
          ),
        )
          ..createSync(recursive: true)
          ..writeAsBytesSync(sentinelBytes);
        File(joinStoragePath(unindexedLocations.rollDir, inputKey))
          ..createSync(recursive: true)
          ..writeAsBytesSync(syntheticDngBytes);
        _pendingIndexFile(unindexedLocations).writeAsBytesSync(
          PendingPhotoCaptureIndexCodec.encode(
              <PendingPhotoCaptureEntry>[entry]),
        );

        final containerB = createTestContainer(locations: unindexedLocations);
        final ctrlB = containerB.read(filmicStudioControllerProvider.notifier);
        await ctrlB.waitForPendingCaptureFlushes();

        final stateB = containerB.read(filmicStudioControllerProvider);
        expect(stateB.capturedRoll, hasLength(1));
        expect(stateB.capturedRoll.single.id, equals(_testFrame2Id));
        expect(unindexedNegative.readAsBytesSync(), equals(sentinelBytes));
      },
    );

    test(
      'P2-1: PendingPhotoCaptureEntry.tryFromJson confines inputBlobKeys under pending_captures/<jobId>/ and rejects colons/drive paths',
      () {
        final validKey = PendingPhotoCaptureIndexCodec.inputBlobKey(
          _testValidJobId,
          0,
          _testDngExt,
        );
        final validEntry = _buildEntry(
          bridge: bridge,
          jobId: _testValidJobId,
          frameId: _testFrame1Id,
          inputBlobKeys: <String>[validKey],
        );
        final validJson = validEntry.toJson();
        expect(PendingPhotoCaptureEntry.tryFromJson(validJson), isNotNull);

        const rejectedKeys = <String>[
          'FRM-0001/negative.dng',
          'pending_captures/$_testOtherJobId/input_0.dng',
          'C:/foo/bar.dng',
          'pending_captures/$_testValidJobId/C:input_0.dng',
          'pending_captures/$_testValidJobId/nested/input_0.dng',
          'pending_captures/$_testValidJobId/../escape.dng',
          'pending_captures/$_testValidJobId/',
          'pending_captures/$_testValidJobId/.',
        ];
        for (final badKey in rejectedKeys) {
          final mutated = <String, Object?>{
            ...validJson,
            'inputBlobKeys': <String>[badKey],
          };
          expect(
            PendingPhotoCaptureEntry.tryFromJson(mutated),
            isNull,
            reason: 'Expected unsafe input key "$badKey" to be rejected',
          );
        }

        final colonJobJson = <String, Object?>{
          ...validJson,
          'jobId': 'C:$_testValidJobId',
        };
        expect(PendingPhotoCaptureEntry.tryFromJson(colonJobJson), isNull);
      },
    );

    test(
      'P2-2: _runWithScopedPendingCubeLut does NOT clobber newly selected .cube LUT or active Film Lab session when recovered photo finishes',
      () async {
        // Case A: User selects LUT Beta while recovered photo using LUT Alpha is mid-develop.
        final locationsA = createTestStorageLocations();
        final recipeIoA = FilmicRecipeIoService(locations: locationsA);
        final lutA = recipeIoA.saveCubeLutToLibrary(
          title: _testLutAlphaTitle,
          dimension: _testLutDimension,
          cubeText: _testLutAlphaCube,
        );
        final lutB = recipeIoA.saveCubeLutToLibrary(
          title: _testLutBetaTitle,
          dimension: _testLutDimension,
          cubeText: _testLutBetaCube,
        );

        final blobKeyA = PendingPhotoCaptureIndexCodec.inputBlobKey(
          _testValidJobId,
          0,
          _testBinExt,
        );
        File(joinStoragePath(locationsA.rollDir, blobKeyA))
          ..createSync(recursive: true)
          ..writeAsBytesSync(syntheticDngBytes);
        final pendingA = _buildEntry(
          bridge: bridge,
          jobId: _testValidJobId,
          frameId: _testFrame1Id,
          storageKind: PendingCaptureStorageKind.rollBlob,
          inputBlobKeys: <String>[blobKeyA],
          savedCubeLutId: lutA.id,
          customLutMixStrength: 1.0,
          isInMemoryTiff: true,
        );
        _pendingIndexFile(locationsA).writeAsBytesSync(
          PendingPhotoCaptureIndexCodec.encode(
            <PendingPhotoCaptureEntry>[pendingA],
          ),
        );

        final spyBridgeA = _SpyLutBridge();
        final gatedWorkerA = _GatedDevelopWorker(
          FilmicCaptureWorker(bridge: spyBridgeA),
        );
        final containerA = createTestContainer(
          locations: locationsA,
          extraOverrides: <Override>[
            filmicBridgeServiceProvider.overrideWithValue(spyBridgeA),
            filmicCaptureWorkerProvider.overrideWithValue(gatedWorkerA),
          ],
        );
        final ctrlA = containerA.read(filmicStudioControllerProvider.notifier);
        await gatedWorkerA.developEntered.future;

        expect(
          spyBridgeA.parsedCubeTexts.last,
          contains(_testLutAlphaTitle),
        );

        // User selects LUT Beta concurrently while recovery is still in-flight.
        await ctrlA.applySavedCubeLut(lutB);
        expect(
          spyBridgeA.parsedCubeTexts.last,
          contains(_testLutBetaTitle),
        );

        gatedWorkerA.developRelease.complete();
        await ctrlA.waitForPendingCaptureFlushes();

        final stateA = containerA.read(filmicStudioControllerProvider);
        expect(stateA.capturedRoll, hasLength(1));
        expect(stateA.capturedRoll.single.isDeveloping, isFalse);
        expect(stateA.activeSavedCubeLutId, equals(lutB.id));
        expect(
          spyBridgeA.parsedCubeTexts.last,
          contains(_testLutBetaTitle),
        );

        // Case B: User enters Film Lab grading an existing photo while recovery is mid-develop.
        final locationsB = createTestStorageLocations();
        await _seedOnePersistedFrame(locationsB, syntheticDngBytes);
        final recipeIoB = FilmicRecipeIoService(locations: locationsB);
        final lutAlphaB = recipeIoB.saveCubeLutToLibrary(
          title: _testLutAlphaTitle,
          dimension: _testLutDimension,
          cubeText: _testLutAlphaCube,
        );

        final blobKeyB = PendingPhotoCaptureIndexCodec.inputBlobKey(
          _testOtherJobId,
          0,
          _testBinExt,
        );
        File(joinStoragePath(locationsB.rollDir, blobKeyB))
          ..createSync(recursive: true)
          ..writeAsBytesSync(syntheticDngBytes);
        final pendingB = _buildEntry(
          bridge: bridge,
          jobId: _testOtherJobId,
          frameId: _testFrame2Id,
          storageKind: PendingCaptureStorageKind.rollBlob,
          inputBlobKeys: <String>[blobKeyB],
          savedCubeLutId: lutAlphaB.id,
          customLutMixStrength: 1.0,
          isInMemoryTiff: true,
          createdAtEpochMs: _testT1Utc.millisecondsSinceEpoch,
        );
        _pendingIndexFile(locationsB).writeAsBytesSync(
          PendingPhotoCaptureIndexCodec.encode(
            <PendingPhotoCaptureEntry>[pendingB],
          ),
        );

        final spyBridgeB = _SpyLutBridge();
        final gatedWorkerB = _GatedDevelopWorker(
          FilmicCaptureWorker(bridge: spyBridgeB),
        );
        final containerB = createTestContainer(
          locations: locationsB,
          extraOverrides: <Override>[
            filmicBridgeServiceProvider.overrideWithValue(spyBridgeB),
            filmicCaptureWorkerProvider.overrideWithValue(gatedWorkerB),
          ],
        );
        final ctrlB = containerB.read(filmicStudioControllerProvider.notifier);
        await gatedWorkerB.developEntered.future;

        ctrlB.selectRollItemById(_testFrame1Id);
        ctrlB.openSelectedPhotoInFilmLab();
        expect(
          containerB
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );
        final lutParseCountInFilmLab = spyBridgeB.parsedCubeTexts.length;

        gatedWorkerB.developRelease.complete();
        await ctrlB.waitForPendingCaptureFlushes();

        final stateB = containerB.read(filmicStudioControllerProvider);
        expect(stateB.filmLabGradesSelectedPhoto, isTrue);
        expect(
          spyBridgeB.parsedCubeTexts.length,
          equals(lutParseCountInFilmLab),
        );
        expect(stateB.capturedRoll, hasLength(2));
      },
    );

    test(
      'P2-3: partial multi-blob staging failure deletes already-written input_0.bin via CaptureRollBlobs.delete on flat-key MemoryCaptureRollBlobs',
      () async {
        final flatBlobs = _FlatMemoryCaptureRollBlobs()
          ..failWriteSuffix = _testInput1BinSuffix;
        final mockCam = _EdgeMockCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
            captureRollStoreProvider.overrideWithValue(
              CaptureRollStore(blobs: flatBlobs, bridge: bridge),
            ),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testT0Utc;
        await ctrl.connectLiveCamera();
        ctrl.selectCaptureMode(CaptureMode.burstStack4x);

        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          negatives: <CapturedNegative>[
            InMemoryNegative(bytes: syntheticDngBytes, kind: NegativeKind.dng),
            InMemoryNegative(bytes: syntheticDngBytes, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        await ctrl.triggerShutterCapture();

        expect(
          flatBlobs.writtenKeys.any((k) => k.endsWith(_testInput0BinSuffix)),
          isTrue,
        );
        expect(
          flatBlobs.deletedKeys.any((k) => k.endsWith(_testInput0BinSuffix)),
          isTrue,
        );
        expect(
          flatBlobs.remainingKeys.where(
            (k) => k.startsWith(
              '${StorageConstants.pendingCapturesSubdir}'
              '${StorageConstants.rollKeySeparator}',
            ),
          ),
          isEmpty,
        );
        expect(
          flatBlobs.remainingKeys.contains(
            StorageConstants.pendingCapturesIndexFileName,
          ),
          isFalse,
        );
      },
    );
  });
}
