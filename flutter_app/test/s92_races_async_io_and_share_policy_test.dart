import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/core/utils/photo_metadata_stripper.dart';
import 'package:filmic/src/features/scopes/rgb_parade_painter.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/media_metadata_scrubber.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _zurichLat = 47.3769;
const double _zurichLon = 8.5417;
const double _zurichAlt = 408.0;
const double _tokyoLat = 35.6762;
const double _tokyoLon = 139.6503;
const double _coordTolerance = 1e-3;
const Size _phoneViewport = Size(390.0, 844.0);
const Size _fractionalParadeSize = Size(317.3, 96.0);
const int _paradeLaneCount = 3;
const int _paradeColsPerChannel = 64;
const int _paradeDensityRows = 32;
const double _paradeExpectedOverlapPx = 0.6;
const double _paradeOverlapTolerance = 1e-6;
const String _firstCaption = 'First FIFO Caption';
const String _stagedShareFileName = 's92_async_share_test.jpg';
const String _jpegMimeType = 'image/jpeg';

final GpsCoordinates _zurichCoords = GpsCoordinates(
  latitudeDeg: _zurichLat,
  longitudeDeg: _zurichLon,
  altitudeM: _zurichAlt,
  timestampUtcUnixS: BigInt.from(1728100000),
);

final GpsCoordinates _tokyoCoords = GpsCoordinates(
  latitudeDeg: _tokyoLat,
  longitudeDeg: _tokyoLon,
  altitudeM: 40.0,
  timestampUtcUnixS: BigInt.from(1728100500),
);

/// Controllable GPS service allowing tests to hold `requestLocationPermission`
/// or `queryCurrentLocation` behind explicit `Completer`s to verify race safety.
final class _ControllableGpsService implements GpsLocationService {
  _ControllableGpsService({
    GpsLocationSnapshot initial = const GpsLocationSnapshot.off(),
  }) : _current = initial {
    _controller = StreamController<GpsLocationSnapshot>.broadcast(
      onListen: () {
        isListening = true;
        listenCount += 1;
      },
      onCancel: () {
        isListening = false;
        cancelCount += 1;
      },
    );
  }

  GpsLocationSnapshot _current;
  final List<Completer<GpsPermissionOutcome>> permissionQueue =
      <Completer<GpsPermissionOutcome>>[];
  final List<Completer<GpsLocationSnapshot>> queryQueue =
      <Completer<GpsLocationSnapshot>>[];
  bool holdPermissionRequests = false;
  bool holdQueryRequests = false;
  GpsPermissionOutcome defaultPermissionOutcome = GpsPermissionOutcome.granted;
  bool isListening = false;
  int listenCount = 0;
  int cancelCount = 0;
  late final StreamController<GpsLocationSnapshot> _controller;

  void setCurrent(GpsLocationSnapshot next) {
    _current = next;
  }

  void emit(GpsLocationSnapshot next) {
    _current = next;
    if (!_controller.isClosed) {
      _controller.add(next);
    }
  }

  @override
  Future<GpsPermissionOutcome> requestLocationPermission() {
    if (holdPermissionRequests) {
      final c = Completer<GpsPermissionOutcome>();
      permissionQueue.add(c);
      return c.future;
    }
    return Future<GpsPermissionOutcome>.value(defaultPermissionOutcome);
  }

  @override
  Future<GpsLocationSnapshot> queryCurrentLocation() {
    if (holdQueryRequests) {
      final c = Completer<GpsLocationSnapshot>();
      queryQueue.add(c);
      return c.future;
    }
    return Future<GpsLocationSnapshot>.value(_current);
  }

  @override
  Stream<GpsLocationSnapshot> get locationStream => _controller.stream;

  @override
  void dispose() {
    _controller.close();
  }
}

/// Wraps a real [CaptureRollBlobs] to gate a chosen write behind a [Completer]
/// and record strict start/end ordering of `developed.jpg` disk writes.
final class _GatedDevelopedWriteBlobs implements CaptureRollBlobs {
  _GatedDevelopedWriteBlobs(this._inner);

  final CaptureRollBlobs _inner;
  bool gateNextDevelopedWrite = false;
  Completer<void>? firstWriteStarted;
  Completer<void>? firstWriteRelease;
  final List<String> events = <String>[];
  int _trackedWriteSeq = 0;

  bool _isDevelopedPhotoKey(String key) =>
      key.endsWith('/${StorageConstants.rollDevelopedFileName}');

  @override
  Future<void> write(String key, Uint8List bytes) async {
    if (_isDevelopedPhotoKey(key) &&
        (gateNextDevelopedWrite || _trackedWriteSeq > 0)) {
      final seq = ++_trackedWriteSeq;
      events.add('start_$seq');
      if (seq == 1 && gateNextDevelopedWrite) {
        gateNextDevelopedWrite = false;
        firstWriteStarted?.complete();
        await firstWriteRelease?.future;
      }
      await _inner.write(key, bytes);
      events.add('end_$seq');
      return;
    }
    await _inner.write(key, bytes);
  }

  @override
  Future<Uint8List?> read(String key) => _inner.read(key);

  @override
  Future<bool> exists(String key) => _inner.exists(key);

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

Future<void> _pumpMicrotasks([int count = 6]) async {
  for (var i = 0; i < count; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S92 Darkroom one-shot GPS & lifecycle concurrency race safety', () {
    test(
      'switching selected Darkroom item during applyCurrentDeviceGpsToSelectedItem returns false and never stamps the wrong item',
      () async {
        final gps = _ControllableGpsService(
          initial: GpsLocationSnapshot.locked(_zurichCoords),
        );
        final container = createTestContainer(
          extraOverrides: <Override>[gpsLocationOverride(gps)],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.setGpsTaggingMode(GpsTaggingMode.off);

        await ctrl.triggerShutterCapture();
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();

        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll.length, 2);
        ctrl.selectCapturedFrame(0);
        final firstSelectedId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;

        gps.holdPermissionRequests = true;
        final applyFuture = ctrl.applyCurrentDeviceGpsToSelectedItem();
        await _pumpMicrotasks();
        expect(gps.permissionQueue, hasLength(1));

        // Switch to the second photo while permission prompt is in flight.
        ctrl.selectCapturedFrame(1);
        final secondSelectedId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;
        expect(secondSelectedId, isNot(firstSelectedId));

        gps.permissionQueue.removeAt(0).complete(GpsPermissionOutcome.granted);
        expect(await applyFuture, isFalse);

        final updatedRoll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        for (final frame in updatedRoll) {
          expect(frame.gps, isNull);
        }
      },
    );

    test(
      'double-tapping applyCurrentDeviceGpsToSelectedItem invalidates the older epoch and keeps only the newest fix',
      () async {
        final gps = _ControllableGpsService(
          initial: const GpsLocationSnapshot.acquiring(),
        );
        final container = createTestContainer(
          extraOverrides: <Override>[gpsLocationOverride(gps)],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.setGpsTaggingMode(GpsTaggingMode.off);

        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();

        // Hold queryCurrentLocation so tap #1 resolves AFTER tap #2 with older coordinates.
        gps.holdQueryRequests = true;
        final firstTap = ctrl.applyCurrentDeviceGpsToSelectedItem();
        await _pumpMicrotasks();
        expect(gps.queryQueue, hasLength(1));

        final secondTap = ctrl.applyCurrentDeviceGpsToSelectedItem();
        await _pumpMicrotasks();
        expect(gps.queryQueue, hasLength(2));

        // Newer tap (#2) gets Zurich; older tap (#1) completes later with Tokyo.
        gps.queryQueue[1].complete(GpsLocationSnapshot.locked(_zurichCoords));
        expect(await secondTap, isTrue);

        gps.queryQueue[0].complete(GpsLocationSnapshot.locked(_tokyoCoords));
        expect(await firstTap, isFalse);

        final appliedGps = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .gps;
        expect(appliedGps, isNotNull);
        expect(appliedGps!.latitudeDeg, closeTo(_zurichLat, _coordTolerance));
        expect(appliedGps.longitudeDeg, closeTo(_zurichLon, _coordTolerance));

        // Also verify double-tap during one-shot warmup stream cancels the first wait cleanly.
        gps
          ..holdQueryRequests = false
          ..setCurrent(const GpsLocationSnapshot.acquiring());
        final waitTap1 = ctrl.applyCurrentDeviceGpsToSelectedItem(
          coldFixTimeout: const Duration(seconds: 5),
        );
        await _pumpMicrotasks();
        expect(gps.isListening, isTrue);

        final waitTap2 = ctrl.applyCurrentDeviceGpsToSelectedItem(
          coldFixTimeout: const Duration(seconds: 5),
        );
        expect(await waitTap1, isFalse);
        await _pumpMicrotasks();
        expect(gps.isListening, isTrue);

        gps.emit(GpsLocationSnapshot.locked(_tokyoCoords));
        expect(await waitTap2, isTrue);
        expect(gps.isListening, isFalse);
      },
    );

    test(
      'toggling GPS off or backgrounding while requestLocationPermission is pending never re-enables tracking',
      () async {
        final gps = _ControllableGpsService(
          initial: GpsLocationSnapshot.locked(_zurichCoords),
        );
        final container = createTestContainer(
          extraOverrides: <Override>[gpsLocationOverride(gps)],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        // 1. Toggle ON -> hold permission -> toggle OFF -> stale grant resolves.
        gps.holdPermissionRequests = true;
        ctrl.setGpsTaggingMode(GpsTaggingMode.on);
        await _pumpMicrotasks();
        expect(gps.permissionQueue, hasLength(1));

        ctrl.setGpsTaggingMode(GpsTaggingMode.off);
        gps.permissionQueue.removeAt(0).complete(GpsPermissionOutcome.granted);
        await _pumpMicrotasks();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.gpsTaggingMode, GpsTaggingMode.off);
        expect(state.gpsFixStatus, GpsFixStatus.off);
        expect(gps.isListening, isFalse);

        // 2. Toggle ON -> background app -> stale grant resolves while paused -> no listener!
        ctrl.setGpsTaggingMode(GpsTaggingMode.on);
        await _pumpMicrotasks();
        expect(gps.permissionQueue, hasLength(1));

        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        gps.permissionQueue.removeAt(0).complete(GpsPermissionOutcome.granted);
        await _pumpMicrotasks();
        expect(gps.isListening, isFalse);

        // Resuming after grant restores tracking cleanly.
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await _pumpMicrotasks();
        expect(gps.isListening, isTrue);

        // 3. Toggle ON -> pause -> resume while permission STILL pending -> does NOT listen early.
        ctrl.setGpsTaggingMode(GpsTaggingMode.off);
        expect(gps.isListening, isFalse);
        ctrl.setGpsTaggingMode(GpsTaggingMode.on);
        await _pumpMicrotasks();
        expect(gps.permissionQueue, hasLength(1));

        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await _pumpMicrotasks();
        expect(gps.isListening, isFalse);

        // Deny permission -> pause -> resume while still denied MUST NOT subscribe.
        gps.setCurrent(const GpsLocationSnapshot.denied('Declined'));
        gps.permissionQueue.removeAt(0).complete(GpsPermissionOutcome.denied);
        await _pumpMicrotasks();
        state = container.read(filmicStudioControllerProvider);
        expect(state.gpsFixStatus, GpsFixStatus.denied);
        expect(gps.isListening, isFalse);

        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await _pumpMicrotasks();
        expect(gps.isListening, isFalse);
        expect(
          container.read(filmicStudioControllerProvider).gpsFixStatus,
          GpsFixStatus.denied,
        );

        // Granting permission in OS Settings -> resume picks it up passively without re-prompting.
        final queuedBeforeResume = gps.permissionQueue.length;
        gps.setCurrent(GpsLocationSnapshot.locked(_zurichCoords));
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        ctrl.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await _pumpMicrotasks();
        expect(gps.permissionQueue.length, queuedBeforeResume);
        expect(gps.isListening, isTrue);
        expect(
          container.read(filmicStudioControllerProvider).gpsFixStatus,
          GpsFixStatus.locked,
        );
      },
    );

    test(
      'rapid back-to-back photo metadata edits serialize disk persistence strictly FIFO per frame',
      () async {
        final locations = createTestStorageLocations();
        final gatedBlobs = _GatedDevelopedWriteBlobs(
          openCaptureRollBlobs(locations),
        );
        final store = CaptureRollStore(
          blobs: gatedBlobs,
          bridge: const FilmicBridgeService(),
        );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            captureRollStoreProvider.overrideWithValue(store),
          ],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.setGpsTaggingMode(GpsTaggingMode.off);

        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
        final frameId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;

        gatedBlobs
          ..gateNextDevelopedWrite = true
          ..firstWriteStarted = Completer<void>()
          ..firstWriteRelease = Completer<void>();

        // Fire caption edit immediately followed by GPS edit without awaiting the first.
        final captionFuture = ctrl.updateSelectedRollItemCaption(_firstCaption);
        final gpsFuture = ctrl.updateSelectedRollItemLocation(_zurichCoords);

        await gatedBlobs.firstWriteStarted!.future;
        await _pumpMicrotasks();

        // Second write MUST NOT have started while the first write is still in flight.
        expect(gatedBlobs.events, equals(const <String>['start_1']));

        gatedBlobs.firstWriteRelease!.complete();
        expect(await captionFuture, isTrue);
        expect(await gpsFuture, isTrue);

        expect(
          gatedBlobs.events,
          equals(const <String>['start_1', 'end_1', 'start_2', 'end_2']),
        );

        final jpegFile = File(
          joinStoragePath(
            joinStoragePath(locations.rollDir, frameId),
            StorageConstants.rollDevelopedFileName,
          ),
        );
        final diskBytes = jpegFile.readAsBytesSync();
        expect(
          const FilmicBridgeService().extractPhotoUserCaption(diskBytes),
          equals(_firstCaption),
        );
        final parsed = FmcExifParser.parse(diskBytes);
        expect(parsed.gps, isNotNull);
        expect(parsed.gps!.latitudeDeg, closeTo(_zurichLat, _coordTolerance));
        expect(parsed.gps!.longitudeDeg, closeTo(_zurichLon, _coordTolerance));
      },
    );
  });

  group('S92 Async disk I/O worker isolate offload', () {
    test(
      'listSavedFilmicRecipesAsync, stageShareFileAsync, exportCaptureBundleAsync, and exportRawNegativeAsync run on real worker isolate',
      () async {
        final locations = createTestStorageLocations();
        final recipeIo = FilmicRecipeIoService(locations: locations);
        const bridge = FilmicBridgeService();
        final chromePreset = bridge.presetForStock(FilmStockId.chrome64);
        final cinePreset = bridge.presetForStock(FilmStockId.tungsten800T);

        debugForceAsyncRecipeIoForTesting = true;
        addTearDown(() {
          debugForceAsyncRecipeIoForTesting = false;
        });

        await recipeIo.saveRecipeToFilmicFileAsync(
          recipe: chromePreset.recipe,
          serializedFilmicJson: bridge.toJson(chromePreset.recipe),
        );
        await recipeIo.saveRecipeToFilmicFileAsync(
          recipe: cinePreset.recipe,
          serializedFilmicJson: bridge.toJson(cinePreset.recipe),
        );

        final listed = await recipeIo.listSavedFilmicRecipesAsync(
          bridge.fromJson,
        );
        expect(listed.length, equals(2));
        expect(
          listed.map((e) => e.recipe.name),
          containsAll(<String>[
            chromePreset.recipe.name,
            cinePreset.recipe.name,
          ]),
        );

        final jpegBytes = Uint8List.fromList(const <int>[
          0xFF,
          0xD8,
          0xFF,
          0xE0,
          0x00,
          0x02,
          0xFF,
          0xD9,
        ]);
        final originalBytes = Uint8List.fromList(const <int>[
          0xFF,
          0xD8,
          0xFF,
          0xE0,
          0x00,
          0x03,
          0xFF,
          0xD9,
        ]);
        final dngBytes = Uint8List.fromList(const <int>[
          0x49,
          0x49,
          0x2A,
          0x00,
          0x08,
          0x00,
          0x00,
          0x00,
        ]);

        final stagedPath = await recipeIo.stageShareFileAsync(
          fileName: _stagedShareFileName,
          mimeType: _jpegMimeType,
          bytes: jpegBytes,
        );
        addTearDown(
          () => MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedPath),
        );
        expect(File(stagedPath).existsSync(), isTrue);
        expect(File(stagedPath).readAsBytesSync(), equals(jpegBytes));

        final bundle = await recipeIo.exportCaptureBundleAsync(
          frameId: 'FMC_20261204_120000',
          jpegBytes: jpegBytes,
          serializedFilmicJson: bridge.toJson(chromePreset.recipe),
          dngBytes: dngBytes,
          originalJpegBytes: originalBytes,
        );
        expect(File(bundle.jpgPath).readAsBytesSync(), equals(jpegBytes));
        expect(
          File(bundle.originalJpgPath!).readAsBytesSync(),
          equals(originalBytes),
        );
        expect(File(bundle.dngPath!).readAsBytesSync(), equals(dngBytes));
        expect(File(bundle.filmicSidecarPath).existsSync(), isTrue);

        final rawPath = await recipeIo.exportRawNegativeAsync(
          frameId: 'FMC_20261204_120001',
          dngBytes: dngBytes,
        );
        expect(File(rawPath).readAsBytesSync(), equals(dngBytes));
      },
    );
  });

  group('S92 3-way ShareMetadataPolicy persistence, hooks, and Settings UI', () {
    test(
      'round-trips all 3 ShareMetadataPolicy values and migrates legacy stripMetadataOnShare bools',
      () {
        for (final policy in ShareMetadataPolicy.values) {
          final saved = PersistedStudioSettings(shareMetadataPolicy: policy);
          final encoded = saved.toJson();
          expect(
            encoded[StorageConstants.shareMetadataPolicyKey],
            equals(policy.name),
          );
          expect(
            encoded.containsKey(StorageConstants.legacyStripMetadataOnShareKey),
            isFalse,
          );
          final decoded = PersistedStudioSettings.fromJson(
            jsonDecode(jsonEncode(encoded)) as Map<String, Object?>,
          );
          expect(decoded.shareMetadataPolicy, equals(policy));
        }

        final migratedTrue = PersistedStudioSettings.fromJson(
          const <String, Object?>{
            StorageConstants.legacyStripMetadataOnShareKey: true,
          },
        );
        expect(migratedTrue.shareMetadataPolicy, ShareMetadataPolicy.stripAll);

        final migratedFalse = PersistedStudioSettings.fromJson(
          const <String, Object?>{
            StorageConstants.legacyStripMetadataOnShareKey: false,
          },
        );
        expect(migratedFalse.shareMetadataPolicy, ShareMetadataPolicy.keepAll);

        // Canonical shareMetadataPolicy takes precedence over legacy key if both exist.
        final canonicalWins =
            PersistedStudioSettings.fromJson(<String, Object?>{
              StorageConstants.shareMetadataPolicyKey:
                  ShareMetadataPolicy.stripLocationOnly.name,
              StorageConstants.legacyStripMetadataOnShareKey: true,
            });
        expect(
          canonicalWins.shareMetadataPolicy,
          ShareMetadataPolicy.stripLocationOnly,
        );
      },
    );

    test(
      'clearSelectedRollItemLocation invokes video location-only disk scrub hook on VideoRollItem',
      () async {
        final tmpDir = Directory.systemTemp.createTempSync('filmic_s92_vid_');
        addTearDown(() => tmpDir.deleteSync(recursive: true));
        final videoFile = File(joinStoragePath(tmpDir.path, 'clip.mp4'))
          ..writeAsBytesSync(
            Uint8List.fromList(const <int>[
              0x00,
              0x00,
              0x00,
              0x18,
              0x66,
              0x74,
              0x79,
              0x70,
            ]),
          );
        final scrubbedPayload = Uint8List.fromList(const <int>[
          0x00,
          0x00,
          0x00,
          0x14,
          0x66,
          0x74,
          0x79,
          0x70,
        ]);

        final calls = <(String, String)>[];
        PhotoMetadataStripper.debugScrubVideoLocationOnlyFileOverride =
            (inputPath, outputPath) {
              calls.add((inputPath, outputPath));
              File(outputPath).writeAsBytesSync(scrubbedPayload);
              return outputPath;
            };
        addTearDown(() {
          PhotoMetadataStripper.debugScrubVideoLocationOnlyFileOverride = null;
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);

        final clip = VideoRollItem(
          id: 'VID-0001',
          capturedAt: DateTime.utc(2026, 12, 4, 12, 0, 0),
          width: 1920,
          height: 1080,
          fps: 24,
          duration: const Duration(seconds: 3),
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: '',
          stockId: FilmStockId.chrome64,
          recipeSnapshot: const FilmicBridgeService()
              .presetForStock(FilmStockId.chrome64)
              .recipe,
          videoFilePath: videoFile.path,
          posterBmpBytes: Uint8List(0),
          scopes: container
              .read(filmicStudioControllerProvider)
              .liveFrame!
              .scopes,
          fileStatus: VideoClipFileStatus.recorded,
          gps: _zurichCoords,
        );
        // Inject clip via roll store restore path and select it.
        await container.read(captureRollStoreProvider).persistVideoRoll(
          <VideoRollItem>[clip],
        );
        final restoredContainer = createTestContainer(
          locations: container.read(storageLocationsProvider),
        );
        addTearDown(restoredContainer.dispose);
        final restoredCtrl = restoredContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await restoredCtrl.waitForPendingCaptureFlushes();
        restoredCtrl.selectVideoClip(clip.id);

        expect(await restoredCtrl.clearSelectedRollItemLocation(), isTrue);
        expect(calls, hasLength(1));
        expect(calls.single.$1, equals(videoFile.path));
        expect(videoFile.readAsBytesSync(), equals(scrubbedPayload));
        expect(
          restoredContainer
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .gps,
          isNull,
        );
      },
    );

    test(
      'ShareMetadataPolicy.stripLocationOnly routes photo share through stripPhotoLocationOnlyForShare',
      () async {
        var locationOnlyCalls = 0;
        PhotoMetadataStripper.debugStripPhotoLocationOnlyOverride = (bytes) {
          locationOnlyCalls += 1;
          return bytes;
        };
        addTearDown(() {
          PhotoMetadataStripper.debugStripPhotoLocationOnlyOverride = null;
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();

        ctrl.setShareMetadataPolicy(ShareMetadataPolicy.stripLocationOnly);
        await ctrl.shareSelectedCapture();
        expect(locationOnlyCalls, equals(1));
      },
    );

    testWidgets(
      'Settings renders 3-way Share Metadata control without truncation and updates controller policy',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: DiagnosticsWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final rowFinder = find.byKey(
          FilmicSettingsKeys.settingsShareMetadataPolicyRow,
        );
        await tester.scrollUntilVisible(
          rowFinder,
          160.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        expect(rowFinder, findsOneWidget);
        expect(tester.takeException(), isNull);

        final rowRect = tester.getRect(rowFinder);
        for (final policy in ShareMetadataPolicy.values) {
          final btnFinder = find.byKey(
            FilmicSettingsKeys.settingsShareMetadataPolicy(policy.name),
          );
          expect(btnFinder, findsOneWidget);
          expect(
            find.descendant(of: btnFinder, matching: find.text(policy.label)),
            findsOneWidget,
          );
          final btnRect = tester.getRect(btnFinder);
          expect(btnRect.width, greaterThan(0.0));
          expect(btnRect.right, lessThanOrEqualTo(rowRect.right + 1.0));
        }

        // Cycle No GPS -> Strip All -> Keep All via taps.
        for (final target in const <ShareMetadataPolicy>[
          ShareMetadataPolicy.stripLocationOnly,
          ShareMetadataPolicy.stripAll,
          ShareMetadataPolicy.keepAll,
        ]) {
          await tester.tap(
            find.byKey(
              FilmicSettingsKeys.settingsShareMetadataPolicy(target.name),
            ),
          );
          await tester.pumpAndSettle();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .proStudioPrefs
                .shareMetadataPolicy,
            equals(target),
          );
        }
        expect(tester.takeException(), isNull);
      },
    );
  });

  group('S92 RGB Parade subpixel column overlap & lane clamping', () {
    test(
      'computeDensityCellDrawWidth adds 0.6px overlap for interior bins and never exceeds laneRight',
      () {
        const laneLeft = 10.0;
        const laneWidth = 101.7;
        const laneRight = laneLeft + laneWidth;
        const cellWidth = laneWidth / _paradeColsPerChannel;

        for (var cx = 0; cx < _paradeColsPerChannel; cx++) {
          final left = laneLeft + (cx * cellWidth);
          final drawWidth = RgbParadePainter.computeDensityCellDrawWidth(
            left: left,
            cellWidth: cellWidth,
            laneRight: laneRight,
          );
          expect(drawWidth, greaterThan(0.0));
          expect(
            left + drawWidth,
            lessThanOrEqualTo(laneRight + _paradeOverlapTolerance),
          );
          if (cx < _paradeColsPerChannel - 1) {
            expect(
              drawWidth,
              closeTo(
                cellWidth + _paradeExpectedOverlapPx,
                _paradeOverlapTolerance,
              ),
            );
            expect(left + drawWidth, greaterThan(left + cellWidth));
          } else {
            expect(
              left + drawWidth,
              closeTo(laneRight, _paradeOverlapTolerance),
            );
          }
        }

        // Paint full precomputed density grid at a fractional width without throwing.
        final densityBins = List<double>.filled(
          _paradeLaneCount * _paradeColsPerChannel * _paradeDensityRows,
          0.75,
        );
        const painter = RgbParadePainter(
          columns: <WaveformColumn>[],
          densityBins: <double>[],
        );
        final densityPainter = RgbParadePainter(
          columns: const <WaveformColumn>[],
          densityBins: densityBins,
          densityRows: _paradeDensityRows,
        );
        final recorder = ui.PictureRecorder();
        final canvas = Canvas(recorder);
        densityPainter.paint(canvas, _fractionalParadeSize);
        painter.paint(canvas, _fractionalParadeSize);
        final picture = recorder.endRecording();
        addTearDown(picture.dispose);
        expect(picture.approximateBytesUsed, greaterThan(0));
      },
    );
  });

  group('S92 Real-Rust Location-Only Photo & MP4 Privacy Scrubbing', () {
    test(
      'stripPhotoLocationOnlyForShare strips GPS from JPEG while keeping EXIF and FilmRecipe XMP',
      () async {
        final locations = createTestStorageLocations();
        final gps = _ControllableGpsService(
          initial: GpsLocationSnapshot.locked(_zurichCoords),
        );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[gpsLocationOverride(gps)],
        );
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl
          ..setShutterSpeed(0.002)
          ..setIso(160);
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
        expect(await ctrl.updateSelectedRollItemLocation(_tokyoCoords), isTrue);

        final frameId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;
        final jpegBytes = File(
          '${locations.rollDir}/$frameId/${StorageConstants.rollDevelopedFileName}',
        ).readAsBytesSync();
        final beforeExif = FmcExifParser.parse(jpegBytes);
        expect(beforeExif.gps, isNotNull);

        final stripped = PhotoMetadataStripper.stripPhotoLocationOnlyForShare(
          jpegBytes,
        );
        final afterExif = FmcExifParser.parse(stripped);
        expect(afterExif.gps, isNull);
        expect(afterExif.model, isNotNull);
        expect(afterExif.iso, equals(beforeExif.iso));
        expect(
          const FilmicBridgeService().extractRecipeFromPhotoBytes(stripped),
          isNotNull,
        );
      },
    );

    test(
      'scrubVideoLocationOnlyBytesForShare and FileForShare wipe ©xyz while preserving ©nam and byte length',
      () {
        Uint8List mp4Box(String fourcc, List<int> payload) {
          final size = 8 + payload.length;
          final data = ByteData(size);
          data.setUint32(0, size, Endian.big);
          final out = data.buffer.asUint8List();
          out.setRange(4, 8, fourcc.codeUnits);
          out.setRange(8, size, payload);
          return out;
        }

        final ftyp = mp4Box('ftyp', <int>[
          ...ascii.encode('isom'),
          0,
          0,
          2,
          0,
          ...ascii.encode('isom'),
        ]);
        final mvhd = mp4Box('mvhd', Uint8List(100));
        final gpsPayload = <int>[
          0x00,
          0x12,
          0x15,
          0xC7,
          ...ascii.encode('+47.3769+008.5417/'),
        ];
        final titlePayload = <int>[
          0x00,
          0x0C,
          0x15,
          0xC7,
          ...ascii.encode('Filmic Clip!'),
        ];
        final xyzBox = mp4Box('\u00A9xyz', gpsPayload);
        final namBox = mp4Box('\u00A9nam', titlePayload);
        final udta = mp4Box('udta', <int>[...xyzBox, ...namBox]);
        final moov = mp4Box('moov', <int>[...mvhd, ...udta]);
        final mdat = mp4Box('mdat', const <int>[1, 2, 3, 4, 5, 6, 7, 8]);
        final sampleMp4 = Uint8List.fromList(<int>[...ftyp, ...moov, ...mdat]);

        final scrubbedBytes =
            PhotoMetadataStripper.scrubVideoLocationOnlyBytesForShare(
              sampleMp4,
            );
        expect(scrubbedBytes.length, equals(sampleMp4.length));
        final latin = latin1.decode(scrubbedBytes);
        expect(latin, isNot(contains('+47.3769+008.5417/')));
        expect(latin, contains('Filmic Clip!'));

        final tmpDir = Directory.systemTemp.createTempSync('filmic_s92_vid_');
        addTearDown(() => tmpDir.deleteSync(recursive: true));
        final inFile = File('${tmpDir.path}/clip.mp4')
          ..writeAsBytesSync(sampleMp4);
        final outPath =
            PhotoMetadataStripper.scrubVideoLocationOnlyFileForShare(
              inFile.path,
              inFile.path,
            );
        expect(outPath, equals(inFile.path));
        final diskBytes = inFile.readAsBytesSync();
        expect(diskBytes.length, equals(sampleMp4.length));
        final diskLatin = latin1.decode(diskBytes);
        expect(diskLatin, isNot(contains('+47.3769+008.5417/')));
        expect(diskLatin, contains('Filmic Clip!'));
      },
    );
  });
}
