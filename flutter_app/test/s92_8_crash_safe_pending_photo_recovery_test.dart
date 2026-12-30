import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/rust/capture/transform.dart' as rust_transform;
import 'package:filmic/src/rust/pipeline/dng/archival.dart'
    show ArchivalDngOutcome;
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/pending_photo_capture_store.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _testCameraId = 'cam_main';
const String _testDeviceMake = 'Generic';
const String _testDeviceModel = 'RecoveryTestRig';
const String _testCfaPattern = 'RGGB';
const int _testSensorWidth = 64;
const int _testSensorHeight = 48;
const int _testPreviewWidth = 16;
const int _testPreviewHeight = 12;
const int _testPreviewChannelCount = 3;
const int _testPreviewLumaByte = 152;
const int _testShutterNs = 2000000;
const double _testShutterSpeedS = 1.0 / 500.0;
const double _testShutterToleranceS = 1e-6;
const int _testIso = 200;
const double _testFocusDistanceM = 2.4;
const double _testGpsLat = 47.3769;
const double _testGpsLon = 8.5417;
const double _testGpsAltM = 408.0;
const double _testGpsTolerance = 1e-4;
const int _testBurstCount = 4;
const int _testDefaultJpegQuality = 88;
const Duration _testQueueSettleDelay = Duration(milliseconds: 25);
const String _testJobPrefix = 'pcap_synthetic_';
const String _testFrame1Id = 'FRM-0001';
const String _testFrame2Id = 'FRM-0002';

final DateTime _testFixedCaptureUtc = DateTime.utc(2026, 6, 15, 14, 22, 33);
final DateTime _testSecondCaptureUtc = DateTime.utc(2026, 6, 15, 14, 22, 41);

final class _RecoveryMockCameraService extends CrossPlatformCameraService {
  final StreamController<CapturedRgbCameraFrame> previewFramesController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  bool streaming = true;
  HardwareCameraPhotoPayload? nextStillPayload;

  @override
  HardwareCameraCapabilities get capabilities => HardwareCameraCapabilities(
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
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      previewFramesController.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => streaming;

  @override
  Future<bool> setZoomFactor(double zoomFactor) async => true;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async => nextStillPayload;

  @override
  void dispose() {
    unawaited(previewFramesController.close());
    super.dispose();
  }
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

Directory _pendingCapturesDir(StorageLocations locations) => Directory(
  joinStoragePath(locations.rollDir, StorageConstants.pendingCapturesSubdir),
);

List<File> _listPendingFiles(StorageLocations locations) {
  final dir = _pendingCapturesDir(locations);
  if (!dir.existsSync()) {
    return const <File>[];
  }
  return dir
      .listSync(recursive: true)
      .whereType<File>()
      .toList(growable: false);
}

List<File> _listExportFiles(StorageLocations locations) {
  final dir = Directory(locations.exportsDir);
  if (!dir.existsSync()) {
    return const <File>[];
  }
  return dir
      .listSync(recursive: true)
      .whereType<File>()
      .toList(growable: false);
}

Future<void> _unawaitedLogged(Future<void> future) =>
    future.catchError((Object err) {
      debugPrint('s92_8_recovery_test observed error: $err');
    });

PendingPhotoCaptureEntry _buildManualPendingEntry({
  required FilmicBridgeService bridge,
  required String jobId,
  required String frameId,
  required FilmStockId stockId,
  required List<String> inputBlobKeys,
  String? committingFrameId,
  int recoveryAttempts = 0,
  int? createdAtEpochMs,
}) {
  final preset = bridge.presetForStock(stockId);
  final recipeJson = bridge.toJson(preset.recipe);
  final epochMs =
      createdAtEpochMs ?? _testFixedCaptureUtc.millisecondsSinceEpoch;
  return PendingPhotoCaptureEntry(
    jobId: jobId,
    frameId: frameId,
    storageKind: PendingCaptureStorageKind.rollFile,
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
    lensFocalMm: 28.0,
    lensApertureF: 2.0,
    cropFactor: 1.0,
    shutterSpeedS: _testShutterSpeedS,
    focusDistanceM: _testFocusDistanceM,
    hasCalibratedFocalLength: true,
    pushPullStop: FilmPushPullStop.boxSpeed,
    capturedAtEpochMs: epochMs,
    utcOffsetMinutes: 0,
    photoFormat: PhotoFileFormat.jpeg,
    photoQuality: _testDefaultJpegQuality,
    cameraMake: _testDeviceMake,
    cameraModel: _testDeviceModel,
    rollExposureAlreadyReserved: false,
    committingFrameId: committingFrameId,
    recoveryAttempts: recoveryAttempts,
    createdAtEpochMs: epochMs,
  );
}

void main() {
  const bridge = FilmicBridgeService();
  late Uint8List syntheticDngBytes;
  late Uint8List syntheticJpegBytes;
  late Uint8List previewRgbBytes;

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
    final developed = bridge.developDngFileBytes(
      dngBytes: syntheticDngBytes,
      recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
      stockId: FilmStockId.chrome64,
      jpegQuality: _testDefaultJpegQuality,
    );
    syntheticJpegBytes = developed.jpegBytes;
    previewRgbBytes = Uint8List.fromList(
      List<int>.filled(
        _testPreviewWidth * _testPreviewHeight * _testPreviewChannelCount,
        _testPreviewLumaByte,
      ),
    );
  });

  group('Track S92.8: Crash-safe durable pending photo capture & recovery', () {
    test(
      '1. single RAW DNG kill-mid-render recovers exact metadata, Deflate DNG, auto-save & cleans journal',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        const expectedGps = GpsCoordinates(
          latitudeDeg: _testGpsLat,
          longitudeDeg: _testGpsLon,
          altitudeM: _testGpsAltM,
        );
        final mockGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(expectedGps),
          permissionGrantedOverride: true,
        );

        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
            gpsLocationOverride(mockGps),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();
        ctrl1.selectFilmStock(FilmStockId.fadedNewsprint);
        ctrl1.setGpsTaggingMode(GpsTaggingMode.on);
        await ctrl1.refreshGpsLocation();

        // Feed one live preview frame to arm PreviewExposureMatch + non-default metered shutter.
        mockCam.previewFramesController.add(
          CapturedRgbCameraFrame(
            width: _testPreviewWidth,
            height: _testPreviewHeight,
            rgbBytes: previewRgbBytes,
            cameraId: _testCameraId,
            activePhysicalCameraId: _testCameraId,
            sensorExposureTimeNs: _testShutterNs,
            sensorIso: _testIso,
          ),
        );
        await Future<void>.delayed(_testQueueSettleDelay);
        expect(
          container1.read(filmicStudioControllerProvider).liveFrame,
          isNotNull,
        );

        final stagedCacheDng = _stageCaptureCacheFile(
          locations,
          'single_raw_kill.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: stagedCacheDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        ctrl1.captureQueue.pause();
        final shotFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);

        // Input moved atomically out of purgeable cache/captures into durable roll/pending_captures/.
        expect(stagedCacheDng.existsSync(), isFalse);
        expect(_pendingIndexFile(locations).existsSync(), isTrue);
        final pendingFilesBeforeKill = _listPendingFiles(locations);
        expect(pendingFilesBeforeKill, hasLength(1));
        expect(pendingFilesBeforeKill.single.path, endsWith('.dng'));

        // Verify journal carries previewExposureMatch & GPS before kill.
        final journalEntries = PendingPhotoCaptureIndexCodec.decode(
          _pendingIndexFile(locations).readAsBytesSync(),
        );
        expect(journalEntries, hasLength(1));
        expect(journalEntries.single.finishing.previewExposureMatch, isNotNull);
        expect(journalEntries.single.finishing.gps, isNotNull);

        // Simulate hard OS kill mid-render by disposing container #1.
        container1.dispose();
        await shotFuture;
        await Future<void>.delayed(Duration.zero);

        // Reopen brand-new container #2 on the exact same StorageLocations.
        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final roll = container2
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(1));
        final recovered = roll.single;
        expect(recovered.isDeveloping, isFalse);
        expect(recovered.stockPreset.id, equals(FilmStockId.fadedNewsprint));
        expect(recovered.capturedAt, equals(_testFixedCaptureUtc));
        expect(recovered.gps, isNotNull);
        expect(
          recovered.gps!.latitudeDeg,
          closeTo(_testGpsLat, _testGpsTolerance),
        );
        expect(
          recovered.gps!.longitudeDeg,
          closeTo(_testGpsLon, _testGpsTolerance),
        );
        expect(
          recovered.shutterSpeedS,
          closeTo(_testShutterSpeedS, _testShutterToleranceS),
        );
        expect(recovered.developed.hasNegative, isTrue);
        expect(recovered.savedJpegLibraryUri, isNotNull);

        final negativeFile = File(
          joinStoragePath(
            locations.rollDir,
            '${recovered.id}/${StorageConstants.rollNegativeFileName}',
          ),
        );
        final developedFile = File(
          joinStoragePath(
            locations.rollDir,
            '${recovered.id}/${StorageConstants.rollDevelopedFileName}',
          ),
        );
        expect(negativeFile.existsSync(), isTrue);
        expect(developedFile.existsSync(), isTrue);

        // Confirm recovered negative.dng was losslessly Deflate-archived by Rust.
        final archivalReport = await bridge.compressDngArchivalLossless(
          path: negativeFile.path,
        );
        expect(
          archivalReport.outcome,
          equals(ArchivalDngOutcome.alreadyCompressed),
        );

        // Auto-saved to system photo library & pending journal completely clean.
        expect(_listExportFiles(locations), isNotEmpty);
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);
      },
    );

    test(
      '2. single JPEG-only hardware fallback kill-mid-render recovers original.jpg + developed.jpg',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();
        ctrl1.selectFilmStock(FilmStockId.classicBw);

        final stagedCacheJpg = _stageCaptureCacheFile(
          locations,
          'jpeg_fallback_kill.jpg',
          syntheticJpegBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareJpegFallback,
          negatives: <CapturedNegative>[
            FileNegative(path: stagedCacheJpg.path, kind: NegativeKind.jpeg),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
          fallbackReason: 'JPEG-only sensor test',
        );

        ctrl1.captureQueue.pause();
        final shotFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);
        expect(stagedCacheJpg.existsSync(), isFalse);
        expect(_pendingIndexFile(locations).existsSync(), isTrue);

        container1.dispose();
        await shotFuture;

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final roll = container2
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(1));
        final recovered = roll.single;
        expect(recovered.isDeveloping, isFalse);
        expect(recovered.stockPreset.id, equals(FilmStockId.classicBw));
        expect(
          recovered.captureTier,
          equals(HardwareCameraCaptureTier.hardwareJpegFallback),
        );
        expect(
          File(
            joinStoragePath(
              locations.rollDir,
              '${recovered.id}/${StorageConstants.rollOriginalJpegFileName}',
            ),
          ).existsSync(),
          isTrue,
        );
        expect(
          File(
            joinStoragePath(
              locations.rollDir,
              '${recovered.id}/${StorageConstants.rollDevelopedFileName}',
            ),
          ).existsSync(),
          isTrue,
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);
      },
    );

    test(
      '3. 4x burst RAW stack kill-mid-render preserves all 4 DNGs, merges & cleans up on reopen',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();
        ctrl1.selectCaptureMode(CaptureMode.burstStack4x);

        final burstCacheFiles = <File>[
          for (var i = 0; i < _testBurstCount; i++)
            _stageCaptureCacheFile(
              locations,
              'burst_kill_$i.dng',
              syntheticDngBytes,
            ),
        ];
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          negatives: <CapturedNegative>[
            for (final f in burstCacheFiles)
              FileNegative(path: f.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        ctrl1.captureQueue.pause();
        final shotFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);
        for (final f in burstCacheFiles) {
          expect(f.existsSync(), isFalse);
        }
        expect(_listPendingFiles(locations), hasLength(_testBurstCount));

        container1.dispose();
        await shotFuture;

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final roll = container2
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(1));
        expect(roll.single.isDeveloping, isFalse);
        expect(roll.single.captureMode, equals(CaptureMode.burstStack4x));
        expect(roll.single.developed.hasNegative, isTrue);
        expect(
          File(
            joinStoragePath(
              locations.rollDir,
              '${roll.single.id}/${StorageConstants.rollNegativeFileName}',
            ),
          ).existsSync(),
          isTrue,
        );
        expect(
          File(
            joinStoragePath(
              locations.rollDir,
              '${roll.single.id}/${StorageConstants.rollDevelopedFileName}',
            ),
          ).existsSync(),
          isTrue,
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);
      },
    );

    test(
      '4. rapid 2-shot FIFO kill-twice-reopen-third-time recovers both shots with zero duplicates',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        var clock = _testFixedCaptureUtc;

        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => clock;
        await ctrl1.connectLiveCamera();
        ctrl1.captureQueue.pause();

        final shot1Dng = _stageCaptureCacheFile(
          locations,
          'fifo_shot1.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: shot1Dng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );
        ctrl1.selectFilmStock(FilmStockId.chrome64);
        final shot1Future = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);

        clock = _testSecondCaptureUtc;
        final shot2Dng = _stageCaptureCacheFile(
          locations,
          'fifo_shot2.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: shot2Dng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );
        ctrl1.selectFilmStock(FilmStockId.fadedNewsprint);
        final shot2Future = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);

        // Kill #1 while both shots are queued.
        container1.dispose();
        await Future.wait<void>(<Future<void>>[shot1Future, shot2Future]);

        // Reopen #2 with queue paused, then kill #2 before development runs!
        final pausedQueue2 = CaptureQueueService()..pause();
        final container2 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            captureQueueServiceProvider.overrideWithValue(pausedQueue2),
          ],
        );
        container2.read(filmicStudioControllerProvider.notifier);
        await Future<void>.delayed(_testQueueSettleDelay);
        expect(
          container2.read(filmicStudioControllerProvider).capturedRoll,
          hasLength(2),
        );
        container2.dispose();
        await Future<void>.delayed(Duration.zero);

        // Both journal entries still intact after second kill.
        final survivingEntries = PendingPhotoCaptureIndexCodec.decode(
          _pendingIndexFile(locations).readAsBytesSync(),
        );
        expect(survivingEntries, hasLength(2));

        // Reopen #3 unpaused -> both shots finish cleanly with distinct IDs, zero duplicates.
        final container3 = createTestContainer(locations: locations);
        final ctrl3 = container3.read(filmicStudioControllerProvider.notifier);
        await ctrl3.waitForPendingCaptureFlushes();

        final finalRoll = container3
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(finalRoll, hasLength(2));
        expect(finalRoll.every((r) => !r.isDeveloping), isTrue);
        final byId = <String, CapturedFrameRecord>{
          for (final r in finalRoll) r.id: r,
        };
        expect(byId.keys, containsAll(<String>[_testFrame1Id, _testFrame2Id]));
        expect(
          byId[_testFrame1Id]!.stockPreset.id,
          equals(FilmStockId.chrome64),
        );
        expect(
          byId[_testFrame2Id]!.stockPreset.id,
          equals(FilmStockId.fadedNewsprint),
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);
      },
    );

    test(
      '5. kill mid-commit window (DNG moved into roll/FRM-0001/negative.dng before roll_index.json write) recovers cleanly',
      () async {
        final locations = createTestStorageLocations();
        const jobId = '${_testJobPrefix}mid_commit';
        final movedNegative =
            File(
                joinStoragePath(
                  locations.rollDir,
                  '$_testFrame1Id/${StorageConstants.rollNegativeFileName}',
                ),
              )
              ..createSync(recursive: true)
              ..writeAsBytesSync(syntheticDngBytes);
        expect(movedNegative.existsSync(), isTrue);

        final entry = _buildManualPendingEntry(
          bridge: bridge,
          jobId: jobId,
          frameId: _testFrame1Id,
          stockId: FilmStockId.fadedNewsprint,
          inputBlobKeys: <String>[
            PendingPhotoCaptureIndexCodec.inputBlobKey(jobId, 0, 'dng'),
          ],
          committingFrameId: _testFrame1Id,
        );
        _pendingIndexFile(locations)
          ..createSync(recursive: true)
          ..writeAsBytesSync(
            PendingPhotoCaptureIndexCodec.encode(<PendingPhotoCaptureEntry>[
              entry,
            ]),
          );

        final container = createTestContainer(locations: locations);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.waitForPendingCaptureFlushes();

        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(1));
        expect(roll.single.id, equals(_testFrame1Id));
        expect(roll.single.isDeveloping, isFalse);
        expect(roll.single.stockPreset.id, equals(FilmStockId.fadedNewsprint));
        expect(roll.single.developed.hasNegative, isTrue);
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
      },
    );

    test(
      '6. kill post-roll_index commit pre-auto-save produces ZERO duplicate and finishes library auto-save',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();

        final stagedDng = _stageCaptureCacheFile(
          locations,
          'post_commit_autosave.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: stagedDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );
        await ctrl1.triggerShutterCapture();
        await ctrl1.waitForPendingCaptureFlushes();
        container1.dispose();

        // Simulate a kill right after roll_index.json wrote FRM-0001 and BEFORE
        // system-library auto-save completed: clear savedLibraryUri in roll_index.json,
        // empty exportsDir, and leave the WAL entry with committingFrameId = FRM-0001.
        final rollIndexFile = File(
          joinStoragePath(
            locations.rollDir,
            StorageConstants.rollIndexFileName,
          ),
        );
        final decodedIndex =
            jsonDecode(rollIndexFile.readAsStringSync())
                as Map<String, Object?>;
        final frames = (decodedIndex['frames']! as List<Object?>)
            .cast<Map<String, Object?>>();
        frames.single
          ..remove('savedLibraryUri')
          ..remove('savedJpegLibraryUri')
          ..remove('savedDngLibraryUri')
          ..remove('savedPhotosLibraryUri');
        rollIndexFile.writeAsStringSync(jsonEncode(decodedIndex));
        for (final exported in _listExportFiles(locations)) {
          exported.deleteSync();
        }
        expect(_listExportFiles(locations), isEmpty);

        const jobId = '${_testJobPrefix}post_commit';
        final entry = _buildManualPendingEntry(
          bridge: bridge,
          jobId: jobId,
          frameId: _testFrame1Id,
          stockId: FilmStockId.chrome64,
          inputBlobKeys: <String>[
            PendingPhotoCaptureIndexCodec.inputBlobKey(jobId, 0, 'dng'),
          ],
          committingFrameId: _testFrame1Id,
        );
        _pendingIndexFile(locations)
          ..createSync(recursive: true)
          ..writeAsBytesSync(
            PendingPhotoCaptureIndexCodec.encode(<PendingPhotoCaptureEntry>[
              entry,
            ]),
          );

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final roll = container2
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(1));
        expect(roll.single.id, equals(_testFrame1Id));
        expect(roll.single.savedJpegLibraryUri, isNotNull);
        expect(_listExportFiles(locations), isNotEmpty);
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
      },
    );

    test(
      '7. pre-restore frame ID collision (pending FRM-0001 with committingFrameId == null) allocates FRM-0002',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();
        ctrl1.selectFilmStock(FilmStockId.chrome64);

        final existingDng = _stageCaptureCacheFile(
          locations,
          'existing_frm1.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: existingDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );
        await ctrl1.triggerShutterCapture();
        await ctrl1.waitForPendingCaptureFlushes();
        container1.dispose();

        // Inject a pre-restore journal entry claiming frameId = FRM-0001 (committingFrameId = null).
        const jobId = '${_testJobPrefix}collide';
        final inputKey = PendingPhotoCaptureIndexCodec.inputBlobKey(
          jobId,
          0,
          'dng',
        );
        File(joinStoragePath(locations.rollDir, inputKey))
          ..createSync(recursive: true)
          ..writeAsBytesSync(syntheticDngBytes);
        final collidingEntry = _buildManualPendingEntry(
          bridge: bridge,
          jobId: jobId,
          frameId: _testFrame1Id,
          stockId: FilmStockId.classicBw,
          inputBlobKeys: <String>[inputKey],
          committingFrameId: null,
          createdAtEpochMs: _testSecondCaptureUtc.millisecondsSinceEpoch,
        );
        _pendingIndexFile(locations).writeAsBytesSync(
          PendingPhotoCaptureIndexCodec.encode(<PendingPhotoCaptureEntry>[
            collidingEntry,
          ]),
        );

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final roll = container2
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(2));
        final byId = <String, CapturedFrameRecord>{
          for (final r in roll) r.id: r,
        };
        expect(byId.keys, containsAll(<String>[_testFrame1Id, _testFrame2Id]));
        expect(
          byId[_testFrame1Id]!.stockPreset.id,
          equals(FilmStockId.chrome64),
        );
        expect(
          byId[_testFrame2Id]!.stockPreset.id,
          equals(FilmStockId.classicBw),
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
      },
    );

    test(
      '8. active 36-exposure Film Roll kill-mid-render does NOT double-increment exposuresTaken on reopen',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();
        await ctrl1.loadFilmRoll(capacity: FilmRollCapacity.exp36);
        expect(
          container1
              .read(filmicStudioControllerProvider)
              .filmRollSession
              .exposuresTaken,
          equals(0),
        );

        final rollDng = _stageCaptureCacheFile(
          locations,
          'film_roll_kill.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: rollDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        ctrl1.captureQueue.pause();
        final shotFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);
        expect(
          container1
              .read(filmicStudioControllerProvider)
              .filmRollSession
              .exposuresTaken,
          equals(1),
        );

        container1.dispose();
        await shotFuture;

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final state2 = container2.read(filmicStudioControllerProvider);
        expect(state2.capturedRoll, hasLength(1));
        expect(state2.capturedRoll.single.rollNumber, equals(1));
        expect(state2.capturedRoll.single.rollFrameNumber, equals(1));
        expect(state2.filmRollSession.exposuresTaken, equals(1));
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
      },
    );

    test(
      '9. explicit user Cancel (trashPhotoById while developing) deletes journal and NEVER resurrects on reopen',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.connectLiveCamera();

        final cancelDng = _stageCaptureCacheFile(
          locations,
          'explicit_cancel.dng',
          syntheticDngBytes,
        );
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: cancelDng.path, kind: NegativeKind.dng),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );

        ctrl1.captureQueue.pause();
        final shotFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);
        expect(_pendingIndexFile(locations).existsSync(), isTrue);

        final queuedId = container1
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .single
            .id;
        await ctrl1.trashPhotoById(queuedId);
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);

        container1.dispose();
        await shotFuture;

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        expect(
          container2.read(filmicStudioControllerProvider).capturedRoll,
          isEmpty,
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
      },
    );

    test(
      '10. in-memory / Web InMemoryNegative RAW + JPEG kill-mid-render persist blobs and recover on reopen',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _RecoveryMockCameraService();
        var clock = _testFixedCaptureUtc;

        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => clock;
        await ctrl1.connectLiveCamera();
        ctrl1.captureQueue.pause();

        // Shot 1: InMemoryNegative RAW DNG.
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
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
        final rawFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);

        // Shot 2: InMemoryNegative JPEG fallback.
        clock = _testSecondCaptureUtc;
        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareJpegFallback,
          negatives: <CapturedNegative>[
            InMemoryNegative(
              bytes: syntheticJpegBytes,
              kind: NegativeKind.jpeg,
            ),
          ],
          width: _testSensorWidth,
          height: _testSensorHeight,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: _testDeviceMake,
          deviceModel: _testDeviceModel,
          cameraId: _testCameraId,
        );
        final jpgFuture = _unawaitedLogged(ctrl1.triggerShutterCapture());
        await Future<void>.delayed(_testQueueSettleDelay);

        final blobFiles = _listPendingFiles(locations);
        expect(blobFiles, hasLength(2));
        expect(blobFiles.every((f) => f.path.endsWith('.bin')), isTrue);

        container1.dispose();
        await Future.wait<void>(<Future<void>>[rawFuture, jpgFuture]);

        final container2 = createTestContainer(locations: locations);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await ctrl2.waitForPendingCaptureFlushes();

        final roll = container2
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll, hasLength(2));
        expect(roll.every((r) => !r.isDeveloping), isTrue);
        expect(
          roll.where(
            (r) => r.captureTier == HardwareCameraCaptureTier.hardwareRaw16Dng,
          ),
          hasLength(1),
        );
        expect(
          roll.where(
            (r) =>
                r.captureTier == HardwareCameraCaptureTier.hardwareJpegFallback,
          ),
          hasLength(1),
        );
        expect(_pendingIndexFile(locations).existsSync(), isFalse);
        expect(_listPendingFiles(locations), isEmpty);
      },
    );

    test(
      '11. crash-loop guard stops retrying at maxPendingCaptureRecoveryAttempts, surfaces DamagedRollEntry & preserves raw negative',
      () async {
        final locations = createTestStorageLocations();
        const jobId = '${_testJobPrefix}crash_loop';
        final inputKey = PendingPhotoCaptureIndexCodec.inputBlobKey(
          jobId,
          0,
          'dng',
        );
        final preservedDng = File(joinStoragePath(locations.rollDir, inputKey))
          ..createSync(recursive: true)
          ..writeAsBytesSync(syntheticDngBytes);

        final exhaustedEntry = _buildManualPendingEntry(
          bridge: bridge,
          jobId: jobId,
          frameId: _testFrame1Id,
          stockId: FilmStockId.chrome64,
          inputBlobKeys: <String>[inputKey],
          recoveryAttempts: StorageConstants.maxPendingCaptureRecoveryAttempts,
        );
        _pendingIndexFile(locations)
          ..createSync(recursive: true)
          ..writeAsBytesSync(
            PendingPhotoCaptureIndexCodec.encode(<PendingPhotoCaptureEntry>[
              exhaustedEntry,
            ]),
          );

        final reportedErrors = <FlutterErrorDetails>[];
        final prevOnError = FlutterError.onError;
        FlutterError.onError = reportedErrors.add;
        try {
          final container = createTestContainer(locations: locations);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await ctrl.waitForPendingCaptureFlushes();

          final state = container.read(filmicStudioControllerProvider);
          expect(state.capturedRoll, isEmpty);
          expect(state.damagedRollEntries, hasLength(1));
          expect(
            state.damagedRollEntries.single.kind,
            equals(RollDamageKind.pendingCaptureFailed),
          );
          expect(state.damagedRollEntries.single.detail, contains(jobId));
          expect(preservedDng.existsSync(), isTrue);
          expect(preservedDng.lengthSync(), equals(syntheticDngBytes.length));
          expect(_pendingIndexFile(locations).existsSync(), isTrue);
        } finally {
          FlutterError.onError = prevOnError;
        }
      },
    );
  });
}
