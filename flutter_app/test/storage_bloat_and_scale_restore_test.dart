import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/core/utils/fmc_media_naming.dart';
import 'package:filmic/src/rust/capture/exif_xmp/timestamp.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter_test/flutter_test.dart';

import 'storage_delivery_share_and_roll_guards_test.dart' hide main;
import 'test_support.dart';

const int _scaleFrameCount = 200;
const double _testShutterSpeedS = 1.0 / 125.0;
const double _testFocusDistanceM = 1.5;
const double _testLensFocalMm = 35.0;
const int _jpegSoiFirst = 0xFF;
const int _jpegSoiSecond = 0xD8;
const List<int> _riffMagic = <int>[0x52, 0x49, 0x46, 0x46];
const List<int> _webpMagic = <int>[0x57, 0x45, 0x42, 0x50];
const int _webpMagicOffset = 8;
const int _webpHeaderMinLen = 12;
const int _tiffTagCompression = 0x0103;
const int _tiffCompressionDeflate = 8;
const int _cestOffsetMinutes = 120;
const int _pdtOffsetMinutes = -420;
const int _developDelaySeconds = 3;

/// Reads the IFD0 `Compression` tag (`0x0103`) from a little-endian TIFF/DNG buffer.
int? _readLittleEndianTiffCompression(Uint8List dngBytes) {
  if (dngBytes.length < 16 || dngBytes[0] != 0x49 || dngBytes[1] != 0x49) {
    return null;
  }
  final data = ByteData.sublistView(dngBytes);
  final ifd0Offset = data.getUint32(4, Endian.little);
  if (ifd0Offset + 2 > dngBytes.length) {
    return null;
  }
  final entryCount = data.getUint16(ifd0Offset, Endian.little);
  for (var i = 0; i < entryCount; i++) {
    final pos = ifd0Offset + 2 + i * 12;
    if (pos + 12 > dngBytes.length) {
      break;
    }
    final tag = data.getUint16(pos, Endian.little);
    if (tag == _tiffTagCompression) {
      return data.getUint16(pos + 8, Endian.little);
    }
  }
  return null;
}

final class _OrderAndReadSpyBlobs implements CaptureRollBlobs {
  _OrderAndReadSpyBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<String> readKeys = <String>[];
  bool sawRollIndexRead = false;

  @override
  Future<Uint8List?> read(String key) {
    readKeys.add(key);
    if (key == StorageConstants.rollIndexFileName) {
      sawRollIndexRead = true;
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

void _expectWebpMagic(Uint8List bytes) {
  expect(bytes.length, greaterThan(_webpHeaderMinLen));
  expect(bytes.sublist(0, 4), equals(_riffMagic));
  expect(
    bytes.sublist(_webpMagicOffset, _webpHeaderMinLen),
    equals(_webpMagic),
  );
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S42.1 Storage Bloat, Delivery Formats, Timestamps & Scale Restore', () {
    test(
      '(a) single-copy roll storage moves staged captures, deletes burst & cancelled multi-exposure temp DNGs, compresses lossless Deflate DNGs, supports WebP, and computes RollStorageBreakdown',
      () async {
        const bridge = FilmicBridgeService();
        final uncompressedStagingDng = buildUncompressedStagingDng();
        expect(
          _readLittleEndianTiffCompression(uncompressedStagingDng),
          equals(1),
        );
        final uncompressedSize = uncompressedStagingDng.length;

        final harness = createTempStorageStudioHarness('filmic_storage_bloat_');
        final locations = harness.locations;
        final captureCacheDir = harness.stagingCam.captureCacheDir;
        final container = harness.container;
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.connectLiveCamera();
        await controller.waitForPendingCaptureFlushes();

        // Default compression quality for newly initialized studio is Balanced 88.
        expect(
          container
              .read(filmicStudioControllerProvider)
              .photoCompressionQuality,
          equals(StorageConstants.defaultPhotoCompressionQuality),
        );

        // 1. Hardware single RAW DNG capture: moves staged DNG -> roll/FRM-0001/negative.dng,
        //    recompresses to lossless Deflate (Compression=8), writes preview.jpg (JPEG, not BMP),
        //    omits ungraded.bmp & framed_camera_roll.jpg, and leaves 0 files in exportsDir or cache/captures.
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();

        expect(captureCacheDir.listSync(), isEmpty);
        expect(Directory(locations.exportsDir).listSync(), isEmpty);

        final frame1Dir = Directory(
          joinStoragePath(locations.rollDir, 'FRM-0001'),
        );
        final frame1Names = frame1Dir
            .listSync()
            .map((e) => e.uri.pathSegments.last)
            .toSet();
        expect(
          frame1Names,
          equals(<String>{
            StorageConstants.rollNegativeFileName,
            StorageConstants.rollDevelopedFileName,
            StorageConstants.rollPreviewJpegFileName,
            StorageConstants.rollRecipeFileName,
            StorageConstants.rollManifestFileName,
          }),
        );
        final archivedDng = File(
          joinStoragePath(
            frame1Dir.path,
            StorageConstants.rollNegativeFileName,
          ),
        ).readAsBytesSync();
        expect(
          _readLittleEndianTiffCompression(archivedDng),
          equals(_tiffCompressionDeflate),
        );
        expect(archivedDng.length, lessThan(uncompressedSize));

        final previewJpg = File(
          joinStoragePath(
            frame1Dir.path,
            StorageConstants.rollPreviewJpegFileName,
          ),
        ).readAsBytesSync();
        expect(previewJpg[0], equals(_jpegSoiFirst));
        expect(previewJpg[1], equals(_jpegSoiSecond));

        // On-demand ungraded preview still decodes cleanly from negative.dng without persistent ungraded.bmp!
        final onDemandUngraded = await controller.loadUngradedPreview(
          'FRM-0001',
        );
        expect(onDemandUngraded, isNotEmpty);

        // 2. 4x burst capture: all 4 temporary source DNGs in cache/captures are deleted after merge!
        controller.selectCaptureMode(CaptureMode.burstStack4x);
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        expect(captureCacheDir.listSync(), isEmpty);

        // 3. Cancelled multi-exposure pass 1: latent staged DNG in cache/captures is deleted on cancel!
        controller.selectCaptureMode(CaptureMode.multiExposure2x);
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        expect(captureCacheDir.listSync(), hasLength(1));
        controller.cancelMultiExposureSession();
        expect(captureCacheDir.listSync(), isEmpty);

        // 4. Lossy WebP delivery mode: writes developed.webp with RIFF....WEBP magic!
        controller
          ..selectCaptureMode(CaptureMode.singleRawDng)
          ..setPhotoFileFormat(PhotoFileFormat.webp);
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();

        final webpFrameId = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first
            .id;
        final webpFile = File(
          joinStoragePath(
            locations.rollDir,
            '$webpFrameId/${StorageConstants.rollDevelopedWebpFileName}',
          ),
        );
        expect(webpFile.existsSync(), isTrue);
        _expectWebpMagic(webpFile.readAsBytesSync());

        // Redeveloping RAW WebP frame AND importing + redeveloping non-RAW JPEG under WebP
        // MUST retain genuine RIFF....WEBP container bytes on disk!
        controller.selectFilmStock(FilmStockId.tungsten800T);
        await controller.redevelopSelectedCaptureWithActiveRecipe();
        await controller.waitForPendingCaptureFlushes();
        _expectWebpMagic(webpFile.readAsBytesSync());

        final extJpeg = bridge
            .developRgbFrame(
              rgbBytes: Uint8List(8 * 8 * 3),
              width: 8,
              height: 8,
              recipe: bridge.defaultRecipe(),
              stockId: FilmStockId.chrome64,
            )
            .jpegBytes;
        expect(
          controller.importExternalPhotoBytes(
            bytes: extJpeg,
            fileName: 'imported_under_webp.jpg',
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();
        final importedWebpId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;
        final importedWebpFile = File(
          joinStoragePath(
            locations.rollDir,
            '$importedWebpId/${StorageConstants.rollDevelopedWebpFileName}',
          ),
        );
        _expectWebpMagic(importedWebpFile.readAsBytesSync());
        controller.selectFilmStock(FilmStockId.golden200);
        await controller.redevelopSelectedCaptureWithActiveRecipe();
        await controller.waitForPendingCaptureFlushes();
        _expectWebpMagic(importedWebpFile.readAsBytesSync());

        // 5. Storage breakdown & clearTemporaryAndExportCaches:
        final staleTemp = File(
          joinStoragePath(captureCacheDir.path, 'stale.dng'),
        )..writeAsBytesSync(Uint8List(4096));
        final staleExport = File(
          joinStoragePath(locations.exportsDir, 'FMC_STALE.jpg'),
        )..writeAsBytesSync(Uint8List(2048));
        await controller.refreshStorageBreakdown();
        final beforeClear = container
            .read(filmicStudioControllerProvider)
            .storageBreakdown;
        expect(beforeClear.rawNegativesBytes, greaterThan(0));
        expect(beforeClear.developedPhotosBytes, greaterThan(0));
        expect(beforeClear.tempAndCacheBytes, greaterThanOrEqualTo(6144));

        final reclaimed = await controller.clearTemporaryAndExportCaches();
        expect(reclaimed, greaterThanOrEqualTo(6144));
        expect(staleTemp.existsSync(), isFalse);
        expect(staleExport.existsSync(), isFalse);
        expect(webpFile.existsSync(), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .storageBreakdown
              .tempAndCacheBytes,
          equals(0),
        );
      },
    );

    test(
      '(b) 200-frame instant index-only CaptureRollStore.load() restores settings first and reads 0 manifests/recipes',
      () async {
        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final writer = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final preset = bridge.presetForStock(FilmStockId.chrome64);
        final sample = bridge.developRgbFrame(
          rgbBytes: Uint8List(4 * 4 * 3),
          width: 4,
          height: 4,
          recipe: preset.recipe,
          stockId: preset.id,
        );

        await writer.persistStudioSettings(
          const PersistedStudioSettings(
            photoFileFormat: PhotoFileFormat.webp,
            photoCompressionQuality: 88,
          ),
        );
        await writer.persistCameraSession(
          PersistedCameraSession(
            activeStockId: FilmStockId.tungsten800T,
            activeRecipe: bridge
                .presetForStock(FilmStockId.tungsten800T)
                .recipe,
          ),
        );

        for (var i = 1; i <= _scaleFrameCount; i++) {
          final id = formatRollFrameId(i);
          await writer.persist(
            CapturedFrameRecord(
              id: id,
              timestampIso: 'JPG · K64 · ISO 64',
              captureMode: CaptureMode.singleFilmJpeg,
              stockPreset: preset,
              recipeSnapshot: preset.recipe,
              baseRecipeSnapshot: preset.recipe,
              developed: DevelopedFrameSummary.of(sample),
              shutterSpeedS: _testShutterSpeedS,
              focusDistanceM: _testFocusDistanceM,
              lensFocalMm: _testLensFocalMm,
              capturedAt: DateTime.utc(2026, 11, 15, 12, 0, i % 60),
              utcOffsetMinutes: _cestOffsetMinutes,
              photoFormat: PhotoFileFormat.jpeg,
            ),
            sample,
          );
        }

        final spyBlobs = _OrderAndReadSpyBlobs(openCaptureRollBlobs(locations));
        final reader = CaptureRollStore(blobs: spyBlobs, bridge: bridge);
        var settingsRestoredBeforeIndexRead = false;
        final sw = Stopwatch()..start();
        final restored = await reader.load(
          onSettingsRestored: (settings, session, _) {
            settingsRestoredBeforeIndexRead =
                !spyBlobs.sawRollIndexRead &&
                settings?.photoFileFormat == PhotoFileFormat.webp &&
                session?.activeStockId == FilmStockId.tungsten800T;
          },
        );
        sw.stop();

        expect(settingsRestoredBeforeIndexRead, isTrue);
        expect(restored.frames, hasLength(_scaleFrameCount));
        expect(
          restored.frames.first.utcOffsetMinutes,
          equals(_cestOffsetMinutes),
        );
        expect(restored.damaged, isEmpty);
        expect(
          spyBlobs.readKeys.where(
            (k) => k.endsWith(StorageConstants.rollManifestFileName),
          ),
          isEmpty,
        );
        expect(
          spyBlobs.readKeys.where(
            (k) => k.endsWith(StorageConstants.rollRecipeFileName),
          ),
          isEmpty,
        );
        final previewReads = spyBlobs.readKeys
            .where((k) => k.endsWith(StorageConstants.rollPreviewJpegFileName))
            .length;
        expect(
          previewReads,
          lessThanOrEqualTo(CaptureRollStore.eagerPreviewLimit),
        );

        // Verify lazy hydration via ensureCapturePreviewLoaded + bounded LRU eviction.
        final container = createTestContainer(locations: locations);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.waitForPendingCaptureFlushes();
        for (var i = 1; i <= CaptureRollStore.maxResidentPreviews + 6; i++) {
          await controller.ensureCapturePreviewLoaded(formatRollFrameId(i));
        }
        final loadedCount = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .where((f) => f.hasLoadedPreview)
            .length;
        expect(
          loadedCount,
          lessThanOrEqualTo(CaptureRollStore.maxResidentPreviews),
        );
      },
    );

    test(
      '(c) local civil CaptureTimestamp matches FMC_YYYYMMDD_HHMMSS stem, DNG DateTimeOriginal, JPEG/WebP DateTimeOriginal, and OS capturedAtEpochMs even when develop finishes 3s later',
      () async {
        // Check both positive (+02:00 CEST) and negative (-07:00 PDT) civil offsets.
        final cestTs = CaptureTimestamp(
          unixEpochMs: DateTime.utc(
            2026,
            7,
            15,
            22,
            30,
            45,
          ).millisecondsSinceEpoch,
          utcOffsetMinutes: _cestOffsetMinutes,
        );
        expect(
          FmcMediaNaming.formatFromTimestamp(cestTs),
          equals('FMC_20260716_003045'),
        );
        final pdtTs = CaptureTimestamp(
          unixEpochMs: DateTime.utc(
            2026,
            7,
            15,
            4,
            15,
            9,
          ).millisecondsSinceEpoch,
          utcOffsetMinutes: _pdtOffsetMinutes,
        );
        expect(
          FmcMediaNaming.formatFromTimestamp(pdtTs),
          equals('FMC_20260714_211509'),
        );

        final harness = createTempStorageStudioHarness('filmic_ts_parity_');
        final spyLibrary = harness.spyLibrary;
        final stagingCam = harness.stagingCam;
        final container = harness.container;

        // Local DateTime (carries machine's local timeZoneOffset).
        var fakeClock = DateTime(2026, 8, 20, 19, 42, 58);
        final shutterEpochMs = fakeClock.millisecondsSinceEpoch;
        final shutterOffsetMin = fakeClock.timeZoneOffset.inMinutes;
        stagingCam.onAfterHardwareCapture = () {
          // Simulate 3s heavy RAW development crossing into the next minute!
          fakeClock = fakeClock.add(
            const Duration(seconds: _developDelaySeconds),
          );
        };

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..debugClockNow = () => fakeClock;
        await controller.connectLiveCamera();
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();

        final record = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .single;
        expect(record.effectiveExportBasename, equals('FMC_20260820_194258'));
        expect(
          spyLibrary.captureCalls.single.capturedAtEpochMs,
          equals(shutterEpochMs),
        );

        final dngBytes = await controller.loadNegative(record.id);
        final jpgBytes = await controller.loadDevelopedJpeg(record.id);
        final dngExif = FmcExifParser.parse(dngBytes!);
        final jpgExif = FmcExifParser.parse(jpgBytes);
        expect(dngExif.capturedAtUtc, isNotNull);
        expect(jpgExif.capturedAtUtc, isNotNull);
        expect(dngExif.utcOffsetMinutes, equals(shutterOffsetMin));
        expect(jpgExif.utcOffsetMinutes, equals(shutterOffsetMin));
        expect(
          dngExif.capturedAtUtc!.millisecondsSinceEpoch,
          equals(shutterEpochMs),
        );
        expect(
          jpgExif.capturedAtUtc!.millisecondsSinceEpoch,
          equals(shutterEpochMs),
        );
      },
    );
  });
}
