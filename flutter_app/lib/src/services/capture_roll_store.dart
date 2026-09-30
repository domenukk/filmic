import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../rust/api.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import 'capture_roll_blobs.dart';
import 'capture_roll_index.dart';
import 'filmic_bridge_service.dart';
import 'hardware_camera_models.dart';

/// Frames restored from storage at startup.
final class RestoredRoll {
  const RestoredRoll({
    required this.frames,
    required this.damaged,
    required this.nextFrameNumber,
    this.filmRollSession = const FilmRollSession.unloaded(),
  });

  /// Readable frames, newest first.
  final List<CapturedFrameRecord> frames;

  /// Entries that exist in storage but could not be restored.
  final List<DamagedRollEntry> damaged;

  /// Next unused capture number: above every frame folder in storage
  /// (restored, damaged, or unindexed), so a new frame never overwrites one.
  final int nextFrameNumber;

  /// Restored S10 film roll session state.
  final FilmRollSession filmRollSession;
}

/// Persistent Darkroom roll: per frame the DNG negative (when there is one),
/// developed JPEG, graded and ungraded previews, `.filmic` recipe sidecar and
/// Rust-encoded `manifest.json`, plus `roll_index.json` listing file keys.
///
/// Frame files are written before the index, and every write is atomic, so
/// the index never references a half-written frame.
final class CaptureRollStore {
  CaptureRollStore({
    required CaptureRollBlobs blobs,
    required FilmicBridgeService bridge,
  })  : _blobs = blobs,
        _bridge = bridge;

  final CaptureRollBlobs _blobs;
  final FilmicBridgeService _bridge;

  /// Raw index entries (newest first), kept verbatim so unreadable entries
  /// survive every index rewrite.
  final List<Map<String, Object?>> _entries = <Map<String, Object?>>[];

  /// Persists the S10 [FilmRollSession] to `film_roll_session.json`.
  Future<void> persistRollSession(FilmRollSession session) => _blobs.write(
        FilmRollSessionJsonKeys.sessionFileName,
        _utf8(jsonEncode(session.toJson())),
      );

  /// Loads the persisted S10 [FilmRollSession], or [FilmRollSession.unloaded] if absent.
  Future<FilmRollSession> loadRollSession() =>
      _blobs.read(FilmRollSessionJsonKeys.sessionFileName).then((bytes) {
        if (bytes == null || bytes.isEmpty) {
          return const FilmRollSession.unloaded();
        }
        try {
          final decoded = jsonDecode(utf8.decode(bytes));
          if (decoded is Map<String, Object?>) {
            return FilmRollSession.fromJson(decoded);
          }
          return const FilmRollSession.unloaded();
        } on Object {
          return const FilmRollSession.unloaded();
        }
      });

  /// Loads the roll index and the summary of every frame it lists.
  ///
  /// Full-resolution DNG negatives, developed JPEGs, and ungraded previews stay
  /// in roll storage and are only checked for existence here; their bytes are
  /// loaded on demand via [readDevelopedJpeg], [readNegative], and
  /// [readUngradedPreview].
  Future<RestoredRoll> load() {
    _entries.clear();
    final damaged = <DamagedRollEntry>[];
    final frames = <CapturedFrameRecord>[];
    Future<RestoredRoll> finish() => _nextFrameNumber().then(
          (nextFrameNumber) => loadRollSession().then(
            (filmRollSession) => RestoredRoll(
              frames: frames,
              damaged: damaged,
              nextFrameNumber: nextFrameNumber,
              filmRollSession: filmRollSession,
            ),
          ),
        );
    return _blobs.read(StorageConstants.rollIndexFileName).then((indexBytes) {
      if (indexBytes == null) {
        return finish();
      }
      try {
        _entries.addAll(rollIndexFrames(jsonDecode(utf8.decode(indexBytes))));
      } on FormatException catch (err) {
        return _moveAsideUnreadableIndex(err).then((entry) {
          damaged.add(entry);
          return finish();
        });
      }
      Future<RestoredRoll> restoreAt(int position) {
        if (position >= _entries.length) {
          return finish();
        }
        return _restore(_entries[position], position).then((outcome) {
          switch (outcome) {
            case _Restored(:final record):
              frames.add(record);
            case _Damaged(:final entry):
              _report(entry);
              damaged.add(entry);
          }
          return restoreAt(position + 1);
        });
      }

      return restoreAt(0);
    });
  }

  Future<int> _nextFrameNumber() => _blobs.topLevelNames().then((topLevel) {
        var highest = 0;
        for (final name in <String?>{
          ...topLevel,
          ..._entries.map(rawRollEntryId),
        }.nonNulls) {
          final number = parseRollFrameNumber(name);
          if (number != null && number > highest) {
            highest = number;
          }
        }
        return highest + 1;
      });

  /// Writes [record]'s files from [developed] and adds (or, for a re-developed
  /// frame, replaces) its index entry. Throws on any storage or encoding failure.
  Future<void> persist(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed, {
    bool writeNegativeFile = true,
  }) {
    final negative = developed.dngBytes;
    final hasNegative = (negative != null && negative.isNotEmpty) ||
        (!writeNegativeFile && record.summary.hasNegative);
    final files = RollFrameFiles.forFrame(record.id, hasNegative: hasNegative);
    final manifestJson = encodeDevelopedFrameManifest(
      manifest: buildDevelopedFrameManifest(
        width: developed.width,
        height: developed.height,
        executionBackend: developed.executionBackend,
        processingTimeMs: developed.processingTimeMs,
        scopes: developed.scopes,
        rawMetadata: record.rawMetadata,
      ),
    );
    final negativeSizeBytes = hasNegative
        ? (writeNegativeFile && negative != null
            ? negative.length
            : record.summary.negativeSizeBytes)
        : null;
    final entry = RollIndexEntry(
      id: record.id,
      label: record.timestampIso,
      captureMode: record.captureMode.name,
      stockId: record.stockPreset.id.name,
      shutterSpeedS: record.shutterSpeedS,
      focusDistanceM: record.focusDistanceM,
      lensPreset: record.lensPreset.name,
      captureTier: record.captureTier?.name,
      fallbackReason: record.fallbackReason,
      files: files,
      developedSizeBytes: developed.jpegBytes.length,
      negativeSizeBytes: negativeSizeBytes,
    ).toJson();
    if (record.rollNumber != null) {
      entry[FilmRollSessionJsonKeys.rollNumber] = record.rollNumber;
    }
    if (record.rollFrameNumber != null) {
      entry[FilmRollSessionJsonKeys.rollFrameNumber] = record.rollFrameNumber;
    }
    if (record.rollCharacterBypassed) {
      entry[FilmRollSessionJsonKeys.rollCharacterBypassed] = true;
    }

    final negativeKey = files.negative;
    final Future<void> writeNegative =
        (writeNegativeFile && negative != null && negative.isNotEmpty && negativeKey != null)
            ? _blobs.write(negativeKey, negative)
            : SynchronousFuture<void>(null);

    return writeNegative
        .then((_) => _blobs.write(files.developed, developed.jpegBytes))
        .then((_) => _blobs.write(files.preview, developed.previewBmpBytes))
        .then((_) => _blobs.write(files.ungraded, developed.ungradedBmpBytes))
        .then(
          (_) => _blobs.write(
            files.recipe,
            _utf8(_bridge.toJson(record.recipeSnapshot)),
          ),
        )
        .then((_) => _blobs.write(files.manifest, _utf8(manifestJson)))
        .then((_) {
          final existing =
              _entries.indexWhere((raw) => rawRollEntryId(raw) == record.id);
          if (existing >= 0) {
            _entries[existing] = entry;
          } else {
            _entries.insert(0, entry);
          }
          return _blobs.write(
            StorageConstants.rollIndexFileName,
            _utf8(jsonEncode(rollIndexDocument(_entries))),
          );
        });
  }

  /// Loads the full-resolution developed JPEG of [frameId] on demand.
  Future<Uint8List> readDevelopedJpeg(String frameId) => _require(
        RollFrameFiles.forFrame(frameId, hasNegative: false).developed,
      );

  /// Loads the ungraded preview BMP of [frameId] on demand.
  Future<Uint8List> readUngradedPreview(String frameId) => _require(
        RollFrameFiles.forFrame(frameId, hasNegative: false).ungraded,
      );

  /// Loads the 16-bit DNG negative of [frameId] on demand, or `null` when the
  /// frame has no RAW negative.
  Future<Uint8List?> readNegative(String frameId) {
    final negativeKey =
        RollFrameFiles.forFrame(frameId, hasNegative: true).negative!;
    return _blobs.read(negativeKey);
  }

  Future<_RestoreOutcome> _restore(Map<String, Object?> raw, int position) {
    final RollIndexEntry entry;
    try {
      entry = RollIndexEntry.fromJson(raw);
    } on FormatException catch (err) {
      return SynchronousFuture<_RestoreOutcome>(
        _damaged(
          rawRollEntryId(raw) ?? '#$position',
          RollDamageKind.indexEntryInvalid,
          err.toString(),
          StorageConstants.rollIndexFileName,
        ),
      );
    }
    final files = entry.files;
    final keysToCheck = <String>[
      if (files.negative != null) files.negative!,
      files.developed,
      files.preview,
      files.ungraded,
      files.recipe,
      files.manifest,
    ];
    return _missingKeys(keysToCheck).then((missing) {
      if (missing.isNotEmpty) {
        return SynchronousFuture<_RestoreOutcome>(
          _damaged(
            entry.id,
            RollDamageKind.missingFile,
            missing.join(', '),
            missing.first,
          ),
        );
      }
      return _require(files.manifest).then((manifestBytes) {
        final DevelopedFrameManifest manifest;
        try {
          manifest = decodeDevelopedFrameManifest(
            json: utf8.decode(manifestBytes),
          );
        } on ManifestCodecError catch (err) {
          return SynchronousFuture<_RestoreOutcome>(
            _damaged(
              entry.id,
              RollDamageKind.manifestUnreadable,
              '${err.kind.name}: ${err.detail}',
              files.manifest,
            ),
          );
        } on FormatException catch (err) {
          return SynchronousFuture<_RestoreOutcome>(
            _damaged(
              entry.id,
              RollDamageKind.manifestUnreadable,
              err.toString(),
              files.manifest,
            ),
          );
        }
        return _require(files.recipe).then((recipeBytes) {
          final FilmRecipe recipe;
          try {
            recipe = _bridge.fromJson(utf8.decode(recipeBytes));
          } on Object catch (err) {
            return SynchronousFuture<_RestoreOutcome>(
              _damaged(
                entry.id,
                RollDamageKind.recipeUnreadable,
                err.toString(),
                files.recipe,
              ),
            );
          }
          final CaptureMode captureMode;
          final FilmStockId stockId;
          final FocalLensPreset lensPreset;
          final HardwareCameraCaptureTier? captureTier;
          try {
            captureMode = CaptureMode.values.byName(entry.captureMode);
            stockId = FilmStockId.values.byName(entry.stockId);
            lensPreset = FocalLensPreset.values.byName(entry.lensPreset);
            final tierName = entry.captureTier;
            captureTier = tierName == null
                ? null
                : HardwareCameraCaptureTier.values.byName(tierName);
          } on ArgumentError catch (err) {
            return SynchronousFuture<_RestoreOutcome>(
              _damaged(
                entry.id,
                RollDamageKind.indexEntryInvalid,
                err.toString(),
                StorageConstants.rollIndexFileName,
              ),
            );
          }
          final rawRollNumber = raw[FilmRollSessionJsonKeys.rollNumber];
          final rawRollFrameNumber =
              raw[FilmRollSessionJsonKeys.rollFrameNumber];
          final rawRollBypassed =
              raw[FilmRollSessionJsonKeys.rollCharacterBypassed];
          final preset = _bridge.presetForStock(stockId);
          return _require(files.preview).then(
            (previewBytes) => _Restored(
              CapturedFrameRecord(
                id: entry.id,
                timestampIso: entry.label,
                captureMode: captureMode,
                stockPreset: preset,
                recipeSnapshot: recipe,
                baseRecipeSnapshot: preset.recipe,
                developed: DevelopedFrameSummary(
                  width: manifest.width,
                  height: manifest.height,
                  previewBmpBytes: previewBytes,
                  scopes: manifest.scopes,
                  executionBackend: manifest.executionBackend,
                  processingTimeMs: manifest.processingTimeMs,
                  developedSizeBytes: entry.developedSizeBytes,
                  negativeSizeBytes: entry.negativeSizeBytes,
                ),
                shutterSpeedS: entry.shutterSpeedS,
                focusDistanceM: entry.focusDistanceM,
                lensPreset: lensPreset,
                rawMetadata: manifest.rawMetadata,
                captureTier: captureTier,
                fallbackReason: entry.fallbackReason,
                rollNumber: rawRollNumber is int ? rawRollNumber : null,
                rollFrameNumber: rawRollFrameNumber is int
                    ? rawRollFrameNumber
                    : parseRollFrameNumber(entry.id),
                rollCharacterBypassed: rawRollBypassed == true,
              ),
            ),
          );
        });
      });
    });
  }

  Future<List<String>> _missingKeys(List<String> keys) {
    final missing = <String>[];
    Future<List<String>> checkAt(int idx) {
      if (idx >= keys.length) {
        return SynchronousFuture<List<String>>(missing);
      }
      final key = keys[idx];
      return _blobs.exists(key).then((present) {
        if (!present) {
          missing.add(key);
        }
        return checkAt(idx + 1);
      });
    }

    return checkAt(0);
  }

  /// Moves an unreadable index aside (bytes untouched) so the next capture
  /// starts a fresh index without overwriting it.
  Future<DamagedRollEntry> _moveAsideUnreadableIndex(FormatException err) {
    final damagedKey = '${StorageConstants.rollIndexFileName}'
        '${StorageConstants.damagedFileSuffix}'
        '.${DateTime.now().millisecondsSinceEpoch}';
    return _blobs.move(StorageConstants.rollIndexFileName, damagedKey).then((_) {
      final entry = DamagedRollEntry(
        id: StorageConstants.rollIndexFileName,
        kind: RollDamageKind.indexUnreadable,
        detail: err.toString(),
        location: _blobs.describe(damagedKey),
      );
      _report(entry);
      return entry;
    });
  }

  _Damaged _damaged(
          String id, RollDamageKind kind, String detail, String key) =>
      _Damaged(
        DamagedRollEntry(
          id: id,
          kind: kind,
          detail: detail,
          location: _blobs.describe(key),
        ),
      );

  Future<Uint8List> _require(String key) => _blobs.read(key).then((bytes) {
        if (bytes == null) {
          throw StateError(
            'Roll file ${_blobs.describe(key)} disappeared while loading',
          );
        }
        return bytes;
      });

  static Uint8List _utf8(String text) => Uint8List.fromList(utf8.encode(text));

  static void _report(DamagedRollEntry entry) => FlutterError.reportError(
        FlutterErrorDetails(
          exception: StateError(
            '${entry.kind.label} for ${entry.id}: ${entry.detail}',
          ),
          library: StorageConstants.rollLocationName,
          context: ErrorDescription('while restoring ${entry.location}'),
        ),
      );
}

sealed class _RestoreOutcome {
  const _RestoreOutcome();
}

final class _Restored extends _RestoreOutcome {
  const _Restored(this.record);
  final CapturedFrameRecord record;
}

final class _Damaged extends _RestoreOutcome {
  const _Damaged(this.entry);
  final DamagedRollEntry entry;
}
