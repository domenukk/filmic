import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:filmic/src/services/capture_roll_payload_io.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _testWidth = 16;
const int _testHeight = 12;
const int _rgbChannels = 3;
const int _testR = 140;
const int _testG = 110;
const int _testB = 90;
const int _testRecipeHash = 424242;
const double _testFocalMm = 35.0;
const double _testApertureF = 2.0;
const String _firstFrameId = 'FRM-0001';
const String _secondFrameId = 'FRM-0002';
const String _thirdFrameId = 'FRM-0003';
const String _firstVideoId = 'VID-0001';
const String _secondVideoId = 'VID-0002';
const int _testVideoFps = 30;
const List<int> _stubMp4HeaderBytes = <int>[0, 0, 0, 20];
const List<int> _stubGradedMp4HeaderBytes = <int>[0, 0, 0, 24];
const List<int> _stubPosterBmpBytes = <int>[66, 77, 1, 2];
const String _customExportBasename = 'FMC_20261110_140000_001';
const String _savedJpegUri = 'file:///exports/FMC_20261110_140000_001.jpg';
const String _savedDngUri = 'file:///exports/FMC_20261110_140000_001.dng';
const String _frameTimestampLabel = 'JPEG · K64 · ISO 64';
const String _iosCurrentRefPath =
    '/var/mobile/Containers/Data/Application/AAAA1111-2222-3333-4444-555566667777/Library/Application Support/roll/video_roll_index.json';
const String _iosOldClipPath =
    '/var/mobile/Containers/Data/Application/BBBB9999-8888-7777-6666-555544443333/Library/Application Support/roll/videos/VID-0001.mp4';
const String _iosRebasedClipPath =
    '/var/mobile/Containers/Data/Application/AAAA1111-2222-3333-4444-555566667777/Library/Application Support/roll/videos/VID-0001.mp4';
const String _nonIosRelativePath = 'roll/videos/VID-0001.mp4';
const Duration _shortBackgroundDuration = Duration(seconds: 15);
const Duration _longBackgroundDuration = Duration(minutes: 5);

final class _GateControlledIndexBlobs implements CaptureRollBlobs {
  _GateControlledIndexBlobs(this._inner, this._indexGate);

  final CaptureRollBlobs _inner;
  final Future<void> _indexGate;

  @override
  Future<Uint8List?> read(String key) {
    if (key == StorageConstants.rollIndexFileName) {
      return _indexGate.then((_) => _inner.read(key));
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

Uint8List _syntheticRgbBuffer() {
  final out = Uint8List(_testWidth * _testHeight * _rgbChannels);
  for (var i = 0; i < out.length; i += _rgbChannels) {
    out[i] = _testR;
    out[i + 1] = _testG;
    out[i + 2] = _testB;
  }
  return out;
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('CaptureRollStore & CaptureRollPayloadIo', () {
    test(
      'persists frame payloads, updates save metadata without rewriting image blobs, and writes framed camera-roll copies',
      () async {
        final locations = createTestStorageLocations();
        final trackingBlobs = WriteTrackingRollBlobs(
          openCaptureRollBlobs(locations),
        );
        const bridge = FilmicBridgeService();
        final store = CaptureRollStore(blobs: trackingBlobs, bridge: bridge);

        final preset = bridge.presetForStock(FilmStockId.chrome64);
        final developed = bridge.developRgbFrame(
          rgbBytes: _syntheticRgbBuffer(),
          width: _testWidth,
          height: _testHeight,
          recipe: preset.recipe,
          stockId: preset.id,
        );
        final initialRecord = CapturedFrameRecord(
          id: _firstFrameId,
          timestampIso: _frameTimestampLabel,
          captureMode: CaptureMode.singleFilmJpeg,
          stockPreset: preset,
          recipeSnapshot: preset.recipe,
          baseRecipeSnapshot: preset.recipe,
          developed: DevelopedFrameSummary.of(developed),
          shutterSpeedS: AppConstants.defaultShutterSpeedS,
          focusDistanceM: AppConstants.defaultFocusDistanceM,
          lensFocalMm: _testFocalMm,
          lensApertureF: _testApertureF,
          capturedAt: DateTime.utc(2026, 11, 10, 14),
        );

        await store.persist(
          initialRecord,
          developed,
          originalJpegBytes: developed.jpegBytes,
        );
        expect(
          trackingBlobs.writtenKeys,
          contains(StorageConstants.rollIndexFileName),
        );

        // Updating library save metadata touches only roll_index.json, never image blobs.
        trackingBlobs.clearLog();
        final savedRecord = initialRecord.copyWith(
          exportBasename: _customExportBasename,
          savedJpegLibraryUri: _savedJpegUri,
          savedDngLibraryUri: _savedDngUri,
          savedRecipeHash: _testRecipeHash,
          hasUnsavedEdits: true,
          isImported: true,
          photoFormat: PhotoFileFormat.webp,
        );
        await store.updateFrameSaveMetadata(savedRecord);
        expect(
          trackingBlobs.writtenKeys,
          equals(<String>[StorageConstants.rollIndexFileName]),
        );

        // Verify single-copy storage: no framed_camera_roll.jpg duplicate is written.
        final legacyFramedCopy = File(
          '${locations.rollDir}/$_firstFrameId/${StorageConstants.rollFramedCameraRollFileName}',
        );
        expect(legacyFramedCopy.existsSync(), isFalse);
        expect(
          await store.readDevelopedJpeg(_firstFrameId),
          orderedEquals(developed.jpegBytes),
        );
        expect(
          await store.readOriginalJpeg(_firstFrameId),
          orderedEquals(developed.jpegBytes),
        );

        // Reload in a fresh store instance and verify all metadata fields round-tripped.
        final reloadedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final restored = await reloadedStore.load();
        expect(restored.damaged, isEmpty);
        expect(restored.frames, hasLength(1));
        final reloaded = restored.frames.single;
        expect(reloaded.exportBasename, _customExportBasename);
        expect(reloaded.savedJpegLibraryUri, _savedJpegUri);
        expect(reloaded.savedDngLibraryUri, _savedDngUri);
        expect(reloaded.savedRecipeHash, _testRecipeHash);
        expect(reloaded.hasUnsavedEdits, isTrue);
        expect(reloaded.isImported, isTrue);
        expect(reloaded.photoFormat, PhotoFileFormat.webp);
      },
    );

    test(
      'lazy preview limit defers preview.bmp reads past eagerPreviewLimit and rebaseIosContainerPath migrates rotated UUIDs',
      () async {
        expect(
          CaptureRollPayloadIo.rebaseIosContainerPath(
            _iosOldClipPath,
            currentReferencePath: _iosCurrentRefPath,
          ),
          equals(_iosRebasedClipPath),
        );
        expect(
          CaptureRollStore.rebaseIosContainerPath(
            _nonIosRelativePath,
            currentReferencePath: _iosCurrentRefPath,
          ),
          equals(_nonIosRelativePath),
        );

        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final writer = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final preset = bridge.presetForStock(FilmStockId.tungsten800T);
        final developed = bridge.developRgbFrame(
          rgbBytes: _syntheticRgbBuffer(),
          width: _testWidth,
          height: _testHeight,
          recipe: preset.recipe,
          stockId: preset.id,
        );

        final totalFrames = CaptureRollStore.eagerPreviewLimit + 2;
        for (var num = 1; num <= totalFrames; num++) {
          final id = formatRollFrameId(num);
          await writer.persist(
            CapturedFrameRecord(
              id: id,
              timestampIso: _frameTimestampLabel,
              captureMode: CaptureMode.singleFilmJpeg,
              stockPreset: preset,
              recipeSnapshot: preset.recipe,
              baseRecipeSnapshot: preset.recipe,
              developed: DevelopedFrameSummary.of(developed),
              shutterSpeedS: AppConstants.defaultShutterSpeedS,
              focusDistanceM: AppConstants.defaultFocusDistanceM,
              lensFocalMm: _testFocalMm,
              capturedAt: DateTime.utc(2026, 11, 10, 14, 0, num),
            ),
            developed,
          );
        }

        await writer.persistCameraSession(
          PersistedCameraSession(
            activeStockId: preset.id,
            activeRecipe: preset.recipe,
            activePushPullStop: FilmPushPullStop.push1,
            showLevelIndicator: false,
          ),
        );
        await writer.persistPinchZoomMode(PinchZoomMode.steppedStops);

        final trackingBlobs = WriteTrackingRollBlobs(
          openCaptureRollBlobs(locations),
        );
        final reader = CaptureRollStore(blobs: trackingBlobs, bridge: bridge);
        final restored = await reader.load();

        expect(restored.frames, hasLength(totalFrames));
        expect(restored.nextFrameNumber, totalFrames + 1);
        expect(restored.cameraSession?.activeStockId, FilmStockId.tungsten800T);
        expect(
          restored.cameraSession?.activePushPullStop,
          FilmPushPullStop.push1,
        );
        expect(restored.cameraSession?.showLevelIndicator, isFalse);
        // Legacy steppedStops normalizes to PinchZoomMode.continuous on decode.
        expect(restored.pinchZoomMode, PinchZoomMode.continuous);

        // Newest frames (< eagerPreviewLimit) have loaded previews; oldest two are lazy.
        expect(restored.frames.first.hasLoadedPreview, isTrue);
        expect(restored.frames.last.hasLoadedPreview, isFalse);
        expect(
          trackingBlobs.readKeys,
          isNot(
            contains(
              '$_firstFrameId${StorageConstants.rollKeySeparator}'
              '${StorageConstants.rollPreviewJpegFileName}',
            ),
          ),
        );
      },
    );

    test(
      'CaptureRollStore.deleteVideoClipPermanently deletes videoFilePath, developedVideoPath, xmpSidecarPath, poster.bmp, and video_roll_index.json entry',
      () async {
        final locations = createTestStorageLocations();
        final trackingBlobs = WriteTrackingRollBlobs(
          openCaptureRollBlobs(locations),
        );
        const bridge = FilmicBridgeService();
        final store = CaptureRollStore(blobs: trackingBlobs, bridge: bridge);
        final preset = bridge.presetForStock(FilmStockId.tungsten800T);

        final videosDir = Directory(
          '${locations.rollDir}/${StorageConstants.videoNegativesSubdir}',
        )..createSync(recursive: true);
        final externalTempDir = Directory.systemTemp.createTempSync(
          'filmic_video_purge_test_',
        );
        addTearDown(() {
          if (externalTempDir.existsSync()) {
            externalTempDir.deleteSync(recursive: true);
          }
        });

        final negFile = File('${videosDir.path}/$_firstVideoId.mp4')
          ..writeAsBytesSync(_stubMp4HeaderBytes);
        final devFile = File(
          '${externalTempDir.path}/${_firstVideoId}_graded.mp4',
        )..writeAsBytesSync(_stubGradedMp4HeaderBytes);
        final xmpFile = File('${videosDir.path}/$_firstVideoId.xmp')
          ..writeAsStringSync('<x:xmpmeta/>');
        final keepNegFile = File('${videosDir.path}/$_secondVideoId.mp4')
          ..writeAsBytesSync(_stubMp4HeaderBytes);

        final posterBytes = Uint8List.fromList(_stubPosterBmpBytes);
        final clipToPurge = VideoRollItem(
          id: _firstVideoId,
          capturedAt: DateTime.utc(2026, 11, 10, 16),
          videoFilePath: negFile.path,
          developedVideoPath: devFile.path,
          xmpSidecarPath: xmpFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: posterBytes,
          width: _testWidth,
          height: _testHeight,
          fps: _testVideoFps,
          duration: _shortBackgroundDuration,
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: 'HLG10',
          stockId: preset.id,
          recipeSnapshot: preset.recipe,
          trashedAt: DateTime.utc(2026, 11, 10, 16, 5),
        );
        final clipToKeep = VideoRollItem(
          id: _secondVideoId,
          capturedAt: DateTime.utc(2026, 11, 10, 16, 2),
          videoFilePath: keepNegFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: posterBytes,
          width: _testWidth,
          height: _testHeight,
          fps: _testVideoFps,
          duration: _shortBackgroundDuration,
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: 'Rec.709',
          stockId: preset.id,
          recipeSnapshot: preset.recipe,
        );

        await store.persistVideoRoll(<VideoRollItem>[clipToKeep, clipToPurge]);
        const purgedPosterKey =
            '$_firstVideoId${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterJpegFileName}';
        expect(negFile.existsSync(), isTrue);
        expect(devFile.existsSync(), isTrue);
        expect(xmpFile.existsSync(), isTrue);
        expect(await trackingBlobs.exists(purgedPosterKey), isTrue);

        await store.deleteVideoClipPermanently(clipToPurge, <VideoRollItem>[
          clipToKeep,
        ]);

        expect(negFile.existsSync(), isFalse);
        expect(devFile.existsSync(), isFalse);
        expect(xmpFile.existsSync(), isFalse);
        expect(await trackingBlobs.exists(purgedPosterKey), isFalse);
        expect(keepNegFile.existsSync(), isTrue);

        final reloadedVideos = await CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        ).loadVideoRoll();
        expect(
          reloadedVideos.map((c) => c.id),
          orderedEquals(<String>[_secondVideoId]),
        );
      },
    );
  });

  group('FilmicStudioController roll hydration & lifecycle', () {
    test(
      'hydrates lazy previews on demand, shifts pre-restore captures above stored frames, and resets workspace after long background absence',
      () async {
        final locations = createTestStorageLocations();
        final initialContainer = createTestContainer(locations: locations);
        await selectCalibrationBench(initialContainer);
        await captureBenchFrame(initialContainer, CaptureMode.singleRawDng);
        await captureBenchFrame(initialContainer, CaptureMode.singleFilmJpeg);

        // Hold roll_index.json read behind a completer to exercise pre-restore capture shifting.
        final gate = Completer<void>();
        final gatedContainer = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            captureRollStoreProvider.overrideWith(
              (ref) => CaptureRollStore(
                blobs: _GateControlledIndexBlobs(
                  openCaptureRollBlobs(locations),
                  gate.future,
                ),
                bridge: ref.watch(filmicBridgeServiceProvider),
              ),
            ),
          ],
        );

        await selectCalibrationBench(gatedContainer);
        await captureBenchFrame(gatedContainer, CaptureMode.singleFilmJpeg);
        expect(
          gatedContainer.read(filmicStudioControllerProvider).rollRestore,
          isA<RollRestoring>(),
        );

        gate.complete();
        await Future<void>.delayed(Duration.zero);
        await Future<void>.delayed(Duration.zero);

        final mergedState = gatedContainer.read(filmicStudioControllerProvider);
        expect(mergedState.rollRestore, isA<RollRestored>());
        expect(
          mergedState.capturedRoll.map((f) => f.id),
          orderedEquals(<String>[_thirdFrameId, _secondFrameId, _firstFrameId]),
        );

        final controller = gatedContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        final dngBytes = await controller.loadNegative(_firstFrameId);
        expect(dngBytes, isNotNull);
        expect(dngBytes, isNotEmpty);
        final ungradedBytes = await controller.loadUngradedPreview(
          _secondFrameId,
        );
        expect(ungradedBytes, isNotEmpty);
        await controller.ensureCapturePreviewLoaded(_firstFrameId);
        expect(
          gatedContainer
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .last
              .hasLoadedPreview,
          isTrue,
        );

        // Warm vs. cold background resume check via debugClockNow.
        var now = DateTime.utc(2026, 11, 10, 15);
        controller.debugClockNow = () => now;
        controller.selectWorkspace(WorkspaceTab.darkroom);
        controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        now = now.add(_shortBackgroundDuration);
        controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        expect(
          gatedContainer.read(filmicStudioControllerProvider).activeWorkspace,
          WorkspaceTab.darkroom,
        );

        controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        now = now.add(_longBackgroundDuration);
        controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        expect(
          gatedContainer.read(filmicStudioControllerProvider).activeWorkspace,
          WorkspaceTab.viewfinder,
        );
      },
    );
  });
}
