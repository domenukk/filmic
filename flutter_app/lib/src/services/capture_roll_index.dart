import '../core/constants/storage_constants.dart';

/// Prefix and zero-padded width of roll frame ids (`FRM-0007`).
const String rollFrameIdPrefix = 'FRM-';
const int rollFrameIdDigits = 4;

/// Formats the roll frame id for capture number [number].
String formatRollFrameId(int number) =>
    '$rollFrameIdPrefix${number.toString().padLeft(rollFrameIdDigits, '0')}';

/// Capture number of a roll frame id, or `null` if [id] is not a frame id.
int? parseRollFrameNumber(String id) => id.startsWith(rollFrameIdPrefix)
    ? int.tryParse(id.substring(rollFrameIdPrefix.length))
    : null;

/// JSON field names of `roll_index.json`.
abstract final class _Field {
  static const String formatVersion = 'formatVersion';
  static const String frames = 'frames';
  static const String id = 'id';
  static const String label = 'label';
  static const String captureMode = 'captureMode';
  static const String stockId = 'stockId';
  static const String shutterSpeedS = 'shutterSpeedS';
  static const String focusDistanceM = 'focusDistanceM';
  static const String lensPreset = 'lensPreset';
  static const String captureTier = 'captureTier';
  static const String fallbackReason = 'fallbackReason';
  static const String files = 'files';
  static const String developedSizeBytes = 'developedSizeBytes';
  static const String negativeSizeBytes = 'negativeSizeBytes';
  static const String negative = 'negative';
  static const String developed = 'developed';
  static const String preview = 'preview';
  static const String ungraded = 'ungraded';
  static const String recipe = 'recipe';
  static const String manifest = 'manifest';
}

/// Storage keys of one frame's files, relative to the roll location.
final class RollFrameFiles {
  const RollFrameFiles({
    required this.negative,
    required this.developed,
    required this.preview,
    required this.ungraded,
    required this.recipe,
    required this.manifest,
  });

  /// Standard layout under `<frameId>/`.
  factory RollFrameFiles.forFrame(String frameId, {required bool hasNegative}) {
    String key(String name) =>
        '$frameId${StorageConstants.rollKeySeparator}$name';
    return RollFrameFiles(
      negative: hasNegative ? key(StorageConstants.rollNegativeFileName) : null,
      developed: key(StorageConstants.rollDevelopedFileName),
      preview: key(StorageConstants.rollPreviewFileName),
      ungraded: key(StorageConstants.rollUngradedFileName),
      recipe: key(StorageConstants.rollRecipeFileName),
      manifest: key(StorageConstants.rollManifestFileName),
    );
  }

  /// DNG negative; `null` for frames developed without a RAW negative.
  final String? negative;
  final String developed;
  final String preview;
  final String ungraded;
  final String recipe;
  final String manifest;

  Map<String, Object?> toJson() => <String, Object?>{
        _Field.negative: negative,
        _Field.developed: developed,
        _Field.preview: preview,
        _Field.ungraded: ungraded,
        _Field.recipe: recipe,
        _Field.manifest: manifest,
      };
}

/// One frame of `roll_index.json`: capture settings plus file keys (never bytes).
///
/// Enum-valued fields are stored by Dart enum `name`.
final class RollIndexEntry {
  const RollIndexEntry({
    required this.id,
    required this.label,
    required this.captureMode,
    required this.stockId,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.lensPreset,
    required this.captureTier,
    required this.fallbackReason,
    required this.files,
    required this.developedSizeBytes,
    required this.negativeSizeBytes,
  });

  /// Parses an entry, throwing [FormatException] naming the offending field.
  /// Every file key must live inside the frame's own `<id>/` directory, and a
  /// negative key comes with its size (and only then).
  factory RollIndexEntry.fromJson(Map<String, Object?> json) {
    final id = _string(json, _Field.id);
    final filesJson = json[_Field.files];
    if (filesJson is! Map<String, Object?>) {
      throw FormatException('"${_Field.files}" is not an object', id);
    }
    String fileKey(String field) {
      final key = _string(filesJson, field);
      if (!key.startsWith('$id${StorageConstants.rollKeySeparator}')) {
        throw FormatException('"$field" points outside the frame folder', key);
      }
      return key;
    }

    final negative = filesJson[_Field.negative];
    final negativeSize = json[_Field.negativeSizeBytes];
    if ((negative == null) != (negativeSize == null)) {
      throw FormatException(
        '"${_Field.negative}" and "${_Field.negativeSizeBytes}" must be '
        'present together',
        id,
      );
    }
    return RollIndexEntry(
      id: id,
      label: _string(json, _Field.label),
      captureMode: _string(json, _Field.captureMode),
      stockId: _string(json, _Field.stockId),
      shutterSpeedS: _number(json, _Field.shutterSpeedS),
      focusDistanceM: _number(json, _Field.focusDistanceM),
      lensPreset: _string(json, _Field.lensPreset),
      captureTier: _optionalString(json, _Field.captureTier),
      fallbackReason: _optionalString(json, _Field.fallbackReason),
      files: RollFrameFiles(
        negative: negative == null ? null : fileKey(_Field.negative),
        developed: fileKey(_Field.developed),
        preview: fileKey(_Field.preview),
        ungraded: fileKey(_Field.ungraded),
        recipe: fileKey(_Field.recipe),
        manifest: fileKey(_Field.manifest),
      ),
      developedSizeBytes: _size(json, _Field.developedSizeBytes),
      negativeSizeBytes:
          negativeSize == null ? null : _size(json, _Field.negativeSizeBytes),
    );
  }

  final String id;
  final String label;
  final String captureMode;
  final String stockId;
  final double shutterSpeedS;
  final double focusDistanceM;
  final String lensPreset;
  final String? captureTier;
  final String? fallbackReason;
  final RollFrameFiles files;

  /// Byte size of the developed JPEG.
  final int developedSizeBytes;

  /// Byte size of the DNG negative; `null` exactly when there is none.
  final int? negativeSizeBytes;

  Map<String, Object?> toJson() => <String, Object?>{
        _Field.id: id,
        _Field.label: label,
        _Field.captureMode: captureMode,
        _Field.stockId: stockId,
        _Field.shutterSpeedS: shutterSpeedS,
        _Field.focusDistanceM: focusDistanceM,
        _Field.lensPreset: lensPreset,
        _Field.captureTier: captureTier,
        _Field.fallbackReason: fallbackReason,
        _Field.files: files.toJson(),
        _Field.developedSizeBytes: developedSizeBytes,
        _Field.negativeSizeBytes: negativeSizeBytes,
      };
}

/// Builds the index document from raw frame entries (newest first).
Map<String, Object?> rollIndexDocument(List<Map<String, Object?>> frames) =>
    <String, Object?>{
      _Field.formatVersion: StorageConstants.rollIndexFormatVersion,
      _Field.frames: frames,
    };

/// Extracts the raw frame entries from a decoded index document, throwing
/// [FormatException] for a wrong shape or an unsupported format version.
List<Map<String, Object?>> rollIndexFrames(Object? document) {
  if (document is! Map<String, Object?>) {
    throw const FormatException('Roll index is not a JSON object');
  }
  final version = document[_Field.formatVersion];
  if (version != StorageConstants.rollIndexFormatVersion) {
    throw FormatException(
      'Unsupported roll index format version (expected '
      '${StorageConstants.rollIndexFormatVersion})',
      version,
    );
  }
  final frames = document[_Field.frames];
  if (frames is! List<Object?>) {
    throw const FormatException('Roll index "frames" is not a list');
  }
  return <Map<String, Object?>>[
    for (final frame in frames)
      if (frame is Map<String, Object?>)
        frame
      else
        throw FormatException('Roll index frame is not an object', frame),
  ];
}

/// Frame id of a raw entry, or `null` when it has none.
String? rawRollEntryId(Map<String, Object?> entry) {
  final id = entry[_Field.id];
  return id is String ? id : null;
}

String _string(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value is! String || value.isEmpty) {
    throw FormatException('"$field" is not a non-empty string', value);
  }
  return value;
}

String? _optionalString(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value == null) {
    return null;
  }
  if (value is! String) {
    throw FormatException('"$field" is not a string', value);
  }
  return value;
}

double _number(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value is! num || !value.isFinite) {
    throw FormatException('"$field" is not a finite number', value);
  }
  return value.toDouble();
}

int _size(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value is! int || value < 0) {
    throw FormatException('"$field" is not a byte size', value);
  }
  return value;
}
