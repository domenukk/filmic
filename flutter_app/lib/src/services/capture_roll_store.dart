import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../rust/api.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'capture_roll_blobs.dart';
import 'capture_roll_index.dart';
import 'capture_roll_payload_io.dart';
import 'filmic_bridge_service.dart';
import 'pending_photo_capture_store.dart';
import 'pending_video_recording_store.dart';

export 'capture_roll_payload_io.dart'
    show NativeRollFileCopier, UngradedPreviewDevelopFn;
export 'pending_photo_capture_store.dart';
export 'pending_video_recording_store.dart';

part 'capture_roll_store_pending_captures.dart';
part 'capture_roll_store_stack_and_prune.dart';
part 'capture_roll_store_restore.dart';

/// Coalesces overlapping writes to a single small JSON blob (such as
/// `camera_session.json` or `studio_settings.json`) so rapid slider drags
/// never run concurrent atomic temp-file writes and only flush the latest state.
final class _CoalescedJsonBlobWriter {
  _CoalescedJsonBlobWriter(this._blobs, this._key);

  final CaptureRollBlobs _blobs;
  final String _key;
  bool _inFlight = false;
  Uint8List? _pendingBytes;
  Completer<void>? _pendingCompleter;

  Future<void> writeLatest(Uint8List bytes) {
    if (_inFlight) {
      _pendingBytes = bytes;
      return (_pendingCompleter ??= Completer<void>()).future;
    }
    _inFlight = true;
    var completedSync = false;
    final initial = _blobs.write(_key, bytes).whenComplete(() {
      completedSync = true;
      _drainNext();
    });
    if (completedSync && !_inFlight) {
      return initial;
    }
    return initial;
  }

  void _drainNext() {
    final nextBytes = _pendingBytes;
    final nextCompleter = _pendingCompleter;
    _pendingBytes = null;
    _pendingCompleter = null;
    if (nextBytes == null) {
      _inFlight = false;
      return;
    }
    _blobs.write(_key, nextBytes).then<void>(
      (_) {
        nextCompleter?.complete();
        _drainNext();
      },
      onError: (Object err, StackTrace st) {
        nextCompleter?.completeError(err, st);
        _drainNext();
      },
    );
  }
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
    UngradedPreviewDevelopFn? developUngradedPreview,
  })  : _blobs = blobs,
        _bridge = bridge,
        _payloadIo = CaptureRollPayloadIo(
          blobs: blobs,
          bridge: bridge,
          developUngradedPreview: developUngradedPreview,
        ),
        _cameraSessionWriter = _CoalescedJsonBlobWriter(
          blobs,
          StorageConstants.cameraSessionFileName,
        ),
        _rollSessionWriter = _CoalescedJsonBlobWriter(
          blobs,
          FilmRollSessionJsonKeys.sessionFileName,
        ),
        _studioSettingsWriter = _CoalescedJsonBlobWriter(
          blobs,
          StorageConstants.studioSettingsFileName,
        );

  final CaptureRollBlobs _blobs;
  final FilmicBridgeService _bridge;
  final CaptureRollPayloadIo _payloadIo;
  final _CoalescedJsonBlobWriter _cameraSessionWriter;
  final _CoalescedJsonBlobWriter _rollSessionWriter;
  final _CoalescedJsonBlobWriter _studioSettingsWriter;

  /// Raw index entries (newest first), kept verbatim so unreadable entries
  /// survive every index rewrite.
  final List<Map<String, Object?>> _entries = <Map<String, Object?>>[];

  /// Tracks the last persisted `poster.bmp` [Uint8List] per video clip key so
  /// frequent progress updates in [persistVideoRoll] only rewrite `video_roll_index.json`
  /// in $O(1)$ without re-writing unchanged poster bitmaps to disk.
  final Map<String, Uint8List> _persistedVideoPosters = <String, Uint8List>{};

  /// Soft-deleted video clips retained across active-only [persistVideoRoll] calls.
  final Map<String, VideoRollItem> _trashedVideoClipsById =
      <String, VideoRollItem>{};

  /// Latest full video clip snapshot (active + trashed) known to this store.
  List<VideoRollItem> _knownVideoClips = const <VideoRollItem>[];

  /// Pending photo captures journaled in `pending_captures_index.json` (oldest first).
  final List<PendingPhotoCaptureEntry> _pendingPhotoCaptures =
      <PendingPhotoCaptureEntry>[];

  /// Tail of serialized index/blob write operations (`null` when idle).
  Future<void>? _activeWriteTail;

  Future<T> _enqueueWrite<T>(Future<T> Function() action) {
    final prior = _activeWriteTail;
    if (prior == null) {
      var finishedSync = false;
      final resultFuture = action();
      Future<void>? tail;
      tail = resultFuture.then<void>(
        (_) {
          finishedSync = true;
          if (tail != null && identical(_activeWriteTail, tail)) {
            _activeWriteTail = null;
          }
        },
        onError: (Object _, StackTrace __) {
          finishedSync = true;
          if (tail != null && identical(_activeWriteTail, tail)) {
            _activeWriteTail = null;
          }
        },
      );
      if (!finishedSync) {
        _activeWriteTail = tail;
      }
      return resultFuture;
    }
    final completer = Completer<T>();
    Future<void>? chainedTail;
    chainedTail = prior
        .then<void>(
      (_) => _runQueuedWrite(action, completer),
      onError: (Object _, StackTrace __) => _runQueuedWrite(action, completer),
    )
        .then<void>((_) {
      if (chainedTail != null && identical(_activeWriteTail, chainedTail)) {
        _activeWriteTail = null;
      }
    });
    _activeWriteTail = chainedTail;
    return completer.future;
  }

  static Future<void> _runQueuedWrite<T>(
    Future<T> Function() action,
    Completer<T> completer,
  ) {
    try {
      return action().then<void>(
        completer.complete,
        onError: completer.completeError,
      );
    } on Object catch (err, st) {
      completer.completeError(err, st);
      return SynchronousFuture<void>(null);
    }
  }

  /// Number of newest frames whose `preview.jpg` thumbnails are loaded upfront
  /// on startup; older frames lazy-load their previews on demand via [readPreview].
  static const int eagerPreviewLimit = 4;

  /// Bounded in-memory LRU capacity for contact-sheet `preview.jpg` buffers.
  static const int maxResidentPreviews = 48;

  static const int _restoreBatchSize = 32;
  static const String _memoryUriShortPrefix = 'mem://';
  static const String _memoryUriLongPrefix = 'memory://';
  static const String _entryFilesKey = 'files';
  static const String _entryPreviewFileKey = 'preview';
  static const String _entryManifestFileKey = 'manifest';

  /// Returns `true` when [scopes] contains hydrated frame histogram, waveform,
  /// 2D `OKab` vectorscope, or 2D RGB parade data rather than an unhydrated
  /// cold-boot index-summary placeholder.
  static bool hasHydratedScopes(FrameScopes scopes) =>
      CaptureRollPayloadIo.hasHydratedScopes(scopes);

  /// Rebases a persisted iOS sandbox path onto the current app container when
  /// iOS assigns a new `/Containers/Data/Application/<UUID>/` directory across
  /// app updates or Xcode reinstalls. Non-iOS paths are returned unchanged.
  @visibleForTesting
  static String? rebaseIosContainerPath(
    String? persistedPath, {
    required String currentReferencePath,
  }) =>
      CaptureRollPayloadIo.rebaseIosContainerPath(
        persistedPath,
        currentReferencePath: currentReferencePath,
      );

  /// Persists the live camera's [PersistedCameraSession] (`activeStockId` and
  /// `activeRecipe`) to `camera_session.json`, serialized and coalesced.
  Future<void> persistCameraSession(PersistedCameraSession session) =>
      _cameraSessionWriter.writeLatest(
        CaptureRollPayloadIo.encodeUtf8(
          jsonEncode(session.toJson(_bridge.toJson)),
        ),
      );

  /// Loads the persisted [PersistedCameraSession], or `null` if absent or invalid.
  Future<PersistedCameraSession?> loadCameraSession() =>
      _blobs.read(StorageConstants.cameraSessionFileName).then((bytes) {
        if (bytes == null || bytes.isEmpty) {
          return null;
        }
        try {
          final decoded = jsonDecode(utf8.decode(bytes));
          if (decoded is Map<String, Object?>) {
            return PersistedCameraSession.tryFromJson(
              decoded,
              decodeRecipe: _bridge.resolveRecipeOrDefault,
            );
          }
          return null;
        } on Object catch (err, stack) {
          debugPrint('CaptureRollStore.loadCameraSession error: $err\n$stack');
          return null;
        }
      });

  /// Persists the S10 [FilmRollSession] to `film_roll_session.json`.
  Future<void> persistRollSession(FilmRollSession session) =>
      _rollSessionWriter.writeLatest(
        CaptureRollPayloadIo.encodeUtf8(jsonEncode(session.toJson())),
      );

  /// Persists camera, Film Lab, monitoring, and Settings preferences to `studio_settings.json`.
  Future<void> persistStudioSettings(PersistedStudioSettings settings) =>
      _studioSettingsWriter.writeLatest(
        CaptureRollPayloadIo.encodeUtf8(
          jsonEncode(settings.toJson(encodeRecipe: _bridge.toJson)),
        ),
      );

  /// Loads persisted [PersistedStudioSettings] from `studio_settings.json`, or `null` when absent.
  Future<PersistedStudioSettings?> loadStudioSettings() =>
      _blobs.read(StorageConstants.studioSettingsFileName).then((bytes) {
        if (bytes == null || bytes.isEmpty) {
          return null;
        }
        try {
          final decoded = jsonDecode(utf8.decode(bytes));
          if (decoded is Map<String, Object?>) {
            return PersistedStudioSettings.fromJson(
              decoded,
              decodeRecipe: _bridge.resolveRecipeOrDefault,
            );
          }
          return null;
        } on Object catch (err, stack) {
          debugPrint('CaptureRollStore.loadStudioSettings error: $err\n$stack');
          return null;
        }
      });

  /// Persists the camera [PinchZoomMode] preference into `studio_settings.json`
  /// while preserving any other existing settings in that file.
  Future<void> persistPinchZoomMode(PinchZoomMode mode) =>
      _blobs.read(StorageConstants.studioSettingsFileName).then((bytes) {
        final merged = <String, Object?>{};
        if (bytes != null && bytes.isNotEmpty) {
          try {
            final existing = jsonDecode(utf8.decode(bytes));
            if (existing is Map<String, Object?>) {
              merged.addAll(existing);
            }
          } on Object catch (err, stack) {
            debugPrint(
              'CaptureRollStore.persistPinchZoomMode merge error: $err\n$stack',
            );
          }
        }
        merged[StorageConstants.studioFormatVersionKey] =
            StorageConstants.studioSettingsFormatVersion;
        merged[StorageConstants.pinchZoomModeKey] = mode.name;
        return _blobs.write(
          StorageConstants.studioSettingsFileName,
          CaptureRollPayloadIo.encodeUtf8(jsonEncode(merged)),
        );
      });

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
        } on Object catch (err, stack) {
          debugPrint('CaptureRollStore.loadRollSession error: $err\n$stack');
          return const FilmRollSession.unloaded();
        }
      });

  /// Persists the S7 / S7b video clips and their pending/completed development state.
  ///
  /// Only writes a clip's `poster.bmp` blob when it has not yet been written (or when its
  /// [Uint8List] instance changed), so frequent progress updates only write
  /// `video_roll_index.json` in $O(1)$ blob writes without rewriting historical video posters.
  Future<void> persistVideoRoll(List<VideoRollItem> clips) => _enqueueWrite(() {
        final explicitIds = <String>{};
        for (final clip in clips) {
          explicitIds.add(clip.id);
          if (clip.isTrashed) {
            _trashedVideoClipsById[clip.id] = clip;
          } else {
            _trashedVideoClipsById.remove(clip.id);
          }
        }
        final mergedClips = <VideoRollItem>[
          ...clips,
          for (final trashed in _trashedVideoClipsById.values)
            if (!explicitIds.contains(trashed.id)) trashed,
        ];
        return _persistVideoRollLocked(mergedClips);
      });

  Future<void> _persistVideoRollLocked(List<VideoRollItem> clips) {
    _knownVideoClips = List<VideoRollItem>.unmodifiable(clips);
    final serializedClips = <Map<String, Object?>>[];
    Future<void> writeClipAt(int index) {
      if (index >= clips.length) {
        final payload = <String, Object?>{
          VideoRollJsonKeys.formatVersion:
              StorageConstants.rollIndexFormatVersion,
          VideoRollJsonKeys.clips: serializedClips,
        };
        return _blobs.write(
          StorageConstants.videoRollIndexFileName,
          CaptureRollPayloadIo.encodeUtf8(jsonEncode(payload)),
        );
      }
      final clip = clips[index];
      final posterKey =
          '${clip.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterJpegFileName}';
      final rawLogBytes = clip.rawLogPosterBmpBytes;
      final rawLogPosterKey = clip.is10BitLog &&
              ((rawLogBytes != null && rawLogBytes.isNotEmpty) ||
                  _persistedVideoPosters.containsKey(
                    '${clip.effectiveStackId}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoRawLogPosterFileName}',
                  ))
          ? '${clip.effectiveStackId}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoRawLogPosterFileName}'
          : null;
      serializedClips.add(
        clip.toJson(
          posterKey: posterKey,
          rawLogPosterKey: rawLogPosterKey,
          encodeRecipe: _bridge.toJson,
        ),
      );
      final posterBytes = clip.posterBmpBytes;
      final Future<void> writePoster = (posterBytes.isEmpty ||
              identical(_persistedVideoPosters[posterKey], posterBytes))
          ? SynchronousFuture<void>(null)
          : _blobs.write(posterKey, posterBytes).then((_) {
              _persistedVideoPosters[posterKey] = posterBytes;
            });
      return writePoster.then((_) {
        if (rawLogPosterKey == null ||
            rawLogBytes == null ||
            rawLogBytes.isEmpty ||
            identical(_persistedVideoPosters[rawLogPosterKey], rawLogBytes)) {
          return writeClipAt(index + 1);
        }
        return _blobs.write(rawLogPosterKey, rawLogBytes).then((_) {
          _persistedVideoPosters[rawLogPosterKey] = rawLogBytes;
          return writeClipAt(index + 1);
        });
      });
    }

    return writeClipAt(0);
  }

  /// Permanently removes [clip] from `video_roll_index.json` and deletes its
  /// stored poster blob.
  Future<void> deleteVideoClipPermanently(
    VideoRollItem clip, [
    List<VideoRollItem>? remainingAllClips,
  ]) =>
      _enqueueWrite(() {
        _trashedVideoClipsById.remove(clip.id);
        final sourceClips = remainingAllClips ?? _knownVideoClips;
        final filtered = <VideoRollItem>[
          for (final existing in sourceClips)
            if (existing.id != clip.id) existing,
        ];
        for (final existing in filtered) {
          if (existing.isTrashed) {
            _trashedVideoClipsById[existing.id] = existing;
          } else {
            _trashedVideoClipsById.remove(existing.id);
          }
        }
        final posterJpgKey =
            '${clip.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterJpegFileName}';
        final posterBmpKey =
            '${clip.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterFileName}';
        final rawLogKey =
            '${clip.effectiveStackId}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoRawLogPosterFileName}';
        final sharesSourceVideo = clip.videoFilePath.isNotEmpty &&
            filtered.any((other) => other.videoFilePath == clip.videoFilePath);
        final sharesSidecar = clip.xmpSidecarPath != null &&
            clip.xmpSidecarPath!.isNotEmpty &&
            filtered
                .any((other) => other.xmpSidecarPath == clip.xmpSidecarPath);
        final sharesStackLogPoster = filtered.any(
          (other) => other.effectiveStackId == clip.effectiveStackId,
        );
        _persistedVideoPosters
          ..remove(posterJpgKey)
          ..remove(posterBmpKey);
        if (!sharesStackLogPoster) {
          _persistedVideoPosters.remove(rawLogKey);
        }
        return _persistVideoRollLocked(filtered).then(
          (_) => _payloadIo.deleteVideoClipPayloads(
            clip,
            keepSharedSourceVideo: sharesSourceVideo,
            keepSharedSidecar: sharesSidecar,
            keepSharedLogPoster: sharesStackLogPoster,
          ),
        );
      });

  /// Loads the persisted S7 / S7b video clips from `video_roll_index.json`.
  Future<List<VideoRollItem>> loadVideoRoll() =>
      _blobs.read(StorageConstants.videoRollIndexFileName).then((bytes) {
        if (bytes == null || bytes.isEmpty) {
          return const <VideoRollItem>[];
        }
        try {
          final decoded = jsonDecode(utf8.decode(bytes));
          if (decoded is! Map<String, Object?>) {
            return const <VideoRollItem>[];
          }
          final rawClips = decoded[VideoRollJsonKeys.clips];
          if (rawClips is! List<Object?>) {
            return const <VideoRollItem>[];
          }
          final rawList = rawClips.whereType<Map<String, Object?>>().toList();
          Future<List<VideoRollItem>> restoreClipsAt(
            int index,
            List<VideoRollItem> accumulated,
          ) {
            if (index >= rawList.length) {
              _trashedVideoClipsById.clear();
              for (final clip in accumulated) {
                if (clip.isTrashed) {
                  _trashedVideoClipsById[clip.id] = clip;
                }
              }
              _knownVideoClips = List<VideoRollItem>.unmodifiable(accumulated);
              return SynchronousFuture<List<VideoRollItem>>(accumulated);
            }
            final raw = rawList[index];
            final posterKey = raw[VideoRollJsonKeys.posterKey];
            final clipIdRaw = raw[VideoRollJsonKeys.id];
            final Future<Uint8List?> readPoster =
                posterKey is String && posterKey.isNotEmpty
                    ? _blobs.read(posterKey).then((primaryBytes) {
                        if (primaryBytes != null || clipIdRaw is! String) {
                          return primaryBytes;
                        }
                        final fallbackKey = posterKey.endsWith(
                          StorageConstants.rollVideoPosterJpegFileName,
                        )
                            ? '$clipIdRaw${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterFileName}'
                            : '$clipIdRaw${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterJpegFileName}';
                        return _blobs.read(fallbackKey);
                      })
                    : SynchronousFuture<Uint8List?>(null);
            final rawLogKey = raw[VideoRollJsonKeys.rawLogPosterKey];
            final Future<Uint8List?> readRawLogPoster =
                rawLogKey is String && rawLogKey.isNotEmpty
                    ? _blobs.read(rawLogKey)
                    : SynchronousFuture<Uint8List?>(null);
            return readPoster.then(
              (posterBytes) => readRawLogPoster.then((rawLogBytes) {
                final resolvedPoster = posterBytes ?? Uint8List(0);
                if (posterKey is String &&
                    posterKey.isNotEmpty &&
                    resolvedPoster.isNotEmpty) {
                  _persistedVideoPosters[posterKey] = resolvedPoster;
                }
                if (rawLogKey is String &&
                    rawLogKey.isNotEmpty &&
                    rawLogBytes != null &&
                    rawLogBytes.isNotEmpty) {
                  _persistedVideoPosters[rawLogKey] = rawLogBytes;
                }
                final item = VideoRollItem.tryFromJson(
                  raw,
                  posterBmpBytes: resolvedPoster,
                  rawLogPosterBmpBytes: rawLogBytes,
                  decodeRecipe: _bridge.resolveRecipeOrDefault,
                );
                if (item != null) {
                  final referencePath =
                      _blobs.describe(StorageConstants.videoRollIndexFileName);
                  final rebasedVideoPath =
                      CaptureRollPayloadIo.rebaseIosContainerPath(
                            item.videoFilePath,
                            currentReferencePath: referencePath,
                          ) ??
                          item.videoFilePath;
                  final rebasedDevelopedPath =
                      CaptureRollPayloadIo.rebaseIosContainerPath(
                    item.developedVideoPath,
                    currentReferencePath: referencePath,
                  );
                  final rebasedXmpPath =
                      CaptureRollPayloadIo.rebaseIosContainerPath(
                    item.xmpSidecarPath,
                    currentReferencePath: referencePath,
                  );
                  accumulated.add(
                    item.copyWith(
                      videoFilePath: rebasedVideoPath,
                      developedVideoPath: rebasedDevelopedPath,
                      xmpSidecarPath: rebasedXmpPath,
                    ),
                  );
                }
                return restoreClipsAt(index + 1, accumulated);
              }),
            );
          }

          return restoreClipsAt(0, <VideoRollItem>[]);
        } on Object catch (err, stack) {
          debugPrint('CaptureRollStore.loadVideoRoll error: $err\n$stack');
          return const <VideoRollItem>[];
        }
      });

  /// Loads studio settings, camera session, roll session, video roll, and photo
  /// roll progressively:
  /// 1. Awaits any in-flight [_activeWriteTail] so [_entries] and `roll_index.json`
  ///    never race an active [_enqueueWrite] mutation.
  /// 2. Loads `studio_settings.json`, `camera_session.json`, and `film_roll_session.json`
  ///    in parallel first and invokes [onSettingsRestored] immediately.
  /// 3. Restores the newest frame (`#0`) first and invokes [onInitialFrameRestored]
  ///    so Viewfinder and Darkroom render within `< 80 ms`.
  /// 4. Restores remaining frames in parallel batches of [CaptureRollStore._restoreBatchSize],
  ///    keeping `preview.bmp` lazy beyond [CaptureRollStore.eagerPreviewLimit].
  Future<RestoredRoll> load({
    void Function(
      PersistedStudioSettings? studioSettings,
      PersistedCameraSession? cameraSession,
      FilmRollSession filmRollSession,
    )? onSettingsRestored,
    void Function(CapturedFrameRecord firstFrame)? onInitialFrameRestored,
  }) =>
      _drainActiveWrites().then(
        (_) => _loadAfterWritesDrained(
          onSettingsRestored: onSettingsRestored,
          onInitialFrameRestored: onInitialFrameRestored,
        ),
      );

  /// Alias for [load] restoring persisted settings, video clips, and photo stacks.
  Future<RestoredRoll> restore({
    void Function(
      PersistedStudioSettings? studioSettings,
      PersistedCameraSession? cameraSession,
      FilmRollSession filmRollSession,
    )? onSettingsRestored,
    void Function(CapturedFrameRecord firstFrame)? onInitialFrameRestored,
  }) =>
      load(
        onSettingsRestored: onSettingsRestored,
        onInitialFrameRestored: onInitialFrameRestored,
      );

  /// Writes [record]'s files from [developed] and adds (or, for a re-developed
  /// frame, replaces) its index entry. Throws on any storage or encoding failure.
  Future<void> persist(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed, {
    bool writeNegativeFile = true,
    bool writeDevelopedJpegFile = true,
    bool writeOriginalJpegFile = true,
    bool hasExternalOriginalJpeg = false,
    Uint8List? originalJpegBytes,
  }) =>
      _persistImpl(
        record,
        developed,
        writeNegativeFile: writeNegativeFile,
        writeDevelopedJpegFile: writeDevelopedJpegFile,
        writeOriginalJpegFile: writeOriginalJpegFile,
        hasExternalOriginalJpeg: hasExternalOriginalJpeg,
        originalJpegBytes: originalJpegBytes,
      );

  /// Updates [record]'s persisted save/export metadata in `roll_index.json`
  /// without rewriting its image or negative blobs.
  Future<void> updateFrameSaveMetadata(CapturedFrameRecord record) =>
      _enqueueWrite(() {
        final idx =
            _entries.indexWhere((raw) => rawRollEntryId(raw) == record.id);
        if (idx < 0) {
          return SynchronousFuture<void>(null);
        }
        _entries[idx] = CaptureRollPayloadIo.applyFrameSaveMetadata(
          _entries[idx],
          record,
        );
        return _payloadIo.writeRollIndex(_entries);
      });

  /// Updates persisted `negativeSizeBytes` in `roll_index.json` across [rawOwnerId]
  /// and every stacked sibling render sharing its RAW `.dng` negative.
  Future<void> updateSharedNegativeSizeBytes({
    required String rawOwnerId,
    required int negativeSizeBytes,
  }) =>
      _enqueueWrite(() {
        const negativeSizeKey = 'negativeSizeBytes';
        var mutated = false;
        for (var i = 0; i < _entries.length; i++) {
          final entry = _entries[i];
          final matchesStack = rawRollEntryId(entry) == rawOwnerId ||
              rawRollEntryRawOwnerId(entry) == rawOwnerId;
          if (matchesStack && rawRollEntryNegativeKey(entry) != null) {
            _entries[i] = <String, Object?>{
              ...entry,
              negativeSizeKey: negativeSizeBytes,
            };
            mutated = true;
          }
        }
        if (!mutated) {
          return SynchronousFuture<void>(null);
        }
        return _payloadIo.writeRollIndex(_entries);
      });

  /// Updates [record]'s editable metadata (`userCaption`, `capturedAt`,
  /// `utcOffsetMinutes`, `gps`, `exportBasename`, `hasUnsavedEdits`) in
  /// `roll_index.json` and `<frameId>/manifest.json`, and losslessly re-stamps
  /// EXIF/XMP in stored `developed.jpg`/`developed.webp` and `negative.dng` blobs.
  Future<({int? developedSizeBytes, int? negativeSizeBytes})?>
      updateFrameEditableMetadata(CapturedFrameRecord record) => _enqueueWrite(
            () => _payloadIo.updateFrameEditableMetadata(
              record: record,
              entries: _entries,
            ),
          );

  /// Persists a new stacked render [record] sharing `<record.effectiveRawOwnerId>/negative.dng`
  /// without rewriting or duplicating the shared DNG negative.
  Future<void> persistStackedRender(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed,
  ) =>
      persist(
        record,
        developed,
        writeNegativeFile: false,
        writeOriginalJpegFile: false,
      );

  /// Transitions [id] into an undeveloped `isRawOnly: true` state, deleting
  /// `<id>/developed.{jpg,webp}` while keeping `<effectiveRawOwnerId>/negative.dng`
  /// and `<id>/preview.jpg` intact.
  Future<CapturedFrameRecord?> convertCaptureToRawOnly(
    String id, {
    Uint8List? ungradedPreviewBmpOrJpeg,
    CapturedFrameRecord? currentRecord,
  }) =>
      _enqueueWrite(() {
        _payloadIo.invalidateUngradedPreviewCache(id);
        return _payloadIo.convertCaptureToRawOnly(
          frameId: id,
          entries: _entries,
          ungradedPreviewBmpOrJpeg: ungradedPreviewBmpOrJpeg,
          currentRecord: currentRecord,
        );
      });

  /// Permanently removes [frameId] from `roll_index.json` with reference-counted
  /// shared-RAW cleanup across surviving active and trashed siblings.
  Future<void> deleteFramePermanently(String frameId) => frameId.isEmpty
      ? SynchronousFuture<void>(null)
      : _enqueueWrite(() {
          _payloadIo.invalidateUngradedPreviewCache(frameId);
          return _payloadIo.deleteFramesRefCounted(
            deletedIds: <String>{frameId},
            entries: _entries,
          );
        });

  /// Permanently removes [frameIds] in a single reference-counted `roll_index.json` commit.
  Future<void> deleteFramesPermanently(Iterable<String> frameIds) {
    final ids = frameIds.where((id) => id.isNotEmpty).toSet();
    return ids.isEmpty
        ? SynchronousFuture<void>(null)
        : _enqueueWrite(() {
            for (final id in ids) {
              _payloadIo.invalidateUngradedPreviewCache(id);
            }
            return _payloadIo.deleteFramesRefCounted(
              deletedIds: ids,
              entries: _entries,
            );
          });
  }

  /// Stack-aware zero-RAM soft-prune across [records], skipping any `isRawOnly`
  /// or unrendered group and updating all siblings sharing `effectiveRawOwnerId`.
  Future<({List<CapturedFrameRecord> prunedRecords, int reclaimedBytes})>
      softPruneFrameNegatives(List<CapturedFrameRecord> records) =>
          _enqueueWrite(
            () => _payloadIo.softPruneFrameNegatives(
              records: records,
              entries: _entries,
            ),
          );

  /// Restores soft-pruned `<rawOwnerId>/negative.pruned.dng` -> `<rawOwnerId>/negative.dng`
  /// across all surviving siblings of each owner in [prePruneSnapshots].
  Future<List<CapturedFrameRecord>> restorePrunedFrameNegatives(
    List<CapturedFrameRecord> prePruneSnapshots,
  ) =>
      _enqueueWrite(
        () => _payloadIo.restorePrunedFrameNegatives(
          prePruneSnapshots: prePruneSnapshots,
          entries: _entries,
        ),
      );

  /// Permanently deletes soft-pruned `<rawOwnerId>/negative.pruned.dng` blobs for [frameIds].
  Future<void> purgePrunedFrameNegatives(Iterable<String> frameIds) =>
      _enqueueWrite(
        () => _payloadIo.purgePrunedFrameNegatives(frameIds, entries: _entries),
      );

  /// Scans `rollDir` subdirectories for `*.pruned.dng` files, deletes them
  /// permanently, and returns exact reclaimed bytes (`int reclaimedBytes`).
  Future<int> reclaimPrunedNegatives() => _enqueueWrite(
        () => _payloadIo.reclaimPrunedNegatives(entries: _entries),
      );

  /// Resolves real filesystem save paths for [frameId]'s developed photo and optional DNG.
  Future<({String? jpegPath, String? dngPath})?> loadSavePaths(
    String frameId, {
    required bool hasNegative,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
  }) =>
      _loadSavePathsImpl(
        frameId,
        hasNegative: hasNegative,
        photoFormat: photoFormat,
      );

  /// Loads the compact graded `preview.jpg` (or legacy `preview.bmp`) of [frameId] on demand.
  Future<Uint8List?> readPreview(String frameId) => _readPreviewImpl(frameId);

  /// Lazily reads `<frameId>/manifest.json` on demand and returns its persisted [FrameScopes].
  Future<FrameScopes?> loadFrameScopesFromManifest(String frameId) =>
      _loadFrameScopesFromManifestImpl(frameId);

  /// Loads the full-resolution developed photo (`developed.jpg` or `developed.webp`) of [frameId].
  Future<Uint8List> readDevelopedJpeg(String frameId) =>
      _readDevelopedJpegImpl(frameId);

  /// Loads (or generates on demand) the ungraded preview of [frameId].
  Future<Uint8List> readUngradedPreview(String frameId) =>
      _readUngradedPreviewImpl(frameId);

  /// Loads the 16-bit DNG negative of [frameId] (or its shared `<rawOwnerId>/negative.dng`).
  Future<Uint8List?> readNegative(String frameId) => _readNegativeImpl(frameId);

  /// Loads the original ungraded camera JPEG of [frameId] (or its shared `<rawOwnerId>/original.jpg`).
  Future<Uint8List?> readOriginalJpeg(String frameId) =>
      _readOriginalJpegImpl(frameId);

  /// Resolves storage paths for [frameId]'s developed photo, DNG negative, and original JPEG.
  ({String jpegPath, String? dngPath, String? originalJpegPath})
      describeFramePaths(
    String frameId, {
    required bool hasNegative,
    bool hasOriginalJpeg = false,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
  }) =>
          _describeFramePathsImpl(
            frameId,
            hasNegative: hasNegative,
            hasOriginalJpeg: hasOriginalJpeg,
            photoFormat: photoFormat,
          );
}
