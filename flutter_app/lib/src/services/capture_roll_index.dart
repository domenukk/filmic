import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/pro_studio_controls.dart' show ProStudioPreferences;

/// Prefix, render-variant infix, and zero-padded width of roll frame ids (`FRM-0007`, `FRM-0007_r2`, `VID-0007`, `DEV-0007`).
const String rollFrameIdPrefix = 'FRM-';
const String rollVideoIdPrefix = 'VID-';
const String rollDevelopedVideoIdPrefix = 'DEV-';
const String rollRenderVariantInfix = '_r';
const int rollFrameIdDigits = 4;
const int defaultRollRenderOrdinal = 1;

/// Returns `true` when [segment] is a safe single-segment roll folder/file identifier
/// (non-empty and free of `.`, `..`, `/`, and `\`).
bool isSafeRollFolderSegment(String segment) =>
    segment.isNotEmpty &&
    segment != '.' &&
    !segment.contains('..') &&
    !segment.contains('/') &&
    !segment.contains(r'\');

/// Parses a trailing `_r<ordinal>` suffix (`>= 1`) from [id], returning `null`
/// when [id] is a primary capture ID (`FRM-0007`).
int? parseRollRenderVariantOrdinal(String id) {
  final idx = id.lastIndexOf(rollRenderVariantInfix);
  if (idx <= 0) {
    return null;
  }
  final suffix = id.substring(idx + rollRenderVariantInfix.length);
  final parsed = int.tryParse(suffix);
  return (parsed != null && parsed >= defaultRollRenderOrdinal) ? parsed : null;
}

/// Strips a trailing `_r<ordinal>` render-variant suffix from [id], returning
/// the base stack ID (`'FRM-0007_r2'` -> `'FRM-0007'`).
String stripRollRenderVariantSuffix(String id) {
  final idx = id.lastIndexOf(rollRenderVariantInfix);
  if (idx <= 0) {
    return id;
  }
  final parsed =
      int.tryParse(id.substring(idx + rollRenderVariantInfix.length));
  if (parsed == null || parsed < defaultRollRenderOrdinal) {
    return id;
  }
  return id.substring(0, idx);
}

/// Formats the roll frame id for capture number [number].
String formatRollFrameId(int number) =>
    '$rollFrameIdPrefix${number.toString().padLeft(rollFrameIdDigits, '0')}';

/// Capture number of a roll frame (including stacked variants like `'FRM-0007_r2'`)
/// or video clip id, or `null` if [id] is not a capture id.
int? parseRollFrameNumber(String id) {
  final baseId = stripRollRenderVariantSuffix(id);
  for (final prefix in const <String>[
    rollFrameIdPrefix,
    rollVideoIdPrefix,
    rollDevelopedVideoIdPrefix,
  ]) {
    if (baseId.startsWith(prefix)) {
      return int.tryParse(baseId.substring(prefix.length));
    }
  }
  return null;
}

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
  static const String lensFocalMm = 'lensFocalMm';
  static const String hasCalibratedFocalLength = 'hasCalibratedFocalLength';
  static const String lensApertureF = 'lensApertureF';
  static const String cropFactor = 'cropFactor';
  static const String captureOrientation = 'captureOrientation';
  static const String iso = 'iso';

  /// Legacy (pre dynamic focal stops) key holding a fixed lens-preset enum name.
  static const String legacyLensPreset = 'lensPreset';
  static const String captureTier = 'captureTier';
  static const String fallbackReason = 'fallbackReason';
  static const String files = 'files';
  static const String developedSizeBytes = 'developedSizeBytes';
  static const String negativeSizeBytes = 'negativeSizeBytes';
  static const String capturedAt = 'capturedAt';
  static const String capturedAtEpochMs = 'capturedAtEpochMs';
  static const String utcOffsetMinutes = 'utcOffsetMinutes';
  static const String userCaption = 'userCaption';
  static const String width = 'width';
  static const String height = 'height';
  static const String executionBackend = 'executionBackend';
  static const String processingTimeMs = 'processingTimeMs';
  static const String hasNegative = 'hasNegative';
  static const String exportBasename = 'exportBasename';
  static const String savedLibraryUri = 'savedLibraryUri';
  static const String savedJpegLibraryUri = 'savedJpegLibraryUri';
  static const String savedDngLibraryUri = 'savedDngLibraryUri';
  static const String savedPhotosLibraryUri = 'savedPhotosLibraryUri';
  static const String savedRecipeHash = 'savedRecipeHash';
  static const String hasUnsavedEdits = 'hasUnsavedEdits';
  static const String isImported = 'isImported';
  static const String photoFormat = 'photoFormat';
  static const String trashedAt = 'trashedAt';
  static const String stackId = 'stackId';
  static const String rawOwnerId = 'rawOwnerId';
  static const String renderOrdinal = 'renderOrdinal';
  static const String isRawOnly = 'isRawOnly';
  static const String focusSharpnessScore = 'focusSharpnessScore';
  static const String dynamicRangeStops = 'dynamicRangeStops';
  static const String meanLumaIre = 'meanLumaIre';
  static const String awbTempK = 'awbTempK';
  static const String awbTint = 'awbTint';
  static const String rawMake = 'rawMake';
  static const String rawModel = 'rawModel';
  static const String rawWidth = 'rawWidth';
  static const String rawHeight = 'rawHeight';
  static const String cfaPattern = 'cfaPattern';
  static const String gpsLat = 'gpsLat';
  static const String gpsLon = 'gpsLon';
  static const String gpsAlt = 'gpsAlt';
  static const String gpsTimeUtcS = 'gpsTimeUtcS';
  static const String recipeJson = 'recipeJson';
  static const String savedCubeLutId = 'savedCubeLutId';
  static const String customLutMixStrength = 'customLutMixStrength';
  static const String frameConfigOverride = 'frameConfigOverride';
  static const String negative = 'negative';
  static const String originalJpeg = 'originalJpeg';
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
    this.originalJpeg,
    required this.developed,
    required this.preview,
    this.ungraded,
    required this.recipe,
    required this.manifest,
  });

  /// Standard layout under `<frameId>/` (with shared `negative` / `originalJpeg`
  /// optionally resolved under [rawOwnerId] and `developed` omitted when [isRawOnly] is `true`).
  ///
  /// Stores compact `preview.jpg` thumbnails, matches `developed.jpg` /
  /// `developed.webp` to [photoFormat], and omits any persistent `ungraded`
  /// file whenever `negative.dng` or `original.jpg` exists (decoded on demand).
  factory RollFrameFiles.forFrame(
    String frameId, {
    required bool hasNegative,
    bool hasOriginalJpeg = false,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    String? rawOwnerId,
    bool isRawOnly = false,
  }) {
    final effectiveOwner =
        (rawOwnerId != null && rawOwnerId.isNotEmpty) ? rawOwnerId : frameId;
    String ownKey(String name) =>
        '$frameId${StorageConstants.rollKeySeparator}$name';
    String ownerKey(String name) =>
        '$effectiveOwner${StorageConstants.rollKeySeparator}$name';
    final developedName = switch (photoFormat) {
      PhotoFileFormat.jpeg => StorageConstants.rollDevelopedFileName,
      PhotoFileFormat.webp => StorageConstants.rollDevelopedWebpFileName,
      PhotoFileFormat.jxl => StorageConstants.rollDevelopedJxlFileName,
    };
    return RollFrameFiles(
      negative:
          hasNegative ? ownerKey(StorageConstants.rollNegativeFileName) : null,
      originalJpeg: hasOriginalJpeg
          ? ownerKey(StorageConstants.rollOriginalJpegFileName)
          : null,
      developed: isRawOnly ? null : ownKey(developedName),
      preview: ownKey(StorageConstants.rollPreviewJpegFileName),
      ungraded: (hasNegative || hasOriginalJpeg)
          ? null
          : ownKey(StorageConstants.rollUngradedJpegFileName),
      recipe: ownKey(StorageConstants.rollRecipeFileName),
      manifest: ownKey(StorageConstants.rollManifestFileName),
    );
  }

  /// DNG negative; `null` for frames developed without a RAW negative.
  final String? negative;

  /// Original ungraded camera JPEG; `null` unless captured from a hardware/web JPEG stream.
  final String? originalJpeg;

  /// Rendered JPEG/WebP output; `null` only when `RollIndexEntry.isRawOnly == true`.
  final String? developed;
  final String preview;

  /// Optional ungraded preview key (`null` when `negative` or `originalJpeg` exists).
  final String? ungraded;
  final String recipe;
  final String manifest;

  Map<String, Object?> toJson() => <String, Object?>{
        _Field.negative: negative,
        if (originalJpeg != null) _Field.originalJpeg: originalJpeg,
        _Field.developed: developed,
        _Field.preview: preview,
        if (ungraded != null) _Field.ungraded: ungraded,
        _Field.recipe: recipe,
        _Field.manifest: manifest,
      };
}

/// One frame of `roll_index.json`: capture settings, lightweight summary
/// metadata for $O(1)$ index-only startup restore, and file keys (never bytes).
final class RollIndexEntry {
  const RollIndexEntry({
    required this.id,
    required this.label,
    required this.captureMode,
    required this.stockId,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.lensFocalMm,
    this.hasCalibratedFocalLength = true,
    this.lensApertureF,
    this.cropFactor = 1.0,
    this.captureOrientation,
    this.iso,
    required this.captureTier,
    required this.fallbackReason,
    required this.files,
    required this.developedSizeBytes,
    required this.negativeSizeBytes,
    this.capturedAt,
    this.capturedAtEpochMs,
    this.utcOffsetMinutes,
    this.userCaption,
    this.width,
    this.height,
    this.executionBackend,
    this.processingTimeMs,
    this.exportBasename,
    this.savedLibraryUri,
    this.savedDngLibraryUri,
    this.savedPhotosLibraryUri,
    this.savedRecipeHash,
    this.hasUnsavedEdits = false,
    this.isImported = false,
    this.photoFormat,
    this.trashedAt,
    this.stackId,
    this.rawOwnerId,
    this.renderOrdinal = defaultRollRenderOrdinal,
    this.isRawOnly = false,
    this.focusSharpnessScore,
    this.dynamicRangeStops,
    this.meanLumaIre,
    this.awbTempK,
    this.awbTint,
    this.rawMake,
    this.rawModel,
    this.rawWidth,
    this.rawHeight,
    this.cfaPattern,
    this.gpsLat,
    this.gpsLon,
    this.gpsAlt,
    this.gpsTimeUtcS,
    this.recipeJson,
    this.savedCubeLutId,
    this.customLutMixStrength,
    this.frameConfigOverride,
  });

  /// Parses an entry, throwing [FormatException] naming the offending field.
  factory RollIndexEntry.fromJson(Map<String, Object?> json) {
    final id = _string(json, _Field.id);
    if (!isSafeRollFolderSegment(id)) {
      throw FormatException('"${_Field.id}" is not a safe roll segment', id);
    }
    final stackId = _optionalSafeSegment(json, _Field.stackId);
    final rawOwnerId = _optionalSafeSegment(json, _Field.rawOwnerId);
    final effectiveRawOwnerId =
        (rawOwnerId != null && rawOwnerId.isNotEmpty) ? rawOwnerId : id;
    final renderOrdinal = _renderOrdinal(json, id);
    final isRawOnly = _optionalBool(json, _Field.isRawOnly);

    final filesJson = json[_Field.files];
    if (filesJson is! Map<String, Object?>) {
      throw FormatException('"${_Field.files}" is not an object', id);
    }
    String ownFileKey(String field) {
      final key = _string(filesJson, field);
      final prefix = '$id${StorageConstants.rollKeySeparator}';
      if (!key.startsWith(prefix) ||
          !isSafeRollFolderSegment(key.substring(prefix.length))) {
        throw FormatException('"$field" points outside the frame folder', key);
      }
      return key;
    }

    String sharedFileKey(String field) {
      final key = _string(filesJson, field);
      final ownPrefix = '$id${StorageConstants.rollKeySeparator}';
      if (key.startsWith(ownPrefix) &&
          isSafeRollFolderSegment(key.substring(ownPrefix.length))) {
        return key;
      }
      final ownerPrefix =
          '$effectiveRawOwnerId${StorageConstants.rollKeySeparator}';
      if (isSafeRollFolderSegment(effectiveRawOwnerId) &&
          key.startsWith(ownerPrefix) &&
          isSafeRollFolderSegment(key.substring(ownerPrefix.length))) {
        return key;
      }
      throw FormatException(
        '"$field" points outside frame and rawOwner folders',
        key,
      );
    }

    final negative = filesJson[_Field.negative];
    final originalJpeg = filesJson[_Field.originalJpeg];
    final developedRaw = filesJson[_Field.developed];
    final ungraded = filesJson[_Field.ungraded];
    final negativeSize = json[_Field.negativeSizeBytes];
    if ((negative == null) != (negativeSize == null)) {
      throw FormatException(
        '"${_Field.negative}" and "${_Field.negativeSizeBytes}" must be '
        'present together',
        id,
      );
    }
    if (isRawOnly && negative == null) {
      throw FormatException(
        '"${_Field.isRawOnly}" entry requires "${_Field.negative}"',
        id,
      );
    }
    final parsedCrop = _optionalPositiveNumber(json, _Field.cropFactor);
    final parsedEpochMs = _optionalInt(json, _Field.capturedAtEpochMs);
    final parsedCapturedAt = _optionalUtcTimestamp(json, _Field.capturedAt) ??
        (parsedEpochMs != null
            ? DateTime.fromMillisecondsSinceEpoch(parsedEpochMs, isUtc: true)
            : null);
    final rawCaption = _optionalString(json, _Field.userCaption)?.trim();
    return RollIndexEntry(
      id: id,
      label: _string(json, _Field.label),
      captureMode: _string(json, _Field.captureMode),
      stockId: _string(json, _Field.stockId),
      shutterSpeedS: _number(json, _Field.shutterSpeedS),
      focusDistanceM: _number(json, _Field.focusDistanceM),
      lensFocalMm: _lensFocalMm(json),
      hasCalibratedFocalLength: json[_Field.hasCalibratedFocalLength] is bool
          ? json[_Field.hasCalibratedFocalLength]! as bool
          : true,
      lensApertureF: _optionalPositiveNumber(json, _Field.lensApertureF),
      cropFactor: (parsedCrop != null && parsedCrop >= 1.0) ? parsedCrop : 1.0,
      captureOrientation: _optionalString(json, _Field.captureOrientation),
      iso: _optionalPositiveInt(json, _Field.iso),
      captureTier: _optionalString(json, _Field.captureTier),
      fallbackReason: _optionalString(json, _Field.fallbackReason),
      files: RollFrameFiles(
        negative: negative == null ? null : sharedFileKey(_Field.negative),
        originalJpeg:
            originalJpeg == null ? null : sharedFileKey(_Field.originalJpeg),
        developed: isRawOnly
            ? (developedRaw == null ? null : ownFileKey(_Field.developed))
            : ownFileKey(_Field.developed),
        preview: ownFileKey(_Field.preview),
        ungraded: ungraded == null ? null : ownFileKey(_Field.ungraded),
        recipe: ownFileKey(_Field.recipe),
        manifest: ownFileKey(_Field.manifest),
      ),
      developedSizeBytes: _size(json, _Field.developedSizeBytes),
      negativeSizeBytes:
          negativeSize == null ? null : _size(json, _Field.negativeSizeBytes),
      capturedAt: parsedCapturedAt,
      capturedAtEpochMs:
          parsedEpochMs ?? parsedCapturedAt?.millisecondsSinceEpoch,
      utcOffsetMinutes: _optionalInt(json, _Field.utcOffsetMinutes),
      userCaption:
          (rawCaption != null && rawCaption.isNotEmpty) ? rawCaption : null,
      width: _optionalPositiveInt(json, _Field.width),
      height: _optionalPositiveInt(json, _Field.height),
      executionBackend: _optionalString(json, _Field.executionBackend),
      processingTimeMs: _optionalNonNegativeNumber(
        json,
        _Field.processingTimeMs,
      ),
      exportBasename: _optionalString(json, _Field.exportBasename),
      savedLibraryUri: _optionalString(json, _Field.savedLibraryUri) ??
          _optionalString(json, _Field.savedJpegLibraryUri),
      savedDngLibraryUri: _optionalString(json, _Field.savedDngLibraryUri),
      savedPhotosLibraryUri:
          _optionalString(json, _Field.savedPhotosLibraryUri),
      savedRecipeHash: _optionalInt(json, _Field.savedRecipeHash),
      hasUnsavedEdits: json[_Field.hasUnsavedEdits] == true,
      isImported: json[_Field.isImported] == true,
      photoFormat: _optionalString(json, _Field.photoFormat),
      trashedAt: json[_Field.trashedAt] is String
          ? DateTime.tryParse(json[_Field.trashedAt]! as String)?.toUtc()
          : null,
      stackId: stackId,
      rawOwnerId: rawOwnerId,
      renderOrdinal: renderOrdinal,
      isRawOnly: isRawOnly,
      focusSharpnessScore: _optionalFiniteNumber(
        json,
        _Field.focusSharpnessScore,
      ),
      dynamicRangeStops: _optionalFiniteNumber(json, _Field.dynamicRangeStops),
      meanLumaIre: _optionalFiniteNumber(json, _Field.meanLumaIre),
      awbTempK: _optionalFiniteNumber(json, _Field.awbTempK),
      awbTint: _optionalFiniteNumber(json, _Field.awbTint),
      rawMake: _optionalString(json, _Field.rawMake),
      rawModel: _optionalString(json, _Field.rawModel),
      rawWidth: _optionalPositiveInt(json, _Field.rawWidth),
      rawHeight: _optionalPositiveInt(json, _Field.rawHeight),
      cfaPattern: _optionalString(json, _Field.cfaPattern),
      gpsLat: _optionalFiniteNumber(json, _Field.gpsLat),
      gpsLon: _optionalFiniteNumber(json, _Field.gpsLon),
      gpsAlt: _optionalFiniteNumber(json, _Field.gpsAlt),
      gpsTimeUtcS: _optionalInt(json, _Field.gpsTimeUtcS),
      recipeJson: _optionalString(json, _Field.recipeJson),
      savedCubeLutId: _optionalNonEmptyString(json, _Field.savedCubeLutId),
      customLutMixStrength:
          _optionalClampedLutMix(json, _Field.customLutMixStrength),
      frameConfigOverride: switch (json[_Field.frameConfigOverride]) {
        final Map<String, Object?> frameMap =>
          PhotoFrameConfig.fromJson(frameMap),
        _ => null,
      },
    );
  }

  final String id;
  final String label;
  final String captureMode;
  final String stockId;
  final double shutterSpeedS;
  final double focusDistanceM;
  final double lensFocalMm;
  final bool hasCalibratedFocalLength;
  final double? lensApertureF;
  final double cropFactor;
  final String? captureOrientation;
  final int? iso;
  final String? captureTier;
  final String? fallbackReason;
  final RollFrameFiles files;
  final int developedSizeBytes;
  final int? negativeSizeBytes;
  final DateTime? capturedAt;
  final int? capturedAtEpochMs;
  final int? utcOffsetMinutes;
  final String? userCaption;
  final int? width;
  final int? height;
  final String? executionBackend;
  final double? processingTimeMs;
  final String? exportBasename;
  final String? savedLibraryUri;
  final String? savedDngLibraryUri;
  final String? savedPhotosLibraryUri;
  final int? savedRecipeHash;
  final bool hasUnsavedEdits;
  final bool isImported;
  final String? photoFormat;
  final DateTime? trashedAt;
  final String? stackId;
  final String? rawOwnerId;
  final int renderOrdinal;
  final bool isRawOnly;
  final double? focusSharpnessScore;
  final double? dynamicRangeStops;
  final double? meanLumaIre;
  final double? awbTempK;
  final double? awbTint;
  final String? rawMake;
  final String? rawModel;
  final int? rawWidth;
  final int? rawHeight;
  final String? cfaPattern;
  final double? gpsLat;
  final double? gpsLon;
  final double? gpsAlt;
  final int? gpsTimeUtcS;
  final String? recipeJson;
  final String? savedCubeLutId;
  final double? customLutMixStrength;
  final PhotoFrameConfig? frameConfigOverride;

  String get effectiveStackId =>
      (stackId != null && stackId!.isNotEmpty) ? stackId! : id;
  String get effectiveRawOwnerId =>
      (rawOwnerId != null && rawOwnerId!.isNotEmpty) ? rawOwnerId! : id;
  bool get hasNegative => files.negative != null;
  int get dngSizeBytes => negativeSizeBytes ?? 0;
  String? get savedJpegLibraryUri => savedLibraryUri;

  /// True when v2 summary fields are present so `CaptureRollStore.load()` can
  /// reconstruct [CapturedFrameRecord] from `roll_index.json` alone without
  /// opening per-frame `manifest.json` or `recipe.filmic` files.
  bool get hasSummaryMetadata =>
      width != null &&
      width! > 0 &&
      height != null &&
      height! > 0 &&
      iso != null &&
      iso! > 0;

  Map<String, Object?> toJson() => <String, Object?>{
        _Field.id: id,
        _Field.label: label,
        _Field.captureMode: captureMode,
        _Field.stockId: stockId,
        _Field.shutterSpeedS: shutterSpeedS,
        _Field.focusDistanceM: focusDistanceM,
        _Field.lensFocalMm: lensFocalMm,
        if (!hasCalibratedFocalLength) _Field.hasCalibratedFocalLength: false,
        if (lensApertureF != null) _Field.lensApertureF: lensApertureF,
        if (cropFactor > 1.0001) _Field.cropFactor: cropFactor,
        if (captureOrientation != null)
          _Field.captureOrientation: captureOrientation,
        if (iso != null && iso! > 0) _Field.iso: iso,
        _Field.captureTier: captureTier,
        _Field.fallbackReason: fallbackReason,
        _Field.files: files.toJson(),
        _Field.developedSizeBytes: developedSizeBytes,
        _Field.negativeSizeBytes: negativeSizeBytes,
        _Field.hasNegative: hasNegative,
        if (capturedAt != null)
          _Field.capturedAt: capturedAt!.toUtc().toIso8601String(),
        if (capturedAtEpochMs != null)
          _Field.capturedAtEpochMs: capturedAtEpochMs,
        if (utcOffsetMinutes != null) _Field.utcOffsetMinutes: utcOffsetMinutes,
        if (userCaption != null && userCaption!.trim().isNotEmpty)
          _Field.userCaption: userCaption!.trim(),
        if (width != null && width! > 0) _Field.width: width,
        if (height != null && height! > 0) _Field.height: height,
        if (executionBackend != null && executionBackend!.isNotEmpty)
          _Field.executionBackend: executionBackend,
        if (processingTimeMs != null) _Field.processingTimeMs: processingTimeMs,
        if (exportBasename != null && exportBasename!.isNotEmpty)
          _Field.exportBasename: exportBasename,
        if (savedLibraryUri != null && savedLibraryUri!.isNotEmpty)
          _Field.savedLibraryUri: savedLibraryUri,
        if (savedDngLibraryUri != null && savedDngLibraryUri!.isNotEmpty)
          _Field.savedDngLibraryUri: savedDngLibraryUri,
        if (savedPhotosLibraryUri != null && savedPhotosLibraryUri!.isNotEmpty)
          _Field.savedPhotosLibraryUri: savedPhotosLibraryUri,
        if (savedRecipeHash != null) _Field.savedRecipeHash: savedRecipeHash,
        if (hasUnsavedEdits) _Field.hasUnsavedEdits: true,
        if (isImported) _Field.isImported: true,
        if (photoFormat != null && photoFormat!.isNotEmpty)
          _Field.photoFormat: photoFormat,
        if (trashedAt != null)
          _Field.trashedAt: trashedAt!.toUtc().toIso8601String(),
        if (stackId != null && stackId!.isNotEmpty) _Field.stackId: stackId,
        if (rawOwnerId != null && rawOwnerId!.isNotEmpty)
          _Field.rawOwnerId: rawOwnerId,
        if (renderOrdinal > defaultRollRenderOrdinal)
          _Field.renderOrdinal: renderOrdinal,
        if (isRawOnly) _Field.isRawOnly: true,
        if (focusSharpnessScore != null)
          _Field.focusSharpnessScore: focusSharpnessScore,
        if (dynamicRangeStops != null)
          _Field.dynamicRangeStops: dynamicRangeStops,
        if (meanLumaIre != null) _Field.meanLumaIre: meanLumaIre,
        if (awbTempK != null) _Field.awbTempK: awbTempK,
        if (awbTint != null) _Field.awbTint: awbTint,
        if (rawMake != null && rawMake!.isNotEmpty) _Field.rawMake: rawMake,
        if (rawModel != null && rawModel!.isNotEmpty) _Field.rawModel: rawModel,
        if (rawWidth != null && rawWidth! > 0) _Field.rawWidth: rawWidth,
        if (rawHeight != null && rawHeight! > 0) _Field.rawHeight: rawHeight,
        if (cfaPattern != null && cfaPattern!.isNotEmpty)
          _Field.cfaPattern: cfaPattern,
        if (gpsLat != null) _Field.gpsLat: gpsLat,
        if (gpsLon != null) _Field.gpsLon: gpsLon,
        if (gpsAlt != null) _Field.gpsAlt: gpsAlt,
        if (gpsTimeUtcS != null) _Field.gpsTimeUtcS: gpsTimeUtcS,
        if (recipeJson != null && recipeJson!.isNotEmpty)
          _Field.recipeJson: recipeJson,
        if (savedCubeLutId != null && savedCubeLutId!.trim().isNotEmpty)
          _Field.savedCubeLutId: savedCubeLutId!.trim(),
        if (customLutMixStrength != null && customLutMixStrength!.isFinite)
          _Field.customLutMixStrength: customLutMixStrength!.clamp(
            ProStudioPreferences.minCustomLutMixStrength,
            ProStudioPreferences.maxCustomLutMixStrength,
          ),
        if (frameConfigOverride != null)
          _Field.frameConfigOverride: frameConfigOverride!.toJson(),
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

/// Whether a raw index entry records an `originalJpeg` file key.
bool rawRollEntryHasOriginalJpeg(Map<String, Object?> entry) {
  final files = entry[_Field.files];
  return files is Map<String, Object?> && files[_Field.originalJpeg] != null;
}

/// Developed file key recorded in a raw index entry, if any.
String? rawRollEntryDevelopedKey(Map<String, Object?> entry) {
  final files = entry[_Field.files];
  final dev = files is Map<String, Object?> ? files[_Field.developed] : null;
  return dev is String && dev.isNotEmpty ? dev : null;
}

/// Negative file key recorded in a raw index entry, if any.
String? rawRollEntryNegativeKey(Map<String, Object?> entry) {
  final files = entry[_Field.files];
  final neg = files is Map<String, Object?> ? files[_Field.negative] : null;
  return neg is String && neg.isNotEmpty ? neg : null;
}

/// Original camera JPEG file key recorded in a raw index entry, if any.
String? rawRollEntryOriginalJpegKey(Map<String, Object?> entry) {
  final files = entry[_Field.files];
  final orig =
      files is Map<String, Object?> ? files[_Field.originalJpeg] : null;
  return orig is String && orig.isNotEmpty ? orig : null;
}

/// Effective `rawOwnerId` of a raw index entry (`rawOwnerId` when valid, else `id`).
String? rawRollEntryRawOwnerId(Map<String, Object?> entry) {
  final explicit = entry[_Field.rawOwnerId];
  if (explicit is String && isSafeRollFolderSegment(explicit)) {
    return explicit;
  }
  final files = entry[_Field.files];
  final neg = files is Map<String, Object?> ? files[_Field.negative] : null;
  if (neg is String && neg.isNotEmpty) {
    final sepIdx = neg.indexOf(StorageConstants.rollKeySeparator);
    if (sepIdx > 0) {
      final folder = neg.substring(0, sepIdx);
      if (isSafeRollFolderSegment(folder)) {
        return folder;
      }
    }
  }
  return rawRollEntryId(entry);
}

/// Effective 1-based `renderOrdinal` of a raw index entry.
int rawRollEntryRenderOrdinal(Map<String, Object?> entry) {
  final ord = entry[_Field.renderOrdinal];
  if (ord is int && ord >= defaultRollRenderOrdinal) {
    return ord;
  }
  final id = rawRollEntryId(entry);
  if (id != null) {
    final suffixOrd = parseRollRenderVariantOrdinal(id);
    if (suffixOrd != null) {
      return suffixOrd;
    }
  }
  return defaultRollRenderOrdinal;
}

/// Whether a raw index entry is marked `isRawOnly == true`.
bool rawRollEntryIsRawOnly(Map<String, Object?> entry) =>
    entry[_Field.isRawOnly] == true;

String? _optionalSafeSegment(Map<String, Object?> json, String field) {
  final raw = _optionalString(json, field);
  if (raw == null || raw.isEmpty) {
    return null;
  }
  if (!isSafeRollFolderSegment(raw)) {
    throw FormatException('"$field" is not a safe roll segment', raw);
  }
  return raw;
}

int _renderOrdinal(Map<String, Object?> json, String id) {
  final raw = json[_Field.renderOrdinal];
  if (raw == null) {
    return parseRollRenderVariantOrdinal(id) ?? defaultRollRenderOrdinal;
  }
  if (raw is! int || raw < defaultRollRenderOrdinal) {
    throw FormatException(
      '"${_Field.renderOrdinal}" must be an integer >= 1',
      raw,
    );
  }
  return raw;
}

bool _optionalBool(Map<String, Object?> json, String field) {
  final raw = json[field];
  if (raw == null) {
    return false;
  }
  if (raw is! bool) {
    throw FormatException('"$field" is not a boolean', raw);
  }
  return raw;
}

String _string(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value is! String || value.isEmpty) {
    throw FormatException('"$field" is not a non-empty string', value);
  }
  return value;
}

double _lensFocalMm(Map<String, Object?> json) {
  if (json.containsKey(_Field.lensFocalMm)) {
    final focal = _number(json, _Field.lensFocalMm);
    if (!focal.isFinite || focal < 0.0) {
      throw FormatException(
          '"${_Field.lensFocalMm}" must be non-negative', focal);
    }
    return focal;
  }
  final legacy = _string(json, _Field.legacyLensPreset);
  final focal = _legacyLensPresetFocalMm[legacy];
  if (focal == null) {
    throw FormatException(
      'Unknown legacy "${_Field.legacyLensPreset}"',
      legacy,
    );
  }
  return focal;
}

const Map<String, double> _legacyLensPresetFocalMm = <String, double>{
  'ultraWide14mm': 14.0,
  'street28mm': 28.0,
  'reportage35mm': 35.0,
  'standard50mm': 50.0,
  'portrait85mm': 85.0,
  'tele135mm': 135.0,
};

double? _optionalPositiveNumber(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value == null) {
    return null;
  }
  if (value is! num || !value.isFinite || value <= 0) {
    throw FormatException('"$field" is not a positive number', value);
  }
  return value.toDouble();
}

double? _optionalFiniteNumber(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value == null) {
    return null;
  }
  if (value is! num || !value.isFinite) {
    return null;
  }
  return value.toDouble();
}

DateTime? _optionalUtcTimestamp(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value == null) {
    return null;
  }
  final parsed = value is String ? DateTime.tryParse(value) : null;
  if (parsed == null) {
    throw FormatException('"$field" is not an ISO-8601 timestamp', value);
  }
  return parsed.toUtc();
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

int? _optionalInt(Map<String, Object?> json, String field) {
  final value = json[field];
  return value is int ? value : null;
}

int? _optionalPositiveInt(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value == null) {
    return null;
  }
  if (value is! int || value <= 0) {
    return null;
  }
  return value;
}

double? _optionalNonNegativeNumber(Map<String, Object?> json, String field) {
  final value = json[field];
  if (value == null) {
    return null;
  }
  if (value is! num || !value.isFinite || value < 0) {
    return null;
  }
  return value.toDouble();
}

String? _optionalNonEmptyString(Map<String, Object?> json, String field) {
  final raw = _optionalString(json, field)?.trim();
  return (raw != null && raw.isNotEmpty) ? raw : null;
}

double? _optionalClampedLutMix(Map<String, Object?> json, String field) {
  final raw = _optionalFiniteNumber(json, field);
  return raw?.clamp(
    ProStudioPreferences.minCustomLutMixStrength,
    ProStudioPreferences.maxCustomLutMixStrength,
  );
}
