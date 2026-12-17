import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _firstFrame = 'FRM-0001';
const String _secondFrame = 'FRM-0002';
const String _thirdFrame = 'FRM-0003';

/// Largest roll index we accept for a couple of frames: it lists file keys,
/// so it must stay tiny compared with the image files it points to.
const int _maxIndexBytesForTwoFrames = 4096;

String _rollPath(StorageLocations locations, List<String> segments) =>
    segments.fold(locations.rollDir, joinStoragePath);

File _frameFile(StorageLocations locations, String frameId, String name) =>
    File(_rollPath(locations, <String>[frameId, name]));

/// Wrapper around [CaptureRollBlobs] that records every `read` and `exists`
/// call by key so tests can prove full-resolution blobs are not read eagerly.
final class _CountingCaptureRollBlobs implements CaptureRollBlobs {
  _CountingCaptureRollBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<String> readKeys = <String>[];
  final List<String> existsKeys = <String>[];

  void resetCounts() {
    readKeys.clear();
    existsKeys.clear();
  }

  @override
  Future<Uint8List?> read(String key) {
    readKeys.add(key);
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) {
    existsKeys.add(key);
    return _inner.exists(key);
  }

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

/// Runs [body] while collecting what it reports through
/// [FlutterError.reportError] (damaged roll entries are reported, not thrown).
(T, List<FlutterErrorDetails>) _collectReports<T>(T Function() body) {
  final reports = <FlutterErrorDetails>[];
  final previous = FlutterError.onError;
  FlutterError.onError = reports.add;
  try {
    return (body(), reports);
  } finally {
    FlutterError.onError = previous;
  }
}

/// Restarts the app on [locations] and returns the restored state together
/// with the damage reports logged while loading the roll.
(FilmicStudioState, List<FlutterErrorDetails>) _restart(
  StorageLocations locations,
) {
  final container = createTestContainer(locations: locations);
  return _collectReports(
    () => container.read(filmicStudioControllerProvider),
  );
}

/// Captures one Calibration Bench frame in [mode] and returns the new state.
Future<FilmicStudioState> _benchCapture(
  ProviderContainer container,
  CaptureMode mode,
) async {
  final controller = container.read(filmicStudioControllerProvider.notifier);
  controller.selectCaptureMode(mode);
  await controller.triggerShutterCapture();
  return container.read(filmicStudioControllerProvider);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Storage layout', () {
    test('creates recipes and roll under app support, exports under documents',
        () {
      final locations = createTestStorageLocations();
      expect(
        locations.recipesDir,
        endsWith(StorageConstants.recipesLocationName),
      );
      expect(locations.rollDir, endsWith(StorageConstants.rollLocationName));
      expect(
        locations.exportsDir,
        endsWith(StorageConstants.exportsLocationName),
      );
      for (final dir in <String>[
        locations.recipesDir,
        locations.rollDir,
        locations.exportsDir,
      ]) {
        expect(Directory(dir).existsSync(), isTrue, reason: dir);
      }
      expect(
        File(locations.recipesDir).parent.path,
        equals(File(locations.rollDir).parent.path),
      );
    });

    test('writeFileAtomically replaces content and leaves no temp file', () {
      final locations = createTestStorageLocations();
      final target = File(joinStoragePath(locations.rollDir, 'atomic.bin'));
      writeFileAtomically(target, utf8.encode('first'));
      writeFileAtomically(target, utf8.encode('second'));
      expect(target.readAsStringSync(), 'second');
      expect(
        target.parent.listSync().where(
              (e) => e.path.endsWith(StorageConstants.atomicWriteTempSuffix),
            ),
        isEmpty,
      );
    });

    test('overlapping async atomic writes to one target all succeed', () async {
      final locations = createTestStorageLocations();
      final target = File(joinStoragePath(locations.rollDir, 'poster.bmp'));
      await Future.wait(<Future<void>>[
        for (var i = 0; i < 8; i++)
          writeFileAtomicallyAsync(target, utf8.encode('write-$i')),
      ]);
      expect(target.readAsStringSync(), startsWith('write-'));
      expect(
        target.parent.listSync().where(
              (e) => e.path.endsWith(StorageConstants.atomicWriteTempSuffix),
            ),
        isEmpty,
      );
    });
  });

  group('Persistent Darkroom roll', () {
    test('every capture writes its files and survives an app restart',
        () async {
      final locations = createTestStorageLocations();
      final first = createTestContainer(locations: locations);
      await selectCalibrationBench(first);
      await _benchCapture(first, CaptureMode.singleRawDng);
      final taken = await _benchCapture(first, CaptureMode.singleFilmJpeg);
      expect(taken.captureStatus, isA<CaptureStatusSucceeded>());

      for (final name in <String>[
        StorageConstants.rollNegativeFileName,
        StorageConstants.rollDevelopedFileName,
        StorageConstants.rollPreviewJpegFileName,
        StorageConstants.rollRecipeFileName,
        StorageConstants.rollManifestFileName,
      ]) {
        expect(
          _frameFile(locations, _firstFrame, name).existsSync(),
          isTrue,
          reason: name,
        );
      }
      // RAW frames omit ungraded.bmp/ungraded.jpg (decoded on demand from negative.dng).
      expect(
        _frameFile(
          locations,
          _firstFrame,
          StorageConstants.rollUngradedFileName,
        ).existsSync(),
        isFalse,
      );
      expect(
        _frameFile(
          locations,
          _firstFrame,
          StorageConstants.rollUngradedJpegFileName,
        ).existsSync(),
        isFalse,
      );
      // The film-JPEG frame has no RAW negative.
      expect(
        _frameFile(
          locations,
          _secondFrame,
          StorageConstants.rollNegativeFileName,
        ).existsSync(),
        isFalse,
      );
      final index = File(
        _rollPath(locations, <String>[StorageConstants.rollIndexFileName]),
      );
      expect(index.lengthSync(), lessThan(_maxIndexBytesForTwoFrames));

      // "Restart": a fresh container on the same storage.
      final restarted = createTestContainer(locations: locations);
      final restored = restarted.read(filmicStudioControllerProvider);
      expect(restored.rollRestore, isA<RollRestored>());
      expect(
        restored.capturedRoll.map((frame) => frame.id),
        orderedEquals(<String>[_secondFrame, _firstFrame]),
      );
      expect(restored.damagedRollEntries, isEmpty);
      final original = taken.capturedRoll.last;
      final reloaded = restored.capturedRoll.last;
      expect(reloaded.captureMode, original.captureMode);
      expect(reloaded.stockPreset.id, original.stockPreset.id);
      expect(reloaded.recipeSnapshot.name, original.recipeSnapshot.name);
      expect(reloaded.lensFocalMm, original.lensFocalMm);
      expect(reloaded.lensApertureF, original.lensApertureF);
      expect(original.capturedAt, isNotNull);
      expect(reloaded.capturedAt, original.capturedAt);
      expect(reloaded.capturedAt!.isUtc, isTrue);
      expect(reloaded.shutterSpeedS, original.shutterSpeedS);
      expect(reloaded.jpegSizeBytes, original.jpegSizeBytes);
      expect(reloaded.dngSizeBytes, original.dngSizeBytes);
      expect(
        reloaded.summary.previewBmpBytes,
        orderedEquals(original.summary.previewBmpBytes),
      );
      expect(
        reloaded.summary.scopes.focusSharpnessScore,
        original.summary.scopes.focusSharpnessScore,
      );
      expect(
          reloaded.rawMetadata?.cfaPattern, original.rawMetadata?.cfaPattern);

      // Numbering continues after the restored frames.
      await selectCalibrationBench(restarted);
      final next = await _benchCapture(restarted, CaptureMode.singleFilmJpeg);
      expect(next.capturedRoll.first.id, _thirdFrame);
    });

    test(
      'restoring a roll does not read full negative, developed JPEG, or '
      'ungraded BMP blobs until explicitly requested',
      () async {
        final locations = createTestStorageLocations();
        final writer = createTestContainer(locations: locations);
        await selectCalibrationBench(writer);
        await _benchCapture(writer, CaptureMode.singleRawDng);
        await _benchCapture(writer, CaptureMode.singleFilmJpeg);

        final countingBlobs = _CountingCaptureRollBlobs(
          openCaptureRollBlobs(locations),
        );
        final restarted = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            captureRollStoreProvider.overrideWith(
              (ref) => CaptureRollStore(
                blobs: countingBlobs,
                bridge: ref.watch(filmicBridgeServiceProvider),
              ),
            ),
          ],
        );

        final restored = restarted.read(filmicStudioControllerProvider);
        expect(restored.capturedRoll, hasLength(2));
        expect(
          countingBlobs.readKeys,
          isNot(
            anyElement(
              endsWith(StorageConstants.rollNegativeFileName),
            ),
          ),
        );
        expect(
          countingBlobs.readKeys,
          isNot(
            anyElement(
              endsWith(StorageConstants.rollDevelopedFileName),
            ),
          ),
        );
        expect(
          countingBlobs.readKeys,
          isNot(
            anyElement(
              endsWith(StorageConstants.rollUngradedFileName),
            ),
          ),
        );
        expect(
          countingBlobs.existsKeys,
          contains(
            '$_firstFrame${StorageConstants.rollKeySeparator}'
            '${StorageConstants.rollNegativeFileName}',
          ),
        );
        expect(
          countingBlobs.existsKeys,
          contains(
            '$_firstFrame${StorageConstants.rollKeySeparator}'
            '${StorageConstants.rollDevelopedFileName}',
          ),
        );

        // Selecting the RAW frame and exporting its bundle loads its full
        // developed JPEG and DNG negative on demand.
        countingBlobs.resetCounts();
        final controller =
            restarted.read(filmicStudioControllerProvider.notifier);
        controller.selectCapturedFrame(1);
        final bundle = await controller.exportSelectedCaptureBundle();
        expect(bundle, isNotNull);
        expect(
          countingBlobs.readKeys,
          containsAll(<String>[
            '$_firstFrame${StorageConstants.rollKeySeparator}'
                '${StorageConstants.rollDevelopedFileName}',
            '$_firstFrame${StorageConstants.rollKeySeparator}'
                '${StorageConstants.rollNegativeFileName}',
          ]),
        );
      },
    );

    testWidgets(
      'a JPEG capture recorded after a DNG capture has null rawMetadata and '
      'clears inspectedDngMetadata',
      (tester) async {
        final container = createTestContainer();
        late final FilmicStudioState afterDng;
        late final FilmicStudioState afterJpeg;
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          afterDng = await _benchCapture(
            container,
            CaptureMode.singleRawDng,
          );
          afterJpeg = await _benchCapture(
            container,
            CaptureMode.singleFilmJpeg,
          );
        });
        expect(afterDng.capturedRoll.first.rawMetadata, isNotNull);
        expect(afterDng.inspectedDngMetadata, isNotNull);

        final jpegFrame = afterJpeg.capturedRoll.first;
        expect(jpegFrame.captureMode, CaptureMode.singleFilmJpeg);
        expect(jpegFrame.rawMetadata, isNull);
        expect(afterJpeg.inspectedDngMetadata, isNull);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: RawMetadataInspector(
                capture: jpegFrame,
                fallbackDngMetadata: afterDng.inspectedDngMetadata,
              ),
            ),
          ),
        );
        expect(find.text('Color Filter'), findsNothing);
        expect(find.text('Sensor'), findsNothing);

        // Switching selection back to the DNG frame restores its rawMetadata,
        // and selecting the JPEG frame again clears inspectedDngMetadata.
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.selectCapturedFrame(1);
        expect(
          container.read(filmicStudioControllerProvider).inspectedDngMetadata,
          isNotNull,
        );
        controller.selectCapturedFrame(0);
        expect(
          container.read(filmicStudioControllerProvider).inspectedDngMetadata,
          isNull,
        );
      },
    );

    testWidgets(
      'an unreadable manifest is listed as damaged, kept on disk, and kept in '
      'the index across later captures',
      (tester) async {
        final locations = createTestStorageLocations();
        late final File manifest;
        late final ProviderContainer restarted;
        late final FilmicStudioState restored;
        late final List<FlutterErrorDetails> reports;
        await tester.runAsync(() async {
          final first = createTestContainer(locations: locations);
          await selectCalibrationBench(first);
          await _benchCapture(first, CaptureMode.singleFilmJpeg);
          await _benchCapture(first, CaptureMode.singleFilmJpeg);

          manifest = _frameFile(
            locations,
            _firstFrame,
            StorageConstants.rollManifestFileName,
          );
          manifest.writeAsStringSync('{"format_version": 999}');
          // Strip v2 summary 'width' on _firstFrame to exercise legacy v1 manifest fallback.
          final indexFile = File(
            _rollPath(locations, <String>[StorageConstants.rollIndexFileName]),
          );
          final indexDoc =
              jsonDecode(indexFile.readAsStringSync()) as Map<String, Object?>;
          final indexFrames = (indexDoc['frames']! as List<Object?>)
              .cast<Map<String, Object?>>();
          for (final entry in indexFrames) {
            if (entry['id'] == _firstFrame) {
              entry.remove('width');
            }
          }
          indexFile.writeAsStringSync(jsonEncode(indexDoc));

          restarted = createTestContainer(locations: locations);
          final result = _collectReports(
            () => restarted.read(filmicStudioControllerProvider),
          );
          restored = result.$1;
          reports = result.$2;
        });
        expect(reports, hasLength(1));
        expect(reports.single.exception.toString(), contains(_firstFrame));
        expect(
          restored.capturedRoll.map((frame) => frame.id),
          orderedEquals(<String>[_secondFrame]),
        );
        expect(restored.damagedRollEntries, hasLength(1));
        final damaged = restored.damagedRollEntries.single;
        expect(damaged.id, _firstFrame);
        expect(damaged.kind, RollDamageKind.manifestUnreadable);
        expect(damaged.location, manifest.path);
        expect(manifest.existsSync(), isTrue);

        restarted
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.darkroom);
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: restarted,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('damaged_roll_item_$_firstFrame')),
          findsOneWidget,
        );

        // A later capture rewrites the index without forgetting the damaged
        // entry, and never reuses its number.
        late final FilmicStudioState next;
        late final FilmicStudioState again;
        await tester.runAsync(() async {
          await selectCalibrationBench(restarted);
          next = await _benchCapture(restarted, CaptureMode.singleFilmJpeg);
          again = _restart(locations).$1;
        });
        expect(next.capturedRoll.first.id, _thirdFrame);
        expect(
          again.damagedRollEntries.map((entry) => entry.id),
          orderedEquals(<String>[_firstFrame]),
        );
        expect(again.capturedRoll, hasLength(2));
      },
    );

    test('an unreadable roll index is moved aside intact and reported',
        () async {
      final locations = createTestStorageLocations();
      final first = createTestContainer(locations: locations);
      await selectCalibrationBench(first);
      await _benchCapture(first, CaptureMode.singleFilmJpeg);

      final index = File(
        _rollPath(locations, <String>[StorageConstants.rollIndexFileName]),
      );
      const garbage = 'not json at all';
      index.writeAsStringSync(garbage);

      final restarted = createTestContainer(locations: locations);
      final (restored, reports) = _collectReports(
        () => restarted.read(filmicStudioControllerProvider),
      );
      expect(reports, hasLength(1));
      expect(restored.capturedRoll, isEmpty);
      final damaged = restored.damagedRollEntries.single;
      expect(damaged.kind, RollDamageKind.indexUnreadable);
      expect(File(damaged.location).readAsStringSync(), garbage);
      expect(index.existsSync(), isFalse);

      // The old frame folder is not overwritten by the next capture.
      await selectCalibrationBench(restarted);
      final next = await _benchCapture(restarted, CaptureMode.singleFilmJpeg);
      expect(next.capturedRoll.first.id, _secondFrame);
    });
  });
}
